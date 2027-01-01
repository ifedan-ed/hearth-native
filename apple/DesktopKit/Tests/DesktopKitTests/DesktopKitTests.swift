// DesktopKit's logic: the pure parts on their own, and the models against
// the stand-in sync service (core/crates/desktop-standin) at
// HN_SYNC_STANDIN, run as the Mac app runs the real one: signed in through
// `connect --events`, the service started, asked and stopped.

import Foundation
import Testing
@testable import DesktopKit
import HearthDesktop

let syncStandin = ProcessInfo.processInfo.environment["HN_SYNC_STANDIN"]

// MARK: Pure parts

struct SyncPartsTests {
    @Test func theOutlineNestsFoldersAndAFolderLeftOutTakesItsSubfoldersWithIt() {
        let lines = [
            FolderLine(path: "Photos/Raw", state: "synced"),
            FolderLine(path: "Photos", state: "not synced"),
            FolderLine(path: "Documents", state: "synced"),
            FolderLine(path: "Shared/Team", state: "waiting"),
            FolderLine(path: "Music", state: "something new"),
        ]
        let tree = SyncFolderTree.build(lines)
        #expect(tree.map(\.name) == ["Documents", "Music", "Photos", "Shared"])
        let photos = tree[2]
        #expect(!photos.checked && photos.changeable)
        #expect(photos.children?.first?.outByParent == true)
        #expect(photos.children?.first?.checked == false)
        #expect(photos.children?.first?.changeable == false)
        // A parent the service did not list: shown, not changeable.
        let shared = tree[3]
        #expect(shared.choice == nil && !shared.changeable && shared.children?.first?.checked == false)
        // A word this app does not know is shown as the word.
        #expect(tree[1].choice == nil && tree[1].word == "something new")
    }

    @Test func pathsAreShownAsThePanelNamesThem() {
        #expect(SyncPaths.name("Documents/Budget 2027.xlsx") == "Budget 2027.xlsx")
        #expect(SyncPaths.folderName("Documents/Budget 2027.xlsx", root: "/Users/ada/Hearth") == "Documents")
        #expect(SyncPaths.folderName("Budget.xlsx", root: "/Users/ada/Hearth") == "Hearth")
        #expect(SyncPaths.shown("/Users/ada/Hearth", home: "/Users/ada") == "~/Hearth")
        #expect(SyncPaths.shown("/Volumes/Disk/Hearth", home: "/Users/ada") == "/Volumes/Disk/Hearth")
        #expect(SyncPaths.defaultFolder(home: "/Users/ada", taken: []) == "/Users/ada/Hearth")
        #expect(SyncPaths.defaultFolder(home: "/Users/ada", taken: ["/Users/ada/Hearth", "/Users/ada/Hearth 2"])
            == "/Users/ada/Hearth 3")
    }

    @Test func aZeroRateIsNoLimit() {
        #expect(SyncRate(limited: true, kib: 0).limit == .none)
        #expect(SyncRate(limited: true, kib: 512).limit == .rate(kibPerSecond: 512))
        #expect(SyncRate(limited: false, kib: 512).limit == .none)
        #expect(SyncRate(.rate(kibPerSecond: 64)) == SyncRate(limited: true, kib: 64))
    }

    @Test func conflictFilesAreKeptOneWayOrBoth() throws {
        let root = FileManager.default.temporaryDirectory.appending(path: "desktopkit-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        let docs = root.appending(path: "Documents")
        try FileManager.default.createDirectory(at: docs, withIntermediateDirectories: true)
        let account = Account(id: "a1", server: "https://hearth.example", user: "ada", device: "d", folder: root.path)
        let copyPath = "Documents/Report (conflict laptop, 2026-12-04 09.12.30).docx"
        func write(_ path: String, _ text: String) throws {
            try Data(text.utf8).write(to: root.appending(path: path))
        }
        var trashed: [String] = []
        let files = SyncConflictFiles { trashed.append($0.lastPathComponent); try FileManager.default.removeItem(at: $0) }
        try write("Documents/Report.docx", "theirs")
        let conflict = try #require(conflictCopy(root: root.path, path: copyPath, originals: [OriginalLine(copy: copyPath, original: "Documents/Report.docx")]))

        try write(copyPath, "mine")
        let kept = try files.keepBoth(conflict, in: account)
        #expect(kept.lastPathComponent == "Report (laptop).docx")
        #expect(trashed.isEmpty)
        // The next takes the next name and replaces nothing.
        try write(copyPath, "mine, later")
        #expect(try files.keepBoth(conflict, in: account).lastPathComponent == "Report (laptop 2).docx")
        #expect(try String(contentsOf: kept, encoding: .utf8) == "mine")

        // A folder set aside is kept the same way.
        let folderPath = "Photos (conflict laptop, 2026-12-04 09.12.30)"
        try FileManager.default.createDirectory(at: root.appending(path: folderPath), withIntermediateDirectories: true)
        let folder = try #require(conflictCopy(root: root.path, path: folderPath, originals: []))
        #expect(try files.keepBoth(folder, in: account).lastPathComponent == "Photos (laptop)")

        try write(copyPath, "mine again")
        try files.keepCopy(conflict, in: account)
        #expect(trashed == ["Report (replaced).docx"])
        #expect(try String(contentsOf: docs.appending(path: "Report.docx"), encoding: .utf8) == "mine again")
        #expect(!FileManager.default.fileExists(atPath: root.appending(path: copyPath).path))

        // Without the service's word for the original, nothing is replaced.
        try write(copyPath, "once more")
        let untold = try #require(conflictCopy(root: root.path, path: copyPath, originals: []))
        #expect(throws: (any Error).self) { try files.keepCopy(untold, in: account) }
        #expect(try String(contentsOf: docs.appending(path: "Report.docx"), encoding: .utf8) == "mine again")
        #expect(FileManager.default.fileExists(atPath: root.appending(path: copyPath).path))
    }
}

// MARK: Against the stand-in

/// A program that runs the stand-in with a grant answer and a scene: the
/// app names one program file, so each test's settings ride in a script.
private func standin(grant: String, scene: String) throws -> (program: String, config: URL) {
    // A short folder under /tmp, not the temporary directory: the service's
    // control socket lives inside it, and a socket path must stay under
    // 104 bytes (macOS) or 108 (Linux); lanes point TMPDIR deep into the
    // checkout, and the Mac's /var/folders path is long too.
    let dir = URL(filePath: "/tmp/dk-\(UUID().uuidString.prefix(8))")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let script = dir.appending(path: "service")
    let text = "#!/bin/sh\nHEARTH_STANDIN_GRANT='\(grant)' HEARTH_STANDIN_SCENE='\(scene)' exec '\(syncStandin!)' \"$@\"\n"
    try Data(text.utf8).write(to: script)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: script.path)
    let config = dir.appending(path: "config")
    return (script.path, config)
}

/// An app's desktop and its models, signed in to the stand-in in `scene`.
@MainActor
private func signedIn(scene: String) async throws -> (Desktop, SyncModel) {
    let (program, config) = try standin(grant: "allow 10", scene: scene)
    let desktop = try Desktop(configDir: config.path, serviceProgram: program)
    let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth", deviceName: "laptop",
                                 openPage: { _ in }, connected: { _ in })
    signIn.start()
    await signIn.finished()
    #expect(signIn.step == .connected)
    let model = SyncModel(desktop: desktop)
    try await until(model) { $0.primary?.report != nil }
    return (desktop, model)
}

/// Asks again until `done` holds (the service takes a moment to listen).
@MainActor
private func until(_ model: SyncModel, _ done: (SyncModel) -> Bool) async throws {
    let deadline = Date().addingTimeInterval(10)
    while true {
        await model.refresh()
        if done(model) { return }
        guard Date() < deadline else {
            Issue.record("the service never got there: \(model.overall)")
            return
        }
        try await Task.sleep(for: .milliseconds(20))
    }
}

@MainActor
// One at a time: each test writes its service script and then starts it,
// and a script still open for writing in one test while another test
// forks is inherited by that child, so its exec fails with "Text file
// busy" (ETXTBSY). The suite takes about two seconds in a row.
@Suite(.serialized, .enabled(if: syncStandin != nil, "HN_SYNC_STANDIN names the stand-in sync service"))
struct SyncStandinTests {
    @Test func signInThenPauseResumeAndSignOut() async throws {
        let (_, model) = try await signedIn(scene: "up-to-date")
        #expect(model.overall.state == .upToDate)
        #expect(model.primary?.account.server == "https://hearth.example")
        #expect(model.activity(limit: 3).map(\.name) == ["Budget 2027.xlsx", "IMG_3118.HEIC", "index.html"])
        await model.pauseOrResume()
        #expect(model.overall.state == .paused && model.paused)
        await model.pauseOrResume()
        #expect(model.overall.state == .upToDate)
        let id = try #require(model.primary?.account.id)
        await model.signOut(id)
        #expect(model.accounts.isEmpty && model.overall.state == .signedOut)
    }

    @Test func aDeniedAndAnExpiredGrantEndWithTheirReason() async throws {
        for (answer, ending) in [("deny 10", SyncSignInModel.Ending.denied), ("expire 10", .expired)] {
            let (program, config) = try standin(grant: answer, scene: "up-to-date")
            let desktop = try Desktop(configDir: config.path, serviceProgram: program)
            var opened: [URL] = []
            let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth",
                                         deviceName: "laptop", openPage: { opened.append($0) }, connected: { _ in })
            signIn.start()
            await signIn.finished()
            #expect(signIn.step == .ended(ending))
            #expect(opened.first?.absoluteString.hasPrefix("https://hearth.example/connect") == true)
            #expect(desktop.accounts().isEmpty)
        }
    }

    @Test func aServerFieldThatIsNoAddressIsRefusedBeforeAnythingStarts() async throws {
        let (program, config) = try standin(grant: "allow 10", scene: "up-to-date")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "not an address", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        #expect(signIn.serverProblem == "Not a web address" && signIn.step == .form)
    }

    @Test func cancelWhileWaitingEndsTheGrantAtOnce() async throws {
        let (program, config) = try standin(grant: "allow 60000", scene: "up-to-date")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        let deadline = Date().addingTimeInterval(10)
        while signIn.qr == nil, Date() < deadline { try await Task.sleep(for: .milliseconds(10)) }
        let qr = try #require(signIn.qr)
        #expect(qr.dark.count == Int(qr.size * qr.size))
        let asked = Date()
        signIn.cancel()
        await signIn.finished()
        #expect(Date().timeIntervalSince(asked) < 5)
        #expect(signIn.step == .form && desktop.accounts().isEmpty)
    }

    @Test func quitWhileWaitingEndsTheGrant() async throws {
        let (program, config) = try standin(grant: "allow 60000", scene: "up-to-date")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        let deadline = Date().addingTimeInterval(10)
        while signIn.qr == nil, Date() < deadline { try await Task.sleep(for: .milliseconds(10)) }
        let asked = Date()
        signIn.cancelNow()
        await signIn.finished()
        #expect(Date().timeIntervalSince(asked) < 5)
        #expect(desktop.accounts().isEmpty)
    }

    /// Sign In Again goes on to the form only after a good sign-out.
    @Test func aSignOutThatFailsSaysSo() async throws {
        let (program, config) = try standin(grant: "allow 10", scene: "stopped")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        await signIn.finished()
        let model = SyncModel(desktop: desktop)
        try await until(model) { $0.primary?.report != nil }
        let id = try #require(model.primary?.account.id)
        let service = try String(contentsOfFile: program, encoding: .utf8)
        func put(_ text: String) throws {
            try Data(text.utf8).write(to: URL(filePath: program))
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: program)
        }
        try put("#!/bin/sh\necho 'Hearth could not be told' >&2\nexit 1\n")
        #expect(await model.act(.signInAgain, account: id) == false)
        #expect(model.failure == "Hearth could not be told" && model.accounts.count == 1)
        // From Settings the app offers to remove the account instead.
        #expect(await model.signOut(id) == "Hearth could not be told")
        #expect(model.failure == nil && model.accounts.count == 1)
        try put(service)
        #expect(await model.act(.signInAgain, account: id))
        #expect(model.failure == nil && model.accounts.isEmpty)
    }

    /// A Hearth that is gone: the account is removed on this Mac alone.
    @Test func anAccountWhoseHearthIsGoneIsRemovedHere() async throws {
        let (program, config) = try standin(grant: "allow 10", scene: "up-to-date")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "gone.example", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        await signIn.finished()
        let model = SyncModel(desktop: desktop)
        try await until(model) { $0.primary?.report != nil }
        let id = try #require(model.primary?.account.id)
        #expect(await model.signOut(id) == "Hearth did not answer. Try again when you are connected.")
        #expect(model.failure == nil)
        await model.removeAccount(id)
        #expect(model.failure == nil && model.accounts.isEmpty)
    }

    /// An app opened again right after Quit finds its services still ending.
    @Test func aServiceThatEndedIsStartedAgainWhileTheAppWatches() async throws {
        let (desktop, model) = try await signedIn(scene: "up-to-date")
        let id = try #require(model.primary?.account.id)
        try desktop.stopService(id: id)
        await model.refresh()
        #expect(model.stopped.map(\.id) == [id])
        let watch = Task { await model.watch(every: { .milliseconds(50) }, keepStarted: { true }) }
        let deadline = Date().addingTimeInterval(10)
        while model.primary?.report == nil, Date() < deadline { try await Task.sleep(for: .milliseconds(20)) }
        watch.cancel()
        await watch.value
        #expect(model.overall.state == .upToDate)
        await model.signOut(id)
    }

    /// A service that ends at each start is not started at every look.
    @Test func aServiceThatDoesNotComeUpIsStartedAgainOnlyNowAndThen() async throws {
        let (program, config) = try standin(grant: "allow 10", scene: "none such")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth",
                                     deviceName: "laptop", openPage: { _ in }, connected: { _ in })
        signIn.start()
        await signIn.finished()
        let model = SyncModel(desktop: desktop)
        let watch = Task { await model.watch(every: { .milliseconds(20) }, keepStarted: { true }) }
        try await Task.sleep(for: .seconds(2))
        watch.cancel()
        await watch.value
        // The start after the sign-in, and the watch's first.
        let log = try String(contentsOf: config.appending(path: "accounts/a1/service.log"), encoding: .utf8)
        #expect(log.split(separator: "\n").count == 2)
        #expect(model.stopped.count == 1)
    }

    @Test func aLargeRemovalWaitsForAllow() async throws {
        let (_, model) = try await signedIn(scene: "mass-change")
        let waiting = try #require(model.attention.first)
        #expect(model.overall.state == .attention)
        #expect(waiting.massChanges.first?.count == 1_204 && waiting.massChanges.first?.side == "Hearth")
        // Said once, as the removal and not as a stop too.
        #expect(waiting.removedBefore == 16 && waiting.stop == nil)
        await model.allow(waiting.account.id, token: waiting.massChangeToken)
        #expect(model.attention.isEmpty && model.overall.state == .upToDate)
        await model.signOutAll()
    }

    @Test func aStopNamesItsActionAndTheActionClearsIt() async throws {
        let (_, model) = try await signedIn(scene: "stopped")
        let stop = try #require(model.attention.first?.stop)
        #expect(stop.action == .confirmFolder)
        await model.act(stop.action, account: try #require(model.primary?.account.id))
        #expect(model.overall.state == .upToDate)
        await model.signOutAll()
    }

    @Test func conflictsAndItemsNotSyncedAreShownWithTheirDetails() async throws {
        let (_, conflicts) = try await signedIn(scene: "conflicts")
        let copy = try #require(conflicts.attention.first?.conflicts.first)
        #expect(copy.original == "Documents/Report.docx" && copy.device == "laptop")
        let (_, problems) = try await signedIn(scene: "problems")
        #expect(problems.attention.first?.problems.count == 2)
        #expect(problems.overall.label == "2 items not synced")
        await conflicts.signOutAll()
        await problems.signOutAll()
    }

    @Test func whatAnAccountHasWhenItFirstAnswersIsNotTold() async throws {
        let (program, config) = try standin(grant: "allow 10", scene: "conflicts")
        let desktop = try Desktop(configDir: config.path, serviceProgram: program)
        let model = SyncModel(desktop: desktop)
        var told: [SyncNotice] = []
        model.notify = { told.append($0) }
        await model.refresh()
        let signIn = SyncSignInModel(desktop: desktop, server: "hearth.example", folder: "/tmp/Hearth", deviceName: "laptop",
                                     openPage: { _ in }, connected: { _ in })
        signIn.start()
        await signIn.finished()
        try await until(model) { $0.primary?.report != nil }
        await model.refresh()
        #expect(told.isEmpty)
        await model.signOutAll()
    }

    @Test func syncingShowsTransfersThatMove() async throws {
        let (_, model) = try await signedIn(scene: "syncing")
        #expect(model.overall.label == "Syncing 3 files")
        let first = try #require(model.transfers.first)
        #expect(first.fraction >= 0 && first.fraction <= 1)
        #expect(model.transfers.count == 3)
        await model.signOutAll()
    }

    @Test func selectiveSyncChecksAreSentAndReadBack() async throws {
        let (desktop, model) = try await signedIn(scene: "up-to-date")
        let folders = SyncFoldersModel(desktop: desktop, account: try #require(model.primary?.account.id))
        await folders.load()
        #expect(folders.folders.first { $0.name == "Photos" }?.children?.first?.checked == false)
        await folders.set("Music", synced: false)
        #expect(folders.folders.first { $0.name == "Music" }?.checked == false)
        await folders.set("Photos/Raw", synced: true)
        #expect(folders.folders.first { $0.name == "Photos" }?.children?.first?.checked == true)
        await model.signOutAll()
    }

    @Test func settingsAreKeptAndLimitsReachTheService() async throws {
        let (desktop, model) = try await signedIn(scene: "up-to-date")
        final class Login: LoginItem { var on: [Bool] = []; func set(_ on: Bool) throws { self.on.append(on) } }
        let login = Login()
        let settings = SyncSettingsModel(desktop: desktop, login: login)
        await settings.load()
        #expect(settings.startAtLogin && settings.notifications)
        await settings.setStartAtLogin(false)
        await settings.setNotifications(false)
        await settings.setLimits(upload: SyncRate(limited: true, kib: 256), download: SyncRate(limited: false, kib: 0))
        #expect(settings.failure == nil)
        let again = SyncSettingsModel(desktop: desktop, login: login)
        await again.load()
        #expect(!again.startAtLogin && !again.notifications)
        #expect(again.upload == SyncRate(limited: true, kib: 256) && !again.download.limited)
        #expect(login.on == [false])
        await model.signOutAll()
    }

    /// Plan section 7: a status ask answers within 20 ms on an idle service.
    @Test func aStatusAskAnswersWithinItsBudget() async throws {
        let (desktop, model) = try await signedIn(scene: "up-to-date")
        var times: [Double] = []
        for _ in 0..<21 {
            let start = ContinuousClock.now
            _ = desktop.statuses()
            let took = ContinuousClock.now - start
            times.append(Double(took.components.attoseconds) / 1e15 + Double(took.components.seconds) * 1000)
        }
        let median = times.sorted()[times.count / 2]
        print("budget desktop status-ask ms=\(median)")
        #expect(median < 20, "a status ask took \(median) ms (median of 21)")
        await model.signOutAll()
    }
}
