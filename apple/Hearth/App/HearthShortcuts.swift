// The app's App Shortcuts: what Spotlight, Siri and the Shortcuts app
// offer without any set-up. An app has one provider, this one: each
// place adds its shortcuts here, one AppShortcut each, in its own group
// below (the intents themselves are in Intents/, a file each). The
// symbols are the system's: Shortcuts and Spotlight draw them. The
// system takes ten at most.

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
        // Files.
        AppShortcut(intent: SearchHearthIntent(),
                    phrases: ["Search \(.applicationName)", "Search in \(.applicationName)",
                              "Find a file in \(.applicationName)"],
                    shortTitle: "Search", systemImageName: "magnifyingglass")
        AppShortcut(intent: OpenRecentFileIntent(),
                    phrases: ["Open a recent file in \(.applicationName)", "Open \(\.$file) in \(.applicationName)"],
                    shortTitle: "Open Recent File", systemImageName: "clock")
        #if os(iOS)
        AppShortcut(intent: ScanDocumentIntent(),
                    phrases: ["Scan a document with \(.applicationName)", "Scan with \(.applicationName)",
                              "Scan to \(.applicationName)"],
                    shortTitle: "Scan", systemImageName: "doc.viewfinder")
        #endif
    }
}
