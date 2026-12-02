import SwiftUI

// The notes and where the person is. A library: every feature uses it.

struct Note: Identifiable, Hashable {
    let id: Int
    var title: String
    var body: String
    var pinned: Bool
    var edits: [String]
}

/// The cards a note page can open over itself.
enum NoteCard: Hashable {
    case history(Int)
    case share(Int)

    var title: String {
        switch self {
        case .history: return "History"
        case .share: return "Share"
        }
    }
}

/// Everything back and forward restore.
struct Place: Equatable {
    var selected: Int?
    var cards: [NoteCard]
}

@MainActor final class NotesStore: ObservableObject {
    static let shared = NotesStore()

    @Published var notes: [Note] = []
    @Published var loaded = false
    /// The open note: the page the cards belong to.
    @Published var selected: Int? {
        didSet {
            cards.pageChanged(to: selected)
            if let selected { PolyHeadless.defaults.set(selected, forKey: "notes.selected") }
        }
    }
    let cards = PolyCardStack<NoteCard>()
    lazy var navigator = PolyNavigator<Place>(read: { [unowned self] in place }, restore: { [unowned self] in place = $0 })

    var place: Place {
        get { Place(selected: selected, cards: cards.cards) }
        set {
            selected = newValue.selected
            cards.set(newValue.cards, origin: newValue.selected)
        }
    }

    var note: Note? { notes.first { $0.id == selected } }
    var pinned: [Note] { notes.filter(\.pinned) }
    var others: [Note] { notes.filter { !$0.pinned } }
    /// The list's order: pinned first.
    var ordered: [Note] { pinned + others }

    /// Loads the notes (a real app would read a file or a host here), then applies POLY_OPEN:
    /// `note:ID` opens a note, `history` / `share` open its cards.
    func load() async {
        try? await Task.sleep(for: .milliseconds(150))
        notes = Self.seed
        let remembered = PolyHeadless.defaults.object(forKey: "notes.selected") as? Int
        selected = PolyOpen.value("note").flatMap(Int.init) ?? remembered ?? ordered.first?.id
        if let id = selected {
            if PolyOpen.has("history") { cards.open(.history(id), from: id) }
            if PolyOpen.has("share") { cards.open(.share(id), from: id) }
        }
        loaded = true
        navigator.observe(self)
        navigator.observe(cards)
        navigator.start()
    }

    func move(_ delta: Int) {
        let list = ordered
        guard !list.isEmpty else { return }
        let index = list.firstIndex { $0.id == selected } ?? (delta > 0 ? -1 : list.count)
        selected = list[max(0, min(list.count - 1, index + delta))].id
    }

    func togglePin() {
        guard let i = notes.firstIndex(where: { $0.id == selected }) else { return }
        notes[i].pinned.toggle()
    }

    static let seed: [Note] = [
        Note(id: 1, title: "Groceries", body: "Oat milk, lemons, rye bread, coffee beans.", pinned: true,
             edits: ["Added coffee beans", "Created"]),
        Note(id: 2, title: "Trip to Lisbon", body: "Book the 9:40 train to the airport. Pack the adapter.", pinned: true,
             edits: ["Train time", "Packing", "Created"]),
        Note(id: 3, title: "Ideas", body: "A keyboard-first notes app that runs on every platform.", pinned: false,
             edits: ["Created"]),
        Note(id: 4, title: "Reading", body: "Finish the chapter on type inference.", pinned: false,
             edits: ["Created"]),
        Note(id: 5, title: "Garden", body: "Water the basil every other day.", pinned: false,
             edits: ["Basil", "Created"]),
    ]
}
