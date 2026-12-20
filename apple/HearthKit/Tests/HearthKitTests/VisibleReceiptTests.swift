import Foundation
import Testing
@testable import TalkKit

@MainActor
struct VisibleReceiptTests {
    @Test func openingAndScrollingOnlyReadsTheVisibleBubble() async throws {
        let talk = FakeTalk(generated: 3, messagesPerRoom: 4, now: talkNow)
        let chat = ChatModel(talk: talk, roomId: 3, time: talkTime, now: { talkNow })
        await chat.opened()
        #expect(try talk.room(id: 3)?.unread == 2)
        let first = try #require(chat.items.first { $0.id == "g3-1" })
        let later = try #require(chat.items.first { $0.id == "g3-3" })
        let day = try #require(chat.items.first)
        #expect(day.visibleSequence(height: 30, exposed: 30, viewport: 300) == nil)
        // The later line is behind the composer. The first is a tall bubble.
        let visible = [first.visibleSequence(height: 840, exposed: 300, viewport: 300),
                       later.visibleSequence(height: 80, exposed: 10, viewport: 300)].compactMap { $0 }.max()
        #expect(visible == 2)
        chat.showing(visible)
        await chat.receipt.task?.value
        #expect(try talk.room(id: 3)?.unread == 1)
        chat.showing(later.visibleSequence(height: 80, exposed: 80, viewport: 300))
        await chat.receipt.task?.value
        #expect(try talk.room(id: 3)?.unread == 0)
        _ = try talk.sendText(roomId: 3, text: "Queued", replyTo: nil)
        chat.reload()
        let pending = try #require(chat.items.last)
        #expect(pending.visibleSequence(height: 80, exposed: 80, viewport: 300) == nil)
    }

    @Test func resumingFetchesThePageMissedDuringAStreamGap() async throws {
        let talk = FakeTalk(generated: 3, messagesPerRoom: 4, now: talkNow)
        let chat = ChatModel(talk: talk, roomId: 3, time: talkTime, now: { talkNow })
        let first = try talk.sendText(roomId: 3, text: "During the gap", replyTo: nil)
        let later = try talk.sendText(roomId: 3, text: "Next", replyTo: nil)
        talk.settle(roomId: 3)
        #expect(!chat.items.contains { $0.id == first.key || $0.id == later.key })
        await chat.resumed()
        #expect(chat.items.suffix(2).map(\.id) == [first.key, later.key])
        #expect(chat.receipt.task == nil)
    }

    @Test func aFailedReceiptRetriesOnRefreshWhileStillVisible() async {
        var asked: [Int64] = []
        let receipt = VisibleReceipt(delay: .zero) { seq in
            asked.append(seq)
            if asked.count <= 3 { throw URLError(.notConnectedToInternet) }
        }
        receipt.show(10)
        await receipt.task?.value
        #expect(asked == [10, 10, 10])
        receipt.refreshed()
        await receipt.task?.value
        receipt.refreshed()
        receipt.show(10)
        await receipt.task?.value
        #expect(asked == [10, 10, 10, 10])
    }

    @Test(.timeLimit(.minutes(1))) func aStreamRestartSupersedesAnInFlightFailure() async {
        var asked: [Int64] = []
        let receipt = VisibleReceipt(delay: .zero) { seq in
            asked.append(seq)
            if asked.count == 1 {
                try? await Task.sleep(for: .seconds(20))
                throw URLError(.timedOut)
            }
        }
        receipt.show(10)
        let slow = receipt.task
        while asked.isEmpty { await Task.yield() }
        receipt.refreshed()
        #expect(slow?.isCancelled == true)
        await slow?.value
        await receipt.task?.value
        #expect(asked == [10, 10])
    }

    @Test(.timeLimit(.minutes(1))) func coveringTheChatCancelsALateFailureAndResumingRetries() async {
        var asked: [Int64] = []
        let receipt = VisibleReceipt(delay: .zero) { seq in
            asked.append(seq)
            if asked.count == 1 { try await Task.sleep(for: .seconds(20)) }
        }
        receipt.show(10)
        let slow = receipt.task
        while asked.isEmpty { await Task.yield() }
        receipt.show(nil)
        #expect(slow?.isCancelled == true)
        await slow?.value
        receipt.refreshed()
        #expect(asked == [10])
        receipt.show(10)
        await receipt.task?.value
        #expect(asked == [10, 10])
    }
}
