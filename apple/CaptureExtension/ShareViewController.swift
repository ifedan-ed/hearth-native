// Hearth in any app's share sheet (iPhone and iPad), with one choice at
// the top (Maintainer, 2026-12-10): Files, where shared photos and files are
// uploaded into a folder picked (the one used last is offered), or Note,
// Quick capture's sheet, where words, links and pictures become a page in
// Quick Notes. A share of photos or files starts on Files, words and
// links on Note.
//
// Every shared file is read once, as the file the providing app hands
// over (never as an image in memory: a share extension has little of
// it), and moved into the core's staging folder in the App Group under
// the name it keeps. Files' Save queues them as uploads and hands the
// first steps to a background session of the App Group's container, so
// they go on after the sheet closes; the app collects the answers and
// sends the rest (TransferRunner's share session), and its Transfers
// list shows them. Note's Save makes the page in the shared store at once
// and sends it while the sheet shows that it is saving; what is not sent
// then goes with the app's next refresh. Save shows its outcome before
// the sheet closes ("Uploading", "Saved"), or the error, with the sheet
// left open.

import HearthCore
import HearthKit
import ShareKit
import SwiftUI
import UIKit

final class ShareViewController: UIViewController {
    private var core: Hearth?

    override func viewDidLoad() {
        super.viewDidLoad()
        let core = try? LaunchSettings.read().makeExtensionCore(observer: QuietObserver())
        let signedIn = (try? core?.restoreKept()) != nil
        self.core = signedIn ? core : nil
        Task { await show() }
    }

    /// The share sheet over what was shared (or "Sign in to Hearth").
    private func show() async {
        let items = extensionContext?.inputItems as? [NSExtensionItem] ?? []
        let root: AnyView
        if let core, let account = core.account() {
            let typed = items.compactMap { $0.attributedContentText?.string }
            let staging = (try? core.stagingDir()).map { URL(fileURLWithPath: $0) }
            var shared = await SharedItems.read(typed: typed, providers: Providers(items.flatMap { $0.attachments ?? [] }), staging: staging)
            // Words and links alone are one text file too, for Files.
            if shared.files.isEmpty, let staging, let text = shared.asText(at: Date(), into: staging) { shared.files.append(text) }
            let files = ShareToFiles(items: shared.files, core: core, store: GroupSettings(), userId: account.userId)
            root = AnyView(ShareSheet(shared: shared, files: files, core: core,
                                      finish: { [weak self] in self?.extensionContext?.completeRequest(returningItems: nil) },
                                      cancel: { [weak self] in self?.cancel() }))
        } else {
            root = AnyView(NavigationStack {
                ContentUnavailableView("Sign in to Hearth", image: "ic_app_files")
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { [weak self] in self?.cancel() } } }
            })
        }
        let host = UIHostingController(rootView: root)
        addChild(host)
        host.view.frame = view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(host.view)
        host.didMove(toParent: self)
    }

    private func cancel() {
        extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
    }
}

/// What Hearth's sheet makes of the items (SharedItems, ShareReading).
extension SharedItems {
    /// The kinds shared, for the choice the sheet starts on (a text file
    /// made of the words is not a file shared).
    var kinds: [SharedKind] {
        files.map(\.kind).filter { $0 != .text } + unread + links.map { _ in .link } + words.map { _ in .text }
    }

    /// Words and links as one text file, for Files.
    func asText(at date: Date, into staging: URL) -> StagedShare? {
        let lines = (words + links).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        guard !lines.isEmpty else { return nil }
        let name = ShareNames.dated(.text, ext: "txt", at: date)
        let folder = staging.appendingPathComponent(UUID().uuidString, isDirectory: true)
        let file = folder.appendingPathComponent(name)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try Data((lines.joined(separator: "\n") + "\n").utf8).write(to: file)
            return StagedShare(file: file, name: name, kind: .text)
        } catch {
            return nil
        }
    }

    /// Note's draft: the words and links, and every picture still staged
    /// (one taken out in Note before is gone).
    var draft: NoteCapture {
        var d = NoteCapture.shared(words + links)
        d.pictures = files.filter { $0.kind == .picture && FileManager.default.fileExists(atPath: $0.file.path) }.map(\.file)
        return d
    }

    /// Removes every staged file the core did not take (`queued`: those
    /// it did, its uploads' now), with its folder.
    func removeLeftovers(except queued: Set<URL>) {
        for f in files where !queued.contains(f.file) { try? FileManager.default.removeItem(at: f.file.deletingLastPathComponent()) }
    }
}

/// The sheet: the choice at the top, then Files' folder and items or
/// Quick capture's sheet. Save shows its outcome over the sheet, then the
/// sheet closes.
struct ShareSheet: View {
    let shared: SharedItems
    let files: ShareToFiles
    let core: Hearth
    let finish: () -> Void
    let cancel: () -> Void
    @State private var destination: ShareDestination
    @State private var phase = SavePhase.editing

    init(shared: SharedItems, files: ShareToFiles, core: Hearth, finish: @escaping () -> Void, cancel: @escaping () -> Void) {
        self.shared = shared
        self.files = files
        self.core = core
        self.finish = finish
        self.cancel = cancel
        _destination = State(initialValue: ShareRouting.destination(for: shared.kinds))
    }

    var body: some View {
        Group {
            switch destination {
            case .files:
                ShareFilesView(model: files, unread: shared.unread.count, choice: choice, save: saveFiles, cancel: discard)
                    .onAppear { files.dropMissing() }
            case .note:
                CaptureView(shared.draft, full: false, principal: AnyView(choice), save: saveNote, cancel: discard)
            }
        }
        .disabled(phase != .editing)
        .overlay { SaveOutcome(phase: phase) }
        .alert("Not saved", isPresented: Binding(get: { phase.failed }, set: { if !$0 { phase = .editing } })) {
            Button("OK") { phase = .editing }
        } message: {
            Text(phase.message)
        }
    }

    /// Files or Note.
    private var choice: some View {
        Picker("Save to", selection: $destination) {
            ForEach(ShareDestination.allCases, id: \.self) { Text($0.label).tag($0) }
        }
        .pickerStyle(.segmented)
        .fixedSize()
        .accessibilityIdentifier("share.choice")
    }

    /// The files queued and handed to the background session; "Uploading",
    /// then the sheet closes. The staged files are the core's now. The
    /// spinner shows meanwhile: the core's work runs off the main thread.
    private func saveFiles() {
        phase = .working
        Task {
            do {
                try await files.queue()
            } catch {
                phase = .failed(CoreErrors.message(error))
                return
            }
            // The process's one session of that identifier: the
            // extension's process is kept for the next share, and a
            // second session of one identifier is not run.
            let session = BackgroundTransfers.named(BackgroundTransfers.shareSession,
                                                    group: (try? LaunchSettings.read())?.appGroup)
            let pump = StepPump(core: core, sender: session)
            session.attach(pump)
            // Off the main thread: the core cuts a film into its chunks
            // here, and a sheet whose main thread is held shows nothing
            // (on a busy phone the test saw no outcome for a minute).
            await Task.detached { await pump.pump() }.value
            await close("Uploading")
        }
    }

    /// The page made in the shared store and sent; "Saved", then the
    /// sheet closes. Offline the page waits on the device for the app.
    private func saveNote(_ draft: NoteCapture) {
        phase = .working
        let date = Date()
        let input = NoteCaptureInput(text: draft.text, links: draft.links, pictures: draft.pictures.map(\.path),
                                     voice: "", transcript: "", nowMs: Int64(date.timeIntervalSince1970 * 1000),
                                     utcOffsetMin: Int32(TimeZone.current.secondsFromGMT(for: date) / 60))
        do {
            _ = try core.notesCapture(capture: input)
        } catch {
            phase = .failed(CoreErrors.message(error))
            return
        }
        Task {
            try? await core.notesSendPending()
            shared.removeLeftovers(except: files.queued)
            await close("Saved")
        }
    }

    /// The outcome shown for a moment, then the sheet goes.
    private func close(_ word: String) async {
        phase = .done(word)
        try? await Task.sleep(for: .milliseconds(900))
        finish()
    }

    /// Cancel: nothing kept.
    private func discard() {
        shared.removeLeftovers(except: files.queued)
        cancel()
    }
}

/// Save's progress and outcome.
enum SavePhase: Equatable {
    case editing, working
    case done(String)
    case failed(String)

    var failed: Bool { if case .failed = self { true } else { false } }
    var message: String { if case .failed(let m) = self { m } else { "" } }
}

/// The outcome over the sheet: a spinner while saving, then a tick and
/// its word.
struct SaveOutcome: View {
    let phase: SavePhase

    var body: some View {
        switch phase {
        case .working:
            ProgressView()
                .controlSize(.large)
                .padding(28)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
                .accessibilityIdentifier("share.saving")
        case .done(let word):
            VStack(spacing: 10) {
                Image("ic_check").resizable().frame(width: 36, height: 36).foregroundStyle(.tint)
                Text(word).font(.headline)
            }
            .padding(28)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("share.done")
        case .editing, .failed:
            EmptyView()
        }
    }
}

/// Files: the folder, then the items with the names they keep; Save.
struct ShareFilesView<Choice: View>: View {
    @Bindable var model: ShareToFiles
    /// How many items could not be read.
    let unread: Int
    let choice: Choice
    let save: () -> Void
    let cancel: () -> Void
    @State private var path: [String] = []

    var body: some View {
        NavigationStack(path: $path) {
            Form {
                Section {
                    NavigationLink(value: "/") {
                        LabeledContent {
                            Text(model.folderShown).lineLimit(2)
                        } label: {
                            Label { Text("Folder") } icon: { Image("ic_folder") }
                        }
                    }
                    .accessibilityIdentifier("share.folder")
                }
                Section {
                    ForEach(model.items) { item in
                        HStack(spacing: 12) {
                            ShareThumb(item: item)
                            Text(item.name).lineLimit(1).truncationMode(.middle)
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier("share.item")
                    }
                    if unread > 0 {
                        Text(unread == 1 ? "1 item could not be read" : "\(unread) items could not be read")
                            .foregroundStyle(.red)
                            .accessibilityIdentifier("share.unread")
                    }
                }
            }
            .accessibilityIdentifier("share.files")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { choice }
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: cancel).accessibilityIdentifier("share.cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", action: save)
                        .disabled(model.items.isEmpty)
                        .accessibilityIdentifier("share.save")
                }
            }
            .navigationDestination(for: String.self) { dir in
                ShareFolderList(model: model, dir: dir) { path = [] }
            }
        }
    }
}

/// A folder's folders, opened one by one; Choose takes this one.
struct ShareFolderList: View {
    let model: ShareToFiles
    let dir: String
    let chosen: () -> Void
    @State private var folders: [FileEntry] = []

    var body: some View {
        List(folders, id: \.path) { f in
            NavigationLink(value: f.path) { Label { Text(f.name) } icon: { Image("ic_folder") } }
                .accessibilityIdentifier("share.folder.\(f.name)")
        }
        .navigationTitle(dir == "/" ? "My files" : (dir as NSString).lastPathComponent)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Choose") {
                    model.folder = dir
                    chosen()
                }
                .accessibilityIdentifier("share.folder.choose")
            }
        }
        .task { folders = await model.subfolders(of: dir) }
    }
}

/// An item's small picture: a picture's own, made small from its file
/// (the full image is never decoded), else the kind's icon.
struct ShareThumb: View {
    let item: StagedShare

    var body: some View {
        if item.kind == .picture {
            PictureThumb(url: item.file, side: 44, corner: 6)
        } else {
            Image(item.kind == .movie ? "ic_file_video" : "ic_file")
                .frame(width: 44, height: 44)
                .background(Color.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
        }
    }
}

/// The extension needs nothing from the core's observer.
final class QuietObserver: CoreObserver, @unchecked Sendable {
    func folderChanged(path: String) {}
    func signedOut() {}
    func wiped() {}
    func transfersChanged() {}
    func transferProgress(id: Int64, done: Int64, size: Int64, perSecond: Int64) {}
    func transferNotice(text: String) {}
}
