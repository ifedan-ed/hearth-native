// The working display while an answer is written (one line: three dots,
// the running step's words, a chevron) and the Summary of a turn's
// workings (a sheet on phones, a dialog on iPad and the Mac).

import HearthCore
import HearthKit
import SwiftUI

/// The one live line; a tap opens the Summary.
struct WorkingLine: View {
    let label: String
    let open: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: open) {
            HStack(spacing: 10) {
                Dots()
                Text(label).font(.subheadline).lineLimit(1).truncationMode(.tail)
                Image("ic_chevron_right").resizable().frame(width: 16, height: 16)
            }
            .foregroundStyle(Color(colours.muted))
            .frame(minHeight: 40)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("copilot.working")
    }
}

/// Three dots; the lit one, in the accent, moves along them (still when
/// Reduce Motion is on).
struct Dots: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.colours) private var colours

    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.4)) { t in
            let lit = still ? 0 : Int(t.date.timeIntervalSinceReferenceDate / 0.4) % 3
            HStack(spacing: 4) {
                ForEach(0..<3, id: \.self) { i in
                    Circle().fill(i == lit ? Color(colours.accent) : Color(colours.muted).opacity(0.5)).frame(width: 6, height: 6)
                }
            }
        }
        .accessibilityHidden(true)
    }
}

/// The Summary: "Summary" and Close over a timeline of the steps that did
/// not fail and the thoughts, "Thinking…" last while it works. It reads
/// the turn as it streams, so it moves on while open.
struct SummaryView: View {
    let rows: [CopilotSummaryRow]
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { i, r in
                        TimelineRow(row: r, last: i == rows.count - 1)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
            }
            .navigationTitle("Summary")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }.accessibilityIdentifier("copilot.summary.close")
                }
            }
        }
        .accessibilityIdentifier("copilot.summary")
    }
}

/// One row: its mark on the line, its words beside it.
private struct TimelineRow: View {
    let row: CopilotSummaryRow
    let last: Bool
    @State private var open = false
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            mark
                .frame(width: 28)
                .frame(maxHeight: .infinity, alignment: .top)
                .background(alignment: .top) {
                    if !last { Rectangle().fill(Color(colours.border).opacity(0.5)).frame(width: 1).padding(.top, 28) }
                }
            VStack(alignment: .leading, spacing: 2) { words }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 4)
                .padding(.bottom, 16)
        }
        .fixedSize(horizontal: false, vertical: true)
        .contentShape(Rectangle())
        .onTapGesture { if case .thought(_, let rest) = row, !rest.isEmpty { open.toggle() } }
    }

    @ViewBuilder private var mark: some View {
        if case .step(let icon, _, _, let running) = row {
            Image(Self.icon(icon)).resizable().frame(width: 16, height: 16)
                .opacity(running ? 0.6 : 1)
                .frame(width: 28, height: 28)
                .background(Color(colours.fill), in: Circle())
        } else {
            Circle().fill(Color(colours.muted)).frame(width: 8, height: 8).padding(.top, 10)
        }
    }

    @ViewBuilder private var words: some View {
        switch row {
        case .step(_, let title, let subtitle, _):
            Text(title)
            if !subtitle.isEmpty { Text(subtitle).font(.subheadline).foregroundStyle(Color(colours.muted)) }
        case .thought(let first, let rest):
            Text(first).lineLimit(open ? nil : 2)
            if open, !rest.isEmpty { Text(rest).font(.subheadline).foregroundStyle(Color(colours.muted)) }
        case .thinking:
            Text("Thinking…").foregroundStyle(Color(colours.muted))
        }
    }

    /// A step's mark, by its kind of tool.
    static func icon(_ i: CopilotStepIcon) -> String {
        switch i {
        case .globe: "ic_globe"
        case .search: "ic_search"
        case .mail: "ic_app_mail"
        case .calendar: "ic_app_calendar"
        case .picture: "ic_image"
        case .file: "ic_file"
        }
    }
}
