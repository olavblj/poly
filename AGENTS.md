# Working on Poly

Start with the [project and CLI reference](docs/projects.md) for configured projects and the [standalone module guide](docs/counter.md) for the v1 grammar and ABI. Use `cargo run -- read examples/Counter.poly` to see every implementation before editing behavior.

* Edit examples/Counter.poly for Counter behavior. Update spec.md, api.txt, core.rs, tests.rs and affected native views together.
* Edit src/module.rs for format rules and validation, src/generate.rs for bindings and file layout, templates/ for native build inputs, and src/main.rs for CLI behavior.
* Preserve the canonical order, member bytes and no-overwrite guarantee. Keep generated source free of timestamps and absolute checkout paths.
* Treat the source module as authoritative. Build and eject into a new directory. Changes made in an ejected tree belong to that independent project.
* Run formatting, Clippy and the CLI integration suite as listed in the standalone module guide. Build the host example into a fresh output and check the three CI jobs after a change to bindings or toolchains.
* Keep dependency declarations and generated lockfile templates in sync. Regenerate linux.lock from the ejected linux/Cargo.toml after changing GTK dependencies. Record which hosts and UI flows were actually tested.

For configured projects, edit src/project.rs for profile resolution, the emitted layout (`PROFILE/MODULE.EXT`, `support/`) and in-place rebuilds (`sync`, `.poly-output`). Module discovery (`modules` omitted or globs), entry patterns and support globs live there too; keep `poly check` strict about anything a pattern resolves to. `poly build` may only touch files it wrote and still owns; keep refusing foreign directories and edited files, and keep `eject` writing new directories only. Keep v1 module framing stable. Add tests for missing reachable views (including libraries reached through `uses`) and incompatible host bindings whenever changing the manifest or module descriptor. The catalog example's README describes real database and browser integration checks. Keep credential values out of manifests and generated frontend files.
