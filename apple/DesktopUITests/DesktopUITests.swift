// Hearth Desktop for the Mac, run by ci/apple/desktop-tests.sh and
// ci/apple/desktop-live.sh (.github/workflows/desktop-mac.yml), which pass
// through xcodebuild (TEST_RUNNER_ prefixed):
//   HN_SYNC_STANDIN   the stand-in's program (hearth-sync-standin)
//   HN_SHOTS, HN_THEME  where the pictures go, light or dark
//   HN_LIVE_SERVER, HN_LIVE_BROWSER  a throwaway Hearth, and the program
//                     that presses Allow on its page
//
// SyncScreenTests: every screen against the stand-in sync service
// (core/crates/desktop-standin), which the app starts as its service in
// the scene each test names. Each test starts with no account and signs in
// through the sync window, as a person does.
// LiveTests: the app's own half of the live run on the real service, one
// step a test; the script does the rest between them.

import AppKit
import XCTest

@MainActor
final class SyncScreenTests: DesktopTestCase {
    /// Signed out: the panel with Sign In; the sign-in form; waiting with
    /// the QR code; allowed: the panel up to date.
    func testSyncSignIn() throws {
        launchSync(grant: "allow 4000")
        shot("01-panel-signed-out", window: openPanel())
        tap("sync.signin")
        waitInWindow("sync.signin.server")
        shot("02-signin", window: window(with: "sync.signin.server"))
        type("sync.signin.server", "hearth.example")
        tap("sync.signin.continue")
        waitInWindow("sync.signin.qr")
        shot("03-signin-waiting", window: window(with: "sync.signin.qr"))
        XCTAssertTrue(gone("sync.signin.qr", within: 20), "the sign-in never ended")
        let panel = openPanel()
        waitForState("Up to date")
        shot("04-panel-up-to-date", window: panel)
    }

    /// Denied, expired and failed grants: the form again with the reason.
    func testSyncSignInEnds() throws {
        for (grant, name) in [("deny 300", "denied"), ("expire 300", "expired"), ("fail 300", "failed")] {
            launchSync(grant: grant)
            _ = openPanel()
            tap("sync.signin")
            type("sync.signin.server", "hearth.example")
            tap("sync.signin.continue")
            waitInWindow("sync.signin.ended")
            shot("05-signin-\(name)", window: window(with: "sync.signin.ended"))
            app.terminate()
        }
    }

    func testSyncPanelSyncing() throws {
        let panel = signedIn(scene: "syncing", state: "Syncing 3 files")
        shot("06-panel-syncing", window: panel)
    }

    func testSyncPanelPaused() throws {
        let panel = signedIn(scene: "up-to-date", state: "Up to date")
        tap("sync.pause")
        waitForState("Paused")
        shot("07-panel-paused", window: panel)
        tap("sync.pause")
        waitForState("Up to date")
    }

    func testSyncPanelOffline() throws {
        shot("08-panel-offline", window: signedIn(scene: "offline", state: "Offline"))
    }

    /// A large removal: the panel's card, the window's details, Allow.
    func testSyncLargeRemoval() throws {
        shot("09-panel-large-removal", window: signedIn(scene: "mass-change", state: "Needs attention"))
        tap("sync.massChange.details")
        waitInWindow("sync.window.allow")
        shot("10-attention-large-removal", window: window(with: "sync.window.allow"))
        tap("sync.window.allow")
        _ = openPanel()
        waitForState("Up to date")
    }

    /// A stop with its one action (Confirm Folder), which clears it.
    func testSyncStopped() throws {
        shot("11-panel-stopped", window: signedIn(scene: "stopped", state: "Needs attention"))
        tap("sync.stopAction")
        waitForState("Up to date")
    }

    func testSyncItemsNotSynced() throws {
        shot("12-panel-not-synced", window: signedIn(scene: "problems", state: "2 items not synced"))
        tap("sync.problems")
        waitInWindow("sync.attentionPage")
        shot("13-attention-not-synced", window: window(with: "sync.attentionPage"))
    }

    func testSyncConflicts() throws {
        shot("14-panel-conflicts", window: signedIn(scene: "conflicts", state: "Up to date"))
        tap("sync.conflicts")
        waitInWindow("sync.conflictsPage")
        shot("15-conflicts", window: window(with: "sync.conflictsPage"))
    }

    /// Settings: General, Account, Folders, Network.
    func testSyncSettings() throws {
        _ = signedIn(scene: "up-to-date", state: "Up to date")
        tap("sync.settings")
        for (n, tab) in ["General", "Account", "Folders", "Network"].enumerated() {
            openTab(tab)
            if tab == "Folders" { waitInWindow("sync.folder.Photos") }
            shot("\(16 + n)-settings-\(tab.lowercased())", window: window(with: "sync.settings.\(tab.lowercased())"))
        }
    }

    /// Sign Out at a Hearth that does not answer (the stand-in's
    /// gone.example): the dialog says why, Try Again says it again, Remove
    /// from This Mac takes the account away.
    func testSyncSignOutFails() throws {
        _ = signedIn(scene: "up-to-date", state: "Up to date", server: "gone.example")
        tap("sync.settings")
        openTab("Account")
        tap("sync.settings.signOut")
        press("Sign Out")
        waitForButton("Remove from This Mac")
        let why = NSPredicate(format: "value CONTAINS %@ OR label CONTAINS %@", "Hearth did not answer.", "Hearth did not answer.")
        XCTAssertTrue(app.staticTexts.matching(why).firstMatch.exists, "the dialog does not say why")
        shot("20-sign-out-failed", window: window(with: "sync.settings.account"))
        press("Try Again")
        Thread.sleep(forTimeInterval: 3)
        press("Remove from This Mac")
        XCTAssertTrue(gone("sync.settings.signOut", within: 20), "the account is still there")
    }

    /// Clicks a button of the dialog over Settings.
    private func press(_ title: String) {
        waitForButton(title)
        app.sheets.buttons[title].click()
    }

    private func waitForButton(_ title: String) {
        if !app.sheets.buttons[title].waitForExistence(timeout: 20) { fail("the button \(title)") }
    }

    override func setUp() async throws {
        try await super.setUp()
        try XCTSkipIf(env["HN_SYNC_STANDIN"] == nil, "HN_SYNC_STANDIN names the stand-in sync service")
    }

    /// Starts the app with no account, the stand-in as its sync service in
    /// `scene`, its grants answered with `grant` after the milliseconds
    /// given.
    private func launchSync(scene: String = "up-to-date", grant: String = "allow 300") {
        launch([
            "HEARTH_TEST_SYNC_PROGRAM": env["HN_SYNC_STANDIN"]!, "HEARTH_STANDIN_SCENE": scene, "HEARTH_STANDIN_GRANT": grant,
            "HEARTH_TEST_RESET": "1", "HEARTH_TEST_BROWSER": "-",
        ])
    }

    /// Signed in to the stand-in in `scene`, the panel open at `state`.
    private func signedIn(scene: String, state: String, server: String = "hearth.example") -> XCUIElement {
        launchSync(scene: scene)
        _ = openPanel()
        tap("sync.signin")
        type("sync.signin.server", server)
        tap("sync.signin.continue")
        XCTAssertTrue(gone("sync.signin.server", within: 20), "the sign-in never ended")
        let panel = openPanel()
        waitForState(state)
        // The lists' first answer drawn.
        Thread.sleep(forTimeInterval: 1)
        return panel
    }
}

/// The live run's steps in the app, on the real service and a real Hearth
/// (ci/apple/desktop-live.sh, which runs them one by one).
@MainActor
final class LiveTests: DesktopTestCase {
    override func setUp() async throws {
        try await super.setUp()
        try XCTSkipIf(env["HN_LIVE_SERVER"] == nil, "HN_LIVE_SERVER names a throwaway Hearth")
        launch(["HEARTH_TEST_BROWSER": env["HN_LIVE_BROWSER"]!])
    }

    /// The window closed while Hearth's page waits (the script's browser
    /// leaves the first page alone), then a new sign-in, which the first
    /// one's service would refuse if it were still there.
    func testSignInAfterClosing() {
        startSignIn()
        waitInWindow("sync.signin.cancel")
        window(with: "sync.signin.cancel").buttons[XCUIIdentifierCloseWindow].click()
        XCTAssertTrue(gone("sync.signin.cancel", within: 10), "the window did not close")
        _ = openPanel()
        tap("sync.signin")
        testSignIn()
    }

    /// A first start shows the sign-in; Hearth's page is allowed; the
    /// first sync ends.
    func testSignIn() {
        startSignIn()
        XCTAssertTrue(gone("sync.signin.server", within: 60), "the sign-in never ended")
        upToDate("2-signed-in")
    }

    /// The form filled in, and Continue.
    private func startSignIn() {
        waitInWindow("sync.signin.server")
        shot("1-signin", window: window(with: "sync.signin.server"))
        // Pasted: an app without menus in the menu bar must still paste.
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(env["HN_LIVE_SERVER"]!, forType: .string)
        tap("sync.signin.server")
        // In place of the last server, which a later sign-in offers.
        element("sync.signin.server").typeKey("a", modifierFlags: .command)
        element("sync.signin.server").typeKey("v", modifierFlags: .command)
        tap("sync.signin.continue")
    }

    func testUpToDate() { upToDate("3-up-to-date") }

    func testPause() {
        let panel = openPanel()
        waitForState("Up to date", within: 60)
        tap("sync.pause")
        waitForState("Paused")
        shot("4-paused", window: panel)
    }

    func testResume() {
        _ = openPanel()
        waitForState("Paused")
        tap("sync.pause")
        waitForState("Up to date", within: 60)
    }

    func testKeepBoth() { settle("Keep Both", "5-conflict") }

    func testKeepThisCopy() { settle("Keep This Copy", "6-conflict") }

    private func settle(_ choice: String, _ name: String) {
        shot(name, window: openPanel())
        tap("sync.conflicts")
        waitInWindow("sync.conflictsPage")
        shot(name + "-window", window: window(with: "sync.conflictsPage"))
        let keep = app.windows.buttons[choice]
        keep.click()
        XCTAssertTrue(keep.waitForNonExistence(timeout: 30), "the conflict is still listed")
    }

    /// Settings on the real service, then Sign Out.
    func testSignOut() {
        _ = openPanel()
        waitForState("Up to date", within: 60)
        tap("sync.settings")
        openTab("Folders")
        waitInWindow("sync.folder.Docs")
        shot("7-folders", window: window(with: "sync.settings.folders"))
        openTab("Account")
        shot("8-account", window: window(with: "sync.settings.account"))
        tap("sync.settings.signOut")
        let confirm = app.sheets.buttons["Sign Out"]
        if !confirm.waitForExistence(timeout: 10) { fail("the Sign Out dialog") }
        confirm.click()
        XCTAssertTrue(gone("sync.settings.signOut", within: 60), "the account is still there")
        shot("9-signed-out", window: openPanel())
        XCTAssertTrue(element("sync.signin").exists)
    }

    func testQuit() {
        _ = openPanel()
        tap("sync.quit")
        XCTAssertTrue(app.wait(for: .notRunning, timeout: 20), "Quit left the app running")
    }

    private func upToDate(_ name: String) {
        let panel = openPanel()
        waitForState("Up to date", within: 120)
        Thread.sleep(forTimeInterval: 2)
        shot(name, window: panel)
    }
}

/// What both share: the app, its panel and windows, the pictures.
@MainActor
class DesktopTestCase: XCTestCase {
    let env = ProcessInfo.processInfo.environment
    var app: XCUIApplication!

    override func setUp() async throws {
        continueAfterFailure = false
    }

    func launch(_ settings: [String: String]) {
        app = XCUIApplication()
        app.launchEnvironment = settings
        if env["HN_THEME"] == "dark" { app.launchEnvironment["HEARTH_TEST_APPEARANCE"] = "dark" }
        app.launchArguments += ["-ApplePersistenceIgnoreState", "YES"]
        app.launch()
    }

    /// Clicks the menu bar item and answers its panel.
    func openPanel(file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        // The panel's own element (a MenuBarExtra's window answers as a
        // dialog, not a window; the element fills it).
        let panel = element("sync.panel")
        if panel.exists { return panel }
        let item = app.statusItems.firstMatch
        if !item.waitForExistence(timeout: 15) { fail("the menu bar item", file: file, line: line) }
        item.click()
        if !panel.waitForExistence(timeout: 10) { fail("the panel", file: file, line: line) }
        return panel
    }

    /// Waits for `id` in one of the app's windows.
    func waitInWindow(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        if !element(id).waitForExistence(timeout: 15) { fail(id, file: file, line: line) }
    }

    /// The app's window holding the element `id`.
    func window(with id: String) -> XCUIElement {
        app.windows.containing(.any, identifier: id).firstMatch
    }

    /// Opens a tab of the Settings window and waits for its page.
    func openTab(_ name: String) {
        let tab = app.windows.toolbars.buttons[name]
        if !tab.waitForExistence(timeout: 10) { fail("the tab \(name)") }
        tab.click()
        waitInWindow("sync.settings.\(name.lowercased())")
        // The window takes each page's height.
        Thread.sleep(forTimeInterval: 1)
    }

    /// Waits for the panel's state line to read `label`.
    func waitForState(_ label: String, within seconds: TimeInterval = 20, file: StaticString = #filePath, line: UInt = #line) {
        let state = element("sync.state")
        let deadline = Date().addingTimeInterval(seconds)
        // The Mac gives a text's words as its value (iOS as its label).
        func read() -> String { state.exists ? (state.value as? String ?? state.label) : "nothing" }
        while Date() < deadline {
            if read() == label { return }
            Thread.sleep(forTimeInterval: 0.2)
        }
        fail("the state \(label) (it reads \(read()))", file: file, line: line)
    }

    /// Whether the element `id` is gone within the time given.
    func gone(_ id: String, within seconds: TimeInterval) -> Bool {
        element(id).waitForNonExistence(timeout: seconds)
    }

    func element(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    func tap(_ id: String) {
        let e = element(id)
        if !e.waitForExistence(timeout: 10) { fail(id) }
        e.click()
    }

    func type(_ id: String, _ text: String) {
        let e = element(id)
        if !e.waitForExistence(timeout: 10) { fail(id) }
        e.click()
        e.typeText(text)
    }

    /// Ends the test: the whole screen, and what the app shows, in the log.
    func fail(_ missing: String, file: StaticString = #filePath, line: UInt = #line) {
        save(XCUIScreen.main.screenshot(), "failed-\(name.filter { $0.isLetter || $0.isNumber })")
        print("sync: no \(missing); the app shows:\n\(app.debugDescription)")
        XCTFail("\(missing) did not appear", file: file, line: line)
    }

    /// Writes a picture of `window` to HN_SHOTS and attaches it: that part
    /// of the screen with some of what is around it, since the panel's
    /// element is its content, without the window's own edge.
    func shot(_ step: String, window: XCUIElement) {
        let screen = XCUIScreen.main.screenshot().image
        let around = window.frame.insetBy(dx: -16, dy: -16)
        let height = screen.size.height
        let part = NSImage(size: around.size, flipped: false) { to in
            screen.draw(in: to, from: NSRect(x: around.minX, y: height - around.maxY, width: around.width, height: around.height),
                        operation: .copy, fraction: 1)
            return true
        }
        save(XCTAttachment(image: part), part.tiffRepresentation.flatMap { NSBitmapImageRep(data: $0)?.representation(using: .png, properties: [:]) },
             step)
    }

    private func save(_ picture: XCUIScreenshot, _ step: String) {
        save(XCTAttachment(screenshot: picture), picture.pngRepresentation, step)
    }

    private func save(_ attachment: XCTAttachment, _ png: Data?, _ step: String) {
        let name = "\(step)-\(env["HN_THEME"] ?? "light")"
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
        guard let dir = env["HN_SHOTS"] else { return }
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        do {
            try XCTUnwrap(png).write(to: URL(filePath: dir).appending(path: name + ".png"))
        } catch {
            XCTFail("the picture \(name): \(error)")
        }
    }
}
