# Hearth native apps

The native apps of Hearth, a self-hosted cloud for files, mail,
calendars, contacts, notes and office documents: SwiftUI on iPhone, iPad
and Mac, Jetpack Compose on Android, and later WinUI 3 on Windows and
GTK 4 on Linux. Every app links one shared Rust library, hearth-core,
which does everything that is not drawing: signing in, every call to
Hearth, the offline database, sync and transfers, and reading and
changing PDFs with Hearth's own PDF engine.

## Layout

    core/       hearth-core, the Rust library (a Cargo workspace)
    apple/      the Apple app (iPhone, iPad, Mac)
    android/    the Android apps: Hearth (app/), Hearth Talk (talk/) and
                the library both use (shared/: the core, sign-in, theme)
    desktop/    Hearth Desktop, the sync app per OS (linux/: GTK 4 and
                libadwaita; windows/: WinUI 3)
    ci/         the scripts every build machine runs
    fastlane/   the release lanes (fastlane)
    flows/      UI flows shared by the phone apps (Maestro)
    docs/       design notes and decisions

## The core

| Crate | Job |
| --- | --- |
| hearth-core-api | Hearth's HTTP API. Its types and calls are generated at build time from Hearth's OpenAPI document (`core/api/openapi.json`, for the operations listed in `core/api/operations.txt`); unknown members and enum values in answers are read past, so an installed app keeps working with a newer server |
| hearth-core-store | The offline database: one SQLite file per account, WAL mode, forward-only migrations; a cache of what is on the server; folder pages, lists and searches in any of Files' sorts (name, date modified, size, kind; either way; folders first or mixed), each an index range; the person's settings on the device |
| hearth-core-session | Signing in (password, authenticator code, backup code, passkey, a mailed code and its link, a code from the Hearth app that signs Hearth Talk in on the same device), staying signed in, one-time tickets that sign a web screen in, connecting the device for sync with Hearth's device grant, and the app password of the system's contacts and calendars account (or of an Apple configuration profile), checked and revoked |
| hearth-core-transfers | Uploads and downloads that go on when the app is closed: each step committed before the next; one PUT up to 10 MiB, Hearth's chunked upload above; sent by the core itself or handed to the platform's background transfer as complete requests; every write carries the condition the person's view had (If-Match, or no overwrite for a new name), and a file changed on Hearth meanwhile becomes a conflict to settle (keep both, replace, discard) |
| hearth-core-files | Files on the device: folders from the cache, listed again with Hearth's validator (a 304 when unchanged); make, rename, move, delete and favourite, queued while offline and sent in order; favourites, recent, shared with and by one, links, search on the device (names) and on Hearth; sharing with Hearth's roles; opening, keeping files and folders offline and catching up (on Wi-Fi only if chosen), removing every download; the sort kept per device (one for Recent, one for the rest); thumbnails; the cache's change numbers for the system's file browsers |
| hearth-core-dav | Contacts, calendars and tasks over CardDAV and CalDAV for the system's own stores: the client (address books and calendars, changes since a sync token, multiget, writes conditioned on the ETag), vCard and iCalendar read into the fields an address book or calendar holds and written back without losing what they do not hold, and the two-way sync of a collection (the device's changes up, a refused write merged three ways and sent again, Hearth's changes down, kept in one transaction once the platform has stored them) |
| hearth-core-notes | Notes on the device: notebooks, sections and pages cached; the page's document as Hearth stores it (ProseMirror's JSON) and its co-editing state as the web keeps it (Yjs, through yrs), so edits made on the device are Yjs updates that merge with the web's; the flat lines the native editors draw, converted both ways without loss; edits made offline kept and merged when Hearth answers; search on the device; Hearth's ink files (the outlines drawn as the web draws them). `tools/notes/fixtures.sh` makes the compatibility fixtures with the web editor's own libraries and checks the core's states with them |
| hearth-crypt | Hearth's own crypto crate (Talk's and end-to-end folders' formats), kept as an unchanged copy of Hearth's `crypt/core` at the commit in `core/crates/crypt/HEARTH_REV`: refreshed only with `tools/crypt/sync.sh`, checked with `ci/crypt-check.sh` |
| hearth-core-talk | Hearth Talk on the device: the person's keys opened as the web opens them (a passkey's PRF output, or Hearth's sealed copy, or new keys) and kept in the platform's secret store; rooms, members, messages, reactions, read marks, typing and presence kept in the store with messages sealed as Hearth sends them (never their clear text) and room keys sealed under a device key; the chat list and pages opened and folded on reading; sends shown at once through an outbox that survives the app stopping and the network going, each sealed in the room's key generation (a new one made when due); files, photos, voice notes and comics sealed into the chat and opened from it (the web's older WebM voice notes repackaged as CAF for Apple's players, no decoding); Hearth's live event stream into the store; calls' keys sealed into the room and LiveKit's token from Hearth |
| hearth-core-theme | The accent colours of an instance's primary colour, derived as the web derives them |
| hearth-core-updates | Updates of a build installed from Hearth rather than a store: Hearth's manifest of the newest build, taken only when its Ed25519 signature verifies with the key built into the app, it names this platform and app, and its build is higher than the running one; the build's file kept only when its size and SHA-256 are the signed ones |
| hearth-core-pdf | PDFs with Hearth's PDF engine (projects/hearth-pdfcraft at `core/crates/pdf/ENGINE_REV`, the commit Hearth's server and web run): page sizes, each page's text with its glyphs' boxes, selection, search over every page with hits handed out in page order as they are found, comments (highlight, underline, ink, note) and form fields read and added or filled as the server's edits make them, saved as an incremental update. The apps draw the pages with the platform's renderer |
| hearth-core-desktop | The desktop apps' shared code below their drawing: the sync service's control protocol and its client (a Unix socket, a named pipe on Windows), the tray's state and label from a status, the accounts and settings files, the sign-in driver over the service's `connect --events` (cancelled from any thread), a sign-in page's QR code, the Server field's origin and the last server, conflict copies read back and named for Keep This Copy and Keep Both, a stop's one action, the updater (the phones' signed-manifest checks, fetched through the sync service, one setting per build for whether it updates itself), every ask bounded in time (a pipe too), and the hub that puts them together for the Linux app. Not linked into the phone apps |
| hearth-core-desktop-ffi | hearth-core-desktop's UniFFI interface for the Windows (C#, uniffi-bindgen-cs) and Mac (Swift) apps: `Desktop` (accounts, each account's status and tray view, the one icon for all, pause, resume, folder choices, approve, confirm, limits, settings, the last server, start the service, sign out), `SignIn` (the grant's events; the account kept and its service started when allowed; Cancel from any thread at once), `qrCode`, and the conflict, stop and Server field helpers. Both are hearth-core-desktop's hub, as the Linux app uses it. Every call blocks: the apps call it off their UI thread. Swift: HearthDesktop.swift and HearthDesktopTypes.swift, one module |
| hearth-core-ffi | The UniFFI interface the apps call (Swift, Kotlin; C# through uniffi-bindgen-cs) |
| hearth-core-desktop-standin | `hearth-sync-standin`: a stand-in sync service for the desktop apps' tests and screenshots, taking the real service's commands and answering its control protocol, in scenes (`HEARTH_STANDIN_SCENE`: up-to-date, syncing, paused, offline, stopped, mass-change, problems, conflicts; `HEARTH_STANDIN_GRANT`: allow, deny, expire or fail, and a wait) |
| hearth-core-standin | A stand-in server with fixed data for the apps' UI tests and speed budgets (and signed test releases for the updater, with a test key of its own); Talk with real keys and sealed messages (a direct chat with Ben, a group), its live event stream, Ben answering and calling on request (`/standin/talk/ring`, `/standin/talk/typing`, `/standin/talk/big` for 10,000 messages); Notes with live co-editing as Hearth relays it (`/standin/notes/web-edit`, `/standin/notes/many`) |

Calls that reach the network are async. Reads of the offline store are
synchronous and paged, so a screen draws its first rows from the device
before any answer arrives.

Talk's crypto is checked against the web's own: `tools/crypt/build-web.sh`
builds Hearth's WebAssembly crypto, `node tools/crypt/web-vectors.mjs
.work/webcrypt/pkg core/crates/talk/tests/web-vectors.json` writes
messages, wraps and a file sealed by it (made-up people and words), which
the core's tests open (`crates/talk/tests/web.rs`); with
`HN_WRITE_VECTORS=1` the same test writes `core-vectors.json`, sealed by
the core, and `node tools/crypt/web-check.mjs .work/webcrypt/pkg
core/crates/talk/tests/core-vectors.json` opens it with the web's code.
`tools/talk/web-voice.mjs` records a voice message with Chrome's MediaRecorder as the
web does; `crates/talk/tests/voice.rs` repackages it (into `HN_VOICE_OUT` when set:
the Apple workflow's core job), and the Apple workflow plays the result on
an iPhone simulator (`ci/apple/voice-probe.sh`).

The vector files hold made-up keys; `.gitleaks.toml` exempts exactly those
files from the public mirror's secret scan, and `ci/gitleaks-check.sh`
(run by the mirror before its scan) proves a key anywhere else still fails.

## Design tokens

`design/tokens.json` holds the web's neutrals, status colours, corners and
type sizes (from Hearth's `web/src/styles.css`); `design/tokens.py`
generates `Tokens.swift` and `Tokens.kt` from it and checks they are
current (`design/tokens.py check [hearth checkout]`). Accents follow the
instance's colour and come from the core's `palette_of`.

## Building and testing

The compiler is pinned in `core/rust-toolchain.toml` (Rust 1.100.0).
The PDF engine is read from `.engine/pdfcraft` at the commit in
`core/crates/pdf/ENGINE_REV`: `ci/pdf-engine.sh unpack` puts it there
from the engine's checkout next to this one (or `PDF_ENGINE_CHECKOUT`);
GitHub's jobs check out the copy's `pdf-engine/<commit>` tag
(`.github/actions/pdf-engine`).

    ci/pdf-engine.sh unpack
    cd core
    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --manifest-path pdf-parity/Cargo.toml       # PDF edits = the server's, byte for byte
    cargo test --profile budget -p hearth-core-pdf --features corpus --test budgets

The lanes in `ci/lanes/` run the same steps in a pinned container
(`ci/images/`):

    ci/lanes/core.sh          formatting, lints, tests, PDF parity and budgets, bindings, size budget
    ci/lanes/android.sh       the Android app: build, JVM tests, emulator, release
    ci/lanes/swift.sh         HearthKit (the Apple app's logic) on Linux
    ci/lanes/desktop-linux.sh Hearth Desktop for Linux: lints, tests, every screen, budgets

Bindings, from a built library:

    cargo run -p hearth-core-ffi --features bindgen --bin uniffi-bindgen -- \
      generate --library target/debug/libhearth_core.so --language swift --out-dir out

The stand-in server for UI tests:

    cargo run -p hearth-core-standin -- --listen 127.0.0.1:18990

Users `demo` (password `demo`) and `twofa` (password `twofa`, code
`123456`), the mailed code `123456` for `demo@example.org`, web tickets,
a folder `/Big` of 10,000 entries and `/Documents/Film.mp4` (64 MiB) for
the transfer budgets. Files works as on Hearth (listing with a validator,
changes, content with ranges, uploads with their conditions, thumbnails,
favourites, recent, search, sharing, two shares from others).
`POST /standin/network` with `{"up": false}` answers every other call
with bytes that are no HTTP (the apps see Hearth unreachable, as with no
network) until `{"up": true}` or a reset. Contacts,
calendars and tasks over CardDAV and CalDAV at Hearth's addresses
(`/remote.php/dav/`, with ETags, conditions, sync tokens and multiget)
for app passwords it makes for the app session, and its Apple
configuration profile: the contact Ada Lovelace,
the event Planning (2026-12-01 09:00, Europe/London) and the task Buy
stamps in the calendar Personal, and Renew passport in the task list
Tasks. `POST /standin/reset` puts the tree and the DAV data back as they
started.

`cargo test -p hearth-core-standin` runs the core end to end against it;
with `--release` its transfer budgets fail under their floor.

## The Android app

Jetpack Compose and Material 3, Android 10 (API 29) and later. Sign-in
(password, authenticator code, backup code, passkey through Credential
Manager), Home (quick actions, recent files, favourites), Files, Notes
(native), Talk and the reader's Library in the app's own frame, office documents (edited in
Hearth Office), PDFs and books opened full screen, and Settings (account,
Hearth in the Files app, offline files: storage used, only on Wi-Fi,
remove all downloads; connecting the device for sync, signing out). On
phones a floating bar with Home, Files, Notes, Talk and Library, the
round New button (New note among its choices) and the search field; on
tablets a sidebar with the same places, Files' places in a column and the file's details beside the list. Hearth appears in the system's
Files app and pickers as soon as one signs in. docs/design.md has the
look. The session is kept in a file sealed
with an AES-GCM key held by the Android Keystore.

Files:
- Places: My files, Recent, Favourites, Shared (With you, with Add to My
  files; By you; Links) and Offline; chips at the top on phones.
- Folders and lists drawn from the core's offline store, then read again
  from Hearth (a 304 when unchanged); thumbnails; marks for favourites and
  for files kept offline, downloading (a ring with its progress) or on the
  device.
- Sort: name, date modified, size or kind, ascending or descending,
  folders first (on by default) or mixed; kept on the device, Recent with
  its own (newest first). Search and the places follow it.
- Swipes: towards the end, make available offline or remove the
  download; towards the start, add to or remove from favourites.
- Search: the names on the device at once, then Hearth's search.
- Per item: open (Android's viewer for its type through the documents
  provider; PDFs and books as Hearth's web screens), send a copy, sharing
  (links with a role, password and end date; people, groups, teams and
  addresses with Can view or Can edit, may share on, stop sharing),
  favourite, make available offline (a folder with everything in it),
  download to Downloads, rename, move (a folder picker), delete.
- Home: the recent files and the favourites.
- Favourites are Hearth's own: a star made in the app shows on the web
  and the other way round.
- New: a folder, a scan, a photo from the camera, photos and videos (the
  photo picker), files (the document picker).
- Scan: Google's document scanner (edges, crop, filters, several pages),
  saved as one PDF or a picture a page, named "Scan YYYY-MM-DD HH.MM", into
  the folder scans last went to; queued like any upload, so it works
  offline.
- Office documents, PDFs and books open in one Hearth page the app keeps
  ready on Wi-Fi, readied for the documents Files shows.
- Transfers: progress, conflicts (Keep both, Replace, Discard), retry and
  cancel; changes made offline that Hearth refused, to drop.
- In the background (WorkManager): uploads and downloads go on with the
  app closed (a data-sync foreground service for long ones), and a
  catch-up with Hearth (changes made offline, kept folders) whenever a
  network is there and every few hours.
- Hearth in Android's file picker and Files app (a DocumentsProvider):
  browse, search, thumbnails, open (files kept offline also with no
  network), write (saved over Hearth's file only if it is still the
  version it started from, a conflict otherwise), create, rename, move,
  delete.

Notes (native, over hearth-core-notes; the same notes as Hearth's web):
- The list: the folder's name large with how many notes it holds, the
  notes grouped (Pinned, Today, Previous 7 days, Previous 30 days, the
  months, earlier years) in rounded cards of three-line rows (title; time
  and first words; folder). Drawn from the device in the first frame,
  Hearth's answer behind. A swipe to the end pins, to the start deletes; a
  long press opens the note's sheet (Pin, Move to folder, Share, Delete).
- Folders: every note, then each notebook with its sections and their
  counts. Tablets show folders, list and note side by side (the folders
  as a pane of their own on wide screens).
- Search: the device's matches as one types, then Hearth's (every word).
- The editor: the title, then the page's lines edited in place: body,
  Title, Heading, Subheading and Monostyled; bold, italic, underline,
  strikethrough; bulleted, numbered and checklists (round boxes to tick;
  Return goes on with the list, Return on an empty item leaves it,
  Backspace at an item's start makes it body text, indent and outdent);
  quotes; tables edited in place (rows and columns added and removed);
  links; pictures and files (the photo picker, the camera, the document
  scanner, any file); drawings. Each change is sent to Hearth as it is
  made and merges with the web's live editing; others' changes arrive
  while the note is open; edits made offline are kept and merged later.
  The format bar floats over the keyboard: Aa (the format panel),
  checklist, table, attach, draw.
- Drawings: full screen, the stroke under the pen drawn in the display's
  front buffer (graphics-core's GLFrontBufferedRenderer, drawn by the app)
  with motion prediction; saved strokes drawn
  from the core's outlines, as the web draws them. A pen or one finger
  draws, two fingers scroll and zoom, palms are ignored; pen, highlighter
  and the eraser that cuts, the web's colours and widths, undo and redo.
  Saved a moment after drawing stops, merged by stroke with what others
  drew.
- New note and Quick Note by the intent actions com.danvics.hearth.NEW_NOTE
  and com.danvics.hearth.QUICK_NOTE: the launcher's shortcuts (a long
  press on the icon) and shortcuts pinned to the home screen from
  Folders. A new note left empty is dropped.

Contacts and Calendar, with no other app needed:
- Offered once on Home after sign-in, and in Settings, Contacts and
  Calendar (Add, Sync now, Remove). Add asks for the contacts and
  calendar permissions (and OpenTasks' when it is installed), makes an
  app password for this device on Hearth
  and adds a Hearth account to Android (Settings, Passwords and accounts)
  with its sync adapters (contacts, calendars, tasks).
- Hearth's address books and calendars then appear in the system's own
  stores, so Google Contacts, the Samsung or Google calendar and any
  contacts or calendar app show them and edit them. Changes go both ways:
  an edit on the phone is sent at once (Android starts the upload sync),
  Hearth's changes arrive at the next sync (every hour, and on Sync now);
  only what changed is fetched (sync tokens, a ctag check when nothing
  did). An edit that meets a change made on Hearth meanwhile is merged
  field by field; what Android has no field for (groups, custom kinds,
  an event's link, Outlook's zone names) is kept as Hearth had it.
- Repeating events and their changed occurrences, reminders, attendees,
  all-day events and time zones; contact photos, phones, addresses,
  birthdays and notes.
- Remove revokes the app password on Hearth and takes the account, and
  the contacts and calendars it brought, off the phone; so does signing
  out. An app password revoked on the web takes the account off too.
- Tasks: Android has no tasks store of its own. With OpenTasks installed,
  Hearth's task lists sync both ways into its provider (and so into
  OpenTasks and the apps that read it: done, due dates, subtasks,
  priority). Without it, tasks stay on Hearth. jtx Board's own provider
  is not written.
- The app has no Contacts, Calendar or Tasks screens: they are the
  system's apps. Settings, Contacts and Calendar shows the state, the
  last sync, Sync now, Remove, and opens the system's apps.

It needs JDK 21, Gradle 8.14.3, the Android SDK (platform 36, NDK r28c),
Rust with the Android targets and cargo-ndk; the native image
(`ci/images/native.Dockerfile`) has all of them. Gradle builds the core
with cargo-ndk and writes the Kotlin bindings from it, so neither is
committed:

    cd android
    gradle -Phearth.abis=x86_64 assembleDebug testDebugUnitTest

`hearth.abis` names the device ABIs to build the core for (`arm64-v8a`,
`x86_64`, or both, comma-separated). The lane:

    ci/lanes/android.sh build      debug, benchmark and test APKs, lint
    ci/lanes/android.sh test       JVM tests (the bindings against the stand-in)
    ci/lanes/android.sh emulator   UI tests and screenshots on a phone and a
                                   tablet emulator (light, dark, font scale 2.0),
                                   the speed budgets (on an emulator judged above
                                   an empty activity's start, measured in the
                                   same run) and the transfer budgets
                                   (64 MiB down at 40 MB/s, up at 25 MB/s, or
                                   the step fails); needs /dev/kvm
                                   (HN_ONLY=notes: Notes' flow alone, both devices,
                                   all three modes)
    ci/lanes/android.sh release    the release APK (arm64-v8a, R8), unsigned
    ci/lanes/android.sh live       the debug build against a real Hearth with a test
                                   account (HN_LIVE_ORIGIN, HN_LIVE_USER,
                                   HN_LIVE_PASSWORD; HN_LIVE_RELEASE_APK also checks
                                   a signed APK's App Links)
    ci/android-sign.sh KEYSTORE ENVFILE APK
                                   signs it with the release key

Hearth's links open in the app (Android App Links, verified against
Hearth's `/.well-known/assetlinks.json`): `/files/all/<path>` opens that
folder, or the file in its folder; `/s/<token>` shows the share's page;
`/files/library`, `/reader`, `/talk`, `/mail` and `/calendar` links go to
those areas; `/app/signin/...` is the emailed sign-in link. Sign-in,
connect and API pages stay in the browser.

Updates: an APK installed from Hearth checks Hearth for a newer signed
build at start and once a day. Settings then shows Update available with
Update: the core downloads the build and checks its size and SHA-256
against the signed manifest, and Android's own installer asks to confirm
(it installs only over an app signed with the same key). An app installed
from Google Play has no updater. The trusted public key is
`hearthReleaseKey` in `android/app/build.gradle.kts`. Updates come from
the Hearth the app is signed in to; one with no releases offers none.

The server is typed in the Server field (empty at first, checked to be a
Hearth, then kept and offered again), each with its own data folder; the
address in `android/app/build.gradle.kts` is the host the App Links and
passkeys name. Debug and benchmark builds also take a Hearth from
the launch intent's `hearth.origin` extra (the stand-in, for tests),
and the updater a release key from `hearth.releaseKey`; a release build
trusts only the key in `android/app/build.gradle.kts`.

## Hearth Talk for Android

Chats and calls in an app of their own (android/talk, package
com.danvics.hearth.talk), Jetpack Compose and Material 3, Android 10 and
later, over the same core as Hearth and Hearth's own sign-in (the shared
module). With Hearth signed in on the phone, Talk's sign-in offers
Continue as: Hearth asks (Sign in to Hearth Talk, Allow) and hands Talk a
one-time code for a session of its own; Hearth's sign-out ends it.
docs/design.md (Hearth Talk) has the look.

- Chats: the search field with the account's photo, the pinned chats as
  large photos, then every chat with its photo, last message (the group's
  sender, a voice note's length, ticks for one's own), time, unread count
  or muted mark; swipe towards the end for Read, towards the start for Pin
  and Mute. New chat searches Hearth's people.
- A chat: bubbles with ticks (sent, read), day lines, quoted replies,
  photos standing alone with their caption under them, voice notes with
  their waveform, reactions, stickers and comics full screen on a tap
  (a tap closes them); pull a bubble to reply; hold it to react, reply,
  copy, forward or delete. One bar: attach, the field with the camera,
  and the microphone (hold to record a voice note, AAC) that becomes Send.
  The bar rides on the keyboard.
- Attach: the newest photos (chosen in order), Camera, Photo library and
  Files (the system's picker, where Hearth is one of the places).
- Calls: LiveKit, end-to-end encrypted with the call's key from the core,
  in the system's own call handling (a self-managed ConnectionService:
  the full-screen incoming call, headsets, the audio route); the other
  person full screen, one's own camera in the corner, microphone,
  speaker, camera and end.
  Calls ring a closed app from Hearth's call push (the FCM token given to
  Hearth at sign-in; the push read by the core); the app's Firebase set-up
  is still to come.
- Settings: the account, notifications, Hearth (the app, or its page),
  sign out.
- Tablets: the list and the open chat side by side.

Debug and benchmark builds open on sample chats (the design's mockups as
data, design/talk-samples) when launched with the `hearth.talk.samples`
extra; the UI tests and their screenshots use them until the stand-in
serves Talk. `ci/lanes/android.sh` builds and tests both apps
(`HN_ONLY=talk` runs Talk's flows alone).

## The Apple app

One SwiftUI app for iPhone, iPad and Mac (a Mac app, not Catalyst), for
iOS 26 and macOS 26, Swift 6 with strict concurrency.

    apple/project.yml         the Xcode project, for XcodeGen
    apple/Config/             Hearth.xcconfig (Hearth's address, the app's
                              groups, the release key, the updater's
                              switch), CI.xcconfig (ad hoc test builds)
    apple/Hearth/             the app: views, passkeys, the system browser
                              for connecting the device, the transfers'
                              runner, the Files app's domain
    apple/Shared/             compiled into the app and its extensions: the
                              core's settings, the Keychain, the background
                              URLSession
    apple/SharedUI/           compiled into Hearth and Hearth Talk: sign-in
                              and the Server field, passkeys, colours, icons
    apple/FileProvider/       the Files app's provider (iPhone and iPad)
    apple/HearthKit/          the logic below the views (Foundation and
                              Observation only, so it builds on Linux):
                              sign-in, Files (folders, places, search,
                              actions, transfers, sharing), the background
                              steps, the Files app's catalog, the navigation,
                              sync connect, Contacts and Calendar's setup,
                              Notes (lists, search, the open page kept in
                              step with the core, lines, drawings' ids,
                              what Spotlight holds),
                              formatting, colours
    apple/HearthUITests/      the UI flows, screenshots and speed budgets
    apple/Talk/               Hearth Talk (below)
    apple/TalkUITests/        Hearth Talk's flows and screenshots

- Opens on Home: round quick actions (upload photos, upload files, scan,
  new folder), Hearth in the Files app, recent files, favourites.
- iPhone: tabs for Home, Files, Notes, Talk and Library; Settings from
  the account button; New note in Files' New menu. iPad and Mac: a
  sidebar with the same places, Files' places and Settings (on the Mac,
  its Settings window). Mail is the phone's own app (a /mail link opens
  in the browser); the rest of Hearth stays in the browser.
- Notes (native): the list as Apple Notes shows it (the folder's name
  as the large title with its count, notes in rounded cards by Pinned,
  Today, Previous 7 Days, Previous 30 Days, months and years, each with
  its title, time, first words and folder), search on the device as you
  type and then on Hearth, New in the bar beside the account; swipes pin,
  move and delete; the context menu pins, moves, shares and deletes. The
  folders: every note, each notebook and its sections with their counts
  (iPad and Mac: in the sidebar, with the list beside the open note).
- The note editor (TextKit 2): the title, then headings, body, bulleted,
  numbered and checklists (round checkboxes; Return continues a list,
  Return on an empty item leaves it; indent and outdent), quotes, code,
  tables edited in place (add and remove rows and columns), links,
  pictures and files (the photo library, the camera, the document
  scanner, Files), and drawings. The bar above the keyboard: Aa (Title,
  Heading, Subheading, Body, Monostyled; bold, italic, underline,
  strikethrough, highlight; lists, indent, quote), checklist, table,
  attach, drawing. Share, More (Pin, Move to Folder, Find in Note,
  Delete) and Done at the top. Edits merge live with the web's and other
  devices'; offline edits are kept and sent later.
- Drawings: PencilKit on iPhone and iPad (Apple Pencil with pressure, a
  finger draws, two fingers scroll), the pointer on the Mac; pen,
  highlighter, eraser and lasso in Hearth's colours and widths; saved as
  Hearth's ink files (merged by stroke id), shown exactly as the web
  draws them.
- New Note and Quick Note in Siri, Spotlight and the Shortcuts app (App
  Shortcuts, apple/Hearth/App/HearthShortcuts.swift; the intents in
  apple/Hearth/Intents). Notes in Spotlight: each note's title, first
  words and date from the device's store; a result opens the note;
  removed on delete, sign-out and wipe.
- Talk and the Library are Hearth's web pages in the app's own bar (the
  page leaves out its header), kept loaded for the session. Office
  documents, PDFs and books open full screen in one Hearth page the app
  keeps ready on Wi-Fi, readied for the documents Files shows.
- Scan: VisionKit's document camera, saved as one PDF or a picture a
  page, named "Scan YYYY-MM-DD HH.MM", into the folder scans last went to.
- Remote wipe: when Hearth wipes the device, the app deletes the
  account's files, keys and cache and returns to sign-in.
- Report a problem (Settings, iPhone, iPad and Mac): what the app and
  Hearth's place in the Files app met (when, where, the error's kind and
  code; never a file's name or content) sent to the Hearth one is signed
  in to with one tap (its administrators read it under Problem reports
  for 30 days); with no network, the share sheet. A short line shows only
  when something really failed.
- Web pages in the app have no form bar over the keyboard.
- Sign-in: the server (typed on a first screen, empty; checked to be a
  Hearth, kept with its own data folder and offered again, the
  extensions following it),
  username or email and password, then an authenticator code,
  a backup code or a passkey; a passkey alone; or a code mailed to the
  address, typed or opened from the mail's link (a link asked for on
  another device shows its code and signs in here only on request).
- Files: with thumbnails, size and date, and marks for favourites,
  shared, kept offline and downloading (a ring with its progress); drawn
  from the device's cache at once (also offline), then refreshed from
  Hearth; pull to refresh.
- Sort (the toolbar's menu): name, date modified, size or kind,
  ascending or descending, folders first (on by default) or mixed; kept
  on the device, Recent with its own (newest first). Search and the
  places follow it.
- Swipes on every row: towards the end, make available offline or remove
  the download; towards the start, add to or remove from favourites.
- Places: My files, Recent, Favourites, Shared with you (Add to My
  files), Shared by you, Links and Offline: the sidebar on iPad and Mac,
  chips under the bar in the Files tab on phones.
- Search: names on the device as you type, then Hearth's results.
- Each item's menu (beside the row and on a long press or right click):
  open in Quick Look (books in Hearth's reader), share, favourite, make
  available offline, save to Files (Download on the Mac), rename, move,
  delete. Favourites are Hearth's own: a star made in the app shows on
  the web and the other way round.
  New: a folder, or uploads from Photos, the camera (iPhone and iPad) or
  files.
- Sharing: a link with its access (Can view, Can edit, Upload only), a
  password and an end date; people, groups and addresses with Can view or
  Can edit and "May share on"; a copy sent through the share sheet.
- Transfers: progress, conflicts (Keep both, Replace, Discard), retry
  and cancel; changes made offline that Hearth refused. In front the core
  sends transfers itself; in the background a background URLSession
  sends them, also when the app is closed, and a background refresh
  catches up kept files.
- Changes made offline are applied at once and sent when Hearth answers.
- The Files app (iPhone and iPad): Hearth is a location there, read from
  the app's store and kept current; opening, adding, editing, renaming,
  moving and deleting go through the same core (an edit of a file that
  changed on Hearth meanwhile becomes a conflict in the app). Files kept
  offline in the app open there with no network. Hearth's favourite
  folders are under the Files app's Favorites, and a folder added or
  removed there is a favourite on Hearth too. iOS gives third-party
  providers no "keep downloaded", so that stays in the app. The Mac app
  has no Finder integration yet.
- Settings: the account, offline files (storage used, only on Wi-Fi,
  remove all downloads), connecting the device for sync (Hearth's device
  grant, approved in the system browser), Contacts and Calendar, signing
  out.
- Contacts and Calendar: offered once per account after sign-in, and in
  Settings. Add makes an app password for the device and opens an Apple
  configuration profile with a CardDAV and a CalDAV account: on iPhone
  and iPad in Safari (then Settings, Profile Downloaded, Install), on the
  Mac as a file System Settings takes in (General, Device Management).
  Hearth's contacts, calendars and task lists then appear in Contacts,
  Calendar and Reminders. The screen shows Downloaded until the device's
  accounts have signed in with the password, then Added, with buttons
  that open Calendar and Reminders (and Contacts on the Mac). Remove
  revokes the password at once; the profile itself is removed in Settings.
  The app has no contacts, calendar or tasks screens of its own.
- Mail in the same profile, when Hearth offers it (Administration,
  Mailboxes, Mail in phone profiles): a Mail section lists the person's
  Hearth Mail mailboxes, their own on, each a switch. Each one on becomes
  an Exchange account in Mail (push) with an app password of its own.
  Update, once added, downloads a profile with the new choice; installing
  it replaces the old one, whose passwords are revoked once the new
  profile is in use.
- Updates (ad hoc iPhone and iPad builds installed from Hearth): Hearth
  is checked for a newer signed build at start and once a day; Settings
  then shows Update available with Install, which opens Hearth's
  short-lived install link and iOS asks to confirm. The updater is on
  only in builds made with `HEARTH_UPDATER=YES` (the release lane's
  xcodebuild, CI's test builds); `Hearth.xcconfig` has `NO`, so App Store
  and TestFlight builds, which Apple updates, have none, and neither has
  the Mac.
- Links: Hearth's links open in the app (Associated Domains, the host from
  `Hearth.xcconfig`): `/files` and `/files/all/<path>` open that folder,
  `/s/<token>` shows the public link's page in a web view, the mailed
  sign-in link signs in, and screens not native yet (`/mail`, `/talk`,
  `/calendar`, `/reader`, `/files/library`, and those apps in the
  navigation) open in a web view signed in with a one-time web ticket. The
  app's own scheme takes the same paths (`hearth:///files/all/Documents`).

Build on a Mac:

    ci/apple/build-core.sh          the core as HearthCoreFFI.xcframework
    ci/apple/use-core.sh            put it into apple/HearthKit
    cd apple && xcodegen generate   then open Hearth.xcodeproj

`ci/apple/build-core.sh` builds the core for aarch64-apple-ios,
aarch64-apple-ios-sim and the Mac (aarch64 and x86_64 in one library), the
Swift bindings, the XCFramework zipped with its SwiftPM checksum, and the
stand-in server; `--hash` prints the core's hash, by which CI caches it.

On Linux, HearthKit's tests (against the stand-in server):

    ci/lanes/swift.sh

`.github/workflows/apple.yml` runs the Linux lane, the core (cached by its
hash), a quick lane (the app built for iOS and macOS, HearthKit's tests
on macOS) and a full lane: the UI tests on an iPhone and an iPad simulator
and on the Mac, in light and dark and, on the simulators, the largest
text size (with Hearth opened in Apple's own Files app, the extension's
log and crash reports kept), with the speed budgets (cold start to the Files list from the
cache, first rows of a folder of 10,000 entries, a 64 MiB download and
upload through the background session: 40 and 25 MB/s; HearthKit's tests
hold the Files app's 1,000 items in 50 ms and the extension's memory). Its screenshots, from a
Linux machine:

    ci/apple-shots.sh <run id or branch>   into .work/shots/apple/<run>/

The quick, Talk and full iPhone jobs also run on an EAS macOS worker, for
a branch that should not wait for GitHub's macOS runners (the same
scripts, Xcode and simulator; `ci/eas/`):

    ci/eas-run.sh <checkout> quick|talk-iphone|full-iphone
    ci/eas-fetch.sh <build id>             into .work/eas/<build id>/
    ci/eas-log.sh <build id>               the log while it runs

The Android lane runs there too, on EAS Linux workers (EAS Workflows
custom jobs, `ci/eas/android-*.yml` over `ci/eas/android-job.sh`):

    ci/eas-run.sh <checkout> android-quick   build, lint, JVM tests
    ci/eas-run.sh <checkout> android-ui      UI tests, screenshots and speed
                                             budgets on the worker's emulator
                                             (a phone; HN_DEVICE=tablet the
                                             tablet; HN_ONLY, HN_CLASS as the lane)
    ci/eas-fetch.sh --workflow <run id>      into .work/eas/<run id>/out/
    ci/eas-log.sh --workflow <run id>        the log while it runs
    ci/eas-run.sh runs                       recent builds and runs, with status
    ci/eas-run.sh cancel build|workflow <id>

`talk-adhoc` in place of the job makes Hearth Talk's signed ad hoc IPA
with the release lane, from signing material held as secret variables of
the EAS project. Each run uploads the checkout's commit and the PDF
engine straight to EAS and needs an Expo account's settings in
`release/eas.env` (`EAS_OWNER`, `EAS_SLUG`, `EAS_PROJECT_ID`,
`EAS_TOKEN_FILE`, `EAS_CLI`). This is CI only: the apps contain nothing
of Expo.

Test builds alone (Debug, and CI's builds with `apple/Config/CI.xcconfig`)
read the UI tests' settings from the launch
environment: `HEARTH_TEST_ORIGIN` (the stand-in's address),
`HEARTH_TEST_RESET=1` (start signed out), `HEARTH_TEST_STORAGE=1` (the
session in a file, for the Mac's ad hoc test build),
`HEARTH_TEST_NO_OFFER=1` (the offers after sign-in count as answered),
`HEARTH_TEST_OPEN=<path>` (open a folder at start, for its budget),
`HEARTH_TEST_LINK=<url>` (a link handed to the app at start),
`HEARTH_TEST_UPLOAD=1` (New offers a test file, as a picked one),
`HEARTH_TEST_TRANSFERS=background` (every transfer through the
background session), `HEARTH_TEST_TRANSFER_BUDGET=1` (the transfer
budgets at start) and `HEARTH_TEST_RELEASE_KEY=<key>` (the updater trusts
the stand-in's test key). The app keeps the stand-in's address in the App
Group in test builds, so its extensions use it too.

## Hearth Talk (Apple)

Chats and calls in an app of their own (com.danvics.hearth.talk), for
iPhone and iPad, over the same core. One sign-in for both: with Hearth on
the device, Talk offers "Continue with Hearth"; Hearth asks to allow it
and returns a one-time code and its server by Talk's URL scheme, and
Talk exchanges the code for a session of its own (in its own Keychain
group; it never reads Hearth's). Talk's sign-out ends only Talk's
session; Hearth's ends both. Without Hearth, Talk has the same Server
and sign-in screens. The apps share no group: Talk's settings and data
("Talk") stay in its own container.

- Chats: the pinned chats as large round photos, then the others with
  the last message, time, unread count, muted mark and one's own ticks;
  swipes to pin, mute and mark read; Read all; search (the tab bar's
  search); New chat with someone on the Hearth.
- A chat: bubbles in runs, day names, quoted replies, photos, voice notes
  with their waveform, reactions, stickers and GIFs shown full screen on
  a tap (a tap closes them); swipe a bubble to reply; a long press to
  react, reply, copy, forward or delete; one bar for attach, the message,
  the camera and the microphone (held to record) or Send, riding on the
  keyboard.
- Attach: recent photos, Camera, Photo library and Files (Hearth is in
  the system's Files picker).
- Calls: audio and video over LiveKit (2.20.1), end-to-end encrypted with
  the call's key, shown as the phone's own calls (CallKit) with
  mute, speaker, video and switch camera. Calls ring a closed app: the
  VoIP token goes to Hearth after each sign-in (register_push, with the
  build's APNs environment), and each VoIP push, read by the core
  (call_push), is reported to CallKit at once.
- Settings: the account, notifications, Hearth (the app, or its App Store
  page), sign out. The app's badge is Talk's unread count.
- apple/HearthKit/Sources/TalkKit holds its logic (the list, a chat, a
  call, the attach sheet, the app's state), CoreTalk over the core's
  Talk, and the sample chats
  (FakeTalk) that test builds show with HEARTH_TEST_TALK=samples; it is
  tested on Linux with HearthKit.
- `ci/apple/talk-tests.sh iphone|ipad` runs TalkUITests on a simulator
  (the apple workflow's talk job), light and dark, at the largest text
  size, and keeps every screen (artifacts apple-shots-talk-*).

## Hearth Desktop for Linux

`desktop/linux` is Hearth Desktop for Linux: a GTK 4 and libadwaita app
in Rust (app id `com.danvics.hearth.desktop`) around Hearth's sync
service, `hearth-sync`, which runs one process per account and syncs
whether the app is open or not. The app reaches the service only through
hearth-core-desktop (linked as Rust): its control socket and its
commands.

- The window is the panel: the state with its icon, Needs Attention and
  Conflicts when they apply, the transfers in progress with their bars,
  recent activity (open a file, or show it in its folder), and at the
  foot Open Folder, Open Hearth, Pause or Resume, and Settings. With
  several accounts the main menu switches between them.
- Sign in: the Server field (empty at first, the last server offered
  after), the folder (`~/Hearth`, or another through the desktop's folder
  chooser), Continue. Hearth's page opens in the browser; the window shows
  its QR code for a phone that is signed in, the code when Hearth gives
  one, Open Browser Again and Cancel. Denied, expired and failed sign-ins
  come back to the form with the reason.
- Needs Attention: a large removal waiting (its count, a few of its
  items, where, and Allow), a stop with the one action it needs (Confirm
  Folder, Confirm Server, Sign In Again, Try Again), and the items not
  synced with their reasons.
- Conflicts: each conflict copy beside its original, with the device and
  time from its name; Open Both, Show in Folder, Keep This Copy (the
  original goes to the trash) and Keep Both (the copy keeps the device's
  name).
- Settings: Account (Sign Out, Add Account), Folders (selective sync as a
  checked tree), Network (upload and download limits) and General (start
  at login, notifications, the version).
- The tray icon is a StatusNotifierItem (KDE, GNOME with the AppIndicator
  extension, most other panels): its icon follows the state, and its menu
  has the state, Open Hearth Folder, Open Panel, Pause or Resume, Settings
  and Quit. Closing the window leaves the app in the background;
  `hearth-desktop --background` starts it that way (the login entry does).
  One app serves every account: starting it again while it runs opens its
  window, and `--background` then changes nothing.
- Start at login writes or removes
  `~/.config/autostart/com.danvics.hearth.desktop.desktop`.

It draws with GTK's own CPU renderer (cairo; OpenGL and Vulkan are off),
so it stays small while it waits in the background.

The app keeps its state in `~/.config/hearth-desktop` (accounts,
settings, the last server, and each account's service home under
`accounts/<id>`).

The sync service's program is named once. A release build runs the
`hearth-sync` installed in the same folder as `hearth-desktop`. A build
with the `test-seams` feature (development and the tests) runs the
program `HEARTH_SYNC_PROGRAM` names instead, and requires it; the
stand-in, `hearth-sync-standin`, is built from the core:

    cargo build --manifest-path core/Cargo.toml -p hearth-core-desktop-standin
    cd desktop/linux
    HEARTH_SYNC_PROGRAM=$PWD/../../core/target/debug/hearth-sync-standin \
      HEARTH_STANDIN_SCENE=syncing HEARTH_STANDIN_GRANT="allow 3000" \
      cargo run --features test-seams

It needs GTK 4.18 and libadwaita 1.7 (Debian trixie, Ubuntu 25.04,
Fedora 42) with their development files. `ci/lanes/desktop-linux.sh`
runs the formatting, clippy, the data files' checks, the tests, every
screen in light, dark and the largest text against the stand-in's scenes
(the app renders its own window to PNG under Xvfb: `.work/out/shots`),
and the budgets on the optimised build: the panel within 150 ms of
activation, under 60 MB resident with the window closed. GitHub runs the
same lane in the same image (`.github/workflows/desktop-linux.yml`,
artifact `desktop-linux-shots`).

`desktop/linux/data` holds what packaging installs: the .desktop file,
the AppStream metainfo, the app's icon (scalable and symbolic), and the
systemd user unit `hearth-sync@.service` that runs an account's service.
The app's symbolic icons are written by `tools/icons/generate.py` from
design/icons.json (`desktop_linux`) and built into the program.

## Hearth Desktop for Windows

The sync app for Windows in `desktop/windows`: WinUI 3 (Windows App SDK
2.7) in C#, .NET 10, beside Hearth's sync service, which it starts per
account and asks over its named pipe through `core/crates/desktop-ffi`
(`hearth_desktop.dll`).

- A notification-area icon per state (up to date, syncing, paused,
  offline, needs attention, not running, signed out), drawn for light
  and dark taskbars. Left click opens the panel above it; right click
  the menu: Open Hearth folder, Pause/Resume, Settings, Quit.
- The panel: borderless with the acrylic backdrop, closed when it loses
  focus. The state, transfers with progress, recent activity with Open
  and Show in folder, Open folder and Open Hearth.
- Sign in: the server, the folder, Continue; then the browser's page and
  a QR code for a phone, with Open browser again and Cancel.
- Needs attention (a large removal to allow, the stop's action, items not
  synced) and Conflicts (Keep this copy, Keep both, Open both).
- Settings in Windows 11's manner: Account, Folders (selective sync),
  Network limits, General (start at sign-in, notifications).
- Start at sign-in through the package's StartupTask in the MSIX, the
  current user's Run key otherwise; one setting drives both.

Projects: `Bindings` (the generated C#, never committed), `Logic` (the
view models, no WinUI), `Tests` (xunit.v3), `App` (the windows, written
in C# without XAML files). The bindings and the library come from the
core:

    cd core
    cargo build --release -p hearth-core-desktop-ffi -p hearth-core-desktop-standin
    uniffi-bindgen-cs --library target/release/hearth_desktop.dll --out-dir ../.work/cs

uniffi-bindgen-cs is v0.12.0 at commit `fc32e9bb`. Then, in
`desktop/windows`, with `HearthBindingsDir` (the C# files) and
`HearthNativeDir` (the library) set:

    dotnet test --project Tests/Hearth.Desktop.Tests.csproj -p:Platform=x64
    dotnet build App/Hearth.Desktop.csproj -p:Platform=x64 -r win-x64 -p:HearthTestSeams=true
    dotnet build App/Hearth.Desktop.csproj -p:Platform=x64 -r win-x64 -p:HearthPackaged=true -p:HearthSyncExe=<hearth-sync.exe>

Build settings: `HearthTestSeams=true` makes a test build, which reads
`HEARTH_SYNC_PROGRAM` and `HEARTH_TEST_CONFIG` from its environment; a
release runs the `hearth-sync.exe` packaged beside it (`HearthSyncExe`)
and keeps its state in `%LOCALAPPDATA%\Hearth`. `HearthPackaged=true`
makes the unsigned MSIX. `HearthTypeCheck=true` compiles the C# on Linux
without packaging.

`ci/windows/shots.ps1` runs the test build against the stand-in in every
scene and takes every screen in light, dark and the largest text size,
and checks the budgets: the panel shows within 150 ms, the app idles
under 60 MB with its windows closed (Task Manager's Memory column, the
private working set). The `desktop-windows` workflow runs
all of it on GitHub's Windows runners and keeps the screenshots, the
MSIX and the Arm64 library as artifacts.

## Hearth Desktop on the Mac

The Mac build of the Hearth app keeps a folder (~/Hearth by default) in
step with the Hearth, through hearth-sync's service, one per account.
The iPhone and iPad builds carry none of it.

- Menu bar: an icon per state (up to date, syncing, paused, offline,
  needs attention, signed out, not running). Its panel shows the state,
  the files moving with their progress, recent changes (Open, Show in
  Finder), what needs attention, and Open Hearth Folder, Open Hearth,
  Pause or Resume, Settings and Quit.
- Sign in to sync: the server and the folder, then the browser page with
  its QR code and code; Open Browser Again and Cancel while it waits.
- Needs attention: a large removal waits for Allow; a stop names its one
  action (choose the folder again, confirm the server, sign in again, try
  again); items not synced, with their reasons; conflicts, with Keep This
  Copy and Keep Both.
- Settings, Sync: the account (sign out, add one), folders to sync (an
  outline of checks), network limits, start at login and notifications.
- apple/Desktop holds the views (built for macOS only); DesktopKit in
  apple/HearthKit holds their logic, over hearth-core-desktop-ffi
  (library hearth_desktop), which `ci/apple/build-desktop-core.sh`
  builds with the core as a universal static library whose own Rust
  symbols are hidden, so it sits beside the core's in one app.
- The service program is hearth-sync inside the app's bundle
  (Contents/Library/LoginItems is the later home of its launch agent);
  test builds name it with `HEARTH_TEST_SYNC_PROGRAM` (the stand-in,
  hearth-sync-standin, with `HEARTH_STANDIN_SCENE` and
  `HEARTH_STANDIN_GRANT`). `HEARTH_TEST_NO_BROWSER=1` keeps the sign-in
  page closed.
- Tests: DesktopKitTests (`swift test`, on Linux too, against the
  stand-in when `HN_SYNC_STANDIN` names it; the status ask is held under
  20 ms) and SyncUITests on a Mac (`ci/apple/desktop-tests.sh`: light
  and dark, every screen kept). The desktop-mac workflow
  runs both and checks that the iPhone build holds nothing of it.

## Release builds

Release builds run on GitHub's runners with fastlane
(`.github/workflows/release.yml`, started by hand from `main` only):

- `fastlane/Fastfile` says what Hearth's apps are: the targets, their
  bundle identifiers and the version. The signing, building, verifying
  and uploading lanes are shared and come from
  [app-release](https://github.com/ifedan-ed/app-release) at a pinned tag.
- Android: the release APK for arm64-v8a, signed through the Android
  Gradle plugin's injected signing. Its signer is checked against the
  release certificate, and then a Maestro flow
  (`flows/maestro/release-smoke.yaml`) installs the signed APK on GitHub's
  emulator and checks that it starts on its sign-in screen. On request,
  the same build is also uploaded as an AAB to Google Play's internal
  track as a draft.
- iOS: the iPhone and iPad app, signed ad hoc for the registered devices
  or for the App Store (TestFlight through pilot), with one profile per
  target made through the App Store Connect API. codesign verifies it deep
  and strict.
- One version for both platforms: `hearthVersion` and `hearthBuild` in
  `android/app/build.gradle.kts`.
- The iOS lane sets the in-app updater per type: `HEARTH_UPDATER=YES` for
  ad hoc builds, `NO` for the App Store.
- The workflow runs only in the `release` environment, which holds the
  signing material. A release build writes Hearth's real address over
  `hearth.example`, in exactly the two places that hold it. The address
  and the signer's name are masked in the log, and Xcode's own output is
  kept out of it. The results leave the runner only encrypted with
  [age](https://age-encryption.org) to the publishing server's key.

The App Store listing:

- `fastlane/metadata` holds the listing's text (en-US), its categories
  and copyright; `fastlane/rating_config.json` the age rating answers;
  `fastlane/review_notes.txt` the notes for App Review;
  `fastlane/screenshots` the screenshots.
- `.github/workflows/store-shots.yml` (`ci/apple/store-shots.sh`) makes
  the screenshots at the three sizes App Store Connect asks for (6.9" and
  6.5" iPhone, 13" iPad), in light mode, against the stand-in server's
  example data, and checks their pixel sizes.
- `fastlane ios listing [screenshots:true]` uploads the text, the age
  rating, App Review's details and, on request, the screenshots to the
  version `hearthVersion` names. It never uploads a build and never
  submits for review. App Review's demo account and contact come from
  the environment (`REVIEW_*`), never from this repository.
- Export compliance is answered in the app's Info.plist
  (`ITSAppUsesNonExemptEncryption`, set in `apple/project.yml`): the
  core's TLS uses standard, published algorithms; the app is not offered
  in France, the one place that asks for documents for that.

Every push to this copy also runs `public-check`: gitleaks and a private
denylist over the whole history. A hit fails the run.

## Licence

AGPL-3.0-or-later.
