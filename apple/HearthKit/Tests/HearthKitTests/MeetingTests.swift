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
        decided = (who, admit)
        current.waiting = []
        return current
    }
    func setDoor(open: Bool) async throws -> MeetingInfo {
        current.door = open
        return current
    }
    func end() async throws { ended = true }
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
                 organising: Bool = false) -> MeetingInfo {
    MeetingInfo(title: "Weekly planning", organiser: "Demo Person", startsAtMs: 0, endsAtMs: nil, ended: false,
                organising: organising, me: me, calls: true, callId: nil, inCall: 0, door: false, lobby: lobby,
                admits: admits, waiting: waiting)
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
}
