// poly-navigation: the navigation every app rebuilds, configured instead of copied.
//
// PolyNavigator — ONE back/forward history of places. A place is a value the app defines (the
// section, the open item, the cards over it…). Changes that arrive together become one entry;
// back and forward restore whole places.
//
//     struct Place: Equatable { var section: Section; var item: String?; var cards: [Route] }
//     let navigator = PolyNavigator<Place>(read: { store.place }, restore: { store.place = $0 })
//     navigator.observe(store)           // any ObservableObject whose changes may move the place
//     navigator.start()                  // once launch and restoration have settled
//     navigator.back(); navigator.forward(); navigator.canGoBack
//
// On macOS `navigator.installPointerGestures()` also walks it with the mouse's back/forward
// buttons and a two-finger swipe.
//
// PolyCardStack — sub-pages opened as cards over the page they came from. Cards belong to their
// origin (the page that opened them): opening from the same page continues the session (‹ goes
// to the previous card), opening from another page starts a new one, and when the page changes
// `pageChanged(to:)` closes cards that belonged to the old page. Draw it with PolyCardLayer or
// your own view over `cards`.
//
//     stack.open(.review(id), from: item.id)   // from the page showing `item`
//     .onChange(of: store.item) { stack.pageChanged(to: $1) }
//
// PolyEscape — Esc goes up one level, through the chain a window's views register, innermost
// (latest) first; each step returns true if it closed something. Fields, popovers and sheets keep
// their own Esc. On macOS an Esc nothing handles never leaves full screen
// (`PolyEscape.keepsFullScreen`, default true).
//
//     ContentView().polyEscape { stack.escape() }   // close the top card
//     Sidebar().polyEscape { store.closeItem() }

import Combine
import Foundation
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

// MARK: History

@MainActor public final class PolyNavigator<Place: Equatable>: ObservableObject {
    @Published public private(set) var past: [Place] = []
    @Published public private(set) var ahead: [Place] = []
    public private(set) var current: Place?
    public var limit = 200

    private let read: () -> Place
    private let apply: (Place) -> Void
    private var started = false
    private var scheduled = false
    private var restoring = false
    private var bag: Set<AnyCancellable> = []
    #if os(macOS)
    private var monitor: Any?
    #endif

    public init(read: @escaping () -> Place, restore: @escaping (Place) -> Void) {
        self.read = read
        self.apply = restore
    }

    /// Records a new place whenever this object is about to change.
    public func observe<O: ObservableObject>(_ object: O) {
        object.objectWillChange.sink { [weak self] _ in self?.changed() }.store(in: &bag)
    }

    /// Starts keeping history; until then, places update without entries (launch, restoration).
    public func start() {
        started = true
        current = read()
    }

    /// Something a place is made of changed: read the place once, on the next turn of the run loop.
    public func changed() {
        guard !scheduled else { return }
        scheduled = true
        DispatchQueue.main.async { [weak self] in
            self?.scheduled = false
            self?.record()
        }
    }

    /// Reads the place now (tests, or when a change must land before something else).
    public func record() {
        guard !restoring else { return }
        let now = read()
        guard now != current else { return }
        if let before = current, started {
            past.append(before)
            if past.count > limit { past.removeFirst(past.count - limit) }
            if !ahead.isEmpty { ahead = [] }
        }
        current = now
    }

    public var canGoBack: Bool { !past.isEmpty }
    public var canGoForward: Bool { !ahead.isEmpty }

    public func back() {
        guard let to = past.popLast() else { return }
        ahead.append(current ?? read())
        restore(to)
    }

    public func forward() {
        guard let to = ahead.popLast() else { return }
        past.append(current ?? read())
        restore(to)
    }

    private func restore(_ place: Place) {
        restoring = true
        current = place
        apply(place)
        // Changes the restore itself causes are not new places.
        DispatchQueue.main.async { [weak self] in self?.restoring = false }
    }

    #if os(macOS)
    /// The mouse's back/forward buttons and a two-finger swipe walk this history, in `windows`
    /// (all windows when nil).
    public func installPointerGestures(in windows: ((NSWindow) -> Bool)? = nil) {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.otherMouseDown, .swipe]) { [weak self] event in
            guard let self, let window = event.window, windows?(window) ?? true else { return event }
            let backward: Bool
            if event.type == .otherMouseDown {
                guard event.buttonNumber == 3 || event.buttonNumber == 4 else { return event }
                backward = event.buttonNumber == 3
            } else {
                guard event.deltaX != 0 else { return event }
                backward = event.deltaX > 0
            }
            if backward { self.back() } else { self.forward() }
            return nil
        }
    }
    #endif
}

// MARK: Cards

@MainActor public final class PolyCardStack<Route: Hashable>: ObservableObject {
    /// The open cards, bottom first; the last one shows.
    @Published public private(set) var cards: [Route] = []
    /// The page the cards were opened from.
    public private(set) var origin: AnyHashable?

    public init() {}

    public var top: Route? { cards.last }
    /// The card under the top one: what ‹ goes back to.
    public var previous: Route? { cards.count > 1 ? cards[cards.count - 2] : nil }

    /// Opens a card over the page `origin`. From the same page it continues the session; from
    /// another page it starts a new one. Opening the top card again does nothing.
    public func open(_ route: Route, from origin: AnyHashable) {
        if origin != self.origin || cards.isEmpty {
            self.origin = origin
            cards = [route]
        } else if cards.last != route {
            cards.append(route)
        }
    }

    /// Back to the previous card, or closes the last one.
    public func back() {
        guard !cards.isEmpty else { return }
        cards.removeLast()
        if cards.isEmpty { origin = nil }
    }

    /// Closes the whole session.
    public func close() {
        if !cards.isEmpty { cards = [] }
        origin = nil
    }

    /// The page under the cards changed: cards that belonged to another page close.
    public func pageChanged(to page: AnyHashable?) {
        if !cards.isEmpty, page != origin { close() }
    }

    /// For an Esc chain: closes the top card. True if there was one.
    public func escape() -> Bool {
        guard !cards.isEmpty else { return false }
        back()
        return true
    }

    /// Replaces the cards (restoring a history place).
    public func set(_ cards: [Route], origin: AnyHashable?) {
        self.cards = cards
        self.origin = cards.isEmpty ? nil : origin
    }
}

/// Draws a card stack's top card over `content`: a header with ‹ (the previous card's title) and
/// ×, and the card's body. Keys: Esc via PolyEscape, and ⌘[ goes back a card.
public struct PolyCardLayer<Route: Hashable, Content: View, Card: View>: View {
    @ObservedObject var stack: PolyCardStack<Route>
    let title: (Route) -> String
    let content: Content
    let card: (Route) -> Card

    public init(_ stack: PolyCardStack<Route>, title: @escaping (Route) -> String,
                @ViewBuilder content: () -> Content, @ViewBuilder card: @escaping (Route) -> Card) {
        self.stack = stack; self.title = title; self.content = content(); self.card = card
    }

    public var body: some View {
        ZStack {
            content
            if let top = stack.top {
                VStack(spacing: 0) {
                    HStack(spacing: 8) {
                        if let previous = stack.previous {
                            Button { stack.back() } label: { Label(title(previous), systemImage: "chevron.left") }
                                .buttonStyle(.borderless)
                        }
                        Spacer()
                        Text(title(top)).font(.headline)
                        Spacer()
                        Button { stack.close() } label: { Image(systemName: "xmark") }
                            .buttonStyle(.borderless)
                            .accessibilityLabel("Close")
                    }
                    .padding(12)
                    Divider()
                    card(top).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                }
                .background {
                    // The shadow belongs to the card's shape, not to every line of text on it.
                    RoundedRectangle(cornerRadius: 12, style: .continuous).fill(.background)
                        .shadow(color: .black.opacity(0.12), radius: 16, y: 4)
                }
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.separator))
                .padding(16)
                .transition(.opacity)
                .polyEscape { stack.escape() }
                .polyKeys(.card, [
                    PolyKeyCommand("card.back", "cmd+[", "Previous card", group: "Move", when: { stack.previous != nil }) { _ in stack.back() },
                ])
            }
        }
    }
}

// MARK: Escape

/// A zero-size view that registers Esc steps for its window while it is on screen.
public final class PolyEscapeProbe: PolyPlatformView {
    var step: () -> Bool = { false }
    let order: Int
    init() {
        PolyEscape.counter += 1
        order = PolyEscape.counter
        super.init(frame: .zero)
    }
    required init?(coder: NSCoder) { fatalError() }
    #if os(macOS)
    override public func hitTest(_ point: NSPoint) -> NSView? { nil }
    override public func viewDidMoveToWindow() { super.viewDidMoveToWindow(); moved() }
    #else
    override public func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }
    override public func didMoveToWindow() { super.didMoveToWindow(); moved() }
    #endif
    private func moved() {
        if window != nil {
            PolyEscape.probes.add(self)
            MainActor.assumeIsolated { PolyEscape.install() }
        } else {
            PolyEscape.probes.remove(self)
        }
    }
}

#if os(macOS)
struct PolyEscapeHost: NSViewRepresentable {
    let step: () -> Bool
    func makeNSView(context: Context) -> PolyEscapeProbe { let v = PolyEscapeProbe(); v.step = step; return v }
    func updateNSView(_ v: PolyEscapeProbe, context: Context) { v.step = step }
    static func dismantleNSView(_ v: PolyEscapeProbe, coordinator: ()) { PolyEscape.probes.remove(v) }
}
#else
struct PolyEscapeHost: UIViewRepresentable {
    let step: () -> Bool
    func makeUIView(context: Context) -> PolyEscapeProbe { let v = PolyEscapeProbe(); v.step = step; return v }
    func updateUIView(_ v: PolyEscapeProbe, context: Context) { v.step = step }
    static func dismantleUIView(_ v: PolyEscapeProbe, coordinator: ()) { PolyEscape.probes.remove(v) }
}
#endif

extension View {
    /// Adds a step to the window's Esc chain while this view is on screen. Later (inner) steps
    /// run first; return true when the step closed something.
    public func polyEscape(_ step: @escaping () -> Bool) -> some View {
        background(PolyEscapeHost(step: step).frame(width: 0, height: 0).accessibilityHidden(true))
    }
}

@MainActor public enum PolyEscape {
    nonisolated(unsafe) static var counter = 0
    nonisolated(unsafe) static let probes = NSHashTable<PolyEscapeProbe>.weakObjects()
    /// An Esc nothing handles does not leave full screen (macOS).
    public static var keepsFullScreen = true

    /// Runs the window's chain, innermost first. True when a step closed something.
    @discardableResult public static func handle(_ window: PolyPlatformWindow?) -> Bool {
        let steps = probes.allObjects
            .filter { $0.window != nil && ($0.window === window || window == nil) }
            .sorted { $0.order > $1.order }
        for probe in steps where probe.step() {
            PolyKeyFeed.log("Esc → escape chain")
            return true
        }
        return false
    }

    static var installed = false
    #if os(macOS)
    static var original: IMP?
    #endif

    static func install() {
        guard !installed else { return }
        installed = true
        // Keys nothing took: Esc goes up the chain (POLY_KEYS and iOS keyboards land here).
        PolyKeyRouter.unhandled.append { press, window in
            press.key == "esc" && !press.command && !press.option && !press.control && handle(window)
        }
        #if os(macOS)
        // A real Esc that reaches the window (cancelOperation:) runs the chain first.
        let sel = #selector(NSResponder.cancelOperation(_:))
        guard let method = class_getInstanceMethod(NSWindow.self, sel) else { return }
        let block: @convention(block) (NSWindow, Any?) -> Void = { window, sender in
            if MainActor.assumeIsolated({ handle(window) }) { return }
            if MainActor.assumeIsolated({ keepsFullScreen }) && window.styleMask.contains(.fullScreen) { return }
            typealias Fn = @convention(c) (NSWindow, Selector, Any?) -> Void
            if let original { unsafeBitCast(original, to: Fn.self)(window, sel, sender) }
        }
        let imp = imp_implementationWithBlock(block)
        original = method_getImplementation(method)
        // NSWindow may inherit cancelOperation: from NSResponder; give NSWindow its own then,
        // instead of changing every responder's.
        if !class_addMethod(NSWindow.self, sel, imp, method_getTypeEncoding(method)) {
            original = method_setImplementation(method, imp)
        }
        #endif
    }
}
