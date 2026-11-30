// Hearth in the system's Contacts, Calendar and Reminders on iPhone, iPad
// and Mac: an Apple configuration profile carrying a CardDAV and a CalDAV
// account, with an app password made for this device (Hearth's
// native-dav-profile). Apps cannot add such accounts themselves; the
// person installs the profile in Settings, and removes it there too.

import Foundation
import HearthCore
import Observation

/// Opens a configuration profile's one-time address the way the platform
/// installs profiles: Safari on iPhone and iPad (it downloads the profile
/// into Settings), the profile's file opened in System Settings on the Mac.
/// Throws only when the profile certainly did not reach the device: the
/// system's own answer to an open is not reliable (iOS answered false while
/// Safari downloaded the profile).
@MainActor
public protocol ProfileOpener {
    func open(_ url: URL) async throws
}

/// The small values the app remembers per account between starts
/// (UserDefaults in the app; memory in the tests). None of them is a
/// secret: the app password itself lives only in the profile.
@MainActor
public protocol SettingsStore: AnyObject {
    func string(_ key: String) -> String?
    func set(_ value: String?, _ key: String)
    /// Removes every value whose key starts with `prefix` (a wiped device,
    /// a test build starting afresh).
    func removeAll(prefix: String)
}

/// The Contacts and Calendar setup of the signed-in account: the offer
/// after sign-in (once per account), adding the profile, its state, and
/// removing it.
///
/// "Added" is shown only once a client has signed in with the profile's
/// app password (Hearth's lastUsedAt, the core's `davAccountState` =
/// `.used`): a profile opened but not installed yet is "Downloaded", with
/// the steps to install it. Opening the profile proves nothing about the
/// install, so the app never claims it from that alone.
@MainActor
@Observable
public final class ContactsSetupModel {
    public enum State: Equatable, Sendable {
        /// No profile's app password is known for this account.
        case notAdded
        /// Add or Remove is talking to Hearth.
        case working
        /// The profile was opened; it waits to be installed in Settings.
        case downloaded
        /// The device's Contacts or Calendar has signed in with it.
        case added
        /// Its app password was revoked; the profile itself waits to be
        /// removed in Settings.
        case removed
        case failed(String)
    }

    public private(set) var state: State

    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let store: any SettingsStore
    @ObservationIgnored private let keys: Keys

    /// The model of `userId`'s setup. The first state is the one kept from
    /// the last check, so the screen draws without waiting for Hearth;
    /// `refresh()` corrects it.
    public init(core: any HearthProtocol, store: any SettingsStore, userId: Int64) {
        self.core = core
        self.store = store
        keys = Keys(userId: userId)
        state = store.string(keys.password) == nil ? .notAdded
            : store.string(keys.added) == "1" ? .added : .downloaded
    }

    /// Whether the one-time offer after sign-in is still to be shown.
    public var offerDue: Bool {
        store.string(keys.offered) == nil && passwordId == nil
    }

    /// The offer was shown (answered either way): never again for this
    /// account on this device.
    public func offerSeen() {
        store.set("1", keys.offered)
    }

    /// Makes the profile and opens it. An earlier profile's password that
    /// was never used (its download not installed: iOS drops a downloaded
    /// profile after a few minutes) is revoked first, so the account
    /// keeps one password per device.
    public func add(deviceName: String, opener: any ProfileOpener) async {
        guard state != .working else { return }
        let before = state
        state = .working
        offerSeen()
        do {
            if let old = passwordId, before != .added {
                try await core.davAccountRevoke(id: old)
                forget()
            }
            let profile = try await core.davProfile(device: deviceName)
            guard let url = URL(string: profile.url) else {
                try await core.davAccountRevoke(id: profile.id)
                state = .failed("Hearth sent no address")
                return
            }
            store.set(String(profile.id), keys.password)
            store.set(nil, keys.added)
            do {
                try await opener.open(url)
            } catch {
                // The profile never reached the device (the opener throws
                // only then, e.g. the Mac's download failed): its password
                // is of no use to anyone.
                try? await core.davAccountRevoke(id: profile.id)
                forget()
                state = .failed(CoreErrors.message(error))
                return
            }
            state = .downloaded
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// Revokes the profile's app password: the accounts in Contacts,
    /// Calendar and Reminders stop reaching Hearth at once. The profile
    /// itself can only be removed in Settings (`.removed` shows where).
    public func remove() async {
        guard let id = passwordId, state != .working else { return }
        state = .working
        do {
            try await core.davAccountRevoke(id: id)
            forget()
            state = .removed
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// Asks Hearth for the password's state: used (added), unused
    /// (downloaded) or gone (revoked here or on the web: not added).
    /// Offline, the kept state stays.
    public func refresh() async {
        guard let id = passwordId, state != .working else { return }
        do {
            let answer = try await core.davAccountState(id: id)
            // Add or Remove may have run while Hearth answered: an answer
            // about a password no longer kept, or given while they work,
            // is stale (it would turn Remove's steps into Not added).
            guard passwordId == id, state != .working else { return }
            switch answer {
            case .used:
                store.set("1", keys.added)
                state = .added
            case .unused:
                state = .downloaded
            case .gone:
                forget()
                state = .notAdded
            }
        } catch CoreError.Offline {
            return
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// While the steps to install are shown: checks every `interval`
    /// until the device's accounts have used the password (the first sync
    /// follows the install by a few seconds). Ends with the caller's task.
    public func watchInstall(every interval: Duration = .seconds(3),
                             sleep: @MainActor (Duration) async throws -> Void = { try await Task.sleep(for: $0) }) async {
        while state == .downloaded {
            do { try await sleep(interval) } catch { return }
            await refresh()
        }
    }

    /// The steps screen was left: a removed profile reads as not added.
    public func stepsClosed() {
        if state == .removed { state = .notAdded }
    }

    private var passwordId: Int64? {
        store.string(keys.password).flatMap(Int64.init)
    }

    private func forget() {
        store.set(nil, keys.password)
        store.set(nil, keys.added)
    }

    /// What every key of the store starts with (a test build starting
    /// afresh removes them).
    public nonisolated static let storePrefix = "contacts-setup."

    /// The store's keys for one account (each account its own, so a
    /// second account on the device is offered the setup too).
    private struct Keys {
        let offered: String
        let password: String
        let added: String
        init(userId: Int64) {
            let p = ContactsSetupModel.storePrefix + "\(userId)."
            offered = p + "offered"
            password = p + "password-id"
            added = p + "added"
        }
    }
}
