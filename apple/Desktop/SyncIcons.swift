// The sync icons: Fluent System Icons from design/icons.json's
// desktop_mac list (tools/icons/generate.py writes Desktop/Assets.xcassets),
// drawn as templates so the menu bar and the panel tint them.

#if os(macOS)
import AppKit
import DesktopKit
import SwiftUI

enum SyncIcons {
    /// The menu bar icon of a state; syncing alternates two frames.
    static func menuBar(_ state: SyncTrayState, frame: Bool) -> String {
        switch state {
        case .upToDate: "sync_up_to_date"
        case .syncing: frame ? "sync_syncing_down" : "sync_syncing_up"
        case .paused: "sync_paused"
        case .offline: "sync_offline"
        case .attention: "sync_attention"
        case .signedOut: "sync_signed_out"
        case .notRunning: "sync_not_running"
        }
    }

    /// A finished operation's icon.
    static func activity(_ kind: SyncActivityKind) -> String {
        switch kind {
        case .uploaded: "sync_upload"
        case .downloaded: "sync_download"
        case .removed: "sync_delete"
        case .moved: "sync_move"
        case .conflict: "sync_conflict"
        }
    }

    /// The menu bar's image: the template at the menu bar's 18 pt (the
    /// asset is 24 pt, Fluent's size), so the system tints it for a light
    /// or dark bar and for the highlighted item.
    static func menuBarImage(_ name: String) -> NSImage {
        guard let image = NSImage(named: name)?.copy() as? NSImage else {
            preconditionFailure("\(name) is not in Desktop/Assets.xcassets (design/icons.json, desktop_mac)")
        }
        image.size = NSSize(width: 18, height: 18)
        image.isTemplate = true
        return image
    }
}

/// The words of a finished operation.
extension SyncActivityKind {
    var words: String {
        switch self {
        case .uploaded: "Uploaded"
        case .downloaded: "Downloaded"
        case .removed: "Removed"
        case .moved: "Moved"
        case .conflict: "Conflict copy"
        }
    }
}

/// The menu bar item's label: the state's icon, two frames while syncing.
struct SyncMenuBarLabel: View {
    let view: SyncTrayView
    @State private var frame = false

    var body: some View {
        Image(nsImage: SyncIcons.menuBarImage(SyncIcons.menuBar(view.state, frame: frame)))
            .accessibilityLabel("Hearth, \(view.label)")
            .task(id: view.state == .syncing) {
                guard view.state == .syncing else { return }
                while !Task.isCancelled {
                    try? await Task.sleep(for: .milliseconds(700))
                    frame.toggle()
                }
            }
    }
}
#endif
