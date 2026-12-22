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
    /// An outside service's answers, and the ids asked for.
    var opens: [MeetingServiceJoin] = []
    var asked: [String] = []
    func openService(service: String) async throws -> MeetingServiceJoin {
        asked.append(service)
        return opens.removeFirst()
    }
    func page() -> String { "https://hearth.example/meet/x" }
    func leave(callId: Int64) async throws { left = callId }
    func decide(who: [Int64], admit: Bool) async throws -> MeetingInfo {
        decided = (who, admit)
        current.waiting = []
        return current
    }
    func setDoor(open: Bool) async throws -> MeetingInfo {
        current.door = open
        return current
    }
    func end() async throws { ended = true }
    func endCall(callId: Int64) async throws -> Bool {
        if mayEndCall { callsEnded.append(callId) }
        return mayEndCall
    }
}

@MainActor
final class StandInMedia: MeetingMedia {
    var connected: String?
    var leaves = 0
    var chat: [MeetChatLine] = []
    var unread = 0
    func connect(url: String, token: String, video: Bool) async throws { connected = token }
    func setMicrophone(_ on: Bool) async {}
    func setCamera(_ on: Bool) async {}
    func leave() async { leaves += 1 }
    func say(_ text: String) async -> Bool { true }
    func chatSeen(_ open: Bool) {}
}

func meetingInfo(me: String = "", lobby: String = "ask", admits: Bool = false, waiting: [MeetingWaiter] = [],
                 organising: Bool = false, service: MeetingService? = nil) -> MeetingInfo {
    MeetingInfo(title: "Weekly planning", organiser: "Demo Person", startsAtMs: 0, endsAtMs: nil, ended: false,
                organising: organising, me: me, calls: true, callId: nil, inCall: 0, door: false, lobby: lobby,
                admits: admits, waiting: waiting, service: service)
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

    /// A meeting on plugNmeet: never Talk's call; the lobby, then the
    /// service's address, only while the page is in front.
    @Test func anOutsideServiceOpensAfterTheLobby() async throws {
        let meeting = StandInMeeting(meetingInfo(me: "Ada", service: MeetingService(id: "plugnmeet", name: "plugNmeet", state: .ready)), answers: [])
        meeting.opens = [.waiting, .open(url: "https://meet.example/?t=1"), .open(url: "https://meet.example/?t=2")]
        let media = StandInMedia()
        let model = MeetingModel(meeting: meeting, media: media, every: .milliseconds(50))
        await model.load()
        await model.join(video: true)
        #expect(model.stage == .waiting)
        model.visible = false
        for _ in 0..<200 where meeting.asked.count < 2 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(model.open == nil, "behind another app nothing opens")
        model.visible = true
        for _ in 0..<200 where model.open == nil { try await Task.sleep(for: .milliseconds(10)) }
        #expect(model.open?.absoluteString == "https://meet.example/?t=2" && model.stage == .ready)
        model.opened()
        #expect(model.open == nil && meeting.knocks == 0 && media.connected == nil)
        #expect(meeting.asked == ["plugnmeet", "plugnmeet", "plugnmeet"])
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
}
