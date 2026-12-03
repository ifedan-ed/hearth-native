// A core in memory, for the models' unit tests: answers set per test.

import Foundation
import HearthCore
@testable import HearthKit

final class FakeCore: HearthProtocol, @unchecked Sendable {
    // Test-only: the tests set these from the main actor before a call.
    var kept: Account?
    var restored = Restored(account: nil, offline: false)
    var signInAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    var codeAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    var rows: [String: [FileEntry]] = [:]
    var refreshAnswer: Result<Bool, CoreError> = .success(false)
    var polls: [GrantState] = []
    var grant = DeviceGrant(verifyUrl: "https://hearth.test/connect/g1", code: "", expiresIn: 60, interval: 1)
    var device: String?
    private(set) var calls: [String] = []
    private(set) var pageReads = 0
    /// The sort of every folder page read, in order.
    private(set) var sortsAsked: [FileSort] = []
    /// What the core keeps: the sorts, Only on Wi-Fi, the copies' bytes.
    var sorts: [SortScope: FileSort] = [:]
    var wifiOnly = false
    var copies: [Int64] = [0, 0]

    func restoreKept() throws -> Account? { kept }
    func account() -> Account? { kept }
    func apiVersions() -> [UInt32] { [1, 1] }
    func cancelSignIn() { calls.append("cancel") }
    func connectDeviceBegin(name: String) async throws -> DeviceGrant {
        calls.append("begin \(name)")
        return grant
    }
    func connectDevicePoll() async throws -> GrantState {
        polls.isEmpty ? .pending : polls.removeFirst()
    }
    func folderCount(path: String) throws -> UInt64 { UInt64(rows[path]?.count ?? 0) }
    func folderListed(path: String) throws -> Bool { rows[path] != nil }
    func folderPage(path: String, sort: FileSort, offset: UInt64, limit: UInt64) throws -> [FileEntry] {
        sortsAsked.append(sort)
        pageReads += 1
        let all = rows[path] ?? []
        let start = min(Int(offset), all.count)
        return Array(all[start..<min(start + Int(limit), all.count)])
    }
    func passkeyBegin() async throws -> PasskeyRequest { throw CoreError.Offline }
    func passkeyFinish(id: String, credentialJson: String) async throws -> SignInStep { throw CoreError.Offline }
    func refreshAccount() async throws -> Account { try kept.orThrow() }
    /// What Hearth lists in a folder the device has not read yet: its
    /// rows are on the device after that folder's refresh.
    var onHearth: [String: [FileEntry]] = [:]
    func refreshFolder(path: String) async throws -> Bool {
        calls.append("refresh \(path)")
        if let listed = onHearth[path] { rows[path] = listed }
        return try refreshAnswer.get()
    }
    func restore() async throws -> Restored { restored }
    func secondFactor(method: CodeMethod, code: String) async throws -> SignInStep {
        calls.append("code \(method) \(code)")
        return try codeAnswer.get()
    }
    func secondFactorPasskeyBegin() async throws -> PasskeyRequest { throw CoreError.Offline }
    func secondFactorPasskeyFinish(credentialJson: String) async throws -> SignInStep { throw CoreError.Offline }
    func signIn(login: String, password: String) async throws -> SignInStep {
        calls.append("sign in \(login)")
        return try signInAnswer.get()
    }
    func signOut() async { calls.append("sign out") }
    func syncDevice() -> String? { device }
    var linkAnswer: SignInLink = .otherDevice(address: "ada@example.test", code: "111222")
    var ticket = WebTicket(exchangeUrl: "https://hearth.test/api/v1/auth/web-ticket/exchange", ticket: "wt+1",
                           next: "/mail?open=1:a b", expiresIn: 60)
    func emailCodeStart(address: String) async throws { calls.append("mail \(address)") }
    func emailCodeVerify(address: String, code: String) async throws -> SignInStep {
        calls.append("verify \(address) \(code)")
        return try codeAnswer.get()
    }
    func signInLink(url: String) async throws -> SignInLink { linkAnswer }
    func signInLinkHere(address: String, code: String) async throws -> SignInStep {
        calls.append("here \(address) \(code)")
        return try codeAnswer.get()
    }
    func webTicket(next: String) async throws -> WebTicket { ticket }
    // Talk and the app handoff are the Talk app's (its own fakes); the
    // Hearth app's models never call them here.
    func talk(observer: TalkObserver) throws -> Talk { throw CoreError.SignedOut }
    func appHandoff(client: String) async throws -> String {
        calls.append("handoff \(client)")
        return "code"
    }
    func signInHandoff(code: String) async throws -> SignInStep {
        calls.append("handoff sign in")
        return try signInAnswer.get()
    }
    func nativeInfo() async throws -> NativeInfo { NativeInfo(api: 1, minIos: 0, minMacos: 0, minAndroid: 0) }
    /// Report a problem: what the next send answers (an id or an error).
    var reportAnswer: Result<Int64, CoreError> = .success(1)
    func sendReport(device: String, text: String) async throws -> Int64 {
        calls.append("report \(device) \(text)")
        return try reportAnswer.get()
    }

    // Files beyond folders: lists, changes, transfers, sharing. The tests
    // set what they read and read `calls` for what was asked.
    var lists: [FileList: [ListEntry]] = [:]
    /// No account: the lists cannot be read.
    var signedOutLists = false
    var keptEntries: [FileEntry] = []
    var found: [FileEntry] = []
    var transferList: [TransferInfo] = []
    var pendingList: [PendingChange] = []
    var steps: [TransferStep] = []
    var stepsOut: [String] = []
    var stepsDone: [(String, UInt16)] = []
    var lost: [String] = []
    var shares: [ShareEntry] = []
    var recipients: [ShareRecipient] = []
    var changeAnswer: Result<Void, CoreError> = .success(())
    func addToMyFiles(shareId: Int64) async throws -> FileEntry { calls.append("place \(shareId)"); return entry("/x") }
    func cancelTransfer(id: Int64) throws { calls.append("cancel \(id)") }
    func catchUp(budgetMs: UInt64) async throws -> TransfersRun { calls.append("catch up"); return TransfersRun(finished: 0, offline: false, more: false) }
    func changeSeq() throws -> Int64 { 0 }
    func changesSince(seq: Int64, limit: UInt64) throws -> ChangesPage { ChangesPage(updated: [], gone: [], seq: seq, more: false) }
    func copiesSize() throws -> [Int64] { copies }
    func filesSort(scope: SortScope) throws -> FileSort { sorts[scope] ?? .byName }
    func setFilesSort(scope: SortScope, sort: FileSort) throws { sorts[scope] = sort }
    func offlineWifiOnly() throws -> Bool { wifiOnly }
    func setOfflineWifiOnly(on: Bool) throws { wifiOnly = on }
    func setMetered(metered: Bool) { calls.append("metered \(metered)") }
    func removeAllDownloads() throws { calls.append("remove downloads"); copies = [0, 0] }
    func delete(path: String) async throws { calls.append("delete \(path)"); try changeAnswer.get() }
    func downloadTo(path: String, dest: String) throws -> Int64 { 1 }
    func dropPending(n: Int64) async throws { calls.append("drop \(n)") }
    func fileEntry(path: String) throws -> FileEntry? { rows.values.flatMap { $0 }.first { $0.path == path } }
    func fileEntryById(id: Int64) throws -> FileEntry? { rows.values.flatMap { $0 }.first { $0.id == id } }
    func folderId(path: String) throws -> Int64? { try fileEntry(path: path)?.id }
    func folderPath(id: Int64) throws -> String? { try fileEntryById(id: id)?.path }
    func keepOffline(path: String, on: Bool) throws { calls.append("keep \(path) \(on)") }
    func keptBy(path: String) throws -> String? { nil }
    func keptItems(sort: FileSort) throws -> [FileEntry] { keptEntries }
    func listCount(list: FileList) throws -> UInt64 { UInt64(lists[list]?.count ?? 0) }
    func listKnown(list: FileList) throws -> Bool { lists[list] != nil }
    func listPage(list: FileList, sort: FileSort?, offset: UInt64, limit: UInt64) throws -> [ListEntry] {
        if signedOutLists { throw CoreError.SignedOut }
        let all = lists[list] ?? []
        let start = min(Int(offset), all.count)
        return Array(all[start..<min(start + Int(limit), all.count)])
    }
    func makeFolder(dir: String, name: String) async throws -> FileEntry {
        calls.append("mkdir \(dir) \(name)")
        try changeAnswer.get()
        return entry("\(dir)/\(name)", dir: true)
    }
    func moveInto(path: String, dir: String) async throws { calls.append("move \(path) \(dir)") }
    func nextTransferSteps(max: UInt32) throws -> [TransferStep] {
        let out = Array(steps.prefix(Int(max)))
        steps.removeFirst(out.count)
        stepsOut += out.map(\.step)
        return out
    }
    func openFile(path: String) async throws -> OpenedFile { OpenedFile(local: "/tmp\(path)", etag: "e", stale: false) }
    func pendingChanges() throws -> [PendingChange] { pendingList }
    func refreshList(list: FileList) async throws -> Bool { calls.append("list \(list)"); return false }
    func rename(path: String, name: String) async throws { calls.append("rename \(path) \(name)") }
    func resolveConflict(id: Int64, how: Resolution) throws { calls.append("resolve \(id) \(how)") }
    func retryTransfer(id: Int64) throws { calls.append("retry \(id)") }
    func runTransfers(budgetMs: UInt64, only: [Int64]?) async throws -> TransfersRun { TransfersRun(finished: 0, offline: false, more: false) }
    func saveEdit(path: String, local: String) throws -> Int64 { 1 }
    func searchHearth(q: String) async throws -> Bool { calls.append("search \(q)"); return true }
    func searchHere(q: String, sort: FileSort, limit: UInt64) throws -> [FileEntry] { found }
    func setFavourite(path: String, on: Bool) async throws { calls.append("favourite \(path) \(on)") }
    func setLinkOptions(share: ShareEntry, password: String?, expires: String?) async throws -> ShareEntry {
        calls.append("link \(password ?? "-") \(expires ?? "-")")
        return share
    }
    func setShareReshare(share: ShareEntry, on: Bool) async throws -> ShareEntry { share }
    func setShareRole(path: String, share: ShareEntry, role: ShareRole) async throws -> ShareEntry {
        var s = share
        s.role = role
        return s
    }
    func shareLink(path: String, role: ShareRole) async throws -> ShareEntry { share(9, "link", role) }
    func shareRecipients(q: String) async throws -> [ShareRecipient] { recipients }
    func shareWith(path: String, to: ShareRecipient, role: ShareRole) async throws -> ShareEntry { share(10, "user", role, to.name) }
    func sharesOf(path: String) async throws -> [ShareEntry] { shares }
    func stagingDir() throws -> String { FileManager.default.temporaryDirectory.appendingPathComponent("fake-staging").path }
    func thumbnail(path: String, px: UInt32) async throws -> String? { nil }
    /// The thumbnails kept on the device, by path; reading them never
    /// asks Hearth.
    var thumbnails: [String: String] = [:]
    func thumbnailsKept(paths: [String]) throws -> [String?] { paths.map { thumbnails[$0] } }
    func transferStepDone(step: String, status: UInt16, headers: [Header], body: Data) throws {
        stepsDone.append((step, status))
        stepsOut.removeAll { $0 == step }
    }
    func transferStepsLost(steps: [String]) throws { lost += steps; stepsOut.removeAll { steps.contains($0) } }
    func transferStepsOut() throws -> [String] { stepsOut }
    func transfers() throws -> [TransferInfo] { transferList }
    func unshare(share: ShareEntry) async throws { calls.append("unshare \(share.id)") }
    func upload(local: String, owned: Bool, dir: String, name: String, replace: Bool) throws -> Int64 {
        calls.append("upload \(name) \(dir) \(owned)")
        return 1
    }

    // Contacts and calendars: app passwords by id and their state; the
    // tests read `calls` for what was made and revoked.
    var davStates: [Int64: DavAccountState] = [:]
    var davNextId: Int64 = 41
    var davAnswer: Result<Void, CoreError> = .success(())
    func davAccountCreate(device: String) async throws -> DavAccountInfo {
        calls.append("dav account \(device)")
        throw CoreError.Offline
    }
    /// The Hearth Mail mailboxes Hearth offers for the profile.
    var davMailboxes: [ProfileMailboxInfo] = []
    func davProfileMailboxes() async throws -> [ProfileMailboxInfo] {
        try davAnswer.get()
        return davMailboxes
    }
    func davProfile(device: String, mailboxes: [Int64]) async throws -> DavProfileInfo {
        try davAnswer.get()
        let id = davNextId
        davNextId += 1
        davStates[id] = .unused
        calls.append("dav profile \(device) \(id)" + (mailboxes.isEmpty ? "" : " mail \(mailboxes.map(String.init).joined(separator: ","))"))
        return DavProfileInfo(id: id, url: "https://hearth.test/api/v1/native/dav-profile/pt-\(id)", expiresIn: 600)
    }
    func davAccountExists(id: Int64) async throws -> Bool { (davStates[id] ?? .gone) != .gone }
    /// Runs while a state check waits for Hearth (to change things meanwhile).
    var whileCheckingState: (@Sendable () async -> Void)?
    func davAccountState(id: Int64) async throws -> DavAccountState {
        try davAnswer.get()
        await whileCheckingState?()
        return davStates[id] ?? .gone
    }
    func davAccountRevoke(id: Int64) async throws {
        try davAnswer.get()
        calls.append("dav revoke \(id)")
        davStates[id] = .gone
    }
}

/// The app's per-account settings in memory.
@MainActor
final class MemoryStore: SettingsStore {
    var values: [String: String] = [:]
    func string(_ key: String) -> String? { values[key] }
    func set(_ value: String?, _ key: String) { values[key] = value }
    func removeAll(prefix: String) { values = values.filter { !$0.key.hasPrefix(prefix) } }
}

func share(_ id: Int64, _ kind: String, _ role: ShareRole, _ with: String = "") -> ShareEntry {
    ShareEntry(id: id, kind: kind, withName: with, role: role, perms: 1, reshare: false,
               url: kind == "link" ? "https://hearth.test/s/t\(id)" : "", hasPassword: false, expiresMs: 0, downloads: 0, mine: true)
}

extension Optional {
    func orThrow() throws -> Wrapped {
        guard let self else { throw CoreError.SignedOut }
        return self
    }
}

func account(_ id: Int64 = 1, apps: [String] = ["files", "mail"]) -> Account {
    Account(userId: id, username: "ada", displayName: "Ada",
            apps: apps.map { AppLink(id: $0, name: $0.capitalized, path: "/\($0)") },
            instanceName: "Hearth", primary: "#0f6cbd")
}

func entry(_ path: String, dir: Bool = false, id: Int64 = 1) -> FileEntry {
    let parent = path.split(separator: "/").dropLast().joined(separator: "/")
    return FileEntry(id: id, path: path, parent: "/" + parent, name: String(path.split(separator: "/").last ?? ""),
                     isDir: dir, size: 10, mtimeMs: 0, etag: "e", mime: "", favourite: false, shared: "",
                     hasPreview: false, perms: 31, onDevice: .no)
}

@MainActor
func budgets(_ seen: Box<[BudgetMeasurement]> = Box([])) -> Budgets {
    Budgets(sinceProcessStart: { .milliseconds(120) }, report: { seen.value.append($0) })
}

/// A mutable value the closures of a test share.
@MainActor
final class Box<T> {
    var value: T
    init(_ value: T) { self.value = value }
}

let links = LinkRouter(origin: URL(string: "https://hearth.test")!)
