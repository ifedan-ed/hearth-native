// The App Group's shared values (GroupStore) as HearthKit's
// SettingsStore, for per-account values the app and its share extension
// both read. Not in Hearth Talk, which has no HearthKit.

import HearthKit

/// The shared values as a SettingsStore: per-account values the app and
/// its share extension both read (the share sheet's last folder).
@MainActor
final class GroupSettings: SettingsStore {
    func string(_ key: String) -> String? { GroupStore.get(key) }
    func set(_ value: String?, _ key: String) { GroupStore.set(key, value) }
    func removeAll(prefix: String) { GroupStore.removeAll(prefix: prefix) }
}
