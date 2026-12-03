// poly-platform: the services an app needs from the system, behind the same small API on every
// platform (macOS and iOS here; Windows and Linux in this module's other members).
//
//   let settings = PolySettings("poly-notes")          // per-app key/value settings
//   settings.set("selected", "2"); settings.get("selected")
//   try PolyCredentials.save(service: "my-app", account: "me", secret: token)   // the Keychain
//   try PolyCredentials.load(service:account:), delete(service:account:)
//   PolyBrowser.open(url)                                // the system browser
//   let loopback = try PolyLoopback(path: "/callback")  // an OAuth-style redirect on 127.0.0.1
//   loopback.redirectURI; let query = try loopback.wait(timeout: 120)   // blocking: use a Task
//
// Headless runs (poly-verify) keep settings in their own suite, secrets in memory (the person's
// Keychain is never touched) and print "browser: URL" instead of opening it.

import Foundation
import Security
#if os(macOS)
import AppKit
#else
import UIKit
#endif

public struct PolySettings {
    let prefix: String
    public init(_ app: String) { prefix = app + "." }
    public func get(_ key: String) -> String? { PolyHeadless.defaults.string(forKey: prefix + key) }
    public func set(_ key: String, _ value: String) { PolyHeadless.defaults.set(value, forKey: prefix + key) }
    public func remove(_ key: String) { PolyHeadless.defaults.removeObject(forKey: prefix + key) }
}

public enum PolyCredentials {
    public struct Failure: Error, CustomStringConvertible {
        public let status: OSStatus
        public var description: String { (SecCopyErrorMessageString(status, nil) as String?) ?? "Keychain error \(status)" }
    }

    nonisolated(unsafe) static var memory: [String: String] = [:]

    static func query(_ service: String, _ account: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: account]
    }

    public static func save(service: String, account: String, secret: String) throws {
        if PolyHeadless.active { memory[service + "\u{0}" + account] = secret; return }
        let data = Data(secret.utf8)
        let status = SecItemUpdate(query(service, account) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var item = query(service, account)
            item[kSecValueData as String] = data
            let added = SecItemAdd(item as CFDictionary, nil)
            if added != errSecSuccess { throw Failure(status: added) }
        } else if status != errSecSuccess {
            throw Failure(status: status)
        }
    }

    public static func load(service: String, account: String) throws -> String? {
        if PolyHeadless.active { return memory[service + "\u{0}" + account] }
        var q = query(service, account)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: AnyObject?
        let status = SecItemCopyMatching(q as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        if status != errSecSuccess { throw Failure(status: status) }
        return (result as? Data).flatMap { String(data: $0, encoding: .utf8) }
    }

    public static func delete(service: String, account: String) throws {
        if PolyHeadless.active { memory[service + "\u{0}" + account] = nil; return }
        let status = SecItemDelete(query(service, account) as CFDictionary)
        if status != errSecSuccess && status != errSecItemNotFound { throw Failure(status: status) }
    }
}

public enum PolyBrowser {
    /// Opens a URL in the system browser (headless runs print it instead).
    @MainActor public static func open(_ url: URL) {
        if PolyHeadless.active { PolyVerify.log("browser: \(url.absoluteString)"); return }
        #if os(macOS)
        NSWorkspace.shared.open(url)
        #else
        UIApplication.shared.open(url)
        #endif
    }
}

/// A one-shot HTTP listener on 127.0.0.1 for a browser redirect.
public final class PolyLoopback {
    public struct Failure: Error, CustomStringConvertible { public let description: String }
    let fd: Int32
    public let port: UInt16
    public let path: String

    public init(path: String) throws {
        let sock = socket(AF_INET, SOCK_STREAM, 0)
        guard sock >= 0 else { throw Failure(description: "socket failed") }
        var addr = sockaddr_in()
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_addr.s_addr = inet_addr("127.0.0.1")
        addr.sin_port = 0
        let bound = withUnsafePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(sock, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } }
        guard bound == 0, listen(sock, 4) == 0 else { close(sock); throw Failure(description: "cannot listen on 127.0.0.1") }
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafeMutablePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(sock, $0, &len) } }
        _ = fcntl(sock, F_SETFL, fcntl(sock, F_GETFL) | O_NONBLOCK)
        self.fd = sock
        self.port = UInt16(bigEndian: addr.sin_port)
        self.path = path
    }

    deinit { close(fd) }

    public var redirectURI: String { "http://127.0.0.1:\(port)\(path)" }

    /// Waits for the redirect and returns its query parameters. Blocking: call it off the main actor.
    public func wait(timeout: TimeInterval) throws -> [String: String] {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            let client = accept(fd, nil, nil)
            if client < 0 { usleep(50_000); continue }
            defer { close(client) }
            _ = fcntl(client, F_SETFL, fcntl(client, F_GETFL) & ~O_NONBLOCK)
            var buffer = [UInt8](repeating: 0, count: 8192)
            let n = read(client, &buffer, buffer.count)
            let request = String(decoding: buffer.prefix(max(n, 0)), as: UTF8.self)
            let target = request.split(separator: " ").dropFirst().first.map(String.init) ?? ""
            let parts = target.split(separator: "?", maxSplits: 1).map(String.init)
            let ok = parts.first == path
            let body = ok ? "You can close this window and go back to the app." : "Not found"
            let answer = "HTTP/1.1 \(ok ? "200 OK" : "404 Not Found")\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)"
            _ = answer.withCString { write(client, $0, strlen($0)) }
            if ok {
                var query: [String: String] = [:]
                for item in URLComponents(string: "http://x/?" + (parts.count > 1 ? parts[1] : ""))?.queryItems ?? [] {
                    query[item.name] = item.value ?? ""
                }
                return query
            }
        }
        throw Failure(description: "timed out waiting for the browser")
    }
}
