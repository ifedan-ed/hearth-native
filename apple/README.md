# Hearth and Hearth Talk for iPhone, iPad and Mac

Apps for a [Hearth](https://docs.hearthsuite.cloud) server. They ask for
your server's address the first time they open and work with any Hearth
server.

| App | What it does | Runs on |
| --- | --- | --- |
| Hearth | Files with background uploads and offline copies, scanning, notes, the Library, PDFs, office documents, the Copilot, and your contacts and calendars in the device's own apps | iOS 26, iPadOS 26 and macOS 26 or later |
| Hearth Talk | Chats, voice and video calls, and meetings | iOS 26 and iPadOS 26 or later |
| Hearth Desktop | Keeps a folder on the Mac in sync with Hearth (in development, [plan](../docs/plans/desktop.md)) | macOS 26 or later |

The apps are not in the App Store. You can build them yourself, or the
administrator of your server may have a build for you. How to use them
is in the user guide:
[Phone apps](https://docs.hearthsuite.cloud/user/phone-apps.html) and
[Talk](https://docs.hearthsuite.cloud/user/talk.html).

## Building

[docs/apple.md](../docs/apple.md) lists the tools you need and the
pinned sources to fetch once. Then, on a Mac, from the top of the
repository:

    ci/apple/build-core.sh              # the Rust core and its Swift bindings
    ci/apple/use-core.sh                # puts them into apple/HearthKit
    (cd apple && xcodegen generate)     # makes Hearth.xcodeproj
    open apple/Hearth.xcodeproj

Choose the scheme Hearth or Talk and a simulator. To run an app on a
device, use your own Apple team and ids:
[For your own server](../docs/apple.md#for-your-own-server).

## Testing

    ci/lanes/swift.sh                   # the logic, on Linux
    ci/apple/ui-tests.sh iphone ui      # Hearth's screens, on a Mac
    ci/apple/talk-tests.sh iphone       # Hearth Talk's screens, on a Mac

They run against a stand-in server with made-up data, which the scripts
start. The options are in [docs/apple.md](../docs/apple.md#testing).

## Folders

    project.yml                  the Xcode project, written for XcodeGen
    Config/                      server address, groups, test build settings
    Hearth/                      Hearth's screens
    Talk/                        Hearth Talk's screens and calls
    TalkShare/                   Hearth Talk in the share sheet
    TalkBroadcast/               a call's shared screen
    HearthKit/                   the logic below the screens, as a Swift package
    Shared/, SharedUI/           code used by more than one app or extension
    FileProvider/                Hearth in the Files app
    CaptureExtension/            Hearth in the share sheet
    WidgetExtension/             the widgets
    Desktop/, DesktopKit/        Hearth Desktop
    *UITests/                    the tests of the screens

## More

- [Building and testing the Apple apps](../docs/apple.md)
- [Development](../docs/development.md): the whole repository and the core
- [Design notes](../docs/design.md) and [decisions](../docs/decisions.md)
- [Release builds](../docs/release.md)
