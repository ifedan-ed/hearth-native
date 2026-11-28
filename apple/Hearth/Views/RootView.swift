// Signed out or signed in; the account's accent over everything.

import HearthCore
import HearthKit
import SwiftUI

struct RootView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.openURL) private var openURL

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
        // Universal links (https on Hearth's host) and the app's scheme
        // both arrive here (SwiftUI hands universal links to onOpenURL).
        .onOpenURL { app.open($0) }
        .onChange(of: app.route) { webScreenRoute() }
        .sheet(item: publicLink) { link in
            NavigationStack {
                WebPage(url: link.url)
                    .ignoresSafeArea(edges: .bottom)
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) {
                            Button("Done") { app.routeOpened() }
                                .accessibilityIdentifier("link.done")
                        }
                    }
            }
            #if os(macOS)
            .frame(minWidth: 640, minHeight: 480)
            #endif
        }
        .onAppear { app.budgets.step("root") }
        .task { await app.run() }
    }
}

extension RootView {
    /// A screen not native yet: in the system browser until the core's web
    /// ticket opens it signed in, in the app (the seam is this function).
    private func webScreenRoute() {
        guard case .webScreen(let path) = app.route else { return }
        if let url = app.links.webAddress(path) { openURL(url) }
        app.routeOpened()
    }

    /// A public link to show; closing the sheet ends the route.
    private var publicLink: Binding<PublicLink?> {
        Binding(
            get: { if case .publicLink(let url) = app.route { PublicLink(url: url) } else { nil } },
            set: { if $0 == nil { app.routeOpened() } })
    }
}

/// A public link's page, as a sheet's item.
struct PublicLink: Identifiable {
    let url: URL
    var id: URL { url }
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
