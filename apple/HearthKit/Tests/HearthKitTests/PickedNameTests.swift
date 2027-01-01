// The names photos and videos from the library are uploaded under.

import ShareKit
import Testing
@testable import HearthKit

struct PickedNameTests {
    @Test func theLibrarysNameWithTheFilesOwnExtension() {
        #expect(PickedName.name(suggested: "IMG_0412", extensions: ["mov", "qt"]) == "IMG_0412.mov")
        #expect(PickedName.name(suggested: "IMG_0413", extensions: ["heic"]) == "IMG_0413.heic")
        #expect(PickedName.name(suggested: "Holiday.MOV", extensions: ["mov", "qt"]) == "Holiday.MOV", "its own extension kept")
        #expect(PickedName.name(suggested: "a/b", extensions: ["jpeg", "jpg"]) == "a-b.jpeg")
    }

    @Test func noNameFromTheLibraryIsNone() {
        #expect(PickedName.name(suggested: nil, extensions: ["mp4"]) == nil)
        #expect(PickedName.name(suggested: "  ", extensions: ["mp4"]) == nil)
    }
}
