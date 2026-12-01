# Designing hosts and adapters

Start with a user action and decide who owns the data it changes. In Bookmarks, saving `atlas` means “look up this catalog item, then keep a reference in this workspace.” The catalog owns item identities and current titles. The workspace owns the user's bookmarks. Those responsibilities stay the same whether the workspace lives on a laptop or on a server.

## Follow one save

1. The SwiftUI view passes the ID to a local Rust helper. The web view posts the ID to the Rust server. Each view owns its input controls, progress and error display.
2. The Rust host reads its emitted profile and constructs a workspace with two dependencies: a catalog reader and a bookmark store. Connection settings come from the process environment.
3. The workspace validates the ID and resolves it through the catalog reader. Only a successful lookup proceeds to storage.
4. The store upserts the ID and title. SQLite and PostgreSQL use their own drivers and parameterized statements. Reading saved bookmarks only calls the store.

To trace this in code, start with `Workspace::bookmark` for the rule, `connect` for the binding selection, and the two `BookmarkStore` implementations for persistence. [Rust host](../examples/catalog/host/src/main.rs) · [SwiftUI client](../examples/catalog/Bookmarks.poly/macos.swift) · [Browser client](../examples/catalog/Bookmarks.poly/web.html).

## Choose a boundary

| Responsibility | Typical home | Reason |
| --- | --- | --- |
| Presentation, accessibility, window lifecycle, file picker | Platform view | The toolkit owns these interactions and their lifetime. |
| Pure calculation or validation | Ordinary shared function | It can run wherever its inputs are available. Introduce a service when callers actually need an external dependency. |
| Saving a bookmark or reading a catalog title | Service interface used by the shared operation | Each host can supply the same behavior through different storage or transport code. |
| Database credentials, tenant checks, privileged mutations | Trusted backend | A browser can submit a request. The backend must authorize access to the selected workspace. |
| Opening a local file or launching a desktop tool | Local host code | File paths and processes belong to a machine. A remote operation needs an explicit transfer or a separate server-side implementation. |

For example, a desktop app can import a local file into a hosted workspace. Let the user choose the file locally, then pass its bytes to the server's import operation. A path on the laptop has no useful meaning to the server. Keep browser requests specific to an application action. A profile's host declaration is validation metadata. OS permissions and backend authorization are enforced by the application and its environment.

## Add an adapter

Suppose you need an in-memory bookmark store for a test.

1. Implement the same save and list behavior as the existing store. Use a map keyed by catalog ID so that a second save updates the title. Return rows in the order expected by callers.
2. For a unit test, inject it directly into the workspace with a test catalog reader. A test-only implementation does not need a manifest declaration.
3. To make it selectable in a shipped profile, give it an adapter name, declare that it provides `bookmarks` on the appropriate host, and bind that profile's `bookmarks` service to it. Add the corresponding constructor case in host code and make sure its source files are covered by `support` (listing the host directory covers new files automatically).
4. Run `poly check`, build that profile, and exercise the real save/list path. Manifest validation catches a missing or incompatible declaration. An integration test catches a declaration that the host forgot to implement.

Service names describe what callers need. Keep SQL dialects, credentials, connection lifetimes, and migrations inside the host or adapter. The same SQL schema across platforms is optional. The behavior callers rely on should have tests.

## Decide what a reference means offline

A stable catalog ID identifies the remote record. A saved title gives this workspace a useful display value during an outage. The example refreshes the title when the user saves the same ID again. It has no automatic deletion or rename propagation. For an invoice, a price captured at purchase time would usually have different update rules. Put that decision in the feature's behavior and test it.

Using SQLite on Mac and PostgreSQL on the web creates two independent workspaces here. To show the *same hosted workspace* on desktop and web, route both clients' operations to one authoritative backend. To support writable offline replicas, design identity, retries, conflict resolution, and deletion propagation separately. A database adapter supplies storage behavior. It cannot make a local write and remote write atomic.

## Verify across the boundary

Check target coverage first. Then build the real host, use its actual database, and drive one operation from its client. For Bookmarks, the integration suite saves an item twice, requests an unknown ID, verifies that one workspace's private entries stay private, and reopens both stores after a catalog outage. Chrome exercises form submission and reload. On macOS the test uses the compiled app's headless client path. Visual layout and interactive accessibility still need separate platform checks. [Test instructions](../examples/catalog/README.md#verify).
