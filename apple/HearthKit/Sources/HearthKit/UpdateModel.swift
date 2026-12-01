// The in-app updater of an ad hoc iOS build (docs/decisions.md, "In-app
// updates"): the core checks Hearth's signed manifest of the newest build;
// Install opens Hearth's short-lived itms-services link, and iOS asks the
// person. An App Store or TestFlight build has no model (HearthUpdater in
// Info.plist is NO there).

import Foundation
import HearthCore
import Observation

/// Settings' "Update available" row.
@MainActor
@Observable
public final class UpdateModel {
    public enum State: Equatable, Sendable {
        /// Nothing newer (or not checked yet, or the check failed).
        case none
        /// A newer signed build is on offer.
        case available(Update)
        /// The install link is being made and opened.
        case opening(Update)
        /// The link could not be made or opened; Install may be tried again.
        case failed(Update)
    }

    public private(set) var state: State = .none

    @ObservationIgnored private let updater: any UpdaterProtocol
    @ObservationIgnored private let open: @MainActor (URL) async -> Bool

    /// `open` hands a link to the system (SwiftUI's openURL) and answers
    /// whether something took it.
    public init(updater: any UpdaterProtocol, open: @escaping @MainActor (URL) async -> Bool) {
        self.updater = updater
        self.open = open
    }

    /// The build on offer, if any: at start and whenever the app comes to
    /// the front (the core asks Hearth at most once a day). Quiet, as the
    /// core is; an install being opened is left alone.
    public func check() async {
        if case .opening = state { return }
        let offered = await updater.check()
        if case .opening = state { return }
        state = offered.map(State.available) ?? .none
    }

    /// Opens Hearth's install link for the build on offer.
    public func install() async {
        let update: Update
        switch state {
        case .available(let u), .failed(let u): update = u
        case .none, .opening: return
        }
        state = .opening(update)
        do {
            let link = try await updater.installLink()
            guard let url = URL(string: link), await open(url) else {
                state = .failed(update)
                return
            }
            // iOS has the link; its prompt decides. Until the new build
            // starts, the update stays on offer.
            state = .available(update)
        } catch {
            state = .failed(update)
        }
    }
}
