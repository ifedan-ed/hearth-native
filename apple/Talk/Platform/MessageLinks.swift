// What a link in a message does when tapped (a chat's and a thread's
// openURL): a meeting's link joins the meeting here; a web address opens
// in the app that owns it when one does (Hearth for its files, a video
// app), else in the browser inside Talk; mail, telephone and the rest go
// to the system. Nothing is fetched to show a link: Talk's chats are
// sealed, so there is no preview of a page to draw.

import HearthKit
import SafariServices
import SwiftUI
import TalkKit
import UIKit

/// A web address open in the browser inside Talk.
struct BrowsedLink: Identifiable, Sendable {
    let url: URL
    var id: URL { url }
}

extension EnvironmentValues {
    /// Joins the meeting a link names (TalkApp): false when the link is
    /// not a meeting's.
    @Entry var joinMeeting: @MainActor @Sendable (URL) -> Bool = { _ in false }
    /// The Hearth the app is signed in to: a link to a path of Hearth's
    /// own (a card's, `[words](/files/…)`) opens there.
    @Entry var hearthOrigin: URL?
}

@MainActor
enum MessageLinks {
    /// Opens `url`; `browse` shows a web address no app took. A path
    /// with no host is Hearth's own, on `origin`.
    static func open(_ url: URL, origin: URL?, joinMeeting: @MainActor (URL) -> Bool, browse: @escaping @MainActor @Sendable (URL) -> Void) {
        var url = url
        if url.scheme == nil {
            guard let origin, url.relativeString.hasPrefix("/"), !url.relativeString.hasPrefix("//"),
                  let whole = URL(string: url.relativeString, relativeTo: origin)?.absoluteURL else { return }
            url = whole
        }
        guard url.scheme?.lowercased() == "https" || url.scheme?.lowercased() == "http" else {
            UIApplication.shared.open(url)
            return
        }
        if joinMeeting(url) { return }
        // The system never hands an app its own universal links, so the
        // meeting is taken above; any other app's link opens that app.
        UIApplication.shared.open(url, options: [.universalLinksOnly: true]) { opened in
            if !opened { browse(url) }
        }
    }

    /// The chat's way to open a link, as the action its texts call.
    static func action(origin: URL?, joinMeeting: @escaping @MainActor @Sendable (URL) -> Bool,
                       browse: @escaping @MainActor @Sendable (URL) -> Void) -> OpenURLAction {
        OpenURLAction { url in
            open(url, origin: origin, joinMeeting: joinMeeting, browse: browse)
            return .handled
        }
    }
}

/// Links in the messages below open through MessageLinks, and a web
/// address shows in the browser inside Talk over the view.
private struct OpensMessageLinks: ViewModifier {
    @Binding var browsing: BrowsedLink?
    @Environment(\.joinMeeting) private var joinMeeting
    @Environment(\.hearthOrigin) private var origin

    func body(content: Content) -> some View {
        content
            .environment(\.openURL, MessageLinks.action(origin: origin, joinMeeting: joinMeeting) { browsing = BrowsedLink(url: $0) })
            .fullScreenCover(item: $browsing) { link in
                InAppBrowser(url: link.url) { browsing = nil }
                    .ignoresSafeArea()
                    .accessibilityIdentifier("link.browser")
            }
    }
}

extension View {
    func opensMessageLinks(_ browsing: Binding<BrowsedLink?>) -> some View {
        modifier(OpensMessageLinks(browsing: browsing))
    }
}

/// The system's in-app browser (its own bar, reader and share; Talk sees
/// nothing of the page); Done closes it.
struct InAppBrowser: UIViewControllerRepresentable {
    let url: URL
    let done: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(done: done) }

    func makeUIViewController(context: Context) -> SFSafariViewController {
        let browser = SFSafariViewController(url: url)
        browser.delegate = context.coordinator
        return browser
    }

    func updateUIViewController(_ browser: SFSafariViewController, context: Context) {}

    final class Coordinator: NSObject, SFSafariViewControllerDelegate {
        let done: () -> Void
        init(done: @escaping () -> Void) { self.done = done }
        func safariViewControllerDidFinish(_ controller: SFSafariViewController) { done() }
    }
}

/// A message's links in its long-press menu: Open, Copy and Share, under
/// the link as the bubble draws it. One link's actions stand in the menu
/// itself; several each get a menu of their own. `open` is the chat's own
/// way to open a link (the menu is drawn outside the chat's environment).
struct LinkActions: View {
    let links: [MessageLink]
    let open: (URL) -> Void

    var body: some View {
        if let only = links.first, links.count == 1 {
            Section(only.shown) { actions(only) }
        } else {
            ForEach(links) { link in
                Menu { actions(link) } label: { Label(link.shown, image: "ic_link") }
            }
        }
    }

    @ViewBuilder private func actions(_ link: MessageLink) -> some View {
        if let url = link.url {
            Button { open(url) } label: { Label("Open link", image: "ic_open") }
            Button { UIPasteboard.general.string = link.copy } label: { Label("Copy link", image: "ic_link") }
            ShareLink(item: url) { Label("Share link", image: "ic_share") }
        }
    }
}
