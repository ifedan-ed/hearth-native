// Hearth wiped this device (O9, 401 `device_wiped`): everything the app
// holds for the account goes, then sign-in shows. The core has already
// deleted the session, its store, the copies, offline files and
// thumbnails (its account folders in the App Group); this deletes the
// rest: the Keychain items of the app's service, the File Provider
// domain (the system deletes its items with it), what Spotlight holds of
// the account's files, the web places' cookies
// and storage, the URL cache, the app's caches and temporary files, and
// its settings. A plain 401 (`unauthorized`) is a sign-out: the core's
// own deletion is enough there.

import Foundation
import WebKit
import os

@MainActor
enum DeviceWipe {
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "wipe")

    static func run() {
        if let group = try? LaunchSettings.value("HearthKeychainGroup") {
            KeychainStore(group: group).deleteAll()
        }
        FilesDomain.signedOut()
        SystemSearch.shared?.clear()
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {}
        URLCache.shared.removeAllCachedResponses()
        let fm = FileManager.default
        for dir in [fm.urls(for: .cachesDirectory, in: .userDomainMask).first, fm.temporaryDirectory].compactMap({ $0 }) {
            for item in (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? [] {
                do { try fm.removeItem(at: item) } catch { log.error("remove \(item.lastPathComponent, privacy: .public): \(error)") }
            }
        }
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
    }
}
