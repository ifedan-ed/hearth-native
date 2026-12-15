// Settings: the account, files kept offline (the room they take, Only on
// Wi-Fi, Remove all downloads), the reader's read aloud (iPhone and iPad:
// voice and speed), connecting this device for sync, Contacts
// and Calendar, an update on offer (ad hoc builds), Report a problem,
// signing out.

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
    /// Something really failed (Diagnostics.failed), read on appearing.
    @State private var failed = false
    /// Report a problem's box for the person's words is open.
    @State private var reporting = false
    /// Report a problem's sending.
    @State private var reporter: ProblemReporter

    init(account: Account, core: any HearthProtocol) {
        self.account = account
        _reporter = State(initialValue: ProblemReporter(core: core))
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
                    SettingsRowLabel { Label { Text("Hearth in the Files app") } icon: { Image("ic_app_files") } }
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
            if let copilot = app.copilot {
                Section {
                    NavigationLink {
                        CopilotSettingsView(chat: copilot)
                    } label: {
                        Label { Text("Copilot") } icon: { Image("ic_copilot") }
                    }
                    .accessibilityIdentifier("settings.copilot")
                }
            }
            #if os(iOS)
            ReaderSettingsSection(core: app.core)
            #endif
            if showsSync {
                Section("Sync") { syncRow }
            }
            if let updates = app.updates, let row = UpdateRow(model: updates) {
                Section { row }
            }
            // Which build this is, as the Android app's Settings say it:
            // what a person is asked for first when something is wrong.
            Section {
                LabeledContent("Version", value: "\(Device.version) (\(Device.build))")
                    .accessibilityIdentifier("settings.version")
            }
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
            // Maintainer (2026-12-01): no log on screen; "Report a problem"
            // sends the report (Diagnostics: kinds and codes, never names
            // or contents) to Hearth, and a short line only when something
            // really failed. With no network, the share sheet instead.
            // 2026-12-07: first a box for the person's own words
            // (ReportSheet), sent with the log.
            Section {
                if failed {
                    Text("Something went wrong")
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("settings.problems.failed")
                }
                switch reporter.state {
                case .sent:
                    Label("Sent", systemImage: "checkmark")
                        .accessibilityIdentifier("settings.problems.sent")
                case .offline:
                    ShareLink(item: reporter.lastText ?? Diagnostics.report()) { SettingsRowLabel { Text("Report a problem") } }
                        .accessibilityIdentifier("settings.problems.share")
                default:
                    Button { reporting = true } label: { SettingsRowLabel { Text("Report a problem") } }
                        .disabled(reporter.state == .sending)
                        .accessibilityIdentifier("settings.problems.send")
                }
                if case .failed(let words) = reporter.state {
                    Text(words).foregroundStyle(Color(colours.danger))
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
            failed = Diagnostics.failed
            offline.reload()
        }
        .sheet(isPresented: $reporting) {
            ReportSheet { words in
                Task { await reporter.send(device: Self.deviceKind, text: ProblemReporter.report(words: words, diagnostics: Diagnostics.report())) }
            }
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

    /// Phones have no Sync section: nothing on a phone uses the device's
    /// sync token yet (offline files, the Files app's extension and the
    /// transfers go on the app's session).
    private var showsSync: Bool {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom != .phone
        #else
        true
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
        Button { sync.connect(deviceName: Device.name, browser: browser) } label: { SettingsRowLabel { Text("Connect this device") } }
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

extension SettingsView {
    /// The device's kind for a report (never its name).
    static var deviceKind: String {
        #if os(iOS)
        UIDevice.current.model
        #else
        "Mac"
        #endif
    }
}

/// A Settings row's label for a row that does something (opens the Files
/// app, connects, reports): the text colour and a chevron at its end, as
/// the system's Settings draws its rows; no accent-coloured link text. A
/// label inside the form's own button, not a button style of its own: a
/// custom style in a form let one tap start Connect twice (a second sign-in
/// sheet over the first, EAS e160b203 at the largest text). Rows that
/// remove something keep the destructive role's red.
struct SettingsRowLabel<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        HStack {
            content.foregroundStyle(enabled ? Color.primary : Color.secondary)
            Spacer(minLength: 8)
            Image(systemName: "chevron.forward")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(.tertiary)
                .accessibilityHidden(true)
        }
    }
}

/// Report a problem's box: the person's own words ("What went wrong?"),
/// sent with the app's log (Diagnostics) by Send. Label and control only.
private struct ReportSheet: View {
    let send: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var words = ""

    var body: some View {
        NavigationStack {
            Form {
                TextField("What went wrong?", text: $words, axis: .vertical)
                    .lineLimit(4...10)
                    .accessibilityIdentifier("report.words")
            }
            .navigationTitle("Report a problem")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") {
                        send(words)
                        dismiss()
                    }
                    .accessibilityIdentifier("report.send")
                }
            }
        }
        #if os(iOS)
        .presentationDetents([.medium, .large])
        #endif
    }
}
