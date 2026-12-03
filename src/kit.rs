//! Kit modules: library modules that ship inside poly. A project module lists one in `uses`
//! (`"uses": ["poly-keys"]`) and it is compiled into every profile that reaches it, like any
//! library. Their sources live in kit/*.poly in the poly repository, one member per platform:
//! apple.swift (macOS and iOS), windows.cs (WinUI) and linux.rs (GTK4).
use crate::module::Module;

macro_rules! kit {
    ($id:literal, $dir:literal, $summary:literal) => {
        (
            $id,
            $summary,
            [
                (
                    "module.json",
                    include_str!(concat!("../kit/", $dir, "/module.json")),
                ),
                (
                    "apple.swift",
                    include_str!(concat!("../kit/", $dir, "/apple.swift")),
                ),
                (
                    "windows.cs",
                    include_str!(concat!("../kit/", $dir, "/windows.cs")),
                ),
                (
                    "linux.rs",
                    include_str!(concat!("../kit/", $dir, "/linux.rs")),
                ),
            ],
        )
    };
}

type Kit = (
    &'static str,
    &'static str,
    [(&'static str, &'static str); 4],
);

const KITS: [Kit; 4] = [
    kit!(
        "poly-verify",
        "Verify.poly",
        "headless runs: --snapshot, --check, POLY_OPEN tokens, isolated settings, no network"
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
    kit!(
        "poly-platform",
        "Platform.poly",
        "per-app settings, a credential store, the system browser with a loopback callback"
    ),
];

pub fn names() -> Vec<&'static str> {
    KITS.iter().map(|k| k.0).collect()
}

pub fn summaries() -> impl Iterator<Item = (&'static str, &'static str)> {
    KITS.iter().map(|k| (k.0, k.1))
}

pub fn module(name: &str) -> Option<Module> {
    let (_, _, members) = KITS.iter().find(|k| k.0 == name)?;
    Some(
        members
            .iter()
            .map(|(m, text)| (m.to_string(), text.to_string()))
            .collect(),
    )
}
