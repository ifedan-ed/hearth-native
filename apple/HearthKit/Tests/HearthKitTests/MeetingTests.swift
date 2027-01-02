// A Talk meeting joined from its link (TalkKit's MeetingModel): a guest's
// name, the lobby's knock asked again until someone lets them in, the call
// connected; turned away; the organiser letting someone in and ending it
// for everyone. Over a stand-in meeting and call.

import Foundation
import HearthCore
import Testing
@testable import TalkKit

/// A meeting whose call answers as the test says, counting the knocks.
final class StandInMeeting: TalkMeetingProtocol, @unchecked Sendable {
    var current: MeetingInfo
    var answers: [MeetingCallState]
    var knocks = 0
    var decided: ([Int64], Bool)?
    var left: Int64 = 0
    var ended = false
    /// Hearth's answer to End for everyone in the call; the calls ended.
    var mayEndCall = true
    var callsEnded: [Int64] = []
    /// What ending it fails with, when the test says so.
    var endFails: CoreError?
    /// What Admit, Deny and the door fail with.
    var decideFails: CoreError?

    init(_ info: MeetingInfo, answers: [MeetingCallState]) {
        current = info
        self.answers = answers
    }

    func guestToken() -> String? { nil }
    func info() async throws -> MeetingInfo { current }
    func joinAsGuest(name: String) async throws -> MeetingInfo {
        current.me = name
        return current
    }
    func call(video: Bool) async throws -> MeetingCallState {
        knocks += 1
        return answers.removeFirst()
    }
    func leave(callId: Int64) async throws { left = callId }
    func decide(who: [Int64], admit: Bool) async throws -> MeetingInfo {
        if let decideFails { throw decideFails }
        decided = (who, admit)
        current.waiting = []
        return current
    }
    func setDoor(open: Bool) async throws -> MeetingInfo {
        if let decideFails { throw decideFails }
        current.door = open
        return current
    }
    func end() async throws {
        if let endFails { throw endFails }
        ended = true
    }
    func endCall(callId: Int64) async throws -> Bool {
        if let endFails { throw endFails }
        if mayEndCall { callsEnded.append(callId) }
        return mayEndCall
    }
}

@MainActor
final class StandInMedia: MeetingMedia {
    var connected: String?
    var leaves = 0
    var lost: (@MainActor () async -> Void)?
    var chat: [MeetChatLine] = []
    var unread = 0
    /// What happens while the call is still being joined.
    var connecting: (@MainActor () async -> Void)?
    /// What the others hear and see, turned on as the call is joined.
    private(set) var heard = false
    private(set) var seen = false
    func connect(url: String, token: String, video: Bool) async throws {
        connected = token
        await connecting?()
        heard = true
        seen = video
    }
    /// False: the microphone and the camera stay on whatever they are asked.
    var turnsOff = true
    func setMicrophone(_ on: Bool) async -> Bool {
        heard = on || !turnsOff
        return heard
    }
    func setCamera(_ on: Bool) async -> Bool {
        seen = on || !turnsOff
        return seen
    }
    func leave() async { leaves += 1 }
    func say(_ text: String) async -> Bool { true }
    func chatSeen(_ open: Bool) {}
}

func meetingInfo(me: String = "", lobby: String = "ask", admits: Bool = false, waiting: [MeetingWaiter] = [],
                 organising: Bool = false, webPage: String? = nil) -> MeetingInfo {
    MeetingInfo(title: "Weekly planning", organiser: "Demo Person", startsAtMs: 0, endsAtMs: nil, ended: false,
                organising: organising, me: me, calls: true, callId: nil, inCall: 0, door: false, lobby: lobby,
                admits: admits, waiting: waiting, webPage: webPage)
}

@MainActor
struct MeetingModelTests {
    @Test func aGuestNamesThemselvesWaitsAndIsLetIn() async throws {
        let meeting = StandInMeeting(meetingInfo(), answers: [.waiting, .joined(callId: 900, url: "wss://lk", token: "t-1")])
        let media = StandInMedia()
        let model = MeetingModel(meeting: meeting, media: media, every: .milliseconds(50))
        await model.load()
        #expect(model.stage == .name)
        model.name = "Ada Visitor"
        await model.continueAsGuest()
        #expect(model.stage == .ready)
        await model.join(video: false)
        #expect(model.stage == .waiting)
        for _ in 0..<100 where model.stage == .waiting { try await Task.sleep(for: .milliseconds(20)) }
        #expect(model.stage == .inCall(callId: 900))
        #expect(meeting.knocks == 2 && media.connected == "t-1")
        await model.leave()
        #expect(meeting.left == 900 && model.stage == .left)
    }

    /// Held on another service: the browser's, with no name asked here.
    @Test func anotherServicesMeetingIsTheBrowsers() async throws {
        let page = "https://hearth.example/meet/x"
        let meeting = StandInMeeting(meetingInfo(webPage: page), answers: [])
        let model = MeetingModel(meeting: meeting, media: StandInMedia())
        await model.load()
        #expect(model.stage == .elsewhere(URL(string: page)!) && meeting.knocks == 0)
    }

    /// The room closed from the other side: said to be over when the
    /// meeting ended, offered again when only its call did.
    @Test func aCallClosedFromTheOtherSideDoesNotStayOn() async {
        for over in [true, false] {
            let meeting = StandInMeeting(meetingInfo(me: "Bo", lobby: ""), answers: [.joined(callId: 900, url: "wss://lk", token: "t-1")])
            let media = StandInMedia()
            let model = MeetingModel(meeting: meeting, media: media)
            await model.load()
            await model.join(video: false)
            #expect(model.stage == .inCall(callId: 900) && !model.callOver)
            meeting.current.ended = over
            await media.lost?()
            #expect(model.stage == (over ? .gone("This meeting has ended") : .ready) && model.callOver)
        }
    }

    @Test func turnedAwayIsSaid() async {
        let model = MeetingModel(meeting: StandInMeeting(meetingInfo(me: "Bo"), answers: [.turnedAway]), media: StandInMedia())
        await model.load()
        await model.join(video: true)
        #expect(model.stage == .turnedAway)
    }

    @Test func theOrganiserLetsPeopleInAndEndsItForEveryone() async {
        let meeting = StandInMeeting(meetingInfo(me: "Demo Person", lobby: "", admits: true,
                                                 waiting: [MeetingWaiter(who: -1, name: "Ada Visitor")], organising: true),
                                     answers: [.joined(callId: 900, url: "wss://lk", token: "t-demo")])
        let media = StandInMedia()
        let model = MeetingModel(meeting: meeting, media: media)
        await model.load()
        await model.join(video: true)
        #expect(model.info?.waiting.map(\.name) == ["Ada Visitor"])
        await model.admit([-1], true)
        #expect(meeting.decided?.0 == [-1] && meeting.decided?.1 == true)
        #expect(model.info?.waiting.isEmpty == true)
        await model.leave(endForEveryone: true)
        #expect(meeting.ended && media.leaves == 1)
    }

    /// One of the event's Hearth people (not the organiser) ends the call
    /// for everyone: the call's own end, not the meeting's; refused, they
    /// stay in the call and the choice goes.
    @Test func anInviteeEndsTheCallForEveryoneOrIsRefused() async {
        let meeting = StandInMeeting(meetingInfo(me: "Ben", lobby: "", admits: true),
                                     answers: [.joined(callId: 901, url: "wss://lk", token: "t-ben")])
        let model = MeetingModel(meeting: meeting, media: StandInMedia(), every: .seconds(60))
        await model.load()
        await model.join(video: false)
        await model.leave(endForEveryone: true)
        #expect(meeting.callsEnded == [901] && !meeting.ended && model.stage == .left)

        let refused = StandInMeeting(meetingInfo(me: "Ben", lobby: "", admits: true),
                                     answers: [.joined(callId: 901, url: "wss://lk", token: "t-ben")])
        refused.mayEndCall = false
        let stays = MeetingModel(meeting: refused, media: StandInMedia(), every: .seconds(60))
        await stays.load()
        await stays.join(video: false)
        await stays.leave(endForEveryone: true)
        #expect(stays.stage == .inCall(callId: 901) && stays.endRefused)
    }

    /// Admit, Deny and the door that Hearth did not do are said; who waits
    /// and the switch stay as they were, for another try.
    @Test func whatHearthDidNotDoAtTheDoorIsSaid() async {
        let meeting = StandInMeeting(meetingInfo(me: "Demo Person", lobby: "", admits: true,
                                                 waiting: [MeetingWaiter(who: -1, name: "Ada Visitor")], organising: true),
                                     answers: [.joined(callId: 900, url: "wss://lk", token: "t-demo")])
        let m = MeetingModel(meeting: meeting, media: StandInMedia(), every: .seconds(60))
        await m.load()
        await m.join(video: false)
        for admit in [true, false] {
            meeting.decideFails = .Offline
            await m.admit([-1], admit)
            #expect(m.error != nil && m.info?.waiting.map(\.name) == ["Ada Visitor"])
            await m.setDoor(true)
            #expect(m.error != nil && m.info?.door == false)
            meeting.decideFails = nil
            await m.setDoor(false)
            #expect(m.error == nil)
        }
        await m.setDoor(true)
        #expect(m.error == nil && m.info?.door == true)
    }

    /// A microphone that could not be turned off is shown on, and said.
    @Test func aMuteThatFailedIsNotShownAsMuted() async {
        let media = StandInMedia()
        media.turnsOff = false
        let m = MeetingModel(meeting: StandInMeeting(meetingInfo(me: "Bo", lobby: ""),
                                                     answers: [.joined(callId: 900, url: "wss://lk", token: "t-1")]), media: media)
        await m.load()
        await m.join(video: false)
        await m.toggleMicrophone()
        #expect(m.microphone && m.error == "Could not mute")
        media.turnsOff = true
        await m.toggleMicrophone()
        #expect(!m.microphone && m.error == nil)
    }

    /// Muted and the camera off while still coming in: neither is heard or
    /// seen after, as the screen shows.
    @Test func whatIsTurnedOffWhileComingInStaysOff() async {
        let media = StandInMedia()
        let m = MeetingModel(meeting: StandInMeeting(meetingInfo(me: "Bo", lobby: ""),
                                                     answers: [.joined(callId: 900, url: "wss://lk", token: "t-1")]), media: media)
        media.connecting = { [weak m] in
            await m?.toggleMicrophone()
            await m?.toggleCamera()
        }
        await m.load()
        await m.join(video: true)
        #expect(!m.microphone && !media.heard)
        #expect(!m.camera && !media.seen)
    }

    /// The same for the camera.
    @Test func aCameraThatDidNotTurnOffIsNotShownAsOff() async {
        let media = StandInMedia()
        media.turnsOff = false
        let m = MeetingModel(meeting: StandInMeeting(meetingInfo(me: "Bo", lobby: ""),
                                                     answers: [.joined(callId: 900, url: "wss://lk", token: "t-1")]), media: media)
        await m.load()
        await m.join(video: true)
        await m.toggleCamera()
        #expect(m.camera && m.error == "Could not turn the camera off")
        media.turnsOff = true
        await m.toggleCamera()
        #expect(!m.camera && m.error == nil)
    }

    /// End for everyone that did not reach Hearth: still in the call, and
    /// told, for the organiser and for the event's other people.
    @Test func anEndThatFailedIsNotShownAsEnded() async {
        for organising in [true, false] {
            let meeting = StandInMeeting(meetingInfo(me: "Demo Person", lobby: "", admits: true, organising: organising),
                                         answers: [.joined(callId: 900, url: "wss://lk", token: "t-1")])
            meeting.endFails = .Offline
            let media = StandInMedia()
            let m = MeetingModel(meeting: meeting, media: media)
            await m.load()
            await m.join(video: false)
            await m.leave(endForEveryone: true)
            #expect(m.stage == .inCall(callId: 900) && m.error != nil && media.leaves == 0 && !m.endRefused)
            meeting.endFails = nil
            await m.leave(endForEveryone: true)
            #expect(m.stage == .left)
        }
    }
}
