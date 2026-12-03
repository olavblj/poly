use crate::{kit, module, tokens::Tokens, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Display,
    fs, io,
    path::{Component, Path, PathBuf},
};

type Map<T> = BTreeMap<String, T>;

/// Written into every `poly build` output; lists the files poly owns there.
pub const MARKER: &str = ".poly-output";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    #[serde(default)]
    support: Vec<String>,
    #[serde(default)]
    modules: Modules,
    /// Design tokens (colours, type, radii, spacing) generated as poly-tokens.EXT per profile.
    #[serde(default)]
    tokens: Option<String>,
    adapters: Map<Adapter>,
    profiles: Map<Profile>,
}

/// Either an explicit `{"id": "Path.poly"}` map or glob patterns that discover modules, with
/// ids derived from file names (`DeliveryPage.poly` -> `delivery-page`).
#[derive(Deserialize)]
#[serde(untagged)]
enum Modules {
    Named(Map<String>),
    Discover(Vec<String>),
}

impl Default for Modules {
    fn default() -> Self {
        Self::Discover(vec!["*.poly".into()])
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adapter {
    provides: String,
    hosts: Vec<Host>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Host {
    Desktop,
    Mobile,
    Server,
    Browser,
}

#[derive(Deserialize, Serialize, Copy, Clone)]
#[serde(rename_all = "lowercase")]
enum Target {
    Macos,
    Ios,
    Linux,
    Windows,
    Web,
    Server,
}

impl Target {
    fn member(self) -> &'static str {
        match self {
            Self::Macos => "macos.swift",
            Self::Ios => "ios.swift",
            Self::Linux => "linux.rs",
            Self::Windows => "windows.cs",
            Self::Web => "web.html",
            Self::Server => "server.rs",
        }
    }
    /// Source shared by several targets: SwiftUI code for macOS and iOS.
    fn shared(self) -> Option<&'static str> {
        matches!(self, Self::Macos | Self::Ios).then_some("apple.swift")
    }
    /// Extension of the emitted `PROFILE/MODULE.EXT` file.
    fn extension(self) -> &'static str {
        self.member().split_once('.').unwrap().1
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    build: Vec<String>,
    target: Target,
    host: Host,
    entries: Vec<String>,
    bindings: Map<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    requires: Vec<String>,
    #[serde(default)]
    uses: Vec<String>,
}

#[derive(Serialize)]
struct Emitted<'a> {
    #[serde(flatten)]
    profile: &'a Profile,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    libraries: Vec<&'a str>,
}

pub struct Resolved {
    profile: Profile,
    /// Every module compiled into this profile, dependencies before their users.
    order: Vec<String>,
    views: Map<String>,
}
pub struct Plan {
    pub profiles: Map<Resolved>,
    /// Modules no profile compiles, usually a feature someone forgot to add.
    pub unused: Vec<String>,
    sources: Vec<PathBuf>,
    support: Map<File>,
    tokens: Option<Tokens>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct File {
    bytes: Vec<u8>,
    executable: bool,
}

fn id(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(s, "aux" | "nul" | "con" | "prn")
        && !(s.len() == 4
            && (s.starts_with("com") || s.starts_with("lpt"))
            && s.as_bytes()[3].is_ascii_digit())
}

fn at<T>(result: io::Result<T>, what: impl Display) -> Result<T> {
    result.map_err(|e| format!("{what}: {e}").into())
}

fn relative(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains('\\')
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn executable(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

fn pattern(s: &str) -> bool {
    s.contains(['*', '?'])
}

/// Matches one name against a pattern where `*` is any run of characters and `?` one character.
fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ni;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// A directory poly never descends into: caches (CACHEDIR.TAG, e.g. Cargo's target/) and build
/// outputs (.poly-output).
fn skipped(dir: &Path) -> bool {
    dir.is_dir() && (dir.join("CACHEDIR.TAG").exists() || dir.join(MARKER).exists())
}

fn listing(root: &Path, rel: &str) -> Result<Vec<String>> {
    let dir = if rel.is_empty() {
        root.to_owned()
    } else {
        root.join(rel)
    };
    let mut names = Vec::new();
    for entry in at(fs::read_dir(&dir), format!("directory {}", dir.display()))? {
        let name = entry?.file_name();
        let name = name
            .into_string()
            .map_err(|n| format!("{rel}/{n:?} is not UTF-8"))?;
        if name.chars().any(|c| c.is_control() || c == '\\') {
            return Err(format!("{rel}/{name:?} has an unsupported name").into());
        }
        names.push(name);
    }
    names.sort();
    Ok(names)
}

/// Expands a project-relative glob (`*`, `?`, and `**` for any number of directories) into the
/// existing paths it matches. Hidden names match only a segment that starts with a dot.
fn expand(root: &Path, glob: &str) -> Result<Vec<String>> {
    fn walk(root: &Path, base: &str, segs: &[&str], out: &mut Vec<String>) -> Result<()> {
        let Some((&seg, rest)) = segs.split_first() else {
            out.push(base.to_owned());
            return Ok(());
        };
        let join = |name: &str| {
            if base.is_empty() {
                name.to_owned()
            } else {
                format!("{base}/{name}")
            }
        };
        if !base.is_empty() && !root.join(base).is_dir() {
            return Ok(());
        }
        if seg == "**" {
            walk(root, base, rest, out)?;
            for name in listing(root, base)? {
                let child = join(&name);
                if !name.starts_with('.')
                    && root.join(&child).is_dir()
                    && !skipped(&root.join(&child))
                {
                    walk(root, &child, segs, out)?;
                }
            }
            return Ok(());
        }
        if !pattern(seg) {
            let child = join(seg);
            if root.join(&child).exists() {
                walk(root, &child, rest, out)?;
            }
            return Ok(());
        }
        for name in listing(root, base)? {
            let child = join(&name);
            if (name.starts_with('.') && !seg.starts_with('.')) || skipped(&root.join(&child)) {
                continue;
            }
            if matches(seg, &name) {
                walk(root, &child, rest, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", &glob.split('/').collect::<Vec<_>>(), &mut out)?;
    out.sort();
    out.dedup();
    Ok(out)
}

/// `DeliveryPage.poly` -> `delivery-page`, `HTTPCache.poly` -> `http-cache`.
fn derive_id(stem: &str) -> String {
    let chars: Vec<char> = stem.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower)
            {
                out.push('-');
            }
        }
        out.push(if c == '_' {
            '-'
        } else {
            c.to_ascii_lowercase()
        });
    }
    out
}

/// Copies one support entry. A directory is copied recursively, skipping hidden entries, cache
/// directories (those with a CACHEDIR.TAG, such as Cargo's target/) and earlier build outputs.
fn add_support(root: &Path, rel: &str, listed: &str, out: &mut Map<File>) -> Result<()> {
    let path = root.join(rel);
    let real = at(path.canonicalize(), format!("support path {rel}"))?;
    if !real.starts_with(root) {
        return Err(format!("support path {rel} leaves the project").into());
    }
    let meta = at(fs::metadata(&path), format!("support path {rel}"))?;
    if meta.is_file() {
        let bytes = at(fs::read(&path), format!("support path {rel}"))?;
        let file = File {
            bytes,
            executable: executable(&meta),
        };
        if out.insert(rel.to_owned(), file).is_some() {
            return Err(
                format!("support file {rel} is listed twice (again under {listed})").into(),
            );
        }
        return Ok(());
    }
    if !meta.is_dir() {
        return Err(format!("support path {rel} is not a file or directory").into());
    }
    for name in listing(root, rel)? {
        let child = format!("{rel}/{name}");
        if name.starts_with('.') || skipped(&root.join(&child)) {
            continue;
        }
        add_support(root, &child, listed, out)?;
    }
    Ok(())
}

/// Expands a profile's entry list: plain ids are kept in order, `*`/`?` patterns add every
/// matching non-library module (sorted), and `!pattern` removes matches.
fn select<T>(
    profile: &str,
    items: &[String],
    modules: &Map<T>,
    libraries: &BTreeSet<&str>,
) -> Result<Vec<String>> {
    let mut entries: Vec<String> = Vec::new();
    let mut excluded = Vec::new();
    for item in items {
        if let Some(glob) = item.strip_prefix('!') {
            excluded.push(glob);
        } else if pattern(item) {
            let found: Vec<_> = modules
                .keys()
                .filter(|m| matches(item, m) && !libraries.contains(m.as_str()))
                .collect();
            if found.is_empty() {
                return Err(format!("{profile}: entry pattern {item} matches no feature").into());
            }
            for m in found {
                if !entries.contains(m) {
                    entries.push(m.clone());
                }
            }
        } else {
            entries.push(item.clone());
        }
    }
    for glob in excluded {
        let before = entries.len();
        entries.retain(|e| !matches(glob, e));
        if entries.len() == before {
            return Err(format!("{profile}: exclusion !{glob} matches no entry").into());
        }
    }
    Ok(entries)
}

pub fn resolve(path: &Path) -> Result<Plan> {
    let bytes = at(fs::read(path), path.display())?;
    let project: Project =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if project.version != 1 || project.profiles.is_empty() {
        return Err("expected project version 1 with profiles".into());
    }
    let root = path.canonicalize()?.parent().unwrap().to_owned();
    let mut support = Map::new();
    for listed in project.support {
        let rel = listed.trim_end_matches('/');
        if !relative(rel) {
            return Err(format!("invalid support path {listed}").into());
        }
        if pattern(rel) {
            let found = expand(&root, rel)?;
            if found.is_empty() {
                return Err(format!("support pattern {listed} matches nothing").into());
            }
            for path in found {
                add_support(&root, &path, rel, &mut support)?;
            }
        } else {
            add_support(&root, rel, rel, &mut support)?;
        }
    }
    let tokens = match &project.tokens {
        None => None,
        Some(rel) => {
            if !relative(rel) {
                return Err(format!("invalid tokens path {rel}").into());
            }
            let bytes = at(fs::read(root.join(rel)), format!("tokens {rel}"))?;
            Some(Tokens::parse(&bytes, rel)?)
        }
    };
    let named = match project.modules {
        Modules::Named(named) => named,
        Modules::Discover(globs) => {
            let mut named = Map::new();
            for glob in globs {
                if !relative(&glob) {
                    return Err(format!("invalid module pattern {glob}").into());
                }
                let found: Vec<_> = expand(&root, &glob)?
                    .into_iter()
                    .filter(|p| p.ends_with(".poly"))
                    .collect();
                if found.is_empty() && glob != "*.poly" {
                    return Err(format!("module pattern {glob} matches no .poly module").into());
                }
                for rel in found {
                    let file = rel.rsplit('/').next().unwrap();
                    let derived = derive_id(file.strip_suffix(".poly").unwrap());
                    if !id(&derived) {
                        return Err(format!(
                            "cannot derive a module id from {rel}; rename it or list modules explicitly"
                        )
                        .into());
                    }
                    if let Some(other) = named.insert(derived.clone(), rel.clone()) {
                        return Err(format!(
                            "modules {other} and {rel} both have the id {derived}"
                        )
                        .into());
                    }
                }
            }
            if named.is_empty() {
                return Err(
                    "no modules: add *.poly modules next to poly.json or list them under modules"
                        .into(),
                );
            }
            named
        }
    };
    let mut modules = Map::new();
    let mut sources = Vec::new();
    for (name, rel) in named {
        if !id(&name) || !relative(&rel) {
            return Err(format!("invalid module {name}: {rel}").into());
        }
        if name.starts_with("poly-") {
            return Err(format!(
                "module {name} ({rel}): ids starting with poly- are reserved for poly's kit"
            )
            .into());
        }
        let src = root.join(&rel);
        let real = at(src.canonicalize(), format!("module {name} ({rel})"))?;
        if !real.starts_with(&root) {
            return Err(format!("module {name} ({rel}) is outside the project").into());
        }
        sources.push(real);
        let data = module::load(&src).map_err(|e| format!("module {name} ({rel}): {e}"))?;
        let descriptor = data.get("module.json").ok_or_else(|| {
            format!("module {name} ({rel}) has no module.json; configured projects need v2 modules")
        })?;
        let feature: Feature =
            serde_json::from_str(descriptor).map_err(|e| format!("{name}/module.json: {e}"))?;
        modules.insert(name, (data, feature));
    }
    // Kit modules (poly-keys, …) ship inside poly and join the project when something uses them.
    loop {
        let wanted: BTreeSet<String> = modules
            .values()
            .flat_map(|(_, f): &(module::Module, Feature)| f.uses.iter())
            .filter(|u| u.starts_with("poly-") && !modules.contains_key(*u))
            .cloned()
            .collect();
        if wanted.is_empty() {
            break;
        }
        for name in wanted {
            let Some(data) = kit::module(&name) else {
                return Err(format!(
                    "unknown kit module {name} (available: {})",
                    kit::names().join(", ")
                )
                .into());
            };
            let feature: Feature = serde_json::from_str(&data["module.json"])?;
            modules.insert(name, (data, feature));
        }
    }
    for (name, (_, feature)) in &modules {
        if let Some(missing) = feature.uses.iter().find(|u| !modules.contains_key(*u)) {
            return Err(format!("{name}/module.json: uses unknown module {missing}").into());
        }
    }
    // Modules another module uses are libraries: wildcard entries leave them out.
    let libraries: BTreeSet<&str> = modules
        .iter()
        .flat_map(|(n, (_, f))| f.uses.iter().filter(move |u| *u != n))
        .map(String::as_str)
        .collect();
    let mut profiles = Map::new();
    for (name, mut profile) in project.profiles {
        profile.entries = select(&name, &profile.entries, &modules, &libraries)?;
        if !id(&name) || name == "support" || profile.entries.is_empty() {
            return Err(format!("invalid or empty profile {name}").into());
        }
        let valid_host = match profile.target {
            Target::Web => matches!(profile.host, Host::Server | Host::Browser),
            Target::Server => profile.host == Host::Server,
            Target::Ios => profile.host == Host::Mobile,
            _ => profile.host == Host::Desktop,
        };
        if !valid_host {
            return Err(format!("{name}: incompatible target and host").into());
        }
        // Walk entries and everything they use; record how each module was reached.
        let mut order = Vec::new();
        let mut via = Map::<String>::new();
        let mut seen = BTreeSet::new();
        for entry in &profile.entries {
            if !modules.contains_key(entry) {
                return Err(format!("{name}: unknown entry {entry}").into());
            }
            if !seen.insert(entry.clone()) {
                return Err(format!("{name}: duplicate entry {entry}").into());
            }
        }
        seen.clear();
        fn visit(
            module: &str,
            chain: String,
            modules: &Map<(module::Module, Feature)>,
            seen: &mut BTreeSet<String>,
            via: &mut Map<String>,
            order: &mut Vec<String>,
        ) {
            if !seen.insert(module.to_owned()) {
                return;
            }
            for dep in &modules[module].1.uses {
                visit(dep, format!("{chain} -> {dep}"), modules, seen, via, order);
            }
            via.insert(module.to_owned(), chain);
            order.push(module.to_owned());
        }
        for entry in &profile.entries {
            visit(
                entry,
                format!("{name} -> {entry}"),
                &modules,
                &mut seen,
                &mut via,
                &mut order,
            );
        }
        let member = profile.target.member();
        let mut views = Map::new();
        let mut used = BTreeSet::new();
        for module in &order {
            let (data, feature) = &modules[module];
            let chain = &via[module];
            let present = |m: &str| data.get(m).filter(|s| !s.trim().is_empty());
            let source = match (present(member), profile.target.shared().and_then(present)) {
                (Some(own), None) => own,
                (None, Some(shared)) => shared,
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "{chain}: both {member} and {} are present; keep one",
                        profile.target.shared().unwrap()
                    )
                    .into())
                }
                (None, None) => {
                    return Err(match profile.target.shared() {
                        Some(shared) => format!("{chain}: missing {member} (or {shared})"),
                        None => format!("{chain}: missing {member}"),
                    }
                    .into())
                }
            };
            views.insert(module.clone(), source.clone());
            for port in &feature.requires {
                let binding = profile
                    .bindings
                    .get(port)
                    .ok_or_else(|| format!("{chain}: missing binding for {port}"))?;
                let adapter = project
                    .adapters
                    .get(binding)
                    .ok_or_else(|| format!("{name}: unknown adapter {binding}"))?;
                if adapter.provides != *port || !adapter.hosts.contains(&profile.host) {
                    return Err(
                        format!("{chain}: incompatible adapter {binding} for {port}").into(),
                    );
                }
                used.insert(port.clone());
            }
        }
        let unused: Vec<_> = profile
            .bindings
            .keys()
            .filter(|k| !used.contains(*k))
            .map(String::as_str)
            .collect();
        if !unused.is_empty() {
            return Err(format!(
                "{name}: unused binding {} (no reachable module requires it)",
                unused.join(", ")
            )
            .into());
        }
        profiles.insert(
            name,
            Resolved {
                profile,
                order,
                views,
            },
        );
    }
    let unused = modules
        .keys()
        .filter(|m| !m.starts_with("poly-"))
        .filter(|m| {
            !profiles
                .values()
                .any(|r: &Resolved| r.views.contains_key(*m))
        })
        .cloned()
        .collect();
    Ok(Plan {
        tokens,
        profiles,
        unused,
        support,
        sources,
    })
}

impl Plan {
    pub fn summary(&self) -> String {
        self.profiles
            .iter()
            .map(|(name, r)| {
                let count = |n: usize, one: &str, many: &str| {
                    format!("{n} {}", if n == 1 { one } else { many })
                };
                let entries = count(r.profile.entries.len(), "entry", "entries");
                match r.order.len() - r.profile.entries.len() {
                    0 => format!("{name}: {entries}"),
                    n => format!("{name}: {entries} + {}", count(n, "library", "libraries")),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Every file of an ejected or built project, keyed by forward-slash relative path.
fn render(plan: &Plan) -> Result<Map<File>> {
    let mut files = Map::new();
    for (rel, file) in &plan.support {
        files.insert(format!("support/{rel}"), file.clone());
    }
    for (name, resolved) in &plan.profiles {
        let entries: BTreeSet<_> = resolved.profile.entries.iter().collect();
        let emitted = Emitted {
            profile: &resolved.profile,
            libraries: resolved
                .order
                .iter()
                .filter(|m| !entries.contains(m))
                .map(String::as_str)
                .collect(),
        };
        let text = |bytes: Vec<u8>| File {
            bytes,
            executable: false,
        };
        files.insert(
            format!("{name}/profile.json"),
            text(serde_json::to_vec_pretty(&emitted)?),
        );
        let ext = resolved.profile.target.extension();
        // Every compiled source of the profile by module-like name: its modules, then the
        // generated tokens (poly-tokens), which are compiled like a library.
        let mut sources: Vec<String> = resolved.views.keys().cloned().collect();
        for (module, view) in &resolved.views {
            files.insert(
                format!("{name}/{module}.{ext}"),
                text(view.clone().into_bytes()),
            );
        }
        if let Some(code) = plan.tokens.as_ref().and_then(|t| t.generate(ext)) {
            let file_ext = if ext == "html" { "css" } else { ext };
            files.insert(
                format!("{name}/poly-tokens.{file_ext}"),
                text(code.into_bytes()),
            );
            if file_ext == ext {
                sources.push("poly-tokens".into());
            }
        }
        sources.sort();
        if ext == "swift" {
            files.insert(
                format!("{name}/swift-output-file-map.json"),
                text(swift_output_file_map(sources.iter())?),
            );
        }
        if matches!(resolved.profile.target, Target::Linux) {
            files.insert(
                format!("{name}/poly_modules.rs"),
                text(rust_modules(&sources).into_bytes()),
            );
        }
    }
    Ok(files)
}

/// The crate root for a Rust (GTK) profile: one `pub mod` per module file, with hyphens turned
/// into underscores (`poly-keys.rs` is `crate::poly_keys`). Point a Cargo [lib] at it.
fn rust_modules(sources: &[String]) -> String {
    let mut out = String::from(
        "// Generated by poly: every module of this profile. Use it as a crate root ([lib] path).\n",
    );
    for module in sources {
        out.push_str(&format!(
            "#[path = \"{module}.rs\"]\npub mod {};\n",
            module.replace('-', "_")
        ));
    }
    out
}

/// The output file map an incremental `swiftc` needs (run from the profile folder): each module's
/// object and dependency files under .build/, so a change recompiles only what it affects.
fn swift_output_file_map<'a>(modules: impl Iterator<Item = &'a String>) -> Result<Vec<u8>> {
    let mut map = BTreeMap::new();
    map.insert(
        String::new(),
        BTreeMap::from([("swift-dependencies", ".build/module.swiftdeps".to_owned())]),
    );
    for module in modules {
        map.insert(
            format!("{module}.swift"),
            BTreeMap::from([
                ("object", format!(".build/{module}.o")),
                ("swift-dependencies", format!(".build/{module}.swiftdeps")),
                ("dependencies", format!(".build/{module}.d")),
            ]),
        );
    }
    let mut out = serde_json::to_vec_pretty(&map)?;
    out.push(b'\n');
    Ok(out)
}

fn outside_sources(plan: &Plan, root: &Path) -> Result<()> {
    let dest = root.canonicalize()?;
    if plan.sources.iter().any(|src| dest.starts_with(src)) {
        return Err("output inside input module".into());
    }
    Ok(())
}

fn put(root: &Path, rel: &str, file: &File) -> Result<()> {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap())?;
    at(fs::write(&path, &file.bytes), rel)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if file.executable { 0o755 } else { 0o644 };
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

pub fn write(plan: &Plan, root: &Path) -> Result<()> {
    outside_sources(plan, root)?;
    for (rel, file) in render(plan)? {
        put(root, &rel, &file)?;
    }
    Ok(())
}

/// FNV-1a: stable across Rust releases, enough to notice a hand edit.
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

type Owned = Map<BTreeSet<u64>>;

fn read_marker(root: &Path) -> Result<Option<Owned>> {
    let text = match fs::read_to_string(root.join(MARKER)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", root.join(MARKER).display()).into()),
    };
    let mut lines = text.lines();
    if lines.next() != Some("poly-output 1") {
        return Err(format!("{}: unrecognized format", root.join(MARKER).display()).into());
    }
    let mut owned = Owned::new();
    for line in lines {
        let (hash, rel) = line
            .split_once('\t')
            .and_then(|(h, r)| Some((u64::from_str_radix(h, 16).ok()?, r)))
            .ok_or_else(|| format!("{}: malformed line {line:?}", root.join(MARKER).display()))?;
        if !relative(rel) {
            return Err(format!("{}: invalid path {rel}", root.join(MARKER).display()).into());
        }
        owned.entry(rel.to_owned()).or_default().insert(hash);
    }
    Ok(Some(owned))
}

fn write_marker(root: &Path, owned: &Owned) -> Result<()> {
    let mut text = String::from("poly-output 1\n");
    for (rel, hashes) in owned {
        for hash in hashes {
            text.push_str(&format!("{hash:016x}\t{rel}\n"));
        }
    }
    at(fs::write(root.join(MARKER), text), MARKER)
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Sync {
    pub written: usize,
    pub removed: usize,
    pub unchanged: usize,
}

/// Brings `root` up to date with `files`. A new or empty directory is filled; an earlier build
/// output is updated in place, so build products such as Cargo's target/ survive and unchanged
/// files keep their timestamps. Poly refuses any other directory and any file it did not write
/// or that changed since it wrote it.
pub fn sync(root: &Path, files: &Map<File>) -> Result<Sync> {
    let previous = match fs::symlink_metadata(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            at(
                fs::create_dir(root),
                format!("cannot create {}", root.display()),
            )?;
            Owned::new()
        }
        Err(e) => return Err(format!("{}: {e}", root.display()).into()),
        Ok(meta) if !meta.is_dir() => {
            return Err(format!("{} exists and is not a directory", root.display()).into())
        }
        Ok(_) => match read_marker(root)? {
            Some(owned) => owned,
            None if at(fs::read_dir(root), root.display())?.next().is_none() => Owned::new(),
            None => {
                return Err(format!(
                    "{} already exists and is not a poly build output; \
                     choose a new or empty directory",
                    root.display()
                )
                .into())
            }
        },
    };
    let ours = |rel: &str, bytes: &[u8]| {
        previous
            .get(rel)
            .is_some_and(|h| h.contains(&digest(bytes)))
    };
    let mut changes = Vec::new();
    let mut stale = Vec::new();
    let mut conflicts = Vec::new();
    let mut result = Sync::default();
    for (rel, file) in files {
        let path = root.join(rel);
        match fs::read(&path) {
            Ok(current) if current == file.bytes => {
                result.unchanged += 1;
                #[cfg(unix)]
                {
                    let meta = fs::metadata(&path)?;
                    if executable(&meta) != file.executable {
                        changes.push(rel);
                    }
                }
            }
            Ok(current) if ours(rel, &current) => changes.push(rel),
            Ok(_) => conflicts.push(rel.clone()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if path.ancestors().skip(1).any(|a| a.is_file()) {
                    conflicts.push(rel.clone());
                } else {
                    changes.push(rel);
                }
            }
            Err(_) => conflicts.push(rel.clone()),
        }
    }
    for rel in previous.keys().filter(|r| !files.contains_key(*r)) {
        match fs::read(root.join(rel)) {
            Ok(current) if ours(rel, &current) => stale.push(rel),
            Ok(_) => conflicts.push(rel.clone()),
            Err(_) => {}
        }
    }
    if !conflicts.is_empty() {
        let shown = conflicts.len().min(10);
        return Err(format!(
            "cannot update {}: {} file(s) were not written by poly or changed since the last build:\n  {}{}\n\
             Move edits into the project sources, delete these files, or build into a new directory.",
            root.display(),
            conflicts.len(),
            conflicts[..shown].join("\n  "),
            if conflicts.len() > shown { "\n  …" } else { "" }
        )
        .into());
    }
    // Record both old and new hashes first, so an interrupted update stays recognisable.
    let mut owned = previous.clone();
    for (rel, file) in files {
        owned
            .entry(rel.clone())
            .or_default()
            .insert(digest(&file.bytes));
    }
    write_marker(root, &owned)?;
    for rel in &changes {
        if fs::read(root.join(rel)).ok().as_ref() != Some(&files[*rel].bytes) {
            result.written += 1;
        }
        put(root, rel, &files[*rel])?;
    }
    for rel in stale {
        let path = root.join(rel);
        fs::remove_file(&path)?;
        result.removed += 1;
        for dir in path.ancestors().skip(1) {
            if dir == root || fs::remove_dir(dir).is_err() {
                break;
            }
        }
    }
    let owned = files
        .iter()
        .map(|(rel, f)| (rel.clone(), BTreeSet::from([digest(&f.bytes)])))
        .collect();
    write_marker(root, &owned)?;
    Ok(result)
}

/// How `poly build` asks the build command to compile: POLY_BUILD_MODE.
#[derive(Clone, Copy)]
pub enum Mode {
    Debug,
    Release,
}

pub fn build(plan: &Plan, name: &str, dest: &Path, mode: Mode) -> Result<()> {
    let profile = &plan
        .profiles
        .get(name)
        .ok_or_else(|| {
            format!(
                "unknown profile {name} (profiles: {})",
                plan.profiles.keys().cloned().collect::<Vec<_>>().join(", ")
            )
        })?
        .profile;
    let Some((tool, args)) = profile.build.split_first() else {
        return Err(format!("no build command configured for {name}").into());
    };
    let host = match profile.target {
        Target::Macos | Target::Ios => "macos",
        Target::Windows => "windows",
        Target::Linux => "linux",
        _ => std::env::consts::OS,
    };
    if host != std::env::consts::OS {
        return Err(format!("{name} requires {host}").into());
    }
    if let Ok(parent) = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
    {
        let target = parent.join(dest.file_name().unwrap_or_default());
        if plan.sources.iter().any(|src| target.starts_with(src)) {
            return Err("output inside input module".into());
        }
    }
    let files = render(plan)?;
    let sync = sync(dest, &files)?;
    eprintln!(
        "poly: {} updated ({} written, {} removed, {} unchanged); running {}",
        dest.display(),
        sync.written,
        sync.removed,
        sync.unchanged,
        profile.build.join(" ")
    );
    let target = serde_json::to_value(profile.target)?;
    let status = std::process::Command::new(tool)
        .args(args)
        .current_dir(dest)
        .env(
            "POLY_BUILD_MODE",
            match mode {
                Mode::Debug => "debug",
                Mode::Release => "release",
            },
        )
        .env("POLY_PROFILE", name)
        .env("POLY_TARGET", target.as_str().unwrap_or_default())
        .status()
        .map_err(|e| format!("cannot start {tool}: {e}"))?;
    if !status.success() {
        return Err(format!(
            "build for {name} failed: {status}; the output in {} is kept, rerun poly build after fixing the sources",
            dest.display()
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("poly-unit-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn files(pairs: &[(&str, &str)]) -> Map<File> {
        pairs
            .iter()
            .map(|(p, b)| {
                (
                    p.to_string(),
                    File {
                        bytes: b.as_bytes().to_vec(),
                        executable: false,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn sync_updates_only_what_changed_and_keeps_foreign_files() {
        let root = tmp("sync");
        let first = files(&[("a/x.swift", "1"), ("a/y.swift", "2"), ("b/z", "3")]);
        let s = sync(&root, &first).unwrap();
        assert_eq!(s.written, 3);
        fs::create_dir_all(root.join("b/target")).unwrap();
        fs::write(root.join("b/target/cache"), "built").unwrap();
        let before = fs::metadata(root.join("a/y.swift"))
            .unwrap()
            .modified()
            .unwrap();
        let second = files(&[("a/x.swift", "1 changed"), ("a/y.swift", "2")]);
        let s = sync(&root, &second).unwrap();
        assert_eq!(
            s,
            Sync {
                written: 1,
                removed: 1,
                unchanged: 1
            }
        );
        assert_eq!(
            fs::metadata(root.join("a/y.swift"))
                .unwrap()
                .modified()
                .unwrap(),
            before
        );
        assert!(!root.join("b/z").exists());
        assert_eq!(
            fs::read_to_string(root.join("b/target/cache")).unwrap(),
            "built"
        );
        // A hand edit blocks the update instead of being overwritten.
        fs::write(root.join("a/y.swift"), "mine").unwrap();
        let err = sync(&root, &files(&[("a/y.swift", "3")]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("a/y.swift"), "{err}");
        assert_eq!(fs::read_to_string(root.join("a/y.swift")).unwrap(), "mine");
        // A product that happens to share a generated name is not overwritten either.
        fs::write(root.join("a/new.swift"), "product").unwrap();
        assert!(sync(&root, &files(&[("a/new.swift", "gen")])).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sync_refuses_directories_it_did_not_create() {
        let root = tmp("foreign");
        fs::create_dir(&root).unwrap();
        sync(&root, &files(&[("x", "1")])).unwrap();
        let other = tmp("foreign-full");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("notes.txt"), "keep").unwrap();
        let err = sync(&other, &files(&[("x", "1")])).unwrap_err().to_string();
        assert!(err.contains("not a poly build output"), "{err}");
        assert!(!other.join("x").exists());
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn ids_and_patterns() {
        for (stem, id) in [
            ("DeliveryPage", "delivery-page"),
            ("MacExtras", "mac-extras"),
            ("HTTPCache", "http-cache"),
            ("shell", "shell"),
            ("Page2Up", "page2-up"),
            ("plugin_page", "plugin-page"),
        ] {
            assert_eq!(derive_id(stem), id);
        }
        assert!(matches("*", "x"));
        assert!(matches("*.poly", "A.poly"));
        assert!(!matches("*.poly", "A.polyx"));
        assert!(matches("re*-page", "requests-page"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "ac"));
    }
}
