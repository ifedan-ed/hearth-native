// Reading what an app hands the share sheet, for both share extensions:
// Hearth's (ShareViewController) and Hearth Talk's (apple/TalkShare). Each
// file is taken as the file the providing app hands over, never as an
// image in memory: an extension has little of it.

import Foundation
import ShareKit
import UniformTypeIdentifiers

/// What was shared, read once: the files staged (each in a folder of its
/// own in the sheet's staging folder, under the name it keeps), the words
/// and the links.
struct SharedItems: Sendable {
    var files: [StagedShare] = []
    var words: [String] = []
    var links: [String] = []
    /// What the sharing app could not hand over (a picture of a web page
    /// or a file in a cloud whose connection was lost): said on the sheet.
    var unread: [SharedKind] = []

    /// The items' providers read in order: a picture, a film or any
    /// other file as its file (the providing app's own format and name),
    /// an address as a link, words as words.
    static func read(typed: [String], providers: Providers, staging: URL?) async -> SharedItems {
        var shared = SharedItems(words: typed)
        let now = Date()
        for p in providers.all {
            guard let found = classify(p) else { continue }
            let (kind, type) = found
            switch kind {
            case .link:
                if let url = try? await p.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL {
                    shared.links.append(url.absoluteString)
                } else {
                    shared.unread.append(kind)
                }
            case .text:
                if let text = try? await p.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String {
                    shared.words.append(text)
                } else {
                    shared.unread.append(kind)
                }
            case .picture, .movie, .file:
                guard let staging else { shared.unread.append(kind); continue }
                let extensions = [type.preferredFilenameExtension].compactMap { $0 } + (type.tags[.filenameExtension] ?? [])
                if let staged = await stage(p, type: type, kind: kind, extensions: extensions, into: staging, at: now) {
                    shared.files.append(staged)
                } else {
                    shared.unread.append(kind)
                }
            }
        }
        return shared
    }

    /// The item's kind and the type it is read as: the first type it
    /// offers that is a film or a picture (Photos offers the original's,
    /// HEIC or JPEG as the camera kept it, before any converted one), else
    /// a web address, else words, else the first type that is a file.
    static func classify(_ p: NSItemProvider) -> (SharedKind, UTType)? {
        let types = p.registeredTypeIdentifiers.compactMap { UTType($0) }
        if let t = types.first(where: { $0.conforms(to: .movie) }) { return (.movie, t) }
        if let t = types.first(where: { $0.conforms(to: .image) }) { return (.picture, t) }
        let fileURL = types.contains { $0.conforms(to: .fileURL) }
        if !fileURL, types.contains(where: { $0.conforms(to: .url) }) { return (.link, .url) }
        if !fileURL, types.contains(where: { $0.conforms(to: .plainText) }) { return (.text, .plainText) }
        if let t = types.first(where: { ($0.conforms(to: .data) || $0.conforms(to: .content)) && !$0.conforms(to: .url) }) {
            return (.file, t)
        }
        return nil
    }

    /// The provider's file moved (a rename on the same volume: no copy,
    /// however large; a copy streamed from disk otherwise) into a new
    /// folder in staging, under its name.
    static func stage(_ p: NSItemProvider, type: UTType, kind: SharedKind, extensions: [String],
                      into staging: URL, at date: Date) async -> StagedShare? {
        let suggested = p.suggestedName
        return await withCheckedContinuation { done in
            p.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
                // The file is the provider's until this returns.
                guard let url else { done.resume(returning: nil); return }
                let name = ShareNames.name(suggested: suggested, extensions: extensions, fileName: url.lastPathComponent,
                                           kind: kind, at: date)
                let folder = staging.appendingPathComponent(UUID().uuidString, isDirectory: true)
                let staged = folder.appendingPathComponent(ShareNames.onDevice(name))
                do {
                    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                    do {
                        try FileManager.default.moveItem(at: url, to: staged)
                    } catch {
                        try FileManager.default.copyItem(at: url, to: staged)
                    }
                    done.resume(returning: StagedShare(file: staged, name: name, kind: kind))
                } catch {
                    try? FileManager.default.removeItem(at: folder)
                    done.resume(returning: nil)
                }
            }
        }
    }
}

/// The items' providers, handed from the main actor to the reading.
/// NSItemProvider is not marked Sendable in the SDK, but Apple's
/// documentation of its loading methods (loadItem(forTypeIdentifier:),
/// loadFileRepresentation(forTypeIdentifier:)) says their completion
/// handlers run on a background queue the system picks: the provider is
/// made to be used off the main thread. The list is a `let`, never
/// changed after it is made.
struct Providers: @unchecked Sendable {
    let all: [NSItemProvider]
    init(_ all: [NSItemProvider]) { self.all = all }
}
