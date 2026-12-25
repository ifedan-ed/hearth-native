// A chat's details (the web's Chat details): Mute (Hearth keeps it for the
// person, on every device), a group's name, description and picture, its
// members (Add people; Remove for its owner; Leave), and the photos and
// videos, files and voice messages sent in it, from Hearth.

import Foundation
import HearthKit
import Observation

@MainActor
@Observable
public final class DetailsModel {
    public let roomId: Int64
    public private(set) var chat: Chat?
    public private(set) var members: [ChatMember] = []
    public private(set) var kind: ChatMediaKind = .media
    public private(set) var media: [ChatMessage] = []
    public private(set) var error: String?
    /// The signed-in person (their own row is never offered Remove).
    public let me: Int64

    @ObservationIgnored private let talk: any TalkService

    public init(talk: any TalkService, roomId: Int64) {
        self.talk = talk
        self.roomId = roomId
        me = talk.me()
        chat = try? talk.room(id: roomId)
    }

    /// The person is the chat's owner (may take people out).
    public var owning: Bool { members.contains { $0.userId == me && $0.owner } }

    /// Reads the members and the media shown from Hearth.
    public func load() async {
        await run { self.members = try await self.talk.members(roomId: self.roomId) }
        await show(kind)
    }

    public func show(_ kind: ChatMediaKind) async {
        self.kind = kind
        media = []
        await run { self.media = try await self.talk.media(roomId: self.roomId, kind: kind, beforeSeq: nil) }
    }

    public func setMuted(_ on: Bool) async {
        await run { try await self.talk.setMuted(roomId: self.roomId, on: on) }
    }

    public func setAbout(name: String, description: String) async {
        await run { try await self.talk.setAbout(roomId: self.roomId, name: name, description: description) }
    }

    public func setPicture(path: String?, mime: String) async {
        await run { try await self.talk.setPicture(roomId: self.roomId, path: path, mime: mime) }
    }

    public func add(_ person: Person) async {
        await run {
            try await self.talk.addMembers(roomId: self.roomId, userIds: [person.userId])
            self.members = try await self.talk.members(roomId: self.roomId)
        }
    }

    public func remove(_ member: ChatMember) async {
        await run {
            try await self.talk.removeMember(roomId: self.roomId, userId: member.userId)
            self.members = try await self.talk.members(roomId: self.roomId)
        }
    }

    public func people(_ query: String) async -> [Person] {
        (try? await talk.people(query: query)) ?? []
    }

    public func attachment(_ m: ChatMessage) async throws -> URL {
        try await talk.attachment(roomId: roomId, key: m.key)
    }

    /// Leaves the group; true when it is left.
    public func leave() async -> Bool {
        do {
            try await talk.leave(roomId: roomId)
            return true
        } catch {
            self.error = CoreErrors.message(error)
            return false
        }
    }

    /// Deletes the chat; true when it is gone.
    public func delete(forEveryone: Bool) async -> Bool {
        do {
            try await talk.deleteChat(roomId: roomId, forEveryone: forEveryone)
            return true
        } catch {
            self.error = CoreErrors.message(error)
            return false
        }
    }

    private func run(_ work: @escaping () async throws -> Void) async {
        do {
            try await work()
        } catch {
            self.error = CoreErrors.message(error)
        }
        chat = try? talk.room(id: roomId)
    }
}
