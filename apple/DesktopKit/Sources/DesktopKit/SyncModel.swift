// The menu bar icon's and panel's state (docs/plans/desktop.md, section 3,
// screens 2 to 4): what each account's sync service says, asked again on a
// timer, and the panel's actions sent back to it. The service syncs; this
// only asks and draws (the plan's section 1).

import Foundation
import HearthDesktop
import Observation

/// A transfer in progress, for the panel.
public struct SyncTransfer: Identifiable, Equatable, Sendable {
    public let account: Account
    /// From the synced folder.
    public let path: String
    public let direction: Direction
    public let done: UInt64
    public let size: UInt64
    public var id: String { account.id + "/" + path }
    public var name: String { SyncPaths.name(path) }
    /// 0...1; a file of no size counts as done.
    public var fraction: Double { size == 0 ? 1 : min(1, Double(done) / Double(size)) }
}

/// A finished operation, for the panel's recent activity.
public struct SyncActivity: Identifiable, Equatable, Sendable {
    public let account: Account
    /// From the synced folder.
    public let path: String
    public let kind: ActivityKind
    public let at: Date
    public var id: String { "\(account.id)/\(path)/\(at.timeIntervalSince1970)" }
    public var name: String { SyncPaths.name(path) }
    /// The folder it is in, as the panel names it.
    public var folder: String { SyncPaths.folderName(path, root: account.folder) }
    /// The item on this computer.
    public var url: URL { SyncPaths.url(path, in: account) }
}

/// What waits for the person in one account (screen 3), and its
/// conflict copies (screen 4).
public struct SyncAttention: Equatable, Sendable {
    public let account: Account
    /// Large removals waiting for Keep Files or Allow.
    public let massChanges: [MassChangeLine]
    /// With a large removal: the files it removed already, before it
    /// waited.
    public let removedBefore: Int
    /// Which question those are, for the answer to name.
    public let massChangeToken: UInt64?
    /// Why a guard stopped the service, and its one action.
    public let stop: Stop?
    /// Items not synced, with their reasons.
    public let problems: [ProblemLine]
    /// Conflict copies, with their originals where the service knows them.
    public let conflicts: [ConflictCopy]
    /// How many recovered items the service keeps for the person, and
    /// their folder; none when there are none.
    public let recovered: Recovered?

    public struct Stop: Equatable, Sendable {
        public let text: String
        public let action: StopAction
    }

    public struct Recovered: Equatable, Sendable {
        public let count: Int
        public let folder: URL
    }

    /// Anything the panel's attention part shows.
    public var isEmpty: Bool {
        massChanges.isEmpty && stop == nil && problems.isEmpty && conflicts.isEmpty && recovered == nil
    }
}

/// What the app tells the person in a system notification (when its
/// setting is on): only what newly needs them.
public enum SyncNotice: Equatable, Sendable {
    /// An account newly needs attention; the tray's label.
    case attention(String)
    /// A new conflict copy, by its name.
    case conflict(String)
}

@MainActor
@Observable
public final class SyncModel {
    /// Each account and what its service last said, in the order added.
    public private(set) var statuses: [AccountStatus] = []
    /// The one icon for every account.
    public private(set) var overall = TrayView(state: .signedOut, label: "Signed out")
    /// Whether the services have been asked once (the panel waits for it).
    public private(set) var loaded = false
    /// The last action that failed, in the service's words; cleared by the
    /// next one that works.
    public private(set) var failure: String?
    /// The conflict copies as they are shown, by account and path: each
    /// original as it was when its row was made, so keeping the copy
    /// refuses one that changed since.
    private var copies: [String: ConflictCopy] = [:]

    /// Told of what newly needs the person (the app posts it when its
    /// notifications setting is on).
    @ObservationIgnored public var notify: (@MainActor (SyncNotice) -> Void)?

    @ObservationIgnored public let desktop: any DesktopProtocol
    // What the last ask saw, for the notices (accounts that answered,
    // those needing attention, their conflict copies).
    @ObservationIgnored private var seenAccounts: Set<String> = []
    @ObservationIgnored private var seenConflicts: Set<String> = []
    @ObservationIgnored private var seenAttention: Set<String> = []

    public init(desktop: any DesktopProtocol) {
        self.desktop = desktop
    }

    // MARK: What the panel shows

    public var accounts: [Account] { statuses.map(\.account) }

    /// The first account's status: the panel's subtitle names it.
    public var primary: AccountStatus? { statuses.first }

    /// Every account's transfers, in the services' order.
    public var transfers: [SyncTransfer] {
        statuses.flatMap { s in
            (s.report?.transfers ?? []).map {
                SyncTransfer(account: s.account, path: $0.path, direction: $0.direction, done: $0.done, size: $0.size)
            }
        }
    }

    /// Every account's recent activity, newest first, at most `limit`.
    public func activity(limit: Int) -> [SyncActivity] {
        let all = statuses.flatMap { s in
            (s.report?.activity ?? []).map {
                SyncActivity(account: s.account, path: $0.path, kind: $0.kind, at: Date(timeIntervalSince1970: TimeInterval($0.at)))
            }
        }
        return Array(all.sorted { $0.at > $1.at }.prefix(limit))
    }

    /// What waits for the person, per account that has any.
    public var attention: [SyncAttention] {
        statuses.compactMap { s -> SyncAttention? in
            guard let r = s.report else { return nil }
            // stopAction answers only for a stopped service, and not for
            // one that waits for the large removal's answer.
            let stop = stopAction(report: r).map { SyncAttention.Stop(text: r.stopped ?? "", action: $0) }
            let a = SyncAttention(account: s.account, massChanges: r.massChange, removedBefore: Int(r.massRemovedBefore),
                                  massChangeToken: r.massChangeToken, stop: stop, problems: r.problems,
                                  conflicts: r.conflicts.compactMap { copies[s.account.id + "/" + $0] },
                                  recovered: recoveredFolder(report: r).map {
                                      SyncAttention.Recovered(count: Int(r.recovered), folder: SyncPaths.url($0, in: s.account))
                                  })
            return a.isEmpty ? nil : a
        }
    }

    /// Accounts whose service is not running (the panel offers Start).
    public var stopped: [Account] {
        statuses.filter { $0.tray.state == .notRunning }.map(\.account)
    }

    /// Whether every running service is paused by the person (the foot's
    /// button then resumes).
    public var paused: Bool {
        let running = statuses.compactMap(\.report)
        return !running.isEmpty && running.allSatisfy { $0.state == .pausedByYou }
    }

    // MARK: Asking

    /// Asks every service for its status (off the main actor).
    public func refresh() async {
        let desktop = desktop
        let statuses = await Blocking.run {
            desktop.statuses().map { s in
                // The folder as the service has it: the one chosen at
                // sign-in may be a link, pointed elsewhere since.
                var s = s
                if let root = s.report?.root { s.account.folder = root }
                return s
            }
        }
        let overall = await Blocking.run { desktop.overall(statuses: statuses) }
        apply(statuses, overall)
    }

    /// Asks again every `interval` until the task is cancelled. Services
    /// that are not running are started, at most every 10 seconds, while
    /// `keepStarted` says so: an app opened again right after Quit finds the old ones still
    /// ending.
    public func watch(every interval: @escaping @MainActor () -> Duration,
                      keepStarted: @escaping @MainActor () -> Bool = { false }) async {
        var started: ContinuousClock.Instant?
        while !Task.isCancelled {
            await refresh()
            let ids = stopped.map(\.id)
            if !ids.isEmpty && keepStarted() && started.map({ $0.duration(to: .now) >= .seconds(10) }) ?? true {
                started = .now
                // No failure told: the panel says Not running until it runs.
                let desktop = desktop
                await Blocking.run { for id in ids { try? desktop.startService(id: id) } }
            }
            try? await Task.sleep(for: interval())
        }
    }

    private func apply(_ statuses: [AccountStatus], _ overall: TrayView) {
        readCopies(statuses)
        // Only changes are written: the menu bar icon and the panel redraw
        // on each write of an observed value.
        if statuses != self.statuses { self.statuses = statuses }
        if overall != self.overall { self.overall = overall }
        loaded = true
        tellWhatIsNew()
    }

    private func readCopies(_ statuses: [AccountStatus]) {
        var now: [String: ConflictCopy] = [:]
        for s in statuses {
            guard let r = s.report else { continue }
            for path in r.conflicts {
                let key = s.account.id + "/" + path
                let original = r.originals.first { $0.copy == path }?.original
                if let shown = copies[key], shown.original == original {
                    now[key] = shown
                } else {
                    now[key] = conflictCopy(root: s.account.folder, path: path, originals: r.originals)
                }
            }
        }
        if now != copies { copies = now }
    }

    /// Reads the copies' originals again, after one could not be settled.
    public func readCopiesAgain() {
        copies = [:]
        readCopies(statuses)
    }

    /// Notices for what is new since the last ask. An account's first
    /// answer only records what is there: a sign-in, or the app's start,
    /// tells nothing.
    private func tellWhatIsNew() {
        for s in statuses where seenAccounts.contains(s.account.id) {
            if s.tray.state == .attention && !seenAttention.contains(s.account.id) {
                notify?(.attention(s.tray.label))
            }
            for c in s.report?.conflicts ?? [] where !seenConflicts.contains(s.account.id + "/" + c) {
                notify?(.conflict(SyncPaths.name(c)))
            }
        }
        seenAccounts = Set(statuses.filter { $0.report != nil }.map(\.account.id))
        seenAttention = Set(statuses.filter { $0.tray.state == .attention }.map(\.account.id))
        seenConflicts = Set(statuses.flatMap { s in (s.report?.conflicts ?? []).map { s.account.id + "/" + $0 } })
    }

    // MARK: Actions

    /// Pauses every service, or resumes them all when all are paused.
    public func pauseOrResume() async {
        let resume = paused
        await each(accounts) { d, id in _ = resume ? try d.resume(id: id) : try d.pause(id: id) }
    }

    /// Lets account `id`'s large change go on; `token` is the shown one's.
    public func allow(_ id: String, token: UInt64?) async {
        await act { d in _ = try d.approve(id: id, token: token) }
    }

    /// Keeps the files account `id`'s large removal would take.
    public func keepFiles(_ id: String, token: UInt64?) async {
        await act { d in _ = try d.keepFiles(id: id, token: token) }
    }

    /// The stop's one action for account `id`. Sign in again is the app's
    /// (it signs the account out, then shows sign-in).
    /// True when it was done (Sign In Again goes on to the form only then).
    @discardableResult
    public func act(_ action: StopAction, account id: String) async -> Bool {
        switch action {
        case .confirmFolder: await act { d in _ = try d.confirmRoot(id: id) }
        case .confirmServer: await act { d in _ = try d.confirmInstance(id: id) }
        case .tryAgain: await act { d in _ = try d.resume(id: id) }
        case .signInAgain: await act { d in try d.signOut(id: id) }
        }
    }

    /// Starts account `id`'s service (from Not running).
    public func start(_ id: String) async {
        await act { d in try d.startService(id: id) }
    }

    /// Starts every service that is not running (when the app starts).
    public func startStopped() async {
        await each(stopped) { d, id in try d.startService(id: id) }
    }

    /// Signs account `id` out: its service stops, the device is
    /// disconnected on Hearth; the folder stays. False when Hearth could
    /// not be told: the app then offers `removeAccount`.
    @discardableResult
    public func signOut(_ id: String) async -> Bool {
        let done = await act { d in try d.signOut(id: id) }
        if !done { failure = nil }
        return done
    }

    /// Removes account `id` from this Mac without asking Hearth; the folder
    /// stays.
    public func removeAccount(_ id: String) async {
        await act { d in try d.removeAccount(id: id) }
    }

    /// Signs every account out (the UI tests' fresh start).
    public func signOutAll() async {
        await each(accounts) { d, id in try d.signOut(id: id) }
    }

    /// Runs `work` for each account's id off the main actor, then asks
    /// again; the first failure is kept for the panel.
    private func each(_ accounts: [Account], _ work: @escaping @Sendable (any DesktopProtocol, String) throws -> Void) async {
        let ids = accounts.map(\.id)
        await act { d in
            for id in ids { try work(d, id) }
        }
    }

    /// Runs `work` off the main actor, then asks again; its failure is kept
    /// for the panel. True when it did not fail.
    @discardableResult
    private func act(_ work: @escaping @Sendable (any DesktopProtocol) throws -> Void) async -> Bool {
        let desktop = desktop
        var done = true
        do {
            try await Blocking.run { try work(desktop) }
            failure = nil
        } catch {
            failure = SyncWords.of(error)
            done = false
        }
        await refresh()
        return done
    }
}

/// The service's words for a failure.
public enum SyncWords {
    public static func of(_ error: any Error) -> String {
        guard let e = error as? DesktopError else { return error.localizedDescription }
        switch e {
        case .NotRunning: return "Not running"
        case .Refused(let reason): return reason
        case .NoAccount: return "No such account"
        case .Failed(let detail): return detail
        }
    }
}
