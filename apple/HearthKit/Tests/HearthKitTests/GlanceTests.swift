// What the app leaves for its widget: the newest files, each link opening
// the file it names, and nothing after the session.

import Foundation
import HearthCore
import HearthGlance
import Testing
@testable import HearthKit

@MainActor
struct GlanceTests {
    private func listed(_ path: String, dir: Bool = false) -> ListEntry {
        ListEntry(entry: entry(path, dir: dir), owner: "", role: "", shareId: 0, atMs: 0)
    }

    @Test func theNewestFilesAreRead() {
        let core = FakeCore()
        core.lists[.recent] = [listed("/Folder", dir: true)] + (1...6).map { listed("/Docs/\($0).pdf") }
        #expect(Glance.newest(core: core).files.map(\.path) == (1...4).map { "/Docs/\($0).pdf" })
        core.signedOutLists = true
        #expect(Glance.newest(core: core).files.isEmpty)
    }

    @Test(arguments: ["/a.pdf", "/Docs/Q1 & Q2? #3 100%.pdf", "/Café/naïve+plan;v=2.txt"])
    func aFilesLinkOpensThatFile(_ path: String) throws {
        let file = Glance.File(path: path, name: "", folder: "", kind: .other)
        let router = LinkRouter(origin: try #require(URL(string: "https://hearth.example")))
        #expect(router.route(try #require(file.link)) == .file(path))
    }

    @Test func whatIsLeftIsReadBackAndRemoved() throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        #expect(Glance.read(in: folder) == nil)
        try Glance.write(nil, in: folder)
        let glance = Glance(files: [.init(path: "/a.pdf", name: "a.pdf", folder: "Files", kind: .pdf)])
        try Glance.write(glance, in: folder)
        #expect(Glance.read(in: folder) == glance)
        try Glance.write(nil, in: folder)
        #expect(Glance.read(in: folder) == nil)
    }

    @Test func signedOutNothingIsLeft() async {
        let core = FakeCore()
        core.lists[.recent] = [listed("/a.txt")]
        var given: [Glance?] = []
        let follower = GlanceFollower(core: core, settle: .milliseconds(20)) { given.append($0) }
        follower.clear()
        #expect(given == [nil])
        follower.changed()
        for _ in 0..<500 where given.count < 2 { try? await Task.sleep(for: .milliseconds(10)) }
        #expect(given.last??.files.map(\.path) == ["/a.txt"])
        follower.changed()
        follower.clear()
        try? await Task.sleep(for: .milliseconds(200))
        #expect(given.count == 3 && given.last == .some(nil))
    }

    @Test func aFilesMarkIsItsKinds() {
        #expect(FileKindMark(mime: "application/pdf").icon == "ic_file_pdf")
        #expect(FileKindMark(mime: "text/csv") == .sheet)
        #expect(FileKindMark(mime: "text/plain").icon == "ic_file")
        #expect(FileKindMark(mime: "text/plain").colour == nil)
    }
}
