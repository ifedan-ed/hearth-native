// The app's App Shortcuts: New Note and Quick Note, offered by Spotlight
// and Siri without any set-up (the intents are Intents/NoteIntents.swift).
// Their symbols are the system's: Shortcuts and Spotlight draw them.

import AppIntents

struct HearthShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: NewNoteIntent(),
                    phrases: ["New note in \(.applicationName)", "Make a note in \(.applicationName)"],
                    shortTitle: "New Note", systemImageName: "square.and.pencil")
        AppShortcut(intent: QuickNoteIntent(),
                    phrases: ["Quick note in \(.applicationName)"],
                    shortTitle: "Quick Note", systemImageName: "note.text.badge.plus")
    }
}
