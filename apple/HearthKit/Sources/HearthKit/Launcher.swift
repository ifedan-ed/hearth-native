// The launcher: the account's apps, in Hearth's order.

import Foundation
import HearthCore

/// Where an app of the launcher opens.
public enum AppDestination: Equatable, Sendable {
    /// Native in this app.
    case files
    /// Not native yet: Hearth's web screen at `path`.
    case web(path: String)
}

/// One app of the launcher.
public struct LauncherItem: Identifiable, Equatable, Sendable {
    /// Hearth's id of the app (`files`, `mail`).
    public let id: String
    public let name: String
    public let destination: AppDestination
    /// It can be opened from this build.
    public let available: Bool
}

/// Opens an app that is not native yet as a web screen, signed in with a
/// one-time web ticket from the core. The seam for that work: until an
/// opener is given, those apps are listed but cannot be opened.
@MainActor
public protocol WebScreens {
    func open(path: String) async throws
}

/// The launcher's items for an account.
public enum Launcher {
    /// The apps that are native in this build, by Hearth's id.
    static let native: [String: AppDestination] = ["files": .files]

    public static func items(for account: Account, webScreens: (any WebScreens)?) -> [LauncherItem] {
        account.apps.map { app in
            let destination = native[app.id] ?? .web(path: app.path)
            let available = switch destination {
            case .files: true
            case .web: webScreens != nil
            }
            return LauncherItem(id: app.id, name: app.name, destination: destination, available: available)
        }
    }
}
