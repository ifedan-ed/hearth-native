// Paths as the service reports them (names joined by "/", from the synced
// folder) and as the panel shows them: the item's name, the folder it is
// in, the file on this computer.

import Foundation
import HearthDesktop

public enum SyncPaths {
    /// The last name of `path`.
    public static func name(_ path: String) -> String {
        path.split(separator: "/").last.map(String.init) ?? path
    }

    /// The folder `path` is in: its parent's name, or the synced folder's
    /// own name (`root`) for an item at its top.
    public static func folderName(_ path: String, root: String) -> String {
        let parts = path.split(separator: "/")
        guard parts.count > 1 else { return name(root) }
        return String(parts[parts.count - 2])
    }

    /// The item on this computer.
    public static func url(_ path: String, in account: Account) -> URL {
        URL(fileURLWithPath: account.folder, isDirectory: true).appending(path: path)
    }

    /// The synced folder a new account is offered: Hearth in the person's
    /// home folder (`home`, the real one, not a sandbox's).
    public static func defaultFolder(home: String) -> String {
        URL(fileURLWithPath: home, isDirectory: true).appending(path: "Hearth").path
    }

    /// The folder as the sign-in shows it: the home folder written as ~.
    public static func shown(_ folder: String, home: String) -> String {
        let home = home.hasSuffix("/") ? String(home.dropLast()) : home
        if folder == home { return "~" }
        return folder.hasPrefix(home + "/") ? "~" + folder.dropFirst(home.count) : folder
    }
}
