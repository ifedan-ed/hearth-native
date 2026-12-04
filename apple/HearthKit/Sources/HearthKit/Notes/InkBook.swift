// A drawing's strokes between the system's canvas and Hearth's file: which
// of the canvas's strokes is which of Hearth's (by id), and which were
// added and erased since the last save, so a save merges by stroke id with
// what another device drew meanwhile (the core's notes_save_ink).
//
// Hearth never changes a stroke in place (the web's ink.ts): a stroke the
// eraser cut or the lasso moved is a new stroke with a new id, and the old
// one is erased. The canvas (PencilKit) has no ids; it hands back its
// strokes as values. Each is known by a key (PencilKit's per-stroke random
// seed, which the app sets from the id when it draws Hearth's strokes) and
// a fingerprint of its shape (points, size, ink). A stroke whose key and
// fingerprint match one already known keeps that id; anything else is new.

import Foundation
import HearthCore

/// One stroke as the canvas holds it, reduced to what identifies it.
public struct CanvasStroke: Sendable, Equatable {
    /// The canvas's own key for it (PencilKit's random seed).
    public let key: UInt32
    /// Its shape's fingerprint (changes when the stroke does).
    public let fingerprint: Int
    public init(key: UInt32, fingerprint: Int) {
        self.key = key
        self.fingerprint = fingerprint
    }
}

/// The ids of a drawing's strokes as the canvas changes them.
public struct InkBook: Sendable {
    /// What a known stroke was when it got its id.
    private struct Known: Sendable {
        let id: String
        let fingerprint: Int
    }

    private var known: [UInt32: [Known]] = [:]
    /// The ids in the file as last read or written.
    private var saved: Set<String> = []
    private let mint: @Sendable () -> String

    /// `mint` makes a new stroke id (the core's ink_stroke_id).
    public init(mint: @escaping @Sendable () -> String) {
        self.mint = mint
    }

    /// The key the canvas is given for a stroke of Hearth's: its id's
    /// first eight hex digits (any 32-bit value is a valid seed).
    public static func key(of id: String) -> UInt32 {
        UInt32(id.prefix(8), radix: 16) ?? UInt32(truncatingIfNeeded: id.hashValue)
    }

    /// The drawing as read from (or written to) the file: these strokes,
    /// in this order, are the canvas's now.
    public mutating func loaded(_ strokes: [(id: String, stroke: CanvasStroke)]) {
        known = [:]
        for s in strokes {
            known[s.stroke.key, default: []].append(Known(id: s.id, fingerprint: s.stroke.fingerprint))
        }
        saved = Set(strokes.map(\.id))
    }

    /// The canvas's strokes now, with an id each: the id they had when
    /// unchanged, a new one when drawn or changed.
    public mutating func ids(for strokes: [CanvasStroke]) -> [String] {
        var used: Set<String> = []
        var out: [String] = []
        out.reserveCapacity(strokes.count)
        for s in strokes {
            if let k = known[s.key]?.first(where: { $0.fingerprint == s.fingerprint && !used.contains($0.id) }) {
                out.append(k.id)
                used.insert(k.id)
            } else {
                let id = mint()
                known[s.key, default: []].append(Known(id: id, fingerprint: s.fingerprint))
                out.append(id)
                used.insert(id)
            }
        }
        return out
    }

    /// What changed since the drawing was loaded or saved, given the ids
    /// the canvas holds now.
    public func changes(_ ids: [String]) -> (added: [String], erased: [String]) {
        let now = Set(ids)
        return (ids.filter { !saved.contains($0) }, saved.subtracting(now).sorted())
    }
}

/// Pressure and width between a canvas and Hearth's strokes.
public enum InkUnits {
    /// The pressure a finger's (or a mouse's) stroke has throughout: the
    /// web reads 0.5 everywhere as "no real pressure" and thins such a
    /// stroke by its speed instead.
    public static let fingerPressure = 0.5

    /// A pen's pressure from the system's force (Apple Pencil reports up
    /// to about 4.17), kept above a light touch.
    public static func pressure(force: Double, maximum: Double = 4.1667) -> Double {
        guard maximum > 0 else { return fingerPressure }
        let p = (force / maximum * 100).rounded() / 100
        // 0.5 exactly means "no pressure" to the web: never written for a pen.
        let kept = min(1, max(0.05, p))
        return kept == fingerPressure ? 0.51 : kept
    }

    /// A drawing's height after strokes reach `bottom` (units): the block
    /// grows to keep a margin under the lowest stroke, never shrinks.
    public static func grownHeight(_ height: Double, bottom: Double, margin: Double = 80) -> Double {
        max(height, (bottom + margin).rounded(.up))
    }
}
