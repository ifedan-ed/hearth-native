// Keeping files offline, favourites and the sort over the real core and
// the stand-in: a kept file opens with the network off, a star goes both
// ways between the app and the web, and the sort picked is there when the
// app starts again.

import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
import HearthCore
import Testing
@testable import HearthKit

/// What the web does on the stand-in as demo (another device of the same
/// person): its answer's body.
func web(_ method: String, _ path: String, _ body: String? = nil) async throws -> String {
    var r = URLRequest(url: URL(string: standin! + path)!)
    r.httpMethod = method
    r.setValue("Bearer s-demo", forHTTPHeaderField: "Authorization")
    if let body {
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = Data(body.utf8)
    }
    return String(decoding: try await URLSession.shared.data(for: r).0, as: UTF8.self)
}

/// A folder's rows as the model reads them.
@MainActor
func rows(_ f: FolderModel) -> [FileEntry] { (0..<f.count).compactMap { f.entry(at: $0) } }

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct OfflineFavouritesSortTests {
    /// Signed in as demo with the top folder listed: the core, its folder
    /// on the device, the secrets, and Files.
    private func signedIn() async throws -> (Hearth, URL, MemorySecrets, FilesModel) {
        let secrets = MemorySecrets()
        let (core, dir) = try makeCore(secrets)
        _ = try await core.signIn(login: "demo", password: "demo")
        let files = FilesModel(core: core, budgets: budgets())
        await files.root.refresh()
        files.root.reload()
        return (core, dir, secrets, files)
    }

    /// Made available offline, the file is on the device; the app started
    /// again with no network (Hearth's address unreachable) opens it from
    /// there, current.
    @Test func aKeptFileOpensWithTheNetworkOff() async throws {
        let (_, dir, secrets, files) = try await signedIn()
        let welcome = try #require(rows(files.root).first { $0.name == "Welcome.txt" })
        await files.keepOffline(welcome, true)
        try await until {
            files.root.reload()
            return rows(files.root).first { $0.name == "Welcome.txt" }?.onDevice == .kept
        }

        // The network off, played by an address where nothing answers: the
        // kept session is bound to its server (the core reads it for no
        // other), so the test binds it to that address.
        secrets.set(key: "origin", value: "http://127.0.0.1:9")
        let (offline, _) = try makeCore(secrets, dir: dir, origin: "http://127.0.0.1:9")
        #expect(try offline.restoreKept() != nil)
        let again = FilesModel(core: offline, budgets: budgets())
        let kept = try #require(rows(again.root).first { $0.name == "Welcome.txt" })
        #expect(kept.onDevice == .kept)
        await again.root.refresh()
        #expect(again.root.status == .offline)
        guard case .preview(let url, let stale) = await again.open(kept) else {
            Issue.record("not opened: \(again.notice ?? "")")
            return
        }
        #expect(!stale)
        #expect(try Data(contentsOf: url).count == 1024)
        // Offline lists it.
        let place = again.place(.offline)
        #expect(place.row(at: 0)?.entry.path == "/Welcome.txt")
    }

    /// A star made in the app reaches the web; one made on the web reaches
    /// the app (the folder and Favourites); both taken off again.
    @Test func aStarGoesBothWays() async throws {
        let (_, _, _, files) = try await signedIn()
        let notes = try #require(rows(files.root).first { $0.name == "Notes" })
        await files.setFavourite(notes, true)
        #expect(try await web("GET", "/api/v1/files/favourites").contains("\"/Notes\""))
        _ = try await web("PUT", "/api/v1/files/favourite", #"{"path":"/Reading list.pdf","on":true}"#)
        await files.root.refresh()
        try await until {
            files.root.reload()
            return rows(files.root).first { $0.name == "Reading list.pdf" }?.favourite == true
        }
        let favourites = files.place(.favourites)
        await favourites.refresh()
        let listed = (0..<favourites.count).compactMap { favourites.row(at: $0)?.entry.path }
        #expect(listed.contains("/Notes") && listed.contains("/Reading list.pdf"))

        let starred = try #require(rows(files.root).first { $0.name == "Notes" })
        await files.setFavourite(starred, false)
        // Favourites, open, loses the row at once (the live walk unmarked
        // a file from within Favourites and it stayed listed).
        let left = (0..<favourites.count).compactMap { favourites.row(at: $0)?.entry.path }
        #expect(!left.contains("/Notes") && left.contains("/Reading list.pdf"), "\(left)")
        _ = try await web("PUT", "/api/v1/files/favourite", #"{"path":"/Reading list.pdf","on":false}"#)
        let after = try await web("GET", "/api/v1/files/favourites")
        #expect(!after.contains("\"/Notes\"") && !after.contains("\"/Reading list.pdf\""))
        await files.root.refresh()
        try await until {
            files.root.reload()
            return rows(files.root).first { $0.name == "Reading list.pdf" }?.favourite == false
        }
    }

    /// The sort picked orders the folder and is the one a new start of the
    /// app reads (the core keeps it in the account's store); Recent keeps
    /// its own.
    @Test func theSortStaysAcrossARestart() async throws {
        let (_, dir, secrets, files) = try await signedIn()
        #expect(files.sort(for: .myFiles) == .byName)
        #expect(files.sort(for: .recent).key == .modified && files.sort(for: .recent).descending)
        let bySize = FileSort(key: .size, descending: true, foldersFirst: false)
        files.setSort(bySize, for: .myFiles)
        #expect(rows(files.root).first?.name == "Photos", "the largest first, folders among the files")

        let (again, _) = try makeCore(secrets, dir: dir)
        #expect(try again.restoreKept() != nil)
        let restarted = FilesModel(core: again, budgets: budgets())
        #expect(restarted.sort(for: .myFiles) == bySize)
        #expect(restarted.sort(for: .recent).key == .modified)
        #expect(rows(restarted.root).first?.name == "Photos")
    }
}
