// A tap on one of Hearth's notifications on the lock screen or in
// Notification Centre leads where the notification's link does, as a tap
// in the app's bell. The system can tell of the tap before the app has
// started (a tap starts a closed app): the link is held until there is
// something to follow it (Pending).

import Foundation

/// The links of tapped notifications, on their way to the app.
@MainActor
public final class NotificationTaps {
    private let links = Pending<String>()

    /// Follows a link (a path on Hearth), set when the app has started;
    /// one held until then is followed at once.
    public var follow: ((String) -> Void)? {
        get { links.follow }
        set { links.follow = newValue }
    }

    public init() {}

    /// One was tapped; a notification without a link only opens the app.
    public func tapped(_ link: String) {
        guard !link.isEmpty else { return }
        links.asked(link)
    }
}
