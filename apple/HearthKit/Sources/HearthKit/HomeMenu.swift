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

/// Keeps the menu's newest file in step with the device's lists.
public typealias HomeMenuFollower = RecentFollower<[HomeMenuItem]>

extension RecentFollower where Shown == [HomeMenuItem] {
    public convenience init(core: any HearthProtocol, settle: Duration = .seconds(2), give: @escaping ([HomeMenuItem]) -> Void) {
        self.init(none: [], settle: settle, read: { HomeMenu.items(core: core) }, give: give)
    }
}
