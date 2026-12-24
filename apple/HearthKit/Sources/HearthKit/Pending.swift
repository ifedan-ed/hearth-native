// What the system hands the app may come before the app has started (a
// tap on a notification, or on an item of the Home Screen's menu, starts
// a closed app): it is held until there is something to follow it.

import Foundation

/// The last thing asked for, on its way to the app.
@MainActor
public final class Pending<Ask> {
    /// Follows what is asked for, set when the app has started; one held
    /// until then is followed at once.
    public var follow: ((Ask) -> Void)? {
        didSet {
            guard let follow, let ask = held else { return }
            held = nil
            follow(ask)
        }
    }

    /// The last one asked for with nobody to follow it yet.
    private var held: Ask?

    public init() {}

    public func asked(_ ask: Ask) {
        if let follow { follow(ask) } else { held = ask }
    }
}
