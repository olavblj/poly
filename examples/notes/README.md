# Notes: one SwiftUI app on macOS and iOS

A small notes app: a list beside the open note, History and Share cards over the note, keys for
everything. Its four modules are all `apple.swift`, the same source for both targets, and it uses
the three [kit modules](../../docs/kit.md).

| Module | What |
| --- | --- |
| `Store.poly` (library) | Notes, the open note, its card stack and the back/forward history |
| `Shell.poly` | The app, its window, poly-verify wiring and two `--check`s |
| `Notes.poly` | The list: ↑ ↓ (j k) move, p pins |
| `Note.poly` | The note page and its cards: h History, s Share, Esc closes, ⌘[ goes back |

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

`POLY_OPEN` tokens: `note:ID` opens a note, `history` and `share` open its cards. Checks: `seed`
(the demo notes load, pinned first) and `cards` (a note's cards close when another note opens).

The [Makefile](Makefile) compiles debug builds incrementally through the
`swift-output-file-map.json` poly writes for each profile, and release builds (`--release`) with
whole-module optimisation.

Tested: macOS 26 (snapshot, keys, checks) and the iOS 26.5 simulator on an iPhone 17 Pro
(snapshot, keys, checks). Hardware-keyboard input on iOS was exercised only through POLY_KEYS.
