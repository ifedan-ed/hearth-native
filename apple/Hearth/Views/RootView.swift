// Signed out or signed in; the account's accent over everything.

import HearthCore
import HearthKit
import SwiftUI

struct RootView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let colours = HearthColours(primary: app.account?.primary ?? "")
        Group {
            switch app.phase {
            case .signedOut: SignInView(model: app.signIn)
            case .signedIn(let account): SignedInView(account: account)
            }
        }
        .tint(Color(colours.accent))
        .environment(\.colours, colours)
        .overlay(alignment: .bottom) {
            if app.updateRequired {
                Label("Update Hearth", systemImage: "arrow.down.app")
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding()
            }
        }
        .onAppear { app.budgets.step("root") }
        .task { await app.run() }
    }
}

/// Phones: tabs. iPad (full width) and Mac: a sidebar.
struct SignedInView: View {
    let account: Account
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    #endif

    var body: some View {
        #if os(iOS)
        if sizeClass == .compact {
            PhoneShell(account: account)
        } else {
            SplitShell(account: account)
        }
        #else
        SplitShell(account: account)
        #endif
    }
}
