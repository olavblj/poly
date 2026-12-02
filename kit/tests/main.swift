// Logic tests for the kit modules, compiled with them by `cargo test` on macOS.
import Foundation
import SwiftUI

var failures = 0
func expect(_ ok: @autoclosure () -> Bool, _ what: String, line: Int = #line) {
    if !ok() { failures += 1; print("FAIL line \(line): \(what)") }
}

@main struct KitTests {
    @MainActor static func main() {
        // Open tokens
        let t = PolyOpen.parse("settings tab:plan  item:a:b")
        expect(t == [.init(name: "settings", value: nil), .init(name: "tab", value: "plan"), .init(name: "item", value: "a:b")], "open tokens")

        // Key specs and presses
        var d = 0
        expect(PolyKeySpec("shift+right").matches(PolyKeyPress("right", shift: true), digit: &d), "shift+right")
        expect(!PolyKeySpec("right").matches(PolyKeyPress("right", shift: true), digit: &d), "right is not shift+right")
        expect(PolyKeySpec("a").matches(PolyKeyPress("A", shift: true), digit: &d), "a takes A")
        expect(!PolyKeySpec("a").matches(PolyKeyPress("a", command: true), digit: &d), "a is not cmd+a")
        expect(PolyKeySpec("cmd+return").matches(PolyKeyPress(token: "cmd+return")!, digit: &d), "cmd+return token")
        expect(PolyKeySpec("1-9").matches(PolyKeyPress("7"), digit: &d) && d == 7, "digits")
        expect(PolyKeySpec("+").key == "+" && PolyKeySpec("shift++").shift, "plus")
        expect(PolyKeySpec("?").matches(PolyKeyPress(token: "?")!, digit: &d), "question mark")
        expect(PolyKeySpec("cmd+[").caps == ["⌘", "["], "caps")

        // Routing priority and blockers
        var ran: [String] = []
        func entry(_ scope: PolyKeyScope, _ order: Int, _ id: String, _ keys: String, inFields: Bool = false, when: Bool = true) -> PolyKeyEntry {
            PolyKeyEntry(scope: scope, order: order, command: PolyKeyCommand(id, keys, id, inFields: inFields, when: { when }) { _ in ran.append(id) })
        }
        let entries = [entry(.card, 1, "card.down", "down"), entry(.page, 5, "page.down", "down"),
                       entry(.page, 4, "page.a", "a"), entry(.overlay, 2, "overlay.esc", "esc"),
                       entry(.page, 3, "page.x", "x", when: false), entry(.page, 2, "page.field", "cmd+return", inFields: true)]
            .sorted { ($0.scope, $0.order) > ($1.scope, $1.order) }
        func pick(_ token: String, _ context: PolyKeyContext = .init()) -> String? {
            PolyKeyRouter.choose(PolyKeyPress(token: token)!, among: entries, context: context)?.entry.command.id
        }
        expect(pick("down") == "card.down", "card beats page")
        expect(pick("x") == nil, "when false")
        expect(pick("a", .init(typing: true)) == nil, "typing blocks letters")
        expect(pick("cmd+return", .init(typing: true)) == "page.field", "inFields runs while typing")
        expect(pick("down", .init(ownsArrows: true)) == nil, "a focused list keeps the arrows")
        expect(pick("a", .init(suspended: true)) == nil && pick("esc", .init(suspended: true)) == "overlay.esc", "suspended: overlay only")

        // Card stack
        let stack = PolyCardStack<String>()
        stack.open("review", from: "item-1")
        stack.open("check", from: "item-1")
        expect(stack.cards == ["review", "check"] && stack.previous == "review", "same page continues the session")
        stack.open("check", from: "item-1")
        expect(stack.cards.count == 2, "reopening the top card does nothing")
        stack.pageChanged(to: "item-1")
        expect(stack.cards.count == 2, "same page keeps cards")
        stack.open("task", from: "item-2")
        expect(stack.cards == ["task"], "another page starts a new session")
        expect(stack.escape() && stack.cards.isEmpty && !stack.escape(), "escape pops, then nothing")
        stack.open("a", from: "item-3"); stack.pageChanged(to: "item-4")
        expect(stack.cards.isEmpty, "page change closes the old page's cards")

        // History
        var place = 1
        let nav = PolyNavigator<Int>(read: { place }, restore: { place = $0 })
        place = 2; nav.record()
        expect(!nav.canGoBack, "no history before start")
        nav.start()
        place = 3; nav.record()
        place = 4; nav.record()
        nav.record()
        expect(nav.past == [2, 3], "one entry per change")
        nav.back()
        expect(place == 3 && nav.ahead == [4], "back restores")
        nav.forward()
        expect(place == 4 && nav.past == [2, 3], "forward restores")
        nav.back(); place = 9
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        nav.record()
        expect(nav.ahead.isEmpty && nav.past == [2, 3], "a new place clears forward")

        print(failures == 0 ? "kit tests passed" : "\(failures) kit test(s) failed")
        exit(failures == 0 ? 0 : 1)
    }
}
