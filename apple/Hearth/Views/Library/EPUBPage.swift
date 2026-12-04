// The drawn page of an EPUB book: Readium's EPUB navigator in SwiftUI.
// It opens at the ReaderModel's location, tells the model each place it
// comes to (the reading-order page, the progression, and the first
// element's words, which the core turns into Hearth's offset), and draws
// the highlights and the sentence read aloud as decorations found by
// their words (Readium's text quotes: the same quotes the core makes).
// Readium's Swift toolkit is UIKit-only: iPhone and iPad.

#if os(iOS)
import HearthCore
import HearthKit
@preconcurrency import ReadiumNavigator
@preconcurrency import ReadiumShared
@preconcurrency import ReadiumStreamer
import SwiftUI
import UIKit

/// An EPUB file opened with Readium.
enum EPUBFile {
    /// The publication of the file at `path` on the device.
    static func open(_ path: String) async -> Result<Publication, EPUBFileError> {
        guard let url = FileURL(url: URL(fileURLWithPath: path)) else { return .failure(.unreadable) }
        let http = DefaultHTTPClient()
        let assets = AssetRetriever(httpClient: http)
        let opener = PublicationOpener(parser: DefaultPublicationParser(
            httpClient: http, assetRetriever: assets, pdfFactory: DefaultPDFDocumentFactory()))
        // The core's copy has no extension of its own: the kind is told.
        switch await assets.retrieve(url: url, mediaType: .epub) {
        case .failure: return .failure(.unreadable)
        case .success(let asset):
            switch await opener.open(asset: asset, allowUserInteraction: false) {
            case .success(let p): return .success(p)
            case .failure: return .failure(.unreadable)
            }
        }
    }
}

/// The book's bytes could not be read as an EPUB.
enum EPUBFileError: Error, LocalizedError {
    case unreadable
    var errorDescription: String? { "This book can't be opened" }
}

/// The navigator's handle for the screen around it: where to go, the
/// decorations, the display settings, the visible range.
@MainActor
final class EPUBHandle {
    weak var navigator: EPUBNavigatorViewController?
    let publication: Publication

    init(publication: Publication) {
        self.publication = publication
    }

    /// Readium's locator of a place of the model's.
    func locator(_ l: ReaderLocation) -> Locator? {
        locator(readingIndex: l.readingIndex, progression: l.progression, quote: l.quote, fragment: l.fragment)
    }

    func locator(readingIndex: Int, progression: Double = 0, quote: TextQuote?, fragment: String? = nil) -> Locator? {
        let order = publication.readingOrder
        guard order.indices.contains(readingIndex) else { return nil }
        let link = order[readingIndex]
        return Locator(href: link.url(), mediaType: link.mediaType ?? .xhtml,
                       locations: Locator.Locations(fragments: fragment.map { [$0] } ?? [], progression: progression),
                       text: Locator.Text(after: quote?.after, before: quote?.before, highlight: quote?.highlight))
    }

    /// The reading-order page of a locator of the navigator's.
    func readingIndex(_ locator: Locator) -> Int? {
        publication.readingOrder.firstIndexWithHREF(locator.href)
    }

    func go(_ l: ReaderLocation) async {
        guard let nav = navigator, let loc = locator(l) else { return }
        _ = await nav.go(to: loc, options: NavigatorGoOptions(animated: false))
    }

    /// The highlights, drawn in their colours and styles.
    func drawMarks(_ marks: [ReaderMarkQuote]) {
        let decorations = marks.compactMap { m -> Decoration? in
            guard let loc = locator(readingIndex: m.readingIndex, quote: m.quote) else { return nil }
            let tint = Self.markTint(m.mark.color)
            let style: Decoration.Style = m.mark.style == "highlight" ? .highlight(tint: tint) : .underline(tint: tint)
            return Decoration(id: "mark-\(m.mark.id)", locator: loc, style: style)
        }
        navigator?.apply(decorations: decorations, in: "marks")
    }

    /// The sentence read aloud, highlighted; none clears it.
    func drawAloud(_ piece: AloudPieceInfo?, tint: UIColor) {
        guard let p = piece, let index = p.readingIndex,
              let loc = locator(readingIndex: Int(index), quote: p.quote) else {
            navigator?.apply(decorations: [], in: "aloud")
            return
        }
        navigator?.apply(decorations: [Decoration(id: "aloud", locator: loc, style: .highlight(tint: tint, isActive: true))],
                         in: "aloud")
    }

    /// Goes to the sentence read aloud when it is not in view: another
    /// chapter than those shown, or outside the visible part of its own
    /// (the piece's share of the chapter's text against the viewport's
    /// range; the page then finds it exactly by its words). A sentence in
    /// view leaves the page still: no jump every sentence.
    func follow(_ piece: AloudPieceInfo) async {
        guard let nav = navigator, let index = piece.readingIndex,
              let loc = locator(readingIndex: Int(index), quote: piece.quote) else { return }
        let visible = nav.viewport?.resources.first { publication.readingOrder.firstIndexWithHREF($0.href) == Int(index) }
        if let range = visible?.progression, range.contains(piece.at) { return }
        _ = await nav.go(to: loc, options: NavigatorGoOptions(animated: true))
    }

    /// Hearth's mark colours (the web's), translucent over the text.
    static func markTint(_ colour: String) -> UIColor {
        let hex: UInt32 = switch colour {
        case "green": 0x6cc04a
        case "blue": 0x4aa3df
        case "pink": 0xf06ba8
        case "purple": 0xa77bdb
        default: 0xf5d547
        }
        return UIColor(red: CGFloat(hex >> 16 & 0xff) / 255, green: CGFloat(hex >> 8 & 0xff) / 255,
                       blue: CGFloat(hex & 0xff) / 255, alpha: 1)
    }
}

/// The page in SwiftUI.
struct EPUBPage: UIViewControllerRepresentable {
    let handle: EPUBHandle
    let start: ReaderLocation
    let preferences: EPUBPreferences
    let model: ReaderModel

    func makeCoordinator() -> Coordinator { Coordinator(handle: handle, model: model) }

    func makeUIViewController(context: Context) -> UIViewController {
        do {
            // Readium tells the first place only once every page it
            // preloads is loaded, one after another: one chapter ahead
            // (the next one read) and none behind keeps the open and a
            // jump from waiting on pages not shown.
            //
            // No inset of Readium's own (its 34/62 pt are for a navigator
            // under the notch): the page sits below the navigation bar, so
            // in scroll mode that strip showed the end of the paragraph
            // before a place, which Readium then took for the first words
            // on screen (one paragraph early: what a move saved). The safe
            // area still insets the page where the system covers it.
            let nav = try EPUBNavigatorViewController(
                publication: handle.publication, initialLocation: handle.locator(start),
                config: EPUBNavigatorViewController.Configuration(
                    preferences: preferences,
                    contentInset: [.compact: (top: 0, bottom: 0), .regular: (top: 0, bottom: 0)],
                    preloadPreviousPositionCount: 0, preloadNextPositionCount: 1))
            nav.delegate = context.coordinator
            handle.navigator = nav
            model.step("navigator")
            return nav
        } catch {
            // A protected (DRM) book: Hearth's books are never protected.
            return UIViewController()
        }
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {
        (controller as? EPUBNavigatorViewController)?.submitPreferences(preferences)
    }

    /// Tells the model each place the page comes to.
    @MainActor
    final class Coordinator: NSObject, EPUBNavigatorDelegate {
        let handle: EPUBHandle
        let model: ReaderModel

        init(handle: EPUBHandle, model: ReaderModel) {
            self.handle = handle
            self.model = model
        }

        func navigator(_ navigator: Navigator, locationDidChange locator: Locator) {
            guard let index = handle.readingIndex(locator) else { return }
            let progression = locator.locations.progression ?? 0
            model.drawn()
            Task {
                let first = await handle.navigator?.firstVisibleElementLocator()
                model.moved(readingIndex: index, progression: progression, words: first?.text.highlight,
                            before: first?.text.before)
            }
        }

        /// Readium's move to a chosen place returned (the page may still
        /// be loading): a step of the jump's budget.
        func navigator(_ navigator: Navigator, didJumpTo locator: Locator) {
            model.step("go")
        }

        func navigator(_ navigator: Navigator, presentError error: NavigatorError) {
            model.notice = "This book can't be opened"
        }
    }
}
#endif
