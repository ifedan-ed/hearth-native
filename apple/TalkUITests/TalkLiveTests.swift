// Hearth Talk's live check on the iPhone: calls and messages with the web
// and the Android app against a real Hearth, on the plan's clock
// (ci/talk-live/plan.py; this client is "iphone"). Run by
// ci/apple/talk-live.sh on a GitHub macOS runner, which passes (with the
// TEST_RUNNER_ prefix):
//   HN_TALK_PLAN    the plan's JSON (without it the test is skipped)
//   HN_LIVE_ORIGIN  the Hearth, HN_LIVE_USER and HN_LIVE_PASSWORD the
//                   temporary account ("Callq Cy"), made for the run and
//                   deleted after
//   HN_SHOTS        the screenshots' folder; callq-iphone.txt is written
//                   beside them
// The script also does the plan's netOff and netOn for this client (the
// runner's packet filter: the simulator has no network switch of its
// own) and streams the app's call figures (LiveKitMedia, test builds).
//
// It signs in, makes the chats the plan gives it, waits for T0, then does
// its steps of each scenario at their times. While a call lasts, its line
// is read every half second (Reconnecting, Call ended). Each scenario
// ends in one "callq" JSON line; ci/talk-live/report.py joins them with
// the others'. A step that fails is recorded and the scenario goes on;
// the test fails at the end naming every failed step.

import XCTest

@MainActor
final class TalkLiveTests: XCTestCase {
    private let env = ProcessInfo.processInfo.environment
    private var app: XCUIApplication!
    private let me = "iphone"
    private var plan: [String: Any] = [:]
    private var failures: [String] = []
    private let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")

    override func setUp() async throws {
        continueAfterFailure = true
        try XCTSkipIf(env["HN_TALK_PLAN"] == nil, "HN_TALK_PLAN: the live check's plan")
    }

    private var now: Double { Date().timeIntervalSince1970 * 1000 }

    private func title(_ chat: String) -> String {
        chat == "group" ? plan["group"] as! String : (plan["names"] as! [String: String])[chat]!
    }

    private func element(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    private func labelled(_ text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    /// The call's line (the time, Calling, Reconnecting, Call ended); nil with no call screen.
    private func line() -> String? {
        label(element("call.time"))
    }

    /// An element's label read in one snapshot, nil when it is not there.
    /// `exists` then `label` is two queries: when the screen changes between
    /// them (a call going live) the second fails the whole test.
    private func label(_ e: XCUIElement) -> String? {
        (try? e.snapshot())?.label
    }

    private func live(_ l: String?) -> Bool {
        guard let l else { return false }
        return l.range(of: #"^\d+:\d\d(:\d\d)?$"#, options: .regularExpression) != nil
    }

    private func emit(_ o: [String: Any]) {
        let data = (try? JSONSerialization.data(withJSONObject: o, options: [.sortedKeys])) ?? Data()
        let line = "callq " + String(decoding: data, as: UTF8.self)
        print(line)
        guard let dir = env["HN_SHOTS"] else { return }
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        let url = URL(fileURLWithPath: dir).appendingPathComponent("callq-iphone.txt")
        if let h = try? FileHandle(forWritingTo: url) {
            h.seekToEndOfFile()
            h.write(Data((line + "\n").utf8))
            try? h.close()
        } else {
            try? (line + "\n").write(to: url, atomically: true, encoding: .utf8)
        }
    }

    private func shot(_ name: String) {
        let s = XCUIScreen.main.screenshot()
        let a = XCTAttachment(screenshot: s)
        a.name = name
        a.lifetime = .keepAlways
        add(a)
        guard let dir = env["HN_SHOTS"] else { return }
        try? s.pngRepresentation.write(to: URL(fileURLWithPath: dir).appendingPathComponent("talkq-\(name).png"))
    }

    func testMatrix() throws {
        plan = try JSONSerialization.jsonObject(with: Data(env["HN_TALK_PLAN"]!.utf8)) as! [String: Any]
        let scenarios = plan["scenarios"] as! [[String: Any]]
        guard scenarios.contains(where: { s in
            (s["steps"] as! [[String: Any]]).contains { $0["who"] as? String == me }
        }) else { throw Failure("no iPhone steps in the plan") }
        app = XCUIApplication()
        app.launchEnvironment["HEARTH_TEST_ORIGIN"] = env["HN_LIVE_ORIGIN"]
        app.launchEnvironment["HEARTH_TEST_RESET"] = "1"
        app.launch()
        let login = element("signin.login")
        XCTAssertTrue(login.waitForExistence(timeout: 60), "sign-in")
        login.tap()
        login.typeText(env["HN_LIVE_USER"] ?? "")
        let pass = element("signin.password")
        pass.tap()
        pass.typeText(env["HN_LIVE_PASSWORD"] ?? "")
        element("signin.submit").tap()
        XCTAssertTrue(element("chats.new").waitForExistence(timeout: 120), "signed in to Talk")
        try makeChats()
        let t0 = try startTime()
        emit(["actor": me, "event": "ready", "t": now, "waitS": Int((t0 - now) / 1000)])
        for s in scenarios {
            let mine = (s["steps"] as! [[String: Any]]).filter { $0["who"] as? String == me }
                .sorted { ($0["at"] as! Double) < ($1["at"] as! Double) }
            if !mine.isEmpty { run(s, mine, start: t0 + (s["at"] as! Double) * 1000) }
        }
        XCTAssertTrue(failures.isEmpty, "failed steps:\n" + failures.joined(separator: "\n"))
    }

    /// The plan's T0 in milliseconds. A plan with T0 0 starts when every
    /// client is ready (a macOS runner comes when it comes): this one says
    /// "callq ready <tag>" in its chat with the web, and the web, once
    /// every app said so, answers "callq start <tag> <seconds>" (up to ten
    /// hours). The start is written beside the shots for
    /// ci/apple/talk-live.sh's network steps.
    private func startTime() throws -> Double {
        let planned = plan["t0"] as! Double
        guard planned == 0 else { return planned * 1000 }
        let tag = plan["tag"] as! String
        let r = Run(id: "start")
        try openChat(r, "web")
        let field = element("composer.field")
        field.tap()
        field.typeText("callq ready \(tag)")
        element("composer.send").tap()
        let said = try message("callq start \(tag) ", timeout: 36_000).label
        guard let range = said.range(of: #"callq start \#(tag) (\d{10})"#, options: .regularExpression),
              let t0 = Double(said[range].split(separator: " ").last ?? "") else { throw Failure("no start in \(said)") }
        if let dir = env["HN_SHOTS"] {
            try? "\(Int(t0))".write(toFile: dir + "/t0.txt", atomically: true, encoding: .utf8)
        }
        toList()
        return t0 * 1000
    }

    /// The direct chats this client makes: New chat, the person found by
    /// name, until the chat opens (their Talk is set up once their client
    /// opened it).
    private func makeChats() throws {
        for c in plan["chats"] as! [[String: Any]] where c["by"] as? String == me && c["name"] == nil {
            let name = title((c["with"] as! [String])[0])
            let until = now + 36_000_000
            while true {
                toList()
                if chatRow(name).exists { break }
                element("chats.new").tap()
                let search = app.searchFields.firstMatch
                XCTAssertTrue(search.waitForExistence(timeout: 15), "New chat's search")
                search.tap()
                search.typeText(name)
                let person = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'person.' AND label CONTAINS %@", name)).firstMatch
                if person.waitForExistence(timeout: 20) {
                    person.tap()
                    if element("chat.call").waitForExistence(timeout: 20) { break }
                } else if app.buttons["Cancel"].exists {
                    app.buttons["Cancel"].firstMatch.tap()
                }
                guard now < until else { throw Failure("no chat with \(name) in ten hours") }
                Thread.sleep(forTimeInterval: 15)
            }
            emit(["actor": me, "event": "chat", "with": name, "t": now])
            toList()
        }
    }

    private func chatRow(_ name: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "identifier == %@ OR identifier == %@", "chat.\(name)", "chat.\(name).encrypted")).firstMatch
    }

    /// Back to the chat list.
    private func toList() {
        for _ in 0..<5 where !element("chats.new").exists {
            let back = app.navigationBars.buttons.element(boundBy: 0)
            if back.exists { back.tap() } else { app.swipeRight() }
            Thread.sleep(forTimeInterval: 0.6)
        }
    }

    /// One scenario, in half-second ticks until its end.
    private final class Run {
        let id: String
        var events: [[String: Any]] = []
        var lines: [(Double, String)] = []
        var shown: Set<String> = []
        var away = false
        var chatOpen: String?
        var noticeAt: Double?
        var openedAt: Double?
        var acted = 0.0
        var joinMs = -1.0
        var endedSeenAt = 0.0
        var seen = Set<String>()
        init(id: String) { self.id = id }
    }

    private func event(_ r: Run, _ what: String, _ extra: [String: Any] = [:]) {
        var e: [String: Any] = ["t": now, "what": what]
        e.merge(extra) { a, _ in a }
        r.events.append(e)
    }

    private func tick(_ r: Run) {
        guard !r.away, let l = line() else { return }
        r.lines.append((now, l))
        if r.acted > 0, r.joinMs < 0, live(l) {
            r.joinMs = now - r.acted
            event(r, "live")
        }
        if r.endedSeenAt == 0, l == "Call ended" { r.endedSeenAt = now }
        let remote = element("call.remote")
        if let l = label(remote) { r.shown.insert(l) }
    }

    private func waitTick(_ r: Run, until: Double) {
        while now < until {
            tick(r)
            Thread.sleep(forTimeInterval: min(0.5, max(0.01, (until - now) / 1000)))
        }
    }

    private func openChat(_ r: Run, _ chat: String) throws {
        let name = title(chat)
        if r.chatOpen == name && element("composer.field").exists { return }
        toList()
        let row = chatRow(name)
        guard row.waitForExistence(timeout: 120) else { throw Failure("no chat \(name)") }
        row.tap()
        // A row tapped while the list moves (a message just in) can miss:
        // tapped once more (run of 2026-12-17: the list stayed).
        if !element("composer.field").waitForExistence(timeout: 10) { chatRow(name).tap() }
        guard element("composer.field").waitForExistence(timeout: 20) else { throw Failure("chat \(name) did not open") }
        r.chatOpen = name
        Thread.sleep(forTimeInterval: 1.5)
        r.seen.formUnion(ids("sticker.") + ids("voice.play"))
    }

    private func ids(_ prefix: String) -> [String] {
        app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH %@", prefix)).allElementsBoundByIndex.map(\.identifier)
    }

    private func message(_ text: String, timeout: TimeInterval = 90) throws -> XCUIElement {
        let m = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'message.' AND label CONTAINS %@", text)).firstMatch
        guard m.waitForExistence(timeout: timeout) else { throw Failure("no message \"\(text)\"") }
        return m
    }

    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ d: String) { description = d }
    }

    private func step(_ r: Run, _ s: [String: Any], at: Double, end: Double) throws {
        let chat = s["chat"] as? String ?? ""
        switch s["do"] as! String {
        case "call":
            try openChat(r, chat)
            element((s["video"] as? Bool) == true ? "chat.video" : "chat.call").tap()
            event(r, "tapped")
            guard element("call.end").waitForExistence(timeout: 30) else { throw Failure("no call screen") }
            r.acted = now
            r.chatOpen = nil
        case "answer":
            // CallKit's incoming call, over the app (the springboard's).
            let accept = springboard.buttons.matching(NSPredicate(format: "label IN %@", ["Accept", "Answer"])).firstMatch
            guard accept.waitForExistence(timeout: min(120, max(5, (end - now) / 1000))) else { throw Failure("no ring (CallKit's Accept)") }
            event(r, "ringing")
            accept.tap()
            r.acted = now
            event(r, "answered")
            if !element("call.end").waitForExistence(timeout: 10) { app.activate() }
            guard element("call.end").waitForExistence(timeout: 30) else { throw Failure("answered, no call screen") }
            r.chatOpen = nil
        case "mute", "unmute": element("call.mute").tap()
        case "cameraOn", "cameraOff": element("call.video").tap()
        case "flip": element("call.switch").tap()
        case "netOff", "netOn": break  // the runner's packet filter (ci/apple/talk-live.sh)
        case "background":
            XCUIDevice.shared.press(.home)
            r.away = true
        case "foreground":
            app.activate()
            r.away = false
            waitTick(r, until: now + 1500)
        case "hangup": element("call.end").tap()
        case "endAll": element("call.endAll").tap()
        case "expectEnded":
            let until = now + 45_000
            while element("call.end").exists {
                guard now < until else { throw Failure("the call did not end: \(r.lines.suffix(3).map(\.1))") }
                tick(r)
                Thread.sleep(forTimeInterval: 0.1)
            }
            event(r, "closed")
            if r.endedSeenAt == 0 { throw Failure("closed without Call ended: \(r.lines.suffix(3).map(\.1))") }
        case "send":
            try openChat(r, chat)
            if let reply = s["reply"] as? String {
                try message(reply).press(forDuration: 1.2)
                let b = app.buttons["Reply"].firstMatch
                guard b.waitForExistence(timeout: 10) else { throw Failure("no Reply in the menu") }
                b.tap()
            }
            let field = element("composer.field")
            field.tap()
            field.typeText(s["text"] as! String)
            if (s["preview"] as? Bool) == true {
                guard element("composer.preview.close").waitForExistence(timeout: 20) else {
                    throw Failure("no draft link preview")
                }
            }
            element("composer.send").tap()
            event(r, "sent", ["text": s["text"] as! String])
        case "edit":
            try openChat(r, chat)
            try message(s["text"] as! String).press(forDuration: 1.2)
            let b = app.buttons["Edit"].firstMatch
            guard b.waitForExistence(timeout: 10) else { throw Failure("no Edit in the menu") }
            b.tap()
            let field = element("composer.field")
            field.tap()
            field.press(forDuration: 1.0)
            if app.menuItems["Select All"].waitForExistence(timeout: 3) { app.menuItems["Select All"].tap() }
            field.typeText(s["to"] as! String)
            element("composer.send").tap()
            event(r, "edited")
        case "waitText":
            let timeout: TimeInterval
            if r.noticeAt == at {
                // A failed or misdirected tap must not be repaired by
                // navigating to the intended chat from the list.
                guard let opened = r.openedAt, r.chatOpen == title(chat), element("composer.field").exists else {
                    throw Failure("the notification did not leave its chat open")
                }
                timeout = (min(end, opened + 90_000) - now) / 1000
                guard timeout > 0 else { throw Failure("no time left for the notified message") }
            } else {
                try openChat(r, chat)
                timeout = 90
            }
            let m = try message(s["text"] as! String, timeout: timeout)
            event(r, "arrived", ["text": s["text"] as! String])
            if (s["preview"] as? Bool) == true {
                let card = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'linkcard.'")).firstMatch
                guard card.waitForExistence(timeout: 60) else { throw Failure("no link preview") }
                event(r, "preview")
            }
            _ = m
        case "sticker", "gif":
            try openChat(r, chat)
            element("composer.stickers").tap()
            guard element("picker.sheet").waitForExistence(timeout: 15) else { throw Failure("no picker") }
            if s["do"] as! String == "gif" { app.buttons["GIFs"].firstMatch.tap() }
            let prefix = s["do"] as! String == "gif" ? "picker.gif." : "picker.sticker."
            let item = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH %@", prefix)).firstMatch
            guard item.waitForExistence(timeout: 30) else { throw Failure("nothing in the picker (\(prefix))") }
            item.tap()
            event(r, "sent")
            Thread.sleep(forTimeInterval: 1)
            r.seen.formUnion(ids("sticker."))
        case "waitPicture", "waitVoice":
            try openChat(r, chat)
            let prefix = s["do"] as! String == "waitPicture" ? "sticker." : "voice.play"
            let until = now + 90_000
            while ids(prefix).allSatisfy(r.seen.contains) {
                guard now < until else { throw Failure("no new \(prefix)") }
                Thread.sleep(forTimeInterval: 0.5)
            }
            r.seen.formUnion(ids(prefix))
            event(r, "arrived")
        case "voice":
            try openChat(r, chat)
            let mic = element("composer.mic")
            let start = mic.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
            start.press(forDuration: 0.8, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -160)), withVelocity: .slow, thenHoldForDuration: 0.6)
            guard element("composer.locked").waitForExistence(timeout: 10) else { throw Failure("recording not locked") }
            Thread.sleep(forTimeInterval: 3)
            element("composer.sendVoice").tap()
            event(r, "sent")
            Thread.sleep(forTimeInterval: 1)
            r.seen.formUnion(ids("voice.play"))
        case "transcribe":
            try openChat(r, chat)
            let b = app.descendants(matching: .any).matching(identifier: "voice.transcribe").allElementsBoundByIndex.last
            guard let b else { throw Failure("no Transcribe") }
            b.tap()
            let words = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'transcript.'")).firstMatch
            guard words.waitForExistence(timeout: 60) else { throw Failure("no words in 60 s") }
            event(r, "transcript", ["words": words.label])
        case "waitRead":
            try openChat(r, chat)
            let m = try message(s["text"] as! String)
            let until = now + 90_000
            while !(label(m) ?? "").contains("Read") {
                guard now < until else { throw Failure("not read: \(label(m) ?? "gone")") }
                Thread.sleep(forTimeInterval: 0.5)
            }
            event(r, "read")
        case "close":
            app.terminate()
            guard app.state == .notRunning else { throw Failure("Talk still running before the message") }
            r.away = true
        case "tapNotification":
            // The chat's notification from Hearth (APNs), its name over
            // "New message" (never the words): a banner over the home
            // screen, else in the notification centre; its tap starts or
            // brings Talk on the chat.
            let name = title(chat)
            let banner = springboard.descendants(matching: .any)
                .matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS 'New message'", name)).firstMatch
            let deadline = min(end, at + 60_000)
            if !banner.waitForExistence(timeout: min(45, max(0, (deadline - now) / 1000))) {
                let top = springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.01))
                top.press(forDuration: 0.1, thenDragTo: springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.7)))
            }
            guard banner.waitForExistence(timeout: max(0, (deadline - now) / 1000)), now <= deadline else {
                shot("\(r.id)-no-notification")
                throw Failure("no notification of \(name)")
            }
            event(r, "notified")
            shot("\(r.id)-notification")
            banner.tap()
            event(r, "noticeTapped")
            r.away = false
            r.chatOpen = nil
            let openBy = min(end, now + 30_000)
            let heading = app.descendants(matching: .any)
                .matching(NSPredicate(format: "identifier == 'chat.title' AND label CONTAINS %@", name)).firstMatch
            guard heading.waitForExistence(timeout: max(0, (openBy - now) / 1000)),
                  element("composer.field").waitForExistence(timeout: max(0, (openBy - now) / 1000)),
                  now <= openBy else { throw Failure("the tap did not open the expected chat") }
            r.chatOpen = name
            r.openedAt = now
            event(r, "opened")
        default:
            throw Failure("unknown step \(s["do"] ?? "")")
        }
    }

    private func run(_ s: [String: Any], _ mine: [[String: Any]], start: Double) {
        let id = s["id"] as! String
        let end = start + (s["len"] as! Double) * 1000
        guard now < end else { failures.append("\(id): started after its end"); return }
        while now < start - 200 { Thread.sleep(forTimeInterval: min(1, (start - now) / 1000)) }
        let r = Run(id: id)
        event(r, "start")
        for st in mine {
            let at = start + (st["at"] as! Double) * 1000
            waitTick(r, until: at)
            let name = st["do"] as! String
            if name == "tapNotification" {
                r.noticeAt = at
                r.openedAt = nil
            }
            // Only the check of the message opened by this tap depends
            // on the time the app opened. All other steps use the plan.
            let due = name == "waitText" && r.noticeAt == at ? (r.openedAt ?? at) : at
            if now > min(end, due + 30_000) {
                event(r, "failed", ["step": name, "why": "late"])
                failures.append("\(id): \(name): late")
                continue
            }
            event(r, name)
            do {
                try step(r, st, at: at, end: end)
            } catch {
                shot("fail-\(id)-\(name)")
                event(r, "failed", ["step": name, "why": "\(error)"])
                failures.append("\(id): \(name): \(error)")
            }
        }
        while now < end && element("call.end").exists { waitTick(r, until: now + 500) }
        if r.joinMs < 0, mine.contains(where: { step in
            let action = step["do"] as? String
            return action == "call" || action == "answer"
        }) {
            event(r, "failed", ["step": "join", "why": "call never became live"])
            failures.append("\(id): call never became live")
        }
        if element("call.end").exists {
            failures.append("\(id): still in the call at the scenario's end")
            element("call.end").tap()
            Thread.sleep(forTimeInterval: 3)
        }
        if r.away { app.activate() }
        // Reconnecting: each time the line turns to it, and for how long.
        var times = 0, ms = 0.0
        var was: Double?
        for (t, l) in r.lines {
            let on = l.contains("Reconnecting")
            if on && was == nil { times += 1; was = t }
            if !on, let w = was { ms += t - w; was = nil }
        }
        // How the line went: each change with its time from the start, the
        // running clock as one "live".
        var changes: [String] = []
        var last = ""
        for (t, l) in r.lines {
            let said = live(l) ? "live" : l
            if said != last { changes.append(String(format: "+%.1fs %@", (t - start) / 1000, said)) }
            last = said
        }
        emit(["actor": me, "scenario": id, "events": r.events, "joinMs": r.joinMs, "endedSeenAt": r.endedSeenAt,
              "reconnecting": ["times": times, "ms": ms], "lines": Array(changes.prefix(40)), "shown": Array(r.shown)])
        toList()
    }
}
