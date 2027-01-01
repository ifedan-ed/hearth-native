// The whiteboard of the room this device is in: the drawing as the core
// keeps it (CallBoard: the web's elements, its merging and erasing), what
// the person's finger does to it, and the packets both ways.

import Foundation
import HearthCore
import HearthKit
import Observation

/// What a finger does on the board.
public enum BoardTool: String, Sendable, CaseIterable {
    case pen = "freedraw"
    case rectangle, ellipse, diamond, line, arrow
    case text, eraser

    /// Those behind the one shapes button.
    public static let shapes: [BoardTool] = [.rectangle, .ellipse, .diamond, .line, .arrow]
}

@MainActor
@Observable
public final class BoardModel {
    /// The drawing (nil while nobody has opened or drawn on it).
    public private(set) var scene: BoardScene?
    /// What the finger is drawing now.
    public private(set) var drawing: BoardShape?
    /// It is on this screen: from when someone opens it, until the person
    /// goes back to the call, whoever opened it last does (it closes for
    /// everyone), or someone else starts to share a screen.
    public private(set) var isOpen = false
    public var tool = BoardTool.pen
    public var colour = BoardModel.colours[0]
    /// Where words being written go.
    public private(set) var writing: BoardPoint?
    public private(set) var saving = false
    /// How the last Save went, for a moment.
    public private(set) var said: String?

    /// The web's own five for a line.
    public static let colours = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00"]
    /// How often a drawing goes to the room as it is drawn (the web's).
    static let sendEvery = Duration.milliseconds(60)

    /// Sends a packet to the room, or to one in it.
    @ObservationIgnored private let send: @MainActor ([UInt8], String?) async -> Void
    /// Whether this device hands the board to someone who asks.
    @ObservationIgnored private let keeps: @MainActor (String) -> Bool
    @ObservationIgnored private let keep: @MainActor (CallBoard, _ picture: String, _ saved: String?) async throws -> String?
    @ObservationIgnored private var core = CallBoard()
    @ObservationIgnored private var sending: Task<Void, Never>?
    /// Where the board was saved, for the next Save to go over it.
    @ObservationIgnored private var place: String?
    /// Where the finger was last.
    @ObservationIgnored private var last: BoardPoint?
    @ObservationIgnored private var moved = false

    init(send: @escaping @MainActor ([UInt8], String?) async -> Void, keeps: @escaping @MainActor (String) -> Bool,
         keep: @escaping @MainActor (CallBoard, String, String?) async throws -> String?) {
        self.send = send
        self.keeps = keeps
        self.keep = keep
    }

    /// In a room: its board so far is asked of whoever keeps it. Another
    /// room than before (`anew`) has a board of its own.
    func enter(anew: Bool) async {
        if anew {
            stop()
            core = CallBoard()
            place = nil
            last = nil
            scene = nil
            drawing = nil
            writing = nil
            isOpen = false
        }
        await send([UInt8](boardAsk()), nil)
    }

    /// The call is over: nothing more is sent.
    func stop() {
        sending?.cancel()
        sending = nil
    }

    /// A packet from someone in the room.
    func received(_ data: [UInt8], from: String?) {
        let data = Data(data)
        if boardAsked(data: data) {
            guard let from, keeps(from) else { return }
            let packets = core.handover()
            Task { for p in packets { await send([UInt8](p), from) } }
        } else if core.take(data: data) {
            show()
        }
    }

    /// The board as it is now: opened for everyone it comes up here too,
    /// closed for everyone it goes.
    private func show() {
        let before = scene?.shown == true
        let now = core.scene()
        scene = now
        if now.shown && !before { isOpen = true }
        if before && !now.shown { hide() }
    }

    /// The person opens the board: for everyone, when nobody had.
    public func open() {
        if let packet = core.open() { Task { await send([UInt8](packet), nil) } }
        show()
        isOpen = true
    }

    /// Back to the call: for everyone when this device opened the board
    /// last, else the board goes on without this screen.
    public func close() {
        hide()
        guard let packet = core.closeForAll() else { return }
        scene = core.scene()
        Task { await send([UInt8](packet), nil) }
    }

    /// Off this screen alone, nobody told; its button brings it back.
    func hide() {
        up()
        isOpen = false
        writing = nil
    }

    public func down(_ at: BoardPoint) {
        last = at
        moved = false
        if tool != .text && tool != .eraser { core.begin(kind: tool.rawValue, colour: colour, at: at) }
    }

    /// The finger moved through these points; `reach` is half the eraser.
    public func move(_ through: [BoardPoint], reach: Double) {
        guard let from = last, let to = through.last else { return }
        last = to
        moved = true
        switch tool {
        case .text: break
        case .eraser:
            var at = from
            var gone = false
            for p in through {
                if core.erase(from: at, to: p, reach: reach) { gone = true }
                at = p
            }
            if gone { changed() }
        default:
            drawing = core.extend(through: through)
            flush()
        }
    }

    public func up(reach: Double = 0) {
        guard let at = last else { return }
        last = nil
        switch tool {
        case .text: if !moved { writing = at }
        case .eraser: if !moved && core.erase(from: at, to: at, reach: reach) { changed() }
        default:
            core.finish()
            changed()
        }
    }

    /// A second finger came down: what the first began was no drawing.
    public func cancel() {
        last = nil
        core.cancel()
        changed()
    }

    /// The words written where the person touched; none puts nothing there.
    public func write(_ words: String) {
        guard let at = writing else { return }
        writing = nil
        if core.write(words: words, colour: colour, at: at) { changed() }
    }

    /// Keeps the board in the chat; `picture` draws it into a PNG file.
    public func save(_ picture: @MainActor (BoardScene) throws -> URL) async {
        guard !saving else { return }
        saving = true
        said = nil
        let board = core, before = place
        do {
            let file = try picture(board.scene())
            defer { try? FileManager.default.removeItem(at: file) }
            let now = try await keep(board, file.path, before)
            if board === core { place = now }
            said = before == nil ? "Whiteboard saved to the chat" : "Whiteboard saved"
        } catch {
            said = "The whiteboard could not be saved"
        }
        saving = false
        let words = said
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(3))
            if let self, !self.saving, self.said == words { self.said = nil }
        }
    }

    private func changed() {
        scene = core.scene()
        drawing = nil
        flush()
    }

    /// What changed goes to the room, at most every ``sendEvery``: a stroke
    /// shows on the others' screens as it is drawn. One sender, so the
    /// packets go in order.
    private func flush() {
        guard sending == nil else { return }
        sending = Task { [weak self] in
            while true {
                try? await Task.sleep(for: Self.sendEvery)
                guard !Task.isCancelled, let self else { return }
                let packets = self.core.outgoing()
                if packets.isEmpty { break }
                for p in packets { await self.send([UInt8](p), nil) }
            }
            self?.sending = nil
        }
    }
}
