// Hearth's notifications, as the web's bell lists them: newest first, the
// unread ones marked. A tap opens what it is about (marked read); a swipe
// from the trailing edge deletes one (the whole way, or its Delete), from
// the leading edge marks it read; the menu
// marks all read or clears all. The list is the core's, which follows
// Hearth while the sheet is open or not (NotificationsModel), so one
// deleted on the web leaves here by itself. Label and control only.

import HearthCore
import HearthKit
import SwiftUI

struct NotificationsView: View {
    let bell: NotificationsModel
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    /// Clear all asks once before every notification goes.
    @State private var clearing = false

    var body: some View {
        List {
            if let failure = bell.failure {
                Text(failure).foregroundStyle(Color(colours.danger))
            }
            ForEach(bell.items, id: \.id) { item in
                Button { open(item) } label: { NotificationRow(item: item) }
                    .accessibilityIdentifier("bell.item.\(item.id)")
                    // As Mail has them: Read from the leading edge in the
                    // accent colour, Delete alone from the trailing edge
                    // in red; a full swipe does either.
                    .swipeActions(edge: .leading) {
                        if !item.read {
                            Button { bell.markRead(item.id) } label: {
                                Label("Read", systemImage: "envelope.open")
                            }
                            .tint(.accentColor)
                            .accessibilityIdentifier("bell.read.\(item.id)")
                        }
                    }
                    .swipeActions(edge: .trailing) {
                        Button(role: .destructive) { bell.delete(item.id) } label: {
                            Label("Delete", systemImage: "trash")
                        }
                        // The app's accent tint reaches swipe buttons too and
                        // turned Delete blue beside Read; red is set here.
                        .tint(.red)
                        .accessibilityIdentifier("bell.delete.\(item.id)")
                    }
                    // The same two where there is a pointer (the Mac, an
                    // iPad with a mouse) or a long press.
                    .contextMenu {
                        if !item.read {
                            Button("Mark read", systemImage: "envelope.open") { bell.markRead(item.id) }
                        }
                        Button("Delete", systemImage: "trash", role: .destructive) { bell.delete(item.id) }
                    }
            }
        }
        .animation(.default, value: bell.items.map(\.id))
        .overlay {
            if bell.items.isEmpty && bell.failure == nil {
                ContentUnavailableView("No notifications", image: "ic_notifications")
            }
        }
        .navigationTitle("Notifications")
        #if os(iOS)
        // At the larger text sizes the bar has no room for the title
        // between its buttons ("Notificati..."): there it goes under the
        // bar, whole, as a large title.
        .navigationBarTitleDisplayMode(typeSize >= .xxLarge ? .large : .inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Done") { dismiss() }.accessibilityIdentifier("bell.done")
            }
            // One menu for what acts on the whole list.
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button("Mark all read") { bell.markAllRead() }
                        .disabled(bell.unread == 0)
                        .accessibilityIdentifier("bell.readAll")
                    Button("Clear all", role: .destructive) { clearing = true }
                        .disabled(bell.items.isEmpty)
                        .accessibilityIdentifier("bell.clearAll")
                } label: {
                    Label { Text("More") } icon: { Image("ic_more_horizontal") }
                }
                .accessibilityIdentifier("bell.more")
            }
        }
        .confirmationDialog("Clear all", isPresented: $clearing) {
            Button("Clear all", role: .destructive) { bell.clearAll() }
                .accessibilityIdentifier("bell.clearAll.confirm")
        }
        .task { await bell.refresh() }
        .refreshable { await bell.refresh() }
    }

    /// Opens what the notification is about (as its link in the app, or
    /// Hearth's page), marked read.
    private func open(_ item: AppNotification) {
        bell.markRead(item.id)
        guard let url = app.links.webAddress(item.link) else { return }
        dismiss()
        if !app.open(url, fromApp: true) { openURL(url) }
    }
}

/// One notification: its line, when, and a dot while unread.
private struct NotificationRow: View {
    let item: AppNotification
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Circle()
                .fill(item.read ? Color.clear : Color.accentColor)
                .frame(width: 8, height: 8)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.subject)
                    .fontWeight(item.read ? .regular : .semibold)
                    .foregroundStyle(Color.primary)
                if let when = Self.date(item.createdAt) {
                    Text(when, format: .relative(presentation: .named))
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(item.read ? "" : "Unread")
    }

    /// Hearth's RFC 3339 time.
    static func date(_ text: String) -> Date? {
        ISO8601DateFormatter().date(from: text)
            ?? {
                let f = ISO8601DateFormatter()
                f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
                return f.date(from: text)
            }()
    }
}
