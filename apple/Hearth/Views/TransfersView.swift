// Uploads and downloads: progress, conflicts to settle (keep both,
// replace, discard), failures to retry; and changes Hearth refused.
// Finished transfers leave the list by themselves a minute after (the
// list is read again every few seconds while shown); Clear takes every
// finished and failed one off at once, a swipe one of them.

import HearthCore
import HearthKit
import SwiftUI

struct TransfersView: View {
    let model: TransfersModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        List {
            if !model.pending.isEmpty {
                Section("Changes") {
                    ForEach(model.pending, id: \.n) { p in
                        HStack {
                            Text(TransfersModel.words(p))
                                .foregroundStyle(p.refused ? Color(colours.danger) : Color(colours.text))
                            Spacer()
                            if p.refused {
                                Button("Dismiss") { Task { await model.drop(p) } }
                                    .accessibilityIdentifier("pending.drop")
                            }
                        }
                    }
                }
            }
            Section {
                ForEach(model.items, id: \.id) { t in
                    row(t)
                        .swipeActions {
                            if TransfersModel.isOver(t) {
                                Button("Remove", role: .destructive) { model.clear(t) }
                                    .accessibilityIdentifier("transfer.remove")
                            }
                        }
                }
            }
        }
        .overlay {
            if model.items.isEmpty && model.pending.isEmpty {
                ContentUnavailableView("No transfers", systemImage: "arrow.up.arrow.down")
            }
        }
        .navigationTitle("Transfers")
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done") { dismiss() }
                    .accessibilityIdentifier("transfers.done")
            }
            if !model.finished.isEmpty {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Clear") { model.clearFinished() }
                        .accessibilityIdentifier("transfers.clear")
                }
            }
        }
        // Read again while shown: a finished transfer leaves the list by
        // itself (the core lists it for a minute), with nothing else to
        // say the list changed.
        .task {
            model.reload()
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(5))
                model.reload()
            }
        }
    }

    private func row(_ t: TransferInfo) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Image(systemName: t.kind == .upload ? "arrow.up.circle" : "arrow.down.circle")
                    .foregroundStyle(.tint)
                Text(t.name).lineLimit(2)
                Spacer()
                if t.state == .queued {
                    Button("Cancel", systemImage: "xmark.circle") { model.cancel(t) }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .accessibilityIdentifier("transfer.cancel")
                }
            }
            if t.state == .queued {
                ProgressView(value: model.fraction(t))
                    .accessibilityIdentifier("transfer.progress")
            }
            HStack(alignment: .firstTextBaseline) {
                Text(t.state == .queued ? "\(TransfersModel.words(t)) · \(model.figures(t))" : TransfersModel.words(t))
                    .font(.footnote)
                    .monospacedDigit()
                    .accessibilityIdentifier("transfer.figures")
                    .foregroundStyle(t.state == .conflict || t.state == .failed ? Color(colours.danger) : Color(colours.muted))
                // The speed, small and quiet at the end of the line.
                if t.state == .queued, let speed = model.speed(t) {
                    Spacer(minLength: 8)
                    Text(speed)
                        .font(.caption2)
                        .monospacedDigit()
                        .foregroundStyle(.tertiary)
                        .accessibilityIdentifier("transfer.speed")
                }
            }
            if t.state == .conflict {
                // A row; one under another at the accessibility sizes,
                // where three side by side would break their words.
                let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading)) : AnyLayout(HStackLayout())
                layout {
                    Button("Keep both") { model.resolve(t, .keepBoth) }
                        .accessibilityIdentifier("transfer.keepboth")
                    Button("Replace") { model.resolve(t, .replace) }
                        .accessibilityIdentifier("transfer.replace")
                    Button("Discard", role: .destructive) { model.resolve(t, .discard) }
                        .accessibilityIdentifier("transfer.discard")
                }
                .buttonStyle(.bordered)
            } else if t.state == .failed {
                Button("Retry") { model.retry(t) }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("transfer.retry")
            }
        }
        .padding(.vertical, 4)
    }
}

/// The folder picker of Move: the cached folders, opened one by one, and
/// Move here.
/// The folder picker of Move and Copy, as a sheet: it opens in the folder
/// the item is in (a move or a copy is most often near by), with the way
/// back up through the folders above, as the Android app's does. It
/// opened at My files, from where a deep folder was many taps away.
struct MoveSheet: View {
    let entry: FileEntry
    let files: FilesModel
    let presenter: Presenter
    /// A copy is made; else the item is moved.
    let copy: Bool
    @State private var path: [String]

    init(entry: FileEntry, files: FilesModel, presenter: Presenter, copy: Bool) {
        self.entry = entry
        self.files = files
        self.presenter = presenter
        self.copy = copy
        _path = State(initialValue: FilesModel.ancestors(of: entry.parent))
    }

    var body: some View {
        NavigationStack(path: $path) {
            MovePicker(entry: entry, files: files, dir: "/", presenter: presenter, copy: copy)
                .navigationDestination(for: String.self) {
                    MovePicker(entry: entry, files: files, dir: $0, presenter: presenter, copy: copy)
                }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 420)
        #endif
    }
}

struct MovePicker: View {
    let entry: FileEntry
    let files: FilesModel
    let dir: String
    /// Handed in: a sheet's pushed screens do not carry the stack's
    /// environment on the Mac.
    let presenter: Presenter
    /// A copy is made here (also beside the original, where Hearth names
    /// it "<name> copy"); else the item is moved here.
    var copy = false

    var body: some View {
        let folder = files.folder(dir)
        List {
            ForEach(files.subfolders(of: dir).filter { $0.path != entry.path }, id: \.path) { f in
                NavigationLink(value: f.path) { Label(f.name, systemImage: "folder") }
                    .accessibilityIdentifier("move.\(f.name)")
            }
        }
        .navigationTitle(folder.name ?? "My files")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel") { closeAll() }
            }
            ToolbarItem(placement: .confirmationAction) {
                if copy {
                    Button("Copy here") {
                        Task { await files.copy(entry, into: dir) }
                        closeAll()
                    }
                    .disabled(!files.mayCreate(in: dir))
                    .accessibilityIdentifier("copy.here")
                } else {
                    Button("Move here") {
                        Task { await files.move(entry, into: dir) }
                        closeAll()
                    }
                    .disabled(dir == entry.parent || !files.mayCreate(in: dir))
                    .accessibilityIdentifier("move.here")
                }
            }
        }
        .task { await folder.refresh() }
    }

    /// The whole sheet closes, from any folder opened in it.
    private func closeAll() {
        presenter.moving = nil
        presenter.copying = nil
    }
}
