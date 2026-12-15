// The Contacts and Calendar setup's model over a core in memory, and the
// stand-in's configuration profile read as a device reads it.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

/// Records the addresses it was asked to open; fails when told to.
@MainActor
final class RecordingOpener: ProfileOpener {
    var opened: [URL] = []
    var failure: (any Error)?
    func open(_ url: URL) async throws {
        if let failure { throw failure }
        opened.append(url)
    }
}

struct OpenFailed: Error {}

/// Opens as iOS does when Safari takes the address: the app goes to the
/// background and comes back while the open is still answering (the
/// screen's checks run then), and the open itself returns normally.
@MainActor
final class BackgroundingOpener: ProfileOpener {
    var whileOpen: (@MainActor () async -> Void)?
    var opened: [URL] = []
    func open(_ url: URL) async throws {
        await whileOpen?()
        opened.append(url)
    }
}

@MainActor
struct ContactsSetupTests {
    let core = FakeCore()
    let store = MemoryStore()

    func model(_ userId: Int64 = 1) -> ContactsSetupModel {
        ContactsSetupModel(core: core, store: store, userId: userId)
    }

    @Test func theOfferIsShownOncePerAccount() {
        let setup = model()
        #expect(setup.offerDue && setup.state == .notAdded)
        setup.offerSeen()
        #expect(!model().offerDue, "a new start offers it again")
        #expect(model(2).offerDue, "another account is offered it")
    }

    @Test func addKeepsThePasswordIdAndOpensTheProfile() async {
        let setup = model()
        let opener = RecordingOpener()
        await setup.add(deviceName: "Ada's iPhone", opener: opener)
        #expect(opener.opened == [URL(string: "https://hearth.test/api/v1/native/dav-profile/pt-41")!])
        #expect(core.calls == ["dav profile Ada's iPhone 41"])
        #expect(setup.state == .downloaded && !setup.offerDue)
        #expect(store.values["contacts-setup.1.password-id"] == "41")
        // A new start draws the kept state before asking Hearth.
        #expect(model().state == .downloaded)
    }

    @Test func theOwnMailboxIsChosenAndTheChoiceIsKept() async {
        core.davMailboxes = [ProfileMailboxInfo(id: 7, address: "ada@example.org", chosen: true),
                             ProfileMailboxInfo(id: 9, address: "office@example.org", chosen: false)]
        let setup = model()
        await setup.loadMailboxes()
        #expect(setup.mailboxes.count == 2 && setup.chosenMailboxes == [7])
        setup.choose(9, true)
        await setup.add(deviceName: "iPhone", opener: RecordingOpener())
        #expect(core.calls == ["dav profile iPhone 41 mail 7,9"])
        // Kept on this device for the next start, and only ids still offered.
        core.davMailboxes.removeLast()
        let again = model()
        await again.loadMailboxes()
        #expect(again.chosenMailboxes == [7])
    }

    @Test func aNewChoiceReplacesTheInstalledProfileOnceInstalled() async {
        let setup = model()
        await setup.add(deviceName: "iPhone", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        #expect(setup.state == .added)
        // Added again with another choice: the installed profile's password
        // stays while the new one waits to be installed...
        await setup.add(deviceName: "iPhone", opener: RecordingOpener())
        #expect(setup.state == .downloaded && core.davStates[41] == .used)
        // ...and goes once the new one is in use.
        core.davStates[42] = .used
        await setup.refresh()
        #expect(setup.state == .added && core.davStates[41] == .gone)
        #expect(store.values["contacts-setup.1.kept-ids"] == nil)
    }

    @Test func aFailedReplacementKeepsTheInstalledProfile() async {
        let setup = model()
        await setup.add(deviceName: "iPhone", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        let opener = RecordingOpener()
        opener.failure = OpenFailed()
        await setup.add(deviceName: "iPhone", opener: opener)
        #expect(core.davStates[41] == .used && core.davStates[42] == .gone)
        #expect(store.values["contacts-setup.1.password-id"] == "41")
    }

    @Test func addedOnlyOnceTheDevicesAccountsUsedThePassword() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        await setup.refresh()
        #expect(setup.state == .downloaded, "opened is not installed")
        core.davStates[41] = .used
        await setup.refresh()
        #expect(setup.state == .added && model().state == .added)
    }

    @Test func watchingEndsWhenAdded() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        var checks = 0
        await setup.watchInstall(every: .zero) { _ in
            checks += 1
            if checks == 3 { core.davStates[41] = .used }
        }
        #expect(setup.state == .added && checks == 3)
    }

    @Test func removeRevokesAndForgets() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        await setup.remove()
        #expect(core.calls.last == "dav revoke 41")
        #expect(setup.state == .removed && store.values["contacts-setup.1.password-id"] == nil)
        setup.stepsClosed()
        #expect(setup.state == .notAdded && model().state == .notAdded)
    }

    @Test func aCheckAnsweredDuringRemoveKeepsTheRemoveSteps() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        core.whileCheckingState = { await setup.remove() }
        await setup.refresh()
        #expect(setup.state == .removed, "the check's gone answer replaced the steps")
    }

    @Test func revokedOnTheWebReadsAsNotAdded() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        core.davStates[41] = .gone
        await setup.refresh()
        #expect(setup.state == .notAdded && store.values["contacts-setup.1.password-id"] == nil)
    }

    /// While the download waits to be installed, Add makes no new
    /// password; once its address has run out, a new download keeps the
    /// earlier password (it may be the installed one) until the new one
    /// signs in.
    @Test func addingAgainKeepsTheEarlierPasswordUntilTheNewOneSignsIn() async {
        let setup = model()
        let opener = RecordingOpener()
        let start = Date()
        await setup.add(deviceName: "iPad", opener: opener, now: start)
        await setup.add(deviceName: "iPad", opener: opener, now: start.addingTimeInterval(60))
        #expect(core.calls == ["dav profile iPad 41"], "a second Add while the download waits")
        await setup.add(deviceName: "iPad", opener: opener, now: start.addingTimeInterval(601))
        #expect(core.calls == ["dav profile iPad 41", "dav profile iPad 42"], "nothing revoked")
        #expect(store.values["contacts-setup.1.password-id"] == "42" && opener.opened.count == 2)
        core.davStates[42] = .used
        await setup.refresh()
        #expect(setup.state == .added && core.calls.last == "dav revoke 41")
    }

    /// Maintainer's loop (2026-12-07): the installed profile signed in, a new
    /// profile made, Hearth Mail refused its password so it never signed
    /// in, and Add was tapped five times. Now: one new password, and the
    /// installed profile's never revoked.
    @Test func repeatedAddsNeverRevokeTheInstalledPassword() async {
        let setup = model()
        await setup.add(deviceName: "iPhone", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        #expect(setup.state == .added)
        let start = Date()
        for i in 0..<6 {
            await setup.add(deviceName: "iPhone", opener: RecordingOpener(), now: start.addingTimeInterval(Double(i * 30)))
            await setup.refresh()
        }
        #expect(setup.state == .downloaded)
        #expect(core.calls.filter { $0.hasPrefix("dav profile") }.count == 2, "\(core.calls)")
        #expect(!core.calls.contains { $0.hasPrefix("dav revoke") }, "\(core.calls)")
        #expect(core.davStates[41] == .used)
        // Removing the setup revokes both.
        await setup.remove()
        #expect(core.davStates[41] == .gone && core.davStates[42] == .gone)
    }

    /// A build before this kept the replaced password as "previous-id":
    /// it is kept, and revoked once the newer one signs in.
    @Test func anEarlierBuildsReplacedPasswordIsKept() async {
        store.values["contacts-setup.1.password-id"] = "42"
        store.values["contacts-setup.1.previous-id"] = "41"
        core.davStates[41] = .used
        core.davStates[42] = .used
        let setup = model()
        await setup.refresh()
        #expect(setup.state == .added && core.davStates[41] == .gone)
        #expect(store.values["contacts-setup.1.previous-id"] == nil)
    }

    /// Nothing revokes the link's password before Safari has fetched it:
    /// not the checks that run when the app goes to the background and
    /// comes back during the open, not a second Add tapped meanwhile, not
    /// the install watch. Maintainer's build 10 showed Safari a dead link.
    @Test func nothingRevokesTheLinkWhileSafariOpensIt() async {
        let setup = model()
        let opener = BackgroundingOpener()
        opener.whileOpen = {
            await setup.refresh()
            await setup.add(deviceName: "iPhone", opener: RecordingOpener())
            await setup.remove()
        }
        await setup.add(deviceName: "iPhone", opener: opener)
        #expect(opener.opened.count == 1)
        #expect(!core.calls.contains { $0.hasPrefix("dav revoke") }, "\(core.calls)")
        #expect(core.calls == ["dav profile iPhone 41"], "one profile, made once")
        #expect(setup.state == .downloaded && core.davStates[41] == .unused)
        #expect(store.values["contacts-setup.1.password-id"] == "41")
        // Back in front: the checks keep it, unused, until the accounts use it.
        await setup.refresh()
        var checks = 0
        await setup.watchInstall(every: .zero) { _ in
            checks += 1
            if checks == 3 { core.davStates[41] = .used }
        }
        #expect(setup.state == .added && !core.calls.contains { $0.hasPrefix("dav revoke") })
    }

    @Test func aProfileThatCouldNotOpenIsRevoked() async {
        let setup = model()
        let opener = RecordingOpener()
        opener.failure = OpenFailed()
        await setup.add(deviceName: "Mac", opener: opener)
        guard case .failed = setup.state else {
            Issue.record("not failed: \(setup.state)")
            return
        }
        #expect(core.calls == ["dav profile Mac 41", "dav revoke 41"])
        #expect(store.values["contacts-setup.1.password-id"] == nil)
    }

    @Test func offlineKeepsTheKeptState() async {
        let setup = model()
        await setup.add(deviceName: "iPad", opener: RecordingOpener())
        core.davStates[41] = .used
        await setup.refresh()
        core.davAnswer = .failure(.Offline)
        await setup.refresh()
        #expect(setup.state == .added)
    }

    @Test func aWipedDeviceForgetsTheSetup() async {
        core.kept = account(7)
        let events = CoreEvents()
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: store)
        let run = Task { await app.run() }
        defer { run.cancel() }
        await app.contactsSetup?.add(deviceName: "iPad", opener: RecordingOpener())
        #expect(store.values["contacts-setup.7.password-id"] == "41")
        events.wiped()
        try? await until { app.phase == .signedOut }
        #expect(app.phase == .signedOut && store.values.isEmpty)
    }

    @Test func theAppModelMakesOnePerSignedInAccount() async {
        core.kept = account(7)
        let app = AppModel(core: core, events: CoreEvents().stream, budgets: budgets(), links: links, store: store)
        #expect(app.contactsSetup?.offerDue == true)
        app.contactsSetup?.offerSeen()
        #expect(store.values["contacts-setup.7.offered"] == "1")
        await app.signOut()
        #expect(app.contactsSetup == nil)
    }
}

/// The stand-in's profile, fetched as Safari fetches it and read as a
/// property list: the payloads and keys a device needs to make the
/// accounts.
@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct ProfileCheckTests {
    @Test func theProfileCarriesACardDAVAndACalDAVAccount() async throws {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        let profile = try await core.davProfile(device: "Test iPhone", mailboxes: [])
        #expect(profile.expiresIn > 0)
        let (data, response) = try await URLSession.shared.data(from: try #require(URL(string: profile.url)))
        let http = try #require(response as? HTTPURLResponse)
        #expect(http.statusCode == 200)
        #expect(http.value(forHTTPHeaderField: "Content-Type") == "application/x-apple-aspen-config")

        let plist = try #require(try PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any])
        #expect(plist["PayloadType"] as? String == "Configuration")
        for key in ["PayloadIdentifier", "PayloadUUID", "PayloadDisplayName"] {
            #expect((plist[key] as? String)?.isEmpty == false, "\(key)")
        }
        #expect(plist["PayloadVersion"] as? Int == 1)
        let content = try #require(plist["PayloadContent"] as? [[String: Any]])
        let types = content.compactMap { $0["PayloadType"] as? String }
        #expect(types.sorted() == ["com.apple.caldav.account", "com.apple.carddav.account"])
        let origin = try #require(URL(string: standin!))
        for payload in content {
            let kind = payload["PayloadType"] as? String == "com.apple.carddav.account" ? "CardDAV" : "CalDAV"
            #expect(payload["\(kind)HostName"] as? String == origin.host())
            #expect(payload["\(kind)Port"] as? Int == origin.port)
            #expect(payload["\(kind)UseSSL"] as? Bool == (origin.scheme == "https"))
            #expect(payload["\(kind)Username"] as? String == "demo")
            #expect((payload["\(kind)Password"] as? String)?.isEmpty == false)
            #expect((payload["\(kind)PrincipalURL"] as? String)?.hasSuffix("/principals/users/demo/") == true)
            for key in ["PayloadIdentifier", "PayloadUUID"] {
                #expect((payload[key] as? String)?.isEmpty == false, "\(kind) \(key)")
            }
        }
        // One use: a second download is refused.
        let (_, again) = try await URLSession.shared.data(from: URL(string: profile.url)!)
        #expect((again as? HTTPURLResponse)?.statusCode == 404)
        #expect(try await core.davAccountState(id: profile.id) == .unused)
        try await core.davAccountRevoke(id: profile.id)
        #expect(try await core.davAccountState(id: profile.id) == .gone)
    }
}
