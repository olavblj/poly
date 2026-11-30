import Foundation
import SwiftUI

struct Bookmark: Decodable, Identifiable {
    let catalog_id: String
    let saved_title: String
    var id: String { catalog_id }
}

struct LocalWorkspace {
    let folder = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL.deletingLastPathComponent()

    func invoke(_ arguments: [String]) throws -> Data {
        let task = Process()
        task.executableURL = folder.appendingPathComponent("catalog-host")
        task.arguments = [folder.appendingPathComponent("profile.json").path] + arguments
        var environment = ProcessInfo.processInfo.environment
        if environment["POLY_SQLITE"] == nil {
            let support = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask,
                                                       appropriateFor: nil, create: true).appendingPathComponent("PolyBookmarks")
            try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
            environment["POLY_SQLITE"] = support.appendingPathComponent("bookmarks.sqlite").path
        }
        task.environment = environment
        let output = Pipe()
        task.standardOutput = output
        try task.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        task.waitUntilExit()
        guard task.terminationStatus == 0 else {
            throw NSError(domain: "Bookmarks", code: 1, userInfo: [NSLocalizedDescriptionKey: "Workspace operation failed. Check the catalog ID and service connection."])
        }
        return data
    }

    func refresh(saving id: String? = nil) throws -> [Bookmark] {
        if let id { _ = try invoke(["save", id]) }
        return try JSONDecoder().decode([Bookmark].self, from: invoke(["list"]))
    }
}

struct BookmarksView: View {
    @State private var entries: [Bookmark] = []
    @State private var catalogID = ""
    @State private var error = ""
    @State private var busy = false

    @MainActor func refresh(saving id: String? = nil) async {
        busy = true
        defer { busy = false }
        do {
            entries = try await Task.detached { try LocalWorkspace().refresh(saving: id) }.value
            error = ""
        } catch { self.error = error.localizedDescription }
    }

    var body: some View {
        VStack(alignment: .leading) {
            HStack {
                TextField("Catalog ID", text: $catalogID)
                Button("Save bookmark") {
                    let id = catalogID
                    Task { await refresh(saving: id) }
                }.disabled(busy || catalogID.isEmpty)
            }
            if !error.isEmpty { Text(error).foregroundStyle(.red) }
            List(entries) { Text("\( $0.saved_title ) (\( $0.id ))") }
        }.padding().frame(minWidth: 360, minHeight: 240).task { await refresh() }
    }
}

@main
struct BookmarksApp: App {
    init() {
        // Headless integration entry point uses the same client as the view.
        if CommandLine.arguments.count == 3 && CommandLine.arguments[1] == "--save-and-list" {
            do {
                let rows = try LocalWorkspace().refresh(saving: CommandLine.arguments[2])
                for row in rows { print(row.id, row.saved_title) }
                exit(0)
            } catch { print(error.localizedDescription); exit(1) }
        }
    }
    var body: some Scene { WindowGroup("Catalog bookmarks") { BookmarksView() } }
}
