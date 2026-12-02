import SwiftUI

// The list of notes, pinned first. ↑ ↓ (or k j) move, p pins.

struct NotesList: View {
    @EnvironmentObject var store: NotesStore

    var body: some View {
        List(selection: Binding(get: { store.selected }, set: { store.selected = $0 })) {
            if !store.pinned.isEmpty {
                Section("Pinned") { ForEach(store.pinned) { row($0) } }
            }
            Section("Notes") { ForEach(store.others) { row($0) } }
        }
        .overlay { if !store.loaded { ProgressView() } }
        .polyKeys(.section, [
            PolyKeyCommand("list.down", "down", "Next note", group: "Move") { _ in store.move(1) },
            PolyKeyCommand("list.up", "up", "Previous note", group: "Move") { _ in store.move(-1) },
            PolyKeyCommand("list.j", "j", "Next note", group: "Move", hidden: true) { _ in store.move(1) },
            PolyKeyCommand("list.k", "k", "Previous note", group: "Move", hidden: true) { _ in store.move(-1) },
            PolyKeyCommand("list.pin", "p", "Pin or unpin", when: { store.selected != nil }) { _ in store.togglePin() },
        ])
    }

    func row(_ note: Note) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 4) {
                if note.pinned { Image(systemName: "pin.fill").font(.caption2).foregroundStyle(.orange) }
                Text(note.title).font(.body.weight(.medium))
            }
            Text(note.body).font(.caption).foregroundStyle(.secondary).lineLimit(1)
        }
        .padding(.vertical, 2)
        .tag(note.id)
    }
}
