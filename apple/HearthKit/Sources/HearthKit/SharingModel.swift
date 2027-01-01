// The sharing screen: one item's links and people, with Hearth's roles.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class SharingModel {
    public let entry: FileEntry
    public private(set) var shares: [ShareEntry] = []
    public private(set) var loaded = false
    /// Whom the typed text finds.
    public private(set) var found: [ShareRecipient] = []
    public private(set) var error: String?
    public private(set) var busy = false
    /// The organisation's rules for links: whether they may be made, and
    /// whether each needs a password. Until Hearth answers, as without.
    public private(set) var rules = LinkRules(allowed: true, password: false)
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private var finding: Task<Void, Never>?

    init(core: any HearthProtocol, entry: FileEntry) {
        self.core = core
        self.entry = entry
    }

    /// The links (public, or sent by mail); an item may have several.
    public var links: [ShareEntry] { shares.filter { $0.kind == "link" || $0.kind == "email" } }
    /// People, groups and teams.
    public var people: [ShareEntry] { shares.filter { $0.kind != "link" && $0.kind != "email" } }

    /// The roles a link may have here.
    public var linkRoles: [ShareRole] {
        var r: [ShareRole] = [.view]
        if entry.mayChange { r.append(.edit) }
        if entry.isDir { r.append(.upload) }
        return r
    }

    /// The roles a person may have here.
    public var personRoles: [ShareRole] { entry.mayChange ? [.view, .edit] : [.view] }

    public func load() async {
        await work {
            self.rules = try await self.core.linkRules()
            self.shares = try await self.core.sharesOf(path: self.entry.path)
        }
        loaded = true
    }

    /// A new link; `password` where the rules ask one of every link.
    public func makeLink(_ role: ShareRole = .view, password: String? = nil) async {
        await work { self.shares.append(try await self.core.shareLink(path: self.entry.path, role: role, password: password)) }
    }

    /// What stands over a link's rows: its label or the address it was
    /// mailed to, else "Link".
    public static func heading(_ link: ShareEntry) -> String { link.withName.isEmpty ? "Link" : link.withName }

    /// The text typed in the people field: whom it finds (after a pause).
    public func find(_ text: String) {
        finding?.cancel()
        let q = text.trimmingCharacters(in: .whitespaces)
        guard q.count >= 2 else {
            found = []
            return
        }
        finding = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled, let self else { return }
            let r = (try? await self.core.shareRecipients(q: q)) ?? []
            if !Task.isCancelled { self.found = r }
        }
    }

    public func add(_ who: ShareRecipient, role: ShareRole) async {
        found = []
        await work { self.shares.append(try await self.core.shareWith(path: self.entry.path, to: who, role: role)) }
    }

    public func setRole(_ share: ShareEntry, _ role: ShareRole) async {
        await work { self.replace(try await self.core.setShareRole(path: self.entry.path, share: share, role: role)) }
    }

    public func setReshare(_ share: ShareEntry, _ on: Bool) async {
        await work { self.replace(try await self.core.setShareReshare(share: share, on: on)) }
    }

    /// A link's password; empty removes it.
    public func setPassword(_ share: ShareEntry, _ password: String) async {
        await work { self.replace(try await self.core.setLinkOptions(share: share, to: LinkChange(password: password))) }
    }

    /// A link's end date, or none.
    public func setExpiry(_ share: ShareEntry, _ date: Date?) async {
        let day = date.map { Self.day.string(from: $0) } ?? "none"
        await work { self.replace(try await self.core.setLinkOptions(share: share, to: LinkChange(expires: day))) }
    }

    /// The most downloads Hearth lets one allow a link.
    static let mostDownloads: Int64 = 100_000

    /// How many downloads a link allows, as typed; empty (or 0): any
    /// number. What is no such number changes nothing.
    public func setDownloadLimit(_ share: ShareEntry, _ text: String) async {
        let typed = text.trimmingCharacters(in: .whitespaces)
        guard let n = typed.isEmpty ? 0 : Int64(typed), n >= 0, n <= Self.mostDownloads, n != share.downloadLimit else { return }
        await work { self.replace(try await self.core.setLinkOptions(share: share, to: LinkChange(downloadLimit: n))) }
    }

    /// Whether the link's page leaves Download out.
    public func setHideDownload(_ share: ShareEntry, _ on: Bool) async {
        await work { self.replace(try await self.core.setLinkOptions(share: share, to: LinkChange(hideDownload: on))) }
    }

    /// The link's label, at most 100 letters; empty: none.
    public func setLabel(_ share: ShareEntry, _ text: String) async {
        let label = String(text.trimmingCharacters(in: .whitespaces).prefix(100))
        guard label != share.withName else { return }
        await work { self.replace(try await self.core.setLinkOptions(share: share, to: LinkChange(label: label))) }
    }

    /// Hearth mails the link's address to someone (never its password);
    /// whether it did.
    public func mail(_ share: ShareEntry, to: String) async -> Bool {
        await work { try await self.core.mailLink(share: share, to: to) }
        return error == nil
    }

    public func stop(_ share: ShareEntry) async {
        await work {
            try await self.core.unshare(share: share)
            self.shares.removeAll { $0.id == share.id }
        }
    }

    /// A role's words.
    public static func name(_ role: ShareRole) -> String {
        switch role {
        case .view: "Can view"
        case .edit: "Can edit"
        case .upload: "Upload only"
        case .custom: "Custom"
        }
    }

    /// The zone of an end date: Hearth ends a link with the chosen day in
    /// UTC (23:59:59), so the day is read and written there. In the
    /// device's own zone, east of UTC, it was shown as the day after.
    public static let endZone = TimeZone(identifier: "UTC") ?? .gmt

    /// `YYYY-MM-DD`, as Hearth takes an end date.
    static let day: DateFormatter = {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = endZone
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    private func replace(_ s: ShareEntry) {
        if let i = shares.firstIndex(where: { $0.id == s.id }) { shares[i] = s } else { shares.append(s) }
    }

    private func work(_ body: @escaping @MainActor () async throws -> Void) async {
        busy = true
        defer { busy = false }
        do {
            try await body()
            error = nil
        } catch {
            self.error = CoreErrors.message(error)
        }
    }
}
