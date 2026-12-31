import Testing
@testable import HearthKit

/// The place kept when the app goes between a phone's tabs and the wide
/// screen's sidebar (a foldable iPhone, an iPad window made narrow).
@Suite struct ShellPlaceTests {
    private func phone(_ change: (inout PhonePlace) -> Void) -> ShellPlace {
        var s = ShellPlace()
        s.turn(wide: false)
        change(&s.phone)
        return s
    }

    private func wide(_ change: (inout WidePlace) -> Void) -> ShellPlace {
        var s = ShellPlace()
        s.turn(wide: true)
        change(&s.wide)
        return s
    }

    @Test func aFolderStaysOpen() {
        var s = phone { $0.tab = .files; $0.filesPath = ["/Documents", "/Documents/Letters"] }
        s.turn(wide: true)
        #expect(s.wide.selection == .place(.myFiles))
        #expect(s.wide.detailPath == ["/Documents", "/Documents/Letters"])
        // One more folder opened there comes back too.
        s.wide.detailPath.append("/Documents/Letters/2026")
        s.turn(wide: false)
        #expect(s.phone.tab == .files && s.phone.filesPath.last == "/Documents/Letters/2026")
    }

    @Test func aNoteStaysOpenInItsFolder() {
        var s = phone { $0.tab = .app("notes"); $0.notesPath = [.list(.tag("home")), .note("n1", fresh: false)] }
        s.turn(wide: true)
        #expect(s.wide.selection == .notes(.tag("home")) && s.wide.note == "n1")
        s.wide.note = "n2"
        s.turn(wide: false)
        #expect(s.phone.notesPath == [.list(.tag("home")), .note("n2", fresh: false)])
    }

    /// A tag's pages over a note: the pages, not the note under them.
    @Test func onlyTheNoteOnTopIsOpen() {
        var s = phone { $0.tab = .app("notes"); $0.notesPath = [.note("n1", fresh: false), .list(.tag("home"))] }
        s.turn(wide: true)
        #expect(s.wide.selection == .notes(.tag("home")) && s.wide.note == nil)
    }

    @Test func aSidebarFolderHasItsParentsOnThePhone() {
        var s = wide { $0.selection = .folder("/Team/Plans"); $0.detailPath = ["/Team/Plans/May"] }
        s.turn(wide: false)
        #expect(s.phone.filesPath == LinkRoute.chain("/Team/Plans") + ["/Team/Plans/May"])
    }

    /// Both ways with nothing done meanwhile: exactly as before (Settings'
    /// row, a sidebar folder), and the other tabs keep their stacks.
    @Test func thereAndBackIsAsItWas() {
        for item in [SidebarItem.settings, .folder("/Team"), .app("reader"), .notes(.all), .place(.recent)] {
            var s = wide { $0.selection = item }
            let before = s.wide
            s.turn(wide: false)
            s.turn(wide: true)
            #expect(s.wide == before)
        }
        var s = phone { $0.tab = .app("notes"); $0.filesPath = ["/Documents"] }
        let before = s.phone
        s.turn(wide: true)
        s.turn(wide: false)
        #expect(s.phone == before)
    }

    @Test func settingsShowOnBoth() {
        var s = wide { $0.selection = .settings }
        s.turn(wide: false)
        #expect(s.phone.settings)
        var p = phone { $0.settings = true }
        p.turn(wide: true)
        #expect(p.wide.settings && p.wide.selection == .home)
    }
}
