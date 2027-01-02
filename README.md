# Hearth native apps

The native apps of Hearth, a self-hosted suite for files, mail,
calendars, contacts, notes, chat and office documents: SwiftUI on
iPhone, iPad and Mac, and Jetpack Compose on Android. Every app links one
shared Rust library, hearth-core, which does everything that is not
drawing: signing in, every call to Hearth, the offline database, sync
and transfers, end-to-end encryption, and reading and changing PDFs with
Hearth's own PDF engine.

Self-hosters: full documentation at https://docs.hearthsuite.cloud

<img src="fastlane/play/hearth/en-US/images/phoneScreenshots/2-files.png" alt="Files in the Android app: folders, a file and the New button" width="280">

## Features

- **Hearth** for iPhone, iPad and Android: files with background uploads
  and offline copies, scanning, notes, the Library, PDFs, office documents,
  the Copilot, notifications, and your contacts and calendars in the
  device's own apps. On Android also tasks.
- **Hearth Talk** for iPhone, iPad and Android: encrypted and standard
  chats, voice messages, voice and video calls that ring like the phone's
  own, screen sharing, a shared whiteboard, and meetings by link.
- **Hearth Desktop** for Linux, Windows and the Mac (in testing, not
  released yet): keeps a folder in sync with Hearth.

Changes made without a connection are sent when it returns.

## Building

The apps sign in to any Hearth server by its address. Fetch the
[pinned sources](docs/development.md#pinned-sources) once. The scripts in
`ci/lanes/` then build and test each part, with the tools of the
[container images](docs/development.md#containers) in `ci/images/`:

    ci/lanes/core.sh          # the core: formatting, lints, tests, bindings
    ci/lanes/android.sh       # the Android apps
    ci/lanes/swift.sh         # the Apple apps' logic on Linux
    ci/lanes/desktop-linux.sh # Hearth Desktop for Linux (desktop/linux)

The Apple apps build in Xcode on a Mac, and Hearth Desktop for Windows
(`desktop/windows`) with .NET on Windows. Release builds run through
`fastlane/` on GitHub's runners.

## Documentation

- [Development](docs/development.md): the layout, the core's crates, the
  design tokens, building and testing, the live walk
- [The Android apps](android/README.md) and [the Apple apps](apple/README.md):
  where to get them, how to build and test them
- [Hearth Desktop](docs/plans/desktop.md): its plan, for Linux, Windows and
  the Mac
- [Release builds](docs/release.md)
- [Design notes](docs/design.md) and [decisions](docs/decisions.md)
- [Phone apps](https://docs.hearthsuite.cloud/user/phone-apps.html) in
  the user guide, for people using them

## Licence

GNU Affero General Public License, version 3 or later (LICENSE).
Third-party libraries keep their own licences (NOTICE).
