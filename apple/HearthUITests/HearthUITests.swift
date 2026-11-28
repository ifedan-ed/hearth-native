// The app's flows against the stand-in Hearth (core/crates/standin),
// started by ci/apple/ui-tests.sh, which also sets the theme and passes
// these through xcodebuild (TEST_RUNNER_ prefixed):
//   HN_STANDIN_ORIGIN  the stand-in's address
//   HN_SHOTS           the folder the screenshots are written to, named
//                      flow-step-device-theme-textsize.png
//   HN_DEVICE          iphone, ipad or mac
//   HN_THEME           light or dark
//   HN_TEXT            default or xxxl (the largest accessibility size)
//   HN_BUDGETS=1       also prepare the speed budgets' launches
//   HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD  the live check alone
//
// Each test starts signed out (HEARTH_TEST_RESET) unless it is testing
// what a later start finds.

import XCTest
#if os(iOS)
import UIKit
#endif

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
        #if os(macOS)
        // The Mac's accessibility tree of a 10,000-row list is too large
        // for XCUITest's queries (they time out): /Big is opened from the
        // sidebar, pictured without a query, and the app started again.
        app.staticTexts["Big"].firstMatch.tap()
        Thread.sleep(forTimeInterval: 3)
        shot("demo", "04-big", query: false)
        app.terminate()
        launch(reset: false)
        wait("file.Documents")
        #else
        goBack(from: "Documents")
        tap("file.Big")
        wait("file.folder 00000")
        shot("demo", "04-big")
        app.swipeUp()
        app.swipeUp()
        shot("demo", "05-big-scrolled")
        #endif

        if split {
            tap("launcher.open")
        } else {
            app.tabBars.buttons["Apps"].tap()
        }
        wait("app.files")
        shot("demo", "06-apps")
        closeLauncher()

        openSettings()
        wait("sync.connect")
        shot("demo", "07-settings")
        reveal("sync.connect")
        tap("sync.connect")
        // The browser sheet shows the stand-in's page (it does not load);
        // the grant is decided by polling and the sheet goes once it is.
        wait("sync.connected", timeout: 30)
        shot("demo", "08-connected")

        reveal("settings.signout")
        press("settings.signout")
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
        replace("signin.code", "123456")
        tap("signin.continue")
        wait("file.Documents")
        shot("twofa", "03-files")
    }

    /// The mailed code and its link (through the app's scheme, as the
    /// simulator cannot verify universal links): the link of this device's
    /// own start signs in at once; another device's asks first. The state
    /// is the stand-in's first ("st-1"): ci/apple/ui-tests.sh starts a
    /// fresh stand-in for each run, and no earlier test mails a code or
    /// asks for a web ticket.
    func testEmailLink() throws {
        try requireStandin()
        try skipLinksOnTheMac()
        launch(reset: true)
        type("signin.login", "demo@example.org")
        tap("signin.mail")
        // A tap while the keyboard is still settling can be lost: once more.
        if !element("signin.code").waitForExistence(timeout: 5) { tap("signin.mail") }
        wait("signin.code")
        shot("email", "01-code-sent")
        openLink(URL(string: "hearth:///app/signin/code#a=demo%40example.org&c=123456&s=st-1")!)
        wait("file.Documents")
        shot("email", "02-signed-in")

        launch(reset: true)
        openLink(URL(string: "hearth:///app/signin/code#a=demo%40example.org&c=123456&s=st-other")!)
        wait("signin.othercode")
        shot("email", "03-other-device")
        tap("signin.here")
        wait("file.Documents")
    }

    /// Links: a folder (with the folders above it), a public link's page
    /// and a screen not native yet (through its web ticket), each handed to
    /// the app at start as onOpenURL hands it (HEARTH_TEST_LINK): a link
    /// the test opens through the system reaches a second copy of the app.
    func testLinks() throws {
        try requireStandin()
        launch(reset: true)
        signIn("demo", "demo")
        wait("file.Documents")
        app.terminate()

        launch(reset: false, link: "hearth:///files/all/Documents/Letters")
        // Letters is empty: its "No files" shows it opened.
        let empty = app.staticTexts["No files"].firstMatch
        if !empty.waitForExistence(timeout: 10) { shot("failed", "letters") }
        XCTAssertTrue(empty.exists, "Letters did not open")
        shot("links", "01-folder")
        app.terminate()

        launch(reset: false, link: "hearth:///s/abc123")
        wait("web.done")
        Thread.sleep(forTimeInterval: 2)
        shot("links", "02-public-link")
        tap("web.done")
        app.terminate()

        launch(reset: false, link: "hearth:///mail")
        wait("web.done")
        Thread.sleep(forTimeInterval: 2)
        shot("links", "03-web-screen")
        tap("web.done")
        wait("file.Documents")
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
        XCTAssertTrue(element("files.offline").isHittable, "Offline is not on screen")
        shot("offline", "01-files")
    }

    /// Prepares the speed budgets (plan 5.4): signed in as demo with the
    /// top folder in the cache (/Big is cached by the script's first,
    /// uncounted start with it open). ci/apple/ui-tests.sh then starts
    /// an optimised build plainly, with no UI test attached (the test
    /// harness's accessibility traffic would be measured too), and reads
    /// the times the app logs.
    func testBudgetsPrepare() throws {
        try requireStandin()
        try XCTSkipUnless(env["HN_BUDGETS"] == "1", "HN_BUDGETS=1 prepares the budgets")
        launch(reset: true)
        signIn("demo", "demo")
        wait("file.Documents")
        app.terminate()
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
        // The temporary account holds Documents, Notes, Photos and
        // Welcome.txt; Notes holds Shopping.txt.
        wait("file.Notes", timeout: 30)
        shot("live", "01-files")
        tap("file.Notes")
        wait("file.Shopping.txt", timeout: 30)
        shot("live", "02-notes")
        if split {
            tap("launcher.open")
        } else {
            app.tabBars.buttons["Apps"].tap()
        }
        wait("app.files")
        shot("live", "03-apps")
    }

    // MARK: Steps

    /// On the Mac, a link opened by the test starts a second copy of the
    /// app (XCUITest's copy is not the one Launch Services hands links to):
    /// the mailed link's flow through the system is tested on iOS.
    private func skipLinksOnTheMac() throws {
        #if os(macOS)
        throw XCTSkip("links on the Mac: the test's copy of the app does not receive them")
        #endif
    }

    private func requireStandin() throws {
        try XCTSkipIf(env["HN_STANDIN_ORIGIN"] == nil, "HN_STANDIN_ORIGIN names the stand-in")
    }

    private func launch(reset: Bool, origin: String? = nil, link: String? = nil) {
        app = XCUIApplication()
        if let link { app.launchEnvironment["HEARTH_TEST_LINK"] = link }
        app.launchEnvironment["HEARTH_TEST_ORIGIN"] = origin ?? env["HN_STANDIN_ORIGIN"]
        if reset { app.launchEnvironment["HEARTH_TEST_RESET"] = "1" }
        #if os(macOS)
        app.launchEnvironment["HEARTH_TEST_STORAGE"] = "1"
        if env["HN_THEME"] == "dark" { app.launchEnvironment["HEARTH_TEST_APPEARANCE"] = "dark" }
        #else
        if env["HN_TEXT"] == "xxxl" {
            app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        }
        #endif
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

    private func tap(_ id: String) {
        let e = element(id)
        if !e.waitForExistence(timeout: 10) { shot("failed", id) }
        XCTAssertTrue(e.exists, "\(id) did not appear")
        e.tap()
    }

    private func type(_ id: String, _ text: String) {
        let e = element(id)
        XCTAssertTrue(e.waitForExistence(timeout: 10), "\(id) did not appear")
        e.tap()
        e.typeText(text)
    }

    /// Back to the folder above: the navigation bar's back button on iOS,
    /// the sidebar's top place on the Mac.
    private func goBack(from title: String) {
        #if os(macOS)
        app.staticTexts["All files"].firstMatch.tap()
        #else
        app.navigationBars[title].buttons.element(boundBy: 0).tap()
        #endif
    }

    /// Taps where the element is drawn. After the browser sheet closes, the
    /// accessibility tree can report a visible button as covered for a
    /// while; a finger's tap at its place is what counts (if something
    /// really covered it, the next step's dialog would not open).
    private func press(_ id: String) {
        let e = element(id)
        XCTAssertTrue(e.waitForExistence(timeout: 10), "\(id) did not appear")
        let hittable = NSPredicate(format: "isHittable == true")
        _ = XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: hittable, object: e)], timeout: 5)
        if e.isHittable {
            e.tap()
        } else {
            e.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
        }
    }

    /// Scrolls until the element is on screen (the largest text sizes push
    /// a form's lower rows below the fold).
    private func reveal(_ id: String) {
        let e = element(id)
        for _ in 0..<6 where !(e.exists && e.isHittable) {
            app.swipeUp()
        }
    }

    /// Hands a link to the app through the system, as another app would
    /// (the same route as `simctl openurl`). iOS asks "Open in Hearth?" for
    /// a scheme opened from outside the app: the test answers Open.
    private func openLink(_ url: URL) {
        app.open(url)
        #if os(iOS)
        let open = XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Open"]
        if open.waitForExistence(timeout: 3) { open.tap() }
        #endif
    }

    /// Replaces a field's text.
    private func replace(_ id: String, _ text: String) {
        let e = element(id)
        e.tap()
        #if os(macOS)
        e.typeKey("a", modifierFlags: .command)
        e.typeText(text)
        #else
        let old = (e.value as? String) ?? ""
        e.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: old.count) + text)
        #endif
    }

    private func closeLauncher() {
        if split {
            tap("launcher.done")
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

    /// The dialog's Sign out (an action sheet on iOS, a sheet or alert on
    /// the Mac): by its identifier, else by its label beside the row's own.
    private func confirmSignOut() {
        let byID = element("settings.signout.confirm")
        if byID.waitForExistence(timeout: 3) {
            byID.tap()
            return
        }
        let byLabel = app.buttons.matching(NSPredicate(format: "label == 'Sign out' AND identifier != 'settings.signout'")).firstMatch
        if !byLabel.waitForExistence(timeout: 5) { shot("failed", "signout-dialog") }
        XCTAssertTrue(byLabel.exists, "the dialog's Sign out did not appear")
        byLabel.tap()
    }

    /// The picture upright: a landscape screen is captured in the device's
    /// portrait frame, so it is turned by the device's orientation.
    private func png(_ shot: XCUIScreenshot) -> Data {
        #if os(iOS)
        let turn: UIImage.Orientation? = switch XCUIDevice.shared.orientation {
        case .landscapeLeft: .left
        case .landscapeRight: .right
        default: nil
        }
        guard let turn, let cg = shot.image.cgImage else { return shot.pngRepresentation }
        let upright = UIImage(cgImage: cg, scale: 1, orientation: turn)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: upright.size, format: format).pngData { _ in upright.draw(at: .zero) }
        #else
        return shot.pngRepresentation
        #endif
    }

    /// Writes the screen (the window, on the Mac) to HN_SHOTS and attaches it.
    /// `query: false` takes the whole screen without asking the app's
    /// accessibility tree for its window.
    private func shot(_ flow: String, _ step: String, query: Bool = true) {
        #if os(macOS)
        let shot = query ? app.windows.firstMatch.screenshot() : XCUIScreen.main.screenshot()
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
            try png(shot).write(to: url)
        } catch {
            XCTFail("screenshot \(url.path): \(error)")
        }
    }
}
