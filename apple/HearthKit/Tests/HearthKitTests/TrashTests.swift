// The Trash place's model and Copy over a core in memory: the trash as
// Hearth lists it, an item put back or deleted for good, the trash
// emptied; a copy asked of Hearth; and where a folder picker opens.

import HearthCore
import Testing
@testable import HearthKit

@MainActor
struct TrashTests {
    let core = FakeCore()

    func trashed(_ id: Int64, _ path: String) -> TrashEntry {
        TrashEntry(id: id, name: String(path.split(separator: "/").last ?? ""), originalPath: path, isDir: false, size: 10,
                   deletedMs: 1_796_000_000_000, mime: "text/plain")
    }

    @Test func theTrashIsReadAndAnItemComesBack() async {
        core.trashed = [trashed(2, "/Documents/Plan.txt"), trashed(1, "/Old.txt")]
        let trash = TrashModel(core: core)
        #expect(!trash.known && !trash.isEmpty)
        await trash.refresh()
        #expect(trash.items.map(\.id) == [2, 1] && trash.known)
        #expect(TrashModel.folderName(of: trash.items[0]) == "Documents")
        #expect(TrashModel.folderName(of: trash.items[1]) == "My files")
        await trash.restore(trash.items[0])
        #expect(trash.items.map(\.id) == [1], "the list is read again after the change")
        #expect(core.calls.contains("restore 2"))
    }

    @Test func anItemIsDeletedForGoodAndTheTrashEmptied() async {
        core.trashed = [trashed(3, "/C.txt"), trashed(2, "/B.txt"), trashed(1, "/A.txt")]
        let trash = TrashModel(core: core)
        await trash.refresh()
        await trash.deleteForever(trash.items[1])
        #expect(trash.items.map(\.id) == [3, 1])
        await trash.empty()
        #expect(trash.isEmpty)
        #expect(core.calls.suffix(2) == ["delete forever 2", "empty trash"])
    }

    @Test func withNoNetworkTheListStaysAndTheScreenSaysSo() async {
        core.trashed = [trashed(1, "/A.txt")]
        let trash = TrashModel(core: core)
        await trash.refresh()
        core.trashAnswer = .failure(.Offline)
        await trash.deleteForever(trash.items[0])
        #expect(trash.status == .offline && trash.items.map(\.id) == [1])
    }

    @Test func aCopyIsAskedOfHearthAndAFolderNeverIntoItself() async {
        let files = FilesModel(core: core, budgets: budgets())
        await files.copy(entry("/Documents/Plan.txt"), into: "/Documents")
        await files.copy(entry("/Documents/Plan.txt"), into: "/")
        await files.copy(entry("/Documents", dir: true), into: "/Documents/Letters")
        #expect(core.calls == ["copy /Documents/Plan.txt /Documents", "copy /Documents/Plan.txt /"])
    }

    @Test func aPickerOpensInTheItemsFolder() {
        #expect(FilesModel.ancestors(of: "/") == [])
        #expect(FilesModel.ancestors(of: "/Walk") == ["/Walk"])
        #expect(FilesModel.ancestors(of: "/A/B c/D") == ["/A", "/A/B c", "/A/B c/D"])
    }
}
