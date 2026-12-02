use crate::Result;
use std::{collections::BTreeMap, fs, path::Path};

pub const PARTS: [&str; 7] = [
    "spec.md",
    "api.txt",
    "core.rs",
    "macos.swift",
    "windows.cs",
    "linux.rs",
    "tests.rs",
];
pub const V2: [&str; 8] = [
    "module.json",
    "macos.swift",
    "ios.swift",
    "apple.swift",
    "windows.cs",
    "linux.rs",
    "web.html",
    "server.rs",
];
pub type Module = BTreeMap<String, String>;

pub fn load(path: &Path) -> Result<Module> {
    if path.extension().and_then(|s| s.to_str()) != Some("poly") {
        return Err("expected a module ending in .poly".into());
    }
    let kind = fs::symlink_metadata(path)?.file_type();
    if kind.is_file() {
        return decode(&fs::read_to_string(path)?);
    }
    if !kind.is_dir() {
        return Err("expected a regular module file or directory".into());
    }
    let mut module = Module::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "invalid member name")?;
        if !(PARTS.contains(&name.as_str()) || V2.contains(&name.as_str()))
            || !entry.file_type()?.is_file()
        {
            return Err(format!("unexpected module member {name}").into());
        }
        module.insert(name, fs::read_to_string(entry.path())?);
    }
    if module.contains_key("module.json") {
        if module.keys().any(|k| !V2.contains(&k.as_str())) {
            return Err("unexpected v2 member".into());
        }
        return Ok(module);
    }
    if module.keys().any(|k| !PARTS.contains(&k.as_str())) {
        return Err("unexpected v1 member".into());
    }
    for name in PARTS {
        if !module.contains_key(name) {
            return Err(format!("missing {name}").into());
        }
    }
    Ok(module)
}

pub fn encode(module: &Module) -> String {
    let v2 = module.contains_key("module.json");
    let mut out = String::from(if v2 { "poly 2\n" } else { "poly 1\n" });
    for &name in if v2 { &V2[..] } else { &PARTS[..] } {
        if !module.contains_key(name) {
            continue;
        }
        out.push_str(&format!("@{name}\n"));
        for line in module[name].split_inclusive('\n') {
            if line.starts_with('@') {
                out.push('@');
            }
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn decode(input: &str) -> Result<Module> {
    let v2 = input.starts_with("poly 2\n");
    let body = input
        .strip_prefix(if v2 { "poly 2\n" } else { "poly 1\n" })
        .ok_or("expected poly 1 header")?;
    let mut lines = body.split_inclusive('\n').peekable();
    let mut module = Module::new();
    for &name in if v2 { &V2[..] } else { &PARTS[..] } {
        if v2
            && name != "module.json"
            && lines.peek().copied() != Some(format!("@{name}\n").as_str())
        {
            continue;
        }
        if lines.next() != Some(format!("@{name}\n").as_str()) {
            return Err(format!("expected @{name}").into());
        }
        let mut data = String::new();
        while let Some(&line) = lines.peek() {
            if line.starts_with('@') && !line.starts_with("@@") {
                break;
            }
            data.push_str(if line.starts_with("@@") {
                &line[1..]
            } else {
                line
            });
            lines.next();
        }
        if !data.ends_with('\n') {
            return Err(format!("missing separator after {name}").into());
        }
        data.pop();
        module.insert(name.to_owned(), data);
    }
    if lines.next().is_some() {
        return Err("unknown trailing section".into());
    }
    Ok(module)
}

// A narrow ABI keeps all calls allocation-free and gives each language the same types.
pub fn contract(module: &Module) -> Result<Vec<&str>> {
    if module.contains_key("module.json") {
        return Err("use a poly.json project for v2 targets".into());
    }
    for name in PARTS {
        if module[name].trim().is_empty() {
            return Err(format!("{name} is empty").into());
        }
    }
    let mut names = Vec::new();
    for line in module["api.txt"].lines() {
        let valid = line.strip_prefix("poly_").is_some_and(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        });
        if !valid || names.contains(&line) {
            return Err(format!("invalid or duplicate ABI symbol: {line:?}").into());
        }
        names.push(line);
    }
    Ok(names)
}
