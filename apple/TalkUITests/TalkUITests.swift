// Hearth Talk's flows: the screens on the sample chats of the mockups
// (HEARTH_TEST_TALK=samples), signed in against the stand-in Hearth, with
// a screenshot of every screen; and the stand-in's own Talk through the
// core (testStandinChat: Ben answers what is sent; testStandardRoom: a
// Standard group, the Copilot and bots). ci/apple/talk-tests.sh starts the stand-in, sets the theme and
// passes these through xcodebuild (TEST_RUNNER_ prefixed):
//   HN_STANDIN_ORIGIN  the stand-in's address
//   HN_SHOTS           the screenshots' folder, flow-step-device-theme-text.png
//   HN_DEVICE          iphone or ipad
//   HN_THEME           light or dark
//   HN_TEXT            default or xxxl (the largest accessibility size)

import UIKit
import notify
import XCTest

@MainActor
final class TalkUITests: XCTestCase {
    private let env = ProcessInfo.processInfo.environment
    private var app: XCUIApplication!
    private var device: String { env["HN_DEVICE"] ?? "local" }

    override func setUp() async throws {
        continueAfterFailure = false
        try XCTSkipIf(env["HN_STANDIN_ORIGIN"] == nil, "HN_STANDIN_ORIGIN names the stand-in")
    }

    /// Signs in with Hearth's sign-in (shared), then the chat list: the
    /// pinned row, the rows, a swipe's actions, search, Calls, Settings.
    func testListAndPlaces() throws {
        launch(reset: true)
        wait("signin.login")
        shot("signin", "01-signin")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("pinned.Ada")
        Thread.sleep(forTimeInterval: 1)
        shot("list", "01-chats")
        // A row's swipe: Mute (and Read when unread).
        element("chat.Grace Bello").swipeLeft()
        Thread.sleep(forTimeInterval: 0.6)
        shot("list", "02-swipe")
        element("chat.Grace Bello").swipeRight()
        Thread.sleep(forTimeInterval: 0.6)
        app.buttons["Calls"].firstMatch.tap()
        wait("calls")
        shot("list", "03-calls")
        app.buttons["Settings"].firstMatch.tap()
        reveal(element("settings.signout"), in: app)
        XCTAssertTrue(element("settings.version").exists, "Settings say which build this is")
        shot("list", "04-settings")
        app.buttons["Search"].firstMatch.tap()
        // The iPad's search tab holds the field behind its bar's Search
        // button (the iPhone's shows the field at once).
        if device == "ipad" {
            let barSearch = app.navigationBars["Search"].buttons["Search"]
            XCTAssertTrue(barSearch.waitForExistence(timeout: 10), "the bar's Search button")
            finger(barSearch)
        }
        let field = app.searchFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 10), "the search field")
        finger(field)
        field.typeText("pitch")
        Thread.sleep(forTimeInterval: 0.8)
        shot("list", "05-search")
    }

    /// A chat: the column, sending, a reply by swipe, the long press's menu,
    /// a sticker full screen (a tap closes it), the attach sheet.
    // Known problem (iPad, run 49051639321, dark default only): a UI query
    // timed out (line of the failure: the simulator's tree too slow to
    // read); the other modes passed. docs/todo.md.
    func testChat() throws {
        openAda()
        shot("chat", "01-chat")
        checkEmptyComposer()
        compose("On my way")
        shot("chat", "02-typing")
        press("composer.send")
        Thread.sleep(forTimeInterval: 1.2)
        shot("chat", "03-sent")
        // The keyboard down, so the long press's menu has room (a swipe
        // that came too soon after sending left it up at the largest text).
        for _ in 0..<3 {
            guard keyboardShown() else { break }
            app.swipeDown()
            Thread.sleep(forTimeInterval: 0.6)
        }
        // (The column holds only the rows on screen: an older message is
        // scrolled to before it is touched.)
        reveal(element("message.a4"), down: true)
        inView(element("message.a4")).press(forDuration: 1.2)
        Thread.sleep(forTimeInterval: 0.8)
        shot("chat", "04-menu")
        menuButton("Reply").tap()
        wait("composer.reply.cancel")
        shot("chat", "05-reply")
        press("composer.reply.cancel")
        XCTAssertTrue(element("composer.reply.cancel").waitForNonExistence(timeout: 5), "Cancel reply closes the quote")
        // The reply leaves the keyboard up over the sticker: lowered as a
        // person does, then the sticker tapped where it shows clear of
        // the floating top and the composer. XCUIElement.tap() scrolled it
        // under the top bar with the keyboard up and missed (Expo
        // 749373f5, bd753325, 22242b4a).
        lowerKeyboard()
        let sticker = element("sticker.a6")
        // The sticker follows the message just replied to. At the
        // largest text size it is a few screens towards newer messages.
        reveal(sticker, down: false)
        XCTAssertTrue(sticker.waitForExistence(timeout: 10), "sticker.a6 did not appear")
        inView(sticker).tap()
        wait("media.viewer")
        Thread.sleep(forTimeInterval: 0.5)
        shot("chat", "06-sticker")
        element("media.viewer").tap()
        XCTAssertTrue(element("media.viewer").waitForNonExistence(timeout: 5), "a tap closes the sticker")
        press("composer.attach")
        wait("attach.camera")
        tap("attach.recent.food")
        wait("attach.send")
        Thread.sleep(forTimeInterval: 0.8)
        shot("attach", "01-attach")
        // Send whole, on the screen and clear of the choices: it was laid
        // over the sheet's top edge and half of it cut away.
        let send = element("attach.send"), window = app.windows.firstMatch.frame
        XCTAssertTrue(send.isHittable, "Send can be tapped")
        XCTAssertGreaterThanOrEqual(send.frame.height, 44)
        XCTAssertLessThanOrEqual(send.frame.maxY, window.maxY)
        XCTAssertGreaterThanOrEqual(send.frame.minY, element("attach.recent.food").frame.maxY)
    }

    /// The chat's column as docs/design.md draws it (Hearth Talk,
    /// "Bubbles"), in the samples' Weekend trip, a group that holds one
    /// of everything: runs of one sender with the name at the head and
    /// the picture and the tail at the foot, a day's pill, a reply's
    /// quote, a card, a call, the pinned bar, and Markdown (a heading, a
    /// numbered list, tasks, struck words, a quote, a link, a table, code
    /// with Copy code). A picture of each part of the chat.
    func testBubbles() throws {
        launch(reset: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("pinned.Ada")
        let row = element("chat.Weekend trip")
        reveal(row, in: app)
        shot("bubbles", "00-list")
        row.tap()
        wait("composer.field")
        Thread.sleep(forTimeInterval: 1)
        // The newest messages: one's own run (the tail on its last
        // bubble), code, the table; the pinned bar under the title.
        shot("bubbles", "01-newest")
        XCTAssertTrue(element("chat.pinned").exists, "the pinned bar")
        XCTAssertTrue(element("message.w12").exists, "the newest message is on screen")
        let copy = element("code.copy")
        reveal(copy, down: true)
        XCTAssertEqual(copy.label, "Copy code")
        // Where it shows clear of the bars (at the largest text it can
        // stand under the title after the scrolling).
        inView(copy).tap()
        XCTAssertTrue(app.buttons["Copied"].waitForExistence(timeout: 3), "Copy code says it copied")
        XCTAssertTrue(app.buttons["Copy code"].waitForExistence(timeout: 5), "and is Copy code again")
        // The table's message (w9): at the largest text its table is wider
        // than the screen, so the message is scrolled to by its key.
        reveal(element("message.w9"), down: true)
        XCTAssertTrue(element("table").exists, "the table")
        shot("bubbles", "02-table-code")
        // Further up: the plan (a heading, a numbered list, tasks) and a
        // quote with a link.
        reveal(element("message.w7"), down: true)
        shot("bubbles", "03-markdown")
        // The first day: the day's pill, a run under its sender's name, a
        // reply, the card, the call.
        reveal(element("message.w1"), down: true)
        XCTAssertTrue(element("day").exists, "a day's pill")
        XCTAssertTrue(element("sender.w1").exists, "the run's first bubble has its sender's name")
        XCTAssertFalse(element("sender.w2").exists, "the run's next bubble has none")
        shot("bubbles", "04-first-day")
        // One's own stand at the trailing side, others' at the leading.
        // (At the largest text they are further down: each scrolled to.)
        reveal(element("message.w3"), down: false)
        let theirs = element("message.w3").label
        reveal(element("message.w5"), down: false)
        let mine = element("message.w5").label
        XCTAssertTrue(theirs.contains("I can take four"), "a reply reads with its words: \(theirs)")
        XCTAssertTrue(mine.contains("The budget so far"), mine)
        // Under the day's first run, each scrolled to (the column holds
        // only the rows on screen).
        for id in ["quote", "card", "call.line"] {
            reveal(element(id), down: false)
        }
    }

    /// A chat of 5,000 messages (the samples' long chat): it opens at its
    /// newest message, and flinging back through its history keeps the
    /// frames coming. The app's own frame meter (FrameMeter, test builds)
    /// writes the time between frames while the column scrolls; the
    /// figures go beside the screenshots. One mode is enough for them.
    func testLongChat() throws {
        try XCTSkipIf(env["HN_THEME"] == "dark" || env["HN_TEXT"] == "xxxl", "measured once, in light at the default size")
        let frames = env["HN_SHOTS"].map { "\($0)/talk-long-frames-\(device).txt" }
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_ORIGIN"] = env["HN_STANDIN_ORIGIN"]
        app.launchEnvironment["HEARTH_TEST_TALK"] = "samples"
        app.launchEnvironment["HEARTH_TEST_TALK_LONG"] = "5000"
        app.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        if let frames { app.launchEnvironment["HEARTH_TEST_FRAMES"] = frames }
        app.launch()
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("pinned.Ada")
        let row = element("chat.Kemi Alabi")
        reveal(row, in: app)
        let tapped = Date()
        row.tap()
        XCTAssertTrue(element("message.h4999").waitForExistence(timeout: 10), "the long chat opens at its newest message")
        let opened = Date().timeIntervalSince(tapped)
        shot("long", "01-newest")
        // Back through the history: each fling brings older pages in.
        let column = app.collectionViews["chat.column"]
        let started = Date()
        for _ in 0..<40 { column.swipeDown(velocity: .fast) }
        let flung = Date().timeIntervalSince(started)
        Thread.sleep(forTimeInterval: 1)
        shot("long", "02-history")
        XCTAssertFalse(element("message.h4999").exists, "the newest message is far below")
        // And down again to the foot.
        for _ in 0..<6 { column.swipeUp(velocity: .fast) }
        Thread.sleep(forTimeInterval: 1)
        guard let frames else { return }
        let figures = (try? String(contentsOfFile: frames, encoding: .utf8)) ?? ""
        XCTAssertTrue(figures.contains("frames "), "the frame meter wrote its figures")
        let summary = figures + String(format: "open_s %.2f\nflings 40\nflings_s %.1f\n", opened, flung)
        try summary.write(toFile: frames, atomically: true, encoding: .utf8)
        add(XCTAttachment(string: summary))
    }

    /// Links in messages (Maintainer, 2026-12-09: "Can't even display links
    /// well"), in the samples' Design team chat: a short link, a tracking
    /// link of over 300 characters (drawn shortened), a link inside a
    /// sentence, mail and telephone links, names with underscores and a
    /// long word with no break. The newest message stands above the
    /// composer with the keyboard down and up; no bubble is wider than
    /// the screen; scrolled to its top, the first message is below the
    /// title; a link held offers Open, Copy and Share; tapped, it opens
    /// in the browser inside Talk.
    // Known problem (iPad, run 49051639321, light default only): "a tapped
    // link opens the in-app browser" failed once; the other modes passed.
    // docs/todo.md.
    func testLinks() throws {
        launch(reset: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("pinned.Design")
        wait("composer.field")
        Thread.sleep(forTimeInterval: 1)
        shot("links", "01-newest")
        let newest = element("message.c2")
        XCTAssertTrue(newest.waitForExistence(timeout: 10), "the chat's newest message")
        aboveComposer(newest, "with the keyboard down")
        press("composer.field")
        let up = eventually(timeout: 5) { keyboardShown() }
        if !up && UIDevice.current.userInterfaceIdiom == .pad {
            // An iPad simulator with a hardware keyboard shows no software
            // keyboard: the composer has the focus, and there is nothing
            // to stand above.
            let focus = element("composer.field").value(forKey: "hasKeyboardFocus") as? Bool
            XCTAssertEqual(focus, true, "the composer has the focus")
        } else {
            XCTAssertTrue(up, "the keyboard came up")
            aboveComposer(newest, "with the keyboard up")
            shot("links", "02-keyboard")
            // Lowering the keyboard drags the chat down a little; back at
            // its foot, the newest message is above the composer again.
            lowerKeyboard()
            app.swipeUp()
            aboveComposer(newest, "with the keyboard down again")
        }

        // Every bubble within the screen's width; the tracking link takes
        // a few lines, not the screen.
        // (The column holds only the rows on screen: each is scrolled to,
        // from the newest back.)
        for key in (1...7).reversed().map({ "message.l\($0)" }) {
            reveal(element(key), down: true)
            let frame = element(key).frame
            XCTAssertTrue(frame.minX >= app.frame.minX && frame.maxX <= app.frame.maxX, "\(key) is within the screen: \(frame)")
        }
        // The first message, with the chat scrolled to its top, is below
        // the title's photo and name.
        let first = element("message.l1")
        for _ in 0..<4 { app.swipeDown() }
        let top = settledFrame(first)
        if top.minY < element("chat.title").frame.maxY { shot("failed", "under-title") }
        XCTAssertGreaterThanOrEqual(top.minY, element("chat.title").frame.maxY, "the first message starts below the title")
        shot("links", "03-top")
        XCTAssertLessThan(element("message.l2").frame.height, app.frame.height / 2, "a long link is drawn shortened")

        // Held: the link's own actions lead the menu.
        inView(first).press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Open link"].firstMatch.waitForExistence(timeout: 5), "Open link is not in the menu")
        shot("links", "04-menu")
        // At the largest text sizes the rest are further down the menu's
        // scrolling list, made as they come into view: Share is checked
        // where the whole menu shows, Copy found where it is.
        if env["HN_TEXT"] != "xxxl" {
            XCTAssertTrue(app.buttons["Share link"].firstMatch.waitForExistence(timeout: 5), "Share link is not in the menu")
        }
        let copy = menuButton("Copy link")
        copy.tap()
        // At the largest text the menu's list may still be moving under
        // the first tap: a second lands where the button came to rest.
        if !copy.waitForNonExistence(timeout: 3) {
            shot("links", "04-menu-still-open")
            finger(copy)
        }
        XCTAssertTrue(copy.waitForNonExistence(timeout: 5), "the menu closed")

        // Tapped: the browser inside Talk (the system's, with its Done).
        // On the link's lines, under the sender's name and clear of the
        // time (the bubble's middle is the gap under the name).
        _ = inView(first)
        let bubble = settledFrame(first)
        point(bubble.minX + bubble.width * 0.35, bubble.maxY - bubble.height * 0.35).tap()
        let browser = element("link.browser")
        let opened = eventually(timeout: 15) { browser.exists || self.app.webViews.firstMatch.exists || self.app.buttons["Done"].exists }
        Thread.sleep(forTimeInterval: 1.5)
        shot("links", "05-browser")
        XCTAssertTrue(opened, "a tapped link opens the in-app browser")
    }

    /// `message` lies whole above the chat's composer.
    private func aboveComposer(_ message: XCUIElement, _ when: String, file: StaticString = #filePath, line: UInt = #line) {
        let frame = settledFrame(message)
        let top = composerTop()
        if frame.maxY > top + 1 { shot("failed", "under-composer") }
        XCTAssertLessThanOrEqual(frame.maxY, top + 1, "the newest message is above the composer \(when)", file: file, line: line)
    }

    /// Touch and hold and swipe, as Maintainer asked for them (2026-12-08:
    /// "you can't swipe to reply", "You can't touch-hold a chat to delete,
    /// add to pin etc."): a message pulled sideways starts a reply; held,
    /// its menu pins it into the chat's bar, opens its thread (a reply
    /// written there counts under it), starts selecting; one's own
    /// message held offers Edit; a chat held in the list offers Pin, Mute
    /// and Read.
    // Known problem (iPad, run 49134322062, light xxxl only): "pinned.Ada
    // did not appear" once; the other seven runs passed. docs/todo.md.
    func testHoldAndSwipe() throws {
        openAda()
        lowerKeyboard()
        // One's own newest message (a8, always on the screen), pulled
        // towards the middle (left, for one's own): a reply.
        let a8 = element("message.a8")
        XCTAssertTrue(a8.waitForExistence(timeout: 10), "message.a8 did not appear")
        let start = inView(a8)
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: -140, dy: 0)))
        wait("composer.reply.cancel")
        shot("hold", "01-swiped-reply")
        press("composer.reply.cancel")
        lowerKeyboard()

        // Held: the whole menu, then Pin and the chat's pinned bar.
        inView(element("message.a8")).press(forDuration: 1.2)
        // The menu's first actions; at the largest text sizes the rest
        // are further down its scrolling list (found where they are used).
        for name in ["Reply", "Reply in thread"] {
            XCTAssertTrue(app.buttons[name].firstMatch.waitForExistence(timeout: 5), "\(name) is not in the menu")
        }
        shot("hold", "02-menu")
        menuButton("Pin").tap()
        wait("chat.pinned")
        shot("hold", "03-pinned")

        // Reply in thread: the thread over the chat, a reply, its count.
        inView(element("message.a8")).press(forDuration: 1.2)
        app.buttons["Reply in thread"].firstMatch.tap()
        wait("thread.field")
        press("thread.field")
        element("thread.field").typeText("About six")
        press("thread.send")
        let reply = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", "About six")).firstMatch
        XCTAssertTrue(reply.waitForExistence(timeout: 5), "the reply is in the thread")
        shot("hold", "04-thread")
        press("thread.done")
        wait("thread.a8")
        shot("hold", "05-thread-count")

        // Select: chosen, counted, cancelled.
        lowerKeyboard()
        inView(element("message.a8")).press(forDuration: 1.2)
        menuButton("Select").tap()
        wait("selection.count")
        shot("hold", "06-selecting")
        for action in ["Copy", "Forward", "Delete"] {
            let button = try element("selection." + action.lowercased()).snapshot()
            XCTAssertEqual(button.label, action)
            XCTAssertGreaterThanOrEqual(min(button.frame.width, button.frame.height), 44, "\(action) has a full touch target")
        }
        press("selection.cancel")
        XCTAssertTrue(element("selection.count").waitForNonExistence(timeout: 5), "Cancel ends selecting")

        // Edit puts the message's words in the field.
        inView(element("message.a8")).press(forDuration: 1.2)
        menuButton("Edit").tap()
        wait("composer.edit.cancel")
        shot("hold", "07-editing")
        press("composer.edit.cancel")

        // Delete asks once; deleted for everyone, the message is gone and
        // leaves no line.
        lowerKeyboard()
        inView(element("message.a8")).press(forDuration: 1.2)
        menuButton("Delete").tap()
        let everyone = app.buttons["Delete for everyone"].firstMatch
        XCTAssertTrue(everyone.waitForExistence(timeout: 5), "Delete did not ask")
        XCTAssertTrue(app.buttons["Delete for me"].firstMatch.exists, "Delete for me is not offered")
        shot("hold", "09-delete-asks")
        everyone.tap()
        XCTAssertTrue(element("message.a8").waitForNonExistence(timeout: 5), "the deleted message is still there")
        shot("hold", "10-deleted")

        // A chat held in the list.
        lowerKeyboard()
        app.navigationBars.buttons.element(boundBy: 0).tap()
        let grace = element("chat.Grace Bello")
        XCTAssertTrue(grace.waitForExistence(timeout: 10), "the list did not come back")
        grace.press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Pin"].firstMatch.waitForExistence(timeout: 5), "Pin is not in the chat's menu")
        XCTAssertTrue(app.buttons["Mute"].firstMatch.exists, "Mute is not in the chat's menu")
        shot("hold", "08-chat-menu")
        app.buttons["Pin"].firstMatch.tap()
        wait("pinned.Grace")

        // Deleted from the list, once confirmed.
        element("pinned.Grace").press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Delete"].firstMatch.waitForExistence(timeout: 5), "Delete is not in the chat's menu")
        app.buttons["Delete"].firstMatch.tap()
        let forMe = app.buttons["Delete for me"].firstMatch
        XCTAssertTrue(forMe.waitForExistence(timeout: 5), "deleting a chat did not ask")
        shot("hold", "11-chat-delete-asks")
        XCTAssertTrue(labelled("Delete Grace Bello?").exists, "the chat asked about is not the one held")
        XCTAssertFalse(app.buttons["Delete for everyone"].firstMatch.exists, "a direct chat is offered for everyone")
        forMe.tap()
        XCTAssertTrue(element("pinned.Grace").waitForNonExistence(timeout: 5), "the deleted chat is still listed")
    }

    /// A chat's details (Mute, the members, the media) and Find in chat.
    func testDetailsAndFind() throws {
        openAda()
        lowerKeyboard()
        // Use the toolbar button's own hit point once it is ready.
        // One tap should both open Find and give its field the keyboard.
        let find = app.buttons["chat.find"].firstMatch
        XCTAssertTrue(eventually(timeout: 10) { find.exists && find.isHittable }, "Find is tappable")
        find.tap()
        wait("find.field")
        let field = element("find.field")
        XCTAssertTrue(eventually(timeout: 5) { hasKeyboardFocus(field) }, "Find has keyboard focus")
        field.typeText("cool box")
        wait("find.found.a7")
        shot("details", "01-find")
        checkEmptyComposer()
        XCTAssertLessThanOrEqual(element("find.found.a7").frame.maxY, composerTop() + 1, "The match is above the composer")
        press("find.done")
        XCTAssertTrue(element("find.field").waitForNonExistence(timeout: 5), "Done closes Find")
        press("chat.title")
        let mute = wait("details.mute")
        XCTAssertEqual(mute.value as? String, "0", "Ada starts unmuted")
        shot("details", "02-details")
        // SwiftUI can expose the whole row as the switch. Touch its
        // trailing control once and check that the setting survives Done.
        mute.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 0.5))
            .withOffset(CGVector(dx: -24, dy: 0)).tap()
        XCTAssertTrue(eventually(timeout: 5) { mute.value as? String == "1" }, "Mute switched on")
        shot("details", "02-muted")
        press("details.done")
        XCTAssertTrue(mute.waitForNonExistence(timeout: 5), "Done closes details")
        press("chat.title")
        wait("details.mute")
        XCTAssertEqual(mute.value as? String, "1", "Ada is still muted after reopening details")

        // At the largest text size the picker can exist below the sheet.
        // Bring the photo into view, then switch to the voice recording.
        let picker = wait("details.mediaKind")
        let photo = element("details.media.a3")
        // A row just below the sheet can report a hittable point
        // because XCTest could scroll it into view on the next tap.
        // Show the actual result even when the picker is on the last line.
        func reveal(_ row: XCUIElement) -> Bool {
            let frame = app.frame.insetBy(dx: 0, dy: 8)
            for attempt in 0...4 {
                if row.exists, row.isHittable, frame.contains(row.frame) { return true }
                if attempt < 4 { app.swipeUp() }
            }
            return false
        }
        XCTAssertTrue(reveal(photo), "Ada's sunset photo is visible and reachable")
        shot("details", "03-media")
        let voice = picker.buttons.matching(NSPredicate(format: "label == %@", "Voice messages")).firstMatch
        XCTAssertTrue(voice.exists && voice.isHittable, "Voice messages is reachable")
        voice.tap()
        let recording = wait("details.media.a5")
        XCTAssertTrue(voice.isSelected && reveal(recording), "Ada's voice note is visible and reachable")
        XCTAssertFalse(photo.exists, "Voice messages replaces Photos and videos")
        shot("details", "04-voice")
        press("details.done")
    }

    /// Send later: Send held, a time from its menu, the chat's scheduled
    /// messages from its details, one changed and then sent at once.
    func testSendLater() throws {
        openAda()
        press("composer.field")
        element("composer.field").typeText("Happy birthday!")
        element("composer.send").press(forDuration: 1.2)
        let preset = app.buttons["later.preset"].firstMatch
        XCTAssertTrue(preset.waitForExistence(timeout: 5), "Send later's times")
        shot("later", "01-menu")
        preset.tap()
        wait("later.scheduled")
        shot("later", "02-scheduled")
        press("chat.title")
        wait("details.scheduled")
        press("details.scheduled")
        wait("later.item")
        shot("later", "03-list")
        press("later.item")
        wait("later.text")
        // The words cleared from their end (Select All's menu is not
        // offered at every text size), then new ones typed.
        let text = element("later.text")
        text.coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.95)).tap()
        text.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 30))
        text.typeText("Happy birthday, Ada!")
        shot("later", "04-edit")
        press("later.save")
        XCTAssertTrue(app.staticTexts["Happy birthday, Ada!"].waitForExistence(timeout: 5), "the words changed")
        press("later.item")
        press("later.now")
        XCTAssertTrue(app.staticTexts["No scheduled messages"].waitForExistence(timeout: 5), "sent, gone from the list")
    }

    /// A context menu's action, scrolled to when the menu is longer than
    /// the screen (the largest text sizes).
    private func menuButton(_ name: String) -> XCUIElement {
        let b = app.buttons[name].firstMatch
        if b.exists && b.isHittable { return b }
        // The menu's own list: the one holding its first actions (the
        // chat's column and the chats' list are collection views too).
        let firsts = NSPredicate(format: "label IN %@", ["Open link", "Copy link", "Share link", "Reply", "Reply in thread", "Copy"])
        let menu = app.collectionViews.matching(NSPredicate(format: "identifier != 'chat.column'")).containing(firsts).firstMatch
        let list = menu.exists ? menu : app.scrollViews.containing(firsts).firstMatch
        for _ in 0..<8 {
            if b.exists && b.isHittable { return b }
            list.swipeUp(velocity: .slow)
        }
        XCTAssertTrue(b.waitForExistence(timeout: 5) && b.isHittable, "\(name) is not reachable in the menu")
        return b
    }

    /// A reply begun from the long press's menu and cancelled, three
    /// times, the keyboard raised in between where it does not rise by
    /// itself: the quote comes and goes and the app keeps answering. At
    /// the largest text size the chat froze here, its main thread busy for
    /// good placing the messages again and again (Expo d15e1d79, 8e6fc7d3;
    /// testChat in e65cd1fc and 99f0ae8e).
    func testReplyAndCancel() throws {
        openAda()
        for round in 1...3 {
            let message = element("message.a4")
            // Once the row exists, inView already scrolls it clear of
            // the keyboard and composer before the press. Avoid another
            // search through the history on each return to this message.
            if !message.exists { reveal(message, down: true) }
            inView(message).press(forDuration: 1.2)
            menuButton("Reply").tap()
            wait("composer.reply.cancel")
            // A second tap in a focused text view opens Paste over the
            // quote. The keyboard can still be moving when focus arrives.
            let field = element("composer.field")
            if !hasKeyboardFocus(field) && !keyboardShown() { finger(field) }
            XCTAssertTrue(eventually(timeout: 5) { hasKeyboardFocus(field) || keyboardShown() }, "the reply can be typed")
            shot("reply", "0\(round)-quote")
            let cancel = element("composer.reply.cancel")
            finger(cancel)
            XCTAssertTrue(cancel.waitForNonExistence(timeout: 10), "the quote goes (round \(round))")
            lowerKeyboard()
        }
    }

    /// A video call from the chat's top: the other side, the self view,
    /// mute on; then ended.
    func testCall() throws {
        openAda()
        tap("chat.video")
        wait("call.end")
        wait("call.effects")
        tap("call.mute")
        Thread.sleep(forTimeInterval: 1.2)
        shot("call", "01-video")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "the call screen closes")
    }

    /// Share screen in a sample call: said while it is on, with Stop
    /// sharing, and the call goes on after it. A simulator has no broadcast,
    /// so the system's sheet and the screen itself are tried on a phone.
    func testShareScreen() throws {
        openAda()
        tap("chat.call")
        wait("call.share")
        for id in ["call.mute", "call.speaker", "call.video", "call.share", "call.end"] {
            XCTAssertTrue(element(id).isHittable, "\(id) fits")
        }
        tap("call.share")
        wait("call.sharing")
        Thread.sleep(forTimeInterval: 0.8)
        shot("call", "07-sharing")
        tap("call.stopSharing")
        XCTAssertTrue(element("call.sharing").waitForNonExistence(timeout: 5), "no longer shared")
        XCTAssertTrue(element("call.end").isHittable, "the call goes on")
        tap("call.end")
    }

    /// The composer's picker: the sticker button opens the sheet (packs,
    /// a moving sticker, the search by a word), a sticker sent; GIFs, one
    /// sent and drawn large with its GIF mark; xkcd by number, one sent;
    /// `/xkcd` typed opens the comics.
    func testPicker() throws {
        openAda()
        press("composer.stickers")
        wait("picker.sheet")
        wait("picker.sticker.t302")
        Thread.sleep(forTimeInterval: 0.8)
        shot("picker", "01-stickers")
        type("picker.search", "heart")
        wait("picker.found")
        shot("picker", "02-search")
        tap("picker.sticker.t303")
        XCTAssertTrue(element("picker.sheet").waitForNonExistence(timeout: 10), "a sticker sent closes the sheet")
        Thread.sleep(forTimeInterval: 1)
        shot("picker", "03-sticker-sent")
        press("composer.stickers")
        wait("picker.sheet")
        app.buttons["GIFs"].firstMatch.tap()
        wait("picker.gif.sample-ball")
        Thread.sleep(forTimeInterval: 0.8)
        shot("picker", "04-gifs")
        tap("picker.gif.sample-ball")
        XCTAssertTrue(element("picker.sheet").waitForNonExistence(timeout: 10), "a GIF sent closes the sheet")
        Thread.sleep(forTimeInterval: 1.2)
        shot("picker", "05-gif-sent")
        compose("/xkcd 2")
        press("composer.send")
        wait("picker.comic.2")
        shot("picker", "06-xkcd")
        tap("picker.comic.2")
        XCTAssertTrue(element("picker.sheet").waitForNonExistence(timeout: 10), "a comic sent closes the sheet")
    }

    /// Format in the edit menu over selected words puts Markdown round
    /// them; a link typed gets its preview over the field, sent as a card.
    func testFormatAndPreview() throws {
        openAda()
        compose("hello")
        let field = element("composer.field")
        // On the word itself (the field's middle is empty space past it,
        // where a double tap selects nothing and Format is not offered).
        field.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.5)).withOffset(CGVector(dx: 24, dy: 0)).doubleTap()
        let format = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Format'")).firstMatch
        // The menu's later pages: Format comes after the system's items.
        for _ in 0..<4 {
            if format.waitForExistence(timeout: 2) { break }
            let more = app.descendants(matching: .any).matching(NSPredicate(format: "label IN {'Forward', 'Show more items', 'More'}")).firstMatch
            guard more.exists else { break }
            more.tap()
        }
        if !format.exists { shot("failed", "format") }
        XCTAssertTrue(format.waitForExistence(timeout: 5), "Format in the edit menu")
        shot("format", "01-menu")
        format.tap()
        let bold = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Bold'")).firstMatch
        XCTAssertTrue(bold.waitForExistence(timeout: 5), "Bold under Format")
        bold.tap()
        XCTAssertEqual(field.value as? String, "**hello**")
        shot("format", "02-bold")
        field.typeText(" https://en.wikipedia.org/wiki/Kinder_Scout")
        wait("composer.preview.close")
        shot("format", "03-preview")
        press("composer.send")
        let card = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'linkcard.local'")).firstMatch
        XCTAssertTrue(card.waitForExistence(timeout: 10), "the card sent with the words")
        lowerKeyboard()
        Thread.sleep(forTimeInterval: 1)
        shot("format", "04-card")
    }

    /// A voice note held and slid up locks: the locked panel with its
    /// clock and Discard, pause and Send; Discard throws it away. A voice
    /// note's Transcribe shows its words under the bubble (the samples'
    /// recogniser), and the setting is in Settings.
    func testVoiceLockAndTranscribe() throws {
        openAda()
        let mic = element("composer.mic")
        XCTAssertTrue(mic.waitForExistence(timeout: 10))
        let start = mic.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        start.press(forDuration: 0.8, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -160)), withVelocity: .slow, thenHoldForDuration: 0.6)
        wait("composer.locked")
        Thread.sleep(forTimeInterval: 1)
        shot("voice", "01-locked")
        tap("composer.pause")
        tap("composer.discard")
        XCTAssertTrue(element("composer.locked").waitForNonExistence(timeout: 5), "Discard closes the panel")
        let transcribe = element("voice.transcribe")
        reveal(transcribe, down: true)
        XCTAssertTrue(transcribe.waitForExistence(timeout: 10), "Transcribe on the voice note")
        inView(transcribe).tap()
        let words = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'transcript.'")).firstMatch
        XCTAssertTrue(words.waitForExistence(timeout: 10), "the words under the bubble")
        shot("voice", "02-transcript")
    }

    /// The iPhone Duo's simulator really opened or closed (HN_FOLD: the
    /// folder ci/apple/duo-fold.sh watches); elsewhere the app told to take
    /// its other width (TestTurn).
    private func turn() {
        if let dir = env["HN_FOLD"] {
            let ask = URL(fileURLWithPath: dir).appendingPathComponent("fold")
            XCTAssertNoThrow(try Data().write(to: ask))
            for _ in 0..<480 where FileManager.default.fileExists(atPath: ask.path) { Thread.sleep(forTimeInterval: 0.25) }
            XCTAssertFalse(FileManager.default.fileExists(atPath: ask.path), "the phone was not opened or closed")
        } else {
            notify_post("com.danvics.hearth.test.turn")
        }
        Thread.sleep(forTimeInterval: 2.5)
    }

    /// A picture of both of the iPhone Duo's screens (duo-fold.sh's look).
    private func look(_ name: String) {
        guard let dir = env["HN_FOLD"] else { return }
        Thread.sleep(forTimeInterval: 1.5)
        let ask = URL(fileURLWithPath: dir).appendingPathComponent("look")
        XCTAssertNoThrow(try Data(name.utf8).write(to: ask, options: .atomic))
        for _ in 0..<240 where FileManager.default.fileExists(atPath: ask.path) { Thread.sleep(forTimeInterval: 0.25) }
        XCTAssertFalse(FileManager.default.fileExists(atPath: ask.path), "no picture was taken")
    }

    /// Something only Device Hub's own buttons do to the open iPhone Duo
    /// (duo-fold.sh's do): turned a quarter, or an app beside Settings.
    private func hub(_ what: String) {
        guard let dir = env["HN_FOLD"] else { return }
        let ask = URL(fileURLWithPath: dir).appendingPathComponent("do")
        // Left by a test before this one.
        try? FileManager.default.removeItem(atPath: ask.path + "-failed")
        XCTAssertNoThrow(try Data((what + "\n").utf8).write(to: ask, options: .atomic))
        for _ in 0..<2400 where FileManager.default.fileExists(atPath: ask.path) { Thread.sleep(forTimeInterval: 0.25) }
        XCTAssertFalse(FileManager.default.fileExists(atPath: ask.path), "not done in time: \(what)")
        XCTAssertFalse(FileManager.default.fileExists(atPath: ask.path + "-failed"), "Device Hub refused: \(what)")
        Thread.sleep(forTimeInterval: 2)
    }

    /// Talk beside another app on the open iPhone Duo: the chat with its
    /// half-written message, typed on (pictured). Before testDuoUpright, on
    /// a phone not turned yet: after a turn Device Hub's touches miss the
    /// Home Screen's icons.
    func testDuoBeside() throws {
        try XCTSkipUnless(env["HN_FOLD"] != nil)
        hub("closed")
        executionTimeAllowance = 1200
        openAda(turns: true)
        turn()
        compose("Half a message")
        // By Device Hub, as Hearth's: the test is told the closed screen's
        // size here, and its own touches miss the icon and the page's dots
        // (runs 52745789092, 52884643671).
        hub("split Hearth Talk")
        look("split-1-chat")
        XCTAssertTrue(element("composer.field").waitForExistence(timeout: 10), "the chat went")
        XCTAssertEqual(element("composer.field").value as? String, "Half a message")
        element("composer.field").tap()
        look("split-2-typing")
    }

    /// The App Store's pictures on the iPhone Duo, its closed screen, then
    /// its open one (HN_STORE=1, .github/workflows/store-shots.yml): the
    /// chats, a chat, and the chat's details.
    func testStoreShots() throws {
        try XCTSkipUnless(env["HN_STORE"] == "1" && env["HN_FOLD"] != nil)
        executionTimeAllowance = 1200
        hub("closed")
        for open in [false, true] {
            if open { turn() }
            let screen = open ? "store-open-" : "store-"
            launch(reset: true, turns: true)
            wait("signin.login")
            type("signin.login", "demo")
            type("signin.password", "demo")
            tap("signin.submit")
            wait("pinned.Ada")
            Thread.sleep(forTimeInterval: 2)
            look(screen + "01-chats")
            tap("pinned.Ada")
            wait("composer.field")
            Thread.sleep(forTimeInterval: 2)
            look(screen + "02-chat")
            tap("chat.title")
            wait("details.mute")
            look(screen + "03-details")
        }
    }

    /// The open iPhone Duo held upright: a chat with its field in reach
    /// (and pictured).
    func testDuoUpright() throws {
        try XCTSkipUnless(env["HN_FOLD"] != nil)
        // Device Hub takes its time over each turn.
        executionTimeAllowance = 1200
        // The test before this one may leave it open.
        hub("closed")
        openAda(turns: true)
        turn()
        // Wider than high as an upright phone is held, the inner screen is
        // upright with the phone on its side.
        hub("right")
        look("upright-1-chat")
        XCTAssertGreaterThan(app.frame.height, app.frame.width, "Talk did not turn with the phone")
        XCTAssertTrue(element("composer.field").isHittable)
        compose("Half a message")
        look("upright-2-typing")
        hub("left")
        look("sideways-chat")
        XCTAssertEqual(element("composer.field").value as? String, "Half a message")
    }

    /// Opened and closed (TestTurn), a chat goes on: the message half
    /// written with its keyboard, a voice note being recorded, a sheet over
    /// it, and how far it is scrolled. On iPad: an iPhone's simulator has
    /// no room for the wide frame, the iPhone Duo's has.
    func testTurnKeepsTheChat() throws {
        try XCTSkipUnless(device == "ipad" || env["HN_FOLD"] != nil)
        hub("closed")
        executionTimeAllowance = 1200
        openAda(turns: true)
        // How far apart the newest two messages stand: the same in both.
        func apart() -> CGFloat {
            let lines = chatLines().suffix(2).map(\.frame.maxY)
            return lines.count == 2 ? lines[1] - lines[0] : .nan
        }
        let before = apart()
        compose("Half a ")
        turn()
        // At the largest text a message has two lines in the one frame and
        // one in the other (the iPad's narrow frame is the wider one).
        if env["HN_TEXT"] != "xxxl" { XCTAssertEqual(apart(), before, accuracy: 4, "the messages' heights changed") }
        shot("turn", "01-narrow")
        XCTAssertTrue(eventually(timeout: 5) { hasKeyboardFocus(element("composer.field")) }, "the keyboard went")
        app.typeText("message")
        turn()
        XCTAssertEqual(element("composer.field").value as? String, "Half a message")
        XCTAssertTrue(eventually(timeout: 5) { hasKeyboardFocus(element("composer.field")) }, "the keyboard went on the way back")
        element("composer.field").typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 14))
        lowerKeyboard()

        finger(element("chat.title"))
        wait("details.mute")
        shot("turn", "03-details")
        turn()
        XCTAssertTrue(element("details.mute").exists, "the sheet went")
        shot("turn", "04-details-narrow")
    }

    /// A voice note being recorded goes on, its chat open, however often the
    /// phone is opened and closed (once in a few times it fell back to the
    /// list, the recording gone).
    func testTurnsKeepTheRecording() throws {
        try XCTSkipUnless(device == "ipad" || env["HN_FOLD"] != nil)
        hub("closed")
        executionTimeAllowance = 1200
        openAda(turns: true)
        let mic = element("composer.mic")
        XCTAssertTrue(mic.waitForExistence(timeout: 10))
        let start = mic.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        start.press(forDuration: 0.8, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -160)), withVelocity: .slow, thenHoldForDuration: 0.6)
        wait("composer.locked")
        for n in 1...4 {
            turn()
            wait("composer.locked")
            if n == 1 { shot("turn", "02-voice") }
        }
        tap("composer.discard")
        XCTAssertTrue(element("composer.locked").waitForNonExistence(timeout: 5))
    }

    /// Voice notes back to back play one after another (Grace's two): the
    /// first played, the second follows by itself; each loses its unplayed
    /// dot as it starts.
    func testVoiceRun() throws {
        launch(reset: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("chat.Grace Bello")
        wait("voice.unplayed.c9a")
        XCTAssertTrue(element("voice.unplayed.c9").exists, "both unplayed")
        shot("voice", "03-run-unplayed")
        let first = element("message.c9a").buttons["voice.play"]
        XCTAssertTrue(first.waitForExistence(timeout: 10))
        first.tap()
        XCTAssertTrue(element("voice.unplayed.c9a").waitForNonExistence(timeout: 5), "the first marked played")
        XCTAssertTrue(element("voice.unplayed.c9").waitForNonExistence(timeout: 15), "the second played on by itself")
        shot("voice", "04-run-played")
    }

    /// The chat's lines never draw over one another (a call over three
    /// voice notes, a day's pill over their foot, two calls on each other,
    /// as Talk 13 drew Maintainer's chat): Tunde's chat holds a call, three
    /// voice notes back to back (the last with no words heard), a day's
    /// pill and two calls. Two notes are transcribed while shown, so their
    /// words come after their lines were measured; the lines' frames stay
    /// apart, and at the chat's foot the newest stands clear of the
    /// composer.
    func testLinesNeverOverlap() throws {
        launch(reset: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("pinned.Ada")
        let row = element("chat.Tunde Bakare")
        reveal(row, in: app)
        row.tap()
        wait("composer.field")
        assertLinesApart()
        shot("lines", "01-opened")
        reveal(element("message.t4"), down: true)
        XCTAssertTrue(element("transcript.t4").exists, "no words heard, kept from before")
        assertLinesApart()
        for key in ["t3", "t2"] {
            let note = element("message.\(key)")
            reveal(note, down: true)
            let transcribe = note.buttons["voice.transcribe"]
            XCTAssertTrue(transcribe.waitForExistence(timeout: 10), "Transcribe on \(key)")
            inView(transcribe).tap()
            wait("transcript.\(key)")
            _ = settledFrame(note)
            assertLinesApart()
        }
        // Each note's words stand inside its own bubble, and no words heard
        // is the last note's alone.
        for key in ["t2", "t3"] {
            let words = element("transcript.\(key)")
            reveal(words, down: true)
            XCTAssertTrue(element("message.\(key)").frame.contains(words.frame), "\(key)'s words are in its own bubble")
            XCTAssertFalse(words.label.contains("No words heard"), "\(key) has words")
        }
        reveal(element("transcript.t4"), down: false)
        XCTAssertTrue(element("message.t4").frame.contains(element("transcript.t4").frame), "t4's line is in its own bubble")
        XCTAssertEqual(element("transcript.t4").label, "No words heard")
        reveal(element("message.t1"), down: true)
        assertLinesApart()
        shot("lines", "02-words")
        // Back to the foot: the newest line above the composer.
        let column = app.collectionViews["chat.column"]
        for _ in 0..<4 { column.swipeUp() }
        let newest = element("message.c25")
        let foot = settledFrame(newest)
        assertLinesApart()
        shot("lines", "03-foot")
        XCTAssertLessThanOrEqual(foot.maxY, composerTop(), "the newest line stands above the composer")
    }

    /// The chat's lines on the screen (its messages and days' pills) stand
    /// apart: no two frames share more than half a point (rounding). The
    /// frames are read once they hold still (the same in two snapshots in
    /// a row): a line spilling over its neighbours stays, while a column
    /// still settling after a scroll or its first layout reads lines in
    /// passing places.
    private func assertLinesApart(file: StaticString = #filePath, line: UInt = #line) {
        var lines: [(id: String, frame: CGRect)] = []
        var previous: [String] = []
        _ = eventually(timeout: 5) {
            lines = chatLines()
            let read = lines.map { "\($0.id) \($0.frame)" }
            defer { previous = read }
            return read == previous
        }
        XCTAssertFalse(lines.isEmpty, "the chat's lines are on the screen", file: file, line: line)
        // Every line's frame in the log, for a failure's story.
        print("lines:", lines.map { "\($0.id) y \(Int($0.frame.minY))-\(Int($0.frame.maxY))" }.joined(separator: ", "))
        for (i, a) in lines.enumerated() {
            for b in lines[(i + 1)...] {
                let shared = a.frame.intersection(b.frame)
                if !shared.isNull && shared.height > 0.5 && shared.width > 0.5 {
                    shot("failed", "overlap")
                    // The two in the clear band, to be seen (they may have
                    // been under the bars).
                    _ = inView(element(a.id))
                    shot("failed", "overlap-shown")
                    XCTFail("\(a.id) \(a.frame) and \(b.id) \(b.frame) overlap", file: file, line: line)
                }
            }
        }
    }

    /// The chat's messages and days' pills in one snapshot of the app.
    private func chatLines() -> [(id: String, frame: CGRect)] {
        guard let root = try? app.snapshot() else { return [] }
        var lines: [(id: String, frame: CGRect)] = []
        func walk(_ s: any XCUIElementSnapshot) {
            if s.identifier.hasPrefix("message.") || s.identifier == "day" {
                lines.append((s.identifier, s.frame))
            } else {
                s.children.forEach(walk)
            }
        }
        walk(root)
        return lines
    }

    /// A call started here rings until the other side answers: Calling,
    /// the ringback playing; once answered, the clock and no tone.
    func testRingback() throws {
        launch(reset: true, manualAnswer: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("pinned.Ada")
        wait("composer.field")
        tap("chat.call")
        wait("call.end")
        let ring = element("test.ringback")
        XCTAssertTrue(ring.waitForExistence(timeout: 10))
        XCTAssertTrue(eventually(timeout: 4) { ring.label == "playing" }, "the ringback while it rings: \(ring.label)")
        shot("call", "05-calling")
        // The helper stands in the call screen's corner: a screen grown
        // wider than the phone had it, and half of End, past the edge.
        for id in ["call.mute", "call.end", "test.ringback"] {
            XCTAssertTrue(app.frame.insetBy(dx: -1, dy: -1).contains(element(id).frame), "\(id) is on the screen: \(element(id).frame)")
        }
        // The peer used to answer after five seconds, sometimes before
        // the simulator had queried the caller's first frame.
        finger(ring)
        XCTAssertTrue(eventually(timeout: 15) {
            ring.label == "stopped" && (ring.value as? String) == "answered"
        }, "the peer has joined, the clock is running and the ringback has stopped")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "the call screen closes")
    }

    /// A group's call: the others in a grid of pages of four, whoever
    /// speaks on the first page (the sample's fifth person, who speaks,
    /// takes the place of one who has not), the rest a swipe away.
    func testGroupCallGrid() throws {
        launch(reset: true)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("pinned.Family")
        wait("composer.field")
        tap("chat.video")
        wait("call.grid")
        wait("call.tile.s5")
        XCTAssertTrue(element("call.tile.s5").isHittable, "the one speaking is on the first page")
        shot("call", "03-group-grid")
        element("call.grid").swipeLeft()
        XCTAssertTrue(element("call.tile.s2").waitForExistence(timeout: 5) && element("call.tile.s2").isHittable,
                      "the one whose place they took is on the second page")
        shot("call", "04-group-grid-page-two")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "the call screen closes")
    }

    /// A group call the host split into breakout rooms on the web: the app
    /// moves into the room Hearth places it in (Room 2, with the time
    /// left), shows the host's broadcast and the room's whiteboard as the
    /// web drew it (a box, a stroke, a word), which takes the screen as it
    /// comes, and goes back to the call. The sample call's media hands over the web's packets.
    func testBreakoutAndBoard() throws {
        launch(reset: true, breakout: 2)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("pinned.Family")
        wait("composer.field")
        tap("chat.call")
        let board = element("call.board")
        XCTAssertTrue(board.waitForExistence(timeout: 15), "the room's whiteboard")
        XCTAssertEqual(board.value as? String, "3 shapes")
        XCTAssertTrue(labelled("Five minutes left").waitForExistence(timeout: 10), "the host's broadcast")
        shot("call", "03-breakout-board")
        tap("board.back")
        XCTAssertTrue(board.waitForNonExistence(timeout: 5), "the board goes")
        let room = element("call.room")
        XCTAssertTrue(room.waitForExistence(timeout: 15), "the breakout room's line")
        XCTAssertTrue(room.label.hasPrefix("Room 2"), "the room: \(room.label)")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "the call screen closes")
    }

    /// Drawing on a call's whiteboard: opened from the phone, the other side
    /// draws a circle on it (SampleMedia), the person a line, which the
    /// other side has too, and erases it on both; an arrow and words; two
    /// fingers move the board and draw nothing; Save puts a card in the
    /// chat; back to the call.
    func testDrawOnTheBoard() throws {
        openAda()
        tap("chat.video")
        tap("call.boardToggle")
        let board = wait("call.board")
        func shapes(_ n: Int, _ why: String, line: UInt = #line) {
            let here = NSPredicate(format: "value == %@", n == 1 ? "1 shape" : "\(n) shapes")
            let there = NSPredicate(format: "label == %@", "\(n)")
            let both = [XCTNSPredicateExpectation(predicate: here, object: board),
                        XCTNSPredicateExpectation(predicate: there, object: element("test.otherBoard"))]
            let met = XCTWaiter().wait(for: both, timeout: 10) == .completed
            XCTAssertTrue(met, "\(why): \(String(describing: board.value)), the other side \(element("test.otherBoard").label)", line: line)
        }
        func drag(_ x: CGFloat, _ y: CGFloat, to x2: CGFloat, _ y2: CGFloat) {
            board.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y))
                .press(forDuration: 0.05, thenDragTo: board.coordinate(withNormalizedOffset: CGVector(dx: x2, dy: y2)))
        }
        shapes(1, "the other side's circle")
        XCTAssertFalse(element("call.self").exists, "no video with the board")
        drag(0.2, 0.6, to: 0.8, 0.7)
        shapes(2, "the line")
        shot("board", "01-line")
        tap("board.eraser")
        // From below the other side's circle, across the line.
        drag(0.5, 0.8, to: 0.5, 0.6)
        shapes(1, "the line erased")

        tap("board.shapes")
        app.buttons["Arrow"].firstMatch.tap()
        drag(0.3, 0.6, to: 0.7, 0.5)
        shapes(2, "the arrow")
        tap("board.text")
        board.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.8)).tap()
        let field = app.alerts.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5), "the words' field")
        field.typeText("Ideas")
        app.alerts.buttons["Done"].tap()
        shapes(3, "the words")
        tap("board.pen")
        board.pinch(withScale: 1.5, velocity: 1)
        shapes(3, "two fingers draw nothing")
        shot("board", "02-drawn")

        tap("board.mute")
        XCTAssertTrue(element("board.mute").isSelected, "muted")
        tap("board.save")
        let saved = XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == %@", "Whiteboard saved to the chat"), object: element("board.status"))
        XCTAssertEqual(XCTWaiter().wait(for: [saved], timeout: 10), .completed, "saved")
        tap("board.back")
        XCTAssertTrue(board.waitForNonExistence(timeout: 5), "the board goes")
        wait("call.self")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "the call screen closes")
        XCTAssertTrue(labelled("Whiteboard").waitForExistence(timeout: 10), "its card in the chat")
    }

    /// A call started here never rings here: Hearth tells the call's start
    /// to every member's live stream, the caller's own included (the
    /// stand-in does the same), and CallKit is told of no incoming call.
    // Known problem (run 49483656818, iPhone and iPad once each, then
    // passed on retry; run 49151083141 twice): launch() could not end the
    // previous app ("Failed to terminate com.danvics.hearth.talk"), as in
    // testLinks. XCTest and the simulator, not the app. docs/todo.md.
    func testOwnCallNeverRings() throws {
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        showChat("chat.Ben Okafor")
        tap("chat.Ben Okafor")
        wait("composer.field")
        tap("chat.video")
        // The call's start reaches this device's live stream meanwhile.
        Thread.sleep(forTimeInterval: 5)
        let outcome = element("test.callkit")
        XCTAssertFalse(outcome.exists && outcome.label.hasPrefix("ringing"), "CallKit was told of an incoming call: \(outcome.label)")
        XCTAssertFalse(XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Accept"].exists, "an incoming call screen")
        shot("call", "02-own-call")
        if element("call.end").exists { tap("call.end") }
    }

    /// What a call goes on without, said on its screen with the button that
    /// mends it, and a call that could not connect, which stays with Try
    /// again. Plain words: an error's own text never shows.
    func testCallNotices() throws {
        let words = ["microphone": "Your microphone is not allowed", "camera": "Your camera is not allowed", "sound": "This call has no sound"]
        for (trouble, say) in words.sorted(by: { $0.key < $1.key }) {
            openAda(trouble: trouble)
            tap("chat.call")
            wait("call.trouble")
            XCTAssertEqual(element("call.trouble").label, say)
            XCTAssertTrue(element(trouble == "sound" ? "call.soundRetry" : "call.allow").isHittable, "its button")
            XCTAssertTrue(element("call.end").isHittable, "the call goes on")
            Thread.sleep(forTimeInterval: 0.8)
            shot("call", "06-without-\(trouble)")
        }
        openAda(trouble: "failed")
        tap("chat.call")
        wait("call.retry")
        XCTAssertEqual(element("call.time").label, "The call could not connect")
        XCTAssertTrue(element("call.retry").isHittable)
        shot("call", "07-could-not-connect")
        tap("call.end")
        XCTAssertTrue(element("call.end").waitForNonExistence(timeout: 5), "End closes it")
    }

    /// The microphone is asked for once signed in, before anyone can call,
    /// and a no does not stop a call. The simulator's CallKit ends a call
    /// at once, so its screen is testCallNotices' to look at. Last in the
    /// alphabet: the refusal lasts until the next mode grants it again
    /// (ci/apple/talk-tests.sh).
    func testZMicrophoneIsAskedForAtSignIn() throws {
        XCUIApplication().resetAuthorizationStatus(for: .microphone)
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let question = springboard.alerts.containing(NSPredicate(format: "label CONTAINS[c] 'microphone'")).firstMatch
        XCTAssertTrue(question.waitForExistence(timeout: 30), "the microphone is asked for before a first call")
        question.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Don'")).firstMatch.tap()
        wait("chat.Ben Okafor", timeout: 30)
        tap("chat.Ben Okafor")
        wait("composer.field")
        tap("chat.call")
        // The call's line in the chat: Hearth took the call.
        XCTAssertTrue(labelled("Call").waitForExistence(timeout: 20))
        XCTAssertFalse(labelled("Error Domain").exists)
    }

    /// The core's Talk against the stand-in: the list from Hearth, a chat
    /// opened, a message sent and Ben's answer arriving.
    func testStandinChat() throws {
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        shot("standin", "01-chats")
        tap("chat.Ben Okafor")
        wait("composer.field")
        compose("Hello Ben")
        press("composer.send")
        let answer = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", "Got it: Hello Ben")).firstMatch
        XCTAssertTrue(answer.waitForExistence(timeout: 30), "Ben answers")
        shot("standin", "02-answered")
    }

    /// "typing…" both ways through the core: keys in the composer tell
    /// Hearth, the next message's at once after the last is sent; Ben
    /// writing shows under his name and, back in the list, in his row.
    func testTyping() async throws {
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        tap("chat.Ben Okafor")
        wait("composer.field")
        func typed() async throws -> Int { (try await standin("/standin/talk/typed")["typed"] as? [Any] ?? []).count }
        let before = try await typed()
        // Hearth is told beside the typing: looked for until it is there.
        // No key is pressed meanwhile, so nothing later counts for it.
        func told(over count: Int) async throws -> Int {
            for _ in 0..<40 {
                let now = try await typed()
                if now > count { return now }
                try await Task.sleep(for: .milliseconds(250))
            }
            return try await typed()
        }
        compose("Hello")
        let first = try await told(over: before)
        XCTAssertGreaterThan(first, before, "keys in the field are typing")
        press("composer.send")
        element("composer.field").typeText("And")
        let second = try await told(over: first)
        XCTAssertGreaterThan(second, first, "the next message, begun at once")

        let title = element("chat.title")
        let writing = NSPredicate(format: "label CONTAINS %@", "typing…")
        // Ben answers "Hello" too, which takes his typing away: until then
        // he is asked to write again.
        var shown = false
        for _ in 0..<5 where !shown {
            _ = try await standin("/standin/talk/typing", body: ["room": 1])
            shown = await XCTWaiter().fulfillment(of: [expectation(for: writing, evaluatedWith: title)], timeout: 3) == .completed
        }
        XCTAssertTrue(shown, "under the name")
        shot("typing", "01-header")
        let gone = expectation(for: NSCompoundPredicate(notPredicateWithSubpredicate: writing), evaluatedWith: title)
        // Five seconds in the app; the wait looks only every seven or so on
        // a slow simulator (run 51127720084: gone, and not looked at again).
        let ended = await XCTWaiter().fulfillment(of: [gone], timeout: 20)
        XCTAssertEqual(ended, .completed, "it goes by itself")
        if device != "ipad" { app.navigationBars.buttons.firstMatch.tap() }
        wait("chat.Ben Okafor")
        _ = try await standin("/standin/talk/typing", body: ["room": 1])
        let row = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS %@", "Ben Okafor", "typing…")).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 4), "in the list")
        shot("typing", "02-list")
    }

    /// What Hearth's web sends into a Standard chat, from the stand-in:
    /// links with their cards, one card that cannot be read (its words
    /// stay), BMP, HEIC and AVIF drawn as pictures, and an SVG drawing, a
    /// page and a picture that is none as files by their names. A tap on
    /// the drawing opens it as text.
    func testFromTheWeb() async throws {
        _ = try await standin("/standin/talk/from-web")
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        // The newest chat, so the first: at the largest text the others
        // stand below the screen's edge.
        wait("chat.From the web", timeout: 30)
        element("chat.From the web").tap()
        wait("composer.field", timeout: 20)
        XCTAssertTrue(labelled("broken.png").waitForExistence(timeout: 30), "a picture that is none is a file")
        try await Task.sleep(for: .seconds(1))
        shot("web", "01-newest")
        let gap = element("composer.field").frame.minY - labelled("broken.png").frame.maxY
        XCTAssertLessThan(gap, 80, "the row is as high as the name it shows, not as the picture it was")
        reveal(labelled("page.html"), down: true)
        shot("web", "02-files")
        reveal(labelled("Trains to Edale"), down: true)
        shot("web", "03-card-without-picture")
        reveal(labelled("Kinder Scout"), down: true)
        try await Task.sleep(for: .seconds(1))
        shot("web", "04-cards")
        let drawing = labelled("drawing.svg")
        reveal(drawing, down: false)
        drawing.tap()
        // The system's viewer is slow to draw on a simulator.
        try await Task.sleep(for: .seconds(3))
        shot("web", "05-drawing-opened")
        try await Task.sleep(for: .seconds(15))
        shot("web", "06-drawing-opened-later")
        XCTAssertFalse(element("media.viewer").exists, "not shown as a picture")
    }

    /// A Standard group made from New chat (the kind picked for a group
    /// is Standard), marked in its header and in the list; the Copilot
    /// answering "@Copilot" as the server, under its name with the bot mark;
    /// what only the server writes (a webhook's line, a guest's, a poll, a
    /// refusal), and a vote on the poll. Through the core, on the stand-in.
    func testStandardRoom() async throws {
        launch(reset: true, samples: false)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        tap("chats.new")
        tap("chat.newGroup")
        wait("group.name")
        type("group.name", "Team")
        let search = app.searchFields.firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 10), "the people search")
        search.tap()
        search.typeText("gra")
        tap("pick.grace")
        let standard = element("chat.kind").buttons.matching(NSPredicate(format: "label CONTAINS 'Standard'")).firstMatch
        XCTAssertTrue(standard.isSelected, "a group is Standard unless Encrypted is picked")
        shot("standard", "01-new-group")
        tap("group.create")
        wait("composer.field", timeout: 20)
        let title = element("chat.title")
        XCTAssertTrue(title.waitForExistence(timeout: 10))
        XCTAssertTrue(title.label.contains("Standard"), "the header's mark: \(title.label)")
        shot("standard", "02-chat")

        // The composer by a finger's tap, as the other chats' tests (on an
        // iPad beside the list XCUIElement.tap() leaves it without focus).
        press("composer.field")
        element("composer.field").typeText("@Copilot when does the train leave?")
        tap("composer.send")
        let answer = labelled("The train leaves at 9:40.")
        XCTAssertTrue(answer.waitForExistence(timeout: 30), "the Copilot answers")
        let writer = app.descendants(matching: .any)
            .matching(NSPredicate(format: "identifier BEGINSWITH 'writer.' AND label CONTAINS 'Bot' AND label CONTAINS 'Copilot'"))
            .firstMatch
        XCTAssertTrue(writer.waitForExistence(timeout: 10), "the answer under the Copilot's name with the bot mark")
        app.swipeDown()
        try await Task.sleep(for: .milliseconds(600))
        shot("standard", "03-copilot")

        // Back to the foot, which the column then keeps: the lines to come
        // are made only once they are on screen.
        for _ in 0..<3 { app.swipeUp() }
        _ = try await standin("/standin/talk/bots", body: ["name": "Team"])
        XCTAssertTrue(labelled("Copilot is not available right now.").waitForExistence(timeout: 30), "the server's lines")
        // At the largest text the guest's line may be below the fold.
        reveal(labelled("Hello from the front desk"), down: true)
        tap("poll.option.1")
        XCTAssertTrue(labelled("Salad, 1").waitForExistence(timeout: 20), "the vote counted")
        try await Task.sleep(for: .milliseconds(600))
        shot("standard", "04-bots")

        // Back to the list (on iPad it is beside the chat): the row's mark.
        let row = element("chat.Team")
        if !(row.exists && row.isHittable) { app.navigationBars.buttons.firstMatch.tap() }
        XCTAssertTrue(row.waitForExistence(timeout: 10))
        XCTAssertTrue(row.label.contains("Standard"), "the list's mark: \(row.label)")
        shot("standard", "05-list")
        // (At the largest text the other chats' rows are below the fold.)
        let ben = element("chat.Ben Okafor")
        reveal(ben, in: app)
        XCTAssertFalse(ben.label.contains("Standard"), "an Encrypted chat has none")

        // Leaving from the chat's details is asked first; Leave then
        // leaves, and the group is gone from the list.
        if !element("composer.field").exists {
            if !(row.exists && row.isHittable) { for _ in 0..<6 where !(row.exists && row.isHittable) { app.swipeDown() } }
            row.tap()
        }
        wait("composer.field", timeout: 20)
        press("chat.title")
        wait("details.mute")
        let leave = element("details.leave")
        for _ in 0..<6 where !(leave.exists && leave.isHittable) { app.swipeUp() }
        XCTAssertTrue(leave.exists, "a group's details offer Leave")
        leave.tap()
        let confirm = element("details.leave.confirm")
        XCTAssertTrue(confirm.waitForExistence(timeout: 10), "Leave asks before it leaves")
        XCTAssertTrue(element("chat.Team").exists || element("details.leave").exists, "nothing is left before the answer")
        shot("standard", "06-leave-asks")
        confirm.tap()
        XCTAssertTrue(element("chat.Team").waitForNonExistence(timeout: 20), "the group left is gone from the list")
    }

    /// Two direct chats with one person (Hearth keeps one Standard and one
    /// Encrypted a pair): New chat with Standard picked, for the person the
    /// Encrypted chat is with, makes a second chat rather than opening the
    /// first; the list marks both (the open lock, and the closed lock the
    /// Encrypted one has only beside its twin), and each row opens its own
    /// chat. Through the core, on the stand-in; reset after (the other
    /// tests start from one chat with Ben).
    func testTwoDirectChatsWithOnePerson() async throws {
        launch(reset: true, samples: false)
        try await seededChatsOnly()
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        XCTAssertFalse(element("chat.Ben Okafor").label.contains("Encrypted"), "a lone Encrypted chat is not marked")
        tap("chats.new")
        wait("chat.kind")
        let standard = element("chat.kind").buttons.matching(NSPredicate(format: "label CONTAINS 'Standard'")).firstMatch
        XCTAssertTrue(standard.waitForExistence(timeout: 10))
        standard.tap()
        let search = app.searchFields.firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 10), "the people search")
        search.tap()
        // (The stand-in's people search names user 4 Grace Hopper; Talk
        // knows the same person as Ben Okafor.)
        search.typeText("gra")
        tap("person.grace")
        wait("composer.field", timeout: 20)
        let title = element("chat.title")
        XCTAssertTrue(title.waitForExistence(timeout: 10))
        XCTAssertTrue(title.label.contains("Standard"), "the new chat is Standard: \(title.label)")
        shot("twins", "01-standard-chat")

        let encrypted = element("chat.Ben Okafor.encrypted")
        let chats = element("chats")
        if device == "iphone" || !chats.exists { app.navigationBars.buttons.firstMatch.tap() }
        XCTAssertTrue(encrypted.waitForExistence(timeout: 20), "the Encrypted chat is told apart")
        XCTAssertTrue(encrypted.label.contains("Encrypted"), "its mark: \(encrypted.label)")
        shot("twins", "02-list")
        // At the largest text the other row is further down. On iPad
        // a swipe at the app's centre moves the conversation beside it.
        func show(_ row: XCUIElement, below: Bool) {
            for _ in 0..<4 {
                if row.exists && row.isHittable { return }
                if below { chats.swipeUp() } else { chats.swipeDown() }
            }
            XCTAssertTrue(row.exists && row.isHittable, "the chat is reachable in the list")
        }
        let standardRow = element("chat.Ben Okafor")
        show(standardRow, below: true)
        XCTAssertTrue(standardRow.label.contains("Standard"), "the Standard one's mark")
        show(encrypted, below: false)

        encrypted.tap()
        wait("composer.field", timeout: 20)
        XCTAssertTrue(title.waitForExistence(timeout: 10))
        XCTAssertTrue(title.label.contains("Ben Okafor"), "the header shows the selected person")
        XCTAssertFalse(title.label.contains("Standard"), "the Encrypted row opens the Encrypted chat: \(title.label)")
        shot("twins", "03-encrypted-chat")
    }

    /// A photo sent from the attach sheet is drawn in its chat once Hearth
    /// has it (AttachmentImage asks again then: read only once, before, it
    /// stayed an empty box). Megabytes, so that sending takes its time;
    /// told by the picture's own colour. Through the core, on the stand-in.
    func testSentPhotoIsDrawn() async throws {
        launch(reset: true, samples: false, extra: ["HEARTH_TEST_PHOTO": "1"])
        try await seededChatsOnly()
        signIn()
        wait("chat.Ben Okafor", timeout: 30)
        tap("chat.Ben Okafor")
        wait("composer.field")
        press("composer.attach")
        tap("attach.recent.orange")
        tap("attach.send")
        XCTAssertTrue(element("attach.send").waitForNonExistence(timeout: 30), "the sheet closes")
        assertPhotoDrawn("sent-photo")
    }

    /// A link shared while signed out waits through the sign-in: Send to
    /// lists the chats with their search, the one chosen has the link in
    /// its field, nothing is sent, and it is asked about once.
    func testSharedLinkSignedOut() async throws {
        launch(reset: true, samples: false, extra: ["HEARTH_TEST_SHARE": "link"])
        try await seededChatsOnly()
        signIn()
        wait("sendto.Ben Okafor", timeout: 30)
        shot("share", "01-send-to")
        let search = app.searchFields.firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 10), "Send to's search")
        search.tap()
        search.typeText("ben")
        tap("sendto.Ben Okafor")
        wait("composer.field")
        XCTAssertTrue(eventually(timeout: 10) { (self.element("composer.field").value as? String) == "https://example.com/bread" },
                      "the link is in the field: \(String(describing: element("composer.field").value))")
        shot("share", "02-in-the-field")
        launch(reset: false, samples: false)
        wait("chat.Ben Okafor", timeout: 30)
        XCTAssertFalse(element("sendto.cancel").exists, "chosen once, it is not asked about again")
    }

    /// Files shared: one question before they go; its Cancel is back at
    /// Send to with the share kept; Send sends both, the photo is drawn and
    /// the words wait in the field. Then a share cancelled at Send to is
    /// gone.
    func testSharedFiles() async throws {
        launch(reset: true, samples: false, extra: ["HEARTH_TEST_SHARE": "files"])
        try await seededChatsOnly()
        signIn()
        let ben = wait("sendto.Ben Okafor", timeout: 30)
        let question = app.alerts["Send 2 files to Ben Okafor?"]
        ben.tap()
        XCTAssertTrue(question.waitForExistence(timeout: 10), "files are asked about")
        shot("share", "03-asks")
        question.buttons["Cancel"].tap()
        XCTAssertTrue(question.waitForNonExistence(timeout: 5))
        XCTAssertTrue(ben.exists, "Cancel is back at Send to")
        ben.tap()
        XCTAssertTrue(question.waitForExistence(timeout: 10))
        question.buttons["Send"].tap()
        wait("composer.field")
        XCTAssertTrue(labelled("Plan.txt").waitForExistence(timeout: 60), "the file is in the chat")
        XCTAssertEqual(element("composer.field").value as? String, "For Saturday")
        assertPhotoDrawn("shared-photo")

        launch(reset: false, samples: false, extra: ["HEARTH_TEST_SHARE": "files"])
        wait("sendto.Ben Okafor", timeout: 30)
        tap("sendto.cancel")
        XCTAssertTrue(element("sendto.cancel").waitForNonExistence(timeout: 10))
        launch(reset: false, samples: false)
        wait("chat.Ben Okafor", timeout: 30)
        XCTAssertFalse(element("sendto.cancel").exists, "a cancelled share is gone")
    }

    /// Hearth Talk in the system's share sheet, from Safari: the extension
    /// takes the page's address, and Talk, opened, asks for its chat.
    func testShareSheet() async throws {
        launch(reset: true, samples: false)
        try await seededChatsOnly()
        signIn()
        wait("chat.Ben Okafor", timeout: 30)
        app.terminate()
        let safari = XCUIApplication(bundleIdentifier: "com.apple.mobilesafari")
        safari.launch()
        // Asked again when a Safari still starting lost the address and
        // stayed on its start page (run 52634482467): "A walk" is the page's text.
        let page = safari.webViews.staticTexts["A walk"]
        for _ in 0..<3 where !page.exists {
            safari.open(URL(string: env["HN_STANDIN_ORIGIN"]! + "/standin/link")!)
            _ = page.waitForExistence(timeout: 20)
        }
        XCTAssertTrue(page.exists, "Safari did not open the page")
        try openShareSheet(in: safari)
        let talk = try XCTUnwrap(shareTarget(in: safari), "the share sheet offers no Hearth Talk")
        talk.tap()
        // It closes by itself when a notification leads to Talk; else it
        // says where the share is until Done.
        // (The sheet is in the tree of the app that shared, or its own.)
        let sheets = [safari, XCUIApplication(bundleIdentifier: "com.danvics.hearth.talk.share")]
        _ = eventually(timeout: 10) { sheets.contains { $0.buttons["share.done"].exists } }
        shot("share", "04-extension")
        sheets.map { $0.buttons["share.done"] }.first(where: \.exists)?.tap()
        launch(reset: false, samples: false)
        wait("sendto.Ben Okafor", timeout: 30)
        tap("sendto.Ben Okafor")
        wait("composer.field")
        XCTAssertTrue(eventually(timeout: 10) { (self.element("composer.field").value as? String)?.hasSuffix("/standin/link") == true },
                      "the page's address is in the field: \(String(describing: element("composer.field").value))")
    }

    /// Opens the page's share sheet: Share on the bar, or in the page's
    /// menu. Safari's first-run tips can take a tap, so up to three tries.
    private func openShareSheet(in safari: XCUIApplication) throws {
        let row = safari.descendants(matching: .any)
            .matching(NSPredicate(format: "label IN {'Messages', 'Mail', 'Notes', 'Reminders', 'Freeform'}")).firstMatch
        for _ in 0..<3 where !row.exists {
            for close in ["Continue", "Close", "Dismiss"] where device != "ipad" || close == "Continue" {
                let button = safari.buttons[close].firstMatch
                if button.exists && button.isHittable { button.tap() }
            }
            let share = safari.buttons["Share"].firstMatch
            if !(share.waitForExistence(timeout: 5) && share.isHittable) {
                for menu in ["More", "Page Menu"] {
                    let button = safari.buttons[menu].firstMatch
                    if button.exists && button.isHittable { button.tap(); break }
                }
            }
            if share.waitForExistence(timeout: 5) { finger(share) }
            _ = row.waitForExistence(timeout: 5)
        }
        if !row.exists { shot("failed", "share-sheet") }
        XCTAssertTrue(row.exists, "Safari's share sheet did not open")
    }

    /// Hearth Talk in the share sheet's row of apps (swiped along), else in
    /// More's list.
    private func shareTarget(in host: XCUIApplication) -> XCUIElement? {
        let talk = host.descendants(matching: .any).matching(NSPredicate(format: "label == 'Hearth Talk'")).firstMatch
        let row = host.descendants(matching: .any)
            .matching(NSPredicate(format: "label IN {'Messages', 'Mail', 'Notes', 'Reminders', 'Freeform'}")).firstMatch
        for _ in 0..<4 where !(talk.exists && talk.isHittable) && row.exists { row.swipeLeft() }
        if !(talk.exists && talk.isHittable) {
            let more = host.descendants(matching: .any).matching(NSPredicate(format: "label == 'More'")).firstMatch
            if more.exists { more.tap() }
        }
        if talk.waitForExistence(timeout: 10) { return talk }
        shot("failed", "share-target")
        return nil
    }

    /// Waits until the chat's one photo is drawn: the test photo's orange
    /// (TestShares) at its middle, not the plain box there until then.
    private func assertPhotoDrawn(_ step: String, file: StaticString = #filePath, line: UInt = #line) {
        let photo = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'photo.'")).firstMatch
        XCTAssertTrue(photo.waitForExistence(timeout: 30), "the photo's bubble", file: file, line: line)
        reveal(photo, down: true, file: file, line: line)
        var seen: [Int] = []
        let drawn = eventually(timeout: 60) {
            guard photo.exists else { return false }
            seen = Self.middle(of: photo.screenshot().image)
            return zip(seen, [210, 110, 40]).allSatisfy { abs($0 - $1) < 24 }
        }
        shot("photo", step)
        XCTAssertTrue(drawn, "the photo is not drawn: its middle is \(seen)", file: file, line: line)
    }

    /// The red, green and blue (sRGB) at a picture's middle.
    private static func middle(of image: UIImage) -> [Int] {
        guard let whole = image.cgImage,
              let one = whole.cropping(to: CGRect(x: whole.width / 2, y: whole.height / 2, width: 1, height: 1)) else { return [0, 0, 0] }
        var pixel = [UInt8](repeating: 0, count: 4)
        pixel.withUnsafeMutableBytes { bytes in
            let context = CGContext(data: bytes.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                                    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            context?.draw(one, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        return pixel.prefix(3).map(Int.init)
    }

    /// The stand-in's two seeded chats and no others, now and after the
    /// test: an earlier test, interrupted, can leave an extra row.
    private func seededChatsOnly() async throws {
        // Just the address, keeping the test out of its teardown.
        let reset = URL(string: env["HN_STANDIN_ORIGIN"]! + "/standin/reset")!
        let resetChats: @Sendable () async throws -> Void = {
            var r = URLRequest(url: reset)
            r.httpMethod = "POST"
            r.httpBody = Data("{}".utf8)
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
            let (_, response) = try await URLSession.shared.data(for: r)
            XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 204, "the stand-in reset its chats")
        }
        try await resetChats()
        addTeardownBlock(resetChats)
    }

    /// One sign-in for both apps (the app handoff): Hearth signed in, Talk
    /// offers "Continue as", Hearth confirms, Talk opens signed in; then
    /// Hearth's sign-out ends Talk's session. Hearth is installed beside
    /// Talk by ci/apple/talk-tests.sh.
    func testHandoff() throws {
        let hearth = XCUIApplication(bundleIdentifier: "com.danvics.hearth")
        hearth.launchEnvironment["HEARTH_TEST_ORIGIN"] = env["HN_STANDIN_ORIGIN"]
        hearth.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        hearth.launchEnvironment["HEARTH_TEST_NO_OFFER"] = "1"
        hearth.launch()
        let login = hearth.descendants(matching: .any).matching(identifier: "signin.login").firstMatch
        XCTAssertTrue(login.waitForExistence(timeout: 20), "Hearth's sign-in")
        login.tap()
        login.typeText("demo")
        let password = hearth.descendants(matching: .any).matching(identifier: "signin.password").firstMatch
        password.tap()
        password.typeText("demo")
        hearth.descendants(matching: .any).matching(identifier: "signin.submit").firstMatch.tap()
        XCTAssertTrue(hearth.descendants(matching: .any).matching(identifier: "home").firstMatch.waitForExistence(timeout: 20))

        launch(reset: true, samples: false)
        wait("signin.handoff")
        shot("handoff", "01-continue-as")
        tap("signin.handoff")
        let allow = hearth.descendants(matching: .any).matching(identifier: "handoff.allow").firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 20), "Hearth asks to allow")
        shot("handoff", "02-allow")
        allow.tap()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 20), "back in Talk")
        showChat("chat.Ben Okafor")
        shot("handoff", "03-signed-in")

        // Hearth signs out: Talk's session ends with it.
        hearth.activate()
        // Hearth's avatar button: an element tap on it missed on iPad
        // in three of four modes (Expo 63c9ae58, d6f86636).
        finger(hearth.descendants(matching: .any).matching(identifier: "settings.open").firstMatch)
        let signOut = hearth.descendants(matching: .any).matching(identifier: "settings.signout").firstMatch
        reveal(signOut, in: hearth)
        signOut.tap()
        let confirm = hearth.descendants(matching: .any).matching(identifier: "settings.signout.confirm").firstMatch
        if confirm.waitForExistence(timeout: 5) { confirm.tap() } else {
            hearth.buttons.matching(NSPredicate(format: "label == 'Sign out' AND identifier != 'settings.signout'")).firstMatch.tap()
        }
        XCTAssertTrue(login.waitForExistence(timeout: 20), "Hearth signed out")
        app.activate()
        wait("signin.login", timeout: 30)
        shot("handoff", "04-talk-signed-out")
    }

    /// A handoff answer nobody asked for (any app or web page can open
    /// Talk's scheme) changes nothing: Talk stays signed in on its own
    /// server, now and after the next start. The server is typed as in a
    /// release (HEARTH_TEST_SERVER=ask), so a kept server is what the app
    /// starts over.
    func testCraftedHandoffLinkChangesNothing() throws {
        try XCTSkipUnless(env["HN_TEXT"] == "default" && env["HN_THEME"] == "light", "once per device")
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_SERVER"] = "ask"
        app.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        app.launch()
        wait("signin.server")
        type("signin.server", env["HN_STANDIN_ORIGIN"]!)
        tap("signin.server.continue")
        wait("signin.login", timeout: 20)
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        XCUIDevice.shared.system.open(URL(string: "hearthtalk://handoff?code=x&server=http://127.0.0.1:9&nonce=n")!)
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 20), "Talk in front")
        Thread.sleep(forTimeInterval: 3)
        XCTAssertTrue(element("chat.Ben Okafor").exists, "still signed in to its own Hearth")
        // The next start is over the same server, signed in.
        app.terminate()
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_SERVER"] = "ask"
        app.launch()
        wait("chat.Ben Okafor", timeout: 30)
    }

    /// A call rings a closed app (VoIP push): the token registered at
    /// sign-in, Ben's ring pushed by the stand-in, its payload read by the
    /// core and reported to CallKit. The simulator gets no PushKit pushes,
    /// so the test hands the stand-in's payload to the app.
    func testPushRings() async throws {
        // A made-up token of the length APNs gives (64 hex digits).
        let token = String(repeating: "ab", count: 32)
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_ORIGIN"] = env["HN_STANDIN_ORIGIN"]
        app.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        app.launchEnvironment["HEARTH_TEST_PUSH_TOKEN"] = token
        app.launch()
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        wait("chat.Ben Okafor", timeout: 30)
        var pushes = try await standin("/standin/talk/push")
        let tokens = (pushes["tokens"] as? [[String: Any]] ?? []).compactMap { $0["token"] as? String }
        XCTAssertTrue(tokens.contains(token), "the VoIP token is registered")
        _ = try await standin("/standin/talk/ring", body: ["room": 1])
        pushes = try await standin("/standin/talk/push")
        let payload = try XCTUnwrap((pushes["pushes"] as? [[String: Any]] ?? []).last { $0["token"] as? String == token }?["payload"] as? String)
        // The push reaches the app as PushKit's would (HEARTH_TEST_PUSH,
        // read at start: a link opened by a test reaches a second copy).
        app.terminate()
        app.launchEnvironment["HEARTH_TEST_RESET"] = nil
        app.launchEnvironment["HEARTH_TEST_PUSH"] = payload
        app.launch()
        // CallKit's answer to the report (the app's own record of it), then
        // its ringing screen where the simulator shows one.
        let outcome = element("test.callkit")
        XCTAssertTrue(outcome.waitForExistence(timeout: 20), "the push was reported to CallKit")
        XCTAssertEqual(outcome.label, "ringing Ben Okafor", "CallKit took the call from Ben")
        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let decline = springboard.buttons["Decline"]
        if decline.waitForExistence(timeout: 10) {
            shot("push", "01-ringing")
            decline.tap()
        } else {
            shot("push", "01-reported")
        }
    }

    /// A stand-in test control (POST), its JSON answer.
    private func standin(_ path: String, body: [String: Any] = [:]) async throws -> [String: Any] {
        var r = URLRequest(url: URL(string: env["HN_STANDIN_ORIGIN"]! + path)!)
        r.httpMethod = "POST"
        r.httpBody = try JSONSerialization.data(withJSONObject: body)
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let (data, _) = try await URLSession.shared.data(for: r)
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
    }

    // MARK: Helpers

    /// The stand-in's demo account typed into the sign-in.
    private func signIn() {
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
    }

    /// Signed in (the stand-in's demo) on the sample chats, Ada's chat open.
    private func openAda(trouble: String? = nil, turns: Bool = false) {
        launch(reset: true, trouble: trouble, turns: turns)
        wait("signin.login")
        type("signin.login", "demo")
        type("signin.password", "demo")
        tap("signin.submit")
        tap("pinned.Ada")
        wait("composer.field")
        Thread.sleep(forTimeInterval: 1)
    }

    /// Starts the app on the stand-in; `samples`: the mockups' chats
    /// instead of the core's Talk; `extra`: more of the app's test settings.
    private func launch(reset: Bool, samples: Bool = true, breakout: Int = 0, manualAnswer: Bool = false, trouble: String? = nil,
                        turns: Bool = false, extra: [String: String] = [:]) {
        app = XCUIApplication()
        app.launchEnvironment.merge(extra) { $1 }
        app.launchEnvironment["HEARTH_TEST_ORIGIN"] = env["HN_STANDIN_ORIGIN"]
        if samples { app.launchEnvironment["HEARTH_TEST_TALK"] = "samples" }
        if breakout > 0 { app.launchEnvironment["HEARTH_TEST_BREAKOUT"] = String(breakout) }
        if manualAnswer { app.launchEnvironment["HEARTH_TEST_MANUAL_ANSWER"] = "1" }
        if let trouble { app.launchEnvironment["HEARTH_TEST_TROUBLE"] = trouble }
        if turns { app.launchEnvironment["HEARTH_TEST_TURNS"] = "1" }
        if reset { app.launchEnvironment["HEARTH_TEST_RESET"] = "1" }
        if env["HN_TEXT"] == "xxxl" {
            app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        }
        app.launch()
    }

    /// The first element whose label holds `text`.
    private func labelled(_ text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    private func element(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    /// Scrolls the chat's column towards its older messages (`down`: the
    /// finger moves down) until `e` is on screen, clear of the bars.
    private func reveal(_ e: XCUIElement, down: Bool, file: StaticString = #filePath, line: UInt = #line) {
        let screen = app.windows.firstMatch.frame
        let top = screen.minY + screen.height * 0.18
        let bottom = screen.minY + screen.height * 0.8
        func locate() -> (shown: Bool, older: Bool?) {
            guard e.exists else { return (false, nil) }
            let y = e.frame.minY
            return (y > top && y < bottom, y <= top)
        }
        var target = locate()
        if !target.shown {
            // The column stays put as its rows scroll. Reuse the two
            // points in the app. A drag on the collection itself looks
            // it up six times on the simulator.
            let column = app.collectionViews["chat.column"].frame
            let origin = app.frame.origin
            let x = column.midX - origin.x
            let y = column.midY - origin.y
            let upper = point(x, y - column.height * 0.1)
            let lower = point(x, y + column.height * 0.1)
            for step in 0..<40 {
                // Follow the row when it exists. Otherwise start in
                // the requested direction and turn back after 20 drags.
                let older = target.older ?? ((step < 20) == down)
                let from = older ? upper : lower
                let to = older ? lower : upper
                from.press(forDuration: 0.05, thenDragTo: to, withVelocity: .slow, thenHoldForDuration: 0.1)
                Thread.sleep(forTimeInterval: 0.3)
                target = locate()
                if target.shown { break }
            }
        }
        if !target.shown { shot("failed", "reveal") }
        XCTAssertTrue(target.shown, "\(e) is on screen", file: file, line: line)
    }

    /// Scrolls `app`'s list up until `e` exists and can be tapped (a row
    /// below the fold at the largest text sizes, made only once shown).
    private func reveal(_ e: XCUIElement, in app: XCUIApplication, file: StaticString = #filePath, line: UInt = #line) {
        var reachable = e.waitForExistence(timeout: 5) && e.isHittable
        if !reachable {
            let list = app.collectionViews.firstMatch.exists ? app.collectionViews.firstMatch : app.scrollViews.firstMatch
            for _ in 0..<15 {
                list.swipeUp()
                reachable = e.exists && e.isHittable
                if reachable { break }
            }
        }
        if !reachable { shot("failed", "reveal") }
        XCTAssertTrue(reachable, "\(e) is reachable", file: file, line: line)
    }

    /// Waits for the signed-in list, then scrolls to the chat `id`: the
    /// stand-in keeps the chats earlier tests made, and at the largest text
    /// sizes two of them fill the screen.
    private func showChat(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let rows = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'chat.' AND NOT identifier IN {'chat.newGroup', 'chat.kind'}"))
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 30), "no chats are listed", file: file, line: line)
        reveal(element(id), in: app, file: file, line: line)
    }

    /// XCTest's wait polls after a second, even for a visible control.
    /// Query once now and wait only for a control still on its way.
    @discardableResult
    private func wait(_ id: String, timeout: TimeInterval = 15, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let e = element(id)
        if !e.exists && !e.waitForExistence(timeout: timeout) {
            shot("failed", id)
            XCTFail("\(id) did not appear", file: file, line: line)
        }
        return e
    }

    private func tap(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        wait(id, timeout: 10, file: file, line: line).tap()
    }

    /// A keyboard can still belong to the previous field or screen.
    private func hasKeyboardFocus(_ field: XCUIElement) -> Bool {
        (field.value(forKey: "hasKeyboardFocus") as? Bool) == true
    }

    /// During the transition from Server the first touch can miss. Allow
    /// one more touch, then require focus before typing exactly once.
    private func type(_ id: String, _ text: String, file: StaticString = #filePath, line: UInt = #line) {
        let field = wait(id, timeout: 10, file: file, line: line)
        func focus() -> Bool {
            if hasKeyboardFocus(field) { return true }
            field.tap()
            if eventually(timeout: 2, { hasKeyboardFocus(field) }) { return true }
            field.tap()
            return eventually(timeout: 5) { hasKeyboardFocus(field) }
        }
        guard focus() else {
            shot("failed", id + "-focus")
            XCTFail("\(id) did not get keyboard focus", file: file, line: line)
            return
        }
        field.typeText(text)
    }

    /// The chat's composer bar, `id` one of its controls: waited for, then
    /// tapped where a finger lands (finger).
    private func press(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        finger(wait(id, timeout: 10, file: file, line: line))
    }

    /// Types `text` into the composer's field, tapped as a finger does.
    private func compose(_ text: String) {
        press("composer.field")
        element("composer.field").typeText(text)
    }

    /// A tap where a finger would land: the centre of `e`'s frame on the
    /// screen. On iPad, in the chat beside the list, XCUIElement.tap() on
    /// the composer misses: the field stays without keyboard focus while
    /// a tap at its centre focuses it at once (Expo 2f131ca6, cf3f025b),
    /// and Attach stays shut even once a centre tap opens it (a30d38b0).
    /// The rest of the tests keep XCUIElement.tap(), which also scrolls a
    /// control into view (the sign-in's button at the largest text size).
    private func finger(_ e: XCUIElement) {
        e.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
    }

    /// Lowers the software keyboard when it is on the screen, as a finger
    /// does on each device: the iPad's own Hide keyboard key; on iPhone,
    /// which has none, the chat dragged down into the keyboard (the chat
    /// dismisses it interactively). Then waits until it is off the screen.
    /// An iPad keyboard can stay in the tree below the screen's edge with
    /// nothing shown, and tapping its key there fails (Expo e65cd1fc), so
    /// on iPad the visible part must also contain a software key.
    private func lowerKeyboard() {
        guard keyboardShown() else { return }
        let hide = app.keyboards.buttons["Hide keyboard"]
        if hide.exists && app.frame.contains(hide.frame) {
            finger(hide)
        } else {
            let band = clearBand()
            let x = element("composer.field").frame.midX
            let from = point(x, band.maxY - 24)
            from.press(forDuration: 0.05, thenDragTo: point(x, app.frame.maxY - 4), withVelocity: .slow, thenHoldForDuration: 0.3)
        }
        let lowered = eventually(timeout: 5) { !keyboardShown() }
        if !lowered {
            print("Keyboard still showing", String(describing: keyboardFrame()), "in", app.frame)
            shot("failed", "keyboard")
        }
        XCTAssertTrue(lowered, "the keyboard is lowered")
    }

    private func keyboardShown() -> Bool { keyboardFrame() != nil }

    /// The iPad's accessory bar and an off-screen keyboard can share a
    /// frame that touches the app even with all the keys below it. Read
    /// the frame and keys together so a slide cannot split the two reads.
    private func keyboardFrame() -> CGRect? {
        let candidate = app.keyboards.firstMatch
        // A snapshot of a missing keyboard retries for several seconds.
        // The visibility decision still reads the frame and keys together.
        guard candidate.exists else { return nil }
        guard let keyboard = try? candidate.snapshot() else {
            if candidate.exists { XCTFail("Could not read the keyboard frame") }
            return nil
        }
        let visible = keyboard.frame.intersection(app.frame)
        guard !visible.isEmpty else { return nil }
        if UIDevice.current.userInterfaceIdiom == .pad {
            func hasKey(_ node: any XCUIElementSnapshot) -> Bool {
                if node.elementType == .key, !node.frame.intersection(visible).isEmpty { return true }
                return node.children.contains(where: hasKey)
            }
            guard hasKey(keyboard) else { return nil }
        }
        return visible
    }

    /// The shortcuts can stand above Attach, and the text grows upwards.
    private func composerTop() -> CGFloat {
        min(element("composer.attach").frame.minY, element("composer.stickers").frame.minY,
            element("composer.field").frame.minY)
    }

    /// Check the room for the visible hint with the keyboard down and
    /// again with Find open. The hint is part of the text view's label.
    private func checkEmptyComposer(file: StaticString = #filePath, line: UInt = #line) {
        let field = element("composer.field")
        let stickers = element("composer.stickers").frame
        let camera = element("composer.camera").frame
        XCTAssertEqual(field.label, "Message", file: file, line: line)
        let box = field.frame
        XCTAssertFalse(box.intersects(stickers), "Stickers covers the field", file: file, line: line)
        XCTAssertFalse(box.intersects(camera), "Camera covers the field", file: file, line: line)
        guard device == "iphone", env["HN_TEXT"] == "xxxl" else { return }
        let traits = UITraitCollection(preferredContentSizeCategory: .accessibilityExtraExtraExtraLarge)
        let font = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traits)
        let width = ("Message" as NSString).size(withAttributes: [.font: font]).width
        XCTAssertGreaterThanOrEqual(box.width, ceil(width), "Message fits at the chosen text size", file: file, line: line)
        for button in [stickers, camera] {
            XCTAssertGreaterThanOrEqual(min(button.width, button.height), 44, file: file, line: line)
        }
    }

    /// The chat's clear band: below the floating top (the bar, the photo
    /// and name, the call buttons) and above the composer and keyboard.
    /// Messages pass under both, where a tap reaches the bar or the
    /// composer, not the message.
    private func clearBand() -> CGRect {
        // On iPad every frame query walks both columns, including the
        // whole loaded chat. Read the six controls in a single frame.
        // Fall back to the direct queries during a hierarchy transition.
        if let root = try? app.snapshot(), let band = chatBand(in: root) { return band }
        // (An iPhone Duo has no bar at the top: the buttons stand at the side.)
        let bar = app.navigationBars.containing(.any, identifier: "chat.video").firstMatch
        var top = element("chat.title").frame.maxY
        if bar.exists { top = max(top, bar.frame.maxY, element("chat.video").frame.maxY) }
        var bottom = composerTop()
        if let frame = keyboardFrame() { bottom = min(bottom, frame.minY) }
        let margin: CGFloat = 8
        return CGRect(x: app.frame.minX, y: top + margin, width: app.frame.width, height: max(0, bottom - top - 2 * margin))
    }

    private func chatBand(in root: any XCUIElementSnapshot) -> CGRect? {
        var top: CGFloat?
        var title: CGRect?
        var video: CGRect?
        var attach: CGRect?
        var stickers: CGRect?
        var field: CGRect?
        func visit(_ node: any XCUIElementSnapshot, bar: CGFloat?) {
            let y = node.elementType == .navigationBar ? node.frame.maxY : bar
            switch node.identifier {
            case "chat.video": top = y; video = node.frame
            case "chat.title": title = node.frame
            case "composer.attach": attach = node.frame
            case "composer.stickers": stickers = node.frame
            case "composer.field": field = node.frame
            default: break
            }
            for child in node.children { visit(child, bar: y) }
        }
        visit(root, bar: nil)
        guard let title, let attach, let stickers, let field,
              ![title, attach, stickers, field].contains(where: { $0.isEmpty }) else { return nil }
        var first = title.maxY + 8
        // With no bar at the top (an iPhone Duo) the title alone is over
        // the chat; a bar still coming is read by the direct queries.
        if let top, let video, !video.isEmpty {
            first = max(top, title.maxY, video.maxY) + 8
        } else if env["HN_FOLD"] == nil {
            return nil
        }
        var last = min(attach.minY, stickers.minY, field.minY)
        if let keyboard = keyboardFrame() { last = min(last, keyboard.minY) }
        return CGRect(x: root.frame.minX, y: first, width: root.frame.width, height: max(0, last - 8 - first))
    }

    /// Scrolls the chat with slow drags held at their end (no fling), as a
    /// finger does, until `e` lies whole in the clear band (or, taller
    /// than the band, fills its middle), and returns the point of `e` to
    /// tap: the centre of its part in the band, once its place has settled.
    private func inView(_ e: XCUIElement, file: StaticString = #filePath, line: UInt = #line) -> XCUICoordinate {
        for _ in 0..<6 {
            let frame = settledFrame(e)
            let band = clearBand()
            let shown = frame.intersection(band)
            if !shown.isNull && shown.height >= min(frame.height, band.height) - 1 {
                return point(shown.midX, shown.midY)
            }
            // Move e's centre to the band's middle: the drag starts where
            // the chat is clear and ends that far up or down.
            let distance = band.midY - frame.midY
            let x = element("composer.field").frame.midX
            let startY = distance > 0 ? band.minY + 12 : band.maxY - 12
            let endY = min(max(startY + distance, band.minY), band.maxY)
            point(x, startY).press(forDuration: 0.05, thenDragTo: point(x, endY), withVelocity: .slow, thenHoldForDuration: 0.3)
        }
        shot("failed", "in-view")
        XCTFail("\(e) did not come into the chat's clear band", file: file, line: line)
        return point(e.frame.midX, e.frame.midY)
    }

    /// `e`'s frame once it reads the same three times in a row (a scroll
    /// or the keyboard's slide has ended); each read is a fresh snapshot
    /// of the app, so the reads are spaced by the app's own answers.
    private func settledFrame(_ e: XCUIElement) -> CGRect {
        var last = e.frame
        var same = 0
        _ = eventually(timeout: 5) {
            let now = e.frame
            same = now == last ? same + 1 : 0
            last = now
            return same >= 2
        }
        return last
    }

    /// Checks `condition` until it holds or `timeout` passes. Each check
    /// reads the app's tree (a snapshot), which paces the loop.
    private func eventually(timeout: TimeInterval, _ condition: () -> Bool) -> Bool {
        let end = Date().addingTimeInterval(timeout)
        repeat {
            if condition() { return true }
        } while Date() < end
        return false
    }

    /// A point on the screen, in points from the app's top left.
    private func point(_ x: CGFloat, _ y: CGFloat) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y))
    }

    /// Writes the screen to HN_SHOTS and attaches it to the results.
    private func shot(_ flow: String, _ step: String) {
        let shot = XCUIScreen.main.screenshot()
        let name = "talk-\(flow)-\(step)-\(device)-\(env["HN_THEME"] ?? "light")-\(env["HN_TEXT"] ?? "default")"
        let attachment = XCTAttachment(screenshot: shot)
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
        guard let dir = env["HN_SHOTS"] else { return }
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        do {
            try shot.pngRepresentation.write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name).png"))
        } catch {
            XCTFail("screenshot \(name): \(error)")
        }
    }
}
