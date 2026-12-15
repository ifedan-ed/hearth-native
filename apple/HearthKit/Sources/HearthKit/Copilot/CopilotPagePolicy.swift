// What a Copilot-made page may load in its card. The page is untrusted
// content: only its own HTML string, given as about:blank, is loaded;
// every other navigation is refused, whatever starts it (a link tap,
// window.location, a form post, a frame) and whatever the scheme (web,
// file, the app's own hearth: and hearthtalk:, tel:, mailto:,
// itms-services:, ...). The card's web view asks this for each one.

import Foundation

public enum CopilotPagePolicy {
    /// Whether the card's web view may follow a navigation to `url`.
    /// Only the first load of the page's string (about:blank, no
    /// fragment or query) is allowed; is `first` false, nothing is.
    public static func allows(_ url: URL?, first: Bool) -> Bool {
        guard first, let url else { return false }
        return url.absoluteString == "about:blank"
    }
}
