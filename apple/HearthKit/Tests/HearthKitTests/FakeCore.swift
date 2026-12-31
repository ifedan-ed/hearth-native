// A core in memory, for the models' unit tests: answers set per test.

import Foundation
import HearthCore
import Observation
@testable import HearthKit

final class FakeCore: HearthProtocol, @unchecked Sendable {
    // Test-only: the tests set these from the main actor before a call.
    // Every one is @Locked: the fake's async functions run on the global
    // executor, while the models (on the main actor) call its other
    // functions and start tasks of their own that call it too.
    @Locked var kept: Account?
    @Locked var restored = Restored(account: nil, offline: false)
    @Locked var signInAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    @Locked var codeAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    @Locked var rows: [String: [FileEntry]] = [:]
    @Locked var refreshAnswer: Result<Bool, CoreError> = .success(false)
    @Locked var polls: [GrantState] = []
    @Locked var grant = DeviceGrant(verifyUrl: "https://hearth.test/connect/g1", code: "", expiresIn: 60, interval: 1)
    @Locked var device: String?
    @Locked private(set) var calls: [String] = []
    @Locked private(set) var pageReads = 0
    /// The sort of every folder page read, in order.
    @Locked private(set) var sortsAsked: [FileSort] = []
    /// What the core keeps: the sorts, Only on Wi-Fi, the copies' bytes.
    @Locked var sorts: [SortScope: FileSort] = [:]
    @Locked var wifiOnly = false
    @Locked var copies: [Int64] = [0, 0]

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
    /// Awaited inside restore() before it answers (a slow check with
    /// Hearth), when set.
    var restoreHeld: (@Sendable () async -> Void)?
    func restore() async throws -> Restored {
        await restoreHeld?()
        return restored
    }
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
    @Locked var linkAnswer: SignInLink = .otherDevice(address: "ada@example.test", code: "111222")
    @Locked private(set) var requestedWebPath: String?
    @Locked var ticketHeld: (@Sendable () async -> Void)?
    @Locked var ticket: WebTicket? = WebTicket(exchangeUrl: "https://hearth.test/api/v1/auth/web-ticket/exchange", ticket: "wt+1",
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
    func webTicket(next: String) async throws -> WebTicket {
        requestedWebPath = next
        await ticketHeld?()
        guard let ticket else { throw CoreError.Offline }
        return ticket
    }
    // Talk and the app handoff are the Talk app's (its own fakes); the
    // Hearth app's models never call them here.
    func talk(observer: TalkObserver) throws -> Talk { throw CoreError.SignedOut }
    // A meeting by its link is the Talk app's; MeetingTests stand in for its object.
    func meeting(token: String, guest: String?) -> TalkMeeting { fatalError("a fake has no meeting") }
    func appHandoff(client: String) async throws -> String {
        calls.append("handoff \(client)")
        return "code"
    }
    func signInHandoff(code: String) async throws -> SignInStep {
        calls.append("handoff sign in")
        return try signInAnswer.get()
    }
    func nativeInfo() async throws -> NativeInfo { NativeInfo(api: 1, minIos: 0, minMacos: 0, minAndroid: 0) }
    /// The bell as the device has it; changes are recorded in `calls`
    /// and told to the observer, as the core tells them.
    @Locked var bellItems: [AppNotification] = []
    /// What Hearth lists at the next refresh or run (nil: what the device
    /// has), as when something was read or deleted elsewhere.
    @Locked var bellOnHearth: [AppNotification]?
    /// What the next refresh answers instead of reading Hearth.
    @Locked var bellRefreshError: CoreError?
    @Locked private(set) var bellObserver: (any BellObserver)?
    func bellObserve(observer: any BellObserver) { bellObserver = observer }
    func bell() throws -> NotificationsPage {
        NotificationsPage(items: bellItems, unread: UInt32(bellItems.filter { !$0.read }.count))
    }
    func bellMarkRead(id: Int64?) throws {
        calls.append("read \(id.map(String.init) ?? "all")")
        bellItems = bellItems.map { n in
            guard id == nil || n.id == id else { return n }
            return AppNotification(id: n.id, kind: n.kind, subject: n.subject, link: n.link, createdAt: n.createdAt, read: true)
        }
        bellObserver?.bellChanged()
    }
    func bellDelete(id: Int64) throws {
        calls.append("delete \(id)")
        bellItems.removeAll { $0.id == id }
        bellObserver?.bellChanged()
    }
    func bellClear() throws {
        calls.append("clear")
        bellItems = []
        bellObserver?.bellChanged()
    }
    func bellRefresh() async throws {
        calls.append("bell refresh")
        if let bellRefreshError { throw bellRefreshError }
        takeHearthsBell()
    }
    /// The run reads Hearth once, as the core's does at its start, and
    /// ends (the fake has no live events).
    func bellRun() async throws {
        calls.append("bell run")
        takeHearthsBell()
    }
    func bellStop() { calls.append("bell stop") }
    func bellWaiting() throws -> UInt32 { 0 }
    /// Read ones and ones the list no longer holds (the core's own rule
    /// is tested in the core).
    func bellWithdrawn(shown: [ShownNotification]) throws -> [Int64] {
        shown.map(\.id).filter { id in bellItems.first { $0.id == id }?.read ?? true }
    }
    private func takeHearthsBell() {
        if let bellOnHearth { bellItems = bellOnHearth }
        bellObserver?.bellChanged()
    }
    func registerPush(token: String, apnsEnvironment: String?) async throws {
        calls.append("push \(token) \(apnsEnvironment ?? "-")")
    }

    /// Report a problem: what the next send answers (an id or an error).
    @Locked var reportAnswer: Result<Int64, CoreError> = .success(1)
    func sendReport(device: String, text: String) async throws -> Int64 {
        calls.append("report \(device) \(text)")
        return try reportAnswer.get()
    }

    // Files beyond folders: lists, changes, transfers, sharing. The tests
    // set what they read and read `calls` for what was asked.
    @Locked var lists: [FileList: [ListEntry]] = [:]
    /// No account: the lists cannot be read.
    @Locked var signedOutLists = false
    @Locked var keptEntries: [FileEntry] = []
    @Locked var found: [FileEntry] = []
    @Locked var transferList: [TransferInfo] = []
    @Locked var pendingList: [PendingChange] = []
    @Locked var steps: [TransferStep] = []
    @Locked var stepsOut: [String] = []
    @Locked var stepsDone: [(String, UInt16)] = []
    @Locked var lost: [String] = []
    @Locked var stepsSent: [(String, Int64)] = []
    @Locked var shares: [ShareEntry] = []
    @Locked var recipients: [ShareRecipient] = []
    @Locked var changeAnswer: Result<Void, CoreError> = .success(())
    func addToMyFiles(shareId: Int64) async throws -> FileEntry { calls.append("place \(shareId)"); return entry("/x") }
    func cancelTransfer(id: Int64) throws { calls.append("cancel \(id)") }
    func catchUp(budgetMs: UInt64) async throws -> TransfersRun { calls.append("catch up"); return TransfersRun(finished: 0, offline: false, more: false, waiting: false) }
    func changeSeq() throws -> Int64 { 0 }
    func changesSince(seq: Int64, limit: UInt64) throws -> ChangesPage { ChangesPage(updated: [], gone: [], seq: seq, more: false) }
    func copiesSize() throws -> [Int64] { copies }
    func filesSort(scope: SortScope) throws -> FileSort { sorts[scope] ?? .byName }
    func setFilesSort(scope: SortScope, sort: FileSort) throws { sorts[scope] = sort }
    func offlineWifiOnly() throws -> Bool { wifiOnly }
    func setOfflineWifiOnly(on: Bool) throws { wifiOnly = on }
    func setMetered(metered: Bool) { calls.append("metered \(metered)") }
    /// The live connection: what the app said, and the folders each part
    /// shows (the core's own following is tested in the core).
    @Locked private(set) var watched: [String: [String]] = [:]
    @Locked private(set) var notesWatched = false
    func liveFront(front: Bool) { calls.append("live front \(front)") }
    func liveNetworkBack() { calls.append("live network back") }
    func liveObserve(observer: any LiveObserver) {}
    func liveOpen() -> Bool { false }
    func liveOpened() -> UInt64 { 0 }
    func filesWatch(owner: String, paths: [String]) { watched[owner] = paths.isEmpty ? nil : paths }
    func notesWatch(shown: Bool) { notesWatched = shown }
    func removeAllDownloads() throws { calls.append("remove downloads"); copies = [0, 0] }
    func delete(path: String) async throws { calls.append("delete \(path)"); try changeAnswer.get() }
    func downloadTo(path: String, dest: String) throws -> Int64 { 1 }
    func dropPending(n: Int64) async throws { calls.append("drop \(n)") }
    func fileEntry(path: String) throws -> FileEntry? { rows.values.flatMap { $0 }.first { $0.path == path } }
    func fileEntryById(id: Int64) throws -> FileEntry? { rows.values.flatMap { $0 }.first { $0.id == id } }
    func folderId(path: String) throws -> Int64? { try fileEntry(path: path)?.id }
    /// Where Hearth has a file the device never listed, by its number.
    var pathsById: [Int64: String] = [:]
    func filePathById(id: Int64) async throws -> String? { pathsById[id] }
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
    func copyInto(path: String, dir: String) async throws -> FileEntry {
        calls.append("copy \(path) \(dir)")
        try changeAnswer.get()
        return entry((dir == "/" ? "" : dir) + "/" + String(path.split(separator: "/").last ?? ""))
    }
    /// Hearth's trash, as the fake keeps it.
    @Locked var trashed: [TrashEntry] = []
    @Locked var trashAnswer: Result<Void, CoreError> = .success(())
    func trashItems() async throws -> [TrashEntry] {
        try trashAnswer.get()
        return trashed
    }
    func trashRestore(id: Int64) async throws -> FileEntry {
        calls.append("restore \(id)")
        try trashAnswer.get()
        let item = try trashed.first { $0.id == id }.orThrow()
        trashed.removeAll { $0.id == id }
        return entry(item.originalPath)
    }
    func trashDelete(id: Int64) async throws {
        calls.append("delete forever \(id)")
        try trashAnswer.get()
        trashed.removeAll { $0.id == id }
    }
    func trashEmpty() async throws {
        calls.append("empty trash")
        try trashAnswer.get()
        trashed = []
    }
    func nextTransferSteps(max: UInt32) throws -> [TransferStep] {
        let out = Array(steps.prefix(Int(max)))
        steps.removeFirst(out.count)
        stepsOut += out.map(\.step)
        return out
    }
    /// Where openFile says a file's copy is (nil: "/tmp" and its path).
    var openFileLocal: String?
    func openFile(path: String) async throws -> OpenedFile { OpenedFile(local: openFileLocal ?? "/tmp\(path)", etag: "e", stale: false) }
    func pendingChanges() throws -> [PendingChange] { pendingList }
    func refreshList(list: FileList) async throws -> Bool { calls.append("list \(list)"); return false }
    func rename(path: String, name: String) async throws { calls.append("rename \(path) \(name)") }
    func resolveConflict(id: Int64, how: Resolution) throws { calls.append("resolve \(id) \(how)") }
    func retryTransfer(id: Int64) throws { calls.append("retry \(id)") }
    func runTransfers(budgetMs: UInt64, only: [Int64]?) async throws -> TransfersRun { TransfersRun(finished: 0, offline: false, more: false, waiting: false) }
    @Locked var refuseEdit = false
    func saveEdit(path: String, local: String) throws -> Int64 {
        if refuseEdit { throw CoreError.Offline }
        calls.append("save edit \(path) \((try? String(contentsOfFile: local, encoding: .utf8)) ?? "-")")
        return 1
    }
    func saveOlderEdit(path: String, local: String) throws -> Int64 { 1 }
    func searchHearth(q: String) async throws -> Bool { calls.append("search \(q)"); return true }
    func searchHere(q: String, sort: FileSort, limit: UInt64) throws -> [FileEntry] { found }
    func setFavourite(path: String, on: Bool) async throws { calls.append("favourite \(path) \(on)") }
    func setLinkOptions(share: ShareEntry, to: LinkChange) async throws -> ShareEntry {
        calls.append("link \(to.password ?? "-") \(to.expires ?? "-")")
        var s = share
        if let n = to.downloadLimit { s.downloadLimit = n }
        if let on = to.hideDownload { s.hideDownload = on }
        if let l = to.label { s.withName = l }
        return s
    }
    func mailLink(share: ShareEntry, to: String) async throws { calls.append("mail \(share.id) \(to)") }
    func setShareReshare(share: ShareEntry, on: Bool) async throws -> ShareEntry { share }
    func setShareRole(path: String, share: ShareEntry, role: ShareRole) async throws -> ShareEntry {
        var s = share
        s.role = role
        return s
    }
    @Locked var linkRulesAnswer = LinkRules(allowed: true, password: false)
    func linkRules() async throws -> LinkRules { linkRulesAnswer }
    func shareLink(path: String, role: ShareRole, password: String?) async throws -> ShareEntry {
        calls.append("link \(password ?? "-")")
        return share(9, "link", role)
    }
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
    func transferStepProgress(step: String, sent: Int64) throws { stepsSent.append((step, sent)) }
    func transferStepsLost(steps: [String]) throws { lost += steps; stepsOut.removeAll { steps.contains($0) } }
    func transferStepsOut() throws -> [String] { stepsOut }
    func transfers() throws -> [TransferInfo] { transferList }
    func unshare(share: ShareEntry) async throws { calls.append("unshare \(share.id)") }
    /// The name of the one shared file that cannot be queued.
    @Locked var refuseUploadOf: String? = nil
    func uploadNew(local: String, owned: Bool, dir: String, name: String) throws -> Int64 {
        if name == refuseUploadOf { throw CoreError.Internal(message: "full") }
        calls.append("upload new \(name) \(dir) \(owned)")
        return 1
    }
    func upload(local: String, owned: Bool, dir: String, name: String, replace: Bool) throws -> Int64 {
        calls.append("upload \(name) \(dir) \(owned)")
        return 1
    }

    // Office: the templates Hearth offers, and what New and Open in Hearth
    // made (`calls`); officeAnswer fails them when set.
    var templates: [OfficeTemplate] = []
    var officeAnswer: Result<Void, CoreError> = .success(())
    func officeTemplates() async throws -> [OfficeTemplate] { templates }
    func officeNew(dir: String, kind: OfficeKind, name: String, template: Int64?) async throws -> FileEntry {
        calls.append("office new \(dir) \(kind) \(name) \(template.map(String.init) ?? "blank")")
        try officeAnswer.get()
        return entry("\(dir == "/" ? "" : dir)/\(name).docx", id: 70)
    }
    func typstNew(dir: String, name: String, template: TypstTemplate) async throws -> FileEntry {
        calls.append("typst new \(dir) \(name) \(template)")
        try officeAnswer.get()
        return entry("\(dir == "/" ? "" : dir)/\(name).typ", id: 72)
    }
    func officeImport(local: String, dir: String, name: String) async throws -> FileEntry {
        let text = (try? String(contentsOfFile: local, encoding: .utf8)) ?? "-"
        calls.append("office import \(dir) \(name) \(text)")
        try officeAnswer.get()
        return entry("\(dir == "/" ? "" : dir)/\(name)", id: 71)
    }
    // Signing a PDF: the PDF screen's own tests run over the real core
    // (PdfStandinTests); here only `calls` records what was asked.
    func savedSignatures() async throws -> [SavedSignature] { [] }
    func addSignature(role: SignatureRole, source: SignatureSource, png: Data) async throws -> Int64 {
        calls.append("signature \(source)")
        return 1
    }
    func signaturePicture(id: Int64) async throws -> String { throw CoreError.Offline }
    func signCertificates() async throws -> SignCertificates { SignCertificates(hearth: false, own: false, preferred: .picture) }
    func signPdf(path: String, upload: Int64?, place: SignPlace, signature: Int64?, with: SignWith, reason: String, nameDate: Bool) async throws -> PdfSigned {
        calls.append("sign \(path)")
        throw CoreError.Offline
    }

    // Contacts and calendars: app passwords by id and their state; the
    // tests read `calls` for what was made and revoked.
    @Locked var davStates: [Int64: DavAccountState] = [:]
    @Locked var davNextId: Int64 = 41
    @Locked var davAnswer: Result<Void, CoreError> = .success(())
    func davAccountCreate(device: String) async throws -> DavAccountInfo {
        calls.append("dav account \(device)")
        throw CoreError.Offline
    }
    /// The Hearth Mail mailboxes Hearth offers for the profile.
    @Locked var davMailboxes: [ProfileMailboxInfo] = []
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
    @Locked var whileCheckingState: (@Sendable () async -> Void)?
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

    // Notes: the lists' rows by scope, the pages' editors by id; the
    // tests read `calls` for what was asked.
    @Locked var noteBooks: [NoteBookInfo] = []
    @Locked var noteRows: [NotesScope: [NoteRow]] = [:]
    @Locked var noteFound: [NoteRow] = []
    @Locked var noteFoundOnHearth: [NoteRow] = []
    @Locked var noteEditors: [String: FakeNoteEditor] = [:]
    @Locked var newNoteId = "local-1"
    @Locked private(set) var notesObserver: (any NotesObserver)?
    @Locked private(set) var listReads = 0
    func notesObserve(observer: any NotesObserver) { notesObserver = observer }
    // The Copilot has tests of its own (CopilotTests, over FakeCopilot).
    func copilot() throws -> Copilot { throw CoreError.SignedOut }
    func notesBooks() throws -> [NoteBookInfo] { noteBooks }
    func notesList(scope: NoteScopeArg, limit: UInt32, offset: UInt32, nowMs: Int64, utcOffsetMin: Int32) throws -> [NoteRow] {
        listReads += 1
        let all = noteRows[NotesScope(scope)] ?? []
        let start = min(Int(offset), all.count)
        return Array(all[start..<min(start + Int(limit), all.count)])
    }
    func notesCount(scope: NoteScopeArg) throws -> UInt32 { UInt32(noteRows[NotesScope(scope)]?.count ?? 0) }
    func notesRow(id: String, nowMs: Int64, utcOffsetMin: Int32) throws -> NoteRow? {
        noteRows.values.flatMap { $0 }.first { $0.id == id }
    }
    func notesSearch(query: String, nowMs: Int64, utcOffsetMin: Int32) throws -> [NoteRow] { noteFound }
    func notesSearchHearth(query: String, nowMs: Int64, utcOffsetMin: Int32) async throws -> [NoteRow] {
        calls.append("notes search \(query)")
        return noteFoundOnHearth
    }
    func notesRefresh() async throws { calls.append("notes refresh") }
    func notesNew(section: Int64?, quick: Bool) async throws -> String {
        calls.append("notes new \(section.map(String.init) ?? "-") \(quick)")
        return newNoteId
    }
    func notesOpen(id: String) throws -> NoteEditor {
        guard let e = noteEditors[id] else { throw CoreError.Offline }
        return e
    }
    /// Lets a test deliver an earlier list event before the local delete.
    @Locked var beforeNoteDeletion: (@Sendable () async throws -> Void)?
    func notesDelete(id: String) async throws {
        calls.append("notes delete \(id)")
        try await beforeNoteDeletion?()
        for scope in noteRows.keys { noteRows[scope]?.removeAll { $0.id == id } }
        notesObserver?.notesChanged()
    }
    func notesMove(id: String, section: Int64) async throws { calls.append("notes move \(id) \(section)") }
    /// The captures asked for, and the inbox's section.
    var captures: [NoteCaptureInput] = []
    var inboxSection: Int64 = 0
    func notesCapture(capture: NoteCaptureInput) throws -> String {
        captures.append(capture)
        return newNoteId
    }
    /// The tags, what loading one answers, and the rename's answer.
    @Locked var noteTags: [NoteTagInfo] = []
    @Locked var tagAnswer: Result<Void, CoreError> = .success(())
    @Locked var tagRenamed: Result<NoteTagRenamed, CoreError> = .failure(.Offline)
    func notesTags() throws -> [NoteTagInfo] { noteTags }
    func notesLoadTag(tag: String) async throws {
        calls.append("tag load \(tag)")
        try tagAnswer.get()
    }
    func notesTagJoined(from: String, to: String) throws -> NoteTagInfo? {
        noteTags.first { $0.tag == to && to != from }
    }
    func notesRenameTag(from: String, to: String) async throws -> NoteTagRenamed {
        calls.append("tag rename \(from) \(to)")
        return try tagRenamed.get()
    }
    func notesInbox() throws -> Int64 { inboxSection }
    func notesSendPending() async throws { calls.append("notes send") }
    func notesPin(id: String, on: Bool) throws { calls.append("notes pin \(id) \(on)") }
    /// The folder changes' answer (a refusal for a test of one).
    var folderAnswer: Result<Void, CoreError> = .success(())
    var newFolderId: Int64 = 50
    func notesCreateNotebook(name: String, diary: Bool) async throws -> Int64 {
        try folderAnswer.get()
        calls.append("\(diary ? "diary" : "notebook") new \(name)")
        return newFolderId
    }
    /// The account's time zone, a diary's pages by month and its others.
    var noteZone = ""
    var diaryPages: [String: [NoteRow]] = [:]
    var diaryOthers: [NoteRow] = []
    func notesTimeZone() throws -> String { noteZone }
    func notesOpenDay(section: Int64, day: String) async throws -> String {
        try folderAnswer.get()
        calls.append("notes day \(section) \(day)")
        return "day-\(day)"
    }
    func notesMonths(section: Int64) throws -> [NoteMonth] {
        diaryPages.keys.sorted(by: >).map { month in
            NoteMonth(month: month, days: (diaryPages[month] ?? []).compactMap { $0.day.flatMap { UInt32($0.date.suffix(2)) } })
        }
    }
    func notesMonthPages(section: Int64, month: String, nowMs: Int64, utcOffsetMin: Int32) throws -> [NoteRow] {
        diaryPages[month] ?? []
    }
    func notesOtherPages(section: Int64, nowMs: Int64, utcOffsetMin: Int32) throws -> [NoteRow] { diaryOthers }
    func notesCreateSection(notebook: Int64, name: String) async throws -> Int64 {
        try folderAnswer.get()
        calls.append("section new \(notebook) \(name)")
        return newFolderId
    }
    func notesRenameFolder(kind: NoteFolderKind, id: Int64, name: String) async throws {
        try folderAnswer.get()
        calls.append("\(kind) rename \(id) \(name)")
    }
    func notesMoveFolder(kind: NoteFolderKind, id: Int64, after: Int64) async throws {
        try folderAnswer.get()
        calls.append("\(kind) move \(id) after \(after)")
    }
    func notesDeleteFolder(kind: NoteFolderKind, id: Int64) async throws {
        try folderAnswer.get()
        calls.append("\(kind) delete \(id)")
    }
    func notesReadPaste(text: String, html: String, plain: Bool) async -> [NoteLine] {
        calls.append("notes paste \(plain)")
        return text.split(separator: "\n", omittingEmptySubsequences: false).map { .make(.paragraph, runs: [.plain(String($0))]) }
    }
    func notesKeepFile(page: String, local: String, name: String, picture: Bool) throws -> Int64 { 1 }
    func notesAddFile(kept: Int64) async throws -> String? { "../_resources/\(kept)" }
    func notesFile(path: String) async throws -> String { "/tmp\(path)" }
    func notesNewInk(page: String, column: Double) async throws -> String { "../_resources/ink.ink.svg" }
    func notesReadInk(path: String) async throws -> InkDrawing { InkDrawing(width: 400, height: 280, strokes: []) }
    func notesSaveInk(path: String, drawing: InkDrawing, added: [String], erased: [String]) async throws -> InkDrawing {
        calls.append("ink save \(added) \(erased)")
        return drawing
    }

    // Tasks (the Android app's; the Apple apps keep Reminders): an Inbox
    // in memory, its rows in the order added, one plain group per view;
    // enough for the protocol, and real should a test come to use it.
    var taskRows: [TaskRow] = []
    var taskSections: [String] = []
    private(set) var tasksObserver: (any TasksObserver)?
    private var tasksMade = 0
    func tasksObserve(observer: any TasksObserver) { tasksObserver = observer }
    func tasksNav(nowMs: Int64, utcOffsetMin: Int32) throws -> TasksNav {
        let open = UInt32(taskRows.filter { !$0.done }.count)
        let inbox = TaskListInfo(id: 1, name: "Inbox", color: "", owner: "", writable: true, hidden: false,
                                 sections: taskSections, openCount: open)
        return TasksNav(inbox: inbox, lists: [], today: 0, upcoming: 0, important: 0, all: open, doneToday: 0, defaultList: 1)
    }
    func tasksView(view: TaskViewArg, sort: TaskSortArg, showDone: Bool, nowMs: Int64, utcOffsetMin: Int32) throws -> TaskViewData {
        let rows = taskRows.filter { showDone || !$0.done }
        let groups = rows.isEmpty ? [] : [TaskGroup(kind: .plain, rows: rows, openCount: UInt32(rows.filter { !$0.done }.count))]
        return TaskViewData(groups: groups, doneCount: UInt32(taskRows.filter(\.done).count), total: UInt32(taskRows.count))
    }
    func tasksDetail(id: String, nowMs: Int64, utcOffsetMin: Int32) throws -> TaskDetail? {
        guard let row = taskRows.first(where: { $0.id == id }) else { return nil }
        return TaskDetail(row: row, description: "", dueText: "", rrule: "", priorityValue: 0, writable: true, sections: taskSections)
    }
    func tasksParse(text: String, list: Int64, zone: String, nowMs: Int64, utcOffsetMin: Int32) async throws -> QuickReading {
        QuickReading(text: text, title: text, list: list, due: nil, dueText: "", rrule: "", priority: nil, section: "", labels: [], spans: [])
    }
    func tasksQuickAdd(text: String, view: TaskViewArg, section: String, zone: String, read: QuickReading?,
                       nowMs: Int64, utcOffsetMin: Int32) throws -> String {
        tasksMade += 1
        let id = "local-\(tasksMade)"
        taskRows.append(TaskRow(id: id, list: 1, listName: "Inbox", listColor: "", section: section,
                                summary: read?.title ?? text, depth: 0, children: 0, openChildren: 0, done: false,
                                priority: 0, due: nil, repeats: false, hasNotes: false, hasReminders: false,
                                labels: [], onHearth: false))
        calls.append("tasks add \(text)")
        return id
    }
    func tasksUpdate(id: String, edit: TaskEditArg) throws {
        guard let i = taskRows.firstIndex(where: { $0.id == id }) else { throw CoreError.Offline }
        if let s = edit.summary { taskRows[i].summary = s }
        if let s = edit.section { taskRows[i].section = s }
        calls.append("tasks update \(id)")
    }
    func tasksComplete(id: String, done: Bool, children: Bool, nowMs: Int64) throws {
        guard let i = taskRows.firstIndex(where: { $0.id == id }) else { throw CoreError.Offline }
        taskRows[i].done = done
    }
    func tasksMove(id: String, to: Int64) throws { calls.append("tasks move \(id) \(to)") }
    func tasksDelete(id: String) throws { taskRows.removeAll { $0.id == id } }
    func tasksSetSections(list: Int64, sections: [String], renamed: [TaskSectionRename]) throws {
        for r in renamed {
            for i in taskRows.indices where taskRows[i].section == r.from { taskRows[i].section = r.to }
        }
        taskSections = sections
    }
    func tasksRefresh() async throws { calls.append("tasks refresh") }
    func tasksRun() async throws { calls.append("tasks run") }
    func tasksStop() { calls.append("tasks stop") }
    func tasksWaiting() throws -> UInt32 { UInt32(taskRows.filter { !$0.onHearth }.count) }
    // The Library and reader: the shelf, shelves and books the tests set;
    // `calls` records the changes and `places` the places saved.
    @Locked var libraryBooks: [LibraryBook] = []
    @Locked var libraryShelves: [LibraryShelf] = []
    @Locked var libraryListed = true
    @Locked var libraryOffline: Set<Int64> = []
    @Locked var keptBook: ReaderBook?
    @Locked var openAnswer: Result<ReaderBook, CoreError> = .failure(.Offline)
    @Locked var placeQuote = TextQuote(before: "", highlight: "", after: "")
    @Locked var located: UInt32?
    @Locked var places: [(chapter: Int64, at: Double, words: String?)] = []
    @Locked var speech = SpeechSettings(voice: "", speed: 1)
    func readerListed() throws -> Bool { libraryListed }
    func readerItems() throws -> [LibraryBook] { libraryBooks }
    func readerContinue() throws -> [LibraryBook] {
        Array(libraryBooks.filter { $0.readAtMs > 0 && $0.percent < 99.5 }.sorted { $0.readAtMs > $1.readAtMs }.prefix(4))
    }
    func readerShelves() throws -> [LibraryShelf] { libraryShelves }
    func readerRefresh() async throws -> Bool { calls.append("library refresh"); return try refreshAnswer.get() }
    func readerForget(fileId: Int64) async throws {
        calls.append("forget \(fileId)")
        try changeAnswer.get()
        libraryBooks.removeAll { $0.fileId == fileId }
    }
    func readerShelve(shelf: Int64, fileId: Int64, on: Bool) async throws {
        calls.append("shelve \(shelf) \(fileId) \(on)")
        try changeAnswer.get()
        guard let i = libraryBooks.firstIndex(where: { $0.fileId == fileId }) else { return }
        libraryBooks[i].shelves.removeAll { $0 == shelf }
        if on { libraryBooks[i].shelves.append(shelf) }
    }
    func readerShelfAdd(name: String) async throws -> LibraryShelf {
        calls.append("shelf add \(name)")
        try changeAnswer.get()
        let s = LibraryShelf(id: Int64(libraryShelves.count + 1), name: name, files: 0)
        libraryShelves.append(s)
        return s
    }
    func readerShelfRename(shelf: Int64, name: String) async throws { calls.append("shelf rename \(shelf) \(name)") }
    func readerShelfDelete(shelf: Int64) async throws {
        calls.append("shelf delete \(shelf)")
        libraryShelves.removeAll { $0.id == shelf }
    }
    func readerBookKept(fileId: Int64) throws -> ReaderBook? { keptBook }
    func readerOpen(fileId: Int64) async throws -> ReaderBook {
        calls.append("open \(fileId)")
        return try openAnswer.get()
    }
    func readerKeepOffline(fileId: Int64, on: Bool) async throws {
        calls.append("keep book \(fileId) \(on)")
        if on { libraryOffline.insert(fileId) } else { libraryOffline.remove(fileId) }
    }
    func readerKeptOffline(fileId: Int64) throws -> Bool { libraryOffline.contains(fileId) }
    func readerPlaceQuote(fileId: Int64, chapter: Int64, offset: UInt32) async throws -> TextQuote { placeQuote }
    func readerQuote(fileId: Int64, chapter: Int64, start: UInt32, end: UInt32) throws -> TextQuote? {
        TextQuote(before: "", highlight: "mark \(start)", after: "")
    }
    func readerLocate(fileId: Int64, chapter: Int64, before: String, words: String, at: Double) throws -> UInt32? {
        calls.append("locate \(chapter) \(words) \(at)")
        return located
    }
    func readerChapterReady(fileId: Int64, chapter: Int64) async throws { calls.append("ready \(chapter)") }
    func readerSaveEpubPlace(fileId: Int64, chapter: Int64, at: Double, words: String?) throws -> Double {
        places.append((chapter, at, words))
        return 50
    }
    func readerSavePdfPlace(fileId: Int64, page: Int64, at: Double, pages: Int64) throws -> Double { 0 }
    func readerSendPlaces() async throws { calls.append("send places") }
    // No test reads aloud through the fake core (AloudController is given
    // a FakeReadAloud); the real core's run is the stand-in tests'.
    func readerAloud(fileId: Int64) throws -> ReadAloud { throw CoreError.Offline }
    func readerSpeech() throws -> SpeechSettings { speech }
    func readerSetSpeech(settings: SpeechSettings) throws { speech = settings }
}

extension NotesScope {
    /// The model's scope of a core argument (the fake's rows are kept by it).
    init(_ arg: NoteScopeArg) {
        switch arg {
        case .all: self = .all
        case .notebook(let id): self = .notebook(id)
        case .section(let id): self = .section(id)
        case .tag(let tag): self = .tag(tag)
        }
    }
}

/// An open page in memory: its lines, the edits it was given, and a
/// correction or remote changes set per test.
final class FakeNoteEditor: NoteEditor, @unchecked Sendable {
    var pageId: String
    var pageTitle: String
    var pageLines: [NoteLine]
    var editable = true
    /// The next edit's answer.
    var correction: NoteSplice?
    var remote: [NoteSplice] = []
    private(set) var edits: [(UInt32, UInt32, [NoteLine])] = []
    private(set) var closed = false

    init(id: String, title: String, lines: [NoteLine]) {
        pageId = id
        pageTitle = title
        pageLines = lines
        super.init(noHandle: NoteEditor.NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) {
        fatalError("a fake has no handle")
    }

    override func id() -> String { pageId }
    override func title() -> String { pageTitle }
    override func canEdit() -> Bool { editable }
    override func path() -> String { "/Notebooks/A/S/\(pageTitle).md" }
    override func lines() -> [NoteLine] { pageLines }
    override func edit(at: UInt32, remove: UInt32, insert: [NoteLine]) throws -> NoteSplice? {
        edits.append((at, remove, insert))
        pageLines.replaceSubrange(Int(at)..<Int(at + remove), with: insert)
        if let c = correction {
            correction = nil
            pageLines.replaceSubrange(Int(c.at)..<Int(c.at + c.remove), with: c.insert)
            return c
        }
        return nil
    }
    override func setTitle(title: String) { pageTitle = title }
    // Undo is the core's (a fake keeps no history); every call of the
    // real class needs a handle, which a fake has not.
    override func canUndo() -> Bool { false }
    override func canRedo() -> Bool { false }
    override func undo() throws -> NoteSplice? { nil }
    override func redo() throws -> NoteSplice? { nil }
    override func undoCut() {}
    var pageTags: [String] = []
    /// The text's change when a tag is taken off, and what sending answers.
    var tagTaken: NoteSplice?
    var tagsSent: Result<Void, CoreError> = .success(())
    override func tags() throws -> [String] { pageTags }
    override func tagsOffered(typed: String) throws -> [String] { [] }
    override func addTag(typed: String) throws { pageTags.append(typed) }
    override func removeTag(tag: String) throws -> NoteSplice? {
        pageTags.removeAll { $0 == tag }
        return tagTaken
    }
    override func sendTags() async throws { try tagsSent.get() }
    override func takeRemote() -> [NoteSplice] {
        defer { remote = [] }
        return remote
    }
    /// How many times the page's work was started, and how many of the
    /// first runs end at once with a refusal (as the core's run ends when
    /// Hearth refuses the page); the runs after them go on until close.
    private(set) var runs = 0
    var refusals = 0
    override func run() async throws {
        runs += 1
        if runs <= refusals {
            throw CoreError.Refused(status: 500, code: "internal", message: "Not now")
        }
        while !closed { try? await Task.sleep(for: .milliseconds(5)) }
    }
    override func close() -> Bool {
        closed = true
        return false
    }
    override func filePath(src: String) -> String { "/Notebooks/A/\(src)" }
}

/// A row of a list.
func noteRow(_ id: String, _ group: NoteGroup, title: String = "", pinned: Bool = false) -> NoteRow {
    NoteRow(id: id, title: title.isEmpty ? id : title, snippet: "", updatedMs: 0, createdMs: 0, sectionId: 1,
            section: "Notes", notebookId: 1, notebook: "Personal", pinned: pinned, group: group, stamp: .date)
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
               url: kind == "link" ? "https://hearth.test/s/t\(id)" : "", hasPassword: false, expiresMs: 0, downloads: 0, downloadLimit: 0, hideDownload: false, mine: true)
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
            instanceName: "Hearth", primary: "#0f6cbd",
            office: OfficeAccess(enabled: true, extensions: ["docx", "xlsx", "pptx"], edit: ["docx", "xlsx", "pptx"], format: "ooxml"))
}

func entry(_ path: String, dir: Bool = false, id: Int64 = 1) -> FileEntry {
    let parent = path.split(separator: "/").dropLast().joined(separator: "/")
    return FileEntry(id: id, path: path, parent: "/" + parent, name: String(path.split(separator: "/").last ?? ""),
                     isDir: dir, size: 10, mtimeMs: 0, etag: "e", mime: "", favourite: false, shared: "",
                     hasPreview: false, perms: 31, onDevice: .no)
}

/// Waits until `done` holds, woken by each change of the observable
/// state it reads, not by a clock: a busy machine only makes it later.
/// A change that never comes is ended by the test's time limit, whose
/// cancellation wakes the wait (a bare continuation would ignore it and
/// hold the run).
@MainActor
func observed(_ done: @escaping @MainActor () -> Bool) async {
    while !done(), !Task.isCancelled {
        let wake = Wake()
        await withTaskCancellationHandler {
            // Checked and tracked in one main-actor turn: no change can
            // fall between them.
            await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
                wake.hold(c)
                withObservationTracking { _ = done() } onChange: { wake.resume() }
            }
        } onCancel: {
            wake.resume()
        }
    }
}

/// One wait's continuation, resumed once by whichever comes first: the
/// change or the cancellation (which may come before it is held).
final class Wake: @unchecked Sendable {
    private let lock = NSLock()
    private var waiting: CheckedContinuation<Void, Never>?
    private var woken = false

    func hold(_ c: CheckedContinuation<Void, Never>) {
        let now = lock.withLock { () -> Bool in
            if woken { return true }
            waiting = c
            return false
        }
        if now { c.resume() }
    }

    func resume() {
        let c = lock.withLock { () -> CheckedContinuation<Void, Never>? in
            woken = true
            defer { waiting = nil }
            return waiting
        }
        c?.resume()
    }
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

/// Read aloud's walk through pieces set per test. It conforms to the
/// bindings' protocol instead of subclassing their class: overriding the
/// generated async methods from this module is the suspect in the quick
/// run's task-allocator abort, and the controller takes the protocol.
final class FakeReadAloud: ReadAloudProtocol, @unchecked Sendable {
    @Locked var pieces: [AloudPieceInfo]
    @Locked private(set) var at = -1
    /// What the next call fails with, once.
    @Locked var failure: CoreError?

    init(pieces: [AloudPieceInfo]) {
        _pieces = Locked(wrappedValue: pieces)
    }

    func start(chapter: Int64, offset: UInt32) async throws -> AloudPieceInfo? {
        if let f = failure { failure = nil; throw f }
        at = pieces.firstIndex { $0.chapter == chapter && $0.end > offset } ?? pieces.count
        return at < pieces.count ? pieces[at] : nil
    }
    func next() async throws -> AloudPieceInfo? {
        if let f = failure { failure = nil; throw f }
        at += 1
        return at < pieces.count ? pieces[at] : nil
    }
    func previous() async -> AloudPieceInfo? {
        at = max(0, at - 1)
        return at < pieces.count ? pieces[at] : nil
    }
    func current() async -> AloudPieceInfo? { at >= 0 && at < pieces.count ? pieces[at] : nil }
}

/// A piece of read aloud in `chapter`.
func piece(_ chapter: Int64, _ start: UInt32, _ text: String) -> AloudPieceInfo {
    AloudPieceInfo(chapter: chapter, readingIndex: UInt32(chapter), start: start, end: start + UInt32(text.utf16.count),
                   at: Double(start) / 1000, text: text, quote: TextQuote(before: "", highlight: text, after: ""))
}

/// A Library file.
func libraryBook(_ id: Int64, _ title: String, kind: BookKind = .epub, author: String = "", percent: Double = 0,
                 readAt: Int64 = 0, shelves: [Int64] = [], marks: Int64 = 0) -> LibraryBook {
    LibraryBook(fileId: id, path: "/Books/\(title).\(kind == .pdf ? "pdf" : "epub")", name: "\(title).\(kind == .pdf ? "pdf" : "epub")",
                kind: kind, title: title, author: author, percent: percent, readAtMs: readAt, openedAtMs: readAt,
                marks: marks, shelves: shelves)
}

/// A fake's state, read and changed both by the tests and models on the
/// main actor and by the fake's own async functions, which run on the
/// global executor: every read, write and in-place change (an append, a
/// subscript set) is made under a lock, so the two never race. Unlocked,
/// the Library's tests raced on the fake's arrays (a model's background
/// task appending while the test appended) and corrupted the heap: the
/// quick runs' task-allocator abort, "freed pointer was not the last
/// allocation".
@propertyWrapper
final class Locked<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Value

    init(wrappedValue: Value) {
        value = wrappedValue
    }

    var wrappedValue: Value {
        get {
            lock.lock()
            defer { lock.unlock() }
            return value
        }
        set {
            lock.lock()
            defer { lock.unlock() }
            value = newValue
        }
        _modify {
            lock.lock()
            defer { lock.unlock() }
            yield &value
        }
    }
}
