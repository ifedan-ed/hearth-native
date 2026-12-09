// Hearth's notifications, as the web's bell lists them: newest first, the
// unread ones marked; a tap opens what it is about (marked read), a swipe
// marks it read, and Mark all read clears them. Label and control only.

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

    var body: some View {
        List {
            if let failure = bell.failure {
                Text(failure).foregroundStyle(Color(colours.danger))
            }
            ForEach(bell.items, id: \.id) { item in
                Button { open(item) } label: { NotificationRow(item: item) }
                    .accessibilityIdentifier("bell.item.\(item.id)")
                    .swipeActions(edge: .trailing) {
                        if !item.read {
                            Button("Read") { Task { await bell.markRead(item.id) } }
                                .accessibilityIdentifier("bell.read.\(item.id)")
                        }
                    }
            }
        }
        .overlay {
            if bell.items.isEmpty && bell.failure == nil {
                ContentUnavailableView("No notifications", image: "ic_notifications")
            }
        }
        .navigationTitle("Notifications")
        #if os(iOS)
        // Between Done and Mark all read the bar has no room for the title
        // at the larger text sizes ("Notificati..."): there it goes under
        // the bar, whole, as a large title.
        .navigationBarTitleDisplayMode(typeSize >= .xxLarge ? .large : .inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Done") { dismiss() }.accessibilityIdentifier("bell.done")
            }
            ToolbarItem(placement: .confirmationAction) {
                Button("Mark all read") { Task { await bell.markAllRead() } }
                    .disabled(bell.unread == 0)
                    .accessibilityIdentifier("bell.readAll")
            }
        }
        .task { await bell.load() }
        .refreshable { await bell.load() }
    }

    /// Opens what the notification is about (as its link in the app, or
    /// Hearth's page), marked read.
    private func open(_ item: AppNotification) {
        Task { await bell.markRead(item.id) }
        guard let url = app.links.webAddress(item.link) else { return }
        dismiss()
        if !app.open(url) { openURL(url) }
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
