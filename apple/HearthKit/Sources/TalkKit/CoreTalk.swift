// TalkService over the core's Talk (docs/plans/talk-core.md, section 7).
//
// The core's Talk object (Hearth.talk(observer:)) is being built on the
// talk-core branch. Until it is in the core this app links, CoreTalk
// answers from an empty store: the screens draw ("No chats") and every
// action says it is not there yet. When the core's Talk lands, each
// method maps the core's records onto TalkKit's one to one (the names
// were agreed for that) and TalkEvents takes the core's observer calls.

import Foundation
import HearthCore

public final class CoreTalk: TalkService, @unchecked Sendable {
    public let events = TalkEvents()
    private let core: any HearthProtocol

    public init(core: any HearthProtocol) {
        self.core = core
    }

    /// What every action answers until the core's Talk is linked.
    public enum Missing: Error, LocalizedError {
        case notInThisBuild
        public var errorDescription: String? { "Talk is not in this build yet" }
    }

    public func keyState() -> KeyState { .ready }
    public func open() async throws -> KeyState { .ready }
    public func passkeyRequest() throws -> String { throw Missing.notInThisBuild }
    public func unlockWithPasskey(credentialId: String, prfOutput: [UInt8]) async throws -> KeyState { throw Missing.notInThisBuild }
    public func start() {}
    public func stop() {}
    public func rooms() throws -> [Chat] { [] }
    public func room(id: Int64) throws -> Chat? { nil }
    public func searchRooms(query: String) throws -> [Chat] { [] }
    public func unreadTotal() -> UInt32 { 0 }
    public func syncRooms() async throws {}
    public func picture(roomId: Int64) async -> URL? { nil }
    public func messages(roomId: Int64, beforeSeq: Int64?, limit: UInt32) throws -> [ChatMessage] { [] }
    public func syncRoom(roomId: Int64) async throws {}
    public func loadOlder(roomId: Int64) async throws -> Bool { false }
    public func sendText(roomId: Int64, text: String, replyTo: String?) throws -> ChatMessage { throw Missing.notInThisBuild }
    public func sendFile(roomId: Int64, path: String, mime: String, name: String, width: UInt32, height: UInt32,
                         caption: String, replyTo: String?) throws -> ChatMessage { throw Missing.notInThisBuild }
    public func sendVoice(roomId: Int64, path: String, mime: String, durationMs: Int64, waveform: [UInt8]) throws -> ChatMessage {
        throw Missing.notInThisBuild
    }
    public func edit(roomId: Int64, key: String, text: String) throws { throw Missing.notInThisBuild }
    public func react(roomId: Int64, key: String, emoji: String) throws { throw Missing.notInThisBuild }
    public func delete(roomId: Int64, key: String, forEveryone: Bool) throws { throw Missing.notInThisBuild }
    public func retry(roomId: Int64, key: String) throws { throw Missing.notInThisBuild }
    public func discard(roomId: Int64, key: String) throws { throw Missing.notInThisBuild }
    public func forward(roomId: Int64, key: String, to: [Int64]) async throws { throw Missing.notInThisBuild }
    public func markRead(roomId: Int64) async throws {}
    public func typing(roomId: Int64) {}
    public func setPinned(roomId: Int64, on: Bool) async throws { throw Missing.notInThisBuild }
    public func setMuted(roomId: Int64, on: Bool) throws { throw Missing.notInThisBuild }
    public func attachment(roomId: Int64, key: String) async throws -> URL { throw Missing.notInThisBuild }
    public func people(query: String) async throws -> [Person] { [] }
    public func openDirect(userId: Int64) async throws -> Int64 { throw Missing.notInThisBuild }
    public func startCall(roomId: Int64, video: Bool) async throws -> CallTicket { throw Missing.notInThisBuild }
    public func joinCall(roomId: Int64, callId: Int64) async throws -> CallTicket { throw Missing.notInThisBuild }
    public func declineCall(roomId: Int64, callId: Int64) async throws {}
    public func leftCall(callId: Int64) {}
}
