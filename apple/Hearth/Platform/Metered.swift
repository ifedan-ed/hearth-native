// "Only on Wi-Fi": tells the core whether the network is metered, so
// downloads that keep files offline wait while it is (the core's
// Transfers::set_metered). The system's word is the path's: expensive
// (mobile data, a phone's hotspot) or constrained (Low Data Mode), as
// Apple's own apps read it. The transfers' loop (TransferRunner) looks
// again every few seconds, so what waited goes once the path is not.

import Foundation
import HearthCore
import Network

enum Metered {
    /// The one monitor of the process, kept for its life.
    nonisolated(unsafe) private static var monitor: NWPathMonitor?

    /// Starts telling `core`; called once, when the core is made.
    static func watch(_ core: any HearthProtocol) {
        let m = NWPathMonitor()
        m.pathUpdateHandler = { path in
            core.setMetered(metered: path.isExpensive || path.isConstrained)
        }
        m.start(queue: DispatchQueue(label: "com.danvics.hearth.metered", qos: .utility))
        monitor = m
    }
}
