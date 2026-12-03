mod generate;
mod kit;
mod module;
mod project;
mod tokens;

use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, ExitCode},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "poly 0.1.0\n  poly check PROJECT/poly.json\n  poly eject PROJECT/poly.json NEW-DIR\n  poly build [PROJECT/poly.json] PROFILE OUT-DIR [--release]\n  poly kit [MODULE [MEMBER]]\n  poly check MODULE.poly\n  poly read MODULE.poly [MEMBER]\n  poly expand FILE.poly NEW-DIR.poly\n  poly collapse DIR.poly NEW-FILE.poly\n  poly eject MODULE.poly NEW-DIR\n  poly build MODULE.poly NEW-DIR";

fn fresh_dir(path: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    fs::create_dir(path)
        .map_err(|e| format!("cannot create new directory {}: {e}", path.display()))?;
    if let Err(error) = write(path) {
        fs::remove_dir_all(path)?;
        return Err(error);
    }
    Ok(())
}

fn host_build(root: &Path) -> Result<()> {
    let (program, args, folder): (_, &[&str], _) = match env::consts::OS {
        "macos" => ("make", &["build"], "macos"),
        "windows" => (
            "powershell.exe",
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "build.ps1",
            ],
            "windows",
        ),
        "linux" => ("cargo", &["build", "--release", "--locked"], "linux"),
        os => return Err(format!("unsupported build host {os}").into()),
    };
    let status = Command::new(program)
        .args(args)
        .current_dir(root.join(folder))
        .status()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    if !status.success() {
        return Err(format!(
            "{program} failed ({status}); see {}/source-map.tsv",
            root.display()
        )
        .into());
    }
    Ok(())
}

fn run(args: &[String]) -> Result<()> {
    if args.first().is_some_and(|c| c == "build") && args.iter().any(|a| a == "--release") {
        let rest: Vec<_> = args.iter().filter(|a| *a != "--release").cloned().collect();
        return build(&rest, project::Mode::Release);
    }
    if args.first().is_some_and(|c| c == "build") {
        return build(args, project::Mode::Debug);
    }
    other(args)
}

/// `poly build`: a project profile (debug unless --release) or a standalone module.
fn build(args: &[String], mode: project::Mode) -> Result<()> {
    if args.len() == 3 && !args[1].ends_with(".poly") && !args[1].ends_with(".json") {
        let plan = project::resolve(Path::new("poly.json"))?;
        return project::build(&plan, &args[1], Path::new(&args[2]), mode);
    }
    if let [_, source, profile, dest] = args {
        if Path::new(source)
            .file_name()
            .is_some_and(|n| n == "poly.json")
        {
            let plan = project::resolve(Path::new(source))?;
            return project::build(&plan, profile, Path::new(dest), mode);
        }
    }
    other(args)
}

fn other(args: &[String]) -> Result<()> {
    if args == ["check"] {
        return run(&["check".into(), "poly.json".into()]);
    }
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(());
    }
    if args == ["--version"] {
        println!("poly {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.first().is_some_and(|c| c == "kit") {
        return kit_command(&args[1..]);
    }
    let [command, source, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let src = Path::new(source);
    if src.file_name().is_some_and(|n| n == "poly.json") {
        let plan = project::resolve(src)?;
        return match (command.as_str(), rest) {
            ("check", []) => {
                for module in &plan.unused {
                    eprintln!("poly: note: module {module} is not compiled into any profile");
                }
                println!(
                    "OK {source} ({} profiles; {})",
                    plan.profiles.len(),
                    plan.summary()
                );
                Ok(())
            }
            ("eject", [dest]) => fresh_dir(Path::new(dest), |root| project::write(&plan, root)),
            _ => Err("expected check, eject NEW-DIR or build PROFILE OUT-DIR".into()),
        };
    }
    let module = module::load(src)?;
    match (command.as_str(), rest) {
        ("check", []) => {
            module::contract(&module)?;
            println!("OK {source}");
        }
        ("read", []) => io::stdout()
            .lock()
            .write_all(module::encode(&module).as_bytes())?,
        ("read", [member]) => io::stdout()
            .lock()
            .write_all(module.get(member).ok_or("unknown member")?.as_bytes())?,
        (op @ ("expand" | "collapse" | "eject" | "build"), [output]) => {
            let dest = Path::new(output);
            let parent = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            if parent.canonicalize()?.starts_with(src.canonicalize()?) {
                return Err("output inside input module".into());
            }
            if matches!(op, "expand" | "collapse") && dest.extension() != Some("poly".as_ref()) {
                return Err("conversion output must end in .poly".into());
            }
            match op {
                "expand" if src.is_file() => fresh_dir(dest, |dir| {
                    for (name, data) in &module {
                        fs::write(dir.join(name), data)?;
                    }
                    Ok(())
                })?,
                "collapse" if src.is_dir() => {
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(dest)?;
                    if let Err(e) = file.write_all(module::encode(&module).as_bytes()) {
                        drop(file);
                        fs::remove_file(dest)?;
                        return Err(e.into());
                    }
                }
                "build" | "eject" => {
                    fresh_dir(dest, |dir| generate::project(&module, dir))?;
                    if op == "build" {
                        host_build(dest)?;
                    }
                }
                _ => return Err("expand requires a file; collapse requires a directory".into()),
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// `poly kit`: the kit modules a project can `use`, their guides and sources.
fn kit_command(args: &[String]) -> Result<()> {
    let mut out = io::stdout().lock();
    match args {
        [] => {
            for (name, summary) in kit::summaries() {
                writeln!(out, "{name}\t{summary}")?;
            }
            writeln!(out, "\nUse one with \"uses\": [\"poly-keys\"] in a module.json; `poly kit NAME` prints its guide.")?;
        }
        [name] => {
            let module = kit::module(name).ok_or_else(|| unknown_kit(name))?;
            // The guide is the comment block that opens the source.
            for line in module["apple.swift"].lines() {
                let Some(text) = line.strip_prefix("//") else {
                    break;
                };
                writeln!(out, "{}", text.strip_prefix(' ').unwrap_or(text))?;
            }
            writeln!(
                out,
                "\nmodule.json: {}members: {}",
                module["module.json"],
                module.keys().cloned().collect::<Vec<_>>().join(", ")
            )?;
        }
        [name, member] => {
            let module = kit::module(name).ok_or_else(|| unknown_kit(name))?;
            out.write_all(module.get(member).ok_or("unknown member")?.as_bytes())?;
        }
        _ => return Err("usage: poly kit [MODULE [MEMBER]]".into()),
    }
    Ok(())
}

fn unknown_kit(name: &str) -> String {
    format!(
        "unknown kit module {name} (available: {})",
        kit::names().join(", ")
    )
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("poly: {e}");
            ExitCode::FAILURE
        }
    }
}
