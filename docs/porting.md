# Porting a feature to Windows and Linux

A feature module (`Inbox.poly`) holds one view per platform: `macos.swift` or `apple.swift`
(SwiftUI), `windows.cs` (WinUI 3, C#) and `linux.rs` (GTK4, Rust). Rules, data and network stay in
the shared host (a Rust process the views talk to over JSON lines), so a port is view code only.
[examples/notes](../examples/notes) is the reference: every module has all three members.

## 1. Read what the feature does

`poly read Inbox.poly apple.swift` (or `macos.swift`). List: what it shows, which store values it
reads, which host requests it makes, which keys it registers (`.polyKeys`), which cards it opens
(`PolyCardStack.open`), which `POLY_OPEN` tokens and `--check`s it answers.

## 2. Map each piece

| SwiftUI (apple.swift) | WinUI (windows.cs) | GTK (linux.rs) |
| --- | --- | --- |
| `struct InboxView: View` | `static FrameworkElement Create()` building controls | `pub fn view() -> gtk::Widget` |
| `@Published` store, `.environmentObject` | a store class with an `event Action Changed`; rebuild on it | a store in a `thread_local!` `Rc`, `connect_changed`; rebuild on it |
| `VStack` / `HStack` / `List` | `StackPanel` / `Grid` / `ListView` | `gtk::Box` / `gtk::ListBox` |
| `Button("Open") { … }` | `new Button { Content = "Open" }` + `Click` | `gtk::Button::with_label` + `connect_clicked` |
| `.polyKeys(.page, [PolyKeyCommand(…)])` | `PolyKeyRouter.Register(el, PolyKeyScope.Page, new[] { … })` | `poly_keys::register(&w, Scope::Page, vec![…])` |
| `PolyCardLayer(stack, title:) { page } card: { … }` | `PolyCards.Layer(stack, page, title, card)` | `poly_navigation::card_layer(&stack, &page, title, card)` |
| `.polyEscape { … }` | `PolyEscape.Step(el, () => …)` | `poly_navigation::escape_step(&w, || …)` |
| `PolyNavigator<Place>` | `PolyNavigator<Place>` (`Place` compares by value) | `Navigator::<Place>::new` |
| `PolyOpen.value("note")` | `PolyOpen.Value("note")` | `poly_verify::open::value("note")` |
| `PolyCheck("name", "…") { … }` | `new PolyCheck("name", "…", async () => …)` | `Check::new("name", "…", || …)` |
| `PolySettings`, `PolyCredentials`, `PolyBrowser`, `PolyLoopback` | same names | `Settings`, `credentials`, `browser`, `browser::Loopback` |
| `Tokens.Colors.ink`, `Tokens.Fonts.title` | `{ThemeResource TokenInk}`, `Tokens.Fonts.TitleSize` | CSS `@ink`, class `.token-title`, `poly_tokens::SPACE_M` |

Keys are written the same everywhere; `cmd` is ⌘ on Apple platforms and Ctrl on Windows and
Linux. Every key command and card behaves the same way through the kits, so port the
registrations line by line rather than wiring native accelerators.

## 3. Wire it into the app

A new feature is a new folder; nothing central changes. Its `module.json` lists the services it
`requires` and the libraries and kits it `uses`. The shell creates it, as the Notes shell does with
`NotesList.Create()` (Windows) and `crate::notes::list()` (Linux). On Linux, modules refer to each
other as `crate::<module>` (hyphens become underscores: `crate::delivery_page`).

## 4. Build and look, on each platform

```sh
poly build poly.json linux OUT && cd OUT/linux
xvfb-run -a ./app --check
POLY_OPEN="…" POLY_KEYS="…" xvfb-run -a ./app --snapshot shot.png --size 1440x900
```

```powershell
poly build poly.json windows OUT
Start-Process OUT\windows\app\App.exe -ArgumentList '--check' -Wait -NoNewWindow -RedirectStandardOutput check.txt
$env:POLY_OPEN='…'; Start-Process OUT\windows\app\App.exe -ArgumentList '--snapshot','C:\shot.png' -Wait -NoNewWindow -RedirectStandardOutput log.txt
```

Read the PNG and the `keys:` lines. Without a Windows or Linux machine, push a branch: CI builds
every profile, runs the checks and uploads the snapshots as the `snapshots-Linux` and
`snapshots-Windows` artifacts (`gh run download RUN -n snapshots-Windows`). A Linux container
(`ubuntu:24.04` with `libgtk-4-dev xvfb`) runs the Linux steps on a Mac; the C# can be
type-checked on any machine by compiling the `windows/*.cs` files against the
Microsoft.WindowsAppSDK package with `ExcludeAssets="build;buildTransitive"` (no XAML compiler).

## 5. Before landing

- Every `--check` the macOS version has, the port has, with the same name.
- Snapshot the same `POLY_OPEN` / `POLY_KEYS` states on each platform and compare.
- Say in the commit which platforms were built and looked at, and which were only compiled.
