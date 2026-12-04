// The app's App Shortcuts: what Spotlight, Siri and the Shortcuts app
// offer without any set-up. An app has one provider: each place adds its
// shortcuts here, one AppShortcut each, in its own group below (the
// intents themselves are in Intents/, a file each). The symbols are the
// system's: Shortcuts and Spotlight draw them.

import AppIntents

struct HearthShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        // Notes.
        AppShortcut(intent: NewNoteIntent(),
                    phrases: ["New note in \(.applicationName)", "Make a note in \(.applicationName)",
                              "Create a \(.applicationName) note"],
                    shortTitle: "New Note", systemImageName: "square.and.pencil")
        AppShortcut(intent: QuickNoteIntent(),
                    phrases: ["Quick note in \(.applicationName)", "New quick note in \(.applicationName)"],
                    shortTitle: "Quick Note", systemImageName: "note.text.badge.plus")
    }
}
