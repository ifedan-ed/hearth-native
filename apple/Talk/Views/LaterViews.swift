// Send later's sheets: a custom day and time, and the chat's scheduled
// messages (each opened to change its words or time, send it now, or
// delete it). The times are in the person's zone (Hearth's Settings, as
// the web's; the device's when none is set).

import HearthKit
import SwiftUI
import TalkKit

/// A day and time to come for the draft.
struct LaterTimeSheet: View {
    let zone: TimeZone
    let pick: (Date) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var at = Date.now.addingTimeInterval(86_400)

    var body: some View {
        NavigationStack {
            Form {
                DatePicker("Send at", selection: $at, in: Date.now..., displayedComponents: [.date, .hourAndMinute])
                    .datePickerStyle(.graphical)
                    .environment(\.timeZone, zone)
                    .accessibilityIdentifier("later.picker")
                if zone != .current { Text(zone.identifier.replacingOccurrences(of: "_", with: " ")).foregroundStyle(.secondary) }
            }
            .onAppear {
                var c = Calendar.current
                c.timeZone = zone
                at = LaterPreset.presets(now: .now, calendar: c).first { if case .tomorrow = $0 { true } else { false } }?.date ?? at
            }
            .navigationTitle("Send later")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Schedule") { pick(at); dismiss() }
                        .disabled(at <= .now)
                        .accessibilityIdentifier("later.schedule")
                }
            }
        }
    }
}

/// The chat's scheduled messages, soonest first.
struct ScheduledSheet: View {
    @State var model: LaterModel
    let zone: TimeZone
    @Environment(\.dismiss) private var dismiss
    @State private var editing: LaterMessage?

    var body: some View {
        NavigationStack {
            List {
                if let error = model.error { Text(error).foregroundStyle(.red) }
                if let items = model.items {
                    if items.isEmpty { Text("No scheduled messages").foregroundStyle(.secondary) }
                    ForEach(items) { l in
                        Button { editing = l } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(l.text).lineLimit(3).foregroundStyle(.primary)
                                Text(Self.when(l.atMs, zone)).font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                        // Words and time as text, not in the button's tint.
                        .tint(.primary)
                        .accessibilityIdentifier("later.item")
                        .swipeActions {
                            Button("Delete", role: .destructive) { Task { await model.delete(l.id) } }
                        }
                    }
                } else {
                    ProgressView()
                }
            }
            .navigationTitle("Scheduled messages")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .task { await model.load() }
            .sheet(item: $editing) { l in EditLaterSheet(later: l, model: model, zone: zone) }
        }
    }

    static func when(_ ms: Int64, _ zone: TimeZone) -> String {
        Date(timeIntervalSince1970: Double(ms) / 1000).formatted(Date.FormatStyle(date: .abbreviated, time: .shortened, timeZone: zone))
    }
}

/// One scheduled message: its words and time to change, Send now, Delete.
private struct EditLaterSheet: View {
    let later: LaterMessage
    let model: LaterModel
    let zone: TimeZone
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var at = Date.now

    var body: some View {
        NavigationStack {
            Form {
                TextField("Message", text: $text, axis: .vertical).accessibilityIdentifier("later.text")
                DatePicker("Send at", selection: $at, in: Date.now..., displayedComponents: [.date, .hourAndMinute])
                    .environment(\.timeZone, zone)
                Section {
                    Button("Send now") { Task { await model.sendNow(later.id); dismiss() } }
                        .accessibilityIdentifier("later.now")
                    Button("Delete", role: .destructive) { Task { await model.delete(later.id); dismiss() } }
                        .accessibilityIdentifier("later.delete")
                }
            }
            .navigationTitle("Scheduled message")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
                        let was = Date(timeIntervalSince1970: Double(later.atMs) / 1000)
                        Task {
                            await model.edit(later.id, text: words == later.text ? nil : words,
                                             at: abs(at.timeIntervalSince(was)) < 1 ? nil : at)
                            dismiss()
                        }
                    }
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .accessibilityIdentifier("later.save")
                }
            }
            .onAppear {
                text = later.text
                at = Date(timeIntervalSince1970: Double(later.atMs) / 1000)
            }
        }
    }
}
