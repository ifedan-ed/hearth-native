# Development

The repository's layout, the shared core, the design tokens, building
and testing, and the live walk. The apps have pages of their own:
[Android](android.md) and [Apple](apple.md).

## Layout

    core/       hearth-core, the Rust library (a Cargo workspace)
    apple/      the Apple app (iPhone, iPad, Mac)
    android/    the Android apps: Hearth (app/), Hearth Talk (talk/) and
                the library both use (shared/: the core, sign-in, theme)
    desktop/    Hearth Desktop: linux/ (GTK 4 and libadwaita, with its
                Flatpak in linux/flatpak), windows/ (WinUI 3, MSIX);
                the Mac's is in apple/ (Desktop, DesktopKit). HEARTH_SYNC_REV
                pins the sync service (hearth-sync) the apps run
    ci/         the scripts every build machine runs
    fastlane/   the release lanes (fastlane)
    flows/      UI flows shared by the phone apps (Maestro)
    design/     the colours and sizes, icons and Talk's sample pictures
    tools/      scripts that make icons and test data
    docs/       design notes and decisions

## Checking a build copy

The public-check job reads the complete history of every branch.
It scans for secrets with Gitleaks, then checks commit messages and
identities, all file and folder names, and each distinct text file.
A file that occurs in many commits only needs one content check.
All its paths still matter. The exact approved line of a network
address test is recognised only in that test file. The rest of the
file is checked in full. A missing input or failed scan fails the job.

Run `python3 -I ci/test_check_history.py` with Git and grep to check
these rules against small temporary repositories.

## The core

| Crate | Job |
| --- | --- |
| hearth-core-api | Hearth's HTTP API. Its types and calls are generated at build time from Hearth's OpenAPI document (`core/api/openapi.json`, for the operations listed in `core/api/operations.txt`); unknown members and enum values in answers are read past, so an installed app keeps working with a newer server; files' bytes (uploads, chunks, downloads, ranges) go on a client of their own over HTTP/1.1, one connection per request in flight, while calls and the event stream use HTTP/2; the account's one live connection (`live.rs`: `GET /events` opened while the app is in front, again after a drop with waits from 1 s to 30 s and at once when the network comes back, every opening told to its subscribers as Resumed so they read again what they show) shared by the bell, Tasks, the Copilot's watch, an open note, Files' folders and the Notes lists on screen and Android's contacts and calendars (Hearth Talk keeps its own); a call the server's front answers for it while Hearth restarts (a 502, 503 or 504 page) is sent again for about 15 seconds before it fails |
| hearth-core-store | The offline database: one SQLite file per account, WAL mode, forward-only migrations; a cache of what is on the server; folder pages, lists and searches in any of Files' sorts (name, date modified, size, kind; either way; folders first or mixed), each an index range; the person's settings on the device |
| hearth-core-session | Signing in (password, authenticator code, backup code, passkey, a mailed code and its link, a code from the Hearth app that signs Hearth Talk in on the same device), staying signed in, one-time tickets that sign a web screen in, connecting the device for sync with Hearth's device grant, and the app password of the system's contacts and calendars account (or of an Apple configuration profile), checked and revoked |
| hearth-core-transfers | Uploads and downloads that go on when the app is closed: each step committed before the next; a download above 10 MiB as ranges, four at a time (by the core or as the platform's background steps), written into place and resumed range by range, a smaller one from where it stopped (either from the start if the file changed on Hearth; one stream from a Hearth without ranges, said in the app's transfer log); one PUT up to 10 MiB, Hearth's chunked upload above, four chunks at a time (three transfers at a time, so at most twelve chunks or ranges in flight, each on its own HTTP/1.1 connection); after any stop (Hearth restarting, the network changing, the app closed) Hearth is asked which chunks it kept and only the rest are sent; a download into another place is one of its own, and one transfer's error never holds the others back; progress and speed as bytes move; sent by the core itself or handed to the platform's background transfer as complete requests; every write carries the condition the person's view had (If-Match, or no overwrite for a new name), and a file changed on Hearth meanwhile becomes a conflict to settle (keep both, named as the web names a copy: `name (2).ext`; replace; discard) |
| hearth-core-files | Files on the device: folders from the cache, listed again with Hearth's validator (a 304 when unchanged); make, rename, move, delete and favourite, queued while offline and sent in order; copies made on Hearth and Hearth's trash (listed, an item put back or deleted for good, emptied), which need Hearth; favourites, recent, shared with and by one, links, search on the device (names) and on Hearth; sharing with Hearth's roles; opening (a copy is named by a plain form of the file's name, never by a path), keeping files and folders offline and catching up (on Wi-Fi only if chosen), removing every download; an edit made on the device kept in a file of its own until Hearth has it, whatever happens to the copy meanwhile; the sort kept per device (one for Recent, one for the rest); thumbnails; the cache's change numbers for the system's file browsers |
| hearth-core-dav | Contacts, calendars and tasks over CardDAV and CalDAV for the system's own stores: the client (address books and calendars, changes since a sync token, multiget, writes conditioned on the ETag), vCard and iCalendar read into the fields an address book or calendar holds and written back without losing what they do not hold, and the two-way sync of a collection (the device's changes up, a refused write merged three ways and sent again, Hearth's changes down, kept in one transaction once the platform has stored them; a sync cut short after its writes still tells the platform where they went, a write whose answer was lost is found again under its UID, and a row edited during the sync is never overwritten: its edit is merged at the next) |
| hearth-core-notes | Notes on the device: notebooks, sections and pages cached; the page's document as Hearth stores it (ProseMirror's JSON) and its co-editing state as the web keeps it (Yjs, through yrs), so edits made on the device are Yjs updates that merge with the web's; the flat lines the native editors draw, converted both ways without loss; edits made offline kept and merged when Hearth answers; search on the device; tags (a page's own list and the #tags in its text, found by the web's rule), put on and taken off offline too, every tag with its count, a tag's pages, a tag renamed on every page; notebooks and sections made, renamed, moved and deleted, offline too (placeholders until Hearth makes them, then Hearth's ids everywhere at once); Hearth's ink files (the outlines drawn as the web draws them), each save merged by stroke and written only over the version it merged with, a drawing made offline kept and sent later; Undo and Redo of the person's own steps (history.rs: another's change carried back through the steps, a step it touches dropped with the older ones); paste (the clipboard asked of Hearth's reader when it may hold a table or Markdown, formatted HTML read by the web editor's rules, the lines fitted in at the caret). `tools/notes/fixtures.sh` makes the compatibility fixtures with the web editor's own libraries and checks the core's states with them |
| hearth-core-copilot | The Copilot on the device: a turn streamed from Hearth (its events read into steps, thoughts, words and results as the web reads them; words before a step are the model working, not the answer; failed steps never shown), the one live line and the Summary's timeline, citations numbered in reading order as Hearth numbers them, the answer's Markdown parsed into blocks (an open code fence, table row or emphasis held back until whole), result cards (figures, pages, files, presentations, reports, infographics, each one's line of state in the web's words) and proposals; a question edited, an answer given again or another model's, a branch from an earlier answer, and which version or answer a chat shows; the chats and conversations kept in the store for offline reading with their folders and shared links; the history's rename, pin, move, archive, share, search, folders and projects; files of the device uploaded and attached, pictures' previews; answers and made things saved to Files, their files for Download; an answer's words cut into pieces for Read aloud and each spoken by Hearth; the person's whole Copilot settings and voices; pages, pictures, slides and posters fetched once and read from the device after |
| hearth-core-tasks | Hearth's Tasks on the device: lists, sections and tasks kept in the store; the views (Today with Overdue, Upcoming by day, Important, All, a list by its sections, subtasks under their parents) and their counts worked out on the device; quick add with Hearth's reading of the line (dates, times, repeats, #list, /section, @label, p1 to p4), or the line as typed when offline for Hearth to read once sent; complete (a repeating task moves to its next day), change, move, delete and sections applied at once and sent in order through an outbox that survives the app stopping; a change refused by Hearth undone and said; Hearth's live events brought in while the app is in front |
| hearth-core-bell | Hearth's notifications on the device (the web's bell): Hearth's list kept in the store and replaced whole at every read, so what was read or deleted on the web or another device changes here and nothing stays because the device once had it; read one or all, delete one, clear all (up to the newest one listed, so one that arrives meanwhile is not deleted unseen) applied at once and sent in order through an outbox that survives the app stopping, a list read while changes wait having them applied over it (nothing deleted here comes back); Hearth's live events (`notification`, `notifications`) brought in while the app is in front; the unread count with the ones the list is too short to hold; which of the notifications the phone still shows are read or gone and should be taken off it; one dismissed on the phone read, also when the list does not hold it yet |
| hearth-core-reader | The Library and the reader on the device: the shelf (Continue reading, the person's shelves) and each opened book's state kept in the store and drawn from it first, then brought up to date; an EPUB chapter's text counted as the web counts it (UTF-16 offsets into the text of Hearth's clean HTML), so places and highlights are the same on the web and the apps; quotes (the words with what is around them) that carry a place between that text and the page Readium draws; places saved on the device at once and sent when Hearth answers; read aloud's pieces (the web's sentences, cut by Unicode's sentence rules) run chapter after chapter |
| hearth-crypt | Hearth's own crypto crate (Talk's and end-to-end folders' formats), kept as an unchanged copy of Hearth's `crypt/core` at the commit in `core/crates/crypt/HEARTH_REV`: refreshed only with `tools/crypt/sync.sh`, checked with `ci/crypt-check.sh` |
| hearth-core-talk | Hearth Talk on the device: the person's keys opened as the web opens them (a passkey's PRF output, or Hearth's sealed copy, or new keys) and kept in the platform's secret store; rooms, members, messages, reactions, read marks, typing and presence kept in the store with messages sealed as Hearth sends them (never their clear text) and room keys sealed under a device key; the chat list and pages opened and folded on reading; sends shown at once through an outbox that survives the app stopping and the network going, each sealed in the room's key generation (a new one made when due); files, photos, voice notes and comics sealed into the chat and opened from it (the web's older WebM voice notes repackaged as CAF for Apple's players, no decoding); Hearth's live event stream into the store; calls' keys sealed into the room and LiveKit's token from Hearth; Standard rooms (Hearth can read them): their messages (magic HRTC, byte for byte as Hearth writes them) read and sent unsealed with no keys, bots', the Copilot's and guests' messages shown under their names, polls with their votes counted from reactions; messages pinned for everyone in a chat (Hearth's list kept, each pinned message opened from it); threads (a root's count kept from pages and the stream, its replies read and sent under it); leaving a group; a chat's details (members, adding and taking out people, name, picture, its media from Hearth), mute kept by Hearth per person, finding words among the messages held, the Copilot's draft of a reply; a message's Markdown read into blocks both apps draw natively (CommonMark with tables, strikethrough and task lists as Hearth's docs/talk-markdown.md sets it for a chat: a typed line break is one, no raw HTML, no pictures, no Setext headings or link definitions; held to `crates/talk/testdata/markdown.json`) and its plain one-line version for the chat list, quotes and the pinned bar (held to the cases the web and the server share, `testdata/plaintext.json`); the links in a message's text (web, `www.`, mail and telephone addresses found by one set of rules for both apps, a long address drawn shortened in its middle, no mark read inside an address, nothing fetched); a call's whiteboard as the web's (Excalidraw's elements made, erased and merged by its rules in `board/draw.rs`, kept in the chat as a whiteboard document in `board/save.rs`); meetings by their link (the token read from it, the meeting, a guest's name, the lobby's knock, Admit, Deny, the door, End) |
| hearth-core-theme | The accent colours of an instance's primary colour, derived as the web derives them |
| hearth-core-pdf | PDFs with Hearth's PDF engine (projects/hearth-pdfcraft at `core/crates/pdf/ENGINE_REV`, the commit Hearth's server and web run): page sizes, each page's text with its glyphs' boxes, selection, search over every page with hits handed out in page order as they are found, comments (highlight, underline, ink, note, shapes, text boxes) and form fields read, added, deleted or filled as the server's edits make them, undo and redo until a save, the outline with its places, saved as an incremental update; what the PDF's security settings allow (filling and signing, comments, content changes), its empty signature fields and the one a press means, and why a signature placed there is refused, before anything is sent. The apps draw the pages with the platform's renderer |
| hearth-core-ffi | The UniFFI interface the apps call (Swift, Kotlin; C# through uniffi-bindgen-cs) |
| hearth-core-standin | A stand-in server with fixed data for the apps' UI tests and speed budgets; Talk with real keys and sealed messages (a direct chat with Ben, a group), its live event stream, Ben answering and calling on request (`/standin/talk/ring`, `/standin/talk/typing`, `/standin/talk/big` for 10,000 messages); Standard rooms with the Copilot answering "@Copilot" and `/standin/talk/bots` for a webhook's, a guest's, a poll's and a refusal's lines; pins, threads, messages to send later and leaving a group; a Talk meeting at `/meet/StandinMeetingToken_01` organised by demo, with its lobby (`/standin/talk/meeting` puts a guest in it or decides for those waiting); Notes with live co-editing as Hearth relays it (`/standin/notes/web-edit`, `/standin/notes/many`), notebooks and sections made, renamed, moved and deleted as Hearth answers, tags listed, put on, taken off and renamed on every page, pastes read as Hearth reads them (`/api/v1/notes/paste`, with a Markdown reader held to the vectors of Hearth's note syntax); the Copilot's chats kept as Hearth keeps them (a tree of questions' versions and answers, one branch shown) with their history (folders, projects, search, archive, sharing), a scripted answer streamed with its steps (`/standin/copilot` with `delay_ms` slows it; a question with "long" in it gets a long answer with every kind of block, "page", "chart", "presentation", "report" or "infographic" a result card, "mail" a proposal), attachments uploaded with their previews, answers saved, speech; Tasks (an Inbox, Errands with sections, Work with subtasks; quick add's words; `/standin/tasks/web-add`, `/standin/tasks/many`); Files' changes told to every event stream as Hearth's `files` event (any session's: the web's `s-demo` making a folder through the API shows in an app's folder by itself); `GET /standin/asked` also counts the event streams opened; the bell (three notifications, read, dismissed and cleared as Hearth does it, each change told to the event streams; `/standin/bell/web` does what the person does at the web's bell, `/standin/bell` lists what Hearth has); the Library with a small EPUB and PDF made from fixed text (`/Documents/Books`), one book half read and on a shelf; a form locked against changes (`/Documents/Locked form.pdf`, encrypted, filling and signing allowed) signed in its signature field as Hearth's PDF editor does (`sign_field`), the signing that draws on its page refused; a task or page asked for again under its Idempotency-Key is the one made before, and `/standin/lose` (`{"call": "POST /api/v1/tasks"}`) has the next such call done and its answer lost; a phone's push token goes over to the next person with the phone's key |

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

## Opening a Spaces document

The account's list of apps controls the Spaces entry in Files. Open
`/spaces` on demand. A reader of an approval library may have no mount
under `/files/spaces`. The latter address lists only the mounted libraries.
`/files/id/<id>` uses the signed-in Files page to locate and select the item.

An in-app link to `/spaces/<slug>/libraries/<id>` stays on the configured
Hearth. Preserve the encoded path, file, expectedFileId, expectedEtag
and fragment. The library viewer checks the grant for each read, including
an Office preview. Using the device's Files copy or a plain PDF or Office
link would lose the selected revision. Published pages under `/p/s/`
stay in the browser. The OS link registrations are unchanged.

`LinkRouterTest` and `LinkTests` cover routing. `AppModelTests` checks
an offline open with a local draft. `FilesFlowTest.spacesOpensOverFiles`
and `testPlacesAndSearch` exercise the entry with the stand-in. Its
page reports the destination. Check actual versions against Hearth with
the release checks in [release.md](release.md).

## Closing a document

The native PDF screen waits for field edits before it closes. Saving
the local bytes can succeed while adding them to the upload queue
fails. The next attempt must still queue those bytes. The stand-in
provides a signed form at `/standin/signed-form.pdf` to test consent,
cancel, retry and reopening the saved fields.

On a link that can show Office, Back waits for confirmation from the
editor. A link that arrives while a document is open asks it, once, to
save and close the same way (Android's LeaveAsk, `leaveAsked` in the
Apple AppModel) and opens when it has. If the document stays, for a
failed save or a question, the last incoming link waits. Signing out
clears that request. A public link can open a document without
changing the address, so it shares the editor's refresh policy.

## Paging Notes

The device list can change between a swipe and the next page. Read
the last displayed row again with the page to check the boundary.
If the order has changed, read the whole visible range together.
Keep rows being deleted out of that range until the result arrives.

## Design tokens

`design/tokens.json` holds the web's neutrals, status colours, corners and
type sizes (from Hearth's `web/src/styles.css`); `design/tokens.py`
generates `Tokens.swift` and `Tokens.kt` from it and checks they are
current (`design/tokens.py check [hearth checkout]`). Accents follow the
instance's colour and come from the core's `palette_of`.

## Pinned sources

Two parts come from repositories of their own, each at one commit: the PDF
engine, and Readium, the library that shows books. The builds read them
from `.engine/`, which is not in Git. In a clone of the public repository
they are tags, so fetch all tags and unpack what you need:

    git fetch --tags
    unpack() {   # unpack TAG-PREFIX FILE-WITH-THE-COMMIT FOLDER
      rev=$(cat "$2") && rm -rf ".engine/$3" && mkdir -p ".engine/$3" &&
      git archive "$1/$rev" | tar -x -C ".engine/$3" &&
      echo "$rev" > ".engine/$3/.engine-rev"
    }
    unpack pdf-engine      core/crates/pdf/ENGINE_REV  pdfcraft          # every build
    unpack readium-kotlin  android/READIUM_REV         readium-kotlin    # Android
    unpack readium-swift   apple/READIUM_REV           readium-swift     # iPhone and iPad

Unpack again when one of the three files changes. GitHub's jobs do the
same (`.github/actions`). `ci/pdf-engine.sh unpack` and
`ci/readium.sh unpack` are for a machine with checkouts of the three
repositories beside this one.

## Containers

Each lane is written for an image in `ci/images/`, which its first lines
name (`# image: native`). The lane runs inside the image and does not
start it:

    docker build -t hearth-native -f ci/images/native.Dockerfile ci/images
    docker run --rm -it -v "$PWD:/src" -w /src hearth-native ci/lanes/core.sh

For the Android emulator add `--device /dev/kvm`. A lane also runs without
a container on a machine with the same tools.

## Building and testing

The compiler is pinned in `core/rust-toolchain.toml` (Rust 1.100.0).
The native PDF flow tests (`PdfFlowTest` and `testPdf`) correct text,
mark printed boxes, erase a mark, sign from an active field on a form
and check that the reader stays on the signed page. The shared core's
`mark_box` writes one Fill & Sign stamp per printed mark. A tick on a
checkbox uses the form value instead. The tests read the saved file
through the stand-in server. The iOS Maestro PDF flows explicitly pass
`ci/apple/maestro-pdf.yaml` for the sheet over the full-screen reader.
The stand-in job prints the simulator driver's modal snapshot setting.
Even with that setting the iPhone 17 simulator's Maestro snapshot can
show only the reader behind the signing sheet. The locked-form flow
records the empty and filled pad, draws and taps Use by position, checks
the refusals and signing result, then verifies the saved field. Apple's
`testPdf` uses the pad, Clear and Use controls by identifier and checks
that a cleared signature cannot be submitted.

On Android, `PdfAgreementTest` also checks the actual pixels of the
three marks, a pen stroke and a text box. It deletes the dot and checks
the bitmap again after deletion and undo. See the one-page rendering
path in `docs/plans/pdf-native.md`.

For Files, `EntryTextTest` and `FilesModelTests` check the initial
selection in Rename. The device tests type a new name immediately and
check the resulting row with its original extension.

With the PDF engine in place ([Pinned sources](#pinned-sources)):

    cd core
    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --manifest-path pdf-parity/Cargo.toml       # PDF edits = the server's, byte for byte
    cargo test --profile budget -p hearth-core-pdf --features corpus --test budgets

The lanes, the scripts in `ci/lanes/`, run the same steps with pinned
tools ([Containers](#containers)):

    ci/lanes/core.sh              formatting, lints, tests, PDF parity and budgets, bindings, size budget
    ci/lanes/android.sh           the Android apps (android.md, Testing)
    ci/lanes/swift.sh             HearthKit, the Apple apps' logic, on Linux
    ci/lanes/desktop-linux.sh     Hearth Desktop for Linux
    ci/lanes/desktop-swift.sh     Hearth Desktop for the Mac, below its views
    ci/lanes/desktop-e2e-build.sh the programs of the desktop's end-to-end test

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

    HN_TRANSFER_MEASURE=1 ci/lanes/core.sh quick

times four chunks up, four ranges down and one stream down at 20 and
150 ms round trips (a local server behind a proxy that delays every
byte), for HTTP/1.1 and HTTP/2 with small and large windows, into
`.work/out/transfer-measure.txt`. Against a real Hearth (a measuring
rig), the core's own sender up and down, once per transport:

    HN_BENCH_ORIGIN=https://host:port HN_BENCH_USER=... HN_BENCH_PASSWORD=... \
      HN_BENCH_CA=root.crt HN_BENCH_MB=300 HN_BENCH_TRANSPORTS="h1 h2-default h2-big" \
      cargo test -p hearth-core-transfers --release -- --ignored --nocapture measure_against_a_real_hearth

## Hearth Desktop end to end

The desktop apps' shared crate against the real sync service and a
throwaway Hearth (core/crates/desktop/tests/live.rs): two computers sign
in through the browser grant (one refused first), sync both ways, keep
both versions of a conflict, pause and resume, lose their line to Hearth
and get it back, and sign out. A lane's container has no Docker, so the
programs are built by a lane and run on a machine that has it:

    ci/lanes/desktop-e2e-build.sh     # e2e/live, e2e/hearth-desktop
    # beside them: Hearth's server built from its main (go build ./cmd/hearth)
    # and hearth-sync at desktop/HEARTH_SYNC_REV (cargo build --release -p hearth-sync-cli)
    ci/desktop-e2e/run.sh HEARTH POSTGRES_CONF HEARTH_SYNC LIVE WORK OUT

run.sh starts Postgres and Valkey containers, the server behind the
test's relay (its PUBLIC_URL), one temporary account, and removes all of
it after; OUT gets the service's own lines (service-lines.jsonl) and each
device's service log.

On the Mac the app itself is run, by hand and on GitHub's runners (the
workflow desktop-mac): ci/apple/desktop-live.sh signs it in through its
window, with hearth-sync as the other device, and goes through files both
ways, a pause, a conflict, Quit, Sign Out, and the disk image installed
and deleted again. Its pictures: ci/apple-shots.sh RUN. Without a Mac,
`ci/lanes/desktop-swift.sh` tests what lies below the views.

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

## Talk read receipts

After the event stream's hello, the core refreshes the list and calls
`stream_resumed`. The open chat fetches its latest page. A bubble
qualifies when half its height, or half the available height for a
tall message, is visible between the bars. Both apps retry twice
while that bubble stays visible, then wait for a new stream.

The core's stand-in tests stop and restart the stream with two missed
messages and verify partial reads before sending a reply. Android's
`VisibleReceiptTest` and Apple's `VisibleReceiptTests` exercise retries.
Android's `VisibleBubbleTest` mounts the chat with a pending send,
scrolls away and back and checks the search overlay.

## Talk's live check

The phone clients reject plans that give them no work. Each call must
reach its running clock. The Android lane also requires the notification
before the closed-app test starts. The iPhone live job keeps the system
call actions and failures in `logs/call-service.txt` alongside the app
log. Check that file against the app's End request and CallKit's End
action when an outgoing call closes early.

Calls and messages between real clients on a real Hearth: Hearth Talk on
an Android emulator (`LiveTalkMatrix`, the Android lane's `live` step
with `HN_ONLY=talk-call`), Hearth Talk on an iPhone simulator
(`TalkLiveTests`, `ci/apple/talk-live.sh`, the apple workflow run by hand
with `talk_plan`) and the web in Chromium (Hearth's
`web/golive/talk-matrix.spec.ts`, run from the test machine by its
`scripts/golive-dell.sh`). They run on different machines, so they meet
on a clock: `ci/talk-live/plan.py MODE T0` writes the plan every client
reads (the scenarios, each step's time after T0, who does it), with
temporary accounts whose display names are Callq Ada (Android), Callq Cy
(iPhone), Callq Ben and Callq Dee (the web's two pages).

The scenarios, for each app with the web and for the two apps together:
a voice call with a mute and the web's camera turned on; a call the app
answers, with its network gone for 15 s and the app in the background
for 20 s; a video call with the other camera and the web's shared
screen; hang-up from each side; a group video call of three ended for
everyone; and messages both ways (text, a reply, an edit, a link and its
preview, voice notes, a transcript, read ticks, a notification while in
the background). GIFs and stickers use the stand-in. The app builds the
preview and the browser displays it.

    t0=$(( $(date +%s) + 3000 ))
    ci/talk-live/plan.py all $t0 > plan.json
    # Android: HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD, HN_ONLY=talk-call,
    #   HN_TALK_PLAN="$(cat plan.json)", HN_PUSH (google-services.json), then
    ci/lanes/android.sh live
    # iPhone: repository secrets HN_LIVE_ORIGIN, HN_TALKQ_USER, HN_TALKQ_PASSWORD
    #   set for the run and deleted after, then
    gh workflow run apple.yml -R Hearthsuite/hearth-native --ref <branch> -f talk_plan="$(cat plan.json)"
    # Web (Hearth's checkout): GOLIVE_B, GOLIVE_D, GOLIVE_PASSWORD, TALKQ_PLAN in a file, then
    scripts/golive-dell.sh https://<hearth> <file> talk-matrix.spec.ts --project desktop

The Android app gets the microphone and the camera as a person gives
them: asked for by its first call, and allowed then. An Answer button the
test cannot find on the ringing call is a failure.

`HN_ONLY=talk-pair` (the same `live` step, HN_LIVE_USER_B and
HN_LIVE_PASSWORD_B a second temporary account) needs no other client: the
person at the other end is a second core and LiveKit engine inside the
test (`LiveCallPair`), so each step asserts what they see. The app calls,
is answered and hangs up, and nothing rings there again though the call
button's place is touched; it answers and declines on the notification;
the other gives up, declines, and calls at the same moment. Three runs:
nothing allowed beforehand, no screen of Talk open (Decline, and a
headset's answer), and the microphone and the camera refused for good.

`HN_ONLY=talk-typing` checks "typing…" between three people: the app, Hearth's
own web page in Chromium beside the emulator (`ci/talk-live/typing-web.mjs`,
driven by the test) and a second phone's core, in a direct chat and a
group, Encrypted and Standard (`LiveTyping`). Each check is written with
its time to `typing-live-typing.txt` beside the screenshots: shown within
a second of the first key, gone as the message comes and about five
seconds after the last key, never one's own on one's other phone, nothing
from someone whose Typing setting is off. Three temporary accounts (HN_LIVE_USER, _USER_B,
_USER_C and their passwords), new for each run: the groups are written in
before the app has met anyone. On GitHub, the android workflow by hand
with `talk_typing`.

Every client prints one `callq {...}` JSON line per scenario: its steps
with their times, the call's line as it changed, Reconnecting (times and
seconds), the time to join, when it saw Call ended, and the media both
ways (the apps' debug and test builds log their figures every two
seconds: Android's log tag HearthCall, the iPhone's subsystem
com.danvics.hearth.talk, category figures). `ci/talk-live/report.py
plan.json <files>` joins them: the ring's way from one to the other, each
hang-up to Call ended at the other end, the network's return. The
simulator has no camera and gets no APNs pushes: the iPhone sends no
picture and its notification step is skipped.
