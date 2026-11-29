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
            } else if let notice = app.notice {
                Text(notice)
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding()
                    .accessibilityIdentifier("notice")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        app.noticeSeen()
                    }
            }
        }
        // Universal links (https on Hearth's host) and the app's scheme
        // both arrive here (SwiftUI hands universal links to onOpenURL).
        .onOpenURL { app.open($0) }
        .task { if let link = LaunchSettings.testLink { app.open(link) } }
        .sheet(item: webScreen) { screen in
            WebSheet(request: screen.request) { app.webScreenClosed() }
        }
        .sheet(item: publicLink) { link in
            WebSheet(request: URLRequest(url: link.url)) { app.routeOpened() }
        }
        .onAppear { app.budgets.step("root") }
        .task { await app.run() }
    }
}

extension RootView {
    /// A public link to show; closing the sheet ends the route.
    private var publicLink: Binding<PublicLink?> {
        Binding(
            get: { if case .publicLink(let url) = app.route { PublicLink(url: url) } else { nil } },
            set: { if $0 == nil { app.routeOpened() } })
    }
}

extension RootView {
    /// The web screen open; closing the sheet ends it.
    private var webScreen: Binding<WebScreen?> {
        Binding(get: { app.webScreen }, set: { if $0 == nil { app.webScreenClosed() } })
    }
}

extension WebScreen {
    /// The ticket's form, posted to its exchange (which redirects to the
    /// screen, signed in).
    var request: URLRequest {
        var r = URLRequest(url: exchange)
        r.httpMethod = "POST"
        r.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        r.httpBody = form
        return r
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

    @Environment(AppModel.self) private var app
    @State private var offerShown = false

    var body: some View {
        shell
            // Once per account, after sign-in: Contacts and Calendar.
            .task(id: account.userId) {
                guard let setup = app.contactsSetup else { return }
                if LaunchSettings.testSkipsOffers { setup.offerSeen() }
                offerShown = setup.offerDue
            }
            .sheet(isPresented: $offerShown) {
                if let setup = app.contactsSetup { ContactsOfferSheet(setup: setup) }
            }
    }

    @ViewBuilder private var shell: some View {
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
