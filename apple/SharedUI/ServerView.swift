// The first screen of an app with no server yet (Maintainer, 2026-11-30: "No
// address in Hearth, empty. Let me and they input."): the Server field,
// empty, and Continue. The address is checked to be a Hearth before it is
// kept; the app then starts over it and shows sign-in, where the field
// offers it again (the last one used) and another can be typed.

import HearthKit
import SwiftUI

struct ServerView: View {
    /// The app's name, the screen's title ("Hearth", "Hearth Talk").
    let title: String
    /// Hearth Talk: "Continue with Hearth" (its answer brings the server).
    let handoff: HandoffOffer?
    /// Starts the app again over the server kept.
    let done: @MainActor () -> Void
    @State private var field = ServerField()
    @FocusState private var focused: Bool
    @Environment(\.colours) private var colours

    var body: some View {
        NavigationStack {
            Form {
                Section { AppMark(title: title) }
                if let handoff {
                    Section {
                        Button("Continue with Hearth", action: handoff.ask)
                            .bold()
                            .accessibilityIdentifier("signin.handoff")
                    }
                }
                Section {
                    field.textField
                        .focused($focused)
                        .submitLabel(.continue)
                        .onSubmit { Task { await keep() } }
                    if let problem = field.problem {
                        Text(problem)
                            .foregroundStyle(Color(colours.danger))
                            .accessibilityIdentifier("signin.server.error")
                    }
                } header: {
                    Text("Server")
                }
                Section {
                    ProminentRow(id: "signin.server.continue", action: { Task { await keep() } }) { Text("Continue") }
                        .disabled(field.text.trimmingCharacters(in: .whitespaces).isEmpty || field.checking)
                }
            }
            .formStyle(.grouped)
            .disabled(field.checking)
            .navigationTitle(title)
            #if os(iOS)
            .toolbarVisibility(.hidden, for: .navigationBar)
            #endif
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .onAppear { focused = true }
    }

    private func keep() async {
        if await field.keep(current: nil) { done() }
    }
}

/// The Server field's state, shared by the first screen and sign-in: the
/// text, the check's answer, and keeping what was checked.
@MainActor
@Observable
final class ServerField {
    var text: String
    private(set) var problem: String?
    private(set) var checking = false

    init(text: String = "") {
        self.text = text
    }

    /// The text field itself, as both screens show it.
    var textField: some View {
        TextField("Server", text: Binding(get: { self.text }, set: { self.text = $0; self.problem = nil }),
                  prompt: Text("hearth.example.org"))
            .textContentType(.URL)
            .autocorrectionDisabled()
            #if os(iOS)
            .keyboardType(.URL)
            .textInputAutocapitalization(.never)
            #endif
            .accessibilityIdentifier("signin.server")
    }

    /// Checks the typed address and keeps it when it is a Hearth other than
    /// `current`; true when the app should start again over it.
    func keep(current: String?) async -> Bool {
        guard let origin = ServerAddress.origin(text) else {
            problem = "Not a web address"
            return false
        }
        text = ServerAddress.shown(origin)
        guard origin != current else { return false }
        checking = true
        let answer = await ServerCheck.check(origin)
        checking = false
        if let words = ServerCheck.words(answer) {
            problem = words
            return false
        }
        do {
            try LaunchSettings.choose(server: origin)
            return true
        } catch {
            problem = CoreErrors.message(error)
            return false
        }
    }
}
