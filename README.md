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

- Hearth for iPhone, iPad and Android: files with uploads that go on in
  the background, files kept offline, scanning, notes with ink,
  the Copilot, the library and reader, PDF reading, filling and signing,
  the bell's notifications, and your contacts and calendars in the
  phone's own apps; on Android also tasks. Create account on the sign-in screen when the server
  takes sign-ups.
- Hearth Talk for iPhone, iPad and Android: encrypted and standard chats
  with Markdown, threads, pins, stickers, GIFs and link previews; voice
  messages that lock while recording, play in a row and can be
  transcribed on the device, each under its own message; calls shown as the phone's own calls, group
  calls, breakout rooms and the call's whiteboard; meetings by their link;
  a notification per chat for new messages (who wrote and where, never the
  words), cleared once the chat is read on any device.
- Live: while an app is in front it holds one event connection per
  signed-in account. The folder on screen, the notes lists, the bell,
  tasks, the Copilot and an open note read again when Hearth says they
  changed, and on Android the contacts and calendars sync then. After a
  dropped connection, a return to the front or the end of being
  offline, each reads again what it shows.
- Offline: changes made without a connection are queued and sent on
  return. A folder made offline whose name a folder on Hearth took
  meanwhile becomes that folder; where a file took the name, it is
  named "Name (2)" and what was put into it follows.
- Hearth Desktop for Linux, Windows and the Mac (in development): a
  folder kept in sync with Hearth, with a tray icon, recent activity,
  conflicts, pause and resume, chosen folders, bandwidth limits and
  start at login.
- One Rust core under every app: each platform draws with its own
  toolkit, and sign-in, sync, the offline store and encryption are the
  same code on all of them.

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
