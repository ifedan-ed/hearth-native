// The menu of Hearth's icon held on the Home Screen: Upload files, Upload
// photos and Scan, always there (the app's Info.plist lists them), and
// the newest file, put there by the running app and removed at sign-out
// and by the wipe. This is the part without the system: the items, what
// each opens, and keeping the file in step with the device's lists. The
// system's side is SharedUI/HomeScreenMenu.swift.

import Foundation
import HearthCore

/// One item of the menu that the app puts there, and any item the person
/// picks.
public struct HomeMenuItem: Equatable, Sendable {
    /// Which action it is.
    public let type: String
    public let title: String
    /// Its picture's name in the app's own set.
    public let icon: String
    /// What it opens (a file's path, a chat's number); nil for an action.
    public let value: String?

    public init(type: String, title: String = "", icon: String = "", value: String? = nil) {
        self.type = type
        self.title = title
        self.icon = icon
        self.value = value
    }
}

/// Hearth's menu.
public enum HomeMenu {
    // The three of Info.plist (HomeMenuTests holds them together).
    public static let uploadFiles = "com.danvics.hearth.upload-files"
    public static let uploadPhotos = "com.danvics.hearth.upload-photos"
    public static let scan = "com.danvics.hearth.scan"
    /// The newest file.
    public static let openFile = "com.danvics.hearth.open-file"

    /// How many of the recent list are looked through for the newest
    /// file (folders are in it too).
    private static let looked = 20

    /// Where a picked item leads; nil for one this build does not know.
    public static func route(_ item: HomeMenuItem) -> LinkRoute? {
        switch item.type {
        case uploadFiles: .upload(photos: false)
        case uploadPhotos: .upload(photos: true)
        case scan: .scan
        case openFile: item.value.map(LinkRoute.file)
        default: nil
        }
    }

    /// The items the app adds: the newest file on the device. One: the
    /// system shows four in all, the three fixed ones first.
    public static func items(core: any HearthProtocol) -> [HomeMenuItem] {
        RecentFile.newest(core: core, limit: looked).prefix(1).map {
            HomeMenuItem(type: openFile, title: $0.name, icon: "ic_file", value: $0.path)
        }
    }
}

/// Keeps the menu's newest file in step with the device's lists: read
/// from the core's store off the main thread once changes have settled,
/// given to the system only when it is another.
@MainActor
public final class HomeMenuFollower {
    private let core: any HearthProtocol
    private let settle: Duration
    private let give: ([HomeMenuItem]) -> Void
    private var waiting: Task<Void, Never>?
    /// What the system was last given; nil: not known (the app has just
    /// started).
    private var given: [HomeMenuItem]?

    public init(core: any HearthProtocol, settle: Duration = .seconds(2), give: @escaping ([HomeMenuItem]) -> Void) {
        self.core = core
        self.settle = settle
        self.give = give
    }

    /// The device's lists may have changed.
    public func changed() {
        waiting?.cancel()
        waiting = Task { [weak self, core, settle] in
            try? await Task.sleep(for: settle)
            guard !Task.isCancelled else { return }
            let items = await Self.read(core)
            // Cleared meanwhile: what was read is the last account's.
            guard !Task.isCancelled else { return }
            self?.set(items)
        }
    }

    /// Signed out: nothing of the account stays in the menu.
    public func clear() {
        waiting?.cancel()
        waiting = nil
        set([])
    }

    private func set(_ items: [HomeMenuItem]) {
        guard items != given else { return }
        given = items
        give(items)
    }

    nonisolated private static func read(_ core: any HearthProtocol) async -> [HomeMenuItem] {
        HomeMenu.items(core: core)
    }
}
