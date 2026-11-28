// The app's flows against the stand-in Hearth (core/crates/standin),
// started by ci/apple/ui-tests.sh, which also sets the theme and passes
// these through xcodebuild (TEST_RUNNER_ prefixed):
//   HN_STANDIN_ORIGIN  the stand-in's address
//   HN_SHOTS           the folder the screenshots are written to, named
//                      flow-step-device-theme-textsize.png
//   HN_DEVICE          iphone, ipad or mac
//   HN_THEME           light or dark
//   HN_TEXT            default or xxxl (the largest accessibility size)
//   HN_BUDGETS=1       also run the speed budgets' launches
//   HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD  the live check alone
//
// Each test starts signed out (HEARTH_TEST_RESET) unless it is testing
// what a later start finds.

import XCTest

@MainActor
final class HearthUITests: XCTestCase {
    private let env = ProcessInfo.processInfo.environment
    private var app: XCUIApplication!
    private var device: String { env["HN_DEVICE"] ?? "local" }
    private var split: Bool { device != "iphone" }

    override func setUp() async throws {
        continueAfterFailure = false
        #if os(iOS)
        if device == "ipad" { XCUIDevice.shared.orientation = .landscapeLeft }
        #endif
    }

    // MARK: Flows

    /// Sign in as demo, browse, the launcher, Settings, connect, sign out.
    func testDemo() throws {
        try requireStandin()
        launch(reset: true)
        wait("signin.login")
        shot("demo", "01-signin")
        signIn("demo", "demo")
        wait("file.Documents")
        shot("demo", "02-files")

        tap("file.Documents")
        wait("file.Contract.pdf")
        shot("demo", "03-documents")
        if split {
            tap("place./")
        } else {
            app.navigationBars.buttons.firstMatch.tap()
        }
        tap("file.Big")
        wait("file.folder 00000")
        shot("demo", "04-big")
        app.swipeUp()
        app.swipeUp()
        shot("demo", "05-big-scrolled")

        if split {
            tap("launcher.open")
        } else {
            tap("tab.apps", in: app.tabBars.buttons["Apps"])
        }
        wait("app.files")
        shot("demo", "06-apps")
        closeLauncher()

        openSettings()
        wait("sync.connect")
        shot("demo", "07-settings")
        tap("sync.connect")
        // The browser sheet asks first on iOS; the grant is decided by
        // polling, so the test waits for Connected either way.
        acceptBrowserPrompt()
        wait("sync.connected", timeout: 30)
        shot("demo", "08-connected")

        tap("settings.signout")
        confirmSignOut()
        wait("signin.login")
        shot("demo", "09-signed-out")
    }

    /// A password, then a wrong and a right authenticator code.
    func testTwoFactor() throws {
        try requireStandin()
        launch(reset: true)
        signIn("twofa", "twofa")
        wait("signin.code")
        shot("twofa", "01-code")
        type("signin.code", "000000")
        tap("signin.continue")
        wait("signin.error")
        shot("twofa", "02-wrong-code")
        type("signin.code", String(repeating: XCUIKeyboardKey.delete.rawValue, count: 6) + "123456")
        tap("signin.continue")
        wait("file.Documents")
        shot("twofa", "03-files")
    }

    /// Hearth not reachable at start: signed in, the cache shown, "Offline".
    func testOffline() throws {
        try requireStandin()
        launch(reset: true)
        signIn("demo", "demo")
        wait("file.Documents")
        app.terminate()
        launch(reset: false, origin: "http://127.0.0.1:9")
        wait("file.Documents")
        wait("files.offline")
        shot("offline", "01-files")
    }

    /// The speed budgets (plan 5.4), measured by the app itself and logged
    /// (ci/apple/ui-tests.sh reads and checks them): cold starts to the
    /// Files list from the cache, then /Big's first rows from the cache.
    /// Apple's launch metric runs too, for its own figures in the log.
    func testBudgets() throws {
        try requireStandin()
        try XCTSkipUnless(env["HN_BUDGETS"] == "1", "HN_BUDGETS=1 runs the budgets")
        launch(reset: true)
        signIn("demo", "demo")
        wait("file.Documents")
        tap("file.Big")
        wait("file.folder 00000")
        app.terminate()

        for _ in 0..<5 {
            launch(reset: false)
            wait("file.Documents")
            app.terminate()
        }
        launch(reset: false)
        wait("file.Big")
        tap("file.Big")
        wait("file.folder 00000")
        app.terminate()

        let options = XCTMeasureOptions()
        options.iterationCount = 5
        measure(metrics: [XCTApplicationLaunchMetric(waitUntilResponsive: true)], options: options) {
            launch(reset: false, launchOnly: true)
        }
    }

    /// The live check (workflow_dispatch `live`): sign in to a real Hearth
    /// with a temporary account and see the Files list. No screenshots:
    /// the account's names stay out of the public artifacts.
    func testLive() throws {
        guard let origin = env["HN_LIVE_ORIGIN"], let user = env["HN_LIVE_USER"],
              let password = env["HN_LIVE_PASSWORD"] else {
            throw XCTSkip("HN_LIVE_* run the live check")
        }
        launch(reset: true, origin: origin)
        signIn(user, password)
        wait("files.list", timeout: 30)
        XCTAssertFalse(element("signin.error").exists)
    }

    // MARK: Steps

    private func requireStandin() throws {
        try XCTSkipIf(env["HN_STANDIN_ORIGIN"] == nil, "HN_STANDIN_ORIGIN names the stand-in")
    }

    private func launch(reset: Bool, origin: String? = nil, launchOnly: Bool = false) {
        if !launchOnly || app == nil {
            app = XCUIApplication()
            app.launchEnvironment["HEARTH_TEST_ORIGIN"] = origin ?? env["HN_STANDIN_ORIGIN"]
            if reset { app.launchEnvironment["HEARTH_TEST_RESET"] = "1" }
            #if os(macOS)
            app.launchEnvironment["HEARTH_TEST_STORAGE"] = "1"
            if env["HN_THEME"] == "dark" { app.launchArguments += ["-AppleInterfaceStyle", "Dark"] }
            #else
            if env["HN_TEXT"] == "xxxl" {
                app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
            }
            #endif
        }
        app.launch()
    }

    private func signIn(_ user: String, _ password: String) {
        type("signin.login", user)
        type("signin.password", password)
        tap("signin.submit")
    }

    private func element(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    private func wait(_ id: String, timeout: TimeInterval = 15, file: StaticString = #filePath, line: UInt = #line) {
        if !element(id).waitForExistence(timeout: timeout) {
            shot("failed", id)
            XCTFail("\(id) did not appear", file: file, line: line)
        }
    }

    private func tap(_ id: String, in fallback: XCUIElement? = nil) {
        let e = element(id)
        if e.waitForExistence(timeout: 10) || fallback == nil {
            e.tap()
        } else {
            fallback?.tap()
        }
    }

    private func type(_ id: String, _ text: String) {
        let e = element(id)
        XCTAssertTrue(e.waitForExistence(timeout: 10), "\(id) did not appear")
        e.tap()
        e.typeText(text)
    }

    private func closeLauncher() {
        if split {
            #if os(macOS)
            app.typeKey(.escape, modifierFlags: [])
            #else
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.05, dy: 0.95)).tap()
            #endif
        } else {
            app.tabBars.buttons["Files"].tap()
        }
    }

    private func openSettings() {
        #if os(macOS)
        app.typeKey(",", modifierFlags: .command)
        #else
        tap("settings.open")
        #endif
    }

    private func acceptBrowserPrompt() {
        #if os(iOS)
        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let button = springboard.buttons["Continue"]
        if button.waitForExistence(timeout: 5) { button.tap() }
        #else
        let button = app.buttons["Continue"]
        if button.waitForExistence(timeout: 5) { button.tap() }
        #endif
    }

    private func confirmSignOut() {
        let byID = element("settings.signout.confirm")
        if byID.waitForExistence(timeout: 3) {
            byID.tap()
            return
        }
        // Dialogs do not always carry identifiers: the dialog's own button.
        let inDialog = app.sheets.buttons["Sign out"].exists ? app.sheets.buttons["Sign out"] : app.alerts.buttons["Sign out"]
        inDialog.tap()
    }

    /// Writes the screen (the window, on the Mac) to HN_SHOTS and attaches it.
    private func shot(_ flow: String, _ step: String) {
        #if os(macOS)
        let shot = app.windows.firstMatch.screenshot()
        #else
        let shot = XCUIScreen.main.screenshot()
        #endif
        let name = "\(flow)-\(step)-\(device)-\(env["HN_THEME"] ?? "light")-\(env["HN_TEXT"] ?? "default")"
        let attachment = XCTAttachment(screenshot: shot)
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
        guard let dir = env["HN_SHOTS"] else { return }
        let url = URL(fileURLWithPath: dir).appendingPathComponent("\(name).png")
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        do {
            try shot.pngRepresentation.write(to: url)
        } catch {
            XCTFail("screenshot \(url.path): \(error)")
        }
    }
}
