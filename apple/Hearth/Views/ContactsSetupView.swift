// Contacts and Calendar: Settings' screen (the state, Add, Remove, the
// steps in Settings) and the one-time offer after sign-in. Label and
// control only (docs/design.md): the steps are short labelled rows.

import HearthKit
import SwiftUI

/// Settings > Contacts and Calendar.
struct ContactsSetupView: View {
    let setup: ContactsSetupModel

    var body: some View {
        Form {
            Section {
                LabeledContent("Status") {
                    if setup.state == .working {
                        ProgressView()
                    } else {
                        Text(setup.state.label).accessibilityIdentifier("contacts.state")
                    }
                }
            }
            ContactsSetupContent(setup: setup)
        }
        .formStyle(.grouped)
        .navigationTitle("Contacts and Calendar")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .modifier(ContactsSetupChecks(setup: setup))
        .onDisappear { setup.stepsClosed() }
    }
}

/// The steps and the buttons for each state, shared by Settings' screen
/// and the offer.
struct ContactsSetupContent: View {
    let setup: ContactsSetupModel
    @Environment(\.colours) private var colours

    var body: some View {
        switch setup.state {
        case .notAdded:
            MailboxesSection(setup: setup)
            Section { addButton }
        case .working:
            Section {
                HStack {
                    ProgressView()
                    Spacer()
                }
                .accessibilityIdentifier("contacts.working")
            }
        case .downloaded:
            StepsSection(steps: ContactsSteps.install, id: "contacts.steps.install")
            // Add again only once the download's address has run out: the
            // downloaded profile is the one to install until then, and a
            // new one each tap would make a password each time.
            TimelineView(.everyMinute) { context in
                if !setup.downloadWaits(at: context.date) { MailboxesSection(setup: setup) }
                Section {
                    settingsButton
                    if !setup.downloadWaits(at: context.date) {
                        addButton.accessibilityIdentifier("contacts.add.again")
                    }
                }
            }
            Section { removeButton }
        case .added:
            Section {
                ForEach(SystemApp.available, id: \.self) { app in
                    Button(app.title) { app.open() }
                        .accessibilityIdentifier("contacts.open.\(app.rawValue)")
                }
            }
            if !setup.mailboxes.isEmpty {
                MailboxesSection(setup: setup)
                // A new profile with the mailboxes as now chosen; it
                // replaces the installed one.
                Section {
                    Button("Update") { Task { await setup.add(deviceName: Device.name, opener: SystemProfileOpener()) } }
                        .accessibilityIdentifier("contacts.update")
                }
            }
            Section { removeButton }
        case .removed:
            StepsSection(steps: ContactsSteps.remove, id: "contacts.steps.remove")
            Section { settingsButton }
        case .failed(let message):
            Section {
                Text(message).foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("contacts.error")
            }
            MailboxesSection(setup: setup)
            Section { addButton }
        }
    }

    private var addButton: some View {
        Button("Add") { Task { await setup.add(deviceName: Device.name, opener: SystemProfileOpener()) } }
            .accessibilityIdentifier("contacts.add")
    }

    private var removeButton: some View {
        Button("Remove", role: .destructive) { Task { await setup.remove() } }
            .accessibilityIdentifier("contacts.remove")
    }

    private var settingsButton: some View {
        Button("Open Settings") { SystemSettings.open() }
            .accessibilityIdentifier("contacts.settings")
    }
}

/// The Hearth Mail mailboxes to put in the profile, one switch each;
/// nothing when Hearth offers none.
private struct MailboxesSection: View {
    let setup: ContactsSetupModel

    var body: some View {
        if !setup.mailboxes.isEmpty {
            Section("Mail") {
                ForEach(setup.mailboxes, id: \.id) { box in
                    Toggle(box.address, isOn: Binding(get: { setup.chosenMailboxes.contains(box.id) },
                                                      set: { setup.choose(box.id, $0) }))
                        .accessibilityIdentifier("contacts.mail.\(box.address)")
                }
            }
        }
    }
}

/// Numbered steps, each a symbol and a short label.
private struct StepsSection: View {
    let steps: [ContactsSteps.Step]
    let id: String
    /// One width for every symbol, so the labels line up; it grows with
    /// the person's text size.
    @ScaledMetric private var symbolWidth = 28.0

    var body: some View {
        Section {
            ForEach(Array(steps.enumerated()), id: \.offset) { n, step in
                Label {
                    Text("\(n + 1). \(step.label)")
                } icon: {
                    Image(systemName: step.symbol).foregroundStyle(.secondary).frame(width: symbolWidth)
                }
            }
        }
        .accessibilityIdentifier(id)
    }
}

/// Where the profile is installed and removed on each platform (iOS 26,
/// macOS 26). Apps cannot open these places themselves.
enum ContactsSteps {
    struct Step {
        let symbol: String
        let label: String
    }

    #if os(iOS)
    static let install = [
        Step(symbol: "gear", label: "Settings"),
        Step(symbol: "arrow.down.circle", label: "Profile Downloaded"),
        Step(symbol: "checkmark.shield", label: "Install"),
    ]
    static let remove = [
        Step(symbol: "gear", label: "Settings"),
        Step(symbol: "gearshape.2", label: "General"),
        Step(symbol: "lock.shield", label: "VPN & Device Management"),
        Step(symbol: "trash", label: "Hearth > Remove Profile"),
    ]
    #else
    static let install = [
        Step(symbol: "gear", label: "System Settings"),
        Step(symbol: "gearshape.2", label: "General > Device Management"),
        Step(symbol: "checkmark.shield", label: "Hearth > Install"),
    ]
    static let remove = [
        Step(symbol: "gear", label: "System Settings"),
        Step(symbol: "gearshape.2", label: "General > Device Management"),
        Step(symbol: "minus.circle", label: "Hearth > Remove"),
    ]
    #endif
}

/// Checks Hearth when the screen shows and when the app comes back to
/// the front (from Settings, after installing), and keeps checking while
/// the steps to install are shown, until the device's accounts sign in.
struct ContactsSetupChecks: ViewModifier {
    let setup: ContactsSetupModel
    @Environment(\.scenePhase) private var scenePhase

    func body(content: Content) -> some View {
        content
            .task {
                await setup.loadMailboxes()
                await setup.refresh()
            }
            .onChange(of: scenePhase) {
                if scenePhase == .active { Task { await setup.refresh() } }
            }
            .task(id: setup.state == .downloaded) {
                if setup.state == .downloaded { await setup.watchInstall() }
            }
    }
}

/// The one-time offer after sign-in, a sheet: the three apps, Add and
/// Not now; after Add, the same steps as Settings' screen and Done.
struct ContactsOfferSheet: View {
    let setup: ContactsSetupModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack(spacing: 28) {
                        Spacer()
                        ForEach(["person.crop.circle", "calendar", "checklist"], id: \.self) {
                            Image(systemName: $0).font(.largeTitle).foregroundStyle(.tint)
                        }
                        Spacer()
                    }
                    .accessibilityHidden(true)
                    .padding(.vertical, 8)
                }
                if setup.state == .notAdded {
                    MailboxesSection(setup: setup)
                    Section {
                        Button("Add") { Task { await setup.add(deviceName: Device.name, opener: SystemProfileOpener()) } }
                            .accessibilityIdentifier("offer.add")
                        Button("Not now") { dismiss() }
                            .accessibilityIdentifier("offer.notnow")
                    }
                } else {
                    ContactsSetupContent(setup: setup)
                }
            }
            .formStyle(.grouped)
            .navigationTitle("Contacts and Calendar")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                if setup.state != .notAdded {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { dismiss() }.accessibilityIdentifier("offer.done")
                    }
                }
            }
        }
        .modifier(ContactsSetupChecks(setup: setup))
        .onAppear { setup.offerSeen() }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 300)
        #else
        // Half the screen for Add and Not now; the steps after Add scroll
        // or take the whole height. At the accessibility sizes the whole
        // height from the start: with Mail's row half the screen left Add
        // below the fold.
        .presentationDetents(typeSize.isAccessibilitySize ? [.large] : [.medium, .large])
        #endif
    }
}

extension ContactsSetupModel.State {
    /// Settings' row and the screen's status (the screen shows a spinner
    /// while working).
    var label: String {
        switch self {
        case .notAdded, .removed, .failed, .working: "Not added"
        case .downloaded: "Waiting to sign in"
        case .added: "Signed in"
        }
    }
}
