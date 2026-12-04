// Settings, Sync: Network (upload and download limits) and General (start
// at login, notifications), kept by the desktop's shared code
// (settings.json in the app's config folder) and the limits sent to every
// account's service.

import Foundation
import HearthDesktop
import Observation

/// The system's login item (the Mac's SMAppService), behind a protocol so
/// the settings' logic is tested without changing the test machine's.
@MainActor
public protocol LoginItem {
    /// Starts the app at login, or no longer.
    func set(_ on: Bool) throws
}

/// One transfer limit as the Network pane edits it.
public struct SyncRate: Equatable, Sendable {
    /// Limited at all.
    public var limited: Bool
    /// KB/s when limited (KiB, as the service counts).
    public var kib: UInt32

    public init(limited: Bool, kib: UInt32) {
        self.limited = limited
        self.kib = kib
    }

    init(_ limit: Limit) {
        switch limit {
        case .none: self.init(limited: false, kib: SyncRate.offered)
        case .rate(let kib): self.init(limited: true, kib: kib)
        }
    }

    /// The rate first offered when a limit is turned on.
    public static let offered: UInt32 = 1024

    /// The service's value; a limit of 0 is none (it would stop transfers,
    /// which is Pause's job).
    var limit: Limit { limited && kib > 0 ? .rate(kibPerSecond: kib) : .none }
}

@MainActor
@Observable
public final class SyncSettingsModel {
    public private(set) var startAtLogin = true
    public private(set) var notifications = true
    public private(set) var upload = SyncRate(.none)
    public private(set) var download = SyncRate(.none)
    public private(set) var failure: String?

    @ObservationIgnored private let desktop: any DesktopProtocol
    @ObservationIgnored private let login: any LoginItem

    public init(desktop: any DesktopProtocol, login: any LoginItem) {
        self.desktop = desktop
        self.login = login
    }

    /// Reads the saved settings.
    public func load() async {
        let desktop = desktop
        do {
            show(try await Blocking.run { try desktop.settings() })
        } catch {
            failure = SyncWords.of(error)
        }
    }

    public func setStartAtLogin(_ on: Bool) async {
        do {
            try login.set(on)
        } catch {
            failure = SyncWords.of(error)
            return
        }
        await save { $0.startAtLogin = on }
    }

    public func setNotifications(_ on: Bool) async {
        await save { $0.notifications = on }
    }

    /// Sets both limits, kept and sent to every account's service.
    public func setLimits(upload: SyncRate, download: SyncRate) async {
        let desktop = desktop
        let (up, down) = (upload.limit, download.limit)
        self.upload = upload
        self.download = download
        do {
            try await Blocking.run { try desktop.setLimits(upload: up, download: down) }
            failure = nil
        } catch {
            failure = SyncWords.of(error)
        }
    }

    private func save(_ change: @escaping @Sendable (inout Settings) -> Void) async {
        let desktop = desktop
        do {
            let saved = try await Blocking.run {
                var s = try desktop.settings()
                change(&s)
                try desktop.saveSettings(settings: s)
                return s
            }
            show(saved)
            failure = nil
        } catch {
            failure = SyncWords.of(error)
        }
    }

    private func show(_ s: Settings) {
        startAtLogin = s.startAtLogin
        notifications = s.notifications
        upload = SyncRate(s.upload)
        download = SyncRate(s.download)
    }
}
