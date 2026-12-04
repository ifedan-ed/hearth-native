// The menu bar panel (docs/plans/desktop.md, section 3, screen 2): the
// state line with its icon, what needs the person, the transfers with their
// progress, recent activity (Open, Show in Finder), and at the foot Open
// Hearth folder, Open Hearth, Pause or Resume, Settings, Quit.

#if os(macOS)
import AppKit
import DesktopKit
import HearthKit
import SwiftUI
import UniformTypeIdentifiers

struct SyncPanel: View {
    let host: SyncHost
    let model: SyncModel
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings
    /// Closes the panel, as a menu does once a choice opens a window.
    @Environment(\.dismiss) private var dismiss

    /// How many rows each list shows: the panel never scrolls (a menu bar
    /// window sizes itself to its content).
    private let activityRows = 6
    private let transferRows = 4

    var body: some View {
        VStack(spacing: 0) {
            SyncStateLine(view: model.overall, account: model.primary?.account)
            Divider()
            VStack(alignment: .leading, spacing: 0) {
                if let failure = model.failure {
                    Label(failure, systemImage: "exclamationmark.circle")
                        .font(.callout)
                        .foregroundStyle(.red)
                        .padding(.horizontal, 14)
                        .padding(.top, 10)
                        .accessibilityIdentifier("sync.failure")
                }
                if model.loaded && model.accounts.isEmpty {
                    signedOut
                } else {
                    ForEach(model.stopped, id: \.id) { account in
                        SyncCard(icon: "sync_not_running", title: "Not running", tint: .secondary) {
                            Button("Start") { Task { await model.start(account.id) } }
                                .accessibilityIdentifier("sync.start")
                        }
                    }
                    ForEach(model.attention, id: \.account.id) { attention in
                        SyncAttentionCards(attention: attention, model: model) { route in
                            show(route)
                        } signInAgain: {
                            host.beginSignIn()
                            show(.signIn)
                        }
                    }
                    transfers
                    recent
                }
            }
            .padding(.bottom, 6)
            Divider()
            foot
        }
        .frame(width: 360)
        .tint(SyncTint.accent)
        // One element holding the rest: an identifier on a plain stack
        // would be given to each child in its place.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.panel")
        .onAppear {
            host.panelOpen = true
            Task { await model.refresh() }
        }
        .onDisappear { host.panelOpen = false }
    }

    private var signedOut: some View {
        VStack(spacing: 10) {
            Button("Sign In…") {
                host.beginSignIn()
                show(.signIn)
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .accessibilityIdentifier("sync.signin")
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 24)
    }

    @ViewBuilder private var transfers: some View {
        let lines = model.transfers
        if !lines.isEmpty {
            SyncSectionTitle("Transfers")
            ForEach(lines.prefix(transferRows)) { SyncTransferRow(transfer: $0) }
        }
    }

    @ViewBuilder private var recent: some View {
        let lines = model.activity(limit: activityRows)
        if !lines.isEmpty {
            SyncSectionTitle("Recent")
            ForEach(lines) { line in
                SyncActivityRow(activity: line, open: { host.open(line.url) }, show: { host.showInFinder([line.url]) })
            }
        }
    }

    private var foot: some View {
        HStack(spacing: 2) {
            if let account = model.primary?.account {
                SyncFootButton(title: "Open Hearth Folder", icon: "sync_folder_open", id: "sync.openFolder") {
                    host.openFolder(account)
                }
                SyncFootButton(title: "Open Hearth", icon: "sync_globe", id: "sync.openHearth") {
                    host.openHearth(account)
                }
            }
            Spacer()
            if !model.accounts.isEmpty {
                SyncFootButton(title: model.paused ? "Resume" : "Pause", icon: model.paused ? "sync_play" : "sync_pause",
                               id: "sync.pause") {
                    Task { await model.pauseOrResume() }
                }
            }
            SyncFootButton(title: "Settings", icon: "sync_settings", id: "sync.settings") {
                host.settingsTab = .sync
                NSApp.activate()
                openSettings()
                dismiss()
            }
            SyncFootButton(title: "Quit Hearth", icon: "sync_power", id: "sync.quit") {
                NSApp.terminate(nil)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
    }

    /// The sync window at `route`, then the panel closed: left open, it
    /// stays on screen without focus, and its next click only focuses it.
    /// The window is asked for first, while the panel's environment (its
    /// openWindow) is still live; dismissed first, the panel took the
    /// request with it and no window came (GitHub run 47347325850).
    private func show(_ route: SyncHost.Route) {
        host.route = route
        NSApp.activate()
        openWindow(id: SyncScenes.windowID)
        dismiss()
    }
}

/// The state line: the icon, the tray's label, and whose files they are.
struct SyncStateLine: View {
    let view: SyncTrayView
    let account: SyncAccount?

    var body: some View {
        HStack(spacing: 10) {
            SyncGlyph(name: SyncIcons.menuBar(view.state, frame: false), size: 24)
                .foregroundStyle(SyncTint.of(view.state))
            VStack(alignment: .leading, spacing: 1) {
                Text(view.label)
                    .font(.headline)
                    .accessibilityIdentifier("sync.state")
                if let account {
                    Text("\(account.user) · \(ServerAddress.shown(account.server))")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
    }
}

/// A small heading over one of the panel's lists, as Control Center's.
struct SyncSectionTitle: View {
    let title: String

    init(_ title: String) {
        self.title = title
    }

    var body: some View {
        Text(title)
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 14)
            .padding(.top, 12)
            .padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A transfer in progress: the file, its progress, which way it goes.
struct SyncTransferRow: View {
    let transfer: SyncTransfer

    var body: some View {
        HStack(spacing: 10) {
            SyncFileIcon(name: transfer.name, size: 28)
            VStack(alignment: .leading, spacing: 3) {
                Text(transfer.name).lineLimit(1).truncationMode(.middle)
                ProgressView(value: transfer.fraction)
                    .progressViewStyle(.linear)
                    .controlSize(.small)
                Text("\(bytes(transfer.done)) of \(bytes(transfer.size))")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
            SyncGlyph(name: transfer.direction == .up ? "sync_upload" : "sync_download", size: 14)
                .foregroundStyle(.secondary)
                .accessibilityLabel(transfer.direction == .up ? "Uploading" : "Downloading")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 5)
        .accessibilityElement(children: .combine)
    }

    private func bytes(_ n: UInt64) -> String {
        Int64(clamping: n).formatted(.byteCount(style: .file))
    }
}

/// A finished operation: the file, its folder, what happened and when;
/// Open and Show in Finder on hover, in its menu, and Open on a double
/// click.
struct SyncActivityRow: View {
    let activity: SyncActivity
    let open: () -> Void
    let show: () -> Void
    @State private var hovering = false

    private var exists: Bool { activity.kind != .removed }

    var body: some View {
        HStack(spacing: 10) {
            SyncFileIcon(name: activity.name, size: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(activity.name).lineLimit(1).truncationMode(.middle)
                HStack(spacing: 4) {
                    SyncGlyph(name: SyncIcons.activity(activity.kind), size: 11)
                    Text("\(activity.folder) · \(activity.kind.words) · \(activity.at, format: .relative(presentation: .named, unitsStyle: .abbreviated))")
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            }
            Spacer(minLength: 0)
            if hovering && exists {
                Button(action: open) { SyncGlyph(name: "sync_open", size: 14) }
                    .buttonStyle(.accessoryBar)
                    .help("Open")
                    .accessibilityLabel("Open")
                Button(action: show) { SyncGlyph(name: "sync_folder_open", size: 14) }
                    .buttonStyle(.accessoryBar)
                    .help("Show in Finder")
                    .accessibilityLabel("Show in Finder")
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
        .background(hovering ? Color.primary.opacity(0.07) : .clear, in: .rect(cornerRadius: 6))
        .padding(.horizontal, 6)
        .contentShape(.rect)
        .onHover { hovering = $0 }
        .onTapGesture(count: 2) { if exists { open() } }
        .contextMenu {
            Button("Open", action: open).disabled(!exists)
            Button("Show in Finder", action: show).disabled(!exists)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("sync.activity")
    }
}

/// One of the foot's icon buttons, with its name as its tooltip.
struct SyncFootButton: View {
    let title: String
    let icon: String
    let id: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            SyncGlyph(name: icon, size: 18).frame(width: 26, height: 22)
        }
        .buttonStyle(.accessoryBar)
        .help(title)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
    }
}

/// A Fluent icon from the sync catalog, as a template at `size`.
struct SyncGlyph: View {
    let name: String
    let size: CGFloat

    var body: some View {
        Image(name)
            .renderingMode(.template)
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// The Finder's icon for a file of this name's type.
struct SyncFileIcon: View {
    let name: String
    let size: CGFloat

    var body: some View {
        let ext = (name as NSString).pathExtension
        let type = ext.isEmpty ? UTType.folder : (UTType(filenameExtension: ext) ?? .data)
        Image(nsImage: NSWorkspace.shared.icon(for: type))
            .resizable()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// The sync screens' colours: Hearth's accent as an accent only (the
/// up-to-date tick, buttons); the system's orange where something needs the
/// person.
enum SyncTint {
    static let accent = Color(HearthColours(primary: "").accent)

    static func of(_ state: SyncTrayState) -> Color {
        switch state {
        case .upToDate, .syncing: accent
        case .attention: .orange
        case .paused, .offline, .signedOut, .notRunning: .secondary
        }
    }
}
#endif
