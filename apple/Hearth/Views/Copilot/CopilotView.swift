// The Copilot (plan section 7): its chats and the chat open. Phones show
// one at a time (the chat first; its bar's Chats button shows the list);
// iPad and the Mac show the list beside the chat. It opens from the
// button that leads the bars of Home, Files, Notes and the Library
// (section 0), over the shell. A turn is CopilotTurn.swift, the history
// CopilotHistory.swift, the cards CopilotCards.swift.

import AVFoundation
import HearthCore
import HearthKit
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// Whether the Copilot is shown over the shell, and whether the account
/// has it (its button shows then). Shared: toolbar items are drawn by the
/// window's toolbar on the Mac, outside the stack's environment.
@MainActor
@Observable
final class CopilotPresence {
    static let shared = CopilotPresence()
    var shown = false
    /// The app, set once at start (Startup).
    weak var app: AppModel?

    /// Read from the app itself, so it is right at a bar's first drawing:
    /// the Mac's window toolbar does not draw a toolbar's content again
    /// when a value it read changes afterwards, and a copy set after the
    /// shell's first frame left the first Home after sign-in with no
    /// Copilot button (testCopilot on the Mac).
    var available: Bool { app?.copilot != nil }
}

/// The Copilot's button, on the leading side of a main place's bar.
struct CopilotToolbarButton: ToolbarContent {
    var body: some ToolbarContent {
        if CopilotPresence.shared.available {
            ToolbarItem(placement: Self.placement) {
                Button { CopilotPresence.shared.shown = true } label: {
                    Label { Text("Copilot") } icon: { Image("ic_copilot") }
                }
                .accessibilityIdentifier("copilot.open")
            }
        }
    }

    static var placement: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .navigation
        #endif
    }
}

/// The Copilot over the shell: a full screen on phones, a large sheet on
/// iPad and the Mac.
struct CopilotPresentation: ViewModifier {
    @Environment(AppModel.self) private var app
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        @Bindable var presence = CopilotPresence.shared
        content
            // Leaving the app: a deletion still offered for Undo is done.
            .onChange(of: phase) { if phase == .background, let c = app.copilot { Task { await c.deletePending() } } }
            #if os(iOS)
            .fullScreenCover(isPresented: $presence.shown) { screen }
            #else
            // The sheet starts below this window's toolbar. Leave room
            // for the chat search field and the edges of the sheet.
            .background {
                GeometryReader { window in
                    let insets = window.safeAreaInsets
                    let width = window.size.width - insets.leading - insets.trailing
                    let height = window.size.height - insets.top - insets.bottom
                    Color.clear.sheet(isPresented: $presence.shown) {
                        screen
                            .frame(width: min(860, max(0, width - 32)), height: min(600, max(0, height - 32)))
                            .presentationSizing(.fitted)
                    }
                }
            }
            #endif
    }

    @ViewBuilder private var screen: some View {
        if let copilot = app.copilot {
            CopilotScreen(model: copilot, core: app.core) { link in
                // A Hearth link (a source, Show in Files): the app's own
                // place, the Copilot closed over it; else the browser.
                let url = URL(string: link, relativeTo: app.links.origin)?.absoluteURL
                guard let url else { return }
                if app.open(url, fromApp: true) {
                    CopilotPresence.shared.shown = false
                } else {
                    #if os(iOS)
                    UIApplication.shared.open(url)
                    #else
                    NSWorkspace.shared.open(url)
                    #endif
                }
            }
        }
    }
}

struct CopilotScreen: View {
    let model: CopilotModel
    let core: any HearthProtocol
    let link: (String) -> Void
    @Environment(\.horizontalSizeClass) private var size
    @State private var listing = false
    @State private var draft = ""
    /// Read aloud, for the screen's life (made with it: an empty view has
    /// nothing a task could start from).
    @State private var aloud: CopilotAloud

    init(model: CopilotModel, core: any HearthProtocol, link: @escaping (String) -> Void) {
        self.model = model
        self.core = core
        self.link = link
        _aloud = State(initialValue: CopilotAloud(core: model.core, player: AudioFilePlayer()) { [model] words in
            model.failed(words)
        })
    }

    var body: some View {
        Group {
            if size == .compact {
                NavigationStack {
                    ChatView(model: model, aloud: aloud, core: core, wide: false, list: { listing = true }, draft: $draft, link: link)
                        .navigationDestination(isPresented: $listing) {
                            ChatList(model: model, core: core) { id in
                                listing = false
                                if id != 0 { Task { await model.open(id) } }
                            }
                        }
                }
            } else {
                NavigationSplitView {
                    ChatList(model: model, core: core) { id in if id != 0 { Task { await model.open(id) } } }
                        #if os(iOS)
                        .toolbar { closeItem }
                        #endif
                } detail: {
                    NavigationStack {
                        ChatView(model: model, aloud: aloud, core: core, wide: true, list: nil, draft: $draft, link: link)
                    }
                }
            }
        }
        .task {
            if model.chat == nil { model.newChat() }
            await model.refresh()
        }
        .onDisappear { aloud.stop() }
    }

    #if os(iOS)
    private var closeItem: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button("Close") { CopilotPresence.shared.shown = false }.accessibilityIdentifier("copilot.close")
        }
    }
    #endif
}

/// The retry stays with the list or chat it reads. Cached data stays usable.
struct CopilotOffline: View {
    let identifier: String
    let retry: () -> Void

    var body: some View {
        HStack {
            Label("Offline", systemImage: "wifi.slash").foregroundStyle(.secondary)
            Spacer()
            Button("Retry", action: retry)
                .accessibilityIdentifier(identifier)
        }
    }
}

/// The chat open: its turns, the answer drawn as it streams, the field.
private struct ChatView: View {
    let model: CopilotModel
    let aloud: CopilotAloud
    let core: any HearthProtocol
    let wide: Bool
    let list: (() -> Void)?
    /// What is typed (the screen's, so that it stays when the width
    /// changes).
    @Binding var draft: String
    let link: (String) -> Void

    /// Where the chat is scrolled: at its end from the first draw, then by
    /// the person or the following (scrolled to an offset, never to a
    /// turn, so the stack is not made the scroll's targets).
    @State private var position = ScrollPosition(edge: .bottom)
    /// Whether the chat follows its end as it grows, the web's rule
    /// (Thread.tsx): only while the person is at the end (within
    /// `ChatFollow.near`). Any move up by their hand stops it until they
    /// come back to the end or tap Jump to latest (Maintainer, 2026-12-07 and
    /// 2026-12-13: the answer kept pulling him down while he read above).
    @State private var follows = true
    /// The chat is being scrolled: the person's finger, its fling, or a
    /// scroll the system animates (VoiceOver's, the status bar's). Only
    /// such a move up stops the following (ChatFollow.Mark), and nothing
    /// is scrolled to the end meanwhile (a word's scroll to the end fought
    /// the finger and stopped the fling).
    @State private var scrolled = false
    /// What the following reads and writes at each change of the scroll's
    /// geometry (a box: it changes every frame of a scroll, and a state
    /// changed every frame drew the chat again every frame).
    @State private var notes = FollowNotes()
    /// Each change of the following with the geometry that made it, kept
    /// only when a UI test asks (HEARTH_TEST_FOLLOW): its failures say why.
    @State private var trace: [String] = []
    private static let tracing = ProcessInfo.processInfo.environment["HEARTH_TEST_FOLLOW"] == "1"
    /// The keyboard shortcuts' list is shown.
    @State private var shortcuts = false
    /// The field has the focus (Shift+Esc gives it).
    @FocusState private var typing: Bool

    var body: some View {
        ScrollView {
            // A plain stack, not a lazy one: a chat holds its newest ten
            // turns and twenty more for each More, so every turn is laid
            // out and the scroll's geometry is exact. In a lazy stack,
            // turns above the screen had guessed heights, corrected as they
            // came near; with a flick up while an answer was written (the
            // iPhone, default text size) the stack's placing and its turns'
            // appear phases fed each other for good, and the main thread
            // never left SwiftUI's update (sampled: GraphHost.flushTransactions
            // running LazyLayoutViewCache's AllItemsPhaseMutation again and
            // again). Exact geometry is also what the following reads.
            VStack(alignment: .leading, spacing: 20) {
                if model.more {
                    Button("More") { Task { await model.older() } }.frame(maxWidth: .infinity)
                        .accessibilityIdentifier("copilot.older")
                }
                ForEach(model.turns, id: \.key) { t in
                    TurnView(model: model, aloud: aloud, turn: t, isLast: t.key == model.turns.last?.key, link: link)
                }
            }
            .frame(maxWidth: 760)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity)
        }
        .accessibilityIdentifier("copilot.turns")
        .background {
            if Self.tracing {
                Text(" ").accessibilityLabel(trace.joined(separator: "; ")).accessibilityIdentifier("copilot.followTrace")
            }
        }
        .scrollPosition($position)
        // Every change of the scroll's geometry, after its layout, as the
        // web's scroll and resize handlers: a move up stops the following,
        // coming near the end starts it again; while it follows, anything
        // that grew (words, a table or picture drawn, a step opened, the
        // keyboard, a finished turn's actions row) is scrolled to. From
        // here and not when the turn changes: a scroll asked for at the
        // change ran before the new layout and left what it added out of
        // view (a finished turn's actions row lay under the field).
        //
        // While it follows, the offset is held at the end from this
        // layout's numbers, both ways: not by the bottom edge (asked while
        // the keyboard came up, the edge's scroll overshot by about the
        // keyboard's height and left the chat blank above the field), and
        // also back from past the end (the keyboard put away leaves the
        // offset where it was, blank below the end).
        .onScrollGeometryChange(for: ChatGeometry.self) { ChatGeometry($0) } action: { was, now in
            notes.endY = now.endY
            let next = notes.mark.follows(follows, was: was.place, now: now.place, scrolled: scrolled)
            if Self.tracing, next != follows {
                trace = Array((trace + ["\(next ? "on" : "off") top \(Int(now.place.top)) below \(Int(now.place.below)) scrolled \(scrolled)"]).suffix(12))
            }
            follows = next
            // Only when the end itself moved since it was last scrolled to:
            // the scroll's own changes of the geometry ask for nothing (asked
            // again at every change, the chat scrolled on without end while
            // words came with the keyboard up, and the app never went idle).
            if follows, !scrolled, abs(now.endY - notes.asked) > 1 { scrollToEnd() }
        }
        .onScrollPhaseChange { _, phase in
            scrolled = phase != .idle
            // Let go (or a system scroll over) while following: whatever
            // came meanwhile, to its end.
            if follows, phase == .idle { scrollToEnd() }
        }
        // A new answer (a question sent, Answer again, Continue, a proposal
        // decided) and another chat opened: to the end once, following.
        .onChange(of: model.writing) { _, now in if now { toEnd() } }
        .onChange(of: model.chat) { toEnd() }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 8) {
                // While an answer is written and the chat does not follow:
                // back to its end, following again (the web's: shown while
                // away from the end and live).
                if !follows && model.writing {
                    Button(action: toEnd) {
                        Label("Jump to latest", systemImage: "arrow.down")
                    }
                    .buttonStyle(.glass)
                    .accessibilityIdentifier("copilot.jump")
                }
                if model.threadOffline, let id = model.chat, !model.writing {
                    CopilotOffline(identifier: "copilot.retry.chat") {
                        Task { await model.retryThread(id) }
                    }
                    .padding(.horizontal, 16)
                } else if !wide, model.historyOffline, model.chat == 0, !model.writing {
                    CopilotOffline(identifier: "copilot.retry.history") {
                        Task { await model.refresh() }
                    }
                    .padding(.horizontal, 16)
                }
                if let b = model.banner { Banner(banner: b, model: model, link: link) }
                Composer(model: model, core: core, typing: $typing, text: $draft)
            }
        }
        .background { ShortcutKeys(model: model, typing: $typing, shortcuts: $shortcuts) }
        #if os(macOS)
        .safeAreaInset(edge: .top, spacing: 0) { chatBar }
        #else
        .navigationTitle(model.title.isEmpty ? "Copilot" : model.title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !wide {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { CopilotPresence.shared.shown = false }.accessibilityIdentifier("copilot.close")
                }
            }
            if let list {
                ToolbarItem(placement: .primaryAction) {
                    Button(action: list) { Label { Text("Chats") } icon: { Image("ic_history") } }
                        .accessibilityIdentifier("copilot.list")
                }
            }
            if wide {
                ToolbarItem(placement: .primaryAction) {
                    Button { shortcuts = true } label: { Label { Text("Keyboard shortcuts") } icon: { Image("ic_keyboard") } }
                        .accessibilityIdentifier("copilot.shortcuts")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button { model.newChat() } label: { Label { Text("New chat") } icon: { Image("ic_compose") } }
                    .accessibilityIdentifier("copilot.newChat")
            }
        }
        #endif
        .sheet(isPresented: Binding(get: { model.summary != nil }, set: { if !$0 { model.summary = nil } })) {
            SummaryView(rows: model.turns.first { $0.key == model.summary }?.summary ?? [])
                #if os(iOS)
                .presentationDetents(wide ? [.large] : [.medium, .large])
                #else
                .frame(minWidth: 460, minHeight: 420)
                #endif
        }
        .sheet(isPresented: $shortcuts) { ShortcutsList() }
        .alert(model.notice ?? "", isPresented: Binding(get: { model.notice != nil }, set: { if !$0 { model.noticeSeen() } })) {
            Button("OK") { model.noticeSeen() }
        }
    }

    #if os(macOS)
    /// A Mac sheet moves toolbar actions into its bottom row, dropping
    /// some of them. Keep them together above the conversation.
    private var chatBar: some View {
        HStack(spacing: 12) {
            Button("Close") { CopilotPresence.shared.shown = false }
                .keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("copilot.close")
            Text(model.title.isEmpty ? "Copilot" : model.title).font(.headline).lineLimit(1)
            Spacer(minLength: 0)
            if let list {
                Button("Chats", action: list).accessibilityIdentifier("copilot.list")
            }
            if wide {
                Button { shortcuts = true } label: { Image("ic_keyboard") }
                    .accessibilityLabel("Keyboard shortcuts").help("Keyboard shortcuts")
                    .accessibilityIdentifier("copilot.shortcuts")
            }
            Button { model.newChat() } label: { Image("ic_compose") }
                .accessibilityLabel("New chat").help("New chat")
                .accessibilityIdentifier("copilot.newChat")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(.bar)
    }
    #endif

    /// To the chat's end, following it again; a move up is measured
    /// afresh from there (another chat's end can lie above this one's).
    private func toEnd() {
        follows = true
        notes.mark = ChatFollow.Mark()
        if Self.tracing { trace = Array((trace + ["to end"]).suffix(12)) }
        scrollToEnd()
    }

    /// To the end as last laid out, noted as asked for.
    private func scrollToEnd() {
        notes.asked = notes.endY
        position.scrollTo(y: notes.endY)
    }
}

/// What the chat's following keeps between changes of its scroll's
/// geometry. A class, so writing it draws nothing.
private final class FollowNotes {
    /// Where the chat's end lies, in its scroll's offset, as last laid out.
    var endY: CGFloat = 0
    /// The end last scrolled to (none yet: never equal to an end).
    var asked: CGFloat = .infinity
    /// What a move up is measured from (`ChatFollow.Mark`).
    var mark = ChatFollow.Mark()
}

/// What the chat reads of its scroll's geometry: the rule's place, and
/// the offset of its end (its top while it is shorter than the view).
private struct ChatGeometry: Equatable {
    var place: ChatFollow.Place
    var endY: CGFloat

    init(_ g: ScrollGeometry) {
        place = ChatFollow.Place(
            top: g.contentOffset.y,
            below: g.contentSize.height - (g.contentOffset.y + g.containerSize.height - g.contentInsets.bottom))
        endY = max(-g.contentInsets.top, g.contentSize.height - g.containerSize.height + g.contentInsets.bottom)
    }
}

/// What was just done (Saved, Deleted), with Show or Undo, for a moment.
private struct Banner: View {
    let banner: CopilotBanner
    let model: CopilotModel
    let link: (String) -> Void

    var body: some View {
        HStack {
            Text(banner.text).font(.subheadline).lineLimit(2)
            Spacer()
            if let l = banner.link {
                Button("Show") {
                    model.bannerSeen()
                    link(l)
                }
                .accessibilityIdentifier("copilot.banner.show")
            }
            if let id = banner.undo {
                Button("Undo") { model.undoDelete(id) }.accessibilityIdentifier("copilot.banner.undo")
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(.regularMaterial, in: Capsule())
        .frame(maxWidth: 760)
        .padding(.horizontal, 12)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("copilot.banner")
    }
}

/// The composer a picker was opened for: what is picked goes to that chat
/// or to none. An object, not a plain value in the view's state: the body
/// never reads it, so SwiftUI hands a full-screen cover or a sheet the
/// value from before the picker was opened, no composer matches that, and
/// every photo taken and page scanned was dropped without a word.
@MainActor
private final class PickerOwner {
    var composer = UUID()
}

/// The field: what the next question carries (files, a branch, a queued
/// question), Attach (Files, photos, the camera, a scan, the device's
/// files), the model, Make pictures, Send (Stop while it writes).
private struct Composer: View {
    let model: CopilotModel
    let core: any HearthProtocol
    @FocusState.Binding var typing: Bool
    @Binding var text: String
    @State private var pickerOwner = PickerOwner()
    @State private var picking = false
    @State private var importing = false
    @State private var photos: [PhotosPickerItem] = []
    @State private var choosingPhotos = false
    /// The camera's and the document scanner's covers (iPhone and iPad).
    @State private var shooting = false
    @State private var scanning = false
    @Environment(\.colours) private var colours

    var body: some View {
        #if os(iOS)
        // Keep this view and its unsent draft alive. While a question is
        // being edited the only input above the keyboard is that editor.
        // Leave Stop available if an answer starts in the meantime.
        if let key = model.editing, !model.writing, model.turns.contains(where: { $0.key == key }) {
            EmptyView()
        } else {
            controls
        }
        #else
        controls
        #endif
    }

    private var controls: some View {
        VStack(alignment: .leading, spacing: 6) {
            chips
            if model.blind {
                Text("\(model.effectiveModel) does not see pictures").font(.footnote)
                    .foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("copilot.blind")
            }
            TextField("Ask Copilot", text: $text, axis: .vertical)
                .lineLimit(1...6)
                .textFieldStyle(.plain)
                .padding(.horizontal, 8)
                .focused($typing)
                .accessibilityIdentifier("copilot.field")
                // A keyboard's Return sends, Shift+Return is a new line;
                // the phone's own keyboard makes new lines (the web's).
                .onKeyPress(.return, phases: .down) { press in
                    if press.modifiers.contains(.shift) { return .ignored }
                    send()
                    return .handled
                }
                // The Up arrow in an empty field edits the last question.
                .onKeyPress(.upArrow) {
                    guard text.isEmpty else { return .ignored }
                    model.editLast()
                    return .handled
                }
            HStack {
                attach
                if model.prefs.models.count > 1 { models }
                if model.prefs.images {
                    Toggle(isOn: Binding(get: { model.pictures ?? model.prefs.pictures }, set: { model.pictures = $0 })) {
                        Label { Text("Make pictures") } icon: { Image("ic_image") }
                    }
                    .toggleStyle(.button)
                    .labelStyle(.iconOnly)
                    .accessibilityIdentifier("copilot.pictures")
                }
                Spacer()
                if model.writing {
                    if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, model.queued == nil {
                        Button(action: send) { Label { Text("Send") } icon: { Image("ic_send") } }
                            .labelStyle(.iconOnly)
                            .disabled(!model.canSend(text))
                            .accessibilityIdentifier("copilot.queue")
                    }
                    Button { Task { await model.stop() } } label: { Label { Text("Stop") } icon: { Image("ic_stop_filled") } }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderedProminent)
                        .buttonBorderShape(.circle)
                        .accessibilityIdentifier("copilot.stop")
                } else {
                    Button(action: send) { Label { Text("Send") } icon: { Image("ic_send") } }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderedProminent)
                        .buttonBorderShape(.circle)
                        .disabled(!model.canSend(text))
                        .accessibilityIdentifier("copilot.send")
                }
            }
            .buttonStyle(.borderless)
        }
        .padding(10)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 24))
        .frame(maxWidth: 760)
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity)
        .background(Color(colours.page))
        // Restore into an empty field. If the person has already typed
        // something else, leave the unsent question on its own chip.
        .onChange(of: model.returned, initial: true) {
            if text.isEmpty { text = model.recover(text) }
        }
        .sheet(isPresented: $picking) {
            FilesPicker(core: core) { f in
                picking = false
                Task { [owner = pickerOwner.composer] in
                    if owner == model.composer { await model.attach(f.id) }
                }
            }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item], allowsMultipleSelection: true) { r in
            guard case .success(let urls) = r else { return }
            for u in urls {
                Task { [owner = pickerOwner.composer] in
                    if owner == model.composer { await upload(u, owner: owner) }
                }
            }
        }
        .photosPicker(isPresented: $choosingPhotos, selection: $photos, maxSelectionCount: 10, matching: .images)
        .onChange(of: photos) {
            let items = photos
            photos = []
            for (i, item) in items.enumerated() {
                Task { [owner = pickerOwner.composer] in await upload(item, i, owner: owner) }
            }
        }
        #if os(iOS)
        // The photo or the scan's pages go up as a picked photo does.
        .fullScreenCover(isPresented: $shooting) {
            CameraPicker(photosOnly: true) { [owner = pickerOwner.composer] file in
                Task {
                    if let file { await model.upload(taken: file, for: owner) } else { await unread(owner) }
                }
            }.ignoresSafeArea()
        }
        .fullScreenCover(isPresented: $scanning) {
            DocumentCamera { [owner = pickerOwner.composer] pages in
                Task { await model.upload(scan: pages, for: owner) }
            }.ignoresSafeArea()
        }
        #endif
    }

    private func send() {
        guard model.send(text) else { return }
        text = ""
        typing = false
    }

    /// The files, the branch point and the queued question above the field.
    @ViewBuilder private var chips: some View {
        if model.branching != nil {
            chip("Branch from here", icon: "ic_branch", id: "copilot.branching") { model.branch(from: nil) }
        }
        if let q = model.returned {
            Button { text = model.recover(text) } label: {
                Label { Text("Unsent: \(q)").lineLimit(1) } icon: { Image("ic_edit") }.font(.footnote)
            }
            .buttonStyle(.bordered)
            .accessibilityIdentifier("copilot.unsent")
        }
        if let q = model.queued {
            chip(q, icon: "ic_clock", id: "copilot.queued") { model.unqueue() }
        }
        if !model.attached.isEmpty || !model.uploading.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack {
                    ForEach(model.attached, id: \.id) { a in
                        Button { Task { await model.unattach(a) } } label: {
                            Label { Text(a.name).lineLimit(1) } icon: { Image("ic_close") }.font(.footnote)
                        }
                        .buttonStyle(.bordered)
                        .accessibilityIdentifier("copilot.attached.\(a.name)")
                    }
                    ForEach(model.uploading, id: \.self) { name in
                        HStack(spacing: 6) {
                            ProgressView().controlSize(.small)
                            Text(name).lineLimit(1).font(.footnote)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 6)
                    }
                }
            }
        }
    }

    private func chip(_ words: String, icon: String, id: String, close: @escaping () -> Void) -> some View {
        HStack(spacing: 6) {
            Image(icon).resizable().frame(width: 16, height: 16)
            Text(words).font(.footnote).lineLimit(1)
            Button(action: close) { Label { Text("Remove") } icon: { Image("ic_close") } }
                .labelStyle(.iconOnly)
                .accessibilityIdentifier("\(id).remove")
        }
        .padding(.horizontal, 10).padding(.vertical, 6)
        .background(.quaternary, in: Capsule())
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(id)
    }

    private func pick(_ presented: Binding<Bool>) {
        pickerOwner.composer = model.composer
        presented.wrappedValue = true
    }

    private var attach: some View {
        Menu {
            Button { pick($picking) } label: { Label { Text("Files") } icon: { Image("ic_app_files") } }
                .accessibilityIdentifier("copilot.attach.files")
            Button { pick($choosingPhotos) } label: { Label { Text("Photos") } icon: { Image("ic_image") } }
                .accessibilityIdentifier("copilot.attach.photos")
            #if os(iOS)
            if CameraPicker.supported {
                Button { pick($shooting) } label: { Label { Text("Take photo") } icon: { Image("ic_camera") } }
                    .accessibilityIdentifier("copilot.attach.camera")
            }
            if DocumentCamera.supported {
                Button { pick($scanning) } label: { Label { Text("Scan document") } icon: { Image("ic_scan") } }
                    .accessibilityIdentifier("copilot.attach.scan")
            }
            #endif
            Button { pick($importing) } label: { Label { Text("Device") } icon: { Image("ic_upload") } }
                .accessibilityIdentifier("copilot.attach.device")
        } label: {
            Label { Text("Attach") } icon: { Image("ic_attach") }
        }
        .labelStyle(.iconOnly)
        .accessibilityIdentifier("copilot.attach")
    }

    private var models: some View {
        Menu {
            ForEach(model.prefs.models, id: \.name) { m in
                Toggle(isOn: Binding(get: { model.effectiveModel == m.name }, set: { if $0 { model.model = m.name } })) {
                    if m.vision { Label { Text(m.name) } icon: { Image("ic_eye") } } else { Text(m.name) }
                }
            }
        } label: {
            Text(model.effectiveModel.isEmpty ? "Model" : model.effectiveModel).lineLimit(1)
        }
        .fixedSize()
        .accessibilityIdentifier("copilot.model")
    }

    /// A file of the device, copied (its access ends with the picker's)
    /// and uploaded.
    private func upload(_ url: URL, owner: UUID) async {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let copy = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        do { try FileManager.default.copyItem(at: url, to: copy) } catch { return await unread(owner) }
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? ""
        await model.upload(copy, name: url.lastPathComponent, mime: mime)
    }

    /// A photo, written to a file as the library gives it, and uploaded.
    private func upload(_ item: PhotosPickerItem, _ n: Int, owner: UUID) async {
        guard owner == model.composer else { return }
        guard let data = try? await item.loadTransferable(type: Data.self) else { return await unread(owner) }
        guard owner == model.composer else { return }
        let type = item.supportedContentTypes.first ?? .jpeg
        let ext = type.preferredFilenameExtension ?? "jpg"
        let copy = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        do { try data.write(to: copy) } catch { return await unread(owner) }
        let stamp = Date.now.formatted(.iso8601.year().month().day().dateSeparator(.dash))
        await model.upload(copy, name: "Photo \(stamp)\(n > 0 ? " \(n + 1)" : "").\(ext)", mime: type.preferredMIMEType ?? "")
    }

    /// Said once the picker or the camera has gone (one presentation at a
    /// time).
    private func unread(_ owner: UUID) async {
        try? await Task.sleep(for: .milliseconds(500))
        model.unread(for: owner)
    }
}

/// The keyboard's shortcuts (the web's keys.ts), on a hardware keyboard:
/// Esc stops the answer, Shift+Esc goes to the field, Option+N a new
/// chat, Option+R answers the last question again, Option+C copies the
/// last answer, Command+/ lists them. Buttons the eye never sees: the
/// system takes their shortcuts and lists them under Command.
private struct ShortcutKeys: View {
    let model: CopilotModel
    @FocusState.Binding var typing: Bool
    @Binding var shortcuts: Bool

    var body: some View {
        VStack {
            Button("Stop") { Task { await model.stop() } }
                .keyboardShortcut(.escape, modifiers: [])
                .disabled(!model.writing)
            Button("Go to the field") { typing = true }
                .keyboardShortcut(.escape, modifiers: .shift)
            Button("New chat") { model.newChat() }
                .keyboardShortcut("n", modifiers: .option)
            Button("Answer again") { if let t = model.turns.last, !model.writing { model.again(t.key) } }
                .keyboardShortcut("r", modifiers: .option)
            Button("Copy answer") { copyLast() }
                .keyboardShortcut("c", modifiers: .option)
            Button("Keyboard shortcuts") { shortcuts = true }
                .keyboardShortcut("/", modifiers: .command)
        }
        .opacity(0)
        .frame(width: 0, height: 0)
        .accessibilityHidden(true)
    }

    private func copyLast() {
        guard let t = model.turns.last else { return }
        var texts: [String] = []
        var cited: [CopilotSource] = []
        for p in t.parts {
            if case .answer(_, _, let c, let text) = p {
                texts.append(text)
                cited += c
            }
        }
        guard !texts.isEmpty else { return }
        Clipboard.copy(model.copyText(texts.joined(separator: "\n\n"), cited: cited))
    }
}

/// The shortcuts listed (the web's Shortcuts.tsx).
private struct ShortcutsList: View {
    @Environment(\.dismiss) private var dismiss
    private let keys: [(String, String)] = [
        ("Return", "Send"), ("Shift+Return", "New line"), ("Esc", "Stop the answer"),
        ("Up arrow in an empty field", "Edit the last question"), ("Shift+Esc", "Go to the field"),
        ("Option+N", "New chat"), ("Option+R", "Answer again"), ("Option+C", "Copy the last answer"),
        ("Command+/", "List the shortcuts"),
    ]

    var body: some View {
        NavigationStack {
            List {
                ForEach(Array(keys.enumerated()), id: \.offset) { _, k in
                    LabeledContent(k.1) { Text(k.0).font(.body.monospaced()) }
                }
            }
            .navigationTitle("Keyboard shortcuts")
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .accessibilityIdentifier("copilot.shortcuts.list")
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 420)
        #endif
    }
}

/// A file of Files, chosen by going through the folders (the device's
/// copy at once, Hearth's listing behind): what is attached or a
/// project's file.
struct FilesPicker: View {
    let core: any HearthProtocol
    let pick: (FileEntry) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            FilesPickerFolder(core: core, path: "/", pick: pick)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 480)
        #endif
    }
}

private struct FilesPickerFolder: View {
    let core: any HearthProtocol
    let path: String
    let pick: (FileEntry) -> Void
    @State private var rows: [FileEntry] = []

    var body: some View {
        List(rows, id: \.path) { f in
            if f.isDir {
                NavigationLink {
                    FilesPickerFolder(core: core, path: f.path, pick: pick)
                } label: { Label { Text(f.name) } icon: { Image("ic_folder") } }
            } else {
                Button { pick(f) } label: { Label { Text(f.name).lineLimit(1) } icon: { Image("ic_file") } }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("copilot.attach.\(f.name)")
            }
        }
        .navigationTitle(path == "/" ? "My files" : String(path.split(separator: "/").last ?? ""))
        .task {
            rows = read()
            _ = try? await core.refreshFolder(path: path)
            rows = read()
        }
    }

    private func read() -> [FileEntry] {
        (try? core.folderPage(path: path, sort: .byName, offset: 0, limit: 500)) ?? []
    }
}

/// Plays an answer's spoken pieces (Read aloud) through AVAudioPlayer;
/// tells when one has played to its end.
@MainActor
final class AudioFilePlayer: NSObject, AnswerPlayer, AVAudioPlayerDelegate {
    var finished: (@MainActor () -> Void)?
    private var player: AVAudioPlayer?

    func play(_ file: URL) throws {
        player?.stop()
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio)
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        let p = try AVAudioPlayer(contentsOf: file)
        p.delegate = self
        player = p
        p.play()
    }

    func stop() {
        player?.stop()
        player = nil
    }

    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in self.finished?() }
    }
}
