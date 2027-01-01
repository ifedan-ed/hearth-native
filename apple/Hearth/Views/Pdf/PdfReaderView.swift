// The PDF reader: PDFKit draws the pages, scrolls and zooms them. It is
// the PDF screen's, and kept reusable with a narrow API (PdfReader) so
// another screen can show a PDF the same way: open at a place, hear which
// page is in view, read where text sits, and mark ranges on the pages.
//
// Places are in the core's view space everywhere outside this file:
// points from the page's top left, y down, after the page's /Rotate (the
// space the core's engine edits in). PageSpace turns PDFKit's page space
// into it and back, from the page's own transform; PdfAgreementTests
// checks it against the core's conversions.

import HearthCore
import HearthKit
import PDFKit
import SwiftUI

/// A range to mark on a page (a search hit, a passage), in view space.
struct PdfMark: Equatable {
    enum Look: Equatable {
        /// A highlight (a hit, a passage).
        case highlight
        /// A box drawn round (the field being filled, a signature's place).
        case box
    }
    var page: Int
    var rects: [PdfRect]
    var look: Look = .highlight
}

/// The reader's API: what another screen drives and hears.
@MainActor
@Observable
final class PdfReader {
    /// The page in view (from 0).
    private(set) var visiblePage = 0
    /// A link inside the PDF (PDFKit follows them) or a Contents entry
    /// moved the view, and Back can return.
    private(set) var canGoBack = false
    /// Ranges marked on the pages.
    var marks: [PdfMark] = [] {
        didSet { if marks != oldValue { drawMarks() } }
    }
    /// Told when the first page is on screen, once per document.
    @ObservationIgnored var onFirstPage: () -> Void = {}
    @ObservationIgnored fileprivate weak var view: PDFView?
    @ObservationIgnored private var pending: (Int, Double?)?
    /// Where Back returns to, newest last: the places a link inside the
    /// PDF or a Contents entry moved from. The reader's own, not PDFKit's
    /// history, which also counts every move the app makes (a field
    /// filled, a hit found) and is lost when the shown copy is replaced.
    @ObservationIgnored private var backStack: [Place] = []
    /// Where the view was when a touch began (before PDFKit follows a
    /// link it lands on).
    @ObservationIgnored private var touchPlace: Place?
    /// The app's own moves are under way: PDFKit's history changes then
    /// are not a link followed.
    @ObservationIgnored private var quiet = false

    /// A place in the document: a page (from 0) and a point on it.
    private struct Place {
        var page: Int
        var point: CGPoint
    }

    /// Shows `page` (from 0), at `top` points from its top when given;
    /// `remember`: Back returns to where the view is now (a Contents
    /// entry).
    func go(to page: Int, top: Double? = nil, remember: Bool = false) {
        guard let view, let doc = view.document, let p = doc.page(at: page) else {
            pending = (page, top)
            return
        }
        if remember, let here = place(of: view) { push(here) }
        let space = PageSpace(p)
        let at = space.page(PdfPoint(x: 0, y: top ?? 0))
        quietly { view.go(to: PDFDestination(page: p, at: CGPoint(x: at.x, y: at.y))) }
    }

    /// The view's place now.
    private func place(of view: PDFView) -> Place? {
        guard let d = view.currentDestination, let page = d.page, let doc = view.document else { return nil }
        return Place(page: doc.index(for: page), point: d.point)
    }

    private func push(_ p: Place) {
        backStack.append(p)
        if backStack.count > 50 { backStack.removeFirst() }
        canGoBack = true
    }

    /// Runs one of the app's own moves without it counting as a link.
    fileprivate func quietly(_ move: () -> Void) {
        quiet = true
        move()
        // PDFKit may tell its history after the move returns.
        DispatchQueue.main.async { [weak self] in self?.quiet = false }
    }

    /// The page and view-space point under `location`, a point in the
    /// reader's own frame (SwiftUI's: from the top left).
    func place(at location: CGPoint) -> (page: Int, at: PdfPoint)? {
        guard let view, let doc = view.document else { return nil }
        #if os(macOS)
        let p = CGPoint(x: location.x, y: view.bounds.height - location.y)
        #else
        let p = location
        #endif
        guard let page = view.page(for: p, nearest: true) else { return nil }
        let index = doc.index(for: page)
        return (index, PageSpace(page).view(view.convert(p, to: page)))
    }

    /// A view-space point of `page` in the reader's frame (SwiftUI's).
    func location(of v: PdfPoint, page: Int) -> CGPoint? {
        guard let view, let p = view.document?.page(at: page) else { return nil }
        let q = view.convert(PageSpace(p).page(v), from: p)
        #if os(macOS)
        return CGPoint(x: q.x, y: view.bounds.height - q.y)
        #else
        return q
        #endif
    }

    /// How many points of the reader one point of a page takes now.
    var scale: CGFloat { view?.scaleFactor ?? 1 }

    // MARK: The view's side

    fileprivate func attached(_ v: PDFView) {
        view = v
    }

    fileprivate func documentShown(first: Bool) {
        if let (page, top) = pending {
            pending = nil
            go(to: page, top: top)
        }
        drawMarks()
        if first { onFirstPage() }
    }

    /// Returns to where the view was before the last link or Contents entry.
    func back() {
        guard let view, let doc = view.document, let p = backStack.popLast() else { return }
        canGoBack = !backStack.isEmpty
        guard let page = doc.page(at: p.page) else { return }
        quietly { view.go(to: PDFDestination(page: page, at: p.point)) }
    }

    /// A touch began on the pages: where the view is, in case it follows
    /// a link.
    fileprivate func touchBegan() {
        if let view { touchPlace = place(of: view) }
    }

    /// PDFKit's history changed: with no move of the app's under way, a
    /// link inside the PDF was followed from where the touch began.
    fileprivate func historyChanged() {
        guard !quiet, let from = touchPlace else { return }
        touchPlace = nil
        push(from)
    }

    fileprivate func pageChanged() {
        guard let view, let doc = view.document, let p = view.currentPage else { return }
        visiblePage = doc.index(for: p)
    }

    /// The marks as PDFKit annotations of the shown document (never
    /// saved: the core's document is the file).
    private func drawMarks() {
        guard let doc = view?.document else { return }
        for i in 0..<doc.pageCount {
            guard let page = doc.page(at: i) else { continue }
            for a in page.annotations where a.userName == Self.markTag { page.removeAnnotation(a) }
        }
        for m in marks {
            guard let page = doc.page(at: m.page) else { continue }
            let space = PageSpace(page)
            for r in m.rects {
                let a: PDFAnnotation
                switch m.look {
                case .highlight:
                    a = PDFAnnotation(bounds: space.page(r), forType: .highlight, withProperties: nil)
                    a.color = PlatformColor.systemYellow.withAlphaComponent(0.45)
                case .box:
                    a = PDFAnnotation(bounds: space.page(r).insetBy(dx: -2, dy: -2), forType: .square, withProperties: nil)
                    a.color = PlatformColor.systemBlue
                    let border = PDFBorder()
                    border.lineWidth = 2
                    a.border = border
                }
                a.userName = Self.markTag
                page.addAnnotation(a)
            }
        }
    }

    private static let markTag = "hearth.mark"
}

#if os(iOS)
typealias PlatformViewRepresentable = UIViewRepresentable
#else
typealias PlatformViewRepresentable = NSViewRepresentable
#endif

/// The pages of the PDF at `url`, read again when `version` changes (the
/// place in view kept), driven and heard through `reader`.
struct PdfReaderView: PlatformViewRepresentable {
    let url: URL?
    let version: Int
    let reader: PdfReader
    /// A press on a page, in view space (nil: presses are the reader's).
    var onTap: ((Int, PdfPoint) -> Void)?

    @MainActor
    final class Coordinator: NSObject {
        var shownVersion = -1
        var onTap: ((Int, PdfPoint) -> Void)?
        weak var reader: PdfReader?
        nonisolated(unsafe) var observer: NSObjectProtocol?
        nonisolated(unsafe) var history: NSObjectProtocol?

        @objc func tapped(_ g: PlatformTap) {
            guard let view = g.view as? PDFView, let onTap else { return }
            var p = g.location(in: view)
            #if os(macOS)
            p.y = view.bounds.height - p.y
            #endif
            guard let reader, let place = reader.place(at: p) else { return }
            onTap(place.page, place.at)
        }

        deinit {
            if let observer { NotificationCenter.default.removeObserver(observer) }
            if let history { NotificationCenter.default.removeObserver(history) }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    private func make(_ c: Coordinator) -> PDFView {
        let v = PDFView()
        v.autoScales = true
        v.displayMode = .singlePageContinuous
        v.displayDirection = .vertical
        v.pageShadowsEnabled = true
        #if os(iOS)
        v.backgroundColor = .secondarySystemBackground
        v.usePageViewController(false)
        #endif
        let tap = PlatformTap(target: c, action: #selector(Coordinator.tapped(_:)))
        #if os(iOS)
        // PDFKit's own tap (following a link) goes on beside this one.
        tap.cancelsTouchesInView = false
        #endif
        tap.delegate = c
        v.addGestureRecognizer(tap)
        // Links: PDFKit follows those inside the PDF (and keeps them for
        // Back); the web's and mail's go through the delegate.
        v.delegate = c
        c.reader = reader
        c.history = NotificationCenter.default.addObserver(forName: .PDFViewChangedHistory, object: v, queue: .main) { [weak reader] _ in
            MainActor.assumeIsolated { reader?.historyChanged() }
        }
        c.observer = NotificationCenter.default.addObserver(forName: .PDFViewPageChanged, object: v, queue: .main) { [weak reader] _ in
            MainActor.assumeIsolated { reader?.pageChanged() }
        }
        reader.attached(v)
        #if os(iOS)
        v.accessibilityIdentifier = "pdf.pages"
        #endif
        return v
    }

    private func update(_ v: PDFView, _ c: Coordinator) {
        c.onTap = onTap
        guard let url, version != c.shownVersion else { return }
        let first = v.document == nil
        // Read from bytes: PDFKit keeps a file's document by its path, and
        // the shown copy is rewritten in place after each change.
        guard let data = try? Data(contentsOf: url), let doc = PDFDocument(data: data) else { return }
        // Fields are filled through the core, never by PDFKit's own widgets.
        for i in 0..<doc.pageCount {
            doc.page(at: i)?.annotations.filter { $0.type == "Widget" }.forEach { $0.isReadOnly = true }
        }
        // The place in view, kept across the new copy (same pages).
        let keep = v.currentDestination
        let keptPage = (keep?.page ?? v.currentPage).flatMap { v.document?.index(for: $0) }
        let zoom = v.autoScales ? nil : v.scaleFactor
        c.shownVersion = version
        CATransaction.begin()
        CATransaction.setCompletionBlock { [reader] in
            MainActor.assumeIsolated { reader.documentShown(first: first) }
        }
        reader.quietly {
            v.document = doc
            if let zoom { v.scaleFactor = zoom }
            if let keptPage, let same = doc.page(at: keptPage) {
                if let keep { v.go(to: PDFDestination(page: same, at: keep.point)) }
                else { v.go(to: same) }
            }
        }
        #if os(iOS)
        v.layoutIfNeeded()
        #else
        v.layoutSubtreeIfNeeded()
        // On Mac, PDFKit exposes the document's scroll view to VoiceOver.
        // Installing an edited document can replace that view.
        v.documentView?.enclosingScrollView?.setAccessibilityIdentifier("pdf.pages")
        #endif
        CATransaction.commit()
        reader.pageChanged()
    }

    #if os(iOS)
    func makeUIView(context: Context) -> PDFView { make(context.coordinator) }
    func updateUIView(_ v: PDFView, context: Context) { update(v, context.coordinator) }
    #else
    func makeNSView(context: Context) -> PDFView { make(context.coordinator) }
    func updateNSView(_ v: PDFView, context: Context) { update(v, context.coordinator) }
    #endif
}

/// A link to the web or mail opens in the system's browser or mail app;
/// any other address in a PDF (a file, a program, javascript:) opens
/// nothing. Links inside the PDF are PDFKit's own.
extension PdfReaderView.Coordinator: @preconcurrency PDFViewDelegate {
    func pdfViewWillClick(onLink sender: PDFView, with url: URL) {
        guard let scheme = url.scheme?.lowercased(), ["http", "https", "mailto"].contains(scheme) else { return }
        #if os(iOS)
        UIApplication.shared.open(url)
        #else
        NSWorkspace.shared.open(url)
        #endif
    }
}

#if os(iOS)
/// The screen's tap is recognised beside PDFKit's (a tap on a link both
/// follows it and is the screen's, which ignores it in Read).
extension PdfReaderView.Coordinator: UIGestureRecognizerDelegate {
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    /// A touch begins: the view's place is kept for Back before PDFKit
    /// follows a link under it.
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        MainActor.assumeIsolated { reader?.touchBegan() }
        return true
    }
}
#endif

#if os(macOS)
/// A click begins: the view's place is kept for Back before PDFKit
/// follows a link under it.
extension PdfReaderView.Coordinator: NSGestureRecognizerDelegate {
    func gestureRecognizer(_ g: NSGestureRecognizer, shouldAttemptToRecognizeWith event: NSEvent) -> Bool {
        MainActor.assumeIsolated { reader?.touchBegan() }
        return true
    }
}
#endif

#if os(iOS)
typealias PlatformTap = UITapGestureRecognizer
#else
typealias PlatformTap = NSClickGestureRecognizer
#endif

extension PdfReader {
    /// Turns to the next page and answers how long until that frame was
    /// committed (the page-turn budget's measure).
    func turnMeasured() async -> Duration? {
        guard let view, view.canGoToNextPage else { return nil }
        let began = ContinuousClock.now
        return await withCheckedContinuation { done in
            CATransaction.begin()
            CATransaction.setCompletionBlock { done.resume(returning: ContinuousClock.now - began) }
            view.goToNextPage(nil)
            CATransaction.commit()
        }
    }
}

/// Test builds: the PDF of HEARTH_TEST_PDF opened at start, and its
/// pages turned (HEARTH_TEST_PDF_TURNS), for the budgets measured with no
/// UI test attached (ci/apple/ui-tests.sh).
@MainActor
enum PdfBudget {
    static func openIfAsked(_ app: AppModel) async {
        guard let path = LaunchSettings.testOpenPdf else { return }
        // Signed in from the kept session first.
        for _ in 0..<100 where app.account == nil { try? await Task.sleep(for: .milliseconds(50)) }
        // Then as a person would: once the first screen is drawn and the
        // start has settled, so the start's own work is not counted.
        for _ in 0..<100 where app.budgets.starting { try? await Task.sleep(for: .milliseconds(50)) }
        try? await Task.sleep(for: .seconds(1))
        guard let entry = (try? app.core.fileEntry(path: path)) ?? nil else { return }
        app.openPdf(entry)
    }

    /// The screen's first page is on screen: the turns, when asked.
    static func turnIfAsked(_ reader: PdfReader, budgets: Budgets) async {
        let turns = LaunchSettings.testPdfTurns
        guard turns > 0 else { return }
        try? await Task.sleep(for: .seconds(1))
        for _ in 0..<turns {
            guard let d = await reader.turnMeasured() else { return }
            budgets.pdfPageTurned(in: d)
            try? await Task.sleep(for: .milliseconds(150))
        }
    }
}
