// Settings: the account, files kept offline (the room they take, Only on
// Wi-Fi, Remove all downloads), connecting this device for sync, Contacts
// and Calendar, signing out.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#endif

struct SettingsView: View {
    let account: Account
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    @State private var sync: SyncConnectModel
    @State private var browser = SystemBrowser()
    @State private var confirmSignOut = false
    @State private var offline: OfflineSettings
    @State private var confirmRemove = false

    /// Failures kept by the app and its extensions (Diagnostics).
    @State private var problems: [Diagnostics.Entry] = []

    init(account: Account, core: any HearthProtocol) {
        self.account = account
        _sync = State(initialValue: SyncConnectModel(core: core))
        _offline = State(initialValue: OfflineSettings(core: core))
    }

    var body: some View {
        Form {
            Section {
                HStack(spacing: 14) {
                    Avatar(name: account.displayName.isEmpty ? account.username : account.displayName, size: 56)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(account.displayName.isEmpty ? account.username : account.displayName).font(.headline)
                        Text("\(account.username) · \(account.instanceName)").font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 4)
                .accessibilityIdentifier("settings.account")
            }
            #if os(iOS)
            Section("Files") {
                // Hearth under Locations in the Files app (the File
                // Provider domain added at sign-in).
                Button {
                    if let url = URL(string: "shareddocuments://") { UIApplication.shared.open(url) }
                } label: {
                    Label { Text("Hearth in the Files app") } icon: { Image("ic_app_files") }
                }
                .accessibilityIdentifier("settings.filesapp")
            }
            #endif
            Section("Offline") {
                LabeledContent("Storage used", value: offline.used.formatted(.byteCount(style: .file)))
                    .accessibilityIdentifier("settings.offline.used")
                Toggle("Only on Wi-Fi", isOn: Binding(get: { offline.wifiOnly }, set: { offline.setWifiOnly($0) }))
                    .accessibilityIdentifier("settings.offline.wifi")
                Button("Remove all downloads", role: .destructive) { confirmRemove = true }
                    .disabled(offline.used == 0)
                    .accessibilityIdentifier("settings.offline.remove")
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
            // What the app and the Files app's Hearth met, to send
            // (Diagnostics). Always there, so a report can be sent when
            // something looks wrong and nothing was kept.
            Section("Problems") {
                ForEach(Array(problems.enumerated()), id: \.offset) { _, entry in
                    Text(entry.line).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                        .accessibilityIdentifier("settings.problems.entry")
                }
                ShareLink("Send report", item: Diagnostics.report())
                    .accessibilityIdentifier("settings.problems.send")
                if !problems.isEmpty {
                    Button("Clear") {
                        Diagnostics.clear()
                        problems = []
                    }
                }
            }
            Section {
                Button("Sign out", role: .destructive) { confirmSignOut = true }
                    .accessibilityIdentifier("settings.signout")
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Settings")
        .confirmationDialog("Remove all downloads?", isPresented: $confirmRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive) { offline.removeAll() }
                .accessibilityIdentifier("settings.offline.remove.confirm")
        }
        .onAppear {
            problems = Diagnostics.entries()
            offline.reload()
        }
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
