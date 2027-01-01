// Settings (docs/plans/desktop.md, section 3, screen 5), as the Mac's
// settings windows are made, a tab for each: General (start at login,
// notifications), Account (each account: the person, the server, the
// device, the folder; Sign Out, Add Account), Folders (selective sync as
// an outline of checks) and Network (upload and download limits).

import DesktopKit
import SwiftUI

struct SyncSettingsView: View {
    let host: SyncHost

    var body: some View {
        if let model = host.model, let settings = host.settings {
            TabView {
                Tab("General", systemImage: "gearshape") {
                    SyncGeneralForm(settings: settings).frame(height: 160)
                }
                Tab("Account", systemImage: "person.crop.circle") {
                    SyncAccountsForm(host: host, model: model).frame(height: 360)
                }
                Tab("Folders", systemImage: "folder") {
                    SyncFoldersForm(model: model).frame(height: 400)
                }
                Tab("Network", systemImage: "network") {
                    SyncNetworkForm(settings: settings).frame(height: 360)
                }
            }
            .frame(width: 480)
        }
    }
}

/// Account: one section per account, Sign Out under each, Add Account.
private struct SyncAccountsForm: View {
    let host: SyncHost
    let model: SyncModel
    @State private var signingOut: SyncAccount?
    @State private var failed: FailedSignOut?

    private struct FailedSignOut {
        let account: SyncAccount
        let why: String
    }

    var body: some View {
        Form {
            ForEach(model.accounts, id: \.id) { account in
                Section {
                    LabeledContent("Person", value: account.user)
                    LabeledContent("Server", value: SyncPaths.server(account.server))
                    if let device = model.statuses.first(where: { $0.account.id == account.id })?.report?.device {
                        LabeledContent("Device", value: device)
                    }
                    LabeledContent("Folder") {
                        Text(SyncPaths.shown(account.folder, home: NSHomeDirectory()))
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    HStack {
                        Button("Show in Finder") { host.openFolder(account) }
                        Spacer()
                        Button("Sign Out…", role: .destructive) { signingOut = account }
                            .accessibilityIdentifier("sync.settings.signOut")
                    }
                }
            }
            if let failure = model.failure {
                Label(failure, systemImage: "exclamationmark.circle").foregroundStyle(.red)
            }
            Section {
                HStack {
                    Spacer()
                    Button("Add Account…", action: { host.showSignIn() })
                        .accessibilityIdentifier("sync.settings.addAccount")
                }
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.settings.account")
        .confirmationDialog("Sign out?", isPresented: Binding(get: { signingOut != nil }, set: { if !$0 { signingOut = nil } }),
                            presenting: signingOut) { account in
            Button("Sign Out", role: .destructive) {
                signOut(account)
            }
        } message: { account in
            Text(SyncPaths.shown(account.folder, home: NSHomeDirectory()))
        }
        .alert("Sign Out Failed", isPresented: Binding(get: { failed != nil }, set: { if !$0 { failed = nil } }),
               presenting: failed) { failed in
            Button("Try Again") { signOut(failed.account) }
            Button("Cancel", role: .cancel) {}
            Button("Remove from This Mac", role: .destructive) { Task { await model.removeAccount(failed.account.id) } }
        } message: { failed in
            Text("""
                \(failed.why)

                The files stay in the folder. The device can still be removed in Hearth's Settings, under Devices.
                """)
        }
    }

    private func signOut(_ account: SyncAccount) {
        Task {
            if let why = await model.signOut(account.id) { failed = FailedSignOut(account: account, why: why) }
        }
    }
}

/// Folders: the first account's folders as an outline of checks.
private struct SyncFoldersForm: View {
    let model: SyncModel
    @State private var folders: SyncFoldersModel?

    var body: some View {
        Form {
            if let folders {
                if let failure = folders.failure {
                    Label(failure, systemImage: "exclamationmark.circle").foregroundStyle(.red)
                }
                Section {
                    OutlineGroup(folders.folders, children: \.children) { folder in
                        Toggle(isOn: Binding(get: { folder.checked },
                                             set: { on in Task { await folders.set(folder.path, synced: on) } })) {
                            Label {
                                Text(folder.choice == nil && !folder.word.isEmpty ? "\(folder.name) (\(folder.word))" : folder.name)
                            } icon: {
                                SyncGlyph(name: "sync_folder", size: 16).foregroundStyle(Color.accentColor)
                            }
                        }
                        .toggleStyle(.checkbox)
                        .disabled(!folder.changeable)
                        .accessibilityIdentifier("sync.folder.\(folder.path)")
                    }
                }
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.settings.folders")
        .task(id: model.primary?.account.id) {
            guard let id = model.primary?.account.id else { return }
            let m = SyncFoldersModel(desktop: model.desktop, account: id)
            folders = m
            await m.load()
        }
    }
}

/// Network: upload and download limits.
private struct SyncNetworkForm: View {
    let settings: SyncSettingsModel

    var body: some View {
        Form {
            Section("Upload") { SyncRateRow(rate: settings.upload, id: "upload") { set(upload: $0) } }
            Section("Download") { SyncRateRow(rate: settings.download, id: "download") { set(download: $0) } }
            if let failure = settings.failure {
                Text(failure).foregroundStyle(.red)
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.settings.network")
    }

    private func set(upload: SyncRate? = nil, download: SyncRate? = nil) {
        Task { await settings.setLimits(upload: upload ?? settings.upload, download: download ?? settings.download) }
    }
}

/// One limit: no limit, or so many KB/s.
private struct SyncRateRow: View {
    let rate: SyncRate
    let id: String
    let set: (SyncRate) -> Void

    var body: some View {
        Picker("Limit", selection: Binding(get: { rate.limited }, set: { set(SyncRate(limited: $0, kib: rate.kib)) })) {
            Text("No limit").tag(false)
            Text("Limit to").tag(true)
        }
        .pickerStyle(.radioGroup)
        .accessibilityIdentifier("sync.settings.\(id).limited")
        LabeledContent("Rate") {
            HStack(spacing: 6) {
                TextField("Rate", value: Binding(get: { rate.kib }, set: { set(SyncRate(limited: rate.limited, kib: $0)) }),
                          format: .number)
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
                    .frame(width: 80)
                    .accessibilityIdentifier("sync.settings.\(id).rate")
                Text("KB/s").foregroundStyle(.secondary)
            }
        }
        .disabled(!rate.limited)
    }
}

/// General: start at login, notifications, the version.
private struct SyncGeneralForm: View {
    let settings: SyncSettingsModel

    var body: some View {
        Form {
            Section {
                Toggle("Start at login", isOn: Binding(get: { settings.startAtLogin },
                                                        set: { on in Task { await settings.setStartAtLogin(on) } }))
                    .accessibilityIdentifier("sync.settings.login")
                Toggle("Notifications", isOn: Binding(get: { settings.notifications },
                                                      set: { on in Task { await settings.setNotifications(on) } }))
                    .accessibilityIdentifier("sync.settings.notifications")
            }
            Section {
                LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "")
            }
            if let failure = settings.failure {
                Text(failure).foregroundStyle(.red)
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.settings.general")
    }
}
