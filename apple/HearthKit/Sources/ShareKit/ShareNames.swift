// What the share sheets of both apps take in: an item's kind, the name it
// keeps, and the file kept of it. Apart from HearthKit, as Hearth Talk's
// share extension has no core.

import Foundation

/// What one shared item is, as the share sheet reads its types.
public enum SharedKind: Sendable, Equatable {
    case picture, movie, file, link, text

    /// An item that is a file of its own (uploaded as it is).
    public var isFile: Bool { self == .picture || self == .movie || self == .file }
}

/// The names shared files keep.
public enum ShareNames {
    /// The provider's own name with its type's extension (IMG_0412.HEIC:
    /// Photos' name, in the format the camera kept it), else the file's
    /// own name, else one made of the kind and the time ("Photo
    /// 2026-12-10 14.03.22.heic"), as an item with no name of its own has.
    /// A name the system made up (a temporary copy named by a UUID, as
    /// Photos may hand a video over with no name of its own:
    /// "91638622-C8C2-4FC5-9840-5D9F27CBA7CD.MOV", Maintainer's upload of
    /// 2026-12-11) is no name: the dated one is used, with the file's
    /// extension.
    public static func name(suggested: String?, extensions: [String], fileName: String?, kind: SharedKind,
                            at date: Date, timeZone: TimeZone = .current) -> String {
        if let named = PickedName.name(suggested: suggested, extensions: extensions), !madeUp(named) { return named }
        let file = fileName?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !file.isEmpty, !madeUp(file) {
            return file.replacingOccurrences(of: "/", with: "-")
        }
        let own = (file as NSString).pathExtension
        return dated(kind, ext: own.isEmpty ? extensions.first : own, at: date, timeZone: timeZone)
    }

    /// Whether a file's name was made up by the system: it starts with a
    /// UUID (a temporary copy's name, "<UUID>.MOV" or "<UUID>_L0_001.MOV").
    public static func madeUp(_ fileName: String) -> Bool {
        let stem = (fileName as NSString).deletingPathExtension
        return stem.count >= 36 && UUID(uuidString: String(stem.prefix(36))) != nil
    }

    /// "Photo 2026-12-10 14.03.22.heic": the kind and the local time, as
    /// scans and captures are named.
    public static func dated(_ kind: SharedKind, ext: String?, at date: Date, timeZone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let c = calendar.dateComponents([.year, .month, .day, .hour, .minute, .second], from: date)
        let stamp = String(format: "%04d-%02d-%02d %02d.%02d.%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0,
                           c.hour ?? 0, c.minute ?? 0, c.second ?? 0)
        let word = switch kind {
        case .picture: "Photo"
        case .movie: "Video"
        case .text, .link: "Text"
        case .file: "File"
        }
        guard let ext, !ext.isEmpty else { return "\(word) \(stamp)" }
        return "\(word) \(stamp).\(ext)"
    }

    /// The names of one share made distinct, in order: a name met again
    /// becomes "Name (2).ext", "Name (3).ext" (Hearth's own rule for a
    /// taken name), so two items of one share never ask for the same file
    /// (two edited photos both leave Photos as FullSizeRender.jpeg).
    public static func distinct(_ names: [String]) -> [String] {
        var taken = Set<String>()
        return names.map { name in
            var candidate = name
            var n = 2
            while taken.contains(candidate.lowercased()) {
                candidate = numbered(name, n)
                n += 1
            }
            taken.insert(candidate.lowercased())
            return candidate
        }
    }

    /// A name as a file on the device can have it: no path, "File" for none.
    public static func onDevice(_ name: String) -> String {
        let clean = name.replacingOccurrences(of: "/", with: "-").trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? "File" : clean
    }

    /// "Name (n).ext".
    static func numbered(_ name: String, _ n: Int) -> String {
        let ext = (name as NSString).pathExtension
        let stem = ext.isEmpty ? name : String(name.dropLast(ext.count + 1))
        return ext.isEmpty ? "\(stem) (\(n))" : "\(stem) (\(n)).\(ext)"
    }
}

/// A shared file kept in a folder of our own (the sheet's providers lend
/// their files only while they are read), with the name it takes in Hearth.
public struct StagedShare: Equatable, Sendable, Identifiable {
    public let file: URL
    public var name: String
    public let kind: SharedKind
    public var id: URL { file }

    public init(file: URL, name: String, kind: SharedKind) {
        self.file = file
        self.name = name
        self.kind = kind
    }
}
