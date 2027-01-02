// Hearth Talk in any app's share sheet (iPhone and iPad). It only takes the
// items in: the files, words and links go into the box in the App Group's
// container (ShareKit's ShareBox), and Talk asks for their chat (Send to).
// iOS lets no share extension open its app, so a notification says the
// share waits, and a tap on it opens Talk; without the tap, or with
// notifications off, Send to is there when Talk is next opened. It holds
// no session, no key and no chat's name.

import ShareKit
import SwiftUI
import UIKit
import UserNotifications

final class ShareViewController: UIViewController {
    private let progress = ShareProgress()
    private var taking: Task<Void, Never>?
    /// The share being read, removed if the person cancels.
    private var begun: (box: ShareBox, id: String)?

    override func viewDidLoad() {
        super.viewDidLoad()
        let root = ShareProgressView(progress: progress, cancel: { [weak self] in self?.cancel() }, done: { [weak self] in self?.finish() })
        let host = UIHostingController(rootView: root)
        addChild(host)
        host.view.frame = view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(host.view)
        host.didMove(toParent: self)
        taking = Task { await take() }
    }

    /// Reads what was shared into the box and says so. The sheet closes by
    /// itself when a notification brings the person to Talk and everything
    /// was read; else it stays until Done.
    private func take() async {
        guard let box = ShareBox.ofThisApp, let id = try? box.begin() else { return progress.phase = .failed }
        begun = (box, id)
        let items = extensionContext?.inputItems as? [NSExtensionItem] ?? []
        let shared = await SharedItems.read(typed: [], providers: Providers(items.flatMap { $0.attachments ?? [] }), staging: box.folder(id))
        guard !Task.isCancelled else { return box.remove(id) }
        let text = ShareBox.words(typed: items.compactMap { $0.attributedContentText?.string }, shared: shared.words + shared.links)
        guard !shared.files.isEmpty || !text.isEmpty else {
            box.remove(id)
            return progress.phase = .nothing(unread: max(1, shared.unread.count))
        }
        let share: WaitingShare
        do {
            share = try box.keep(id, text: text, files: shared.files)
        } catch {
            box.remove(id)
            return progress.phase = .failed
        }
        begun = nil
        let told = await ShareNotice.post(share)
        progress.phase = .kept(unread: shared.unread.count, stays: !told)
        guard told, shared.unread.isEmpty else { return }
        try? await Task.sleep(for: .milliseconds(900))
        finish()
    }

    /// Cancel: nothing kept.
    private func cancel() {
        taking?.cancel()
        if let begun { begun.box.remove(begun.id) }
        extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
    }

    private func finish() {
        extensionContext?.completeRequest(returningItems: nil)
    }
}

/// How far the taking in is.
@MainActor
@Observable
final class ShareProgress {
    enum Phase: Equatable {
        case reading
        /// In the box. `unread`: how many items could not be read;
        /// `stays`: no notification leads to Talk, so the sheet says it
        /// until Done.
        case kept(unread: Int, stays: Bool)
        /// Not one item could be read.
        case nothing(unread: Int)
        /// The box could not be written.
        case failed
    }

    var phase = Phase.reading
}

/// The sheet: a spinner with Cancel, then where the share is.
struct ShareProgressView: View {
    let progress: ShareProgress
    let cancel: () -> Void
    let done: () -> Void

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                switch progress.phase {
                case .reading:
                    ProgressView().controlSize(.large).accessibilityIdentifier("share.reading")
                case .kept(let unread, _):
                    HearthIcon(name: "ic_selected", size: 44).foregroundStyle(.tint)
                    Text("Open Hearth Talk").font(.headline).accessibilityIdentifier("share.kept")
                    if unread > 0 { notRead(unread) }
                case .nothing(let unread):
                    HearthIcon(name: "ic_error", size: 44).foregroundStyle(.secondary)
                    notRead(unread)
                case .failed:
                    HearthIcon(name: "ic_error", size: 44).foregroundStyle(.secondary)
                    Text("Not shared").font(.headline).accessibilityIdentifier("share.failed")
                }
            }
            .multilineTextAlignment(.center)
            .padding(gutter)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle("Hearth Talk")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if progress.phase == .reading {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel", action: cancel).accessibilityIdentifier("share.cancel")
                    }
                } else if progress.phase != .kept(unread: 0, stays: false) {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done", action: done).accessibilityIdentifier("share.done")
                    }
                }
            }
        }
    }

    private func notRead(_ count: Int) -> some View {
        Text(count == 1 ? "1 item could not be read" : "\(count) items could not be read")
            .foregroundStyle(.red)
            .accessibilityIdentifier("share.unread")
    }
}

/// The notification that a share waits for its chat; its tap opens Talk
/// (ChatPushes), which takes it away once in front.
@MainActor
enum ShareNotice {
    /// False when the person's settings show no notification of Talk's.
    static func post(_ share: WaitingShare) async -> Bool {
        let centre = UNUserNotificationCenter.current()
        let settings = await centre.notificationSettings()
        guard settings.authorizationStatus == .authorized, settings.alertSetting == .enabled else { return false }
        let content = UNMutableNotificationContent()
        content.title = "Send to"
        content.body = share.summary
        content.threadIdentifier = ShareBox.thread
        do {
            try await centre.add(UNNotificationRequest(identifier: "share-\(share.id)", content: content, trigger: nil))
            return true
        } catch {
            return false
        }
    }
}
