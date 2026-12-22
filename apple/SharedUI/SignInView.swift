// Sign-in: username or email and password, or a passkey; then a second
// factor when the account has one. Shared by Hearth and Hearth Talk (one
// session for both): compiled into each app from apple/SharedUI.

import HearthKit
import SwiftUI

struct SignInView: View {
    @Bindable var model: SignInModel
    /// The server the core was made with (the Server field's first value).
    let origin: URL
    /// The app's name, the screen's title ("Hearth", "Hearth Talk").
    let title: String
    /// This app on the server's own sign-in page.
    let app: WebSignInApp
    /// Hearth Talk with Hearth's app on this device: "Continue with Hearth"
    /// asks Hearth's app for the sign-in (AppHandoff). Nil in Hearth.
    let handoff: HandoffOffer?
    @State private var passkeys = PlatformPasskeys()
    @State private var page = SystemPage()
    @Environment(\.colours) private var colours
    @FocusState private var focus: Field?
    @Environment(\.restart) private var restart
    /// The Server field, offering the server in use (the last one typed).
    @State private var field = ServerField()
    /// What the server in use offers: accounts ("Create account" opens its
    /// web page for it) and signing in on its own page.
    @State private var offers = ServerCheck.Offers.none
    @Environment(\.openURL) private var openURL

    private enum Field { case server, login, password, code }

    /// The server the core was made with (the field's starting value).
    private var current: String? { ServerAddress.origin(origin.absoluteString) }

    /// The passkeys of the servers built into the app are asked for here;
    /// every other server's on its own page.
    private var ways: PasskeyWays {
        PasskeyWays(native: current.map { LaunchSettings.passkeyServers.contains($0) } ?? false, web: offers.web)
    }

    private func passkey() {
        Task { await model.passkey(using: passkeys, ways: ways, app: app, page: page) }
    }

    var body: some View {
        NavigationStack {
            Form {
                // The mark with the first step only: the code steps keep
                // their fields and Continue in view above the keyboard (on
                // iPad the mark pushed Continue under it).
                if case .credentials = model.stage { Section { AppMark(title: title) } }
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
            // The grouped form on its own grouped ground: cells for the
            // fields, as Apple's sign-ins (with the ground hidden the
            // fields floated as bare text on white).
            .formStyle(.grouped)
            .disabled(model.busy)
            .navigationTitle(title)
            #if os(iOS)
            // The mark names the app; a second title in the bar would repeat it.
            .toolbarVisibility(.hidden, for: .navigationBar)
            #endif
            // A readable column on iPad and Mac (a phone is narrower).
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    @ViewBuilder private var credentials: some View {
        if let handoff {
            Section {
                Button("Continue with Hearth", action: handoff.ask)
                    .bold()
                    .accessibilityIdentifier("signin.handoff")
            }
        }
        // The server in use; another Hearth can be typed, checked and
        // kept (the app then starts again over it).
        Section {
            field.textField
                .focused($focus, equals: .server)
                .submitLabel(.next)
                .onSubmit { useServer(); focus = .login }
                .onChange(of: focus) { old, _ in if old == .server { useServer() } }
            if let problem = field.problem {
                Text(problem)
                    .foregroundStyle(Color(colours.danger))
                    .accessibilityIdentifier("signin.server.error")
            }
        } header: {
            Text("Server")
        }
        .onAppear { if field.text.isEmpty { field.text = current.map(ServerAddress.shown) ?? "" } }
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
            ProminentRow(id: "signin.submit", action: submitCredentials) { Text("Sign in") }
                .disabled(!model.canSubmitCredentials)
        }
        Section {
            if ways.offered {
                Button("Sign in with a passkey", systemImage: "person.badge.key", action: passkey)
                    .accessibilityIdentifier("signin.passkey")
            }
            // The organisation's sign-in, on the server's own page.
            if let name = offers.web?.sso {
                Button("Sign in with \(name)", systemImage: "building.2") {
                    Task { await model.webSignIn(app: app, page: page) }
                }
                .accessibilityIdentifier("signin.sso")
            }
            Button("Email me a code", systemImage: "envelope") {
                Task { await model.mailCode() }
            }
            .disabled(!model.canMailCode)
            .accessibilityIdentifier("signin.mail")
            if offers.signup, let current, let url = ServerCheck.createAccount(current) {
                Button("Create account", systemImage: "person.badge.plus") { openURL(url) }
                    .accessibilityIdentifier("signin.signup")
            }
        }
        .task(id: current) {
            guard let current else { offers = .none; return }
            offers = await ServerCheck.offers(current)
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
                Button("Use passkey", systemImage: "person.badge.key", action: passkey)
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
    /// Keeps the Server field's address when it names another Hearth than
    /// the one in use (checked first), and starts the app again over it.
    fileprivate func useServer() {
        let field = field
        Task {
            if await field.keep(current: current) { restart.run() }
        }
    }
}

/// Hearth Talk's sign-in offer when Hearth's app is on this device: what
/// the tap does (open Hearth's app with the handoff's request).
struct HandoffOffer {
    let ask: () -> Void
}
