// The in-app updater's model: with an updater in memory (what each answer
// leads to), and with the real core against the stand-in's signed
// releases (a refused offer is no update; an offer gives an install link).

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

/// An updater in memory: the offer and the link set per test.
final class FakeUpdater: UpdaterProtocol, @unchecked Sendable {
    // Test-only: set from the main actor before a call.
    var offered: Update?
    var link: Result<String, CoreError> = .success("itms-services://?action=download-manifest&url=x")
    func check() async -> Update? { offered }
    func download(dir: String) async throws -> String { throw CoreError.Internal(message: "not on iOS") }
    func installLink() async throws -> String { try link.get() }
}

@MainActor
struct UpdateModelTests {
    let update = Update(version: "1.4.0", build: 12, size: 1)

    @Test func anOfferIsShownAndItsLinkOpened() async {
        let fake = FakeUpdater()
        fake.offered = update
        var opened: [URL] = []
        let model = UpdateModel(updater: fake) { opened.append($0); return true }
        await model.check()
        #expect(model.state == .available(update))
        await model.install()
        #expect(opened.map(\.scheme) == ["itms-services"])
        #expect(model.state == .available(update))
    }

    @Test func noOfferIsNothing() async {
        let model = UpdateModel(updater: FakeUpdater()) { _ in true }
        await model.check()
        #expect(model.state == .none)
    }

    @Test func aLinkThatCannotBeMadeOrOpenedFails() async {
        let fake = FakeUpdater()
        fake.offered = update
        fake.link = .failure(.Offline)
        let model = UpdateModel(updater: fake) { _ in true }
        await model.check()
        await model.install()
        #expect(model.state == .failed(update))
        fake.link = .success("itms-services://?action=download-manifest&url=x")
        let refusing = UpdateModel(updater: fake) { _ in false }
        await refusing.check()
        await refusing.install()
        #expect(refusing.state == .failed(update))
    }
}

/// The stand-in's controls: what its releases offer, and its test key.
private func standinControl(_ method: String, _ path: String, body: String = "") async throws -> Data {
    var req = URLRequest(url: URL(string: standin! + path)!)
    req.httpMethod = method
    if !body.isEmpty { req.httpBody = Data(body.utf8) }
    return try await URLSession.shared.data(for: req).0
}

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"), .serialized)
struct UpdateStandinTests {
    /// An updater of a signed-in iOS core (build 1) trusting the stand-in's key.
    func updater() async throws -> Updater {
        let (core, _) = try makeCore(MemorySecrets())
        _ = try await core.signIn(login: "demo", password: "demo")
        let key = try JSONSerialization.jsonObject(with: try await standinControl("GET", "/standin/release-key")) as? [String: Any]
        return try Updater(core: core, releaseKey: try #require(key?["key"] as? String), packageName: "com.danvics.hearth")
    }

    @Test func aSignedNewerBuildGivesAnInstallLink() async throws {
        _ = try await standinControl("POST", "/standin/release", body: #"{"case":"good","build":10}"#)
        var opened: [URL] = []
        let model = UpdateModel(updater: try await updater()) { opened.append($0); return true }
        await model.check()
        #expect(model.state == .available(Update(version: "9.9.9", build: 10, size: 18)))
        await model.install()
        #expect(opened.first?.scheme == "itms-services")
        _ = try await standinControl("POST", "/standin/release", body: #"{"case":"none"}"#)
    }

    @Test func refusedOffersAreNoUpdate() async throws {
        for (offer, build) in [("bad-signature", 10), ("tampered", 10), ("wrong-platform", 10), ("good", 1)] {
            _ = try await standinControl("POST", "/standin/release", body: #"{"case":"\#(offer)","build":\#(build)}"#)
            let model = UpdateModel(updater: try await updater()) { _ in true }
            await model.check()
            #expect(model.state == .none, "\(offer) \(build)")
        }
        _ = try await standinControl("POST", "/standin/release", body: #"{"case":"none"}"#)
    }
}
