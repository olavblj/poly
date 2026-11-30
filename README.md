# Poly

Poly is a build-time tool for organizing an application by feature. A feature can put its SwiftUI view and browser view next to each other. A project declares which targets expose that feature and which services each target uses. The views, shared logic, and storage adapters are ordinary application code.

For example, the included Bookmarks feature saves a catalog ID and title through one Rust operation. The Mac app saves it in SQLite. The web app calls a Rust server that saves it in PostgreSQL. Both read the same HTTPS catalog. Each workspace keeps its own bookmarks. [Run the Mac and web example](examples/catalog/README.md).

## First five minutes

With Git and stable Rust installed, run:

```sh
git clone https://github.com/olavblj/poly.git
cd poly
cargo install --locked --path .
poly check examples/catalog/poly.json
poly read examples/catalog/Bookmarks.poly module.json
poly eject examples/catalog/poly.json catalog-source
```

The check prints `OK examples/catalog/poly.json (2 profiles)`. Open `catalog-source/mac/profile.json` and `catalog-source/web/profile.json` to see how the same feature gets different storage bindings. The ejected tree also contains the views and shared Rust host. This exercise works without a database or platform SDK. Use a fresh output directory each time.

## Where to go next

| If you want to… | Start here |
| --- | --- |
| Create a project from an empty directory and see a missing-target error | [Your first configured project](docs/first-project.md) |
| Look up manifest fields, valid targets, CLI arguments, module formats, or errors | [Project and CLI reference](docs/projects.md) |
| Decide what runs in a view, a local process, or a backend | [Designing hosts and adapters](docs/adapters.md) |
| Run the two database-backed applications and exercise their behavior | [Catalog workspaces](examples/catalog/README.md) |
| Build a native desktop Counter with generated Swift, C# and Rust bindings | [Standalone desktop modules](docs/counter.md) |
| Change Poly itself | [Contributor instructions](AGENTS.md) |

The configured project format uses explicit entry features and application-supplied build commands. The standalone Counter format has a fixed, three-platform layout and a generated integer ABI. Both support lossless conversion between a compact file and an expanded directory. The shipped examples and their platform checks are tracked in [CI](https://github.com/olavblj/poly/actions/workflows/ci.yml).
