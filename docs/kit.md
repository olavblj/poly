# Kit modules

Every native app ends up writing the same things: a way to check its UI without a person's
screen, a keyboard router, a back/forward history with an Esc chain, settings, a credential store,
a browser sign-in. Poly ships these as *kit modules*: library modules inside poly that a project
adds with `uses`. Each has one member per platform, `apple.swift` (macOS and iOS, SwiftUI),
`windows.cs` (WinUI 3) and `linux.rs` (GTK4), compiled into the app like any other module
(`PROFILE/poly-keys.swift`, `.cs`, `.rs`). The concepts, names and command-line contract are the
same on every platform: Swift and C# types start with `Poly`, Rust uses modules
(`crate::poly_keys`), environment variables start with `POLY_`.

```json
{"requires": [], "uses": ["store", "poly-verify", "poly-keys", "poly-navigation"]}
```

`poly kit` lists them; `poly kit NAME` prints the guide at the top of its source, which is the
reference for its API. [examples/notes](../examples/notes) uses all three on macOS and iOS.

| Module | What it gives the app | Uses |
| --- | --- | --- |
| `poly-verify` | `--snapshot`, `--check`, POLY_OPEN tokens, isolated defaults, no network in headless runs | — |
| `poly-keys` | one prioritised keyboard router, the `?` shortcuts list, POLY_KEYS key playing | poly-verify |
| `poly-navigation` | one back/forward history, sub-page cards over the page they came from, the Esc chain | poly-keys |
| `poly-platform` | per-app settings, a credential store (Keychain, Credential Manager, libsecret), the system browser with a loopback callback | poly-verify |

On Linux the app crate needs `gtk4 = "0.9"`; credentials use `secret-tool` (libsecret-tools). On
Windows the kits need the Windows App SDK (WinUI 3) and .NET 8. Porting a feature to another
platform: [Porting guide](porting.md).

## Checking an app as an agent

Wire poly-verify once, first thing in the App's `init`:

```swift
PolyVerify.run(root: { AnyView(RootView().environmentObject(Store.shared)) },
               ready: { Store.shared.loaded },
               checks: [PolyCheck("counts", "the badge matches the list") { … return .pass("12") }])
```

Then every app answers the same commands:

```sh
# The page you want, the keys you want pressed, a PNG to read back. Never shows a window.
POLY_OPEN="note:2 history" POLY_KEYS="esc s" App --snapshot shot.png --size 1440x900 --appearance light
# Assertions about the app's own data: prints "ok NAME: …" / "FAIL NAME: …", exits 1 on a failure.
App --check            # all;  App --check counts;  App --check list
```

On Linux run it under Xvfb, since GTK has no off-screen windows: `xvfb-run -a ./App --snapshot shot.png`.
On Windows a WinUI app has no console: start it with
`Start-Process App.exe -ArgumentList '--check' -Wait -NoNewWindow -RedirectStandardOutput out.txt`
and read `out.txt` (the snapshot window is shown while it renders). CI uploads every snapshot as
an artifact (`gh run download RUN -n snapshots-Windows`), so an agent on any machine can read the
Windows and Linux pictures.

On the iOS simulator, pass the same arguments through `simctl` and the environment with the
`SIMCTL_CHILD_` prefix; the PNG is written to the host path you give:

```sh
xcrun simctl install booted OUT/ios/App.app
SIMCTL_CHILD_POLY_OPEN="note:2" xcrun simctl launch --console-pty --terminate-running-process \
    booted com.example.app --snapshot "$PWD/shot.png"
```

What to rely on:

- A snapshot waits until `ready()` returns true (at most `--wait`, default 10 s), plays POLY_KEYS,
  lets the page settle, then captures. Exit 0 means it was ready; 3 means it drew anyway after
  the wait (the PNG is still written, read it); 1 means no image could be made.
- Each played key prints what took it: `keys: ↓ → list.next`, `keys: Esc → escape chain`,
  `keys: x → nothing took it`. Read these lines to tell a missing key from a wrong page.
- Headless runs (`--snapshot`, `--check`, or POLY_HEADLESS=1) never see or change what a person's
  app remembers: Apple apps use `PolyHeadless.defaults` (an empty suite of their own), Windows and
  Linux apps keep files in `PolyHeadless.DataDirectory(app)` / `poly_verify::data_dir(app)`, a
  throwaway folder; `PolySettings` follows this everywhere and `PolyCredentials` keeps secrets in
  memory. Choose test data from the environment. No network: URLSession.shared requests fail as
  offline (Apple), `PolyHeadless.CreateHttpClient()` refuses requests (Windows), and Rust code
  checks `poly_verify::network_allowed()`; POLY_ALLOW_NETWORK=1 lifts it. Helper processes (a
  host) inherit POLY_HEADLESS.
- POLY_OPEN only parses: `PolyOpen.value("note")`, `PolyOpen.has("history")`. The app decides
  what tokens mean; document them next to the feature that reads them.

## Keys

Register keys on the view that owns them; the router picks one command per press (overlay > card >
page > section, then the latest registered), skips commands while a field is being typed in (unless
`inFields`) and leaves arrows to a focused list:

```swift
List { … }
    .polyKeys(.section, [
        PolyKeyCommand("list.down", "down", "Next note", group: "Move") { _ in store.move(1) },
        PolyKeyCommand("list.pin", "p", "Pin", when: { store.selected != nil }) { _ in store.togglePin() },
    ])
```

`PolyKeyRouter.suspended` tells the router when the app has something up that owns the keys (a
command palette); `PolyKeyRouter.unhandled` sees keys nothing took. `.polyShortcutsOverlay()` shows
a plain list of the keys on screen when `?` is pressed; draw `PolyKeyRouter.shared.listed()`
yourself for an app's own style. On iOS put `.polyKeyRouting()` on the root view.

## Navigation

```swift
struct Place: Equatable { var selected: Int?; var cards: [NoteCard] }
let navigator = PolyNavigator<Place>(read: { store.place }, restore: { store.place = $0 })
navigator.observe(store); navigator.observe(store.cards); navigator.start()
```

`PolyCardStack` keeps sub-page cards with the page that opened them: `open(route, from: pageID)`
continues the session from the same page and starts a new one from another; `pageChanged(to:)`
closes cards whose page is gone, which is the rule that keeps a card from showing over the wrong
page. `PolyCardLayer` draws the top card with ‹ and ×; Esc closes it through `.polyEscape`, the
window's Esc chain (innermost step first; an unhandled Esc never leaves full screen on macOS).

## Platform services

```swift
PolySettings("my-app").set("selected", "2")                     // C#: new PolySettings("my-app").Set(…)
try PolyCredentials.save(service: "my-app", account: "me", secret: token)
let loopback = try PolyLoopback(path: "/callback")             // 127.0.0.1, a free port
PolyBrowser.open(signInURL(redirect: loopback.redirectURI))
let query = try loopback.wait(timeout: 120)                     // ["code": …, "state": …]
```

Rust: `poly_platform::Settings::open("my-app")`, `poly_platform::credentials::save(…)`,
`poly_platform::browser::{open, Loopback}`. Headless runs print `browser: URL` instead of opening
a browser, so a check can call the loopback itself (the Notes `platform` check does).

## Design tokens

A project's `tokens` file (colours with light and dark values, a type scale, radii, spacing)
becomes `poly-tokens.swift`, `.cs`, `.rs` and `.css` in each profile: `Tokens.Colors.ink` (SwiftUI,
follows the appearance), `Tokens.Install(app)` then `{ThemeResource TokenInk}` (WinUI),
`poly_tokens::install()` then `@ink` and `.token-title` in CSS (GTK). See the
[manifest reference](projects.md#design-tokens).

## Changing a kit module

Edit `kit/NAME.poly/{apple.swift,windows.cs,linux.rs}` in the poly repository and keep the three
in step; keep the opening guides true. `cargo test` compiles the Swift members with
`kit/tests/main.swift` and runs their logic tests on macOS; the Rust members' tests run with the
Notes Linux build (`cargo test --manifest-path OUT/support/linux/Cargo.toml --lib`). Build
`examples/notes` for every profile you can and snapshot it; CI covers the rest.
