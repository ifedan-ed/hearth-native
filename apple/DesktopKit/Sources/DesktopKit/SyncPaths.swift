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
    /// home folder, "Hearth 2" and on while another account has it.
    public static func defaultFolder(home: String, taken: [String]) -> String {
        let home = URL(fileURLWithPath: home, isDirectory: true)
        var n = 1
        while true {
            let folder = home.appending(path: n == 1 ? "Hearth" : "Hearth \(n)").path
            if !taken.contains(folder) { return folder }
            n += 1
        }
    }

    /// A server's address as the panel and Settings show it.
    public static func server(_ origin: String) -> String { serverShown(origin: origin) }

    /// The folder as the sign-in shows it: the home folder written as ~.
    public static func shown(_ folder: String, home: String) -> String {
        let home = home.hasSuffix("/") ? String(home.dropLast()) : home
        if folder == home { return "~" }
        return folder.hasPrefix(home + "/") ? "~" + folder.dropFirst(home.count) : folder
    }
}
