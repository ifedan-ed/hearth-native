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
    ci/         the scripts every build machine runs
    fastlane/   the release lanes (fastlane)
    flows/      UI flows shared by the phone apps (Maestro)
    docs/       design notes and decisions

## The core

| Crate | Job |
| --- | --- |
| hearth-core-api | Hearth's HTTP API. Its types and calls are generated at build time from Hearth's OpenAPI document (`core/api/openapi.json`, for the operations listed in `core/api/operations.txt`); unknown members and enum values in answers are read past, so an installed app keeps working with a newer server; files' bytes (uploads, chunks, downloads, ranges) go on a client of their own over HTTP/1.1, one connection per request in flight, while calls and the event stream use HTTP/2; a call the server's front answers for it while Hearth restarts (a 502, 503 or 504 page) is sent again for about 15 seconds before it fails |
| hearth-core-store | The offline database: one SQLite file per account, WAL mode, forward-only migrations; a cache of what is on the server; folder pages, lists and searches in any of Files' sorts (name, date modified, size, kind; either way; folders first or mixed), each an index range; the person's settings on the device |
| hearth-core-session | Signing in (password, authenticator code, backup code, passkey, a mailed code and its link, a code from the Hearth app that signs Hearth Talk in on the same device), staying signed in, one-time tickets that sign a web screen in, connecting the device for sync with Hearth's device grant, and the app password of the system's contacts and calendars account (or of an Apple configuration profile), checked and revoked |
| hearth-core-transfers | Uploads and downloads that go on when the app is closed: each step committed before the next; a download above 10 MiB as ranges, four at a time (by the core or as the platform's background steps), written into place and resumed range by range, a smaller one from where it stopped (either from the start if the file changed on Hearth; one stream from a Hearth without ranges, said in the app's transfer log); one PUT up to 10 MiB, Hearth's chunked upload above, four chunks at a time (three transfers at a time, so at most twelve chunks or ranges in flight, each on its own HTTP/1.1 connection); after any stop (Hearth restarting, the network changing, the app closed) Hearth is asked which chunks it kept and only the rest are sent; a download into another place is one of its own, and one transfer's error never holds the others back; progress and speed as bytes move; sent by the core itself or handed to the platform's background transfer as complete requests; every write carries the condition the person's view had (If-Match, or no overwrite for a new name), and a file changed on Hearth meanwhile becomes a conflict to settle (keep both, named as the web names a copy: `name (2).ext`; replace; discard) |
| hearth-core-files | Files on the device: folders from the cache, listed again with Hearth's validator (a 304 when unchanged); make, rename, move, delete and favourite, queued while offline and sent in order; copies made on Hearth and Hearth's trash (listed, an item put back or deleted for good, emptied), which need Hearth; favourites, recent, shared with and by one, links, search on the device (names) and on Hearth; sharing with Hearth's roles; opening (a copy is named by a plain form of the file's name, never by a path), keeping files and folders offline and catching up (on Wi-Fi only if chosen), removing every download; an edit made on the device kept in a file of its own until Hearth has it, whatever happens to the copy meanwhile; the sort kept per device (one for Recent, one for the rest); thumbnails; the cache's change numbers for the system's file browsers |
| hearth-core-dav | Contacts, calendars and tasks over CardDAV and CalDAV for the system's own stores: the client (address books and calendars, changes since a sync token, multiget, writes conditioned on the ETag), vCard and iCalendar read into the fields an address book or calendar holds and written back without losing what they do not hold, and the two-way sync of a collection (the device's changes up, a refused write merged three ways and sent again, Hearth's changes down, kept in one transaction once the platform has stored them; a sync cut short after its writes still tells the platform where they went, a write whose answer was lost is found again under its UID, and a row edited during the sync is never overwritten: its edit is merged at the next) |
| hearth-core-notes | Notes on the device: notebooks, sections and pages cached; the page's document as Hearth stores it (ProseMirror's JSON) and its co-editing state as the web keeps it (Yjs, through yrs), so edits made on the device are Yjs updates that merge with the web's; the flat lines the native editors draw, converted both ways without loss; edits made offline kept and merged when Hearth answers; search on the device; notebooks and sections made, renamed, moved and deleted, offline too (placeholders until Hearth makes them, then Hearth's ids everywhere at once); Hearth's ink files (the outlines drawn as the web draws them), each save merged by stroke and written only over the version it merged with, a drawing made offline kept and sent later; Undo and Redo of the person's own steps (history.rs: another's change carried back through the steps, a step it touches dropped with the older ones); paste (the clipboard asked of Hearth's reader when it may hold a table or Markdown, formatted HTML read by the web editor's rules, the lines fitted in at the caret). `tools/notes/fixtures.sh` makes the compatibility fixtures with the web editor's own libraries and checks the core's states with them |
| hearth-core-copilot | The Copilot on the device: a turn streamed from Hearth (its events read into steps, thoughts, words and results as the web reads them; words before a step are the model working, not the answer; failed steps never shown), the one live line and the Summary's timeline, citations numbered in reading order as Hearth numbers them, the answer's Markdown parsed into blocks (an open code fence, table row or emphasis held back until whole), result cards (figures, pages, files, presentations, reports, infographics, each one's line of state in the web's words) and proposals; a question edited, an answer given again or another model's, a branch from an earlier answer, and which version or answer a chat shows; the chats and conversations kept in the store for offline reading with their folders and shared links; the history's rename, pin, move, archive, share, search, folders and projects; files of the device uploaded and attached, pictures' previews; answers and made things saved to Files, their files for Download; an answer's words cut into pieces for Read aloud and each spoken by Hearth; the person's whole Copilot settings and voices; pages, pictures, slides and posters fetched once and read from the device after |
| hearth-core-tasks | Hearth's Tasks on the device: lists, sections and tasks kept in the store; the views (Today with Overdue, Upcoming by day, Important, All, a list by its sections, subtasks under their parents) and their counts worked out on the device; quick add with Hearth's reading of the line (dates, times, repeats, #list, /section, @label, p1 to p4), or the line as typed when offline for Hearth to read once sent; complete (a repeating task moves to its next day), change, move, delete and sections applied at once and sent in order through an outbox that survives the app stopping; a change refused by Hearth undone and said; Hearth's live events brought in while the app is in front |
| hearth-core-bell | Hearth's notifications on the device (the web's bell): Hearth's list kept in the store and replaced whole at every read, so what was read or deleted on the web or another device changes here and nothing stays because the device once had it; read one or all, delete one, clear all (up to the newest one listed, so one that arrives meanwhile is not deleted unseen) applied at once and sent in order through an outbox that survives the app stopping, a list read while changes wait having them applied over it (nothing deleted here comes back); Hearth's live events (`notification`, `notifications`) brought in while the app is in front; the unread count with the ones the list is too short to hold; which of the notifications the phone still shows are read or gone and should be taken off it |
| hearth-core-reader | The Library and the reader on the device: the shelf (Continue reading, the person's shelves) and each opened book's state kept in the store and drawn from it first, then brought up to date; an EPUB chapter's text counted as the web counts it (UTF-16 offsets into the text of Hearth's clean HTML), so places and highlights are the same on the web and the apps; quotes (the words with what is around them) that carry a place between that text and the page Readium draws; places saved on the device at once and sent when Hearth answers; read aloud's pieces (the web's sentences, cut by Unicode's sentence rules) run chapter after chapter |
| hearth-crypt | Hearth's own crypto crate (Talk's and end-to-end folders' formats), kept as an unchanged copy of Hearth's `crypt/core` at the commit in `core/crates/crypt/HEARTH_REV`: refreshed only with `tools/crypt/sync.sh`, checked with `ci/crypt-check.sh` |
| hearth-core-talk | Hearth Talk on the device: the person's keys opened as the web opens them (a passkey's PRF output, or Hearth's sealed copy, or new keys) and kept in the platform's secret store; rooms, members, messages, reactions, read marks, typing and presence kept in the store with messages sealed as Hearth sends them (never their clear text) and room keys sealed under a device key; the chat list and pages opened and folded on reading; sends shown at once through an outbox that survives the app stopping and the network going, each sealed in the room's key generation (a new one made when due); files, photos, voice notes and comics sealed into the chat and opened from it (the web's older WebM voice notes repackaged as CAF for Apple's players, no decoding); Hearth's live event stream into the store; calls' keys sealed into the room and LiveKit's token from Hearth; Standard rooms (Hearth can read them): their messages (magic HRTC, byte for byte as Hearth writes them) read and sent unsealed with no keys, bots', the Copilot's and guests' messages shown under their names, polls with their votes counted from reactions; messages pinned for everyone in a chat (Hearth's list kept, each pinned message opened from it); threads (a root's count kept from pages and the stream, its replies read and sent under it); leaving a group; a chat's details (members, adding and taking out people, name, picture, its media from Hearth), mute kept by Hearth per person, finding words among the messages held, the Copilot's draft of a reply; a message's Markdown read into blocks both apps draw natively (CommonMark with tables, strikethrough and task lists as Hearth's docs/talk-markdown.md sets it for a chat: a typed line break is one, no raw HTML, no pictures, no Setext headings or link definitions; held to `crates/talk/testdata/markdown.json`) and its plain one-line version for the chat list, quotes and the pinned bar (held to the cases the web and the server share, `testdata/plaintext.json`); the links in a message's text (web, `www.`, mail and telephone addresses found by one set of rules for both apps, a long address drawn shortened in its middle, no mark read inside an address, nothing fetched); meetings by their link (the token read from it, the meeting, a guest's name, the lobby's knock, Admit, Deny, the door, End) |
| hearth-core-theme | The accent colours of an instance's primary colour, derived as the web derives them |
| hearth-core-updates | Updates of a build installed from Hearth rather than a store: Hearth's manifest of the newest build, taken only when its Ed25519 signature verifies with the key built into the app, it names this platform and app, and its build is higher than the running one; the build's file kept only when its size and SHA-256 are the signed ones |
| hearth-core-pdf | PDFs with Hearth's PDF engine (projects/hearth-pdfcraft at `core/crates/pdf/ENGINE_REV`, the commit Hearth's server and web run): page sizes, each page's text with its glyphs' boxes, selection, search over every page with hits handed out in page order as they are found, comments (highlight, underline, ink, note, shapes, text boxes) and form fields read, added, deleted or filled as the server's edits make them, undo and redo until a save, the outline with its places, saved as an incremental update; what the PDF's security settings allow (filling and signing, comments, content changes), its empty signature fields and the one a press means, and why a signature placed there is refused, before anything is sent. The apps draw the pages with the platform's renderer |
| hearth-core-ffi | The UniFFI interface the apps call (Swift, Kotlin; C# through uniffi-bindgen-cs) |
| hearth-core-standin | A stand-in server with fixed data for the apps' UI tests and speed budgets (and signed test releases for the updater, with a test key of its own); Talk with real keys and sealed messages (a direct chat with Ben, a group), its live event stream, Ben answering and calling on request (`/standin/talk/ring`, `/standin/talk/typing`, `/standin/talk/big` for 10,000 messages); Standard rooms with the Copilot answering "@Copilot" and `/standin/talk/bots` for a webhook's, a guest's, a poll's and a refusal's lines; pins, threads, messages to send later and leaving a group; a Talk meeting at `/meet/StandinMeetingToken_01` organised by demo, with its lobby (`/standin/talk/meeting` puts a guest in it or decides for those waiting); Notes with live co-editing as Hearth relays it (`/standin/notes/web-edit`, `/standin/notes/many`), notebooks and sections made, renamed, moved and deleted as Hearth answers, pastes read as Hearth reads them (`/api/v1/notes/paste`, with a Markdown reader held to the vectors of Hearth's note syntax); the Copilot's chats kept as Hearth keeps them (a tree of questions' versions and answers, one branch shown) with their history (folders, projects, search, archive, sharing), a scripted answer streamed with its steps (`/standin/copilot` with `delay_ms` slows it; a question with "long" in it gets a long answer with every kind of block, "page", "chart", "presentation", "report" or "infographic" a result card, "mail" a proposal), attachments uploaded with their previews, answers saved, speech; Tasks (an Inbox, Errands with sections, Work with subtasks; quick add's words; `/standin/tasks/web-add`, `/standin/tasks/many`); the bell (three notifications, read, dismissed and cleared as Hearth does it, each change told to the event streams; `/standin/bell/web` does what the person does at the web's bell, `/standin/bell` lists what Hearth has); the Library with a small EPUB and PDF made from fixed text (`/Documents/Books`), one book half read and on a shelf; a form locked against changes (`/Documents/Locked form.pdf`, encrypted, filling and signing allowed) signed in its signature field as Hearth's PDF editor does (`sign_field`), the signing that draws on its page refused |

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
network) until `{"up": true}` or a reset. `--state DIR` keeps the
sessions and the chunked uploads under way across a restart of the
stand-in (as Hearth keeps them across a deploy); `POST /standin/slow`
with `{"chunk_ms": N}` slows each chunk's answer and `GET
/standin/received` counts the chunks it was sent. Contacts,
calendars and tasks over CardDAV and CalDAV at Hearth's addresses
(`/remote.php/dav/`, with ETags, conditions, sync tokens and multiget)
for app passwords it makes for the app session, and its Apple
configuration profile: the contact Ada Lovelace,
the event Planning (2026-12-01 09:00, Europe/London) and the task Buy
stamps in the calendar Personal, and Renew passport in the task list
Tasks. `POST /standin/reset` puts the tree and the DAV data back as they
started. `POST /standin/dav/lose` with `{"method": "PUT"}` does the next
DAV request of that method and loses its answer.

`--web DIR` also serves Hearth's real web app from DIR (what
`ci/apple/web-app.py https://<hearth> DIR` fetches: the page and its
built files): `/files/library` and `/reader/<id>` signed in as demo, and
`/files/library?time=open`, which opens the book from Continue reading
and posts how long until it shows at its place to `/standin/web-timing`.

`cargo test -p hearth-core-standin` runs the core end to end against it;
with `--release` its transfer budgets fail under their floor.

Transfer speed, measured:

    HN_TRANSFER_MEASURE=1 x86run native <checkout> core quick

times four chunks up, four ranges down and one stream down at 20 and
150 ms round trips (a local server behind a proxy that delays every
byte), for HTTP/1.1 and HTTP/2 with small and large windows, into
`.work/out/transfer-measure.txt`. Against a real Hearth (a measuring
rig), the core's own sender up and down, once per transport:

    HN_BENCH_ORIGIN=https://host:port HN_BENCH_USER=... HN_BENCH_PASSWORD=... \
      HN_BENCH_CA=root.crt HN_BENCH_MB=300 HN_BENCH_TRANSPORTS="h1 h2-default h2-big" \
      cargo test -p hearth-core-transfers --release -- --ignored --nocapture measure_against_a_real_hearth

## The live walk

`flows/maestro/live` holds Maestro flows that use the installed apps as a
person does, against a real Hearth: the release builds of Hearth and
Hearth Talk (no test settings; the Server screen is typed), two
temporary accounts made for the walk and deleted after it. The UI tests
above run against the stand-in; the walk is what finds a difference
between the stand-in and Hearth itself.

Every step is checked twice: on the screen, and on Hearth through its
API as the walk's account (`flows/maestro/live/api.js`). Made means
Hearth has it; deleted means Hearth no longer does. Each step leaves a
screenshot.

    flows/maestro/live/
      seed.py            signs both accounts in and puts the walk's files in place
      api.js             the checks on Hearth, called from the flows
      hearth/android/    Hearth on an Android phone
      hearth/ios/        Hearth on an iPhone
      talk/android/      Hearth Talk on an Android phone
      talk/ios/          Hearth Talk on an iPhone

In each folder the numbered flows run in order in light mode
(`00-signin` first: sign-in on a fresh install), then `tour.yaml`
(every screen, nothing changed) in light, dark and at the largest text,
then `signout.yaml`.

| Flows | What they do |
| --- | --- |
| Hearth: home | the bell (a notification from the other account, marked read), search, the ways to Tasks, the Copilot and Settings |
| Hearth: files | browsing, the places, sorting, search; a new folder, rename, move, copy, favourite, delete, the Trash (restore, delete forever); uploads through the system's pickers; sharing by link and with a person; opening text, Markdown, pictures, drawings, PDFs, books and Office documents; offline |
| Hearth: notes | notebooks and sections, a note written, found, edited, pinned, moved and deleted |
| Hearth: tasks (Android) | quick add, a task's sheet, completing, deleting, the views |
| Hearth: the Copilot | a few short turns with the cheapest model, an edited question, a branch, the history |
| Hearth: the Library | a book added, read, shelved and removed |
| Hearth: settings | every row, the phone's own contacts and calendar account, a problem report |
| Talk | a Standard and an Encrypted chat with the other account, told apart in the list, and an Encrypted group, messages both ways, reply, react, pin, edit, thread, forward, select, links, delete, attachments, details, mute, Find in chat, Send later, a group, a call started and ended, settings |

The Android walk is a step of the Android lane, and the iPhone's a
script of its own; both take the Hearth and the two accounts from the
environment:

    HN_LIVE_ORIGIN=https://<hearth> HN_LIVE_USER=... HN_LIVE_PASSWORD=... \
      HN_LIVE_USER_B=... HN_LIVE_PASSWORD_B=... ci/lanes/android.sh walk
    ... ci/apple/walk.sh

`HN_WALK_APPS` (`hearth`, `talk` or both), `HN_WALK_FLOWS` (a regular
expression over the numbered flows' names) and `HN_WALK_MODES` (the
tour's modes, or `none`) narrow a run. The results are
`walk/shots/<app>-<flow>/*.png`, `walk/results.txt` (one line per flow),
`walk/debug/` (Maestro's record of each flow and what the screen held at
its end) and `walk/failed/` (the screen when a flow failed).

What the walk cannot do: a call answered by the other account (it has no
device), sounds, the camera, push notifications, and anything that needs
a real phone's hardware.

## The Android app

Jetpack Compose and Material 3, Android 10 (API 29) and later. Sign-in
(password, authenticator code, backup code, passkey through Credential
Manager), Home (quick actions, recent files, favourites), Files, Notes
(native), Talk and the reader's Library in the app's own frame, office documents (edited in
Hearth Office) and books opened full screen, PDFs on the PDF screen (native), and Settings (account,
Hearth in the Files app, offline files: storage used, only on Wi-Fi,
remove all downloads; connecting the device for sync, signing out). On
phones a floating bar with Home, Files, Notes, Talk and Library, the
round New button (New note among its choices) and the search field; on
tablets a sidebar with the same places, Files' places in a column and the file's details beside the list (a narrow tablet, such as a 7-inch one upright: a rail of icons, and each place laid out as on a phone until two panes fit). Hearth appears in the system's
Files app and pickers as soon as one signs in. docs/design.md has the
look. The session is kept in a file sealed
with an AES-GCM key held by the Android Keystore.

Files:
- Places: My files, Recent, Favourites, Shared (With you, with Add to My
  files; By you; Links), Offline and Trash; chips at the top on phones.
- Trash: what was deleted, as Hearth lists it (newest first, with the
  folder each was in); Restore puts one back where it was, Delete forever
  and Empty trash are asked once.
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
- Per item: open (PDFs on the PDF screen; books in the reader; text and
  Markdown files in the app's own text viewer, Markdown drawn as
  headings, lists, code and tables, the text selectable; SVG drawings in
  the app's own picture viewer, with zoom; both viewers with Share and
  Download; anything else in Android's viewer for its type through the
  documents provider), send a copy, sharing
  (links with a role, password and end date; people, groups, teams and
  addresses with Can view or Can edit, may share on, stop sharing),
  favourite, make available offline (a folder with everything in it),
  download to Downloads, copy and move (a folder picker that opens in
  the item's folder; a copy beside its original is named "<name> copy"),
  rename, delete.
- Home: the recent files and the favourites.
- Notifications (the bell on Home's bar, the web's bell): Hearth's list,
  kept by the core as Hearth has it. A row swiped towards the start is
  deleted, towards the end marked read; the menu marks all read or
  clears all; a tap opens what it is about. All of it works with no
  network and reaches Hearth after. While the app is in front the list
  follows Hearth live (one read or deleted on the web or another device
  changes within a moment), and at every return otherwise. The shade
  follows too: Hearth's notifications are shown under Hearth's id (the
  tag `n<id>`), and one read or deleted anywhere is taken off it, after
  any change in the app and when Hearth's silent push arrives with the
  app behind.
- Favourites are Hearth's own: a star made in the app shows on the web
  and the other way round.
- New: a note, Quick capture, a text file (Text.txt, made at once and
  opened in the text editor), a folder, a scan, a photo from the camera, photos and videos
  (the document picker's Images and Videos, which hand each file under
  its own name), files (the document picker).
- Text files (.txt) open in the app's viewer with Edit; Done saves the
  words back to the file.
- Hearth in the share sheet of any app: Files or Note at the top. Files
  (the start for photos and files) uploads each under its own name into
  the folder shown (the one used last, else My files; Change picks
  another), under the transfers' notification, never over a file there
  (a taken name becomes "Name (2)"); one office document shared alone
  offers Open, into the folder and on in Office. Note (the start for
  words and links) is Quick capture.
- Scan: Google's document scanner (edges, crop, filters, several pages),
  then one screen with the pages in a grid (drag to reorder; tap a page to
  rotate, crop or delete it; add pages) above the save form: PDF (the
  default) or a picture a page, named "Scan YYYY-MM-DD HH.MM", into the
  folder scans last went to. The PDF is made by the core, the same file
  on every platform; queued like any upload, so it works offline.
- Office documents and books open in one Hearth page the app keeps
  ready on Wi-Fi, readied for the documents Files shows. Typst documents
  open in Hearth's Typst editor (preview, editing with others, export to
  PDF).
- PDFs: the PDF screen (below).
- New document, spreadsheet and presentation (when the account has
  Office): a name and Blank or a shared template; Hearth makes the file
  in the folder and it opens in Office. New Typst document: Blank, a
  letter, a report or a CV, opened in the Typst editor.
- Open in Hearth: a Word, Excel, PowerPoint or OpenDocument file opened
  or shared from another app (Mail, Files) goes into the folder picked
  (the last one used is offered, shown in full), under "Name (2).docx" when the name is
  taken, and opens in Office; edits save to that file. No other kind of
  file is taken.
- Transfers: progress with bytes and speed, conflicts (Keep both,
  Replace, Discard), retry and cancel; changes made offline that Hearth
  refused, to drop.
- In the background (WorkManager): uploads and downloads go on with the
  app left or closed (a data-sync foreground service with the transfers'
  notification, asked for while the app is still in front), and a
  catch-up with Hearth (changes made offline, kept folders) whenever a
  network is there and every few hours.
- Report a problem (Settings): what the app's background work, its
  place in the Files app and a crash met (when, where, the error's kind
  and code; never a file's name or content), sent with one tap to the
  Hearth one is signed in to; with no network, the share sheet.
- The launcher's shortcuts (a long press on Hearth's icon, and the
  launcher's search): Scan and Search beside New note and Quick note, and
  the four most recent files, each opening in the app. Signing out
  removes the files' shortcuts.
- Hearth in Android's file picker and Files app (a DocumentsProvider):
  browse, search, thumbnails, open (files kept offline also with no
  network), write (saved over Hearth's file only if it is still the
  version it started from, a conflict otherwise), create, rename, move,
  delete.

PDF screen (native, over hearth-core-pdf; pages drawn by PdfRenderer):
- Reading: the pages in a column (pinch to zoom), "3 of 12" with a tap
  to go to a page, the pages as small pictures, the contents (the PDF's
  outline, from a button: a tree that folds and filters), search with the
  hits listed as they are found; a link inside the PDF followed, with Back
  to where it was.
- Annotate: pen, highlighter (over the text), text box, rectangle, oval,
  line, arrow and eraser, in five colours; undo and redo until saved.
- Fill in: the form a field at a time (text, tick boxes, radio buttons,
  lists), previous and next, a tap on a field goes to it. Forms that need
  their scripts open on Hearth's PDF page.
- Sign: a signature saved on Hearth, or one drawn or typed (saved there
  too), placed with a press; signed by Hearth with one's own certificate,
  Hearth's, or the picture alone, with its record kept as on the web. It
  starts in the form's first signature field; a press on or near a
  signature field puts it there, and the picture alone goes into the
  field itself (filling it, as the web's Fill & Sign does).
- A PDF's own security settings are kept to per kind of change: a form
  locked against changes that allows filling and signing is filled, and
  signed in its signature fields with the picture alone; what it refuses
  (a signature anywhere else on the page, a certificate signature) is
  said when it is asked for, before anything is sent.
- Every change is Hearth's PDF engine in the core, the same as the
  server's for the web; saved when the screen closes or the app goes to
  the background, through the upload that replaces only the version the
  edits began from (a change made elsewhere meanwhile is a conflict in
  Transfers).

Copilot (native, over hearth-core-copilot; when the account has it):
- Its button leads the bars of Home, Files, Notes and the Library (the
  account stays at the end); on tablets the same button in the detail's
  bar. Phones open the chat, with Chats in its bar; tablets show the chats
  beside the chat.
- An answer drawn as it streams: while it works, one line of three dots
  and the running step (a tap opens the Summary); the answer replaces it,
  with its sources as chips that open the file in the app, Copy, Answer
  again, Summary and Continue. A finished answer and each question are
  selectable in place: a long press selects a word, a drag or the
  handles extend it across lines and paragraphs, and the system's menu
  copies, looks up, translates or shares it (a table's cells copy one
  at a time). Results as cards: figures and pictures,
  pages (working, in a web view with no network and no session; Open and
  Download), files, presentations, reports and infographics (Show in
  Files). Proposals with Confirm and Decline. Hearth's own words when a
  model fails.
- One chat on several devices: questions and answers asked on the web or
  another device show in the open chat as they happen, and a question
  from a device that was behind goes after the newest answer instead of
  starting a side branch. An answer keeps being written on Hearth when
  the app closes the chat or goes to the background.
- Each question: Copy question, Edit (in place; the earlier version
  stays) and arrows between its versions. Each answer: arrows between
  its answers, Copy answer (with its numbered sources), Read aloud (in
  the voice chosen in Settings), Save as (Markdown, PDF, Word,
  PowerPoint, Excel; Show in Files after), Answer again, Answer with
  another model, Branch from here (a chip over the field until the next
  question), the model that answered; Stopped and a failure's words.
- Cards as the web's: figures and pictures (drawn as SVG where Hearth
  sends SVG; larger on a tap; Download; Save to Files when the Copilot
  may not use Files), pages (Save to Files too), presentations (the
  slides one by one with arrows, full screen on a tap; Save to Files,
  Download, Theme), reports (their sections), infographics (the poster);
  proposals with each field as it will be used (a document formatted, a
  file's changes as a diff, a drawing as the picture), Confirm and
  Decline, then Done, Declined or Failed and Open.
- The chats: Search chats (questions and answers, the match marked),
  Pinned, folders (each a project when it has instructions and files:
  New chat in it, Project, Rename, Delete folder), the other chats and
  the Archive; each chat's menu renames, pins, moves to a folder,
  archives, shares by link (the link copied) or stops sharing, and
  deletes (Undo for a few seconds).
- The field: attach from Files, Photos, the camera (Take photo) or the
  device's files (pictures as previews in the question), the model (those that see pictures
  marked; the field says when the one chosen does not), Make pictures
  when an image model is offered, Send and Stop; a question written
  while an answer comes waits above the field and goes after it. A
  keyboard: Return sends (Shift+Return a new line), Esc stops, the Up
  arrow in an empty field edits the last question, Shift+Esc goes to the
  field, Option/Alt+N a new chat, Option/Alt+R answers again,
  Option/Alt+C copies the last answer, Command/Ctrl+/ lists them.
- Settings' Copilot, as the web's: Model, Make pictures and Image model,
  Web search, Show steps (Summary, Listed, Hidden), Instructions, Use
  memory and Memory, Read answers aloud and Voice, Uses (Mail, Files,
  Calendar, contacts and tasks, Notes) and Draft replies to new mail.

Notes (native, over hearth-core-notes; the same notes as Hearth's web):
- Phones open Notes on its folders, as Apple Notes does; a folder's list
  comes over them (the up arrow and the system's back return), a note over
  the list. A note made from the folders or All Notes goes into the
  default folder, Notes (made on Hearth when missing); one made inside a
  folder goes into that folder.
- The list: the folder's name large with how many notes it holds, the
  notes grouped (Pinned, Today, Previous 7 days, Previous 30 days, the
  months, earlier years) in rounded cards of three-line rows (title; time
  and first words; folder). Drawn from the device in the first frame,
  Hearth's answer behind. A swipe to the end pins, to the start deletes; a
  long press opens the note's sheet (Pin, Move to folder, Share, Delete).
- Folders: every note, then each notebook with its sections and their
  counts. New notebook in the bar; a long press on a notebook or section
  opens its sheet (New section, Rename, Move to the top or after another,
  Delete or, for a notebook shared with you, Leave, each asked once).
  Made, renamed, moved and deleted on the device at once, offline too,
  and sent to Hearth in order. Tablets show folders, list and note side
  by side (the folders as a pane of their own on wide screens).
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
- Paste, as on the web: Markdown (headings, bold, italic, strikethrough,
  code, links, lists with their nesting, checklists, quotes, code blocks,
  tables, rules), a table copied from a page or a spreadsheet, and
  formatted text copied from a browser or a mail become the note's own
  formatting; pasted into a new note's title, the first line names the
  note. Paste as plain text (Paste and Match Style on iPhone, iPad and
  Mac) pastes the text as it is. Without Hearth in reach, text is pasted
  as it is.
- Undo and Redo in the note's bar (and on iPhone and iPad shake to undo,
  the three-finger swipes and the keyboard's shortcuts; Command-Z on the
  Mac): typing, styles, lists and ticks, tables, pastes, pictures and
  drawings put in, each a step, typing in one line one step until a
  pause. Only your own steps: a change made by someone else (or merged
  from Hearth) is never undone, and a step of yours it touches is
  dropped. Each note's history lasts while it is open.
  The format bar floats over the keyboard: Aa (the format panel),
  checklist, table, attach, draw.
- Drawings: full screen, the stroke under the pen drawn in the display's
  front buffer (graphics-core's GLFrontBufferedRenderer, drawn by the app)
  with motion prediction; saved strokes drawn
  from the core's outlines, as the web draws them. A pen or one finger
  draws, two fingers scroll and zoom, palms are ignored; pen, highlighter
  and the eraser that cuts, the web's colours and widths, undo and redo.
  Saved a moment after drawing stops, merged by stroke with what others
  drew; a drawing made offline is kept on the device and sent later.
- Quick capture (New, Notes' bar, and the share sheet's Note): words, a
  link (the page's title and picture added once online), photos, and a
  voice note with the phone's on-device transcription. Each lands as a
  page in Quick Notes at once, offline too; a swipe to the end files it
  into a notebook.
- New note and Quick Note by the intent actions com.danvics.hearth.NEW_NOTE
  and com.danvics.hearth.QUICK_NOTE: the launcher's shortcuts (a long
  press on the icon) and shortcuts pinned to the home screen from
  Folders. A new note left empty is dropped.

Tasks (native, over hearth-core-tasks; the same tasks as Hearth's web):
- Opened from Home's Tasks row on phones (the bar keeps Home, Files,
  Notes and Library), from the sidebar on tablets, and from the
  launcher's New task (a long press on the icon; the intent action
  com.danvics.hearth.NEW_TASK), which opens the Inbox ready to type.
- The views: Inbox, Today (Overdue first), Upcoming by day, Important,
  All tasks, and each list by its sections, with open counts. Rows show
  the priority's colour on the check circle, the due (red when late),
  repeat, subtasks done, labels and the list. Ordered by hand, due date,
  priority or title; completed shown or hidden.
- Quick add at the foot, as Todoist's: "Call Ada tomorrow 9am #Work p1".
  Hearth reads the line as it is typed and the words it read are
  highlighted, with what they set shown above the field; Enter adds the
  task at once and keeps the caret for the next, its row brought into
  sight. Offline the line is added as typed and Hearth reads it
  when it is sent.
- A task's sheet: complete, title, notes, due date and time, repeat,
  priority, list, section, delete. Sections can be added, renamed and
  removed from a list's menu.
- Everything is drawn from the device first and works offline; changes
  are sent in order once Hearth can be reached, and others' changes
  arrive live while the app is in front.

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
- Tasks in other apps: with OpenTasks installed, Hearth's task lists also
  sync both ways into its provider (and so into OpenTasks and the apps
  that read it: done, due dates, subtasks, priority). jtx Board's own
  provider is not written. The app's own Tasks screens are above.
- The app has no Contacts or Calendar screens: they are the
  system's apps. Settings, Contacts and Calendar shows the state, the
  last sync, Sync now, Remove, and opens the system's apps.

It needs JDK 21, Gradle 8.14.3, the Android SDK (platform 36, NDK r28c),
Rust with the Android targets and cargo-ndk; the native image
(`ci/images/native.Dockerfile`) has all of them. Gradle builds the core
with cargo-ndk and writes the Kotlin bindings from it, so neither is
committed:

    cd android
    gradle -Phearth.abis=x86_64 -Phearth.distribution=direct -Phearth.speedLane=off -Phearth.push=off assembleDebug testDebugUnitTest

`hearth.abis` names the device ABIs to build the core for (`arm64-v8a`,
`x86_64`, or both, comma-separated). `hearth.distribution` names where
the build is installed from: `direct` (the APK on Get the apps, adb, and
every debug and test build) has the in-app updater and
REQUEST_INSTALL_PACKAGES; `play` (Google Play's AAB) has neither.
`hearth.push` is `off` or the path of Firebase's `google-services.json`
for the two apps (never committed): with it, Hearth's notifications reach
the phone with the app closed and Hearth Talk's calls ring it, through
Firebase Cloud Messaging, straight from Hearth; with `off` the build has
no push and asks Firebase for nothing.
`hearth.speedLane` is `on` or `off`: `on` builds the core with its
`speed-lane` feature, a test-only switch that makes downloads one stream
so the live speed lane can compare it with ranges; `off` leaves it out,
and releases always use `off`. Every build checks the result
(`coreSwitchCheck`): the switch's symbol in each ABI's library and its
Kotlin binding must be there when `on` and absent when `off`, or the
build fails. All three are required, with no default. The lane:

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
                                   all three modes; HN_ONLY=capture: Quick
                                   capture's and Scan's flows alone, all three;
                                   HN_ONLY=pdf: the PDF screen's flow and
                                   PdfRenderer against the engine, both devices,
                                   all three modes, and its budgets: first page
                                   200 ms, a page turn 16 ms; HN_ONLY=copilot:
                                   the Copilot's flow alone, and its budgets;
                                   HN_ONLY=tasks: Tasks' flow and its budgets,
                                   the same way)
    ci/lanes/android.sh release    the release APK (arm64-v8a, R8), unsigned, and
                                   the check of its permissions
    ci/lanes/android.sh play       both apps' Google Play AABs, unsigned, and the
                                   check that neither can install apps
    ci/lanes/android.sh live       the debug build against a real Hearth with a test
                                   account (HN_LIVE_ORIGIN, HN_LIVE_USER,
                                   HN_LIVE_PASSWORD; HN_LIVE_RELEASE_APK also checks
                                   a signed APK's App Links; HN_ONLY=speed: a 200 MB
                                   upload and its download, MB/s of each)
                                   (HN_ONLY=typst: a new Typst document in Hearth's
                                   own editor on a phone)
    ci/android-sign.sh KEYSTORE ENVFILE APK MACHINE
                                   signs it with the release key (aligned on the
                                   test machine MACHINE names, signed where the
                                   key is)

Hearth's links open in the app (Android App Links, verified against
Hearth's `/.well-known/assetlinks.json`): `/files/all/<path>` opens that
folder, or the file in its folder; `/s/<token>` shows the share's page;
`/files/library`, `/reader`, `/talk`, `/mail` and `/calendar` links go to
those areas; `/app/signin/...` is the emailed sign-in link. Sign-in,
connect and API pages stay in the browser.

Updates: an APK installed from Hearth checks Hearth for a newer signed
build at start, on every return to the front and once a day; when Hearth
cannot answer (offline, restarting) it asks again after 15 seconds,
doubling up to 15 minutes, and at the next return. Settings then shows Update available with
Update: the core downloads the build and checks its size and SHA-256
against the signed manifest, and Android's own installer asks to confirm
(it installs only over an app signed with the same key). Google Play's
build has no updater and no permission to install apps: Gradle's
`hearth.distribution` (`direct` or `play`, required) decides it when the
app is built. The trusted public key is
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
  large photos, then every chat with its photo, its name in semibold, two
  lines of the last message without its Markdown marks (the group's
  sender, a voice note's length, ticks for one's own), time, unread count
  in a pill or muted mark; swipe towards the end for Read, towards the start for Pin
  and Mute; touch and hold a chat for Pin, Mute, Read and, for a group,
  Leave. Mute is Hearth's (the person's, on every device). The chat's
  photo and name open its details: Mute, a group's name and picture, the
  members (Add people, Remove for the owner, Leave), and its photos and
  videos, files and voice messages. New chat searches Hearth's people, with the kind (Encrypted,
  or Standard, which Hearth can read) and New group (Standard unless
  Encrypted is picked); a Standard room has an open lock beside its name.
  With one person there may be one chat of each kind: the Encrypted one
  then has a closed lock beside its name in the list.
- Standard rooms: bots' and the Copilot's messages under their names with
  a bot mark, guests' with "Guest", polls to vote on.
- A chat: one's own bubbles at the end in a tint of the accent, others'
  at the start, each as wide as its words (four fifths of the column at
  most), the time and ticks (sent, read) inside at the end of the last
  line; one sender's messages close together sit tight as a run, its
  last bubble with a small tail, and in a group the sender's name once at
  its head and their picture once at its foot; a pill between days;
  replies with the quoted message at the bubble's top; a link to
  something in Hearth as a card; a call as a compact bubble; photos
  standing alone with their caption under them, voice notes with their
  waveform, reactions, stickers and comics full screen on a tap (a tap
  closes them). Messages are drawn with their Markdown: bold, italic,
  struck through, inline code, code blocks with Copy code, lists and
  tasks, quotes, links, headings, rules and tables (the core reads it
  once for both apps, by the web's rules; no raw HTML, nothing fetched).
  A chat of any length builds only the rows on screen. Pull a bubble to
  reply; hold it to react, Reply,
  Reply in thread, Copy, Edit (one's own words), Pin or Unpin (for
  everyone in the chat), Forward, Select (several to copy, forward or
  delete together) or Delete. Pinned messages show in a bar under the
  top (a tap goes to the next); a thread opens over the chat, and a
  root shows its replies' count. Find in chat (the header's search) lists
  the messages held that have the words. In a Standard chat the Copilot
  is in, others' messages offer Draft reply (the Copilot's words in the
  field; nothing is sent). One bar: attach, the field with the camera,
  and the microphone (hold to record a voice note, AAC) that becomes Send.
  Hold Send to send later: later today, tomorrow, next Monday or a time of
  one's own, in the time zone set in Hearth's Settings (the device's when
  none is set); the chat's scheduled messages (from that menu or the
  chat's details) can be changed, sent now or deleted. The bar rides on
  the keyboard.
- Attach: Camera, Photo library (the system's photo picker, so the app
  holds no permission to the phone's photos) and Files (the system's
  picker, where Hearth is one of the places).
- Calls: LiveKit, end-to-end encrypted with the call's key from the core,
  in the system's own call handling (a self-managed ConnectionService:
  the full-screen incoming call, headsets, the audio route); the other
  person full screen, or in a group's call the others in a grid of four
  a page (whoever speaks on the first), one's own camera in the corner,
  microphone, speaker, camera and end; Reconnecting while the connection
  is mended or nothing has come in for a few seconds. A ring stops after
  45 s, or at once when the call is answered or declined on another
  device or is over (the push, or the live stream while the app runs).
  Over the lock screen the app shows only for a call, ringing (the
  caller, Answer, Decline) or live, and only the call: chats and
  settings wait for the unlock. Only the ringing call's own Answer
  joins a call; an intent from another app opens the app and no more.
  Calls ring a closed app from Hearth's call push (the FCM token given to
  Hearth at sign-in; the push read by the core); the app's Firebase set-up
  is still to come.
- Meetings: a meeting's link (https://<Hearth>/meet/<token>) opens in
  Talk (App Links; Hearth's assetlinks.json names Talk for /meet/) and is
  joined there: as oneself when it is the server Talk is signed in to,
  otherwise as a guest under a typed name; the lobby's wait until
  someone lets one in; the call (no end-to-end key, as on the web), the
  meeting's chat over the call's data channel in the web's format, and
  for the organiser and the event's Hearth people who waits (Admit,
  Deny, Admit all), Let people in directly and End for everyone.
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
- Notifications (the bell on Home's bar, the web's bell): Hearth's list,
  kept by the core as Hearth has it. A swipe deletes one (or marks it
  read); the menu marks all read or clears all; a tap opens what it is
  about. All of it works with no network and reaches Hearth after.
  While the app is in front the list follows Hearth live (one read or
  deleted on the web or another device changes within a moment), and at
  every return otherwise; the app icon's badge is Hearth's unread count.
  The lock screen and Notification Centre follow too: one of Hearth's
  notifications read or deleted anywhere is withdrawn, after any change
  in the app and when Hearth's silent push wakes the app behind (the
  remote-notification background mode; iOS decides when, and never for
  an app swiped away, which catches up when next opened).
- iPhone: tabs for Home, Files, Notes, Talk and Library; Settings from
  the account button; New note in Files' New menu. iPad and Mac: a
  sidebar with the same places, Files' places and Settings (on the Mac,
  its Settings window). Mail is the phone's own app (a /mail link opens
  in the browser); the rest of Hearth stays in the browser.
- Copilot (native, when the account has it): its button leads the bars
  of Home, Files, Notes and the Library; it opens over the app (iPad and
  Mac: the chats beside the chat). The answer drawn as it streams, one
  live line of dots and the running step until it is written, the
  Summary as a sheet (a dialog on iPad and the Mac), sources as chips
  that open the file, result cards (pages in a web view with no network
  and nothing kept), proposals, attach from Files, Photos, the camera
  (Take photo), a scan (Scan document: its pages as pictures) or the
  device, the model, Stop, Answer again; Edit, Branch from here and the arrows
  between versions and answers, Save as, Read aloud, the chats' folders,
  projects, search, archive and sharing, as on Android; Settings >
  Copilot as the web's. On iPhone and iPad a finished
  answer and each question are selectable in place with the system's
  handles and menu (Copy, Select All, Look Up, Translate, Share).
- Notes (native): the list as Apple Notes shows it (the folder's name
  as the large title with its count, notes in rounded cards by Pinned,
  Today, Previous 7 Days, Previous 30 Days, months and years, each with
  its title, time, first words and folder), search on the device as you
  type and then on Hearth, New in the bar beside the account; swipes pin,
  move and delete; the context menu pins, moves, shares and deletes. The
  folders: every note, each notebook and its sections with their counts
  (iPad and Mac: in the sidebar, with the list beside the open note;
  iPhone: Notes' first screen, a folder's list pushed over it with the
  back button and its swipe, a note over that); New from the folders or
  All Notes makes the note in the default folder, Notes (made on Hearth
  when missing), from inside a folder in that folder;
  New Notebook in the folders' bar (the sidebar's Notes menu on iPad and
  the Mac); each notebook's and section's context menu makes a section,
  renames, moves (a sheet of places) and deletes or leaves, after a
  question; swipes delete, move and rename. On the device at once,
  offline too.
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
- Hearth in the share sheet of any app (iPhone and iPad): Files or Note
  at the top. Files (the start for photos and files) uploads each in its
  own format and under its own name into a folder picked (the one used
  last, else My files), never over a file there (a taken name becomes
  "Name (2)"); the uploads go on after the sheet closes and show in
  Transfers. Note (the start for words and links) is Quick capture.
  Save shows Uploading or Saved before the sheet closes.
- New text file in Files' New: Text.txt (Text (2).txt when taken) made in
  the folder and opened in the app's text editor; a .txt opens there too.
- Quick capture (New, Notes' bar, and the share sheet's Note on iPhone and
  iPad): words, a link (the page's title and picture added once online),
  photos, and a voice note with the on-device transcription. Each lands
  as a page in Quick Notes at once, offline too; a swipe to the end files
  it into a notebook.
- New Note and Quick Note in Siri, Spotlight and the Shortcuts app (App
  Shortcuts, apple/Hearth/App/HearthShortcuts.swift; the intents in
  apple/Hearth/Intents). Notes in Spotlight: each note's title, first
  words and date from the device's store; a result opens the note;
  removed on delete, sign-out and wipe.
- Talk and the Library are Hearth's web pages in the app's own bar (the
  page leaves out its header), kept loaded for the session. Office
  documents and books open full screen in one Hearth page the app
  keeps ready on Wi-Fi, readied for the documents Files shows.
- PDFs: the PDF screen, native over hearth-core-pdf with the pages
  drawn by PDFKit (full screen on iPhone and iPad, a sheet on the Mac):
  the pages, "3 of 12" with a tap to go to a page, the pages as small
  pictures, the contents (a button: a tree that folds and filters), a link
  inside the PDF followed with Back, search with the hits listed as found; annotate
  (pen, highlighter, text box, rectangle, oval, line, arrow, eraser, five
  colours, undo and redo); fill in a field at a time (text, tick boxes,
  radio buttons, lists; previous and next); sign with a saved, drawn or
  typed signature placed with a press, signed by Hearth with one's own
  certificate, Hearth's or the picture alone. Every change is the core's
  engine (the server's edits for the web); saved when the screen closes
  or the app leaves the front, through the upload that replaces only the
  version the edits began from. Forms that need their scripts open on
  Hearth's PDF page.
- Scan: VisionKit's document camera, then one screen with the pages in a
  grid (drag to reorder; tap a page to rotate, crop or delete it; add
  pages) above the save form: PDF (the default, made by the core) or a
  picture a page, named "Scan YYYY-MM-DD HH.MM", into the folder scans
  last went to.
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
  files), Shared by you, Links, Offline and Trash: the sidebar on iPad
  and Mac, a menu in the bar of the Files tab on phones.
- Trash: what was deleted, as Hearth lists it (newest first, with the
  folder each was in); Restore puts one back where it was, Delete forever
  and Empty Trash are asked once; from a row's menu or its swipes.
- Search: names on the device as you type, then Hearth's results.
- Each item's menu (beside the row and on a long press or right click):
  open in Quick Look (books in Hearth's reader), share, favourite, make
  available offline, save to Files (Download on the Mac), copy, rename,
  move, delete (Copy and Move pick a folder, starting in the item's own;
  a copy beside its original is named "<name> copy"). Favourites are
  Hearth's own: a star made in the app shows on
  the web and the other way round.
  New: a folder, or uploads from Photos (the originals, under the
  library's names), the camera (iPhone and iPad) or
  files; a document, spreadsheet or presentation (Office, Blank or a
  shared template) and a Typst document (Blank, letter, report, CV), each
  opened in its editor. Open in Hearth from Mail or Files for Word,
  Excel, PowerPoint and OpenDocument files: into the folder picked (the
  last one used is offered), then Office.
- Sharing: a link with its access (Can view, Can edit, Upload only), a
  password and an end date; people, groups and addresses with Can view or
  Can edit and "May share on"; a copy sent through the share sheet.
- Transfers: progress with bytes and speed, conflicts (Keep both,
  Replace, Discard), retry and cancel; finished ones leave the list a
  minute after, Clear takes every finished and failed one off, a swipe
  one; changes made offline that Hearth refused. A photo or video the
  system gives no name gets "Photo" or "Video" and its date. In front the core sends transfers itself
  (a step a background session had not started is taken back); in the background a
  background URLSession sends them (a large upload's chunks several at a
  time, one Hearth could not take started again by the system after its
  wait), also when the app is closed, and a background refresh catches up
  kept files.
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
- Siri, Spotlight and the Shortcuts app also offer Search Hearth (a
  phrase, shown in Files' search), Open Recent File (one of the recent
  files) and, on iPhone and iPad, Scan Document (the document camera).
- Spotlight finds the recent and favourite files (up to 500: name, kind,
  folder, date, and the thumbnail when the device already has one); a
  result opens the file in Hearth. The index is made from what is on the
  device and emptied at sign-out.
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
  is checked for a newer signed build at start, on every return to the
  front and once a day, and again after 15 seconds (doubling up to 15
  minutes) while Hearth cannot answer; Settings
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
  A web view keeps pages of Hearth's own origin (scheme, host and port)
  and sends any other to the browser; a link whose path has a `.` or `..`
  name is not opened. The app's data folder is kept out of the device's
  backups.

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
upload through the background session: 40 and 25 MB/s; on the iPhone and
iPad a book opened at its place, against Hearth's web reader timed in
Safari on the same simulator in the same run; HearthKit's tests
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
                                             tablet; HN_ONLY, HN_CLASS as the lane;
                                             HN_ONLY=speed with HN_LIVE_* a 200 MB
                                             upload and download to a real Hearth)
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
and leaves a one-time code and its server in a Keychain group only the
two apps hold (no link carries them), and Talk, which takes an answer
only to a request it has just made while signed out, exchanges the code
for a session of its own (in its own Keychain group; it never reads
Hearth's). Talk's sign-out ends only Talk's
session; Hearth's ends both. Without Hearth, Talk has the same Server
and sign-in screens. The apps share no group: Talk's settings and data
("Talk") stay in its own container.

- Chats: the pinned chats as large round photos, then the others with
  the name in semibold, two lines of the last message without its
  Markdown marks, time, unread count in a pill, muted mark and one's own
  ticks;
  swipes to pin, mute and mark read; touch and hold a chat for Pin, Mute,
  Read and, for a group, Leave (mute is Hearth's: the person's, on every
  device); the photo and name in a chat open its details (Mute, a group's
  name and picture, members with Add people and Remove, the media lists,
  Leave); Find in chat in the header; Draft reply in a Standard chat the
  Copilot is in; Send later from Send's touch-and-hold menu and the
  chat's scheduled messages; Read all; search (the tab bar's
  search); New chat with someone on the Hearth and New group, each with
  the kind (Encrypted, or Standard, which Hearth can read: an open lock
  beside its name in the list and the header; with one person there may
  be one chat of each kind, and the Encrypted one then has a closed lock
  in the list).
- Standard rooms: bots' and the Copilot's messages under their names with
  a bot mark, guests' with "Guest", polls to vote on.
- A chat: one's own bubbles at the trailing side in a tint of the
  accent, others' at the leading side, each as wide as its words (four
  fifths of the column at most), the time and ticks inside at the end of
  the last line; one sender's messages close together sit tight as a
  run, its last bubble with a small tail, and in a group the sender's
  name once at its head and their picture once at its foot; a pill
  between days; replies with the quoted message at the bubble's top; a
  link to something in Hearth as a card; a call as a compact bubble;
  photos, voice notes with their waveform, reactions, stickers and GIFs
  shown full screen on a tap (a tap closes them). Messages are drawn with
  their Markdown: bold, italic, struck through, inline code, code blocks
  with Copy code, lists and tasks, quotes, links, headings, rules and
  tables (the core reads it once for both apps, by the web's rules; no
  raw HTML, nothing fetched). The column is a collection view holding
  the SwiftUI rows, so a chat of any length builds only the rows on
  screen. Swipe a bubble to reply; touch and hold to
  react, Reply, Reply in thread, Copy, Edit (one's own words), Pin or
  Unpin (for everyone in the chat), Forward, Select (several to copy,
  forward or delete together) or Delete; pinned messages in a bar under
  the top; a thread over the chat, a root's replies counted under it;
  one bar for attach, the message,
  the camera and the microphone (held to record) or Send, riding on the
  keyboard.
- Attach: recent photos, Camera, Photo library and Files (Hearth is in
  the system's Files picker).
- Calls: audio and video over LiveKit (2.20.1), end-to-end encrypted with
  the call's key, shown as the phone's own calls (CallKit) with
  mute, speaker, video and switch camera; a group's call shows the others
  in a grid of four a page (whoever speaks on the first); Reconnecting
  while the connection is mended or nothing has come in for a few
  seconds. A ring stops after 45 s, or at once when the call is answered
  or declined on another device or is over (the push, or the live
  stream while the app runs). Calls ring a closed app: the
  VoIP token goes to Hearth after each sign-in (register_push, with the
  build's APNs environment), and each VoIP push, read by the core
  (call_push), is reported to CallKit at once.
- Meetings: a meeting's link (https://<Hearth>/meet/<token>) opens in
  Talk (a universal link: Hearth's apple-app-site-association names Talk
  for /meet/; the Talk App ID needs the Associated Domains capability for
  a signed build) and is joined there, as oneself on Talk's own server or
  as a guest under a typed name, through the lobby; the call (LiveKit, no
  end-to-end key, as on the web), the meeting's chat over the call's data
  channel, and for those who let people in: who waits (Admit, Deny,
  Admit all), Let people in directly, End for everyone.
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

Maestro flows (`flows/maestro/*-ios.yaml`, `*-android.yaml`) drive the
apps as a person does against the stand-in, with screenshots of each
step: `ci/apple/maestro.sh` on an iPhone simulator (the apple workflow's
maestro job, artifact apple-maestro) and `ci/lanes/android.sh maestro` on
a phone emulator (the android workflow's maestro job, artifact
android-maestro). Each flow gets the stand-in's address as ORIGIN and
STANDIN.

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
  the app's Google Play build (`hearth.distribution=play`: no in-app
  updater, no REQUEST_INSTALL_PACKAGES, checked in the AAB) is also
  uploaded as an AAB to a Google Play track as a draft.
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
