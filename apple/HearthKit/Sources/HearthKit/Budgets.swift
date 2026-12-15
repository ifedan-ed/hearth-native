// The speed budgets the app measures on itself (plan 5.4).

import Foundation

/// One measurement against a budget.
public enum BudgetMeasurement: Equatable, Sendable {
    /// From the process's start to the first row of the Files list drawn
    /// from the cache, when the app opened signed in (budget: 400 ms on a
    /// phone, 300 ms on a desktop); `sinceMain` is the part from the app's
    /// own code starting (the rest is the system's launch and the loader).
    case coldStartToFiles(Duration, sinceMain: Duration)
    /// From opening a folder to its first row drawn, when its rows were
    /// on the device (budget: 50 ms for 10,000 entries); `toView` is the
    /// part until the folder's view was on screen, `pagesRead` how many
    /// pages of rows the list had asked for (a lazy list asks for one).
    case folderFirstRows(entries: Int, Duration, toView: Duration?, pagesRead: Int)
    /// A step of the first start, from the app's own code starting: where
    /// a cold start's time goes.
    case startStep(String, Duration)
    /// The floor: from the process's start to an empty window's first
    /// appearance (one Text, no core), in the same build. On a simulator
    /// or a virtual Mac the cold start is judged above it (the app's own
    /// cost), the machine's own launch cost taken out; ci/apple/ui-tests.sh.
    case floor(Duration)
    /// A transfer through the background session, end to end (budget, plan
    /// 5.4 as N1 adds it: 40 MB/s down, 25 MB/s up against the stand-in).
    case transfer(upload: Bool, bytes: Int64, Duration)
    /// The transfer budget's run stopped before it could time both
    /// transfers: `at` names the step (a fixed word, no names or paths),
    /// so a run with no measurement says why instead of nothing.
    case transferStopped(at: String)

    /// Notes' list read from the device and grouped (budget: 100 ms).
    case notesList(rows: Int, Duration)
    /// From asking for a note to its first lines drawn (budget: 100 ms).
    case noteOpen(lines: Int, Duration)
    /// The Copilot's chats read from the device (budget: 100 ms).
    case copilotList(chats: Int, Duration)
    /// A streamed update of an answer taken into the model (its share of
    /// "drawn within a frame of arriving": budget 16 ms).
    case copilotUpdate(Duration)
    /// A run of keystrokes in a note: the median and the slowest but one
    /// in twenty of each one's handling (budget: a frame, 16 ms).
    case noteTyping(keys: Int, median: Duration, p95: Duration)
    /// From asking for a PDF whose copy is on the device to its first page
    /// on screen (budget: 200 ms), with when (from the same start) the
    /// copy was found, the core's document open, and the pages asked for.
    case pdfFirstPage(Duration, copy: Duration?, doc: Duration?, ready: Duration?)
    /// From a page turn asked to its frame done (budget: a frame, 16 ms).
    case pdfPageTurn(Duration)

    /// The Library's shelf read from the device to its first rows drawn
    /// (budget: the web Library's shelf, never slower; ci/apple/ui-tests.sh).
    case libraryShelf(books: Int, Duration)
    /// From asking for a book to its page drawn at the kept place.
    case bookOpen(Duration)
    /// From a chapter chosen in Contents to its page drawn.
    case chapterJump(Duration)
    /// A step of a book's open or of a chapter jump, timed from its start:
    /// where those budgets' time goes (`open-publication`, `jump-go`).
    case readerStep(String, Duration)
    /// Where a book's open (`open`) or a chapter jump (`jump`) first drew:
    /// at the place asked for or not. The speed budgets count only if the
    /// page also got there (ci/apple/ui-tests.sh).
    case readerLanded(String, atPlace: Bool)

    /// The line the app logs and CI reads (ci/apple/ui-tests.sh). No names
    /// or paths: only what was measured.
    public var line: String {
        switch self {
        case .coldStartToFiles(let d, let main): "budget cold-start-files ms=\(Self.ms(d)) main-ms=\(Self.ms(main))"
        case .folderFirstRows(let n, let d, let view, let pages):
            "budget folder-first-rows entries=\(n) ms=\(Self.ms(d)) view-ms=\(view.map(Self.ms) ?? "-") pages=\(pages)"
        case .startStep(let name, let d): "budget start-step \(name) ms=\(Self.ms(d))"
        case .notesList(let n, let d): "budget notes-list rows=\(n) ms=\(Self.ms(d))"
        case .noteOpen(let n, let d): "budget note-open lines=\(n) ms=\(Self.ms(d))"
        case .copilotList(let n, let d): "budget copilot-list chats=\(n) ms=\(Self.ms(d))"
        case .copilotUpdate(let d): "budget copilot-update ms=\(Self.ms(d))"
        case .noteTyping(let n, let median, let p95):
            "budget note-typing keys=\(n) median-ms=\(Self.ms(median)) p95-ms=\(Self.ms(p95))"
        case .pdfFirstPage(let d, let copy, let doc, let ready):
            "budget pdf-first-page ms=\(Self.ms(d)) copy-ms=\(copy.map(Self.ms) ?? "-") doc-ms=\(doc.map(Self.ms) ?? "-") ready-ms=\(ready.map(Self.ms) ?? "-")"
        case .pdfPageTurn(let d): "budget pdf-page-turn ms=\(Self.ms(d))"
        case .libraryShelf(let n, let d): "budget library-shelf books=\(n) ms=\(Self.ms(d))"
        case .bookOpen(let d): "budget book-open ms=\(Self.ms(d))"
        case .chapterJump(let d): "budget chapter-jump ms=\(Self.ms(d))"
        case .readerStep(let name, let d): "budget reader-step \(name) ms=\(Self.ms(d))"
        case .readerLanded(let what, let ok): "budget reader-landed \(what) at-place=\(ok ? 1 : 0)"
        case .floor(let d): "budget floor ms=\(Self.ms(d))"
        case .transfer(let up, let bytes, let d):
            "budget transfer \(up ? "up" : "down") bytes=\(bytes) ms=\(Self.ms(d)) mbs=\(String(format: "%.1f", Self.megabytesPerSecond(bytes, d)))"
        case .transferStopped(let at): "budget transfer-stopped at=\(at)"
        }
    }

    /// Decimal megabytes a second.
    public static func megabytesPerSecond(_ bytes: Int64, _ d: Duration) -> Double {
        let (s, atto) = d.components
        let secs = Double(s) + Double(atto) / 1e18
        return secs > 0 ? Double(bytes) / 1e6 / secs : 0
    }

    /// Milliseconds with one decimal.
    public static func ms(_ d: Duration) -> String {
        let (s, atto) = d.components
        let ms = Double(s) * 1000 + Double(atto) / 1e15
        return String(format: "%.1f", ms)
    }
}

/// Collects the measurements and hands them to the app's sink (a log on
/// Apple platforms). Cheap enough to stay on in release builds.
@MainActor
public final class Budgets {
    private let sinceProcessStart: () -> Duration?
    private let report: (BudgetMeasurement) -> Void
    /// When the app's own code started: the budgets are made first.
    private let made = ContinuousClock.now
    /// Set when the app opened signed in: the next first rows drawn end
    /// the cold start.
    private var coldStartOpen = false
    private var stepsSeen: Set<String> = []

    /// Made first thing at start. `sinceProcessStart` answers how long ago the process started (the
    /// kernel's own start time on Apple platforms).
    public init(sinceProcessStart: @escaping () -> Duration?, report: @escaping (BudgetMeasurement) -> Void) {
        self.sinceProcessStart = sinceProcessStart
        self.report = report
    }

    /// How many keystrokes make one typing measurement.
    static let typingRun = 40
    private var keystrokes: [Duration] = []

    /// Notes' list was read and grouped.
    func copilotListed(chats: Int, in d: Duration) {
        report(.copilotList(chats: chats, d))
    }

    func copilotUpdated(in d: Duration) {
        report(.copilotUpdate(d))
    }

    func notesListed(rows: Int, in d: Duration) {
        report(.notesList(rows: rows, d))
    }

    /// A note's first lines were drawn.
    func noteOpened(lines: Int, in d: Duration) {
        report(.noteOpen(lines: lines, d))
    }

    /// A keystroke was handled; every ``typingRun`` of them are reported
    /// as one measurement (a line per key would flood the log).
    func noteTyped(in d: Duration) {
        keystrokes.append(d)
        guard keystrokes.count >= Self.typingRun else { return }
        let sorted = keystrokes.sorted()
        keystrokes = []
        report(.noteTyping(keys: sorted.count, median: sorted[sorted.count / 2],
                           p95: sorted[min(sorted.count - 1, sorted.count * 95 / 100)]))
    }

    /// A PDF's first page reached the screen.
    public func pdfFirstPageShown(in d: Duration, copy: Duration? = nil, doc: Duration? = nil, ready: Duration? = nil) {
        report(.pdfFirstPage(d, copy: copy, doc: doc, ready: ready))
    }

    /// The cold start is still being measured (its first screen not drawn).
    public var starting: Bool { coldStartOpen }

    /// A PDF's page turn reached the screen.
    public func pdfPageTurned(in d: Duration) {
        report(.pdfPageTurn(d))
    }

    /// The Library's shelf drew its first rows.
    func libraryShown(books: Int, in d: Duration) {
        report(.libraryShelf(books: books, d))
    }

    /// A book's page was drawn at its place.
    func bookOpened(in d: Duration) {
        report(.bookOpen(d))
    }

    /// A chapter chosen in Contents was drawn.
    func chapterJumped(in d: Duration) {
        report(.chapterJump(d))
    }

    /// A step of a book's open or of a chapter jump was reached.
    func readerStep(_ name: String, in d: Duration) {
        report(.readerStep(name, d))
    }

    /// Where an open or a jump first drew was checked.
    func readerLanded(_ what: String, atPlace: Bool) {
        report(.readerLanded(what, atPlace: atPlace))
    }

    /// A transfer measured (the budgets' test seam).
    public func transferred(upload: Bool, bytes: Int64, in d: Duration) {
        report(.transfer(upload: upload, bytes: bytes, d))
    }

    /// The transfer budget's run stopped at `step` (no measurement follows).
    public func transferStopped(at step: String) {
        report(.transferStopped(at: step))
    }

    /// A step of a cold start (the views' first appearances), once each.
    public func step(_ name: String) {
        guard coldStartOpen, !stepsSeen.contains(name) else { return }
        stepsSeen.insert(name)
        report(.startStep(name, ContinuousClock.now - made))
    }

    /// The app opened signed in, with the Files list to come from the cache.
    func coldStartBegan() {
        coldStartOpen = true
    }

    /// A folder drew its first row; `sinceOpen` is from the folder's model
    /// being made.
    func firstRowsShown(entries: Int, sinceOpen: Duration, toView: Duration?, pagesRead: Int) {
        report(.folderFirstRows(entries: entries, sinceOpen, toView: toView, pagesRead: pagesRead))
        if coldStartOpen {
            coldStartOpen = false
            if let d = sinceProcessStart() { report(.coldStartToFiles(d, sinceMain: ContinuousClock.now - made)) }
        }
    }

    /// Home drew its recent files from the cache: the app's first screen
    /// with content, which ends the cold start (the app opens on Home).
    public func homeShown() {
        guard coldStartOpen else { return }
        coldStartOpen = false
        if let d = sinceProcessStart() { report(.coldStartToFiles(d, sinceMain: ContinuousClock.now - made)) }
    }

    /// The floor's empty window appeared (HEARTH_TEST_FLOOR, test builds).
    public func floorShown() {
        if let d = sinceProcessStart() { report(.floor(d)) }
    }

    /// Something other than cached rows came first (sign-in, an empty
    /// cache): this start is not a cold start from the cache.
    func coldStartAbandoned() {
        coldStartOpen = false
    }
}
