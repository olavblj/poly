# Project and CLI reference

A configured project has a file named `poly.json`. Paths in that manifest are relative to its directory. Paths supplied as CLI arguments are relative to your current directory. For a complete manifest with two profiles, see [the catalog example](../examples/catalog/poly.json).

## Project manifest

| Field | Meaning |
| --- | --- |
| `version` | Required integer. The supported project schema version is `1`. |
| `modules` | Optional. Either an object mapping feature IDs to v2 `.poly` files or directories inside the project, or an array of glob patterns that discover them, such as `["*.poly", "features/*.poly"]`. Omitted means `["*.poly"]`: every module next to `poly.json`. A discovered module's ID comes from its file name: `DeliveryPage.poly` is `delivery-page`, `HTTPCache.poly` is `http-cache`. Two files with the same ID are an error. Every module, declared or discovered, must load and contain a valid descriptor. |
| `adapters` | Object mapping adapter names to declarations. Each declaration has a `provides` service name and a `hosts` array. Use `{}` for an app with no adapters. |
| `profiles` | Nonempty object mapping profile names to target configurations. Poly validates every profile, including when building just one. |
| `tokens` | Optional path to a design-token file, generated per profile as `poly-tokens.EXT`. See [Design tokens](#design-tokens). |
| `support` | Optional array of project-relative files, directories or glob patterns (`assets/fonts/*.ttf`, `host/src/**/*.rs`; a pattern matching nothing is an error): build scripts, shared host code, manifests, lockfiles, assets. Poly copies them under `support/` in the output, keeping the executable bit. A directory is copied recursively, skipping hidden entries (`.git`, `.DS_Store`), cache directories marked with a `CACHEDIR.TAG` (such as Cargo's `target/`) and earlier `poly build` outputs. Listing `host` instead of each `host/src/*.rs` means a new source file cannot be forgotten. A file reached twice is an error. |

Feature IDs and profile names start with a lowercase ASCII letter, followed by lowercase letters, digits, or hyphens. Avoid Windows device names such as `con`, `nul`, `com1`, and `lpt1`. The profile name `support` is reserved. Use forward slashes for portable paths. Unknown manifest fields are errors.

### Profile fields

| Field | Meaning |
| --- | --- |
| `target` | Selects the source member for each entry, as shown below. |
| `host` | Execution environment used to validate this profile's adapter bindings. |
| `entries` | Nonempty array of the features this profile exposes. An item is a feature ID, a pattern over IDs (`"*"`, `"requests*"`) or an exclusion (`"!guide"`). IDs keep their order; a pattern adds every matching module, sorted, except libraries (modules another module `uses`); exclusions apply last. `profile.json` records the resolved list. Each entry needs a nonempty target member. A pattern or exclusion that matches nothing is an error. |
| `bindings` | Maps each service required by any entry to an adapter name. Every required service needs a binding. Unused bindings are errors. |
| `build` | Optional argument array, for example `["make", "-C", "support", "mac"]`. Required by the build command. The first element names the executable. The remaining elements are passed directly as arguments with the ejected root as the working directory. |

| Target | Required member in each entry | Allowed host |
| --- | --- | --- |
| `macos` | `macos.swift`, or `apple.swift` | `desktop` |
| `ios` | `ios.swift`, or `apple.swift` | `mobile` |
| `windows` | `windows.cs` | `desktop` |
| `linux` | `linux.rs` | `desktop` |
| `web` | `web.html` | `browser` or `server` |
| `server` | `server.rs` | `server` |

For a server-backed web profile, the HTML runs in the browser. The host value describes where the bound services execute. Your code supplies the HTTP endpoint and connects the browser to it. A server-only profile can use a Rust entry and a build command for its service. Poly checks coverage and adapter declarations. The host's build tools check source code and the application wires entries into its windows or routes.

## Module files

A v2 directory contains `module.json` and the target members it supplies. The descriptor has two fields:

| Field | Meaning |
| --- | --- |
| `requires` | Required array of service names, for example `["bookmarks","catalog"]`. |
| `uses` | Optional array of other module IDs this module's code depends on, for example `["ledger","theme"]`. |

`apple.swift` is SwiftUI source shared by the `macos` and `ios` targets; use `#if os(macOS)` for the parts that differ. A module supplies either the platform member or `apple.swift` for a target, not both.

`uses` may also name a *kit module*: `poly-verify`, `poly-keys` or `poly-navigation`. They ship inside poly (`poly kit` lists them, `poly kit NAME` prints a guide) and give every app headless verification, one keyboard router and one navigation model instead of each app writing its own. See [Kit modules](kit.md). Project modules cannot take IDs starting with `poly-`.

A module reached through `uses` is a *library*: it is compiled into every profile that reaches it, without being an entry of that profile. Libraries are ordinary modules, so they must supply the profile's target member and their own `requires` need bindings. Use them for code that all features of one target share, such as a SwiftUI app's models, client and design system. A dependency cycle is allowed; each module is emitted once. Keep code that is not per-target view code (a Rust host, build scripts, assets) outside modules and cover it with `support`. The module directory is flat and accepts recognized UTF-8 members.

The compact form starts with `poly 2` and LF. Members appear in this order: `module.json`, `macos.swift`, `ios.swift`, `apple.swift`, `windows.cs`, `linux.rs`, `web.html`, `server.rs`. Omit optional members that the module does not supply. Each header is `@` followed by the member name and LF. Double the first `@` of any content line beginning with that character. Append one separator LF after the content, even when the content already ends in LF. Conversion preserves member bytes, including CRLF and missing final newlines. Use the CLI to handle framing when editing in a native-language editor.

The project schema version, compact format version, and CLI release number are independent. A configured project currently uses manifest version 1 and v2 modules. A standalone v1 module uses its own fixed file set and generator. [Standalone format and ABI](counter.md).

## Commands

| Command | Result |
| --- | --- |
| `poly check` | Resolve `poly.json` in the current directory. |
| `poly check PATH/poly.json` | Resolve all configured profiles and validate their entries and bindings. |
| `poly read MODULE.poly [MEMBER]` | Print the entire canonical module or the exact contents of one member. Works with either representation and both formats. |
| `poly collapse DIR.poly NEW.poly` | Write a compact module file. |
| `poly expand FILE.poly NEW.poly` | Write an expanded module directory. |
| `poly eject PATH/poly.json NEW-DIR` | Write all profiles, their entries and libraries, and the support files into a new directory. |
| `poly build [PATH/poly.json] PROFILE OUT-DIR` | Validate, write all profiles into OUT-DIR, then run the selected profile's build command there. The manifest defaults to `poly.json` in the current directory. OUT-DIR may be new, empty, or an earlier output of `poly build`, which is updated in place. Native desktop targets require the matching OS. |
| `poly kit [NAME [MEMBER]]` | List the kit modules, print one's guide, or print one member's source. |
| `poly check MODULE.poly` | Validate a standalone v1 core contract and its seven members. Check a v2 feature through its project manifest. |
| `poly eject MODULE.poly NEW-DIR` / `poly build MODULE.poly NEW-DIR` | Generate the standalone v1 native projects. Build also compiles the current host frontend. |
| `poly --help` / `poly --version` | Print the usage summary or installed version. |

Conversion and eject destinations must be new, with an existing parent directory: an ejected tree is an independent project and Poly never writes into it again.

`poly build` runs the profile's build command with three environment variables: `POLY_BUILD_MODE` (`debug`, or `release` with `--release`), `POLY_PROFILE` and `POLY_TARGET`. Debug is the default because agents rebuild constantly; ship with `--release`. For Swift targets poly also writes `PROFILE/swift-output-file-map.json`, which maps each `MODULE.swift` to an object and dependency files under `PROFILE/.build/`. With it, a debug build compiles incrementally from inside the profile folder:

```make
cd ../mac && xcrun swiftc -parse-as-library -module-name App -Onone -incremental -enable-batch-mode -j 8 \
	-output-file-map swift-output-file-map.json -emit-dependencies $(notdir $(wildcard ../mac/*.swift)) -o App
```

Measured on a 25,000-line, 27-module SwiftUI app (blume-poly): a whole-module `-O` build takes 78 s whatever changed; this debug build takes 18 s from cold and 3–8 s after an edit to one module. Leave out `-g` there: swift-driver's incremental mode fails a no-change rebuild with `cannotResolveTempPath` when debug info is on. [examples/notes/Makefile](../examples/notes/Makefile) is a complete Makefile with both modes and a stamp that rebuilds when the mode changes.

`poly build` keeps a list of the files it wrote, with their hashes, in `OUT-DIR/.poly-output`. Building again into the same directory rewrites only files whose content changed, deletes files it wrote before that are no longer produced, and leaves everything else alone: unchanged sources keep their timestamps, and build products such as `support/host/target/`, object files or an app bundle survive. A build tool that tracks timestamps (Make, Cargo) then rebuilds only what changed. Poly refuses to update a directory it did not create (unless it is empty) and refuses to overwrite a file it did not write or that was edited after it wrote it; the error lists those files. After a compiler failure the output stays in place: fix the authoritative source and run the same `poly build` again.

### Reading the output

For each profile, open `PROFILE/profile.json` for the resolved target, host, entries, bindings, configured build command and, when there are any, the `libraries` reached through `uses`. Each module compiled into the profile is one file named `PROFILE/MODULE.EXT`, where EXT is the target member's extension: `swift`, `cs`, `rs` or `html`. Names are unique per profile, so a build can pass them all to one compiler, for example `swiftc ../mac/*.swift`. Shared files retain their relative paths under `support/`. A normal ejected v2 source file has the same lines as its expanded member. The v1 generator additionally writes a line map for compact modules. Build scripts determine the final executable or deployable artifact paths.

### A multi-feature native app

A SwiftUI app with many features compiles every feature of its profile into one executable. Give each feature its own module with `macos.swift`, put shared models and design primitives in library modules the features `use`, and list the Rust host and bundle inputs as support directories:

```json
"profiles": {"mac": {"target": "macos", "host": "desktop", "entries": ["*"], "...": "..."}},
"support": ["Makefile", "host", "bundle"]
```

with no `modules` list (every `*.poly` folder is a module) and `Inbox.poly/module.json` set to `{"requires":["ledger"],"uses":["ledger","theme"]}`. Adding a feature is then adding one folder: nothing central changes, so features built on parallel branches merge without conflicts, and `poly check` still reports a feature without `macos.swift`, a `uses` of an unknown module or a missing binding. `poly check` also notes modules that no profile compiles. A Makefile run from `support/` can compile everything with real file dependencies, so a rebuild into the same output compiles only when a Swift file changed:

```make
SWIFT := $(wildcard ../mac/*.swift)
../mac/App: $(SWIFT)
	xcrun swiftc -O -wmo -num-threads 8 -parse-as-library $(SWIFT) -o $@
```

`-wmo -num-threads` keeps whole-module optimisation but spreads code generation over cores; for an eleven-feature app it halves the time of a plain `-O` build. Give every `swiftc` call in one build the same absolute `-module-cache-path`: one cache reached through two spellings of its path can crash the compiler.

### Windows and Linux profiles

A `windows` profile writes `PROFILE/MODULE.cs`; a project file in support compiles them all with
`<Compile Include="..\..\windows\*.cs" />` (see [examples/notes/windows](../examples/notes/windows)).
A `linux` profile writes `PROFILE/MODULE.rs` and `PROFILE/poly_modules.rs`, one `pub mod` per
module (`poly-keys.rs` is `crate::poly_keys`); point a Cargo `[lib] path` at it and keep `main` in
a small binary ([examples/notes/linux](../examples/notes/linux)). Both rebuild incrementally through
`poly build`'s in-place output: MSBuild keeps `obj/`, Cargo keeps `target/`, and unchanged module
files keep their timestamps. A host shared by all platforms is an ordinary support crate the build
scripts compile and place beside the app.

### Design tokens

```json
{
  "colors": {"ink": {"light": "#1D1B16", "dark": "#F3EFE6"}, "accent": "#C2562F"},
  "type": {"title": {"size": 26, "weight": "semibold"}, "body": {"size": 15}},
  "radius": {"card": 12},
  "space": {"s": 4, "m": 8, "l": 16}
}
```

Names are lowercase with hyphens. Colours are `#RRGGBB` or `#RRGGBBAA`, one value or a light/dark
pair. Weights: light, regular, medium, semibold, bold, heavy. Sizes are points (Apple), effective
pixels (WinUI) and CSS pixels (GTK, web). Each profile gets `poly-tokens.swift` (`Tokens.Colors`,
`Tokens.Fonts`, `Tokens.Radius`, `Tokens.Space`), `poly-tokens.cs` (`Tokens.Install(app)` adds
theme brushes `TokenInk`…, plus `Tokens.Fonts.TitleSize`, `Tokens.Space.M`), `poly-tokens.rs`
(`install()`, `@ink` colours and `.token-title` classes in CSS, `SPACE_M` constants) or
`poly-tokens.css` (custom properties with a dark-scheme block). Compile it like a module.

### Common diagnostics

| Diagnostic or symptom | What to inspect |
| --- | --- |
| `linux -> books: missing linux.rs` | The profile named linux exposes books. Supply its Linux member or correct the entry list to reflect what ships. |
| `missing binding for catalog` | Find catalog in an entry's requirements. Add a profile binding and an adapter declaration providing catalog. |
| `incompatible adapter …` | Check both the adapter's provided service and the profile host against its allowed hosts. |
| `unused binding store` | Compare the binding names with the union of requirements across the profile's entries and their libraries. |
| `mac -> home -> kit: missing macos.swift` | The library kit is reached from the entry home through `uses`. Supply its member or remove the dependency. |
| `web: entry pattern x* matches no feature` / `exclusion !x matches no entry` | Fix the pattern, or the module's file name it is derived from. |
| `modules A.poly and a.poly both have the id a` | Rename one, or list modules explicitly. |
| `note: module x is not compiled into any profile` | A module no profile reaches. Add it to an entry list, `use` it, or delete it. |
| `kit/module.json: uses unknown module x` | Declare the module under `modules`, or fix the name. |
| `support path host/src/x.rs: No such file or directory` | A listed support path is missing. Fix the list, or list the containing directory. |
| `no build command configured` | Eject a ready-to-use static project, or supply a build argument array for this profile. |
| `use a poly.json project for v2 targets` | Pass the project manifest when checking, building, or ejecting a configured feature. |
| Missing crate, asset, or script after ejection | Inspect the support list, the ejected directory layout, and the build command's working directory. |
| `… is not a poly build output` | The build directory exists and was not created by `poly build`. Choose a new or empty directory. |
| `cannot update OUT: … changed since the last build` | Someone edited generated files in the output. Move the edits into the project sources, delete those files, and build again. |
