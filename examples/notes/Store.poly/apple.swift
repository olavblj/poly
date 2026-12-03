import SwiftUI

// The notes and where the person is. A library: every feature uses it.

struct Note: Identifiable, Hashable, Codable {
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
            if let selected { PolySettings("poly-notes").set("selected", String(selected)) }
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

    @Published var error: String?

    /// Loads the notes, then applies POLY_OPEN: `note:ID` opens a note, `history` / `share` open
    /// its cards. On macOS they come from the shared Rust host (notes-host beside the app, JSON
    /// lines over a pipe, as on Windows and Linux); iOS cannot start processes and keeps its own.
    func load() async {
        guard !loaded else { return }
        #if os(macOS)
        do { notes = try await Self.host.ask(["op": "list"]) } catch { self.error = "\(error)" }
        #else
        notes = Self.seed
        #endif
        let remembered = PolySettings("poly-notes").get("selected").flatMap(Int.init)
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
        guard let id = selected else { return }
        #if os(macOS)
        Task { do { notes = try await Self.host.ask(["op": "pin", "id": id]) } catch { self.error = "\(error)" } }
        #else
        guard let i = notes.firstIndex(where: { $0.id == id }) else { return }
        notes[i].pinned.toggle()
        notes = notes.filter(\.pinned) + notes.filter { !$0.pinned }
        #endif
    }

    #if os(macOS)
    static let host = NotesHost()
    #endif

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

#if os(macOS)
/// The Rust host beside the executable: one request line out, one answer line back.
final class NotesHost: @unchecked Sendable {
    struct Failure: Error, CustomStringConvertible { let description: String }
    private let lock = NSLock()
    private var process: Process?
    private var input: FileHandle?
    private var output: FileHandle?
    private var buffer = Data()

    private func start() throws {
        let exe = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath()
        let host = exe.deletingLastPathComponent().appendingPathComponent("notes-host")
        let data = PolyHeadless.active
            ? FileManager.default.temporaryDirectory.appendingPathComponent("poly-headless-\(getpid())")
            : FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("poly-notes")
        let p = Process()
        p.executableURL = host
        p.arguments = ["--data", data.path]
        let inPipe = Pipe(), outPipe = Pipe()
        p.standardInput = inPipe
        p.standardOutput = outPipe
        try p.run()
        process = p; input = inPipe.fileHandleForWriting; output = outPipe.fileHandleForReading
    }

    func ask(_ request: [String: Any]) async throws -> [Note] {
        try await Task.detached { try self.askNow(request) }.value
    }

    private func askNow(_ request: [String: Any]) throws -> [Note] {
        lock.lock(); defer { lock.unlock() }
        if process?.isRunning != true { try start() }
        var line = try JSONSerialization.data(withJSONObject: request)
        line.append(0x0A)
        try input?.write(contentsOf: line)
        while !buffer.contains(0x0A) {
            // availableData returns what has arrived (read(upToCount:) would wait for the count).
            guard let chunk = output?.availableData, !chunk.isEmpty else { throw Failure(description: "the host stopped") }
            buffer.append(chunk)
        }
        let end = buffer.firstIndex(of: 0x0A)!
        let answer = buffer[..<end]
        buffer.removeSubrange(...end)
        struct Answer: Decodable { let ok: Bool; let error: String?; let notes: [Note]? }
        let decoded = try JSONDecoder().decode(Answer.self, from: answer)
        guard decoded.ok, let notes = decoded.notes else { throw Failure(description: decoded.error ?? "host error") }
        return notes
    }
}
#endif
