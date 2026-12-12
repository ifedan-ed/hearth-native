// The Hearth server the app talks to, as the sign-in's Server field takes
// it (Maintainer, 2026-11-30: "C", the App Store app serves anyone who hosts
// Hearth; then "No address in Hearth, empty. Let me and they input.").
// The field starts empty; the last server used is offered after. What is
// typed becomes an origin (scheme, host, port; https unless http is
// typed), is checked to be a Hearth, and keeps its own data folder, so
// two servers' caches never mix.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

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

/// Whether an address is a Hearth: its native apps' information
/// (GET /api/v1/apps/native, which every Hearth answers without signing
/// in with the API version and the builds it takes), asked before the
/// address is kept.
public enum ServerCheck {
    public enum Answer: Equatable, Sendable {
        case hearth
        /// Something answered, but not as Hearth does.
        case notHearth
        /// Nothing answered (no network, a wrong name, a server down).
        case unreachable
    }

    public static func check(_ origin: String, session: URLSession = .shared) async -> Answer {
        guard let url = URL(string: origin + "/api/v1/apps/native") else { return .notHearth }
        var request = URLRequest(url: url)
        request.timeoutInterval = 15
        do {
            let (data, response) = try await session.data(for: request)
            guard (response as? HTTPURLResponse)?.statusCode == 200,
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  object["api"] is NSNumber, object["minBuild"] is [String: Any] else {
                return .notHearth
            }
            return .hearth
        } catch {
            return .unreachable
        }
    }

    /// Whether the Hearth at `origin` lets people create accounts from its
    /// sign-in page (the same answer's `signup`): the sign-in then links
    /// to `createAccount(origin)`. False when it cannot be asked.
    public static func signupOn(_ origin: String, session: URLSession = .shared) async -> Bool {
        guard let url = URL(string: origin + "/api/v1/apps/native") else { return false }
        var request = URLRequest(url: url)
        request.timeoutInterval = 15
        guard let (data, response) = try? await session.data(for: request),
              (response as? HTTPURLResponse)?.statusCode == 200,
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return false
        }
        return object["signup"] as? Bool ?? false
    }

    /// The web page that creates an account on the Hearth at `origin`
    /// (its sign-in page opened on Create account).
    public static func createAccount(_ origin: String) -> URL? {
        URL(string: origin + "/?signup")
    }

    /// The words the Server field shows for an answer (nil: a Hearth).
    public static func words(_ answer: Answer) -> String? {
        switch answer {
        case .hearth: nil
        case .notHearth: "No Hearth at this address"
        case .unreachable: "This address cannot be reached"
        }
    }
}
