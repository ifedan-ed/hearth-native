// What Hearth's widget shows, left for it by the app: the newest files'
// names, in one small file of the App Group's container. The widget has
// neither the core nor the session: iOS gives it little memory and little
// time. The app writes the file as its lists change (HearthKit's
// GlanceReading) and removes it at sign-out and by the wipe.

import Foundation

/// The newest files, as the widget lists them.
public struct Glance: Codable, Equatable, Sendable {
    /// One file.
    public struct File: Codable, Equatable, Sendable, Identifiable {
        /// Its path in the person's tree.
        public let path: String
        public let name: String
        /// The folder that holds it, by name.
        public let folder: String
        public let kind: FileKindMark
        public var id: String { path }

        public init(path: String, name: String, folder: String, kind: FileKindMark) {
            self.path = path
            self.name = name
            self.folder = folder
            self.kind = kind
        }

        /// The link that opens it in Hearth (LinkRouter's own scheme).
        public var link: URL? {
            // Every sign of a name that a link could read as its own is
            // written as its number.
            let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")
            let names = path.split(separator: "/").compactMap { $0.addingPercentEncoding(withAllowedCharacters: plain) }
            return URL(string: "hearth:///file/" + names.joined(separator: "/"))
        }
    }

    /// Newest first.
    public let files: [File]

    /// How many the widget has room for.
    public static let most = 4

    public init(files: [File]) {
        self.files = files
    }

    /// Its file in the App Group's container.
    private static func file(in container: URL) -> URL {
        container.appending(path: "Library/Application Support/glance.json")
    }

    /// What the app left; nil when nobody is signed in, or before the
    /// app's first start.
    public static func read(in container: URL) -> Glance? {
        guard let data = try? Data(contentsOf: file(in: container)) else { return nil }
        return try? JSONDecoder().decode(Glance.self, from: data)
    }

    /// Leaves `glance` for the widget; nil removes what was there.
    public static func write(_ glance: Glance?, in container: URL) throws {
        var file = file(in: container)
        guard let glance else {
            if FileManager.default.fileExists(atPath: file.path) { try FileManager.default.removeItem(at: file) }
            return
        }
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        // Readable while the phone is locked, as the widget is drawn then
        // too; never in the device's backups, as the store is not.
        #if canImport(Darwin)
        try JSONEncoder().encode(glance).write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try file.setResourceValues(values)
        #else
        try JSONEncoder().encode(glance).write(to: file, options: .atomic)
        #endif
    }
}
