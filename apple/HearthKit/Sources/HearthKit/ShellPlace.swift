// Where the person is in the app: the tab or the sidebar's row, the folders
// and the note open over it, Settings. Kept above the two frames the app
// is drawn in (a phone's tabs, a wide screen's sidebar), so that a foldable
// iPhone opened or closed, or an iPad window made narrow, goes on at the
// same place in the other frame.

import Foundation

/// The tabs of a phone.
public enum PhoneTab: Hashable, Sendable {
    case home, files
    case app(String)
}

/// The sidebar's selection.
public enum SidebarItem: Hashable, Sendable {
    case home
    case place(Place)
    case folder(String)
    case app(String)
    /// Notes: every note, a notebook's, a section's or a tag's.
    case notes(NotesScope)
    case settings
}

/// What the phone's Notes stack has over its folders.
public enum NotesRoute: Hashable, Sendable {
    /// A folder's list.
    case list(NotesScope)
    /// Every tag.
    case tags
    case note(String, fresh: Bool)
}

/// The place in a phone's tabs, each with its own stack.
public struct PhonePlace: Equatable, Sendable {
    public var tab = PhoneTab.home
    /// Files' place (My files, Recent...) and the folders open in it.
    public var place = Place.myFiles
    public var homePath: [String] = []
    public var filesPath: [String] = []
    public var notesPath: [NotesRoute] = []
    public var settings = false

    public init(tab: PhoneTab = .home) { self.tab = tab }
}

/// The place in the wide frame: the sidebar's row, the folders open over
/// its screen, the note beside Notes' list.
public struct WidePlace: Equatable, Sendable {
    public var selection: SidebarItem? = .home
    public var detailPath: [String] = []
    public var note: String?
    /// The note was just made (the keyboard comes up in it).
    public var fresh = false
    public var settings = false

    public init(selection: SidebarItem? = .home) { self.selection = selection }
}

/// Both frames' places and the way from one to the other.
public struct ShellPlace: Equatable, Sendable {
    public var phone: PhonePlace
    public var wide: WidePlace
    /// The frame drawn.
    public private(set) var isWide: Bool?
    /// What the last turn left and what it made of it: turned back with
    /// nothing done meanwhile, the frame is as it was (the system turns an
    /// app both ways while it takes its pictures in the background).
    private var left: PhoneOrWide?
    private var made: PhoneOrWide?

    private enum PhoneOrWide: Equatable, Sendable {
        case phone(PhonePlace)
        case wide(WidePlace)
    }

    public init(phone: PhonePlace = PhonePlace(), wide: WidePlace = WidePlace()) {
        self.phone = phone
        self.wide = wide
    }

    /// The frame changed: its place becomes the one the other had.
    public mutating func turn(wide now: Bool) {
        guard isWide != now else { return }
        // The first frame drawn: at its own start.
        guard isWide != nil else {
            isWide = now
            return
        }
        isWide = now
        if now {
            let was = PhoneOrWide.phone(phone)
            if made == was, case .wide(let before)? = left { wide = before } else { wide = widened(phone) }
            // The keyboard came up in a new note once; not again here.
            wide.fresh = false
            left = was
            made = .wide(wide)
        } else {
            let was = PhoneOrWide.wide(wide)
            if made == was, case .phone(let before)? = left { phone = before } else { narrow(wide) }
            phone.notesPath = phone.notesPath.map { if case .note(let id, _) = $0 { .note(id, fresh: false) } else { $0 } }
            left = was
            made = .phone(phone)
        }
    }

    private func widened(_ p: PhonePlace) -> WidePlace {
        var w = WidePlace()
        w.settings = p.settings
        switch p.tab {
        case .home:
            w.detailPath = p.homePath
        case .files:
            w.selection = .place(p.place)
            w.detailPath = p.filesPath
        case .app(Navigation.notes):
            var scope = NotesScope.all
            for route in p.notesPath {
                switch route {
                case .list(let s): scope = s
                case .note(let id, _): w.note = id
                case .tags: break
                }
            }
            // Only the note on top is open: a tag's pages may lie over one.
            if case .note? = p.notesPath.last {} else { w.note = nil }
            w.selection = .notes(scope)
        case .app(let id):
            w.selection = .app(id)
        }
        return w
    }

    /// The other tabs keep their own stacks.
    private mutating func narrow(_ w: WidePlace) {
        phone.settings = w.settings
        switch w.selection ?? .home {
        case .home:
            phone.tab = .home
            phone.homePath = w.detailPath
        case .place(let p):
            phone.tab = .files
            phone.place = p
            phone.filesPath = w.detailPath
        case .folder(let path):
            phone.tab = .files
            phone.place = .myFiles
            phone.filesPath = LinkRoute.chain(path) + w.detailPath
        case .notes(let scope):
            phone.tab = .app(Navigation.notes)
            phone.notesPath = [.list(scope)]
            if let note = w.note { phone.notesPath.append(.note(note, fresh: false)) }
        case .app(let id):
            phone.tab = .app(id)
        case .settings:
            phone.settings = true
        }
    }
}
