// What needs the person (docs/plans/desktop.md, section 3, screens 3 and
// 4): in the panel, a card each for a large removal (Keep Files, Allow), a
// stop (its one action), items not synced and conflict copies (each opening
// the sync window) and recovered items (shown in the Finder); in the
// window, the full lists.

import AppKit
import DesktopKit
import SwiftUI

/// One card of the panel's attention part.
struct SyncCard<Actions: View>: View {
    let icon: String
    let title: String
    var detail: String?
    var tint: Color = .orange
    @ViewBuilder let actions: Actions

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            SyncGlyph(name: icon, size: 20).foregroundStyle(tint)
            VStack(alignment: .leading, spacing: 6) {
                Text(title).font(.callout.weight(.semibold))
                if let detail {
                    Text(detail)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack(spacing: 8) { actions }
                    .controlSize(.small)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
        .padding(.horizontal, 10)
        .padding(.top, 10)
        // One element holding its parts, so an identifier given to the card
        // names the card and leaves its buttons' own identifiers alone.
        .accessibilityElement(children: .contain)
    }
}

/// One account's attention cards in the panel.
struct SyncAttentionCards: View {
    let attention: SyncAttention
    let model: SyncModel
    let open: (SyncHost.Route) -> Void
    let signInAgain: () -> Void

    var body: some View {
        ForEach(Array(attention.massChanges.enumerated()), id: \.offset) { _, change in
            SyncCard(icon: "sync_warning", title: "Large removal",
                     detail: SyncWordsMac.massChange(change)) {
                Button("Keep Files") { Task { await model.keepFiles(attention.account.id, token: attention.massChangeToken) } }
                    .accessibilityIdentifier("sync.keepFiles")
                Button("Allow") { Task { await model.allow(attention.account.id, token: attention.massChangeToken) } }
                    .accessibilityIdentifier("sync.allow")
                Button("Details…") { open(.attention) }
                    .accessibilityIdentifier("sync.massChange.details")
            }
            .accessibilityIdentifier("sync.card.massChange")
        }
        if let stop = attention.stop {
            SyncCard(icon: "sync_attention", title: "Stopped", detail: stop.text) {
                Button(SyncWordsMac.action(stop.action)) {
                    if stop.action == .signInAgain {
                        Task {
                            if await model.act(.signInAgain, account: attention.account.id) { signInAgain() }
                        }
                    } else {
                        Task { await model.act(stop.action, account: attention.account.id) }
                    }
                }
                .accessibilityIdentifier("sync.stopAction")
            }
            .accessibilityIdentifier("sync.card.stop")
        }
        if !attention.problems.isEmpty {
            SyncCard(icon: "sync_warning", title: SyncWordsMac.count(attention.problems.count, "item not synced", "items not synced")) {
                Button("Details…") { open(.attention) }
                    .accessibilityIdentifier("sync.problems")
            }
        }
        if !attention.conflicts.isEmpty {
            SyncCard(icon: "sync_conflict", title: SyncWordsMac.count(attention.conflicts.count, "conflict", "conflicts")) {
                Button("Review…") { open(.conflicts) }
                    .accessibilityIdentifier("sync.conflicts")
            }
        }
        if let recovered = attention.recovered {
            SyncCard(icon: "sync_folder", title: SyncWordsMac.count(recovered.count, "recovered item", "recovered items"), tint: .secondary) {
                Button("Show in Finder") { NSWorkspace.shared.open(recovered.folder) }
                    .accessibilityIdentifier("sync.recovered")
            }
        }
    }
}

/// The sync window's Needs attention page: large removals with their
/// examples, stops, items not synced with their reasons.
struct SyncAttentionPage: View {
    let model: SyncModel
    let signInAgain: (SyncAccount) -> Void

    var body: some View {
        Form {
            ForEach(model.attention, id: \.account.id) { attention in
                ForEach(Array(attention.massChanges.enumerated()), id: \.offset) { n, change in
                    Section("Large removal") {
                        LabeledContent("Items", value: change.count.formatted())
                        LabeledContent("Where", value: SyncWordsMac.side(change.side))
                        if n == 0 && attention.removedBefore > 0 {
                            LabeledContent("Removed already", value: attention.removedBefore.formatted())
                        }
                        ForEach(change.examples, id: \.self) { path in
                            Label(SyncPaths.name(path), image: "sync_file").help(path)
                        }
                        HStack {
                            Spacer()
                            Button("Keep Files") { Task { await model.keepFiles(attention.account.id, token: attention.massChangeToken) } }
                                .accessibilityIdentifier("sync.window.keepFiles")
                            Button("Allow") { Task { await model.allow(attention.account.id, token: attention.massChangeToken) } }
                                .accessibilityIdentifier("sync.window.allow")
                        }
                    }
                }
                if let stop = attention.stop {
                    Section("Stopped") {
                        Text(stop.text)
                        if let failure = model.failure {
                            Label(failure, systemImage: "exclamationmark.circle").foregroundStyle(.red)
                        }
                        HStack {
                            Spacer()
                            Button(SyncWordsMac.action(stop.action)) {
                                Task {
                                    let done = await model.act(stop.action, account: attention.account.id)
                                    if done && stop.action == .signInAgain { signInAgain(attention.account) }
                                }
                            }
                        }
                    }
                }
                if !attention.problems.isEmpty {
                    Section("Not synced") {
                        ForEach(attention.problems, id: \.path) { problem in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(SyncPaths.name(problem.path)).lineLimit(1).truncationMode(.middle)
                                Text(problem.reason).font(.caption).foregroundStyle(.secondary)
                            }
                            .help(problem.path)
                            .accessibilityElement(children: .combine)
                        }
                    }
                }
            }
            if model.attention.allSatisfy({ $0.massChanges.isEmpty && $0.stop == nil && $0.problems.isEmpty }) {
                Section { Text("Nothing waits").foregroundStyle(.secondary) }
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.attentionPage")
    }
}

/// The sync window's Conflicts page: each copy with its original beside
/// it, the device and time from its name; Open Both, Show in Finder, Keep
/// This Copy, Keep Both. Without a known original, the copy alone: Open,
/// Show in Finder, Keep Both.
struct SyncConflictsPage: View {
    let host: SyncHost
    let model: SyncModel
    @State private var failure: String?

    var body: some View {
        Form {
            if let failure {
                Label(failure, systemImage: "exclamationmark.circle").foregroundStyle(.red)
            }
            ForEach(model.attention, id: \.account.id) { attention in
                ForEach(attention.conflicts, id: \.path) { conflict in
                    Section {
                        SyncConflictFile(name: SyncPaths.name(conflict.path),
                                         detail: "\(conflict.device) · \(SyncWordsMac.localTime(conflict.made))")
                        if let original = conflict.original {
                            SyncConflictFile(name: SyncPaths.name(original), detail: "Original")
                        }
                        HStack(spacing: 8) {
                            let urls = [conflict.path, conflict.original].compactMap(\.self).map { SyncPaths.url($0, in: attention.account) }
                            Button(conflict.original == nil ? "Open" : "Open Both") { urls.forEach(host.open) }
                            Button("Show in Finder") { host.showInFinder(urls) }
                            Spacer()
                            Button("Keep Both") {
                                resolve { try host.conflictFiles.keepBoth(conflict, in: attention.account) }
                            }
                            if conflict.original != nil {
                                Button("Keep This Copy") {
                                    resolve { try host.conflictFiles.keepCopy(conflict, in: attention.account) }
                                }
                            }
                        }
                    }
                }
            }
            if model.attention.allSatisfy({ $0.conflicts.isEmpty }) {
                Section { Text("No conflicts").foregroundStyle(.secondary) }
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.conflictsPage")
    }

    private func resolve(_ work: () throws -> Void) {
        do {
            try work()
            failure = nil
        } catch {
            failure = SyncWords.of(error)
            model.readCopiesAgain()
        }
        Task { await model.refresh() }
    }
}

/// One file of a conflict: its Finder icon, its name, a detail line.
private struct SyncConflictFile: View {
    let name: String
    let detail: String

    var body: some View {
        HStack(spacing: 10) {
            SyncFileIcon(name: name, size: 32)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).lineLimit(1).truncationMode(.middle)
                Text(detail).font(.caption).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// The sync screens' words for the shared code's values.
enum SyncWordsMac {
    static func count(_ n: Int, _ one: String, _ many: String) -> String {
        n == 1 ? "1 \(one)" : "\(n.formatted()) \(many)"
    }

    static func side(_ side: String) -> String {
        side == "this device" ? "This Mac" : side
    }

    static func massChange(_ change: SyncMassChange) -> String {
        "\(count(Int(change.count), "item", "items")) · \(side(change.side))"
    }

    static func action(_ action: SyncStopAction) -> String {
        switch action {
        case .confirmFolder: "Confirm Folder"
        case .confirmServer: "Confirm Server"
        case .signInAgain: "Sign In Again"
        case .tryAgain: "Try Again"
        }
    }

    /// A conflict copy's time, the digits its name holds, in the Mac's
    /// date style (seconds since 1970 read as UTC: conflictCopy).
    static func localTime(_ seconds: Int64) -> String {
        var style = Date.FormatStyle(date: .abbreviated, time: .shortened)
        style.timeZone = .gmt
        return Date(timeIntervalSince1970: TimeInterval(seconds)).formatted(style)
    }
}
