// poly-verify: lets an agent check a poly app's UI and data without a person's screen, account
// or network. Use it with `"uses": ["poly-verify"]` in a module.json; it compiles for macOS and iOS.
//
// Wire it once, first thing at launch (in the App's init):
//
//     PolyVerify.run(
//         root: { AnyView(RootView().environmentObject(Store.shared)) },   // what a snapshot draws (macOS)
//         ready: { Store.shared.loaded },                                  // when the page is worth drawing
//         checks: [PolyCheck("counts", "list and badge agree") { … return .pass("12 items") }])
//
// Configure everything else (poly-keys' appKeys, hooks) before this call. A normal launch returns
// at once. These runs never return:
//
//     App --snapshot OUT.png [--size 1440x900] [--wait 10] [--appearance light|dark]
//         Draws the app off screen and writes a PNG. Waits until `ready()` (at most --wait seconds),
//         plays POLY_KEYS, lets the page settle, captures, exits 0. Exits 3 if it was never ready
//         (the PNG is still written). macOS draws `root` in a window below the desktop, so it never
//         shows on screen or needs screen-recording permission; iOS captures the app's own window
//         (its size is the simulator's).
//     App --check [NAME|list]
//         Runs one check, or all, prints "ok NAME: …" or "FAIL NAME: …", exits 0, 1 on a failure,
//         2 for an unknown name.
//
// Both runs are headless (`PolyHeadless.active`): `PolyHeadless.defaults` is an empty defaults
// suite of their own (use it instead of UserDefaults.standard for anything the app remembers),
// and URLSession.shared requests fail as offline unless POLY_ALLOW_NETWORK=1. POLY_HEADLESS=1
// makes any run headless.
//
// Environment, read the same way by every poly app:
//   POLY_OPEN="settings tab:plan item:42"  where to open: tokens the app reads with PolyOpen.
//   POLY_KEYS="down down return"           keys played through poly-keys once ready.
//   POLY_APPEARANCE=light|dark             the appearance (same as --appearance).

import Foundation
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

// MARK: Headless runs

public enum PolyHeadless {
    static let arguments = CommandLine.arguments

    static func env(_ key: String) -> String? {
        ProcessInfo.processInfo.environment[key].flatMap { $0.isEmpty ? nil : $0 }
    }

    static func value(after flag: String) -> String? {
        guard let i = arguments.firstIndex(of: flag), i + 1 < arguments.count,
              !arguments[i + 1].hasPrefix("--") else { return nil }
        return arguments[i + 1]
    }

    /// A --snapshot or --check run, or POLY_HEADLESS=1.
    public static let active: Bool =
        arguments.contains("--snapshot") || arguments.contains("--check") || env("POLY_HEADLESS") == "1"

    /// Where the app keeps what it remembers: the person's defaults, or this run's own empty suite.
    nonisolated(unsafe) public static let defaults: UserDefaults = {
        guard active else { return .standard }
        let suite = "poly.headless.\(getpid())"
        UserDefaults.standard.removePersistentDomain(forName: suite)
        atexit { UserDefaults.standard.removePersistentDomain(forName: "poly.headless.\(getpid())") }
        return UserDefaults(suiteName: suite) ?? .standard
    }()

    /// Fails every request made through URLSession.shared (and sessions that list it).
    public final class DenyNetwork: URLProtocol {
        override public class func canInit(with request: URLRequest) -> Bool { true }
        override public class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
        override public func startLoading() {
            client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
        }
        override public func stopLoading() {}
    }

    nonisolated(unsafe) static var installed = false
    static func install() {
        guard active, !installed else { return }
        installed = true
        if env("POLY_ALLOW_NETWORK") != "1" { URLProtocol.registerClass(DenyNetwork.self) }
    }
}

// MARK: Open tokens

/// POLY_OPEN, split into tokens: "settings tab:plan" is [settings, tab=plan]. The app decides
/// what each token means; poly only parses them the same way everywhere.
public enum PolyOpen {
    public struct Token: Equatable {
        public let name: String
        public let value: String?
        public init(name: String, value: String?) { self.name = name; self.value = value }
    }

    public static let tokens: [Token] = parse(PolyHeadless.env("POLY_OPEN") ?? "")

    public static func parse(_ text: String) -> [Token] {
        text.split(whereSeparator: { $0 == " " || $0 == "\n" }).map { part in
            let s = String(part)
            guard let colon = s.firstIndex(of: ":") else { return Token(name: s, value: nil) }
            return Token(name: String(s[..<colon]), value: String(s[s.index(after: colon)...]))
        }
    }

    public static var isEmpty: Bool { tokens.isEmpty }
    public static func has(_ name: String) -> Bool { tokens.contains { $0.name == name } }
    /// The value of the first `name:value` token.
    public static func value(_ name: String) -> String? { tokens.first { $0.name == name }?.value }
}

// MARK: Checks

/// A named assertion about the app's state, run with `App --check NAME`.
public struct PolyCheck {
    public enum Outcome {
        case pass(String)
        case fail(String)
    }

    public let name: String
    public let summary: String
    public let run: @MainActor () async throws -> Outcome

    public init(_ name: String, _ summary: String, run: @escaping @MainActor () async throws -> Outcome) {
        self.name = name; self.summary = summary; self.run = run
    }
}

// MARK: Running

@MainActor public enum PolyVerify {
    /// Run once the page is ready in a snapshot, before the capture. Each returns how long its
    /// work takes (poly-keys plays POLY_KEYS here).
    public static var onReady: [() -> TimeInterval] = []
    /// Lines a headless run prints (keys, checks), so agents can read what happened.
    public static func log(_ line: String) { print(line); fflush(stdout) }

    struct Request {
        var out: String
        var size: CGSize
        var wait: TimeInterval
        var ready: () -> Bool
    }
    static var pending: Request?

    public static func run(root: @escaping () -> AnyView, ready: @escaping () -> Bool = { true },
                           checks: [PolyCheck] = []) {
        PolyHeadless.install()
        let args = PolyHeadless.arguments
        if args.contains("--check") {
            runChecks(checks, named: PolyHeadless.value(after: "--check"))
        }
        guard args.contains("--snapshot") else { return }
        guard let out = PolyHeadless.value(after: "--snapshot") else {
            log("usage: --snapshot OUT.png [--size WxH] [--wait SECONDS] [--appearance light|dark]")
            exit(2)
        }
        let dims = (PolyHeadless.value(after: "--size") ?? "1440x900").split(separator: "x").compactMap { Double($0) }
        let size = CGSize(width: dims.first ?? 1440, height: dims.count > 1 ? dims[1] : 900)
        let wait = Double(PolyHeadless.value(after: "--wait") ?? "") ?? 10
        let request = Request(out: out, size: size, wait: wait, ready: ready)
        #if os(macOS)
        snapshot(request, root: root())
        #else
        // iOS draws the app's own window once it is on screen.
        pending = request
        Watcher.shared.start()
        #endif
    }

    static var appearance: String? { PolyHeadless.value(after: "--appearance") ?? PolyHeadless.env("POLY_APPEARANCE") }

    /// Pumps the run loop until `done` or the deadline. True when done.
    static func pump(until deadline: Date, _ done: () -> Bool) -> Bool {
        while Date() < deadline {
            if done() { return true }
            RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
        }
        return done()
    }

    /// Waits for `ready`, plays the onReady hooks, lets the page settle. False if never ready.
    static func settle(_ request: Request) -> Bool {
        let start = Date()
        let ready = pump(until: start.addingTimeInterval(request.wait), request.ready)
        if !ready { log("poly-verify: not ready after \(Int(request.wait))s (--wait); drawing anyway") }
        let busy = onReady.map { $0() }.max() ?? 0
        _ = pump(until: Date().addingTimeInterval(busy + 0.6)) { false }
        return ready
    }

    static func finish(_ written: Bool, ready: Bool, out: String) -> Never {
        guard written else { log("snapshot failed"); exit(1) }
        log(out)
        exit(ready ? 0 : 3)
    }

    static func runChecks(_ checks: [PolyCheck], named name: String?) -> Never {
        if name == "list" || (name == nil && checks.isEmpty) {
            for c in checks { log("\(c.name)\t\(c.summary)") }
            if checks.isEmpty { log("no checks registered") }
            exit(0)
        }
        let selected = name.map { n in checks.filter { $0.name == n } } ?? checks
        if selected.isEmpty {
            log("unknown check \(name ?? ""); available: \(checks.map(\.name).joined(separator: ", "))")
            exit(2)
        }
        var failed = false
        for check in selected {
            var outcome: PolyCheck.Outcome?
            Task { @MainActor in
                do { outcome = try await check.run() } catch { outcome = .fail("error: \(error)") }
            }
            _ = pump(until: Date().addingTimeInterval(120)) { outcome != nil }
            switch outcome ?? .fail("timed out after 120s") {
            case .pass(let m): log("ok \(check.name): \(m)")
            case .fail(let m): log("FAIL \(check.name): \(m)"); failed = true
            }
        }
        exit(failed ? 1 : 0)
    }

    #if os(macOS)
    static func snapshot(_ request: Request, root: AnyView) -> Never {
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        if let look = appearance { app.appearance = NSAppearance(named: look == "light" ? .aqua : .darkAqua) }
        let host = NSHostingView(rootView: root.frame(width: request.size.width, height: request.size.height))
        host.frame = NSRect(origin: .zero, size: request.size)
        let window = NSWindow(contentRect: host.frame, styleMask: [.titled, .fullSizeContentView],
                              backing: .buffered, defer: false)
        window.titlebarAppearsTransparent = true
        window.contentView = host
        // On screen for the window server, but below the desktop, so nobody sees it.
        window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)) - 1)
        window.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
        window.setFrameOrigin(.zero)
        window.orderFrontRegardless()
        let ready = settle(request)
        // The window server sometimes has no image yet (a Space switch, a slow first frame): retry.
        for attempt in 1...4 {
            let capture = Process()
            capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
            capture.arguments = ["-x", "-o", "-l", String(window.windowNumber), request.out]
            capture.standardError = FileHandle.nullDevice
            if (try? capture.run()) != nil {
                capture.waitUntilExit()
                if capture.terminationStatus == 0 { finish(true, ready: ready, out: request.out) }
            }
            if attempt < 4 { _ = pump(until: Date().addingTimeInterval(0.7)) { false } }
        }
        // No window-server image (a locked screen, for example): draw the layer tree ourselves.
        finish(renderLayers(of: host, to: request.out), ready: ready, out: request.out)
    }

    /// Draws a view's layer tree at 2x. System materials (vibrancy, glass) come out flat.
    static func renderLayers(of view: NSView, to out: String) -> Bool {
        view.wantsLayer = true
        view.layoutSubtreeIfNeeded()
        func force(_ v: NSView) { v.needsDisplay = true; v.subviews.forEach(force) }
        force(view)
        view.window?.display()
        view.display()
        CATransaction.flush()
        guard let layer = view.layer else { return false }
        let scale: CGFloat = 2
        guard let ctx = CGContext(data: nil, width: Int(view.bounds.width * scale), height: Int(view.bounds.height * scale),
                                  bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
        ctx.scaleBy(x: scale, y: scale)
        ctx.translateBy(x: 0, y: view.bounds.height)
        ctx.scaleBy(x: 1, y: -1)
        layer.render(in: ctx)
        guard let image = ctx.makeImage(),
              let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { return false }
        return (try? png.write(to: URL(fileURLWithPath: out))) != nil
    }
    #else
    /// Waits for the app's first window, then draws it.
    @MainActor final class Watcher: NSObject {
        static let shared = Watcher()
        var started = false
        func start() {
            guard !started else { return }
            started = true
            NotificationCenter.default.addObserver(self, selector: #selector(visible(_:)),
                                                   name: UIWindow.didBecomeVisibleNotification, object: nil)
        }
        @objc func visible(_ note: Notification) {
            guard let window = note.object as? UIWindow, let request = PolyVerify.pending else { return }
            PolyVerify.pending = nil
            NotificationCenter.default.removeObserver(self)
            if let look = PolyVerify.appearance { window.overrideUserInterfaceStyle = look == "light" ? .light : .dark }
            Task { @MainActor in await PolyVerify.capture(window, request) }
        }
    }

    /// Like `settle`, but awaiting instead of pumping the run loop: on iOS this runs inside the
    /// main queue, where a nested run loop would hold back the app's own main-actor work.
    static func settleAsync(_ request: Request) async -> Bool {
        let deadline = Date().addingTimeInterval(request.wait)
        while !request.ready() && Date() < deadline { try? await Task.sleep(for: .milliseconds(50)) }
        let ready = request.ready()
        if !ready { log("poly-verify: not ready after \(Int(request.wait))s (--wait); drawing anyway") }
        let busy = onReady.map { $0() }.max() ?? 0
        try? await Task.sleep(for: .seconds(busy + 0.6))
        return ready
    }

    static func capture(_ window: UIWindow, _ request: Request) async -> Never {
        let ready = await settleAsync(request)
        let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        let written = image.pngData().map { (try? $0.write(to: URL(fileURLWithPath: request.out))) != nil } ?? false
        finish(written, ready: ready, out: request.out)
    }
    #endif
}
