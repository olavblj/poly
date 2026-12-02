import SwiftUI

// The open note, and its cards (History, Share) over it. h and s open them; Esc closes the top
// card; ⌘[ inside a card goes back a card.

struct NotePage: View {
    @EnvironmentObject var store: NotesStore

    var body: some View {
        PolyCardLayer(store.cards, title: \.title) {
            page
        } card: { card in
            switch card {
            case .history(let id): HistoryCard(note: store.notes.first { $0.id == id })
            case .share(let id): ShareCard(note: store.notes.first { $0.id == id })
            }
        }
    }

    @ViewBuilder var page: some View {
        if let note = store.note {
            VStack(alignment: .leading, spacing: 16) {
                Text(note.title).font(.largeTitle.weight(.semibold))
                Text(note.body).font(.title3)
                HStack(spacing: 12) {
                    Button("History") { store.cards.open(.history(note.id), from: note.id) }
                    Button("Share") { store.cards.open(.share(note.id), from: note.id) }
                }
                Text("h history · s share · p pin · ? shortcuts").font(.caption).foregroundStyle(.secondary)
                Spacer()
            }
            .padding(28)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .polyKeys(.page, [
                PolyKeyCommand("note.history", "h", "History") { _ in store.cards.open(.history(note.id), from: note.id) },
                PolyKeyCommand("note.share", "s", "Share") { _ in store.cards.open(.share(note.id), from: note.id) },
            ])
        } else {
            Text("No note selected").foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

struct HistoryCard: View {
    let note: Note?
    var body: some View {
        List(Array((note?.edits ?? []).enumerated()), id: \.offset) { i, edit in
            Label(edit, systemImage: i == 0 ? "clock.fill" : "clock")
        }
    }
}

struct ShareCard: View {
    let note: Note?
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Share “\(note?.title ?? "")”").font(.headline)
            Text("Copy a link, or send it to a contact.").foregroundStyle(.secondary)
        }
        .padding(20)
    }
}
