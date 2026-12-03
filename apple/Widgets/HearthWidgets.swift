// Hearth's widgets extension (iPhone and iPad): New Note and Quick Note as
// Control Center and Lock Screen controls (iOS 18's controls), and New
// Note as a Lock Screen widget. Each opens the app on the new note. The
// symbols are the system's: controls take SF Symbols only.

import AppIntents
import SwiftUI
import WidgetKit

@main
struct HearthWidgets: WidgetBundle {
    var body: some Widget {
        NewNoteControl()
        QuickNoteControl()
        NewNoteWidget()
    }
}

/// New Note in Control Center, on the Lock Screen or the Action button.
struct NewNoteControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "com.danvics.hearth.control.new-note") {
            ControlWidgetButton(action: NewNoteIntent()) {
                Label("New Note", systemImage: "square.and.pencil")
            }
        }
        .displayName("New Note")
    }
}

/// Quick Note in Control Center, on the Lock Screen or the Action button.
struct QuickNoteControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "com.danvics.hearth.control.quick-note") {
            ControlWidgetButton(action: QuickNoteIntent()) {
                Label("Quick Note", systemImage: "note.text.badge.plus")
            }
        }
        .displayName("Quick Note")
    }
}

/// New Note on the Lock Screen: a round widget that opens the app's link.
struct NewNoteWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "com.danvics.hearth.widget.new-note", provider: Still()) { _ in
            ZStack {
                AccessoryWidgetBackground()
                Image(systemName: "square.and.pencil").font(.title2)
            }
            .widgetURL(URL(string: "hearth:///notes/new"))
            .containerBackground(for: .widget) {}
            .accessibilityLabel("New Note")
        }
        .configurationDisplayName("New Note")
        .supportedFamilies([.accessoryCircular])
    }
}

/// The widget never changes: one entry, for ever.
struct Still: TimelineProvider {
    struct Entry: TimelineEntry {
        let date: Date
    }

    func placeholder(in context: Context) -> Entry { Entry(date: .now) }

    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) {
        completion(Entry(date: .now))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
        completion(Timeline(entries: [Entry(date: .now)], policy: .never))
    }
}
