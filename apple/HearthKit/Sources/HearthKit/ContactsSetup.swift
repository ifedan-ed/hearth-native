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
/// "Signed in" is shown only once a client has signed in with the
/// profile's app password (Hearth's lastUsedAt, the core's
/// `davAccountState` = `.used`): a profile opened but not signed in with
/// yet is waiting, with the steps to install it. Opening the profile
/// proves nothing about the install, so the app never claims it from that
/// alone.
///
/// No profile's password is revoked while it may be the one on the device:
/// a password the app made is kept (`kept`) until a newer one has been
/// seen signing in, or the person removes the setup. A second Add while a
/// download still waits to be installed makes no new password (Maintainer,
/// 2026-12-07: Hearth Mail refused a new profile's password, the screen
/// still said "Downloaded", and each Add made a password and revoked the
/// one the installed profile held, a lockout loop).
@MainActor
@Observable
public final class ContactsSetupModel {
    public enum State: Equatable, Sendable {
        /// No profile's app password is known for this account.
        case notAdded
        /// Add or Remove is talking to Hearth.
        case working
        /// The profile was opened; it waits to be installed in Settings
        /// and signed in with.
        case downloaded
        /// The device's Contacts or Calendar has signed in with it.
        case added
        /// Its app password was revoked; the profile itself waits to be
        /// removed in Settings.
        case removed
        case failed(String)
    }

    public private(set) var state: State

    /// The Hearth Mail mailboxes the profile may carry (empty when Hearth
    /// offers none), and those chosen for it: the person's own at first,
    /// then the last choice made on this device.
    public private(set) var mailboxes: [ProfileMailboxInfo] = []
    public private(set) var chosenMailboxes: Set<Int64> = []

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
        // Builds before 22 kept one replaced password under "previous-id".
        let earlier = ContactsSetupModel.storePrefix + "\(userId).previous-id"
        if let previous = store.string(earlier) {
            store.set(previous, keys.kept)
            store.set(nil, earlier)
        }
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

    /// Makes the profile and opens it. Nothing is revoked here: the
    /// password the device may hold (an installed profile, or one
    /// downloaded and installed but not yet signed in with) stays until a
    /// newer one is seen signing in (`refresh`). While a download is still
    /// waiting to be installed (its address's time, `downloadWaits`),
    /// another Add makes no new password: the downloaded profile is the
    /// one to install.
    public func add(deviceName: String, opener: any ProfileOpener, now: Date = Date()) async {
        guard state != .working else { return }
        if state == .downloaded, downloadWaits(at: now) { return }
        let before = state
        state = .working
        offerSeen()
        do {
            let chosen = mailboxes.map(\.id).filter(chosenMailboxes.contains)
            let profile = try await core.davProfile(device: deviceName, mailboxes: chosen)
            guard let url = URL(string: profile.url) else {
                // Never reached the device: of no use to anyone.
                try await core.davAccountRevoke(id: profile.id)
                state = passwordId == nil ? .failed("Hearth sent no address") : before
                return
            }
            do {
                try await opener.open(url)
            } catch {
                // The profile never reached the device (the opener throws
                // only then, e.g. the Mac's download failed): its password
                // is of no use to anyone. What the device holds stays.
                try? await core.davAccountRevoke(id: profile.id)
                state = .failed(CoreErrors.message(error))
                return
            }
            if let current = passwordId { keep(current) }
            store.set(String(profile.id), keys.password)
            store.set(nil, keys.added)
            store.set(String(Int(now.timeIntervalSince1970) + Int(profile.expiresIn)), keys.until)
            state = .downloaded
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// Whether the last download's address may still be waiting to be
    /// installed (its time on Hearth has not run out): Add again is not
    /// offered meanwhile.
    public func downloadWaits(at now: Date = Date()) -> Bool {
        guard let until = store.string(keys.until).flatMap(Int.init) else { return false }
        return Int(now.timeIntervalSince1970) < until
    }

    /// Revokes the profile's app password, and every older one kept: the
    /// accounts in Contacts, Calendar and Reminders stop reaching Hearth
    /// at once. The profile itself can only be removed in Settings
    /// (`.removed` shows where).
    public func remove() async {
        guard let id = passwordId, state != .working else { return }
        state = .working
        do {
            try await core.davAccountRevoke(id: id)
            forget()
            await revokeKept()
            state = .removed
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// Asks Hearth for the password's state: used (signed in: the older
    /// ones kept are revoked now), unused (waiting) or gone (revoked on
    /// the web: the newest kept one, if any, is looked at instead, else
    /// not added). Offline, the kept state stays.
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
                await revokeKept()
            case .unused:
                state = .downloaded
            case .gone:
                if let last = keptIds.last {
                    store.set(keptIds.dropLast().map(String.init).joined(separator: ","), keys.kept)
                    store.set(String(last), keys.password)
                    store.set(nil, keys.until)
                    await refresh()
                } else {
                    forget()
                    state = .notAdded
                }
            }
        } catch CoreError.Offline {
            return
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }

    /// Asks Hearth which mailboxes the profile may carry; the choice kept
    /// on this device is applied to them, else each one's own `chosen`.
    /// Offline or refused, the list stays as it was.
    public func loadMailboxes() async {
        guard let list = try? await core.davProfileMailboxes() else { return }
        mailboxes = list
        let ids = Set(list.map(\.id))
        if let kept = store.string(keys.mail) {
            chosenMailboxes = Set(kept.split(separator: ",").compactMap { Int64($0) }).intersection(ids)
        } else {
            chosenMailboxes = Set(list.filter(\.chosen).map(\.id))
        }
    }

    /// Ticks or unticks a mailbox for the next profile.
    public func choose(_ id: Int64, _ on: Bool) {
        if on { chosenMailboxes.insert(id) } else { chosenMailboxes.remove(id) }
        store.set(chosenMailboxes.sorted().map(String.init).joined(separator: ","), keys.mail)
    }

    /// The older passwords kept (a profile on the device, or one
    /// downloaded before the newest), oldest first.
    private var keptIds: [Int64] {
        (store.string(keys.kept) ?? "").split(separator: ",").compactMap { Int64($0) }
    }

    private func keep(_ id: Int64) {
        store.set((keptIds.filter { $0 != id } + [id]).map(String.init).joined(separator: ","), keys.kept)
    }

    /// Revokes the older passwords kept, now that the newest is in use or
    /// the setup is removed; one Hearth could not revoke is kept for next
    /// time.
    private func revokeKept() async {
        var left: [Int64] = []
        for old in keptIds where (try? await core.davAccountRevoke(id: old)) == nil {
            left.append(old)
        }
        store.set(left.isEmpty ? nil : left.map(String.init).joined(separator: ","), keys.kept)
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
        store.set(nil, keys.until)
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
        /// The chosen mailboxes' ids, comma separated.
        let mail: String
        /// The older passwords kept until a newer one signs in, comma
        /// separated, oldest first.
        let kept: String
        /// When the newest download's address runs out (Unix seconds).
        let until: String
        init(userId: Int64) {
            let p = ContactsSetupModel.storePrefix + "\(userId)."
            offered = p + "offered"
            password = p + "password-id"
            added = p + "added"
            mail = p + "mailboxes"
            kept = p + "kept-ids"
            until = p + "download-until"
        }
    }
}
