import SwiftUI

// The app: its window, the list beside the open note, and poly-verify's headless runs.
//
//   Notes --snapshot shot.png --size 1100x700        (macOS)
//   POLY_OPEN="note:2 history" POLY_KEYS="down" Notes --snapshot shot.png
//   Notes --check            runs the checks below

@main struct NotesApp: App {
    @StateObject private var store = NotesStore.shared

    init() {
        // Configure first: a snapshot or check never returns from PolyVerify.run.
        PolyKeyRouter.appKeys = [("cmd+[", "Back"), ("cmd+]", "Forward"), ("esc", "Close the card"), ("?", "These shortcuts")]
        PolyVerify.run(
            root: { AnyView(RootView().environmentObject(NotesStore.shared)) },
            ready: { NotesStore.shared.loaded },
            checks: [
                PolyCheck("seed", "the demo notes load, pinned first") {
                    let store = NotesStore.shared
                    await store.load()
                    let pinned = store.ordered.prefix(while: \.pinned).count
                    return store.notes.count == 5 && pinned == store.pinned.count
                        ? .pass("\(store.notes.count) notes, \(pinned) pinned first")
                        : .fail("\(store.notes.count) notes; pinned not first")
                },
                PolyCheck("platform", "settings, credentials and the browser loopback answer") {
                    let settings = PolySettings("poly-notes")
                    settings.set("check", "kept")
                    guard PolySettings("poly-notes").get("check") == "kept" else { return .fail("settings did not keep a value") }
                    try PolyCredentials.save(service: "poly-notes", account: "agent", secret: "s3cret")
                    guard try PolyCredentials.load(service: "poly-notes", account: "agent") == "s3cret" else { return .fail("no secret back") }
                    try PolyCredentials.delete(service: "poly-notes", account: "agent")
                    let loopback = try PolyLoopback(path: "/callback")
                    PolyBrowser.open(URL(string: loopback.redirectURI + "?code=42")!)
                    let port = loopback.port
                    Task.detached { _ = try? await URLSession(configuration: .ephemeral).data(from: URL(string: "http://127.0.0.1:\(port)/callback?code=42")!) }
                    let query = try await Task.detached { try loopback.wait(timeout: 5) }.value
                    return query["code"] == "42" ? .pass("settings kept, secret stored and removed, loopback got code=42") : .fail("loopback got \(query)")
                },
                PolyCheck("cards", "a note's cards close when another note opens") {
                    let store = NotesStore.shared
                    await store.load()
                    store.selected = 1
                    store.cards.open(.history(1), from: 1)
                    store.selected = 2
                    return store.cards.cards.isEmpty ? .pass("closed") : .fail("still open: \(store.cards.cards)")
                },
            ])
    }

    var body: some Scene {
        WindowGroup { RootView().environmentObject(store) }
    }
}

struct RootView: View {
    @EnvironmentObject var store: NotesStore

    var body: some View {
        NavigationSplitView {
            NotesList()
                .navigationTitle("Notes")
        } detail: {
            NotePage()
        }
        .polyShortcutsOverlay()
        .polyKeys(.page, [
            PolyKeyCommand("nav.back", "cmd+[", "Back", group: "Move", when: { store.navigator.canGoBack }) { _ in store.navigator.back() },
            PolyKeyCommand("nav.forward", "cmd+]", "Forward", group: "Move", when: { store.navigator.canGoForward }) { _ in store.navigator.forward() },
        ])
        #if os(iOS)
        .polyKeyRouting()
        #endif
        .task { if !store.loaded { await store.load() } }
    }
}
