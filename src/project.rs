use crate::{module, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

type Map<T> = BTreeMap<String, T>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    #[serde(default)]
    support: Vec<String>,
    modules: Map<String>,
    adapters: Map<Adapter>,
    profiles: Map<Profile>,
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
    Server,
    Browser,
}

#[derive(Deserialize, Serialize, Copy, Clone)]
#[serde(rename_all = "lowercase")]
enum Target {
    Macos,
    Linux,
    Windows,
    Web,
    Server,
}

impl Target {
    fn member(self) -> &'static str {
        match self {
            Self::Macos => "macos.swift",
            Self::Linux => "linux.rs",
            Self::Windows => "windows.cs",
            Self::Web => "web.html",
            Self::Server => "server.rs",
        }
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
}

pub struct Resolved {
    profile: Profile,
    views: Map<String>,
}
pub struct Plan {
    pub profiles: Map<Resolved>,
    sources: Vec<PathBuf>,
    support: Map<Vec<u8>>,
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

pub fn resolve(path: &Path) -> Result<Plan> {
    let project: Project = serde_json::from_slice(&fs::read(path)?)?;
    if project.version != 1 || project.profiles.is_empty() {
        return Err("expected project version 1 with profiles".into());
    }
    let root = path.canonicalize()?.parent().unwrap().to_owned();
    let mut support = Map::new();
    for rel in project.support {
        let path = Path::new(&rel);
        if rel.contains('\\')
            || !path.components().all(|c| matches!(c, Component::Normal(_)))
            || !root.join(path).canonicalize()?.starts_with(&root)
        {
            return Err(format!("invalid support path {rel}").into());
        }
        let bytes = fs::read(root.join(path))?;
        if support.insert(rel, bytes).is_some() {
            return Err("duplicate support path".into());
        }
    }
    let mut modules = Map::new();
    let mut sources = Vec::new();
    for (name, rel) in project.modules {
        if !id(&name)
            || !Path::new(&rel)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("invalid module {name}: {rel}").into());
        }
        let src = root.join(rel);
        if !src.canonicalize()?.starts_with(&root) {
            return Err("module outside project".into());
        }
        sources.push(src.canonicalize()?);
        let data = module::load(&src)?;
        let descriptor = data
            .get("module.json")
            .ok_or_else(|| format!("{name} requires a v2 module descriptor"))?;
        let feature: Feature =
            serde_json::from_str(descriptor).map_err(|e| format!("{name}/module.json: {e}"))?;
        modules.insert(name, (data, feature));
    }
    let mut profiles = Map::new();
    for (name, profile) in project.profiles {
        if !id(&name) || name == "support" || profile.entries.is_empty() {
            return Err(format!("invalid or empty profile {name}").into());
        }
        let valid_host = match profile.target {
            Target::Web => matches!(profile.host, Host::Server | Host::Browser),
            Target::Server => profile.host == Host::Server,
            _ => profile.host == Host::Desktop,
        };
        if !valid_host {
            return Err(format!("{name}: incompatible target and host").into());
        }
        let mut views = Map::new();
        let mut used = BTreeSet::new();
        for entry in &profile.entries {
            let (data, feature) = modules
                .get(entry)
                .ok_or_else(|| format!("{name}: unknown entry {entry}"))?;
            let member = profile.target.member();
            let source = data
                .get(member)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("{name} -> {entry}: missing {member}"))?;
            if views.insert(entry.clone(), source.clone()).is_some() {
                return Err(format!("{name}: duplicate entry {entry}").into());
            }
            for port in &feature.requires {
                let binding = profile
                    .bindings
                    .get(port)
                    .ok_or_else(|| format!("{name} -> {entry}: missing binding for {port}"))?;
                let adapter = project
                    .adapters
                    .get(binding)
                    .ok_or_else(|| format!("{name}: unknown adapter {binding}"))?;
                if adapter.provides != *port || !adapter.hosts.contains(&profile.host) {
                    return Err(format!(
                        "{name} -> {entry}: incompatible adapter {binding} for {port}"
                    )
                    .into());
                }
                used.insert(port);
            }
        }
        if profile.bindings.keys().any(|k| !used.contains(k)) {
            return Err(format!("{name}: unused binding").into());
        }
        profiles.insert(name, Resolved { profile, views });
    }
    Ok(Plan {
        profiles,
        support,
        sources,
    })
}

pub fn write(plan: &Plan, root: &Path) -> Result<()> {
    let dest = root.canonicalize()?;
    if plan.sources.iter().any(|src| dest.starts_with(src)) {
        return Err("output inside input module".into());
    }
    for (rel, bytes) in &plan.support {
        let file = root.join("support").join(rel);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, bytes)?;
    }
    for (name, resolved) in &plan.profiles {
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("profile.json"),
            serde_json::to_vec_pretty(&resolved.profile)?,
        )?;
        for (entry, view) in &resolved.views {
            let folder = dir.join(entry);
            fs::create_dir(&folder)?;
            fs::write(folder.join(resolved.profile.target.member()), view)?;
        }
    }
    Ok(())
}

pub fn build(plan: &Plan, name: &str, dest: &Path) -> Result<()> {
    let profile = &plan
        .profiles
        .get(name)
        .ok_or_else(|| format!("unknown profile {name}"))?
        .profile;
    let Some((tool, args)) = profile.build.split_first() else {
        return Err(format!("no build command configured for {name}").into());
    };
    let host = match profile.target {
        Target::Macos => "macos",
        Target::Windows => "windows",
        Target::Linux => "linux",
        _ => std::env::consts::OS,
    };
    if host != std::env::consts::OS {
        return Err(format!("{name} requires {host}").into());
    }
    crate::fresh_dir(dest, |dir| write(plan, dir))?;
    let status = std::process::Command::new(tool)
        .args(args)
        .current_dir(dest)
        .status()?;
    if !status.success() {
        return Err(format!("build for {name} failed: {status}").into());
    }
    Ok(())
}
