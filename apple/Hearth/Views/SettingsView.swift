// Settings: the account, connecting this device for sync, Contacts and
// Calendar, an update on offer (ad hoc builds), signing out.

import HearthCore
import HearthKit
import SwiftUI

struct SettingsView: View {
    let account: Account
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    @State private var sync: SyncConnectModel
    @State private var browser = SystemBrowser()
    @State private var confirmSignOut = false

    init(account: Account, core: any HearthProtocol) {
        self.account = account
        _sync = State(initialValue: SyncConnectModel(core: core))
    }

    var body: some View {
        Form {
            Section("Account") {
                LabeledContent("Name", value: account.displayName)
                LabeledContent("Username", value: account.username)
                LabeledContent("Hearth", value: account.instanceName)
            }
            Section("Sync") { syncRow }
            if let setup = app.contactsSetup {
                Section {
                    NavigationLink {
                        ContactsSetupView(setup: setup)
                    } label: {
                        LabeledContent("Contacts and Calendar", value: setup.state.label)
                    }
                    .accessibilityIdentifier("settings.contacts")
                }
            }
            if let updates = app.updates, let row = UpdateRow(model: updates) {
                Section { row }
            }
            Section {
                Button("Sign out", role: .destructive) { confirmSignOut = true }
                    .accessibilityIdentifier("settings.signout")
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Settings")
        .confirmationDialog("Sign out", isPresented: $confirmSignOut) {
            Button("Sign out", role: .destructive) {
                Task {
                    await app.signOut()
                    dismiss()
                }
            }
            .accessibilityIdentifier("settings.signout.confirm")
        }
        #if os(iOS)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done") { dismiss() }.accessibilityIdentifier("settings.done")
            }
        }
        #endif
    }

    @ViewBuilder private var syncRow: some View {
        switch sync.state {
        case .notConnected:
            connectButton
        case .waiting(let code):
            HStack {
                ProgressView()
                Text("Waiting")
                if !code.isEmpty { Text(code).monospaced() }
                Spacer()
                Button("Cancel") { sync.cancel() }
            }
            .accessibilityIdentifier("sync.waiting")
        case .connected:
            Label("Connected", systemImage: "checkmark.circle.fill")
                .foregroundStyle(.tint)
                .accessibilityIdentifier("sync.connected")
        case .denied:
            LabeledContent("Denied") { connectButton }
        case .expired:
            LabeledContent("Expired") { connectButton }
        case .failed(let message):
            Text(message).foregroundStyle(Color(colours.danger))
            connectButton
        }
    }

    private var connectButton: some View {
        Button("Connect this device") { sync.connect(deviceName: Device.name, browser: browser) }
            .accessibilityIdentifier("sync.connect")
    }
}

/// "Update available", the offered version and Install (label and control
/// only); nothing when there is no update.
struct UpdateRow: View {
    let model: UpdateModel
    private let update: Update
    private let failed: Bool

    init?(model: UpdateModel) {
        self.model = model
        switch model.state {
        case .none: return nil
        case .available(let u), .opening(let u): (update, failed) = (u, false)
        case .failed(let u): (update, failed) = (u, true)
        }
    }

    var body: some View {
        LabeledContent {
            if case .opening = model.state {
                ProgressView()
            } else {
                Button("Install") { Task { await model.install() } }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("update.install")
            }
        } label: {
            Text(failed ? "Update failed" : "Update available").accessibilityIdentifier("update")
            // Verbatim: a build number is not a quantity (no "100,000").
            Text(verbatim: "\(update.version) (\(update.build))")
        }
    }
}

#if os(macOS)
/// The Mac's Settings window.
struct MacSettingsView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        Group {
            if let account = app.account {
                NavigationStack { SettingsView(account: account, core: app.core) }
            } else {
                ContentUnavailableView("Signed out", systemImage: "person.crop.circle")
            }
        }
        .frame(width: 460, height: 460)
        .tint(Color(HearthColours(primary: app.account?.primary ?? "").accent))
    }
}
#endif
