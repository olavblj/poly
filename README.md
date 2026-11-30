# Poly v0.1

Poly groups a native feature's specification, Rust logic, tests and three platform views into one editable module. The Rust CLI reads either a compact file or a directory with the same `.poly` suffix. The included Counter uses SwiftUI, WinUI 3 and GTK4. Each window holds a signed integer. Initialization and every increment go through the same Rust functions.

## Configured projects

A project-level `poly.json` declares its profiles, their entry features, and the adapters that supply each feature's required services. Add a Linux profile that exposes Bookmarks and `poly check` requires a nonempty linux.rs for that feature. A Mac/web project can omit Linux entirely. A web view can declare a server execution host so PostgreSQL access stays in the backend.

The [catalog workspaces example](examples/catalog/README.md) walks through a SwiftUI app using SQLite and a browser app using PostgreSQL, both referencing the same HTTP catalog. Its project commands are:

```sh
poly check examples/catalog/poly.json
poly build examples/catalog/poly.json mac catalog-build
poly eject examples/catalog/poly.json catalog-source
```

Use `poly check` without a path inside the manifest directory. Project compilation runs the selected profile's build command in the ejected tree. Checking and ejection only inspect and copy sources.

## Try the original Counter

Install stable Rust with Cargo. From the repository root:

```sh
cargo install --locked --path .
poly check examples/Counter.poly
poly read examples/Counter.poly core.rs
poly collapse examples/Counter.poly Packed.poly
poly expand Packed.poly Expanded.poly
poly eject Packed.poly out
cargo test --locked --manifest-path out/core/Cargo.toml
```

Use `poly read MODULE.poly` to print a whole module in canonical order. A member name selects its exact source bytes. `poly check` validates the representation, required nonempty members and ABI names. Compiler type checking happens during native builds. Run `poly build examples/Counter.poly build` to generate all projects and compile the frontend for the current host. Each output path must be new and its parent must exist. A failed native compile leaves the generated files available for diagnosis and incremental rebuilds.

## Run the example

| Host | Prerequisites | From an ejected tree |
| --- | --- | --- |
| macOS | Rust, Xcode command line tools and macOS SDK | `make -C macos build`, then `./macos/PolyApp` |
| Windows x64 | Rust MSVC x64 toolchain, Visual Studio 2022 MSBuild with Windows application and C++ build tools, Windows SDK, .NET 8 SDK | `powershell -NoProfile -ExecutionPolicy Bypass -File windows/build.ps1`, then open PolyApp.exe in the Release output |
| Linux | Rust, C toolchain, pkg-config, GTK4 development files (Ubuntu: libgtk-4-dev) | `cargo run --locked --release --manifest-path linux/Cargo.toml` |

Each project builds using its adjacent `core/` directory. Copy the ejected tree to a machine with the appropriate SDK. The resulting executable uses its native toolkit and has no Poly runtime. Dependency restoration can require network access. Linux needs a graphical session for launch.

## Module format

A v1 module has seven UTF-8 files in a flat directory. The compact representation starts with `poly 1` followed by LF. For each member in the order below, write a header consisting of `@` plus its filename and LF. Write its contents, escaping each line starting with `@` by doubling its first `@`. Append one separator LF, even when the member already ends with LF. The final member also has this separator. Headers use LF regardless of the source's line endings.

| Member | Purpose |
| --- | --- |
| spec.md | Feature behavior and native expectations |
| api.txt | One distinct exported function name per line, matching `poly_[a-z0-9_]+` |
| core.rs | Rust implementations, each callable as `fn(i32) -> i32` |
| macos.swift | SwiftUI application entry point importing PolyCore |
| windows.cs | WinUI Application partial class in the PolyDesktop namespace |
| linux.rs | GTK4 Rust binary entry point importing poly_core |
| tests.rs | Cargo integration tests against the generated core interface |

Both directions preserve valid content bytes, including CRLF in member bodies, empty bodies, line-leading markers, Unicode and absent final newlines. Empty sections can be converted while editing. A buildable module requires content in every section. Paths, modes, timestamps and extended attributes are outside the format. Unknown entries, links and malformed framing are rejected. Use the expanded form for language-specific editors.

## Generation and diagnostics

For each API entry, Poly emits a Rust C ABI wrapper, a C declaration imported by Swift, and a C# P/Invoke declaration. Linux uses the same exported Rust functions directly. The frontend source and logic are copied verbatim. Each generated project includes a tab-separated source map. A compiler diagnostic at line N in a copied file points to line N in the directory member, or `packed_first_line + N - 1` in the compact file.

The same module and CLI version generate the same source tree, including Cargo lockfiles. Executable bytes depend on compilers, SDKs and platform build metadata. The Counter core has zero external Rust dependencies. The CLI uses Serde for typed JSON manifests.

## Scope and verification

The original v1 Counter generator builds one module as one desktop application. The ABI supports synchronous signed 32-bit integer transforms. A frontend owns its window lifecycle and the current value. Strings, async calls, event subscriptions, multi-feature composition, signing, installers and updates need additional design. Native builds and shared behavior tests establish compilation and core behavior. Accessibility, visual parity and UI interaction require platform testing.

Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. CI runs these checks and compiles the compact Counter module on each host. See [CI runs](../../actions/workflows/ci.yml) for actual platform results.
