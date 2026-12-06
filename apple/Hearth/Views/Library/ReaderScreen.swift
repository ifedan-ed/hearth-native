// The reader (iPhone and iPad): a book's page (EPUBPage, Readium) under a
// bar with Close, the title, Contents, Aa (text size, theme, scroll or
// pages) and Read Aloud. It opens at the place Hearth keeps, saves the
// place as one reads, draws the highlights, and reads aloud from the
// first sentence on screen, the sentence highlighted and followed through
// pages and chapters, on with the screen locked (SystemSpeech).

#if os(iOS)
import HearthCore
import HearthKit
import os
@preconcurrency import ReadiumNavigator
import SwiftUI
import UIKit

struct ReaderScreen: View {
    let request: BookRequest
    let close: () -> Void
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase
    @State private var model: ReaderModel
    @State private var handle: EPUBHandle?
    @State private var failed: String?
    @State private var aloud: AloudController?
    @State private var nowPlaying: AloudNowPlaying?
    @State private var contentsShown = false
    @State private var displayShown = false
    @AppStorage(ReaderDisplay.sizeKey) private var textSize = 1.0
    @AppStorage(ReaderDisplay.themeKey) private var theme = ReaderDisplay.Theme.auto
    @AppStorage(ReaderDisplay.scrollKey) private var scroll = true

    init(request: BookRequest, core: any HearthProtocol, budgets: Budgets, close: @escaping () -> Void) {
        self.request = request
        self.close = close
        _model = State(initialValue: ReaderModel(core: core, fileId: request.fileId, budgets: budgets))
    }

    var body: some View {
        NavigationStack {
            page
                .navigationTitle(model.title.isEmpty ? request.title : model.title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { bar }
                .safeAreaInset(edge: .bottom) {
                    if let aloud, aloud.isActive { AloudBar(aloud: aloud) }
                }
                .overlay(alignment: .bottom) { notice }
        }
        .task {
            #if HEARTH_TEST_SEAMS
            logLandings()
            #endif
            await load()
        }
        .task(id: handle != nil) { await jumpForBudget() }
        .onChange(of: model.marks) { handle?.drawMarks(model.marks) }
        .onChange(of: model.moveTo) {
            guard let to = model.moveTo else { return }
            Task {
                await handle?.go(to)
                model.movedToSeen()
            }
        }
        .onChange(of: aloud?.piece) { pieceChanged() }
        .onChange(of: aloud?.state) { nowPlaying?.playing(aloud?.state == .playing) }
        .onChange(of: phase) { if phase != .active { Task { await model.flush() } } }
        .onDisappear {
            Task { await model.flush() }
            aloud?.stop()
            nowPlaying?.end()
            // The shelf is back: the web views this open took are made
            // again for the next one.
            ReaderPrep.prepareWebViews()
        }
        .sheet(isPresented: $contentsShown) {
            ReaderContents(model: model) { entry in
                contentsShown = false
                guard let to = model.location(of: entry) else { return }
                Task { await handle?.go(to) }
            }
            .presentationDetents([.medium, .large])
        }
        .sheet(isPresented: $displayShown) {
            ReaderDisplay(textSize: $textSize, theme: $theme, scroll: $scroll)
                .presentationDetents([.medium, .large])
        }
    }

    /// The page, once the book and its bytes are known.
    @ViewBuilder private var page: some View {
        if let handle, let start = model.opening {
            EPUBPage(handle: handle, start: start, preferences: preferences, model: model)
                .ignoresSafeArea(edges: .bottom)
                // The UI tests read the place and the sentence read aloud.
                .overlay(alignment: .topLeading) { probes }
        } else if let failed = failed ?? model.failed {
            VStack(spacing: 12) {
                HearthIcon(name: "ic_app_library", size: 48)
                Text(failed).font(.headline)
            }
            .foregroundStyle(Color(colours.muted))
            .accessibilityIdentifier("reader.failed")
        } else {
            ProgressView().accessibilityIdentifier("reader.loading")
        }
    }

    /// Invisible elements whose values the UI tests read: the first words
    /// on the page, and the sentence read aloud. Test builds only (VoiceOver
    /// reads the page itself).
    @ViewBuilder private var probes: some View {
        #if HEARTH_TEST_SEAMS
        VStack {
            Color.clear.frame(width: 1, height: 1)
                .accessibilityElement()
                .accessibilityLabel("Place")
                .accessibilityValue(model.words)
                .accessibilityIdentifier("reader.place")
            Color.clear.frame(width: 1, height: 1)
                .accessibilityElement()
                .accessibilityLabel("Reading")
                .accessibilityValue(aloud?.piece?.text ?? "")
                .accessibilityIdentifier("aloud.piece")
        }
        .allowsHitTesting(false)
        #endif
    }

    @ToolbarContentBuilder private var bar: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button(action: close) {
                Label { Text("Close") } icon: { Image("ic_close") }
            }
            .accessibilityIdentifier("reader.close")
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Button { contentsShown = true } label: {
                Label { Text("Contents") } icon: { Image("ic_contents") }
            }
            .disabled(model.contents.isEmpty)
            .accessibilityIdentifier("reader.contents")
            Button { displayShown = true } label: {
                Label { Text("Text Size") } icon: { Image("ic_text_size") }
            }
            .accessibilityIdentifier("reader.display")
            Button { Task { await readAloud() } } label: {
                Label { Text(aloud?.isActive == true ? "Stop Reading" : "Read Aloud") } icon: { Image("ic_read_aloud") }
            }
            .disabled(handle == nil)
            .accessibilityIdentifier("reader.aloud")
        }
    }

    @ViewBuilder private var notice: some View {
        if let text = model.notice ?? aloud?.notice {
            Text(text)
                .padding(12)
                .background(.bar, in: Capsule())
                .padding()
                .task {
                    try? await Task.sleep(for: .seconds(4))
                    model.noticeSeen()
                    aloud?.noticeSeen()
                }
        }
    }

    /// The display settings as Readium's preferences.
    private var preferences: EPUBPreferences {
        let t: ReadiumNavigator.Theme = switch theme {
        case .auto: scheme == .dark ? .dark : .light
        case .light: .light
        case .sepia: .sepia
        case .dark: .dark
        }
        return EPUBPreferences(fontSize: textSize, scroll: scroll, theme: t)
    }

    /// The book from the device (or Hearth), its bytes, the publication;
    /// then Hearth's copy for a newer place and highlights. A book read
    /// here before starts its parse at once (kept from the shelf or an
    /// earlier open when the bytes are the same), while the model reads
    /// the place's words.
    private func load() async {
        let core = app.core
        let fileId = request.fileId
        let keptPath = (try? core.readerBookKept(fileId: fileId))?.path
        if let keptPath { ReaderPrep.start(fileId: fileId, path: keptPath, core: core) }
        await model.open()
        model.step("book")
        guard let book = model.book else { return }
        switch await ReaderPrep.publication(fileId: fileId, path: book.path, core: core) {
        case .success(let p): handle = EPUBHandle(publication: p)
        case .failure(let e as EPUBFileError): failed = e.localizedDescription
        case .failure(let e): failed = CoreErrors.message(e)
        }
        model.step("publication")
        handle?.drawMarks(model.marks)
        await model.refresh()
    }

    #if HEARTH_TEST_SEAMS
    /// Test builds: each open's and jump's landing logged with the words
    /// (the start of the place's against the first shown), beside the
    /// budgets' at-place, so a miss in ci/apple/ui-tests.sh's run says
    /// where the page was. Never in a release build: these are a book's
    /// words.
    private func logLandings() {
        let log = Logger(subsystem: "com.danvics.hearth", category: "budget")
        model.landed = { l in
            let shown = String(ReaderLanding.loose(l.shown).prefix(80))
            let line = "budget reader-words \(l.what) at-place=\(l.atPlace ? 1 : 0) wanted=\"\(l.wanted)\" shown=\"\(shown)\""
            log.notice("\(line, privacy: .public)")
        }
    }
    #endif

    /// Test builds (HEARTH_TEST_LIBRARY=ID:jump, the chapter jump's
    /// budget): once the page is up, the last chapter of the contents
    /// gone to, as a tap in Contents would. Four seconds after the page
    /// is up: ci/apple/ui-tests.sh takes its picture of the open first.
    private func jumpForBudget() async {
        guard handle != nil, LaunchSettings.testLibrary?.hasSuffix(":jump") == true else { return }
        try? await Task.sleep(for: .seconds(4))
        guard let entry = model.contents.last(where: { model.readingIndex(of: $0.chapter) != nil }),
              let to = model.location(of: entry) else { return }
        await handle?.go(to)
    }

    /// Read Aloud: from the first sentence on screen; again, it stops.
    private func readAloud() async {
        if let aloud, aloud.isActive {
            aloud.stop()
            return
        }
        guard let start = await model.aloudStart(), let book = model.book else { return }
        if aloud == nil {
            do {
                let run = try app.core.readerAloud(fileId: request.fileId)
                let core = app.core
                aloud = AloudController(run: run, engine: SystemSpeech(), language: book.language) {
                    // The core's defaults when its settings cannot be read.
                    (try? core.readerSpeech()) ?? SpeechSettings(voice: "", speed: 1)
                }
            } catch {
                model.notice = CoreErrors.message(error)
                return
            }
        }
        guard let aloud else { return }
        let np = nowPlaying ?? AloudNowPlaying(aloud: aloud)
        nowPlaying = np
        np.show(title: book.title, author: book.author, cover: await cover())
        await aloud.start(chapter: start.chapter, offset: start.offset)
    }

    /// The sentence read aloud moved: highlighted, and the page follows.
    private func pieceChanged() {
        let piece = aloud?.piece
        handle?.drawAloud(piece, tint: UIColor(Color(colours.accent)).withAlphaComponent(0.35))
        if let piece { Task { await handle?.follow(piece) } }
        nowPlaying?.playing(aloud?.state == .playing)
    }

    /// The book's cover for the lock screen.
    private func cover() async -> UIImage? {
        guard let library = app.library, let b = library.books.first(where: { $0.fileId == request.fileId }),
              let path = await library.cover(b, px: 600) else { return nil }
        return UIImage(contentsOfFile: path)
    }
}

/// The player under the page while reading aloud: previous sentence,
/// play or pause, next sentence, stop.
struct AloudBar: View {
    let aloud: AloudController
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(spacing: 36) {
            Button { Task { await aloud.previous() } } label: {
                Label { Text("Previous Sentence") } icon: { Image("ic_previous") }
            }
            .accessibilityIdentifier("aloud.previous")
            Button { aloud.toggle() } label: {
                Label { Text(aloud.state == .paused ? "Play" : "Pause") } icon: {
                    Image(aloud.state == .paused ? "ic_play" : "ic_pause")
                }
            }
            .accessibilityIdentifier("aloud.toggle")
            Button { Task { await aloud.next() } } label: {
                Label { Text("Next Sentence") } icon: { Image("ic_next") }
            }
            .accessibilityIdentifier("aloud.next")
            Button { aloud.stop() } label: {
                Label { Text("Stop") } icon: { Image("ic_close") }
            }
            .accessibilityIdentifier("aloud.stop")
        }
        .labelStyle(.iconOnly)
        .font(.title2)
        .padding(.horizontal, 24)
        .padding(.vertical, 12)
        .background(.bar, in: Capsule())
        .padding(.bottom, 8)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("aloud.bar")
    }
}

/// The book's contents; a chapter read apart (not in the reading order)
/// is shown but cannot be gone to from here.
struct ReaderContents: View {
    let model: ReaderModel
    let go: (BookTocEntry) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List(Array(model.contents.enumerated()), id: \.offset) { item in
                let i = item.offset
                let entry = item.element
                let reachable = model.readingIndex(of: entry.chapter) != nil
                Button { go(entry) } label: {
                    HStack {
                        Text(entry.title)
                            .fontWeight(entry.chapter == model.chapter ? .semibold : .regular)
                            .padding(.leading, CGFloat(entry.depth) * 16)
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!reachable)
                .accessibilityIdentifier("contents.\(i)")
            }
            .navigationTitle("Contents")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
    }
}

/// Aa: the text's size, the page's theme, and scroll or pages (the web's
/// reader scrolls by default).
struct ReaderDisplay: View {
    enum Theme: String, CaseIterable {
        case auto, light, sepia, dark

        var title: String { rawValue.capitalized }
    }

    static let sizeKey = "reader.textSize"
    static let themeKey = "reader.theme"
    static let scrollKey = "reader.scroll"
    /// Readium's font size bounds (a share of the publisher's size).
    static let sizes: ClosedRange<Double> = 0.6...2.5

    @Binding var textSize: Double
    @Binding var theme: Theme
    @Binding var scroll: Bool

    var body: some View {
        NavigationStack {
            Form {
                HStack {
                    Button { textSize = max(Self.sizes.lowerBound, textSize - 0.1) } label: {
                        Text("A").font(.body)
                    }
                    .accessibilityLabel("Smaller Text")
                    .accessibilityIdentifier("display.smaller")
                    Spacer()
                    Text("\(Int((textSize * 100).rounded()))%").monospacedDigit()
                    Spacer()
                    Button { textSize = min(Self.sizes.upperBound, textSize + 0.1) } label: {
                        Text("A").font(.title)
                    }
                    .accessibilityLabel("Larger Text")
                    .accessibilityIdentifier("display.larger")
                }
                .buttonStyle(.borderless)
                Picker("Theme", selection: $theme) {
                    ForEach(Theme.allCases, id: \.self) { Text($0.title).tag($0) }
                }
                .accessibilityIdentifier("display.theme")
                Picker("Layout", selection: $scroll) {
                    Text("Scroll").tag(true)
                    Text("Pages").tag(false)
                }
                .pickerStyle(.segmented)
                .accessibilityIdentifier("display.layout")
            }
            .navigationTitle("Text")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}
#endif
