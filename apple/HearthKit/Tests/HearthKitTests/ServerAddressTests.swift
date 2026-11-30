// The sign-in's Server field: what is typed, as the origin the core is made with.

import Foundation
import Testing
@testable import HearthKit

struct ServerAddressTests {
    @Test func typedAddressesBecomeOrigins() {
        #expect(ServerAddress.origin("hearth.example.org") == "https://hearth.example.org")
        #expect(ServerAddress.origin("  Hearth.Example.org/ ") == "https://hearth.example.org")
        #expect(ServerAddress.origin("https://hearth.example.org/files/all?x=1") == "https://hearth.example.org")
        #expect(ServerAddress.origin("http://192.168.1.20:8080") == "http://192.168.1.20:8080")
        #expect(ServerAddress.origin("localhost:3000") == "https://localhost:3000")
    }

    @Test func whatIsNoAddressIsRefused() {
        #expect(ServerAddress.origin("") == nil)
        #expect(ServerAddress.origin("hearth") == nil)
        #expect(ServerAddress.origin("ftp://hearth.example.org") == nil)
        #expect(ServerAddress.origin("my hearth.org") == nil)
    }

    @Test func theFieldShowsTheAddressWithoutHttps() {
        #expect(ServerAddress.shown("https://hearth.example.org") == "hearth.example.org")
        #expect(ServerAddress.shown("http://10.0.0.2:8080") == "http://10.0.0.2:8080")
    }

    @Test func eachServerHasItsOwnFolder() {
        let builtIn = "https://hearth.example.net"
        #expect(ServerAddress.folder(for: builtIn, builtIn: builtIn, base: "Hearth") == "Hearth")
        #expect(ServerAddress.folder(for: "https://hearth.example.org", builtIn: builtIn, base: "Hearth") == "Hearth-hearth.example.org")
        #expect(ServerAddress.folder(for: "http://10.0.0.2:8080", builtIn: builtIn, base: "Hearth") == "Hearth-http---10.0.0.2-8080")
    }
}

struct ServerCheckTests {
    @Test(.enabled(if: standin != nil)) func theStandinIsAHearth() async {
        #expect(await ServerCheck.check(standin!) == .hearth)
    }

    @Test(.enabled(if: standin != nil)) func aPlainWebPageIsNoHearth() async {
        // The stand-in answers any other path with a plain page (the check
        // is given an origin; a path stands in for another web server here).
        #expect(await ServerCheck.check(standin! + "/somewhere") == .notHearth)
    }

    @Test func nothingListeningIsUnreachable() async {
        #expect(await ServerCheck.check("http://127.0.0.1:1") == .unreachable)
    }
}
