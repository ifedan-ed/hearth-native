# The Apple apps

Hearth and Hearth Talk for iPhone, iPad and Mac: what each screen does
and how it is built and tested, beside their code (moved from the README
on 2026-12-13).

## The Apple app

One SwiftUI app for iPhone, iPad and Mac (a Mac app, not Catalyst), for
iOS 26 and macOS 26, Swift 6 with strict concurrency. Hearth Desktop for
the Mac, which keeps a folder in sync, is another app (Desktop/, DesktopKit/;
docs/plans/desktop.md).

    apple/project.yml         the Xcode project, for XcodeGen
    apple/Config/             Hearth.xcconfig (Hearth's address, the app's
                              groups), CI.xcconfig (ad hoc test builds)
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
                              formatting, colours; ShareKit, without the
                              core, is what the share sheets take in
    apple/HearthUITests/      the UI flows, screenshots and speed budgets
    apple/Talk/               Hearth Talk (below)
    apple/TalkShare/          Hearth Talk in the share sheet (an extension)
    apple/TalkBroadcast/      a call's shared screen (an extension)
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
  Summary as a sheet (a dialog on iPad and the Mac), the chat following
  the answer only while the person is at its end (within 40 points, the
  web's rule; any move up stops it until Jump to latest or the end), sources as chips
  that open the file, result cards (pages in a web view with no network
  and nothing kept), proposals, attach from Files, Photos, the camera
  (Take photo), a scan (Scan document: its pages as pictures) or the
  device, the model, Stop, Answer again; Edit, Branch from here and the arrows
  between versions and answers, Save as, Read aloud, the chats' folders,
  projects, search, archive and sharing, as on Android; Settings >
  Copilot as the web's. On iPhone and iPad a finished
  answer and each question are selectable in place with the system's
  handles and menu (Copy, Select All, Look Up, Translate, Share).
  An offline chat keeps its saved messages and offers Retry. The history
  list has its own Retry. Pressing Return follows the Send button and
  keeps the draft while a file uploads or another question is queued.
  Tap Unsent to recover a refused question without losing newer text.
- Notes (native): the lists follow Hearth live while on screen with the
  app in front. The list as Apple Notes shows it (the folder's name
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
  removed on delete, sign-out and wipe. A list refresh keeps a note
  out of Spotlight while its deletion is under way. If the delete
  fails, Spotlight follows the copy still on the device.
- Talk and the Library are Hearth's web pages in the app's own bar (the
  page leaves out its header), kept loaded for the session. Office
  documents and books open full screen in one Hearth page the app
  keeps ready on Wi-Fi, readied for the documents Files shows.
  Back and Done wait for Office to confirm the last edit. If a save
  fails, retry or cancel to keep the document open. A memory warning
  can release the idle page on iPhone and iPad. Another link
  opened meanwhile saves and closes the editor, a PDF or a web sheet,
  then shows; if the save fails it waits. Pull to refresh is off in Office and on
  shared links to avoid reloading an editor during a change.
- Close a PDF with its Close button. The app waits for the last edit,
  including consent to change a signed form. If a save or a write to
  the upload queue fails, retry or cancel to keep the PDF open.
  Discard closes it and may lose changes.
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
  Hearth's PDF page. Annotate's checkmark menu places a black tick,
  cross or dot in a printed box. A tick on an interactive checkbox
  toggles its value. Delete annotation stays visible as the tools
  scroll. Sign finishes the current text field, waits for the edits
  to upload and keeps the signed copy open at the same page. On Mac
  the reader fits the current window, with Close, Contents, Search,
  Annotate and More above the pages. Contents appears when the PDF
  has an outline.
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
  Hearth; pull to refresh. While the app is in front a folder on screen
  follows Hearth live: a folder or file made, renamed or deleted on the
  web or another device shows within a moment, and what changed while
  the app was behind or offline shows at its return.
- Sort (the toolbar's menu): name, date modified, size or kind,
  ascending or descending, folders first (on by default) or mixed; kept
  on the device, Recent with its own (newest first). Search and the
  places follow it.
- Swipes on every row: towards the end, make available offline or remove
  the download; towards the start, add to or remove from favourites.
- Places: My files, Recent, Favourites, Shared with you (Add to My
  files), Shared by you, Links, Offline and Trash: the sidebar on iPad
  and Mac, a menu in the bar of the Files tab on phones.
- When your account has Spaces, its button in Files opens the signed-in
  Spaces page. Readers can open approved documents in libraries that
  have no Files folder. This requires a connection.
- Trash: what was deleted, as Hearth lists it (newest first, with the
  folder each was in); Restore puts one back where it was, Delete forever
  and Empty Trash are asked once; from a row's menu or its swipes.
- Search: names on the device as you type, then Hearth's results.
- Each item's menu (beside the row and on a long press or right click):
  open in Quick Look (books in Hearth's reader), share, favourite, make
  available offline, save to Files (Download on the Mac), copy, rename,
  move, delete (Copy and Move pick a folder, starting in the item's own;
  a copy beside its original is named "<name> copy"). Rename selects the
  name up to the last extension. You can edit the extension too. Folders
  and dotfiles start fully selected. Favourites are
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
  one; changes made offline that Hearth refused. A cancelled one stops at
  once, in every process and session, and never comes back; a waiting one
  says for what. A photo or video the
  system gives no name gets "Photo" or "Video" and its date. In front the core sends transfers itself
  (a step a background session had not started is taken back); in the background a
  background URLSession sends them (a large upload's chunks several at a
  time, one Hearth could not take started again by the system after its
  wait), also when the app is closed, and a background refresh catches up
  kept files.
- Changes made offline are applied at once and sent when Hearth answers.
  A folder made offline whose name Hearth has by then is the same folder
  when Hearth's is a folder; when a file has the name, it is made as
  "Name (2)" (or the next number free), with what was put in it.
- The Files app (iPhone and iPad): Hearth is a location there, read from
  the app's store and kept current (a folder Hearth changed while the
  Hearth app shows it is signalled to the Files app at once); opening, adding, editing, renaming,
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
- The icon held on the Home Screen (iPhone and iPad): Upload files,
  Upload photos, Scan and the newest file; Hearth Talk's New chat and the
  three newest chats (their names stay out while the phone never shows
  what notifications say). The fixed items are in each app's Info.plist,
  the rest HomeMenu's and TalkHomeMenu's, through
  SharedUI/HomeScreenMenu.swift; signing out removes them.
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
- Updates come from the App Store only: no build has an updater or an
  install link (docs/decisions.md, "The stores update the apps").
- Links: Hearth's links open in the app (Associated Domains, the host from
  `Hearth.xcconfig`): `/files` and `/files/all/<path>` open that folder,
  `/s/<token>` shows the public link's page in a web view, the mailed
  sign-in link signs in, and `/reader` and `/files/library` open the
  Library or reader. Hearth Talk handles `/talk`. Calendar, `/files/spaces`
  and `/files/id/<id>` open in a web view signed in with a one-time web
  ticket. An in-app link to a Spaces library keeps its selected document
  and review version. Published Spaces pages and Mail stay in the browser.
  The app's own scheme takes the same paths (`hearth:///files/all/Documents`).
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
`HEARTH_TEST_NOTIFICATION=<path>` (a notification with that link, shown
by the system some seconds after the start),
`HEARTH_TEST_UPLOAD=1` (New offers a test file, as a picked one),
`HEARTH_TEST_TRANSFERS=background` (every transfer through the
background session), `HEARTH_TEST_TRANSFER_BUDGET=1` (the transfer
budgets at start). The app keeps the stand-in's address in the App
Group in test builds, so its extensions use it too.

## Hearth Talk (Apple)

An active chat reports a read through the newest numbered bubble
visible between its bars. The collection view checks the exposed
height after layout and scrolling. A sheet pauses read receipts.
Returning from a full-screen viewer or call reconnects the retained
chat to live events, keeping its draft within the same account.

Chats and calls in an app of their own (com.danvics.hearth.talk), for
iPhone and iPad, over the same core. One sign-in for both: with Hearth on
the device, Talk offers "Continue with Hearth"; Hearth asks to allow it
and leaves a one-time code and its server in a Keychain group only the
two apps hold (no link carries them), and Talk, which takes an answer
only to a request it has just made while signed out, exchanges the code
for a session of its own (in its own Keychain group; it never reads
Hearth's). Talk's sign-out ends only Talk's
session; Hearth's ends both. Without Hearth, Talk has the same Server
and sign-in screens. The apps share no App Group: Talk's settings and data
("Talk") stay in its own container, and its own App Group holds only what
waits in the share sheet's box (below).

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
  search); Saved Messages (the encrypted Note to self on the web) under
  New chat; New chat with someone on the Hearth and New group, each with
  the kind (Encrypted, or Standard, which Hearth can read: an open lock
  beside its name in the list and the header; with one person there may
  be one chat of each kind, and the Encrypted one then has a closed lock
  in the list). On iPad the selected chat keeps the list's text colours
  on its shaded background. Copy, Forward and Delete keep their full
  names for VoiceOver even when only their icons fit.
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
  one bar above the keyboard for Attach, the message, Stickers, Camera
  and the microphone (held to record) or Send. At accessibility text
  sizes on a narrow screen, Stickers sits above Attach and Camera above
  the microphone, leaving the full middle of the bar for the message.
- Attach: recent photos, Camera, Photo library and Files (Hearth is in
  the system's Files picker). One that cannot be read is said.
- Hearth Talk in the share sheet of any app (apple/TalkShare): words, a
  link, photos, videos and files, one or several. The extension has no
  core, session or keys: it moves the items into a box in Talk's App Group
  (ShareKit's ShareBox) and posts a notification, whose tap opens Talk
  (iOS lets no share extension open its app); without it, they wait until
  Talk is next opened. Talk then shows Send to (SendToView): the chats
  with their search; the one chosen opens with the words in its field, to
  be sent by the person; files are asked about once, then go as attached
  ones do (25 MB at most). Signed out, the share waits through the
  sign-in. Each copy is deleted once sent or cancelled.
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
  The first ring owns the system call screen until it is answered,
  dismissed or ends. A second ring cannot change whom Answer connects
  to. CallKit actions apply only to their own call. If Hang up comes
  before the call ticket, the late ticket is returned with no media.
  CallDesk (TalkKit) holds the one call and decides what each push,
  button and CallKit action means; Calls.swift only hands it on. Every
  VoIP push is reported: against the call held, which shows nothing, or
  with none held as a call over at once. Answer and start are fulfilled
  at once and the call joins meanwhile, because CallKit activates the
  audio session only after that. CallSound holds LiveKit's audio engine
  off until then (CallAudio, as LiveKit's README asks with CallKit),
  tries a failed start once more, and activates the session itself when
  CallKit has not after 4 s. A call never ends for want of sound, a
  microphone or a camera: its screen says what is missing, with Try
  again or Allow. A call that could not connect stays with Try again.
  The microphone is asked for once signed in, before a first call.
  A call nobody answered is a missed call in the phone's Recents and a
  notification; Recents calls the chat back. An ordinary phone call can
  hold this one. The screen goes dark at the ear and stays lit
  otherwise. A chat with a call going on offers Join at its top, also
  when opened by the Hearth app's hearthtalk:///talk/r/<id> link.
- Share screen in a call shares this phone's screen, over any app, as the
  web's does (1080p at 15 frames a second, the call's encryption). The
  system's broadcast sheet asks each time and runs the broadcast extension
  (apple/TalkBroadcast, LiveKit's LKSampleHandler), which passes the
  pictures to Talk through a socket in Talk's App Group; Talk publishes
  them (Platform/ScreenShare.swift). The extension has no session or key.
  The call says Sharing your screen, with Stop sharing; over other apps the
  system shows its own sign, which also stops it. It ends with the call, on
  hold, and on a move to or from a breakout room too. The phone's own sound
  is not shared. Meetings from a link have no Share screen. iOS 27's own
  capture (ScreenCaptureKit) is not used. A simulator has no broadcast: the
  sheet, the extension and the picture are tried on a phone.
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
  Every selected mode must run a case. The job lists test timeouts
  even when the runner restarts. On iPad the keyboard checks
  look for visible software keys, excluding a remaining accessory bar.
  The check for two direct chats with one person resets the stand-in
  before sign-in and at teardown and scrolls the list in its own pane.
  The live matrix has a separate job with its own temporary account.

Maestro flows (`flows/maestro/*-ios.yaml`, `*-android.yaml`) drive the
apps as a person does against the stand-in, with screenshots of each
step: `ci/apple/maestro.sh` on an iPhone simulator (the apple workflow's
maestro job, artifact apple-maestro) and `ci/lanes/android.sh maestro` on
a phone emulator (the android workflow's maestro job, artifact
android-maestro). Each flow gets the stand-in's address as ORIGIN and
STANDIN.
