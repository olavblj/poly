# Catalog workspaces

Save a catalog item from SwiftUI on a Mac or from a browser. Each workspace owns its bookmarks. Both resolve the same catalog IDs over HTTP. Saving records the ID and a snapshot of the title. Saving again refreshes that snapshot. Listing only reads the workspace database, so previously saved titles remain available during a catalog outage.

| Profile | View | Execution host | Bookmark store | Catalog |
| --- | --- | --- | --- | --- |
| mac | SwiftUI | local Rust helper | SQLite file | HTTP |
| web | HTML and JavaScript | Rust HTTP server | PostgreSQL | same HTTP endpoint |

## Run both apps

Install Rust stable, Make, Python 3.9+, and Xcode command line tools on the Mac. Set up a disposable PostgreSQL database for the web app. From the Poly repository root:

```sh
cargo run --locked -- check examples/catalog/poly.json
cargo run --locked -- build examples/catalog/poly.json mac catalog-build
python3 catalog-build/support/catalog.py
```

The last command starts the shared catalog in the foreground. To use the public cloud catalog, skip that command and set CATALOG_URL in both terminals to `https://raw.githubusercontent.com/olavblj/poly/main/examples/catalog/public`. Both endpoints serve the same checked-in catalog records. Use a commit SHA in place of main to pin a snapshot. In another terminal, launch the Mac app from the same repository root:

```sh
export CATALOG_URL=http://127.0.0.1:8040
./catalog-build/mac/CatalogApp
```

The default SQLite location is `~/Library/Application Support/PolyBookmarks/bookmarks.sqlite`. Override it by setting `POLY_SQLITE` to a file in an existing directory.

In a third terminal, set `CATALOG_URL` to the same address and `DATABASE_URL` to your PostgreSQL connection string. Start the web host:

```sh
catalog-build/support/host/target/debug/catalog-host catalog-build/web/profile.json serve
```

Open the loopback URL it prints and save `atlas` or `field-guide`. Save an item in only one app to see that the workspaces are independent. On Linux, build the web profile with `cargo run --locked -- build examples/catalog/poly.json web catalog-build`. Eject with `poly eject examples/catalog/poly.json catalog-source` to get all sources, lockfiles and build inputs. From that tree run `make -C support mac` or `make -C support host` without Poly.

## Manifest and module contracts

[poly.json](poly.json) maps feature names to packed files or expanded directories. Each profile declares its target, its execution host, its entry features, service bindings and an optional build command. The command is an argument array executed from the ejected directory. Build only trusted projects. Support files and directories are listed explicitly, copied verbatim under support/ and available to all profiles. Listing `host` copies the whole crate except hidden entries and Cargo's target/ cache.

A v2 feature starts with module.json containing a `requires` list. It can then supply any subset of macos.swift, windows.cs, linux.rs, web.html and server.rs. Compact v2 modules use the header `poly 2`, this same member order and the v1 escaping and separator rules. The original v1 Counter module and its commands remain supported.

Every entry in every enabled profile must provide its target member. Its required service must resolve to a declared adapter providing that service on the selected execution host. The validator reports the profile, feature and missing member or binding. To try it, change mac's target to linux and run check. A feature excluded from a profile incurs no view requirement there. Host compatibility is declared metadata. Native compilation and integration tests exercise the actual implementation.

## Adapter boundary

The Rust host injects a BookmarkStore and CatalogReader into one Workspace. Neither Swift nor browser JavaScript implements the save rule. Swift invokes the local helper asynchronously. The browser sends a catalog ID to its server. The server reads its own database configuration. Each store uses a parameterized upsert keyed by catalog ID. A failed catalog lookup leaves the existing row untouched.

The development catalog implements `GET /items/{id}`, returning a JSON object with string fields `id` and `title`, or HTTP 404. An external HTTPS catalog implementing this contract can replace it through CATALOG_URL. The example starts a loopback service for reproducible testing. Its single-user web host and plain PostgreSQL connection are intended for local development. A public deployment needs authentication, workspace authorization and appropriate database transport security. There is no cross-store synchronization or distributed transaction.

## Verify

From the repository root, set DATABASE_URL to a fresh disposable database and run:

```sh
python3 examples/catalog/test_integration.py
```

The test builds from the project manifest, starts one catalog, saves references in both stores, checks isolation and idempotence, shuts down the catalog, then reopens both workspaces and verifies their saved titles. On macOS it drives the compiled Swift app's headless client path. On Linux it drives the same local Rust adapter. Set BROWSER_TEST=1 to exercise the HTML form and reload through Chrome with Node and playwright-core installed. PLAYWRIGHT_PATH and CHROME_BIN may select their locations. Without that flag the test exercises the HTTP API directly.

Set EXTERNAL_CATALOG_URL to the public catalog base URL to run the same integration test against the cloud records. The final outage check redirects newly opened clients to the stopped local fixture.
