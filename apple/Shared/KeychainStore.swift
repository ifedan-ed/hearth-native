// The core's secret store over the Keychain: the session's token and the
// kept account, in the access group the extensions share (N1). Each app
// keeps its items under a service of its own (Info.plist's
// HearthSecretsService) and in a group of its own: Hearth Talk never
// reads Hearth's token; its own session comes from the app handoff
// (AppHandoff, HandoffBox) or its own sign-in.

import Foundation
import HearthCore
import os
import Security

final class KeychainStore: SecretStore {
    private let group: String
    /// The app's own service (Hearth and its extensions share one).
    private static let service = Bundle.main.object(forInfoDictionaryKey: "HearthSecretsService") as? String ?? ""
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "keychain")

    init(group: String) {
        self.group = group
    }

    func get(key: String) -> String? { read(key).value }

    /// An item's value, or the Keychain's reason for none: not there is
    /// told from not readable now (before the first unlock after a start).
    func read(_ key: String) -> (value: String?, status: OSStatus) {
        var query = base(key)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else {
            if status != errSecItemNotFound { Self.log.error("read \(key, privacy: .public): \(status)") }
            return (nil, status)
        }
        return (String(decoding: data, as: UTF8.self), status)
    }

    func set(key: String, value: String) {
        let data = Data(value.utf8)
        var status = SecItemUpdate(base(key) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var add = base(key)
            add[kSecValueData as String] = data
            // Readable once the device was unlocked after starting, so the
            // background work and extensions of N1 can use the session.
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(add as CFDictionary, nil)
        }
        if status != errSecSuccess { Self.log.error("write \(key, privacy: .public): \(status)") }
    }

    func delete(key: String) {
        let status = SecItemDelete(base(key) as CFDictionary)
        if status != errSecSuccess && status != errSecItemNotFound {
            Self.log.error("delete \(key, privacy: .public): \(status)")
        }
    }

    /// A wiped device: every item of the app's service in the shared group.
    func deleteAll() {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccessGroup as String: group,
            kSecUseDataProtectionKeychain as String: true,
        ]
        let status = SecItemDelete(query as CFDictionary)
        if status != errSecSuccess && status != errSecItemNotFound { Self.log.error("delete all: \(status)") }
    }

    private func base(_ key: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: key,
            kSecAttrAccessGroup as String: group,
            // The same keychain on the Mac as on iOS (not the file-based one).
            kSecUseDataProtectionKeychain as String: true,
        ]
    }
}

/// Whose pushes this device takes, by the Keychain alone (a push may
/// start the app).
enum PushAccount {
    /// The account kept. Nobody only when the Keychain says that none is
    /// there: after a start it gives nothing out until the first unlock.
    static var kept: KeptAccount {
        guard let group = try? LaunchSettings.value("HearthKeychainGroup") else { return .unreadable }
        let (account, status) = KeychainStore(group: group).read("account")
        if let account { return .kept(account: account) }
        return status == errSecItemNotFound ? .nobody : .unreadable
    }

    /// Whether a push is for another account than the one signed in: of
    /// somebody who signed out with Hearth out of reach, whose session goes
    /// on there. Nothing is done with such a push.
    static func isAnothers(_ userInfo: [AnyHashable: Any]) -> Bool {
        guard let data = try? JSONSerialization.data(withJSONObject: userInfo) else { return false }
        return pushIsAnothers(payload: String(decoding: data, as: UTF8.self), kept: kept)
    }
}

#if HEARTH_TEST_SEAMS
/// The Mac test build's secret store (HEARTH_TEST_STORAGE): a file in the
/// app's temporary folder. Test builds only; never in a release.
final class FileSecretStore: SecretStore, @unchecked Sendable {
    private let file: URL
    // Guards the file: the core calls from its own threads.
    private let lock = NSLock()

    init(file: URL) {
        self.file = file
    }

    func get(key: String) -> String? { lock.withLock { read()[key] } }
    func set(key: String, value: String) { lock.withLock { var v = read(); v[key] = value; write(v) } }
    func delete(key: String) { lock.withLock { var v = read(); v[key] = nil; write(v) } }

    private func read() -> [String: String] {
        guard let data = try? Data(contentsOf: file) else { return [:] }
        return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }

    private func write(_ values: [String: String]) {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(values).write(to: file, options: .atomic)
    }
}
#endif
