// The Hearth server the app talks to, as the sign-in's Server field takes
// it (Maintainer, 2026-11-30, "C": the App Store app serves anyone who hosts
// Hearth, with his own Hearth filled in). What is typed becomes an
// origin (scheme, host, port; https unless http is typed); each server
// keeps its own data folder, so two servers' caches never mix.

import Foundation

public enum ServerAddress {
    /// The origin for what was typed ("hearth.example.org",
    /// "https://hearth.example.org/files/"): nil when it is no web address.
    public static func origin(_ typed: String) -> String? {
        var text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !text.contains(" ") else { return nil }
        if !text.contains("://") { text = "https://" + text }
        guard let parts = URLComponents(string: text), let scheme = parts.scheme?.lowercased(),
              scheme == "https" || scheme == "http", let host = parts.host?.lowercased(), !host.isEmpty,
              host.contains(".") || host == "localhost" || host.contains(":") else {
            return nil
        }
        let shownHost = host.contains(":") ? "[\(host)]" : host
        return "\(scheme)://\(shownHost)" + (parts.port.map { ":\($0)" } ?? "")
    }

    /// What the field shows for an origin: https:// left out.
    public static func shown(_ origin: String) -> String {
        origin.hasPrefix("https://") ? String(origin.dropFirst("https://".count)) : origin
    }

    /// The data folder's name for `origin`: the built-in Hearth keeps the
    /// folder it always had; another server gets one of its own.
    public static func folder(for origin: String, builtIn: String, base: String) -> String {
        guard origin != builtIn else { return base }
        let host = shown(origin).map { $0.isLetter || $0.isNumber || $0 == "." || $0 == "-" ? $0 : "-" }
        return base + "-" + String(host)
    }
}
