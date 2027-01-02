// The one call this device holds, against a stand-in for CallKit that
// answers as CallKit does: a report under an id it has is refused and
// shows nothing, any other shows an incoming call. The races behind a
// real evening's calls on an iPhone (2026-12-22: three answered in a row,
// none of which sent sound): a call's own "answered" push, a late one for
// the call before, and the sound started before CallKit allowed it.

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

@MainActor
final class FakeCallKit: SystemCalls {
    /// The incoming calls shown, by the name on the banner.
    var shown: [String] = []
    /// The chat each of them calls back to from Recents (0: none).
    var rooms: [Int64] = []
    /// Every report, shown or refused: iOS wants one for each push.
    var reports = 0
    var has: [UUID] = []
    var ended: [CallEnd] = []
    var connectedCalls = 0
    var asked: [UUID] = []

    func incoming(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String?) -> Void) {
        reports += 1
        guard !has.contains(id) else { refused("callUUIDAlreadyExists"); return }
        has.append(id)
        shown.append(name)
        rooms.append(room)
        refused(nil)
    }
    var resumed = 0
    func resume(_ id: UUID) { resumed += 1 }
    func start(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String) -> Void) {
        has.append(id)
        asked.append(id)
    }
    func end(_ id: UUID, refused: @escaping @MainActor (String) -> Void) {
        guard has.contains(id) else { refused("unknownCallUUID"); return }
        asked.append(id)
    }
    func connecting(_ id: UUID) {}
    func connected(_ id: UUID) { connectedCalls += 1 }
    func ended(_ id: UUID, _ why: CallEnd) {
        has.removeAll { $0 == id }
        ended.append(why)
    }
}

/// The sound's engine as the phone has it: it runs only in a session that
/// the system (or the app itself) activated.
actor FakeSound: SoundEngine {
    enum Failure: Error { case notActive, broken }
    private(set) var log: [String] = []
    var active = false
    var failures = 0

    func set(active: Bool) { self.active = active }
    func fail(_ times: Int) { failures = times }
    func hold(speaker: Bool) { log.append("hold") }
    func run(speaker: Bool) throws {
        guard active else { log.append("refused"); throw Failure.notActive }
        if failures > 0 {
            failures -= 1
            log.append("failed")
            throw Failure.broken
        }
        log.append("run")
    }
    func stop() { log.append("stop") }
    func route(speaker: Bool) { log.append("speaker \(speaker)") }
    func activate() { active = true; log.append("activate") }
}

@MainActor
struct CallDeskTests {
    /// Talk with its desk, its CallKit and its sound.
    @MainActor
    final class Phone {
        let kit = FakeCallKit()
        let engine = FakeSound()
        let sound: CallSound
        let app: TalkAppModel
        let talk = samples()
        let desk: CallDesk
        /// The media made, one for each call.
        @MainActor final class Made { var all: [FakeMedia] = [] }
        private let made = Made()
        var media: [FakeMedia] { made.all }

        init() {
            let core = FakeCore()
            core.kept = account()
            app = TalkAppModel(core: core, coreEvents: CoreEvents().stream) { [talk] _ in (talk, talk.events) }
            sound = CallSound(engine: engine)
            sound.again = .milliseconds(10)
            desk = CallDesk(app: app, system: kit, sound: sound) { [made] in
                let m = FakeMedia()
                made.all.append(m)
                return m
            }
            desk.quiet = .milliseconds(80)
        }

        func push(_ state: PushedCall.State, _ call: Int64, from name: String = "Ada") {
            let before = kit.reports
            desk.pushed(PushedCall(roomId: 5, callId: call, callerName: state == .ring ? name : "", video: false, state: state))
            #expect(kit.reports > before, "iOS stops an app's pushes when one is not reported")
        }

        /// The system says the person answered, then activates the session.
        func answer() async {
            #expect(desk.performAnswer(kit.has.last!))
            await sound.ready()
            await activate()
        }

        func activate() async {
            await engine.set(active: true)
            sound.activated()
        }

        func deactivate() async {
            await engine.set(active: false)
            sound.deactivated()
        }

        func joined(_ call: Int64) async throws {
            try await until { self.app.call?.callId == call && self.app.call?.phase == .calling }
        }
    }

    /// Hearth tells a phone's own answer back to it by push. It must not
    /// stop the call it answered, nor show another one.
    @Test func theAnswersOwnPushNeitherEndsTheCallNorShowsAnother() async throws {
        // As the answer is taken, while the ticket is fetched, and once in.
        for moment in 0..<3 {
            let phone = Phone()
            phone.push(.ring, 40)
            if moment == 1 { phone.talk.beforeTicket = { phone.push(.answered, 40) } }
            #expect(phone.desk.performAnswer(phone.kit.has[0]))
            if moment == 0 { phone.push(.answered, 40) }
            try await phone.joined(40)
            if moment == 2 { phone.push(.answered, 40) }
            #expect(phone.kit.shown == ["Ada"] && phone.kit.ended.isEmpty && phone.kit.has.count == 1)
            #expect(phone.media.count == 1 && phone.media[0].log.first == "connect 40 mic=true cam=false key=32")
            await phone.app.call?.hangUp()
        }
    }

    /// The system's mute that the microphone did not follow is refused, so
    /// the system's own screen does not show it either.
    @Test func aSystemMuteThatFailedIsRefused() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        await phone.answer()
        try await phone.joined(40)
        phone.media[0].turnsOff = false
        #expect(await !phone.desk.performMute(phone.kit.has[0], true))
        #expect(phone.app.call?.muted == false)
        phone.media[0].turnsOff = true
        #expect(await phone.desk.performMute(phone.kit.has[0], true))
        #expect(phone.app.call?.muted == true)
        await phone.app.call?.hangUp()
    }

    /// Three calls one after another, each push of the one before coming
    /// while the next rings, joins or is on.
    @Test func callsBackToBackAreEachTheirOwn() async throws {
        let phone = Phone()
        phone.push(.ring, 40, from: "First")
        await phone.answer()
        try await phone.joined(40)
        // The other side hangs up and calls again within the second and a
        // half that "Call ended" stands on the screen.
        await phone.app.call?.callChanged(callId: 40, active: false)
        #expect(phone.kit.ended == [.remote] && phone.app.call != nil)
        phone.push(.ring, 41, from: "Second")
        #expect(phone.kit.shown == ["First", "Second"] && phone.app.incoming?.callId == 41)
        phone.push(.end, 40)
        #expect(phone.app.incoming?.callId == 41, "the late word is about the call before")
        await phone.deactivate()
        phone.talk.beforeTicket = { phone.push(.answered, 40) }
        await phone.answer()
        try await phone.joined(41)
        phone.push(.end, 40)
        #expect(phone.app.call?.phase == .calling)
        #expect(phone.kit.shown == ["First", "Second"], "no call of its own for a late push")
        #expect(phone.kit.ended == [.remote] && phone.media.count == 2)
        await phone.sound.ready()
        #expect(await phone.engine.log.last == "run")
        await phone.app.call?.hangUp()
    }

    /// The phone locked: no screen draws, so the end of a call is known
    /// from the call itself, and the next one rings.
    @Test func aCallThatEndsWithNoScreenLetsTheNextOneRing() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        await phone.answer()
        try await phone.joined(40)
        phone.media[0].changed?(.disconnected)
        #expect(phone.kit.has.isEmpty && !phone.desk.busy)
        phone.push(.ring, 41)
        #expect(phone.app.incoming?.callId == 41 && phone.kit.has.count == 1)
    }

    /// A push with no call held shows one for the moment iOS insists on;
    /// one with a call held never does.
    @Test func onlyAPushWithNoCallHeldShowsAnything() async throws {
        let phone = Phone()
        phone.push(.end, 39)
        #expect(phone.kit.shown == ["Ada Okafor"] && phone.kit.rooms == [5] && phone.kit.has.isEmpty)
        phone.push(.ring, 40)
        phone.push(.ring, 40)
        phone.push(.ring, 41, from: "Another")
        phone.desk.pushed(nil)
        #expect(phone.kit.shown == ["Ada Okafor", "Ada"] && phone.app.incoming?.callId == 40)
        phone.push(.end, 40)
        #expect(phone.app.incoming == nil && phone.kit.has.isEmpty)
        // A ring its own end overtook.
        phone.push(.ring, 40)
        #expect(phone.app.incoming == nil && phone.kit.has.isEmpty)
    }

    /// A call of another account's (somebody whose session goes on on
    /// Hearth after a sign-out made offline) is none of this phone's: it is
    /// shown for the moment iOS insists on, and never rings.
    @Test func anotherAccountsCallDoesNotRing() async throws {
        let payload = { (account: String) in
            #"{"aps":{},\#(account)"call":{"room":5,"call":40,"caller":"Ada","video":false,"state":"ring"}}"#
        }
        #expect(CoreTalk.pushedCall(payload: payload(#""account":8,"#), kept: Self.seven) == nil)
        #expect(CoreTalk.pushedCall(payload: payload(#""account":7,"#), kept: .nobody) == nil)
        #expect(CoreTalk.pushedCall(payload: payload(#""account":7,"#), kept: Self.seven)?.callId == 40)
        // A Hearth from before pushes named their account.
        #expect(CoreTalk.pushedCall(payload: payload(""), kept: Self.seven)?.callId == 40)
        let phone = Phone()
        phone.desk.pushed(CoreTalk.pushedCall(payload: payload(#""account":8,"#), kept: Self.seven))
        #expect(phone.kit.shown.count == 1 && phone.kit.has.isEmpty && phone.app.incoming == nil)
    }

    /// The account with the id 7, as the secret store keeps it.
    private static let seven = KeptAccount.kept(
        account: ##"{"user_id":7,"username":"ada","display_name":"Ada","apps":[],"instance_name":"Hearth","primary":"#0066cc"}"##)

    /// An iPhone started again and not unlocked yet cannot read who is
    /// signed in: a call rings, as the phone is its owner's.
    @Test func aCallRingsWhileTheAccountCannotBeRead() async throws {
        let payload = #"{"aps":{},"account":7,"call":{"room":5,"call":40,"caller":"Ada","video":false,"state":"ring"}}"#
        let phone = Phone()
        phone.desk.pushed(CoreTalk.pushedCall(payload: payload, kept: .unreadable))
        #expect(phone.kit.has.count == 1 && phone.kit.ended.isEmpty && phone.app.incoming?.callId == 40)
    }

    /// What the Phone app's Recents keeps: a group by the chat's name,
    /// whoever called; a call this phone never heard ring by its chat; the
    /// app's own name only for a chat it does not know.
    @Test func recentsNamesTheChat() async throws {
        let phone = Phone()
        phone.desk.pushed(PushedCall(roomId: 1, callId: 50, callerName: "Mum", video: false, state: .ring))
        #expect(phone.kit.shown == ["Family"] && phone.kit.rooms == [1])
        phone.desk.pushed(PushedCall(roomId: 1, callId: 50, callerName: "", video: false, state: .end))
        #expect(phone.kit.shown == ["Family"] && phone.kit.has.isEmpty)
        phone.desk.pushed(PushedCall(roomId: 2, callId: 51, callerName: "", video: false, state: .answered))
        #expect(phone.kit.shown.last == "Design team" && phone.kit.rooms.last == 2)
        // One's own call, answered from another device: still the chat's.
        phone.desk.pushed(PushedCall(roomId: 5, callId: 53, callerName: "Me", video: false, state: .answered))
        #expect(phone.kit.shown.last == "Ada Okafor" && phone.kit.rooms.last == 5)
        phone.desk.pushed(PushedCall(roomId: 999, callId: 54, callerName: "Ben", video: false, state: .end))
        #expect(phone.kit.shown.last == "Ben" && phone.kit.rooms.last == 999)
        phone.desk.pushed(PushedCall(roomId: 999, callId: 52, callerName: "", video: false, state: .end))
        #expect(phone.kit.shown.last == "Hearth Talk" && phone.kit.rooms.last == 0 && phone.kit.has.isEmpty)
    }

    /// The live stream stops a ring a moment before the push does: the
    /// push still finds the call. Without a push it ends by itself, and a
    /// new ring does not wait for either.
    @Test func aRingStoppedByTheLiveStreamWaitsForItsPush() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        phone.app.ringStopped(40)
        phone.push(.end, 40)
        #expect(phone.kit.shown == ["Ada"] && phone.kit.has.isEmpty)
        phone.push(.ring, 41)
        phone.app.ringStopped(41)
        #expect(!phone.desk.performAnswer(phone.kit.has[0]))
        try await until { phone.kit.has.isEmpty }
        phone.push(.ring, 42)
        phone.app.ringStopped(42)
        phone.push(.ring, 43)
        #expect(phone.app.incoming?.callId == 43 && phone.kit.has.count == 1)
    }

    /// The sound starts only in the session the system activated. What was
    /// published before waits for it; the call does not fail.
    @Test func soundRunsOnlyOnceTheSystemActivatedTheSession() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        // Fulfilled at once: CallKit activates nothing before that.
        #expect(phone.desk.performAnswer(phone.kit.has[0]))
        try await phone.joined(40)
        await phone.sound.ready()
        #expect(await phone.engine.log == ["hold"])
        #expect(phone.media[0].log.first == "connect 40 mic=true cam=false key=32")
        await phone.activate()
        await phone.sound.ready()
        #expect(await phone.engine.log == ["hold", "run"])
        // Another call took the phone's sound, and gave it back.
        await phone.deactivate()
        await phone.activate()
        await phone.sound.ready()
        #expect(await phone.engine.log == ["hold", "run", "stop", "run"])
        #expect(await phone.desk.performEnd(phone.kit.has[0]))
        await phone.sound.ready()
        #expect(await phone.engine.log.last == "stop")
        #expect(phone.kit.ended.isEmpty, "the system ended it and knows")
    }

    @Test func soundThatFailsIsTriedAgainThenSaid() async throws {
        let phone = Phone()
        await phone.engine.fail(1)
        phone.push(.ring, 40)
        await phone.answer()
        try await phone.joined(40)
        await phone.sound.ready()
        #expect(await phone.engine.log == ["hold", "failed", "run"])
        #expect(phone.app.call?.trouble == nil)
        await phone.deactivate()
        await phone.engine.fail(2)
        await phone.activate()
        await phone.sound.ready()
        #expect(phone.app.call?.trouble == .noSound && phone.app.call?.phase == .calling)
        phone.desk.retrySound()
        await phone.sound.ready()
        #expect(await phone.engine.log.last == "run")
        #expect(phone.app.call?.trouble == nil)
        await phone.app.call?.hangUp()
    }

    /// CallKit never activated the session: the app does, after a while.
    @Test func aCallIsNotSilentForWantOfTheSystemsWord() async throws {
        let phone = Phone()
        phone.sound.patience = .milliseconds(30)
        phone.desk.start(roomId: 5, title: "Ada", video: true)
        #expect(phone.desk.performStart(phone.kit.asked[0]))
        for _ in 0..<500 {
            if await phone.engine.log.last == "run" { break }
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(await phone.engine.log == ["hold", "activate", "run"])
        await phone.app.call?.hangUp()
    }

    /// A call that failed is tried again as the same call, and ends by
    /// End when the person gives up.
    @Test func aFailedCallIsTriedAgain() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        phone.talk.refusal = URLError(.networkConnectionLost)
        await phone.answer()
        try await until { phone.app.call?.phase == .ended }
        let failed = try #require(phone.app.call)
        #expect(failed.failed && failed.error == "The call could not connect")
        #expect(phone.kit.ended == [.failed] && !phone.desk.busy)
        phone.talk.refusal = nil
        phone.desk.retry(failed)
        #expect(phone.desk.performStart(phone.kit.asked[0]))
        try await phone.joined(40)
        #expect(phone.app.call !== failed)
        phone.media.last?.changed?(.remote(present: true, video: false))
        #expect(phone.kit.connectedCalls == 1)
        await phone.app.call?.hangUp()
        #expect(phone.kit.has.isEmpty)
    }

    /// Recents says what became of a call: missed, or taken elsewhere.
    @Test func aCallNobodyAnsweredIsAMissedOne() async throws {
        let phone = Phone()
        var missed: [String] = []
        phone.desk.onMissed = { _, name in missed.append(name) }
        phone.push(.ring, 40, from: "Ada")
        phone.push(.answered, 40)
        #expect(phone.kit.ended == [.elsewhere] && missed.isEmpty)
        phone.push(.ring, 41, from: "Ben")
        phone.push(.end, 41)
        #expect(phone.kit.ended.last == .unanswered && missed == ["Ben"])
        // The push knows better than the live stream a moment before it.
        phone.push(.ring, 42, from: "Mum")
        phone.app.ringStopped(42, .unanswered)
        phone.push(.answered, 42)
        #expect(phone.kit.ended.last == .elsewhere && missed == ["Ben"])
        phone.app.ringFor = .milliseconds(30)
        phone.push(.ring, 43, from: "Chidi")
        try await until { missed.last == "Chidi" }
        #expect(phone.kit.has.isEmpty)
    }

    /// An ordinary phone call holds this one: silent, and as it was after.
    @Test func aCallHeldForAnotherComesBackAsItWas() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        await phone.answer()
        try await phone.joined(40)
        await phone.sound.ready()
        #expect(await phone.engine.log.last == "run")
        let id = phone.kit.has[0]
        #expect(await phone.desk.performHold(id, true))
        await phone.deactivate()
        await phone.sound.ready()
        #expect(phone.app.call?.onHold == true && phone.media[0].log.last == "mic false")
        #expect(await phone.engine.log.last == "stop")
        phone.desk.resume()
        #expect(phone.kit.resumed == 1)
        #expect(await phone.desk.performHold(id, false))
        await phone.activate()
        await phone.sound.ready()
        #expect(phone.app.call?.onHold == false && phone.media[0].log.last == "mic true")
        #expect(await phone.engine.log.last == "run")
        #expect(await !phone.desk.performHold(UUID(), true))
        await phone.app.call?.hangUp()
    }

    /// The system's actions name their call; one for another is refused.
    @Test func actionsForAnotherCallChangeNothing() async throws {
        let phone = Phone()
        phone.push(.ring, 40)
        #expect(!phone.desk.performAnswer(UUID()) && !phone.desk.performStart(UUID()))
        #expect(await !phone.desk.performEnd(UUID()))
        #expect(phone.app.incoming?.callId == 40)
        #expect(await phone.desk.performEnd(phone.kit.has[0]))
        #expect(phone.app.incoming == nil && !phone.desk.busy)
    }
}
