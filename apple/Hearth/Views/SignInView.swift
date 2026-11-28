// Sign-in: username or email and password, or a passkey; then a second
// factor when the account has one.

import HearthKit
import SwiftUI

struct SignInView: View {
    @Bindable var model: SignInModel
    @State private var passkeys = PlatformPasskeys()
    @Environment(\.colours) private var colours
    @FocusState private var focus: Field?

    private enum Field { case login, password, code }

    var body: some View {
        NavigationStack {
            Form {
                switch model.stage {
                case .credentials: credentials
                case .secondFactor(let methods): secondFactor(methods)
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
            .background(Color(colours.pageBackground))
            .disabled(model.busy)
            .navigationTitle("Hearth")
            #if os(macOS)
            .frame(maxWidth: 460)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            #endif
        }
    }

    @ViewBuilder private var credentials: some View {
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
            Button("Sign in with a passkey", systemImage: "person.badge.key") {
                Task { await model.passkey(using: passkeys) }
            }
            .accessibilityIdentifier("signin.passkey")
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
        Section {
            Button("Cancel", role: .cancel) { model.cancel() }
                .accessibilityIdentifier("signin.cancel")
        }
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
