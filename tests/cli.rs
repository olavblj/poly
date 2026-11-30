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
