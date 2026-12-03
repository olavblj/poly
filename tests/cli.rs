use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "poly-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/Counter.poly");
        let dir = path.join("A.poly");
        fs::create_dir(&dir).unwrap();
        for f in fs::read_dir(src).unwrap() {
            let f = f.unwrap();
            fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
        Self(path)
    }
    fn invoke(&self, args: &[&str], ok: bool) -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_poly"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for e in fs::read_dir(root).unwrap() {
        let e = e.unwrap();
        let name = PathBuf::from(e.file_name());
        if e.path().is_dir() {
            for (p, data) in tree(&e.path()) {
                files.insert(name.join(p), data);
            }
        } else {
            files.insert(name, fs::read(e.path()).unwrap());
        }
    }
    files
}

#[test]
fn both_forms_round_trip_exact_bytes() {
    for content in ["", "a", "@test\r\n@@two\n@last", "λ\0\n\n", "\r\n"] {
        let t = Temp::new();
        fs::write(t.0.join("A.poly/spec.md"), content).unwrap();
        t.invoke(&["collapse", "A.poly", "B.poly"], true);
        t.invoke(&["expand", "B.poly", "C.poly"], true);
        t.invoke(&["collapse", "C.poly", "D.poly"], true);
        assert_eq!(tree(&t.0.join("A.poly")), tree(&t.0.join("C.poly")));
        assert_eq!(
            fs::read(t.0.join("B.poly")).unwrap(),
            fs::read(t.0.join("D.poly")).unwrap()
        );
        assert_eq!(
            t.invoke(&["read", "B.poly", "spec.md"], true).stdout,
            content.as_bytes()
        );
    }
}

#[test]
fn identical_generated_projects_and_working_core() {
    let t = Temp::new();
    t.invoke(&["collapse", "A.poly", "B.poly"], true);
    t.invoke(&["check", "B.poly"], true);
    t.invoke(&["eject", "A.poly", "one"], true);
    t.invoke(&["eject", "B.poly", "two"], true);
    assert_eq!(tree(&t.0.join("one")), tree(&t.0.join("two")));
    let packed = fs::read_to_string(t.0.join("B.poly")).unwrap();
    let map = fs::read_to_string(t.0.join("one/source-map.tsv")).unwrap();
    for row in map.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let first: usize = fields[2].parse().unwrap();
        assert_eq!(
            packed.lines().nth(first - 2).unwrap(),
            format!("@{}", fields[1])
        );
        assert_eq!(
            fs::read(t.0.join("one").join(fields[0])).unwrap(),
            fs::read(t.0.join("A.poly").join(fields[1])).unwrap()
        );
    }
    assert!(Command::new(env!("CARGO"))
        .args(["test", "--locked", "--offline"])
        .current_dir(t.0.join("one/core"))
        .status()
        .unwrap()
        .success());
}

#[test]
fn rejects_invalid_modules_and_preserves_existing_paths() {
    let t = Temp::new();
    t.invoke(&["eject", "A.poly", "A.poly/nested"], false);
    t.invoke(&["collapse", "A.poly", "A.poly"], false);
    fs::write(t.0.join("existing.poly"), "mine").unwrap();
    t.invoke(&["collapse", "A.poly", "existing.poly"], false);
    assert_eq!(
        fs::read_to_string(t.0.join("existing.poly")).unwrap(),
        "mine"
    );
    t.invoke(&["expand", "existing.poly", "out.poly"], false);
    fs::write(t.0.join("A.poly/api.txt"), "poly_a\npoly_a\n").unwrap();
    t.invoke(&["check", "A.poly"], false);
    t.invoke(&["eject", "A.poly", "out"], false);
    assert!(!t.0.join("out").exists());
    fs::write(t.0.join("A.poly/api.txt"), "poly_a;\n").unwrap();
    t.invoke(&["check", "A.poly"], false);
    fs::write(t.0.join("A.poly/extra"), "").unwrap();
    t.invoke(&["collapse", "A.poly", "new.poly"], false);
    fs::remove_file(t.0.join("A.poly/extra")).unwrap();
    fs::remove_file(t.0.join("A.poly/core.rs")).unwrap();
    t.invoke(&["read", "A.poly"], false);
}

#[test]
fn rejects_noncanonical_envelopes() {
    let t = Temp::new();
    let data = String::from_utf8(t.invoke(&["read", "A.poly"], true).stdout).unwrap();
    for invalid in [
        data.replacen("poly 1", "poly 2", 1),
        data.replace("@core.rs\n", "@tests.rs\n"),
        format!("{data}@extra\n"),
        data.trim_end().to_owned(),
    ] {
        fs::write(t.0.join("invalid.poly"), invalid).unwrap();
        t.invoke(&["check", "invalid.poly"], false);
    }
}

#[test]
fn project_checks_reachable_views_and_adapter_contracts() {
    use serde_json::{json, Value};
    let t = Temp::new();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/catalog");
    let dir = t.0.join("Bookmarks.poly");
    fs::create_dir(&dir).unwrap();
    for file in fs::read_dir(fixture.join("Bookmarks.poly")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.join(file.file_name())).unwrap();
    }
    let mut base: Value =
        serde_json::from_slice(&fs::read(fixture.join("poly.json")).unwrap()).unwrap();
    base["support"] = json!([]);
    let manifest = t.0.join("poly.json");
    let write = |cfg: &Value| fs::write(&manifest, serde_json::to_vec(cfg).unwrap()).unwrap();
    write(&base);
    t.invoke(&["check", "poly.json"], true);
    t.invoke(&["eject", "poly.json", "Bookmarks.poly/nested"], false);
    assert!(!dir.join("nested").exists());
    t.invoke(&["eject", "poly.json", "dir-output"], true);
    t.invoke(&["collapse", "Bookmarks.poly", "Packed.poly"], true);
    t.invoke(&["expand", "Packed.poly", "Expanded.poly"], true);
    assert_eq!(tree(&dir), tree(&t.0.join("Expanded.poly")));
    base["modules"]["bookmarks"] = json!("Packed.poly");
    write(&base);
    t.invoke(&["eject", "poly.json", "packed-output"], true);
    assert_eq!(
        tree(&t.0.join("dir-output")),
        tree(&t.0.join("packed-output"))
    );
    for (field, value, message) in [
        (
            "/profiles/mac/target",
            json!("linux"),
            "mac -> bookmarks: missing linux.rs",
        ),
        (
            "/profiles/web/bindings/bookmarks",
            json!("sqlite"),
            "incompatible adapter",
        ),
        (
            "/profiles/mac/bindings/bookmarks",
            json!("http-catalog"),
            "incompatible adapter",
        ),
        (
            "/profiles/mac/bindings/catalog",
            json!("unknown"),
            "unknown adapter",
        ),
        (
            "/profiles/mac/bindings",
            json!({"bookmarks":"sqlite"}),
            "missing binding for catalog",
        ),
        ("/profiles/mac/entries", json!(["absent"]), "unknown entry"),
        (
            "/profiles/web/host",
            json!("browser"),
            "incompatible adapter",
        ),
        ("/support", json!(["../escape"]), "invalid support path"),
    ] {
        let mut invalid = base.clone();
        *invalid.pointer_mut(field).unwrap() = value;
        write(&invalid);
        let err = t
            .invoke(&["eject", "poly.json", "invalid-output"], false)
            .stderr;
        assert!(
            String::from_utf8_lossy(&err).contains(message),
            "{field}: {}",
            String::from_utf8_lossy(&err)
        );
        assert!(!t.0.join("invalid-output").exists());
    }
}

/// A three-feature desktop-style project: two entries sharing a library module, a support
/// directory with a cache folder, and a build command that leaves a product behind.
fn multi_feature(t: &Temp) -> serde_json::Value {
    use serde_json::json;
    for (dir, json, view) in [
        (
            "Home.poly",
            r#"{"requires":["store"],"uses":["kit"]}"#,
            "home",
        ),
        ("Inbox.poly", r#"{"requires":[],"uses":["kit"]}"#, "inbox"),
        ("Kit.poly", r#"{"requires":["store"]}"#, "kit"),
    ] {
        fs::create_dir(t.0.join(dir)).unwrap();
        fs::write(t.0.join(dir).join("module.json"), json).unwrap();
        fs::write(t.0.join(dir).join("web.html"), format!("<p>{view}</p>\n")).unwrap();
    }
    fs::create_dir_all(t.0.join("host/src")).unwrap();
    fs::create_dir_all(t.0.join("host/target/debug")).unwrap();
    fs::write(t.0.join("host/target/CACHEDIR.TAG"), "Signature").unwrap();
    fs::write(t.0.join("host/target/debug/big"), "cache").unwrap();
    fs::write(t.0.join("host/.DS_Store"), "x").unwrap();
    fs::write(t.0.join("host/src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(t.0.join("host/src/extra.rs"), "\n").unwrap();
    fs::write(
        t.0.join("build.sh"),
        "echo built >> product.txt\nls web > web-files.txt\n",
    )
    .unwrap();
    json!({
        "version": 1,
        "modules": {"home": "Home.poly", "inbox": "Inbox.poly", "kit": "Kit.poly"},
        "adapters": {"memory": {"provides": "store", "hosts": ["browser"]}},
        "profiles": {"web": {
            "target": "web", "host": "browser",
            "entries": ["home", "inbox"],
            "bindings": {"store": "memory"},
            "build": ["sh", "support/build.sh"]
        }},
        "support": ["build.sh", "host/"]
    })
}

#[test]
fn project_compiles_libraries_under_unique_names_and_copies_support_directories() {
    let t = Temp::new();
    let manifest = multi_feature(&t);
    fs::write(t.0.join("poly.json"), manifest.to_string()).unwrap();
    let out = t.invoke(&["check", "poly.json"], true).stdout;
    assert!(
        String::from_utf8_lossy(&out).contains("web: 2 entries + 1 library"),
        "{}",
        String::from_utf8_lossy(&out)
    );
    t.invoke(&["eject", "poly.json", "src"], true);
    let files: Vec<_> = tree(&t.0.join("src")).into_keys().collect();
    let expected: Vec<PathBuf> = [
        "support/build.sh",
        "support/host/src/extra.rs",
        "support/host/src/main.rs",
        "web/home.html",
        "web/inbox.html",
        "web/kit.html",
        "web/profile.json",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    assert_eq!(files, expected);
    let profile: serde_json::Value =
        serde_json::from_slice(&fs::read(t.0.join("src/web/profile.json")).unwrap()).unwrap();
    assert_eq!(profile["libraries"], serde_json::json!(["kit"]));
    // An ejected tree is an independent project: it is never a build target.
    t.invoke(&["build", "poly.json", "web", "src"], false);
}

#[test]
fn project_reports_missing_reachable_views_and_bad_support() {
    use serde_json::json;
    let t = Temp::new();
    let base = multi_feature(&t);
    let check = |cfg: &serde_json::Value, message: &str| {
        fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
        let err = t.invoke(&["check", "poly.json"], false).stderr;
        let err = String::from_utf8_lossy(&err);
        assert!(err.contains(message), "expected {message:?} in {err}");
    };
    fs::remove_file(t.0.join("Kit.poly/web.html")).unwrap();
    check(&base, "web -> home -> kit: missing web.html");
    fs::write(t.0.join("Kit.poly/web.html"), "kit\n").unwrap();
    fs::write(t.0.join("Kit.poly/module.json"), r#"{"requires":["mail"]}"#).unwrap();
    check(&base, "web -> home -> kit: missing binding for mail");
    fs::write(
        t.0.join("Kit.poly/module.json"),
        r#"{"requires":[],"uses":["nope"]}"#,
    )
    .unwrap();
    check(&base, "kit/module.json: uses unknown module nope");
    // A library that uses its user back is fine: each module is compiled once.
    fs::write(
        t.0.join("Kit.poly/module.json"),
        r#"{"requires":[],"uses":["home"]}"#,
    )
    .unwrap();
    fs::write(t.0.join("poly.json"), base.to_string()).unwrap();
    t.invoke(&["check", "poly.json"], true);
    fs::write(t.0.join("Kit.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    let mut other = base.clone();
    other["profiles"]["web"]["entries"] = json!(["inbox"]);
    check(
        &other,
        "web: unused binding store (no reachable module requires it)",
    );
    let mut missing = base.clone();
    missing["support"] = json!(["host/src/gone.rs"]);
    check(&missing, "support path host/src/gone.rs");
    let mut twice = base.clone();
    twice["support"] = json!(["host", "host/src/main.rs"]);
    check(&twice, "support file host/src/main.rs is listed twice");
    let mut escape = base;
    escape["support"] = json!(["../escape"]);
    check(&escape, "invalid support path ../escape");
}

#[test]
fn project_rebuilds_in_place_and_keeps_build_products() {
    let t = Temp::new();
    fs::write(t.0.join("poly.json"), multi_feature(&t).to_string()).unwrap();
    t.invoke(&["build", "poly.json", "web", "out"], true);
    assert_eq!(
        fs::read_to_string(t.0.join("out/product.txt")).unwrap(),
        "built\n"
    );
    assert!(t.0.join("out/.poly-output").exists());
    let kept = fs::metadata(t.0.join("out/web/inbox.html"))
        .unwrap()
        .modified()
        .unwrap();
    // Change one view (and so profile.json), drop the library, rebuild into the same folder (manifest defaulted).
    fs::write(t.0.join("Home.poly/web.html"), "<p>home 2</p>\n").unwrap();
    fs::write(
        t.0.join("Home.poly/module.json"),
        r#"{"requires":["store"]}"#,
    )
    .unwrap();
    fs::write(t.0.join("Inbox.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    let err = t.invoke(&["build", "web", "out"], true).stderr;
    assert!(
        String::from_utf8_lossy(&err).contains("2 written, 1 removed"),
        "{}",
        String::from_utf8_lossy(&err)
    );
    assert_eq!(
        fs::read_to_string(t.0.join("out/product.txt")).unwrap(),
        "built\nbuilt\n"
    );
    assert_eq!(
        fs::read_to_string(t.0.join("out/web/home.html")).unwrap(),
        "<p>home 2</p>\n"
    );
    assert!(!t.0.join("out/web/kit.html").exists());
    assert_eq!(
        fs::metadata(t.0.join("out/web/inbox.html"))
            .unwrap()
            .modified()
            .unwrap(),
        kept
    );
    // Hand edits in the output block the update and survive it.
    fs::write(t.0.join("out/web/home.html"), "patched").unwrap();
    let err = t.invoke(&["build", "web", "out"], false).stderr;
    assert!(String::from_utf8_lossy(&err).contains("web/home.html"));
    assert_eq!(
        fs::read_to_string(t.0.join("out/web/home.html")).unwrap(),
        "patched"
    );
    // Existing folders poly did not create are refused untouched; empty ones are fine.
    fs::create_dir(t.0.join("mine")).unwrap();
    fs::write(t.0.join("mine/notes"), "keep").unwrap();
    t.invoke(&["build", "web", "mine"], false);
    assert_eq!(tree(&t.0.join("mine")).len(), 1);
    fs::create_dir(t.0.join("empty")).unwrap();
    t.invoke(&["build", "web", "empty"], true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = t.0.join("tool.sh");
        fs::write(&script, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let mut cfg = multi_feature_manifest_with(&t, "tool.sh");
        cfg["profiles"]["web"]["build"] = serde_json::json!(["support/tool.sh"]);
        fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
        t.invoke(&["build", "web", "exec"], true);
        let mode = fs::metadata(t.0.join("exec/support/tool.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }
}

#[cfg(unix)]
fn multi_feature_manifest_with(t: &Temp, extra: &str) -> serde_json::Value {
    let mut cfg: serde_json::Value =
        serde_json::from_slice(&fs::read(t.0.join("poly.json")).unwrap()).unwrap();
    cfg["support"].as_array_mut().unwrap().push(extra.into());
    cfg
}

#[test]
fn project_discovers_modules_and_expands_entry_and_support_patterns() {
    use serde_json::json;
    let t = Temp::new();
    let mut cfg = multi_feature(&t);
    fs::remove_dir_all(t.0.join("A.poly")).unwrap();
    fs::rename(t.0.join("Inbox.poly"), t.0.join("MailInbox.poly")).unwrap();
    fs::create_dir_all(t.0.join("assets/fonts")).unwrap();
    fs::write(t.0.join("assets/fonts/A.ttf"), "a").unwrap();
    fs::write(t.0.join("assets/fonts/notes.txt"), "n").unwrap();
    // No modules list: every *.poly next to poly.json, ids from file names.
    cfg.as_object_mut().unwrap().remove("modules");
    cfg["profiles"]["web"]["entries"] = json!(["*"]);
    cfg["support"] = json!(["build.sh", "host/src/**/*.rs", "assets/fonts/*.ttf"]);
    let write =
        |cfg: &serde_json::Value| fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
    write(&cfg);
    let out = t.invoke(&["check"], true);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("web: 2 entries + 1 library"), "{stdout}");
    t.invoke(&["eject", "poly.json", "src"], true);
    let files: Vec<_> = tree(&t.0.join("src")).into_keys().collect();
    let expected: Vec<PathBuf> = [
        "support/assets/fonts/A.ttf",
        "support/build.sh",
        "support/host/src/extra.rs",
        "support/host/src/main.rs",
        "web/home.html",
        "web/kit.html",
        "web/mail-inbox.html",
        "web/profile.json",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    assert_eq!(files, expected);
    let profile: serde_json::Value =
        serde_json::from_slice(&fs::read(t.0.join("src/web/profile.json")).unwrap()).unwrap();
    assert_eq!(profile["entries"], json!(["home", "mail-inbox"]));
    assert_eq!(profile["libraries"], json!(["kit"]));
    // A new feature directory is picked up without touching poly.json.
    fs::create_dir(t.0.join("Zed.poly")).unwrap();
    fs::write(t.0.join("Zed.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    let err = t.invoke(&["check"], false).stderr;
    assert!(String::from_utf8_lossy(&err).contains("web -> zed: missing web.html"));
    // Exclusions, and a note for modules no profile compiles.
    cfg["profiles"]["web"]["entries"] = json!(["*", "!zed"]);
    write(&cfg);
    let out = t.invoke(&["check"], true);
    assert!(String::from_utf8_lossy(&out.stderr)
        .contains("module zed is not compiled into any profile"));
    let check_err = |cfg: &serde_json::Value, message: &str| {
        write(cfg);
        let err = t.invoke(&["check"], false).stderr;
        let err = String::from_utf8_lossy(&err);
        assert!(err.contains(message), "expected {message:?} in {err}");
    };
    let mut bad = cfg.clone();
    bad["profiles"]["web"]["entries"] = json!(["*", "!nothing"]);
    check_err(&bad, "web: exclusion !nothing matches no entry");
    bad["profiles"]["web"]["entries"] = json!(["x*"]);
    check_err(&bad, "web: entry pattern x* matches no feature");
    bad = cfg.clone();
    bad["support"] = json!(["fonts/*.otf"]);
    check_err(&bad, "support pattern fonts/*.otf matches nothing");
    bad = cfg.clone();
    bad["modules"] = json!(["features/*.poly"]);
    check_err(
        &bad,
        "module pattern features/*.poly matches no .poly module",
    );
    fs::create_dir(t.0.join("mail_inbox.poly")).unwrap();
    check_err(&cfg, "both have the id mail-inbox");
    fs::remove_dir(t.0.join("mail_inbox.poly")).unwrap();
    // Explicit modules maps keep working, and a module list can point into folders.
    fs::create_dir(t.0.join("features")).unwrap();
    fs::rename(t.0.join("Zed.poly"), t.0.join("features/Zed.poly")).unwrap();
    fs::write(t.0.join("features/Zed.poly/web.html"), "z\n").unwrap();
    let mut nested = cfg.clone();
    nested["modules"] = json!(["*.poly", "features/*.poly"]);
    nested["profiles"]["web"]["entries"] = json!(["*"]);
    write(&nested);
    let out = t.invoke(&["check"], true);
    assert!(String::from_utf8_lossy(&out.stdout).contains("web: 3 entries + 1 library"));
}

/// One SwiftUI source for macOS and iOS, kit modules, and what a build command is told.
#[test]
fn apple_targets_share_swift_and_use_kit_modules() {
    use serde_json::json;
    let t = Temp::new();
    fs::remove_dir_all(t.0.join("A.poly")).unwrap();
    for (dir, json, files) in [
        (
            "App.poly",
            r#"{"requires":[],"uses":["poly-navigation"]}"#,
            vec![("apple.swift", "// app\n")],
        ),
        (
            "Mac.poly",
            r#"{"requires":[]}"#,
            vec![("macos.swift", "// mac\n"), ("ios.swift", "// ios\n")],
        ),
    ] {
        fs::create_dir(t.0.join(dir)).unwrap();
        fs::write(t.0.join(dir).join("module.json"), json).unwrap();
        for (name, body) in files {
            fs::write(t.0.join(dir).join(name), body).unwrap();
        }
    }
    let build = [
        "sh",
        "-c",
        "echo $POLY_BUILD_MODE $POLY_PROFILE $POLY_TARGET > built.txt",
    ];
    let mut cfg = json!({
        "version": 1,
        "adapters": {},
        "profiles": {
            "mac": {"target": "macos", "host": "desktop", "entries": ["*"], "bindings": {}, "build": build},
            "phone": {"target": "ios", "host": "mobile", "entries": ["*"], "bindings": {}, "build": build}
        }
    });
    let write =
        |cfg: &serde_json::Value| fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
    write(&cfg);
    let out = t.invoke(&["check"], true).stdout;
    assert!(
        String::from_utf8_lossy(&out).contains("mac: 2 entries + 3 libraries"),
        "{}",
        String::from_utf8_lossy(&out)
    );
    t.invoke(&["eject", "poly.json", "src"], true);
    let files: Vec<_> = tree(&t.0.join("src")).into_keys().collect();
    for f in [
        "mac/app.swift",
        "mac/mac.swift",
        "mac/poly-keys.swift",
        "mac/poly-navigation.swift",
        "mac/poly-verify.swift",
        "mac/swift-output-file-map.json",
        "phone/app.swift",
        "phone/mac.swift",
    ] {
        assert!(files.contains(&PathBuf::from(f)), "{f} in {files:?}");
    }
    assert_eq!(
        fs::read_to_string(t.0.join("src/phone/mac.swift")).unwrap(),
        "// ios\n"
    );
    assert_eq!(
        fs::read_to_string(t.0.join("src/phone/app.swift")).unwrap(),
        "// app\n"
    );
    let map: serde_json::Value =
        serde_json::from_slice(&fs::read(t.0.join("src/mac/swift-output-file-map.json")).unwrap())
            .unwrap();
    assert_eq!(map["poly-keys.swift"]["object"], ".build/poly-keys.o");
    let kit =
        String::from_utf8(t.invoke(&["kit", "poly-keys", "apple.swift"], true).stdout).unwrap();
    assert_eq!(
        fs::read_to_string(t.0.join("src/mac/poly-keys.swift")).unwrap(),
        kit
    );
    // A build is told its mode, profile and target.
    if cfg!(target_os = "macos") {
        t.invoke(&["build", "phone", "out"], true);
        assert_eq!(
            fs::read_to_string(t.0.join("out/built.txt")).unwrap(),
            "debug phone ios\n"
        );
        t.invoke(&["build", "mac", "out", "--release"], true);
        assert_eq!(
            fs::read_to_string(t.0.join("out/built.txt")).unwrap(),
            "release mac macos\n"
        );
    }
    let check_err = |cfg: &serde_json::Value, message: &str| {
        write(cfg);
        let err = t.invoke(&["check"], false).stderr;
        let err = String::from_utf8_lossy(&err);
        assert!(err.contains(message), "expected {message:?} in {err}");
    };
    fs::write(t.0.join("Mac.poly/apple.swift"), "// both\n").unwrap();
    check_err(
        &cfg,
        "mac -> mac: both macos.swift and apple.swift are present",
    );
    fs::remove_file(t.0.join("Mac.poly/apple.swift")).unwrap();
    fs::remove_file(t.0.join("Mac.poly/ios.swift")).unwrap();
    check_err(&cfg, "phone -> mac: missing ios.swift (or apple.swift)");
    fs::write(t.0.join("Mac.poly/ios.swift"), "// ios\n").unwrap();
    cfg["profiles"]["phone"]["host"] = json!("desktop");
    check_err(&cfg, "phone: incompatible target and host");
    cfg["profiles"]["phone"]["host"] = json!("mobile");
    fs::write(
        t.0.join("App.poly/module.json"),
        r#"{"requires":[],"uses":["poly-nope"]}"#,
    )
    .unwrap();
    check_err(
        &cfg,
        "unknown kit module poly-nope (available: poly-verify, poly-keys, poly-navigation, poly-platform)",
    );
    fs::write(t.0.join("App.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    fs::create_dir(t.0.join("poly-mine.poly")).unwrap();
    fs::write(t.0.join("poly-mine.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    check_err(&cfg, "ids starting with poly- are reserved");
    let list = String::from_utf8(t.invoke(&["kit"], true).stdout).unwrap();
    assert!(list.contains("poly-verify") && list.contains("poly-navigation"));
}

/// Compiles the kit modules with their logic tests and runs them (macOS with Xcode only).
#[test]
#[cfg(target_os = "macos")]
fn kit_modules_compile_and_pass_their_tests() {
    if Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .map_or(true, |o| !o.status.success())
    {
        eprintln!("skipped: no swiftc");
        return;
    }
    let t = Temp::new();
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("kit");
    let src = t.0.join("kit");
    fs::create_dir(&src).unwrap();
    for name in ["Verify", "Keys", "Navigation", "Platform"] {
        fs::copy(
            kit.join(format!("{name}.poly/apple.swift")),
            src.join(format!("poly-{}.swift", name.to_lowercase())),
        )
        .unwrap();
    }
    fs::copy(kit.join("tests/main.swift"), src.join("main.swift")).unwrap();
    let mut files: Vec<_> = fs::read_dir(&src)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let bin = t.0.join("kit-tests");
    let out = Command::new("xcrun")
        .arg("swiftc")
        .arg("-module-cache-path")
        .arg(t.0.join("cache"))
        .arg("-parse-as-library")
        .args(&files)
        .arg("-o")
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&bin).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
}

/// Tokens become code per target; a Linux profile gets a crate root; kits ship every platform.
#[test]
fn tokens_kits_and_rust_crate_roots_for_every_desktop() {
    use serde_json::json;
    let t = Temp::new();
    fs::remove_dir_all(t.0.join("A.poly")).unwrap();
    fs::create_dir(t.0.join("Home.poly")).unwrap();
    fs::write(
        t.0.join("Home.poly/module.json"),
        r#"{"requires":[],"uses":["poly-platform"]}"#,
    )
    .unwrap();
    for (member, body) in [
        ("apple.swift", "// a\n"),
        ("windows.cs", "// w\n"),
        ("linux.rs", "// l\n"),
    ] {
        fs::write(t.0.join("Home.poly").join(member), body).unwrap();
    }
    // Kits have no web member: the web profile shows its own page.
    fs::create_dir(t.0.join("Page.poly")).unwrap();
    fs::write(t.0.join("Page.poly/module.json"), r#"{"requires":[]}"#).unwrap();
    fs::write(t.0.join("Page.poly/web.html"), "<p>w</p>\n").unwrap();
    fs::write(
        t.0.join("tokens.json"),
        r##"{"colors":{"ink":{"light":"#111111","dark":"#EEEEEE"}},"type":{"title":{"size":20,"weight":"bold"}},"radius":{"card":8},"space":{"m":8}}"##,
    )
    .unwrap();
    let profile = |target: &str, host: &str| {
        let entry = if target == "web" { "page" } else { "home" };
        json!({"target": target, "host": host, "entries": [entry], "bindings": {}})
    };
    let mut cfg = json!({
        "version": 1,
        "tokens": "tokens.json",
        "adapters": {},
        "profiles": {
            "mac": profile("macos", "desktop"),
            "win": profile("windows", "desktop"),
            "gtk": profile("linux", "desktop"),
            "site": profile("web", "browser")
        }
    });
    fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
    t.invoke(&["eject", "poly.json", "out"], true);
    let read = |p: &str| fs::read_to_string(t.0.join("out").join(p)).unwrap();
    assert!(read("mac/poly-tokens.swift")
        .contains("static let ink = Color(tokenLight: 0x111111FF, dark: 0xEEEEEEFF)"));
    assert!(read("win/poly-tokens.cs").contains("light[\"TokenInk\"]"));
    assert!(read("gtk/poly-tokens.rs").contains("pub const RADIUS_CARD: i32 = 8;"));
    assert!(read("site/poly-tokens.css").contains("--ink: #111111;"));
    assert!(read("mac/swift-output-file-map.json").contains("poly-tokens.swift"));
    let modules = read("gtk/poly_modules.rs");
    for m in ["home", "poly_platform", "poly_verify", "poly_tokens"] {
        assert!(
            modules.contains(&format!("pub mod {m};")),
            "{m} in {modules}"
        );
    }
    assert!(read("win/poly-platform.cs").contains("public static class PolyCredentials"));
    assert!(read("gtk/poly-platform.rs").contains("pub mod credentials"));
    assert!(read("mac/poly-platform.swift").contains("public enum PolyCredentials"));
    assert!(!t.0.join("out/site/poly-platform.html").exists());
    cfg["tokens"] = json!("missing.json");
    fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
    let err = t.invoke(&["check"], false).stderr;
    assert!(String::from_utf8_lossy(&err).contains("tokens missing.json"));
    fs::write(t.0.join("bad.json"), r#"{"colors":{"ink":"blue"}}"#).unwrap();
    cfg["tokens"] = json!("bad.json");
    fs::write(t.0.join("poly.json"), cfg.to_string()).unwrap();
    let err = t.invoke(&["check"], false).stderr;
    assert!(String::from_utf8_lossy(&err).contains("bad.json: colors.ink"));
}
