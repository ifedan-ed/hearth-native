// One web page kept loaded and hidden for opening office documents (and
// PDFs and books, which open in the same Hearth web app). Without it each
// open was a new page: a web ticket, Hearth's exchange, Hearth's code and
// the person's data, then the engine. With it an open is a move inside a
// page that has all of that already (Hearth's app bridge, window.hearthApp
// in web/src/lib/inApp.ts), and the page readies the editor ahead for the
// office documents Files shows (the editor's code and fonts, and an editor
// kept ready). As Android's links/KeptOffice.kt.
//
// It is made only on a network that is neither expensive nor constrained
// (Wi-Fi, not a hotspot or Low Data Mode), once the app has settled; it is
// dropped when idle at a memory warning and made again on the next warm. A Hearth
// without the bridge leaves opens as they were: open answers false.

import HearthCore
import HearthKit
import Network
import SwiftUI
import WebKit
#if os(iOS)
import UIKit
#endif

@MainActor
@Observable
final class KeptOffice {
    /// The session's kept page, for the file opens outside the shells
    /// (openEntry); set by the signed-in view while it is shown.
    static weak var current: KeptOffice?

    /// The open shown in the kept page (its title), or nil.
    var showing: KeptOpen?

    @ObservationIgnored private let places: WebPlaces
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let monitor = NWPathMonitor()
    @ObservationIgnored private var cheap = false
    @ObservationIgnored private var asked: Set<String> = []
    @ObservationIgnored private var waiting: Set<String> = []
    @ObservationIgnored private var askedAt = Date.distantPast
    @ObservationIgnored private var memoryWatch: NSObjectProtocol?
    @ObservationIgnored private var opening = 0
    @ObservationIgnored private var stopped = false

    /// The kept page's place among the web places.
    static let key = "office.kept"
    /// Where the kept page waits: Recent, a small page of Hearth's that
    /// lists recent documents (which readies the editor for them too).
    static let idle = "/files/recent"

    init(places: WebPlaces, core: any HearthProtocol) {
        self.places = places
        self.core = core
        monitor.pathUpdateHandler = { [weak self] path in
            let ok = path.status == .satisfied && !path.isExpensive && !path.isConstrained
            Task { @MainActor in self?.cheap = ok }
        }
        monitor.start(queue: .main)
        #if os(iOS)
        memoryWatch = NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.drop() }
        }
        #endif
    }

    /// The kept page, when it has loaded.
    private var page: WebPlace? {
        guard places.has(Self.key) else { return nil }
        let p = places.place(Self.key)
        return p.painted && !p.loading ? p : nil
    }

    /// Loads the kept page on a cheap network, if it is not there.
    func warm() async {
        guard !stopped, cheap, !places.has(Self.key) else { return }
        try? await places.open(Self.key, path: Self.idle, core: core)
    }

    /// Asks the kept page to ready the editor for an office document a
    /// list shows; the names are gathered for a second and asked for
    /// together, the same ones at most once a minute.
    func prepare(_ name: String) {
        guard cheap, page != nil else { return }
        if asked.contains(name) && Date().timeIntervalSince(askedAt) < 60 { return }
        let first = waiting.isEmpty
        waiting.insert(name)
        guard first else { return }
        Task {
            try? await Task.sleep(for: .seconds(1))
            let names = Array(waiting)
            waiting = []
            asked.formUnion(names)
            askedAt = Date()
            guard let page, let json = try? JSONEncoder().encode(names), let list = String(data: json, encoding: .utf8) else { return }
            _ = try? await page.view.evaluateJavaScript("window.hearthApp && window.hearthApp.prepare(\(list)); true")
        }
    }

    /// Opens `path` in the kept page and shows it: true when it did,
    /// false when there is no kept page or no bridge.
    func open(_ path: String, title: String) async -> Bool {
        guard !stopped, let page, let json = try? JSONEncoder().encode([path]), let arg = String(data: json, encoding: .utf8) else { return false }
        let js = "(function(p){if(!window.hearthApp)return false;window.hearthApp.open(p[0]);return true})(\(arg))"
        // The waiting page's title is not this file's: the bar shows
        // `title` until the opened page names itself.
        page.forgetTitle()
        // A memory warning can arrive before WebKit replies. Sign-out
        // still drops the page and invalidates a late reply.
        opening += 1
        defer { opening -= 1 }
        guard (try? await page.view.evaluateJavaScript(js)) as? Bool == true, !stopped else { return false }
        showing = KeptOpen(title: title)
        return true
    }

    /// Closed: the kept page goes back to where it waits (the open's
    /// screen goes, and with it its editor).
    func close() {
        showing = nil
        page?.view.evaluateJavaScript("history.back()")
    }

    /// Drops the kept page (a memory warning; signed out).
    func drop() {
        guard stopped || (showing == nil && opening == 0) else { return }
        places.drop(Self.key)
        asked = []
    }

    /// The kept page's place, for its screen.
    var place: WebPlace { places.place(Self.key) }

    /// Signed out: the watches stop and the page goes.
    func stop() {
        stopped = true
        monitor.cancel()
        if let memoryWatch { NotificationCenter.default.removeObserver(memoryWatch) }
        memoryWatch = nil
        showing = nil
        drop()
    }
}

/// An open shown in the kept page, as a cover's item.
struct KeptOpen: Identifiable {
    let id = UUID()
    let title: String
}

/// The kept page as a screen over everything, with Done.
struct KeptSheet: View {
    let kept: KeptOffice
    let open: KeptOpen

    var body: some View {
        NavigationStack {
            WebScreenView(place: kept.place, title: open.title, followsPage: true, done: kept.close)
        }
        #if os(macOS)
        .frame(minWidth: 640, minHeight: 480)
        #endif
    }
}
