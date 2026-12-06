// Where the app handoff's answer passes from Hearth's app to Hearth Talk
// (AppHandoff): one Keychain item in an access group that only the two
// apps hold (Info.plist's HearthHandoffGroup; the group carries the
// team's prefix, so no app of another developer can name it). Hearth puts
// the answer there and opens Talk; Talk takes it out. Nothing of the
// answer is ever in a link, which any app could have claimed.
//
// The apps share nothing else: each keeps its session in its own group.

import Foundation
import HearthKit
import os
import Security

enum HandoffBox {
    private static let log = Logger(subsystem: "com.danvics.hearth", category: "handoff")
    private static let service = "com.danvics.hearth.handoff"
    private static let account = "answer"

    /// Hearth's side: leaves `answer` for Talk, replacing one never taken.
    /// False when the Keychain refused (nothing is handed over then).
    static func put(_ answer: AppHandoff.Answer) -> Bool {
        guard let item, let data = try? JSONEncoder().encode(answer) else { return false }
        SecItemDelete(item as CFDictionary)
        var add = item
        add[kSecValueData as String] = data
        // Read with the device unlocked (both apps are in front for it),
        // and never restored onto another device.
        add[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        let status = SecItemAdd(add as CFDictionary, nil)
        if status != errSecSuccess { log.error("put: \(status)") }
        return status == errSecSuccess
    }

    /// Talk's side: the answer waiting, removed as it is read (an answer
    /// is for one use, whether Talk then takes it or not).
    static func take() -> AppHandoff.Answer? {
        guard let item else { return nil }
        var query = item
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        SecItemDelete(item as CFDictionary)
        guard status == errSecSuccess, let data = found as? Data else {
            if status != errSecItemNotFound { log.error("take: \(status)") }
            return nil
        }
        return try? JSONDecoder().decode(AppHandoff.Answer.self, from: data)
    }

    /// The one item, in the handoff's group; nil when the app names none.
    private static var item: [String: Any]? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: "HearthHandoffGroup") as? String, !group.isEmpty else {
            log.error("Info.plist has no HearthHandoffGroup")
            return nil
        }
        return [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecAttrAccessGroup as String: group,
            kSecUseDataProtectionKeychain as String: true,
        ]
    }
}
