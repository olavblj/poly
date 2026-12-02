// poly-keys: one keyboard router for a whole app. Views register the keys they answer while they
// are on screen; every key press goes to exactly ONE command, chosen the same way everywhere:
//
// - only commands in the window the key was pressed in, on a view that is not hidden, whose
//   `when` is true; not while typing in a text field (unless `inFields`); not the arrows while a
//   list/table/slider has focus; not Return/Space on a focused button; while the app says the
//   window is busy (`PolyKeyRouter.suspended`, e.g. a palette is up) only `.overlay` commands;
// - of those, the most specific scope (overlay > card > page > section), then the latest
//   registered.
//
//     List(...)
//         .polyKeys(.page, [
//             PolyKeyCommand("list.next", "down", "Next item", group: "Move") { _ in model.next() },
//             PolyKeyCommand("list.open", "return", "Open") { _ in model.open() },
//             PolyKeyCommand("list.pick", "1-9", "Pick by number") { n in model.pick(n) },
//         ])
//
// Keys are written "left", "shift+right", "cmd+return", "esc", "space", "tab", "a"…"z", "0",
// "1-9", "?", "+", "-". `?` (with no command of its own on screen) toggles the shortcuts sheet:
// show `PolyShortcutsSheet` with `.polyShortcutsOverlay()` or draw `PolyKeyRouter.shared.listed()`
// yourself. Keys nothing takes go on as usual; `PolyKeyRouter.unhandled` hooks see them first
// (poly-navigation answers Esc there).
//
// macOS routes from a local key-down monitor, before SwiftUI focus, so keys work wherever focus
// is; it installs itself when the first `.polyKeys` view appears. iOS (hardware keyboards) routes
// through `.polyKeyRouting()` on the root view.
//
// POLY_KEYS="down down return" plays keys through the same router: in a poly-verify snapshot once
// the page is ready, otherwise POLY_KEYS_AFTER seconds (default 1.5) after launch, 0.4 s apart.
// `wait` skips a beat. Each key prints what took it ("keys: ↓ → list.next").

import Foundation
import SwiftUI
#if os(macOS)
import AppKit
public typealias PolyPlatformView = NSView
public typealias PolyPlatformWindow = NSWindow
#else
import UIKit
public typealias PolyPlatformView = UIView
public typealias PolyPlatformWindow = UIWindow
#endif

// MARK: Keys

/// Who a command belongs to, least to most specific. The more specific wins a key.
public enum PolyKeyScope: Int, Comparable {
    /// A column beside the page (a list next to the page).
    case section
    /// The page shown.
    case page
    /// A card or sub-page over the page.
    case card
    /// Something over everything (a sheet, the shortcuts list).
    case overlay
    public static func < (a: PolyKeyScope, b: PolyKeyScope) -> Bool { a.rawValue < b.rawValue }
}

/// One key press, from any source (keyboard, POLY_KEYS), in platform-neutral form.
public struct PolyKeyPress: Equatable {
    /// "left", "right", "up", "down", "return", "space", "esc", "tab", or the typed character.
    public var key: String
    public var shift = false, command = false, option = false, control = false
    public var isRepeat = false

    public init(_ key: String, shift: Bool = false, command: Bool = false, option: Bool = false,
                control: Bool = false, isRepeat: Bool = false) {
        self.key = key; self.shift = shift; self.command = command; self.option = option
        self.control = control; self.isRepeat = isRepeat
    }

    /// A press as POLY_KEYS writes it: "shift+right", "cmd+return", "a", "?".
    public init?(token: String) {
        let spec = PolyKeySpec(token)
        guard !spec.key.isEmpty, spec.key != "1-9" else { return nil }
        self.init(spec.key == "?" ? "?" : (spec.shift && spec.key.count == 1 ? spec.key.uppercased() : spec.key),
                  shift: spec.shift || spec.key == "?", command: spec.command, option: spec.option, control: spec.control)
    }

    public var isArrow: Bool { ["left", "right", "up", "down"].contains(key) }
}

/// A key as commands write it: its modifiers and the key.
public struct PolyKeySpec: Equatable {
    public var shift = false, command = false, option = false, control = false
    public var key: String

    public init(_ text: String) {
        let parts = text.lowercased().split(separator: "+", omittingEmptySubsequences: false).map(String.init)
        // "+" alone (or "shift++") is the plus key.
        var rest = parts
        if text.hasSuffix("+") { rest = Array(parts.dropLast(2)) + ["+"] }
        key = rest.last ?? ""
        for m in rest.dropLast() {
            switch m {
            case "shift": shift = true
            case "cmd", "command": command = true
            case "opt", "option", "alt": option = true
            case "ctrl", "control": control = true
            default: break
            }
        }
    }

    /// The caps to draw, in order: ["⇧", "→"].
    public var caps: [String] {
        var c: [String] = []
        if control { c.append("⌃") }
        if option { c.append("⌥") }
        if shift { c.append("⇧") }
        if command { c.append("⌘") }
        switch key {
        case "left": c.append("←")
        case "right": c.append("→")
        case "up": c.append("↑")
        case "down": c.append("↓")
        case "return": c.append("↵")
        case "space": c.append("Space")
        case "esc": c.append("Esc")
        case "tab": c.append("⇥")
        case "1-9": c.append("1–9")
        case "-": c.append("−")
        default: c.append(key.uppercased())
        }
        return c
    }

    static let named: Set<String> = ["left", "right", "up", "down", "return", "space", "esc", "tab"]

    /// Whether a press is this key; for "1-9", the digit pressed goes to `digit`.
    public func matches(_ p: PolyKeyPress, digit: inout Int) -> Bool {
        guard p.command == command, p.option == option, p.control == control else { return false }
        let typed = p.key.lowercased()
        switch key {
        case _ where Self.named.contains(key): return typed == key && p.shift == shift
        case "1-9":
            guard let n = Int(p.key), (1...9).contains(n) else { return false }
            digit = n
            return true
        case "?": return p.key == "?"
        case "+": return p.key == "+" || p.key == "="
        case "-": return p.key == "-" || p.key == "−" || p.key == "_"
        default:
            // Letters and digits: either case, unless the command asks for shift.
            return typed == key && key.count == 1 && (!shift || p.shift)
        }
    }
}

/// One key and what it does.
public struct PolyKeyCommand: Identifiable {
    public let id: String
    public let keys: String
    public let label: String
    /// The shortcuts sheet's group ("Move", "Page", …).
    public var group: String
    /// Left out of the shortcuts sheet (a second key for the same thing).
    public var hidden: Bool
    /// Also runs while typing in a field.
    public var inFields: Bool
    public var when: () -> Bool
    /// Runs with the digit pressed for "1-9" (0 otherwise).
    public let run: (Int) -> Void

    public init(_ id: String, _ keys: String, _ label: String, group: String = "Page", hidden: Bool = false,
                inFields: Bool = false, when: @escaping () -> Bool = { true }, run: @escaping (Int) -> Void) {
        self.id = id; self.keys = keys; self.label = label; self.group = group; self.hidden = hidden
        self.inFields = inFields; self.when = when; self.run = run
    }

    public var caps: [String] { PolyKeySpec(keys).caps }
}

/// What has focus when a key arrives: decides which commands may take it.
public struct PolyKeyContext {
    /// A text field or editor is being typed in.
    public var typing = false
    /// A list, table or slider has focus and moves with the arrows itself.
    public var ownsArrows = false
    /// A focused button answers Return and Space itself.
    public var ownsEnter = false
    /// The app has something up that takes the keys (`PolyKeyRouter.suspended`).
    public var suspended = false
    public init(typing: Bool = false, ownsArrows: Bool = false, ownsEnter: Bool = false, suspended: Bool = false) {
        self.typing = typing; self.ownsArrows = ownsArrows; self.ownsEnter = ownsEnter; self.suspended = suspended
    }
}

/// A command as the router sees it: where it is registered and in what order.
public struct PolyKeyEntry {
    public var scope: PolyKeyScope
    public var order: Int
    public var command: PolyKeyCommand
    public init(scope: PolyKeyScope, order: Int, command: PolyKeyCommand) {
        self.scope = scope; self.order = order; self.command = command
    }
}

// MARK: Registry

/// A zero-size view that holds a view's commands while it is in a window.
public final class PolyKeyProbe: PolyPlatformView {
    var scope: PolyKeyScope = .page
    var commands: [PolyKeyCommand] = []
    let order: Int

    init() {
        PolyKeyRouter.counter += 1
        order = PolyKeyRouter.counter
        super.init(frame: .zero)
    }
    required init?(coder: NSCoder) { fatalError() }

    #if os(macOS)
    override public func hitTest(_ point: NSPoint) -> NSView? { nil }
    override public func viewDidMoveToWindow() { super.viewDidMoveToWindow(); moved() }
    var onScreen: Bool { window != nil && !isHiddenOrHasHiddenAncestor }
    #else
    override public func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }
    override public func didMoveToWindow() { super.didMoveToWindow(); moved() }
    var onScreen: Bool {
        guard window != nil else { return false }
        var v: UIView? = self
        while let view = v { if view.isHidden || view.alpha == 0 { return false }; v = view.superview }
        return true
    }
    #endif

    private func moved() {
        if window != nil {
            PolyKeyRouter.probes.add(self)
            MainActor.assumeIsolated { PolyKeyRouter.install() }
        } else {
            PolyKeyRouter.probes.remove(self)
        }
    }
}

#if os(macOS)
struct PolyKeyHost: NSViewRepresentable {
    let scope: PolyKeyScope
    let commands: [PolyKeyCommand]
    func makeNSView(context: Context) -> PolyKeyProbe { let v = PolyKeyProbe(); v.scope = scope; v.commands = commands; return v }
    func updateNSView(_ v: PolyKeyProbe, context: Context) { v.scope = scope; v.commands = commands }
    static func dismantleNSView(_ v: PolyKeyProbe, coordinator: ()) { v.commands = []; PolyKeyRouter.probes.remove(v) }
}
#else
struct PolyKeyHost: UIViewRepresentable {
    let scope: PolyKeyScope
    let commands: [PolyKeyCommand]
    func makeUIView(context: Context) -> PolyKeyProbe { let v = PolyKeyProbe(); v.scope = scope; v.commands = commands; return v }
    func updateUIView(_ v: PolyKeyProbe, context: Context) { v.scope = scope; v.commands = commands }
    static func dismantleUIView(_ v: PolyKeyProbe, coordinator: ()) { v.commands = []; PolyKeyRouter.probes.remove(v) }
}
#endif

extension View {
    /// Registers this view's keys while it is on screen. The closures are read fresh on every update.
    public func polyKeys(_ scope: PolyKeyScope, _ commands: [PolyKeyCommand]) -> some View {
        background(PolyKeyHost(scope: scope, commands: commands).frame(width: 0, height: 0).accessibilityHidden(true))
    }
}

// MARK: Router

@MainActor public final class PolyKeyRouter: ObservableObject {
    public static let shared = PolyKeyRouter()
    nonisolated(unsafe) static var counter = 0
    nonisolated(unsafe) static let probes = NSHashTable<PolyKeyProbe>.weakObjects()

    /// True while the app shows something that should take the keys (a palette, a modal of its
    /// own): only `.overlay` commands run then.
    public static var suspended: (PolyPlatformWindow?) -> Bool = { _ in false }
    /// Asked, in order, about a key no command took. True when the hook handled it.
    public static var unhandled: [(PolyKeyPress, PolyPlatformWindow?) -> Bool] = []
    /// Extra rows for the shortcuts sheet: the app's menu keys.
    public static var appKeys: [(keys: String, label: String)] = []
    /// The order of groups in the sheet; others follow alphabetically, "App" last.
    public static var groupOrder: [String] = ["Move", "Page"]

    /// The shortcuts sheet (`?`), and the window it lists.
    @Published public var sheetShown = false
    public weak var sheetWindow: PolyPlatformWindow?

    static var installed = false
    #if os(macOS)
    static var monitor: Any?
    #endif

    /// Starts routing. Called by the first `.polyKeys` view; safe to call again.
    public static func install() {
        guard !installed else { return }
        installed = true
        #if os(macOS)
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard let press = press(event) else { return event }
            return route(press, in: event.window, context: context(of: event.window, press: press)) ? nil : event
        }
        #endif
        PolyKeyFeed.startIfAsked()
    }

    /// The commands registered in a window, best first.
    public static func live(in window: PolyPlatformWindow?) -> [PolyKeyEntry] {
        probes.allObjects
            .filter { ($0.window === window || window == nil) && $0.onScreen }
            .flatMap { p in p.commands.map { PolyKeyEntry(scope: p.scope, order: p.order, command: $0) } }
            .sorted { ($0.scope, $0.order) > ($1.scope, $1.order) }
    }

    /// The command a press goes to, if any (pure: no side effects). `entries` are best first.
    public static func choose(_ press: PolyKeyPress, among entries: [PolyKeyEntry],
                              context: PolyKeyContext) -> (entry: PolyKeyEntry, digit: Int)? {
        let enter = press.key == "return" || press.key == "space"
        for entry in entries {
            let c = entry.command
            var digit = 0
            guard PolyKeySpec(c.keys).matches(press, digit: &digit) else { continue }
            if context.typing && !c.inFields { continue }
            if context.suspended && entry.scope != .overlay { continue }
            if press.isArrow && context.ownsArrows { continue }
            if enter && context.ownsEnter { continue }
            guard c.when() else { continue }
            return (entry, digit)
        }
        return nil
    }

    /// Runs the command a press belongs to, else the `?` sheet, else the unhandled hooks.
    @discardableResult public static func route(_ press: PolyKeyPress, in window: PolyPlatformWindow?,
                                                context: PolyKeyContext) -> Bool {
        if let (entry, digit) = choose(press, among: live(in: window), context: context) {
            // Held keys repeat only for moving through something; a decision runs once.
            if press.isRepeat && !press.isArrow { return true }
            entry.command.run(digit)
            PolyKeyFeed.log("\(PolyKeySpec(entry.command.keys).caps.joined()) → \(entry.command.id)")
            return true
        }
        if press.key == "?", !context.typing, !context.suspended, !press.command, !press.control, !press.option {
            // Pressed over another window: the sheet moves to this one rather than closing.
            if shared.sheetWindow !== window { shared.sheetWindow = window; shared.sheetShown = true } else { shared.sheetShown.toggle() }
            PolyKeyFeed.log("? → shortcuts \(shared.sheetShown ? "shown" : "hidden")")
            return true
        }
        for hook in unhandled where hook(press, window) { return true }
        return false
    }

    /// What the sheet lists: the window's keys (each id and key once: the one that wins), by
    /// group, then the app's keys.
    public func listed() -> [(group: String, rows: [(caps: [String], label: String)])] {
        var seen = Set<String>(), keys = Set<String>()
        var rows: [(group: String, caps: [String], label: String)] = []
        for entry in Self.live(in: sheetWindow) where entry.scope != .overlay {
            let c = entry.command
            guard !c.hidden, !seen.contains(c.id), !keys.contains(c.keys), c.when() else { continue }
            seen.insert(c.id); keys.insert(c.keys)
            rows.append((c.group, c.caps, c.label))
        }
        let groups = Dictionary(grouping: rows, by: \.group)
        let order = Self.groupOrder
        var out = groups.keys.sorted { (order.firstIndex(of: $0) ?? order.count, $0) < (order.firstIndex(of: $1) ?? order.count, $1) }
            .map { g in (group: g, rows: groups[g]!.map { (caps: $0.caps, label: $0.label) }) }
        if !Self.appKeys.isEmpty {
            out.append((group: "App", rows: Self.appKeys.map { (caps: PolyKeySpec($0.keys).caps, label: $0.label) }))
        }
        return out
    }

    #if os(macOS)
    /// An AppKit key event as a press.
    public static func press(_ e: NSEvent) -> PolyKeyPress? {
        guard e.type == .keyDown else { return nil }
        let f = e.modifierFlags
        let key: String
        switch e.keyCode {
        case 123: key = "left"
        case 124: key = "right"
        case 125: key = "down"
        case 126: key = "up"
        case 36, 76: key = "return"
        case 49: key = "space"
        case 53: key = "esc"
        case 48: key = "tab"
        default:
            // With ⌘/⌃/⌥ the typed character is the plain one (⌘A is "a").
            let chars = (f.intersection([.command, .control, .option]).isEmpty ? e.characters : e.charactersIgnoringModifiers) ?? ""
            guard chars.count == 1 else { return nil }
            key = chars
        }
        return PolyKeyPress(key, shift: f.contains(.shift), command: f.contains(.command), option: f.contains(.option),
                            control: f.contains(.control), isRepeat: e.isARepeat)
    }

    /// What has focus in an AppKit window.
    public static func context(of window: NSWindow?, press: PolyKeyPress) -> PolyKeyContext {
        let responder = window?.firstResponder
        return PolyKeyContext(
            typing: (responder as? NSTextView)?.isEditable == true || responder is NSTextField,
            ownsArrows: responder is NSTableView || responder is NSSlider || responder is NSSegmentedControl,
            ownsEnter: responder is NSButton,
            suspended: window?.attachedSheet != nil || suspended(window))
    }
    #endif
}

#if os(iOS)
extension View {
    /// Routes hardware-keyboard presses through poly-keys (iOS). Put it on the root view.
    public func polyKeyRouting() -> some View {
        focusable()
            .focusEffectDisabled()
            .onKeyPress(phases: .down) { k in
                guard let press = PolyKeyRouter.press(k) else { return .ignored }
                return PolyKeyRouter.route(press, in: nil, context: PolyKeyContext(suspended: PolyKeyRouter.suspended(nil))) ? .handled : .ignored
            }
            .onAppear { PolyKeyRouter.install() }
    }
}

extension PolyKeyRouter {
    /// A SwiftUI key press as a poly press.
    public static func press(_ k: KeyPress) -> PolyKeyPress? {
        let key: String
        switch k.key {
        case .leftArrow: key = "left"
        case .rightArrow: key = "right"
        case .upArrow: key = "up"
        case .downArrow: key = "down"
        case .return: key = "return"
        case .space: key = "space"
        case .escape: key = "esc"
        case .tab: key = "tab"
        default:
            guard k.characters.count == 1 else { return nil }
            key = k.characters
        }
        return PolyKeyPress(key, shift: k.modifiers.contains(.shift), command: k.modifiers.contains(.command),
                            option: k.modifiers.contains(.option), control: k.modifiers.contains(.control),
                            isRepeat: k.phase == .repeat)
    }
}
#endif

// MARK: Shortcuts sheet

/// A plain shortcuts sheet listing `PolyKeyRouter.shared.listed()`. Style it, or draw your own.
public struct PolyShortcutsSheet: View {
    @ObservedObject var router = PolyKeyRouter.shared
    public init() {}
    public var body: some View {
        let groups = router.listed()
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Keyboard shortcuts").font(.title3.weight(.semibold))
                Spacer()
                Button("Close") { router.sheetShown = false }.keyboardShortcut(.cancelAction)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    ForEach(groups, id: \.group) { g in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(g.group).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                            ForEach(Array(g.rows.enumerated()), id: \.offset) { _, row in
                                HStack {
                                    Text(row.label)
                                    Spacer(minLength: 12)
                                    Text(row.caps.joined(separator: " ")).font(.callout.monospaced()).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(20)
        .frame(maxWidth: 560)
        .fixedSize(horizontal: false, vertical: true)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .frame(maxHeight: 520)
        .polyKeys(.overlay, [
            PolyKeyCommand("shortcuts.close", "esc", "Close shortcuts") { _ in router.sheetShown = false },
            PolyKeyCommand("shortcuts.toggle", "?", "Close shortcuts", hidden: true) { _ in router.sheetShown = false },
        ])
    }
}

extension View {
    /// Shows `PolyShortcutsSheet` over this view while `?` has it open.
    public func polyShortcutsOverlay() -> some View { overlay { PolyShortcutsOverlay() } }
}

struct PolyShortcutsOverlay: View {
    @ObservedObject var router = PolyKeyRouter.shared
    var body: some View {
        if router.sheetShown {
            ZStack {
                Color.black.opacity(0.15).ignoresSafeArea().onTapGesture { router.sheetShown = false }
                PolyShortcutsSheet()
            }
        }
    }
}

// MARK: Playing keys (POLY_KEYS)

@MainActor public enum PolyKeyFeed {
    static var logging: Bool { PolyHeadless.env("POLY_KEYS") != nil }
    static func log(_ s: String) { if logging { PolyVerify.log("keys: " + s) } }
    static var started = false

    static func startIfAsked() {
        guard !started, let spec = PolyHeadless.env("POLY_KEYS") else { return }
        started = true
        let tokens = spec.split(separator: " ").map(String.init)
        let play = { () -> TimeInterval in
            for (i, token) in tokens.enumerated() {
                DispatchQueue.main.asyncAfter(deadline: .now() + Double(i) * 0.4) { press(token) }
            }
            return Double(tokens.count) * 0.4
        }
        if PolyHeadless.arguments.contains("--snapshot") {
            PolyVerify.onReady.append(play)
        } else {
            let after = Double(PolyHeadless.env("POLY_KEYS_AFTER") ?? "") ?? 1.5
            DispatchQueue.main.asyncAfter(deadline: .now() + after) { _ = play() }
        }
    }

    /// Plays one POLY_KEYS token as if it were typed.
    public static func press(_ token: String) {
        guard token != "wait" else { return }
        guard let press = PolyKeyPress(token: token) else { log("\(token): not a key"); return }
        #if os(macOS)
        let window = NSApp.keyWindow ?? NSApp.windows.first { $0.isVisible && $0.contentView != nil }
        let context = PolyKeyRouter.context(of: window, press: press)
        if PolyKeyRouter.route(press, in: window, context: context) { return }
        if let window, let event = event(press, window: window) {
            if window.performKeyEquivalent(with: event) { log("\(token) → key equivalent"); return }
            // Typing: a field with focus takes the key, as it would from the keyboard.
            if context.typing, let r = window.firstResponder { r.keyDown(with: event); log("\(token) → typed"); return }
        }
        #else
        if PolyKeyRouter.route(press, in: nil, context: PolyKeyContext(suspended: PolyKeyRouter.suspended(nil))) { return }
        #endif
        log("\(token) → nothing took it")
    }

    #if os(macOS)
    static func event(_ p: PolyKeyPress, window: NSWindow) -> NSEvent? {
        var flags: NSEvent.ModifierFlags = []
        if p.shift { flags.insert(.shift) }
        if p.command { flags.insert(.command) }
        if p.option { flags.insert(.option) }
        if p.control { flags.insert(.control) }
        let code: UInt16, chars: String
        func fn(_ u: Int) -> String { String(Character(UnicodeScalar(u)!)) }
        switch p.key {
        case "left": code = 123; chars = fn(NSLeftArrowFunctionKey)
        case "right": code = 124; chars = fn(NSRightArrowFunctionKey)
        case "down": code = 125; chars = fn(NSDownArrowFunctionKey)
        case "up": code = 126; chars = fn(NSUpArrowFunctionKey)
        case "return": code = 36; chars = "\r"
        case "space": code = 49; chars = " "
        case "esc": code = 53; chars = "\u{1b}"
        case "tab": code = 48; chars = "\t"
        default: code = 0; chars = p.key
        }
        if (123...126).contains(code) { flags.formUnion([.numericPad, .function]) }
        return NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                context: nil, characters: chars, charactersIgnoringModifiers: chars.lowercased(),
                                isARepeat: false, keyCode: code)
    }
    #endif
}
