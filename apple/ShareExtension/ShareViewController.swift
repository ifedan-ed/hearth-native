// Send to Hearth from any app's share sheet (iPhone and iPad): pick a
// folder from the device's store, then the files are queued as uploads
// in the shared store and handed to a background session with the App
// Group's container, so they go on after the sheet closes (the app
// collects the answers: TransferRunner's share session).

import HearthCore
import HearthKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

final class ShareViewController: UIViewController {
    private var core: Hearth?

    override func viewDidLoad() {
        super.viewDidLoad()
        let settings = try? LaunchSettings.read()
        let core = try? settings?.makeExtensionCore(observer: QuietObserver())
        let signedIn = (try? core?.restoreKept()) != nil
        self.core = signedIn ? core : nil
        let view = ShareSheet(core: self.core, done: { [weak self] dir in self?.finish(into: dir) },
                              cancel: { [weak self] in self?.extensionContext?.cancelRequest(withError: CocoaError(.userCancelled)) })
        let host = UIHostingController(rootView: view)
        addChild(host)
        host.view.frame = self.view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        self.view.addSubview(host.view)
        host.didMove(toParent: self)
    }

    /// The shared items as files, queued into `dir`, then the sheet closes.
    private func finish(into dir: String) {
        guard let core, let items = extensionContext?.inputItems as? [NSExtensionItem] else { return }
        let providers = items.flatMap { $0.attachments ?? [] }
        Task {
            var files: [URL] = []
            for p in providers {
                if let f = await Self.file(of: p) { files.append(f) }
            }
            _ = try? queueUploads(core: core, files: files, into: dir)
            let session = BackgroundTransfers(identifier: BackgroundTransfers.shareSession,
                                              group: (try? LaunchSettings.read())?.appGroup)
            let pump = StepPump(core: core, sender: session)
            session.attach(pump)
            await pump.pump()
            for f in files { try? FileManager.default.removeItem(at: f.deletingLastPathComponent()) }
            extensionContext?.completeRequest(returningItems: nil)
        }
    }

    /// An item as a file of its own (a copy: the provider's goes when its
    /// call returns).
    static func file(of provider: NSItemProvider) async -> URL? {
        await withCheckedContinuation { done in
            provider.loadFileRepresentation(forTypeIdentifier: UTType.item.identifier) { url, _ in
                guard let url else { done.resume(returning: nil); return }
                let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
                let copy = dir.appendingPathComponent(url.lastPathComponent)
                do {
                    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
                    try FileManager.default.copyItem(at: url, to: copy)
                    done.resume(returning: copy)
                } catch {
                    done.resume(returning: nil)
                }
            }
        }
    }
}

/// The extension needs nothing from the core's observer.
final class QuietObserver: CoreObserver, @unchecked Sendable {
    func folderChanged(path: String) {}
    func signedOut() {}
    /// The app deletes what it holds when Hearth wipes the device.
    func wiped() {}
    func transfersChanged() {}
    func transferProgress(id: Int64, done: Int64, size: Int64) {}
}

/// The sheet: the folders on the device, opened one by one, and Upload.
struct ShareSheet: View {
    let core: Hearth?
    let done: (String) -> Void
    let cancel: () -> Void

    var body: some View {
        NavigationStack {
            if let core {
                FolderPickerList(core: core, dir: "/", done: done)
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: cancel) }
                    }
            } else {
                ContentUnavailableView("Sign in to Hearth", systemImage: "person.crop.circle")
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: cancel) }
                    }
            }
        }
    }
}

struct FolderPickerList: View {
    let core: Hearth
    let dir: String
    let done: (String) -> Void
    @State private var folders: [FileEntry] = []

    var body: some View {
        List(folders, id: \.path) { f in
            NavigationLink(value: f.path) { Label(f.name, systemImage: "folder") }
        }
        .navigationDestination(for: String.self) { FolderPickerList(core: core, dir: $0, done: done) }
        .navigationTitle(dir == "/" ? "Hearth" : String(dir.split(separator: "/").last ?? ""))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Upload") { done(dir) } }
        }
        .task {
            read()
            _ = try? await core.refreshFolder(path: dir)
            read()
        }
    }

    private func read() {
        let n = (try? core.folderCount(path: dir)) ?? 0
        folders = ((try? core.folderPage(path: dir, offset: 0, limit: n)) ?? []).filter(\.isDir)
    }
}
