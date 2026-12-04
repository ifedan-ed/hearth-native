// Capture into Notes from any app's share sheet (iPhone and iPad): words,
// a link and pictures become a page in Quick Notes, never a file in Files
// (the share target that imported files went, Maintainer, 2026-12-03). Quick
// capture's sheet opens filled with what was shared; Save files the page
// in the shared store at once (offline too) and sends it while the sheet
// closes; whatever is left goes with the app's next refresh.

import HearthCore
import HearthKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

final class CaptureViewController: UIViewController {
    private var core: Hearth?

    override func viewDidLoad() {
        super.viewDidLoad()
        let core = try? LaunchSettings.read().makeExtensionCore(observer: QuietObserver())
        let signedIn = (try? core?.restoreKept()) != nil
        self.core = signedIn ? core : nil
        Task { await show() }
    }

    /// The capture sheet over what was shared (or "Sign in to Hearth").
    private func show() async {
        let items = extensionContext?.inputItems as? [NSExtensionItem] ?? []
        let root: AnyView
        if let core {
            // The items stay on the main actor; their words and providers
            // go to the reading.
            let typed = items.compactMap { $0.attributedContentText?.string }
            let draft = await Self.draft(typed: typed, providers: Providers(items.flatMap { $0.attachments ?? [] }))
            root = AnyView(CaptureView(draft, full: false, save: { [weak self] in self?.save($0, core: core) },
                                       cancel: { [weak self] in self?.cancel() }))
        } else {
            root = AnyView(NavigationStack {
                ContentUnavailableView("Sign in to Hearth", image: "ic_app_notes")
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

    /// The page made in the shared store, then sent while the sheet goes
    /// (an extension is given a few seconds; offline it waits for the app).
    private func save(_ draft: NoteCapture, core: Hearth) {
        let date = Date()
        let input = NoteCaptureInput(text: draft.text, links: draft.links, pictures: draft.pictures.map(\.path),
                                     voice: "", transcript: "", nowMs: Int64(date.timeIntervalSince1970 * 1000),
                                     utcOffsetMin: Int32(TimeZone.current.secondsFromGMT(for: date) / 60))
        _ = try? core.notesCapture(capture: input)
        Task {
            try? await core.notesSendPending()
            extensionContext?.completeRequest(returningItems: nil)
        }
    }

    private func cancel() {
        extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
    }

    /// What was shared: the words typed in the sheet, then what the
    /// providers carry: shared text, web addresses, pictures (copied: the
    /// provider's files go when its call returns).
    nonisolated static func draft(typed: [String], providers: Providers) async -> NoteCapture {
        var pieces = typed
        var pictures: [URL] = []
        for p in providers.all {
            if p.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
                if let f = await picture(of: p) { pictures.append(f) }
            } else if p.hasItemConformingToTypeIdentifier(UTType.url.identifier),
                      let url = try? await p.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL {
                pieces.append(url.absoluteString)
            } else if p.hasItemConformingToTypeIdentifier(UTType.plainText.identifier),
                      let text = try? await p.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String {
                pieces.append(text)
            }
        }
        var draft = NoteCapture.shared(pieces)
        draft.pictures = pictures
        return draft
    }

    /// A shared picture as a file of its own.
    nonisolated static func picture(of provider: NSItemProvider) async -> URL? {
        await withCheckedContinuation { done in
            provider.loadFileRepresentation(forTypeIdentifier: UTType.image.identifier) { url, _ in
                guard let url else { done.resume(returning: nil); return }
                let copy = CaptureFiles.folder().appendingPathComponent(url.lastPathComponent)
                done.resume(returning: (try? FileManager.default.copyItem(at: url, to: copy)) == nil ? nil : copy)
            }
        }
    }
}

/// The shared items' providers, handed from the main actor to the
/// reading. NSItemProvider is not marked Sendable in the SDK, but Apple's
/// documentation of its loading methods (loadItem(forTypeIdentifier:),
/// loadFileRepresentation(forTypeIdentifier:)) says their completion
/// handlers run on a background queue the system picks: the provider is
/// made to be used off the main thread. The list is a `let`, never changed after it is made.
struct Providers: @unchecked Sendable {
    let all: [NSItemProvider]
    init(_ all: [NSItemProvider]) { self.all = all }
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
