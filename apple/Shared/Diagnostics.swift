// What went wrong in the app and its extensions, kept for the person to
// see and send (Settings, Problems). Device logs cannot be read from here
// (an ad hoc build on someone's iPhone), so the File Provider and the app
// record each failure they meet in the App Group, shared by every target:
// when, where (component and operation), and what (the core's error case,
// HTTP status, NSError domain and code, a short message). Never a file
// name or a file's content: paths in a message are cut to their first
// segment. The last 30 are kept.

import Foundation
import HearthCore
import os

enum Diagnostics {
    /// One recorded failure.
    struct Entry: Codable, Identifiable {
        var id: Date { at }
        let at: Date
        /// The app, the File Provider ("files") or the share extension.
        let component: String
        /// What it was doing (enumerate, item, fetch, start...).
        let operation: String
        /// What failed, in a line.
        let detail: String
        /// A step reached, not a failure (the File Provider's starts and
        /// listings): in the report, never the reason for Settings' line.
        var note: Bool? = nil

        var line: String {
            "\(at.formatted(.iso8601)) \(component) \(operation): \(detail)"
        }
    }

    private static let key = "diagnostics"
    private static let keep = 30

    /// Each record also goes to the device's log (category diagnostics),
    /// where a simulator's run and Console read it.
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "diagnostics")

    /// Records `error` met by `component` while doing `operation`.
    static func record(_ component: String, _ operation: String, _ error: any Error) {
        record(component, operation, detail: describe(error))
    }

    /// Records a failure described in words (no error value at hand), or
    /// with `note` a step reached.
    static func record(_ component: String, _ operation: String, detail: String, note: Bool = false) {
        let entry = Entry(at: Date(), component: component, operation: operation, detail: String(detail.prefix(300)),
                          note: note ? true : nil)
        log.notice("\(entry.line, privacy: .public)")
        var list = entries()
        list.append(entry)
        if list.count > keep { list.removeFirst(list.count - keep) }
        if let data = try? JSONEncoder().encode(list) { GroupStore.set(key, String(decoding: data, as: UTF8.self)) }
    }

    /// The failures kept, oldest first.
    static func entries() -> [Entry] {
        guard let text = GroupStore.get(key) else { return [] }
        return (try? JSONDecoder().decode([Entry].self, from: Data(text.utf8))) ?? []
    }

    /// Whether something really failed (notes aside): Settings then shows
    /// its one short line.
    static var failed: Bool { entries().contains { $0.note != true } }

    /// Forgets them (the person cleared the list).
    static func clear() {
        GroupStore.set(key, nil)
    }

    /// The report the person sends: the app's version and the failures.
    static func report() -> String {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "?"
        let head = "Hearth \(version) (\(build)), \(ProcessInfo.processInfo.operatingSystemVersionString)"
        return ([head] + entries().map(\.line)).joined(separator: "\n")
    }

    /// An error in a line: the core's case and its fields, or the NSError
    /// domain and code (and the underlying one), with paths cut short.
    static func describe(_ error: any Error) -> String {
        if let e = error as? CoreError {
            switch e {
            case .Offline: return "core Offline"
            case .SignedOut: return "core SignedOut"
            case .Wiped: return "core Wiped"
            case .UpdateRequired: return "core UpdateRequired"
            case .Refused(let status, let code, let message): return "core Refused \(status) \(code): \(scrub(message))"
            case .Internal(let message): return "core Internal: \(scrub(message))"
            }
        }
        let ns = error as NSError
        var line = "\(ns.domain) \(ns.code)"
        if let under = ns.userInfo[NSUnderlyingErrorKey] as? NSError {
            line += " (\(under.domain) \(under.code))"
        }
        let text = String(describing: error)
        return line + ": " + scrub(text)
    }

    /// The memory this process may still take before the system ends it
    /// (iOS counts an extension's use against a small limit), for the File
    /// Provider's own lines: a start with no line after it, little memory
    /// left, was the system ending the process.
    static func memoryLeft() -> String {
        #if os(iOS)
        String(format: "%.1f MB left", Double(os_proc_available_memory()) / 1_048_576)
        #else
        "-"
        #endif
    }

    /// A message with every path cut to its first segment ("/var/…").
    static func scrub(_ text: String) -> String {
        text.replacingOccurrences(of: #"(/[^/\s:"']+)(/[^\s:"']*)"#, with: "$1/…", options: .regularExpression)
    }
}
