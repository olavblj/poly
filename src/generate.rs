use crate::{
    module::{contract, Module, PARTS},
    Result,
};
use std::{collections::BTreeMap, fs, path::Path};

pub fn project(module: &Module, root: &Path) -> Result<()> {
    let symbols = contract(module)?;
    let mut files = BTreeMap::<&str, String>::new();
    for (path, contents) in [
        ("core/Cargo.toml", include_str!("../templates/core.toml")),
        ("core/Cargo.lock", include_str!("../templates/core.lock")),
        ("linux/Cargo.toml", include_str!("../templates/linux.toml")),
        ("linux/Cargo.lock", include_str!("../templates/linux.lock")),
        ("macos/Makefile", include_str!("../templates/Makefile")),
        (
            "macos/include/module.modulemap",
            "module PolyCore { header \"poly_core.h\" export * }\n",
        ),
        (
            "windows/PolyApp.csproj",
            include_str!("../templates/PolyApp.csproj"),
        ),
        ("windows/build.ps1", include_str!("../templates/build.ps1")),
        (
            "windows/global.json",
            include_str!("../templates/global.json"),
        ),
        ("windows/App.xaml", include_str!("../templates/App.xaml")),
        ("README.md", include_str!("../templates/native.md")),
    ] {
        files.insert(path, contents.to_owned());
    }

    let mut rust = String::from("mod logic;\n");
    let mut header = String::from("#pragma once\n#include <stdint.h>\n");
    let mut cs = String::from("using System.Runtime.InteropServices;\nnamespace PolyDesktop;\ninternal static class Native {\n");
    for symbol in symbols {
        rust.push_str(&format!("#[no_mangle]\npub extern \"C\" fn {symbol}(value: i32) -> i32 {{ logic::{symbol}(value) }}\n"));
        header.push_str(&format!("int32_t {symbol}(int32_t value);\n"));
        cs.push_str(&format!("    [DllImport(\"poly_core\", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]\n    internal static extern int {symbol}(int value);\n"));
    }
    cs.push_str("}\n");
    files.insert("core/src/lib.rs", rust);
    files.insert("macos/include/poly_core.h", header);
    files.insert("windows/Native.cs", cs);

    let mut map = String::from("generated_path\tmember\tpacked_first_line\n");
    let mut header_line = 2;
    for (member, path) in PARTS.into_iter().zip([
        "SPEC.md",
        "api.txt",
        "core/src/logic.rs",
        "macos/App.swift",
        "windows/App.xaml.cs",
        "linux/src/main.rs",
        "core/tests/behavior.rs",
    ]) {
        let data = &module[member];
        map.push_str(&format!("{path}\t{member}\t{}\n", header_line + 1));
        header_line += 2 + data.bytes().filter(|&c| c == b'\n').count();
        files.insert(path, data.clone());
    }
    files.insert("source-map.tsv", map);
    for (path, data) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
    }
    Ok(())
}
