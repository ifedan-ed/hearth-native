// Sign-in: username or email and password, or a passkey; then a second
// factor when the account has one.

import HearthKit
import SwiftUI

struct SignInView: View {
    @Bindable var model: SignInModel
    @State private var passkeys = PlatformPasskeys()
    @Environment(\.colours) private var colours
    @FocusState private var focus: Field?
    @Environment(\.restart) private var restart
    @Environment(AppModel.self) private var app
    /// The Server field's text; nil until it shows the server in use.
    @State private var server: String?
    @State private var serverRefused = false

    private enum Field { case server, login, password, code }

    /// The server the core was made with (the field's starting value).
    private var current: String? { ServerAddress.origin(app.links.origin.absoluteString) }

    /// The field's text, starting from the server in use.
    private var serverText: Binding<String> {
        Binding(get: { server ?? current.map(ServerAddress.shown) ?? "" }, set: { server = $0 })
    }

    var body: some View {
        NavigationStack {
            Form {
                switch model.stage {
                case .credentials: credentials
                case .secondFactor(let methods): secondFactor(methods)
                case .emailCode(let address): mailedCode(address)
                case .otherDevice(let address, let code): otherDevice(address, code)
                }
                if let error = model.error {
                    Section {
                        Text(error)
                            .foregroundStyle(Color(colours.danger))
                            .accessibilityIdentifier("signin.error")
                    }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            .disabled(model.busy)
            .navigationTitle("Hearth")
            // A readable column on iPad and Mac (a phone is narrower).
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(colours.page))
        }
    }

    @ViewBuilder private var credentials: some View {
        // Hearth's own server filled in; any other Hearth can be typed
        // (the App Store app serves everyone who hosts one).
        Section {
            TextField("Server", text: serverText)
                .textContentType(.URL)
                .autocorrectionDisabled()
                #if os(iOS)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                #endif
                .focused($focus, equals: .server)
                .submitLabel(.next)
                .onSubmit { useServer(); focus = .login }
                .onChange(of: focus) { old, _ in if old == .server { useServer() } }
                .accessibilityIdentifier("signin.server")
            if serverRefused {
                Text("Not a web address")
                    .foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("signin.server.error")
            }
        } header: {
            Text("Server")
        }
        Section {
            TextField("Username or email", text: $model.login)
                .textContentType(.username)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .focused($focus, equals: .login)
                .submitLabel(.next)
                .onSubmit { focus = .password }
                .accessibilityIdentifier("signin.login")
            SecureField("Password", text: $model.password)
                .textContentType(.password)
                .focused($focus, equals: .password)
                .submitLabel(.go)
                .onSubmit(submitCredentials)
                .accessibilityIdentifier("signin.password")
        }
        Section {
            Button("Sign in", action: submitCredentials)
                .disabled(!model.canSubmitCredentials)
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("signin.submit")
            // Passkeys belong to the built-in Hearth's domain (the app's
            // associated domain): not offered for a server chosen here.
            if LaunchSettings.chosenServer == nil {
                Button("Sign in with a passkey", systemImage: "person.badge.key") {
                    Task { await model.passkey(using: passkeys) }
                }
                .accessibilityIdentifier("signin.passkey")
            }
            Button("Email me a code", systemImage: "envelope") {
                Task { await model.mailCode() }
            }
            .disabled(!model.canMailCode)
            .accessibilityIdentifier("signin.mail")
        }
    }

    /// The mailed code: typed here, or its link opened from the mail.
    @ViewBuilder private func mailedCode(_ address: String) -> some View {
        Section {
            LabeledContent("Sent to", value: address)
            TextField("Code", text: $model.code)
                .textContentType(.oneTimeCode)
                .autocorrectionDisabled()
                #if os(iOS)
                .keyboardType(.numberPad)
                #endif
                .focused($focus, equals: .code)
                .onSubmit(submitCode)
                .accessibilityIdentifier("signin.code")
            Button("Continue", action: submitCode)
                .disabled(!model.canSubmitCode)
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("signin.continue")
        }
        cancelSection
    }

    /// A mailed link started on another device: its code, and the choice.
    @ViewBuilder private func otherDevice(_ address: String, _ code: String) -> some View {
        Section {
            LabeledContent("Sent to", value: address)
            Text(code)
                .font(.largeTitle.monospacedDigit().weight(.semibold))
                .textSelection(.enabled)
                .frame(maxWidth: .infinity)
                .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
                .accessibilityIdentifier("signin.othercode")
            Button("Sign in here") { Task { await model.signInHere() } }
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("signin.here")
        }
        cancelSection
    }

    private var cancelSection: some View {
        Section {
            Button("Cancel", role: .cancel) { model.cancel() }
                .accessibilityIdentifier("signin.cancel")
        }
    }

    @ViewBuilder private func secondFactor(_ methods: [SignInModel.SecondFactor]) -> some View {
        if methods.count > 1 {
            Section {
                Picker("Method", selection: $model.method) {
                    ForEach(methods, id: \.self) { Text($0.label).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .accessibilityIdentifier("signin.method")
            }
        }
        Section {
            if model.method == .passkey {
                Button("Use passkey", systemImage: "person.badge.key") {
                    Task { await model.passkey(using: passkeys) }
                }
                .accessibilityIdentifier("signin.passkey")
            } else {
                TextField(model.method.label, text: $model.code)
                    .textContentType(.oneTimeCode)
                    .autocorrectionDisabled()
                    #if os(iOS)
                    .keyboardType(model.method == .totp ? .numberPad : .asciiCapable)
                    .textInputAutocapitalization(.never)
                    #endif
                    .focused($focus, equals: .code)
                    .onSubmit(submitCode)
                    .accessibilityIdentifier("signin.code")
                Button("Continue", action: submitCode)
                    .disabled(!model.canSubmitCode)
                    .keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("signin.continue")
            }
        }
        cancelSection
            .onAppear { focus = .code }
    }

    private func submitCredentials() {
        guard model.canSubmitCredentials else { return }
        Task { await model.submitCredentials() }
    }

    private func submitCode() {
        guard model.canSubmitCode else { return }
        Task { await model.submitCode() }
    }
}

extension SignInModel.SecondFactor {
    var label: LocalizedStringKey {
        switch self {
        case .totp: "Authenticator code"
        case .backupCode: "Backup code"
        case .passkey: "Passkey"
        }
    }
}

extension SignInView {
    /// Keeps the Server field's address when it names another server than
    /// the one in use, and starts the app again over it; refuses what is
    /// no web address.
    fileprivate func useServer() {
        guard let origin = ServerAddress.origin(serverText.wrappedValue) else {
            serverRefused = true
            return
        }
        serverRefused = false
        server = ServerAddress.shown(origin)
        guard origin != current else { return }
        do {
            try LaunchSettings.choose(server: origin)
            restart.run()
        } catch {
            serverRefused = true
        }
    }
}
