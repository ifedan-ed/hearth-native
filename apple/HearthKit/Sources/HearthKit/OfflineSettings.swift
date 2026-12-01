// Settings' Offline section: what files kept offline and opened ones take
// on the device, "Only on Wi-Fi", and removing every download. The core
// holds all three; this reads and changes them for the screen.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class OfflineSettings {
    /// Bytes of files on the device: kept offline and opened, together.
    public private(set) var used: Int64 = 0
    /// Files kept offline download on Wi-Fi only.
    public private(set) var wifiOnly = false
    public private(set) var error: String?
    @ObservationIgnored private let core: any HearthProtocol

    public init(core: any HearthProtocol) {
        self.core = core
        reload()
    }

    /// Reads the three again.
    public func reload() {
        used = ((try? core.copiesSize()) ?? []).reduce(0, +)
        wifiOnly = (try? core.offlineWifiOnly()) ?? false
    }

    /// Turns "Only on Wi-Fi" on or off; turned off, what waited for Wi-Fi
    /// goes with the next run of the transfers (the core says the
    /// transfers changed, which the app's runner hears).
    public func setWifiOnly(_ on: Bool) {
        do {
            try core.setOfflineWifiOnly(on: on)
            wifiOnly = on
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Removes every download from the device (an edit not sent yet keeps
    /// its bytes until it is).
    public func removeAll() {
        do {
            try core.removeAllDownloads()
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }
}
