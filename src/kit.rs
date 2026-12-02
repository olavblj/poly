//! Kit modules: library modules that ship inside poly. A project module lists one in `uses`
//! (`"uses": ["poly-keys"]`) and it is compiled into every profile that reaches it, like any
//! library. Their sources live in kit/*.poly in the poly repository.
use crate::module::Module;

macro_rules! kit {
    ($id:literal, $dir:literal, $summary:literal) => {
        (
            $id,
            $summary,
            include_str!(concat!("../kit/", $dir, "/module.json")),
            include_str!(concat!("../kit/", $dir, "/apple.swift")),
        )
    };
}

const KITS: [(&str, &str, &str, &str); 3] = [
    kit!(
        "poly-verify",
        "Verify.poly",
        "headless runs: --snapshot, --check, POLY_OPEN tokens, isolated defaults, no network"
    ),
    kit!(
        "poly-keys",
        "Keys.poly",
        "one prioritised keyboard router, shortcut listing and POLY_KEYS key feeding"
    ),
    kit!(
        "poly-navigation",
        "Navigation.poly",
        "one back/forward history, an Esc chain and sub-page cards over their page"
    ),
];

pub fn names() -> Vec<&'static str> {
    KITS.iter().map(|k| k.0).collect()
}

pub fn summaries() -> impl Iterator<Item = (&'static str, &'static str)> {
    KITS.iter().map(|k| (k.0, k.1))
}

pub fn module(name: &str) -> Option<Module> {
    let (_, _, json, apple) = KITS.iter().find(|k| k.0 == name)?;
    Some(Module::from([
        ("module.json".to_owned(), json.to_string()),
        ("apple.swift".to_owned(), apple.to_string()),
    ]))
}
