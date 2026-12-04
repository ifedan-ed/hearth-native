// Hearth Desktop on the Mac: every sync screen against the stand-in sync
// service (core/crates/desktop-standin), which the app starts as its
// service (HEARTH_TEST_SYNC_PROGRAM) in the scene each test names. Run by
// ci/apple/desktop-tests.sh (.github/workflows/desktop-mac.yml), which
// passes through xcodebuild (TEST_RUNNER_ prefixed):
//   HN_SYNC_STANDIN   the stand-in's program (hearth-sync-standin)
//   HN_SHOTS, HN_DEVICE (mac), HN_THEME, HN_TEXT  as for the other flows
// Each test starts with no account (HEARTH_TEST_RESET) and signs in through
// the sync window, as a person does.

#if os(macOS)
import XCTest

extension HearthUITests {
    /// Signed out: the panel with Sign In; the sign-in form; waiting with
    /// the QR code; allowed: the panel up to date.
    func testSyncSignIn() throws {
        try requireSyncStandin()
        launchSync(grant: "allow 4000")
        shot("sync", "01-panel-signed-out", window: openPanel())
        tap("sync.signin")
        waitInWindow("sync.signin.server")
        shot("sync", "02-signin", window: window(with: "sync.signin.server"))
        type("sync.signin.server", "hearth.example")
        tap("sync.signin.continue")
        waitInWindow("sync.signin.qr")
        shot("sync", "03-signin-waiting", window: window(with: "sync.signin.qr"))
        XCTAssertTrue(gone("sync.signin.qr", within: 20), "the sign-in never ended")
        let panel = openPanel()
        waitForState("Up to date")
        shot("sync", "04-panel-up-to-date", window: panel)
    }

    /// Denied, expired and failed grants: the form again with the reason.
    func testSyncSignInEnds() throws {
        try requireSyncStandin()
        for (grant, name) in [("deny 300", "denied"), ("expire 300", "expired"), ("fail 300", "failed")] {
            launchSync(grant: grant)
            _ = openPanel()
            tap("sync.signin")
            type("sync.signin.server", "hearth.example")
            tap("sync.signin.continue")
            waitInWindow("sync.signin.ended")
            shot("sync", "05-signin-\(name)", window: window(with: "sync.signin.ended"))
            app.terminate()
        }
    }

    func testSyncPanelSyncing() throws {
        try requireSyncStandin()
        let panel = signedIn(scene: "syncing", state: "Syncing 3 files")
        shot("sync", "06-panel-syncing", window: panel)
    }

    func testSyncPanelPaused() throws {
        try requireSyncStandin()
        let panel = signedIn(scene: "up-to-date", state: "Up to date")
        tap("sync.pause")
        waitForState("Paused")
        shot("sync", "07-panel-paused", window: panel)
        tap("sync.pause")
        waitForState("Up to date")
    }

    func testSyncPanelOffline() throws {
        try requireSyncStandin()
        shot("sync", "08-panel-offline", window: signedIn(scene: "offline", state: "Offline"))
    }

    /// A large removal: the panel's card, the window's details, Allow.
    func testSyncLargeRemoval() throws {
        try requireSyncStandin()
        shot("sync", "09-panel-large-removal", window: signedIn(scene: "mass-change", state: "Needs attention"))
        tap("sync.massChange.details")
        waitInWindow("sync.window.allow")
        shot("sync", "10-attention-large-removal", window: window(with: "sync.window.allow"))
        tap("sync.window.allow")
        _ = openPanel()
        waitForState("Up to date")
    }

    /// A stop with its one action (Confirm Folder), which clears it.
    func testSyncStopped() throws {
        try requireSyncStandin()
        shot("sync", "11-panel-stopped", window: signedIn(scene: "stopped", state: "Needs attention"))
        tap("sync.stopAction")
        waitForState("Up to date")
    }

    func testSyncItemsNotSynced() throws {
        try requireSyncStandin()
        shot("sync", "12-panel-not-synced", window: signedIn(scene: "problems", state: "2 items not synced"))
        tap("sync.problems")
        waitInWindow("sync.attentionPage")
        shot("sync", "13-attention-not-synced", window: window(with: "sync.attentionPage"))
    }

    func testSyncConflicts() throws {
        try requireSyncStandin()
        shot("sync", "14-panel-conflicts", window: signedIn(scene: "conflicts", state: "Up to date"))
        tap("sync.conflicts")
        waitInWindow("sync.conflictsPage")
        shot("sync", "15-conflicts", window: window(with: "sync.conflictsPage"))
    }

    /// Settings, Sync: Account, Folders, Network, General.
    func testSyncSettings() throws {
        try requireSyncStandin()
        _ = signedIn(scene: "up-to-date", state: "Up to date")
        tap("sync.settings")
        wait("sync.settings.account")
        shot("sync", "16-settings-account", window: window(with: "sync.settings.account"))
        for (n, (segment, id)) in [("Folders", "sync.settings.folders"), ("Network", "sync.settings.network"),
                                   ("General", "sync.settings.general")].enumerated() {
            segmentButton(segment).click()
            wait(id)
            if segment == "Folders" { wait("sync.folder.Photos") }
            shot("sync", "\(17 + n)-settings-\(segment.lowercased())", window: window(with: id))
        }
    }

    // MARK: Helpers

    private func requireSyncStandin() throws {
        try XCTSkipIf(env["HN_SYNC_STANDIN"] == nil, "HN_SYNC_STANDIN names the stand-in sync service")
    }

    /// Starts the app with no account, the stand-in as its sync service in
    /// `scene`, its grants answered with `grant` after the milliseconds
    /// given. The main window shows the Server screen (nothing of the main
    /// app is under test here).
    private func launchSync(scene: String = "up-to-date", grant: String = "allow 300") {
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_SYNC_PROGRAM"] = env["HN_SYNC_STANDIN"]
        app.launchEnvironment["HEARTH_STANDIN_SCENE"] = scene
        app.launchEnvironment["HEARTH_STANDIN_GRANT"] = grant
        app.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        app.launchEnvironment["HEARTH_TEST_STORAGE"] = "1"
        app.launchEnvironment["HEARTH_TEST_SERVER"] = "ask"
        app.launchEnvironment["HEARTH_TEST_NO_OFFER"] = "1"
        app.launchEnvironment["HEARTH_TEST_NO_BROWSER"] = "1"
        if env["HN_THEME"] == "dark" { app.launchEnvironment["HEARTH_TEST_APPEARANCE"] = "dark" }
        app.launchArguments += ["-ApplePersistenceIgnoreState", "YES"]
        app.launch()
    }

    /// Signed in to the stand-in in `scene`, the panel open at `state`.
    private func signedIn(scene: String, state: String) -> XCUIElement {
        launchSync(scene: scene)
        _ = openPanel()
        tap("sync.signin")
        type("sync.signin.server", "hearth.example")
        tap("sync.signin.continue")
        XCTAssertTrue(gone("sync.signin.server", within: 20), "the sign-in never ended")
        let panel = openPanel()
        waitForState(state)
        // The lists' first answer drawn.
        Thread.sleep(forTimeInterval: 1)
        return panel
    }

    /// Clicks the menu bar item and answers its panel.
    private func openPanel(file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        // The panel's own element (a MenuBarExtra's window answers as a
        // dialog, not a window; the element fills it).
        let panel = element("sync.panel")
        if panel.exists { return panel }
        let item = app.statusItems.firstMatch
        if !item.waitForExistence(timeout: 15) {
            shot("failed", "statusItem", query: false)
            XCTFail("the menu bar item did not appear", file: file, line: line)
        }
        item.click()
        if !panel.waitForExistence(timeout: 10) {
            shot("failed", "panel", query: false)
            // What the app showed instead, for the log.
            print("sync: no panel after a click on \(item.debugDescription)\n\(app.debugDescription)")
            XCTFail("the panel did not open", file: file, line: line)
        }
        return panel
    }

    /// Waits for `id` in the sync window; when it does not come, the log
    /// gets what the app shows instead (its windows and their elements).
    private func waitInWindow(_ id: String, timeout: TimeInterval = 15, file: StaticString = #filePath, line: UInt = #line) {
        if element(id).waitForExistence(timeout: timeout) { return }
        shot("failed", id, query: false)
        print("sync: no \(id); the app's windows:\n\(app.debugDescription)")
        XCTFail("\(id) did not appear", file: file, line: line)
    }

    /// The app's window holding the element `id`.
    private func window(with id: String) -> XCUIElement {
        app.windows.containing(.any, identifier: id).firstMatch
    }

    /// Waits for the panel's state line to read `label`.
    private func waitForState(_ label: String, file: StaticString = #filePath, line: UInt = #line) {
        let state = element("sync.state")
        let deadline = Date().addingTimeInterval(20)
        // The Mac gives a text's words as its value (iOS as its label).
        func read() -> String { state.exists ? (state.value as? String ?? state.label) : "nothing" }
        while Date() < deadline {
            if read() == label { return }
            Thread.sleep(forTimeInterval: 0.2)
        }
        shot("failed", "state-\(label)", query: false)
        XCTFail("the state never read \(label) (it read \(read()))", file: file, line: line)
    }

    /// Whether the element `id` is gone within the time given.
    private func gone(_ id: String, within seconds: TimeInterval) -> Bool {
        let e = element(id)
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            if !e.exists { return true }
            Thread.sleep(forTimeInterval: 0.2)
        }
        return false
    }

    /// A segment of the Sync settings' section picker.
    private func segmentButton(_ name: String) -> XCUIElement {
        let picker = element("sync.settings.section")
        let radio = picker.radioButtons[name]
        return radio.exists ? radio : picker.buttons[name]
    }
}
#endif
