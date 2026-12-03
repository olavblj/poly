# Notes: one app on macOS, iOS, Windows and Linux

A small notes app: a list beside the open note, History and Share cards over the note, keys for
everything. Each of its four modules has `apple.swift` (SwiftUI, macOS and iOS), `windows.cs`
(WinUI 3) and `linux.rs` (GTK4). The notes live in one Rust host ([host/](host)) that the macOS,
Windows and Linux apps start beside themselves and talk to over JSON lines; iOS, which cannot
start processes, keeps its own copy. It uses all four [kit modules](../../docs/kit.md) and the
design tokens in [tokens.json](tokens.json).

| Module | What |
| --- | --- |
| `Store.poly` (library) | Notes, the open note, its card stack and the back/forward history |
| `Shell.poly` | The app, its window, poly-verify wiring and three `--check`s |
| `Notes.poly` | The list: ↑ ↓ (j k) move, p pins |
| `Note.poly` | The note page and its cards: h History, s Share, Esc closes, ⌘[ (Ctrl+[) goes back |

## Build and look

From the poly repository root, on a Mac with Xcode:

```sh
poly build examples/notes/poly.json mac notes-out        # debug, incremental; add --release to ship
POLY_OPEN="note:2 history" POLY_KEYS="esc s" notes-out/mac/Notes --snapshot shot.png --size 1000x620
notes-out/mac/Notes --check
```

The same folder takes the iOS build next to it. Boot a simulator, install, and snapshot:

```sh
poly build examples/notes/poly.json ios notes-out
xcrun simctl boot "iPhone 17 Pro"
xcrun simctl install booted notes-out/ios/Notes.app
SIMCTL_CHILD_POLY_OPEN="note:2 history" xcrun simctl launch --console-pty --terminate-running-process \
    booted dev.poly.examples.notes --snapshot "$PWD/shot-ios.png"
```

On Linux (or in an `ubuntu:24.04` container with `libgtk-4-dev xvfb`) and on Windows:

```sh
poly build examples/notes/poly.json linux notes-out && cd notes-out/linux
xvfb-run -a ./notes --check
POLY_OPEN="note:2 history" POLY_KEYS="esc s" xvfb-run -a ./notes --snapshot shot.png --size 1000x620
```

```powershell
poly build examples/notes/poly.json windows notes-out
Start-Process notes-out\windows\app\Notes.exe -ArgumentList '--check' -Wait -NoNewWindow -RedirectStandardOutput check.txt
```

`POLY_OPEN` tokens: `note:ID` opens a note, `history` and `share` open its cards. Checks: `seed`
(the demo notes load from the host, pinned first), `platform` (settings, credentials and a browser
loopback round trip) and `cards` (a note's cards close when another note opens).

The [Makefile](Makefile) compiles debug builds incrementally through the
`swift-output-file-map.json` poly writes for each profile, and release builds (`--release`) with
whole-module optimisation.

Tested by hand: macOS 26 (build, checks, snapshots, keys), the iOS 26.5 simulator on an iPhone 17
Pro (build, checks, snapshots, keys) and Linux in an ubuntu:24.04 arm64 container under Xvfb
(build, kit tests, checks, snapshots in light and dark, keys). Windows: the C# compiles against
the Windows App SDK reference assemblies; building, launching and snapshots run in CI only.
Hardware-keyboard input on iOS was exercised only through POLY_KEYS.
