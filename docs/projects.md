# Project and CLI reference

A configured project has a file named `poly.json`. Paths in that manifest are relative to its directory. Paths supplied as CLI arguments are relative to your current directory. For a complete manifest with two profiles, see [the catalog example](../examples/catalog/poly.json).

## Project manifest

| Field | Meaning |
| --- | --- |
| `version` | Required integer. The supported project schema version is `1`. |
| `modules` | Object mapping feature IDs to v2 `.poly` files or directories inside the project. Each declared module must load and contain a valid descriptor. |
| `adapters` | Object mapping adapter names to declarations. Each declaration has a `provides` service name and a `hosts` array. Use `{}` for an app with no adapters. |
| `profiles` | Nonempty object mapping profile names to target configurations. Poly validates every profile, including when building just one. |
| `support` | Optional array of individual project-relative file paths. List build scripts, shared host code, manifests, lockfiles, and any required assets. Poly copies their bytes under `support/` in the output. |

Feature IDs and profile names start with a lowercase ASCII letter, followed by lowercase letters, digits, or hyphens. Avoid Windows device names such as `con`, `nul`, `com1`, and `lpt1`. The profile name `support` is reserved. Use forward slashes for portable paths. Unknown manifest fields are errors.

### Profile fields

| Field | Meaning |
| --- | --- |
| `target` | Selects the source member for each entry, as shown below. |
| `host` | Execution environment used to validate this profile's adapter bindings. |
| `entries` | Nonempty array of distinct feature IDs exposed by this profile. Each needs a nonempty target member. |
| `bindings` | Maps each service required by any entry to an adapter name. Every required service needs a binding. Unused bindings are errors. |
| `build` | Optional argument array, for example `["make", "-C", "support", "mac"]`. Required by the build command. The first element names the executable. The remaining elements are passed directly as arguments with the ejected root as the working directory. |

| Target | Required member in each entry | Allowed host |
| --- | --- | --- |
| `macos` | `macos.swift` | `desktop` |
| `windows` | `windows.cs` | `desktop` |
| `linux` | `linux.rs` | `desktop` |
| `web` | `web.html` | `browser` or `server` |
| `server` | `server.rs` | `server` |

For a server-backed web profile, the HTML runs in the browser. The host value describes where the bound services execute. Your code supplies the HTTP endpoint and connects the browser to it. A server-only profile can use a Rust entry and a build command for its service. Poly checks coverage and adapter declarations. The host's build tools check source code and the application wires entries into its windows or routes.

## Module files

A v2 directory contains `module.json` and the target members it supplies. The descriptor's sole field is `requires`, an array of service names, for example `{"requires":["bookmarks","catalog"]}`. Keep shared Rust libraries, build scripts, and assets outside the module and list their files in `support`. The module directory is flat and accepts recognized UTF-8 members.

The compact form starts with `poly 2` and LF. Members appear in this order: `module.json`, `macos.swift`, `windows.cs`, `linux.rs`, `web.html`, `server.rs`. Omit optional members that the module does not supply. Each header is `@` followed by the member name and LF. Double the first `@` of any content line beginning with that character. Append one separator LF after the content, even when the content already ends in LF. Conversion preserves member bytes, including CRLF and missing final newlines. Use the CLI to handle framing when editing in a native-language editor.

The project schema version, compact format version, and CLI release number are independent. A configured project currently uses manifest version 1 and v2 modules. A standalone v1 module uses its own fixed file set and generator. [Standalone format and ABI](counter.md).

## Commands

| Command | Result |
| --- | --- |
| `poly check` | Resolve `poly.json` in the current directory. |
| `poly check PATH/poly.json` | Resolve all configured profiles and validate their entries and bindings. |
| `poly read MODULE.poly [MEMBER]` | Print the entire canonical module or the exact contents of one member. Works with either representation and both formats. |
| `poly collapse DIR.poly NEW.poly` | Write a compact module file. |
| `poly expand FILE.poly NEW.poly` | Write an expanded module directory. |
| `poly eject PATH/poly.json NEW-DIR` | Write all profiles, entries and listed support files. |
| `poly build PATH/poly.json PROFILE NEW-DIR` | Validate, eject all profiles, then run the selected profile's build command. Native desktop targets require the matching OS. |
| `poly check MODULE.poly` | Validate a standalone v1 core contract and its seven members. Check a v2 feature through its project manifest. |
| `poly eject MODULE.poly NEW-DIR` / `poly build MODULE.poly NEW-DIR` | Generate the standalone v1 native projects. Build also compiles the current host frontend. |
| `poly --help` / `poly --version` | Print the usage summary or installed version. |

All output destinations must be new, with an existing parent directory. After a compiler failure the generated tree remains available. Fix the authoritative source, then build to a fresh destination. For faster iteration on an ejected project, run its native build tools directly.

### Reading the output

For each profile, open `PROFILE/profile.json` for the resolved target, host, entries, bindings, and configured build command. Open `PROFILE/ENTRY/MEMBER` for the selected source. Shared files retain their relative paths under `support/`. A normal ejected v2 source file has the same lines as its expanded member. The v1 generator additionally writes a line map for compact modules. Build scripts determine the final executable or deployable artifact paths.

### Common diagnostics

| Diagnostic or symptom | What to inspect |
| --- | --- |
| `linux -> books: missing linux.rs` | The profile named linux exposes books. Supply its Linux member or correct the entry list to reflect what ships. |
| `missing binding for catalog` | Find catalog in an entry's requirements. Add a profile binding and an adapter declaration providing catalog. |
| `incompatible adapter …` | Check both the adapter's provided service and the profile host against its allowed hosts. |
| `unused binding` | Compare the binding names with the union of requirements across the profile's entries. |
| `no build command configured` | Eject a ready-to-use static project, or supply a build argument array for this profile. |
| `use a poly.json project for v2 targets` | Pass the project manifest when checking, building, or ejecting a configured feature. |
| Missing crate, asset, or script after ejection | Inspect the support list, the ejected directory layout, and the build command's working directory. |
| Output directory already exists | Use a fresh path for a Poly build, or rebuild in place using the ejected project's build tool. |
