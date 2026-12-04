// Settings, Sync (docs/plans/desktop.md, section 3, screen 5): Account
// (each account: the person, the server, the device, the folder; Sign Out,
// Add Account), Folders (selective sync as an outline of checks), Network
// (upload and download limits) and General (start at login,
// notifications), in the Mac's own settings form.

#if os(macOS)
import DesktopKit
import HearthKit
import SwiftUI

struct SyncSettingsPane: View {
    let host: SyncHost
    @State private var page: Page = .account
    @Environment(\.openWindow) private var openWindow

    /// The pane's pages, chosen with the segmented control at its top.
    enum Page: String, CaseIterable, Identifiable {
        case account = "Account"
        case folders = "Folders"
        case network = "Network"
        case general = "General"
        var id: String { rawValue }
    }

    var body: some View {
        VStack(spacing: 0) {
            Picker("Page", selection: $page) {
                ForEach(Page.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            .padding(.top, 14)
            .accessibilityIdentifier("sync.settings.section")
            if let model = host.model, let settings = host.settings {
                switch page {
                case .account: SyncAccountsForm(host: host, model: model) { addAccount() }
                case .folders: SyncFoldersForm(model: model)
                case .network: SyncNetworkForm(settings: settings)
                case .general: SyncGeneralForm(settings: settings)
                }
            } else {
                ProgressView().frame(maxHeight: .infinity)
            }
        }
        .frame(width: 520, height: 460)
        .modifier(SyncTextSize())
        .tint(SyncTint.accent)
    }

    private func addAccount() {
        host.beginSignIn()
        NSApp.activate()
        openWindow(id: SyncScenes.windowID)
    }
}

/// Account: one section per account, Sign Out under each, Add Account.
private struct SyncAccountsForm: View {
    let host: SyncHost
    let model: SyncModel
    let add: () -> Void
    @State private var signingOut: SyncAccount?

    var body: some View {
        Form {
            ForEach(model.accounts, id: \.id) { account in
                Section {
                    LabeledContent("Person", value: account.user)
                    LabeledContent("Server", value: ServerAddress.shown(account.server))
                    if let device = model.statuses.first(where: { $0.account.id == account.id })?.report?.device {
                        LabeledContent("Device", value: device)
                    }
                    LabeledContent("Folder") {
                        Text(SyncPaths.shown(account.folder, home: SyncHost.realHome))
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
            Section {
                HStack {
                    Spacer()
                    Button("Add Account…", action: add)
                        .accessibilityIdentifier("sync.settings.addAccount")
                }
            }
        }
        .formStyle(.grouped)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("sync.settings.account")
        .confirmationDialog("Sign out?", isPresented: Binding(get: { signingOut != nil }, set: { if !$0 { signingOut = nil } }),
                            presenting: signingOut) { account in
            Button("Sign Out", role: .destructive) { Task { await model.signOut(account.id) } }
        } message: { account in
            Text(SyncPaths.shown(account.folder, home: SyncHost.realHome))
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
                                SyncGlyph(name: "sync_folder", size: 16).foregroundStyle(SyncTint.accent)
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
                LabeledContent("Version", value: Device.version)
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
#endif
