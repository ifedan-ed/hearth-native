# Native everything (plan)

Maintainer, 2026-12-01: "Fully native everything. PDF editors all things and
synced with web. You did it half assed." Talk, the Library and Notes
reached the apps as Hearth's web pages in the app's frame; that broke his
rule (docs/decisions.md, "What the apps hold"; AGENTS.md: SwiftUI and
Compose over one Rust core). This plan replaces every web place except
Office's editor, screen by screen, on iPhone, iPad and Mac (SwiftUI) and
Android (Compose), and says what the core and Hearth must add first.

## Where each ask stands (2026-12-03)

Every native ask of Maintainer's, with its state. Done: in a build he has.
Build 15: being built for it now. Next: the build after. Later: needs
Hearth's side first or is queued behind the above.

| Ask | State |
| --- | --- |
| Fully native, SwiftUI and Compose over one Rust core | Done for Files, Home, Settings, sign-in; Notes in build 15; Library, PDF and Copilot screens next. Office editing stays the editor's web view |
| Files: offline copies, favourites, sort, sharing, transfers | Done (build 14) |
| Hearth in the phone's Files app and every app's picker (File Provider, DocumentsProvider) | Done |
| No share target that imports files into Hearth | Build 15 (the share extension and Android's share target removed); reversed 2026-12-10: the share sheet offers Files or Note (decisions.md, "The share sheet: Files or Note") |
| Open in Hearth for office documents only (Maintainer, 2026-12-04: into a folder picked, then Office; decisions.md) | Build 16 (branch b16-office) |
| New document, spreadsheet, presentation and Typst document from New, opened in their editors; .typ files in the Typst editor | Build 16 (branch b16-office) |
| Contacts, Calendar, Tasks and Hearth Mail set up in the phone's own apps; Mail not in the app | Done |
| Server typed at sign-in, empty at first | Done |
| Talk out of the Hearth app; bar is Home, Files, Notes, Library | Build 15 (on branch polish-15) |
| Hearth Talk, an app of its own (chats, calls through the system's call screen) | Released: Hearth Talk 0.2.5 (14), 2026-12-17 (the APK and ad hoc IPA on Get the apps; Play and App Store builds uploaded, not submitted). Calls ring closed phones; a notification per chat for new messages |
| Push straight from Hearth to APNs and FCM, never Expo | Done (2026-12-17): Hearth's side, the core, APNs and FCM in Hearth and Talk |
| Apple-quality look (the build 14 critique, docs/plans/polish-15.md) | Build 15 |
| New as part of each screen's own bar, normal size, same place on every tab | Build 15 |
| Notes like Apple Notes (list by date, full-page editor, keyboard bar, checklists, tables, attachments) | Build 15 |
| Handwriting kept as ink, a finger draws, Saber quality | Build 15 (first version); judged on the phone, improved next |
| New Note and Quick Note; quick-capture inbox | Build 16 (branch b16-capture-scan): Quick capture (text, links with title and picture, photos, voice with on-device transcription) and the share sheet into Quick Notes, offline at once, filed by a swipe. A home-screen widget later |
| Siri, Spotlight and the Shortcuts app (New Note, Quick Note, Search Hearth, Open recent file, Scan document); notes and recent files in iOS search; Android app shortcuts | Build 16: all five in one App Shortcuts provider; notes and the recent and favourite files in Spotlight; Android: New note, Quick note, Scan, Search and the four newest recent files |
| Tasks natively in the Android app (quick add as Todoist's, Inbox, sections, offline); iPhone keeps Reminders | Next (build 16) |
| PDF: native reader, annotate, forms, sign, edit text, synced with the web | Next: the engine is in the core (same edits as the web, proven byte for byte); the screens are not started |
| Library as a main tab, kept fast | Done as a tab; its screens are still the web's |
| Library natively, the reader with read-aloud in the background | Next, after the PDF reader |
| Copilot as a button at the top with its native screen | Build 16: the button leads Home's, Files', Notes' and the Library's bars on Android and Apple; native chats, streaming, Summary and result cards over hearth-core-copilot |
| Scan, arrange, save as PDF made obvious | Build 16 (branch b16-capture-scan): the arrange grid (drag, rotate, crop, delete, add pages) above the save form, PDF by default, made by the core |
| Report a problem taken by Hearth | Done on Apple; Android next |
| Send to Matrix (a file or its link to a room) | Later: needs Hearth's side |
| Guest meeting links for calls | Later: needs Hearth's side |
| Mac, iPad and Android tablet | Kept working; their own polish (Mac table view, iPad grid) later |
| Passwords and AutoFill | Not in the apps (Maintainer, 2026-12-03) |
| Windows (WinUI) and Linux (GTK) apps | Later |

Rules for every part:

- Everything reads from the core's store first and draws at once (also
  offline), then syncs; nothing waits on the network to show.
- Office document editing stays the editor's web view (KeptOffice). No
  other web view remains in the apps, except a share link's public page.
- The four standards; label and control only; light, dark and the largest
  text on every screen, pictured and looked at; speed budgets as tests.
- A failing test first for every bug Maintainer reports.

## 0. Two apps and the frame

Maintainer (2026-12-01, approved; "build it!!" for the second app): two
native apps.

- Hearth: Home, Files, Notes, Library (with the PDF reader and editor),
  Copilot. Phones' bar: Home, Files, Notes, Library; the Library stays a
  main tab (Maintainer "loves it": keep it fast). Copilot is a button at the
  top of Home, Files, Notes and the Library (the bar's leading side; the
  account's button stays trailing), opening the native Copilot chat
  (section 7). Tablets: the same button in the detail's bar; the
  sidebar lists Home, Files' places, Notes, Library.
- Hearth Talk (section 1): chats and calls in an app of its own, with
  CallKit and ConnectionService, VoIP push (PushKit on Apple, a
  high-priority FCM data message on Android, straight from Hearth as all
  push is) and its own badge. Web Talk stays as it is.
- One sign-in for both: the session and the server kept where both apps
  read them (Apple: the shared keychain group and the App Group, which
  Talk's app joins; Android: one system account of Hearth's type whose
  token both apps read through AccountManager, both apps signed with the
  same key). Signing out in one signs out both. Each app shows the
  other's place as a button that opens it (or its store page).
- Talk is out of Hearth's app now, not when Hearth Talk ships (Maintainer,
  2026-12-03, branch polish-15): no Talk tab or sidebar place and no Talk
  web view in Hearth, on both platforms. A Talk link (and a chat's
  notification) Hearth is given opens Hearth Talk at that chat (Apple:
  its "hearthtalk:" scheme; Android: its package,
  com.danvics.hearth.talk, with the link as the intent's data); when it
  is not installed, a small "Get Hearth Talk" sheet whose Get the apps
  opens Hearth's Get the apps page (/admin/apps, an administrator's page
  today). Copilot's header button waits for the native Copilot
  (section 7); build 15 has none.
- Mail is not in either app: phones use their own Mail app over Hearth
  Mail's ActiveSync (the profile's Mail payload); Mail stays on the web.
- New (the round button): New note, Quick capture, New text file, Scan,
  folder, photos, files (Quick capture also in Notes' bar, 2026-12-10);
  in the Library, Add books. In Hearth Talk: a new chat.

## 1. Hearth Talk, an app of its own (first)

A second app in this repository (apple/Talk, android/talk), over the same
Rust core (the Talk crate below; Files' crates not linked into it), its
own bundle identifiers (com.danvics.hearth.talk), icon, App Store and
Play listings, push and call entitlements. Hearth's Talk is end-to-end
encrypted with one key per person (Hearth's docs/plans/talk.md,
internal/e2ee: X-Wing wrapping, Ed25519 signing, the person's key opened
by their passkey or Hearth's sealed copy). The app must do what the
web's crypto does, in the core, once for both platforms.

Core (crates/talk, new):
- The person's key: unlocked through talk-unlock / talk-prf-wrap /
  talk-keys exactly as the web does; kept in the platform's secret store
  (Keychain, the sealed file), never on disk in the clear.
- Rooms, members, messages, reactions, read marks, typing, presence:
  talk-rooms, talk-room, talk-messages, talk-send, talk-read,
  talk-typing, talk-presence, talk-favourite; decrypted in the core and
  kept in the store (tables talk_rooms, talk_messages with the clear text
  only in the encrypted store or not at all: decided with the crypto
  review), paged like folders.
- The event stream (Hearth's /events, already used for files): new
  messages, edits, reactions, typing, calls; the store updated, the
  observer told (one callback per room changed).
- Attachments: talk-put-attachment / talk-attachment through the core's
  transfers (sealed stream), thumbnails cached; photos, files, voice
  notes (in the format the web's voice notes use).
- Calls: talk-call-start / -join / -key / -decline over LiveKit (the
  platforms' LiveKit SDKs), with CallKit and ConnectionService; the room
  key from the core.

Screens:
- Chat list: photo, name, last message (decrypted, one line), time,
  unread count, pinned on top (talk-favourite), muted mark; search;
  swipe to pin, mute, mark read. Opens from the cache at once.
- Chat: bubbles (own on the accent, others on the fill), ticks (sent,
  delivered, read: talk-read marks), day separators, replies quoted in
  the bubble; swipe a bubble to reply; long press: react, reply, copy,
  forward, delete for me / everyone (where Hearth allows); images and
  files inline; voice notes with a waveform; xkcd and GIF stickers
  (talk-xkcd, talk-sticker) shown inline, a tap opens them full screen
  and a tap there closes (Maintainer: "tap closes it"; check xkcd works at
  all). One bottom bar: attach, the field, camera, voice (hold to
  record) or send; the keyboard never hides the field (the web's jump
  goes away with the web view). The call button in the bar.
- No threads in the app (talk-thread stays on the web).
- Copilot in a chat: the web's talk-copilot / talk-copilot-ask; the
  invite-then-send crash Maintainer met is reproduced first as a test.

Bugs from Maintainer's testing, failing tests first: starting a call crashed
the app; inviting Copilot then sending crashed the app (both in the web
place today: their native screens get tests from the start; the web
place's crash is reproduced in the UI tests and fixed if the native
screens are not shipped first).

- Guest meeting links: a call can be shared as a link anyone opens in a
  browser with no account (Hearth's side: a guest join page over the
  LiveKit room, the link's lifetime, the host letting guests in); the
  app makes and shares the link from the call button's menu.
- Calls arrive as the system's own call screen (CallKit,
  ConnectionService), ring when the app is closed (VoIP push), and show
  in the phone's recent calls.

Budgets: chat list from cache 100 ms after the app opens; a chat's last 50
messages 100 ms; send to the bubble shown 16 ms (optimistic); scroll at
the display's frame rate with 10,000 messages.

## 2. PDF (first, with Talk)

The engine is Hearth's PdfCraft fork (Rust, projects/hearth-pdfcraft):
the same code the web runs as WebAssembly, so an edit on the phone and on
the web is the same edit.

Core: link the engine as a crate (crates/pdf) behind UniFFI: open, page
count, render a page (to a bitmap the platform draws, tiles for zoom),
text layer (selection, search), annotations (highlight, underline, ink,
note, shapes), form fields (read, fill), signatures (drawn or typed, with
the legal record of docs/signing-legal.md), text edit (the engine's
replace-in-place), save (incremental where the engine can).
Rendering: PDFKit (Apple) and PdfRenderer (Android) draw faster than a
Rust rasteriser on the device; the plan is the platform's renderer for
pages and the engine for everything that changes the file, with a test
that both agree page by page (sizes, text positions) on a corpus.

Sync: a saved PDF goes up through the core's conditional upload (the
edit's base etag; a conflict is the core's conflict, never an overwrite),
so the web opens the same bytes. Annotations Hearth keeps outside the
file (the web's highlights) are read and written through Hearth's API so
both see them.

Screens: the reader (pages, thumbnails, outline, search with hits listed,
page jump); the annotate bar (pen, highlighter, text, shapes, eraser,
undo); forms (fields tappable, the keyboard's next/previous); sign (draw
or type, place, the record); edit text (tap a line, edit, the engine
reflows that run). Budgets: first page drawn 200 ms from the cache;
page turn 16 ms; search over 500 pages listed as found.

## 3. Library and the reader

Maintainer: "keep it fast". Measured before and after against the web place
today (time to the shelf, a book opened, a page jump, a search): never
slower.

- Shelf from the core's store (the reader's books, progress, covers
  cached), Add books, collections; continue reading on top.
- PDF books: the reader of section 2. EPUB: Readium (Swift and Kotlin
  toolkits), the reading position as a locator Hearth already keeps, so
  web and app continue each other.
- Highlights and notes synced both ways (the reader's API).
- Read aloud: the system's speech (AVSpeechSynthesizer, TextToSpeech)
  with background audio and the lock screen's controls (now playing),
  continuing through pages and chapters.
- Books kept offline (the core's pins), the shelf marking them.

## 4. Notes

Hearth's Notes are OneNote-style (notebooks, sections, pages; the web's
ProseMirror documents, docs/notes-v2.md). Native editor: the document
model in the core (the page's JSON as Hearth stores it, edits as steps so
two devices merge as the web's collaboration does), drawn with
TextKit 2 (Apple) and Compose's text with spans (Android); checklists,
headings, lists, images, links between pages; ink pages later. Cached,
edited offline, synced (conflicts merged by steps). New note from New.

Quick capture: an inbox notebook section the app files into later. One
tap (New's or Notes' Quick capture, a home-screen widget, the share
sheet's Note from any app) takes text, photos, links (with their title and picture) and
voice (recorded, kept with the system's transcription); each lands as a
page in the inbox at once (offline too) and is moved into a notebook
later with one gesture.

## 5. Scan

Scan, arrange (reorder, rotate, crop, delete pages: a grid), then save as
PDF made obvious: the save sheet opens on PDF with the pages' grid above
it (Maintainer: "make scan, arrange, save as PDF obvious").

## 6. Settings: Report a problem

Done in build 13 on Apple (no log on screen, one Report a problem, a
short line only on a real failure). Next: Hearth takes the report itself
(a new POST /api/v1/apps/reports in Hearth, kept for the admin, with the
app's version and the device's kind; never names or contents), and
Android gets the same row.

## 7. Copilot

Native chat over Hearth's Copilot API (copilot-* operations): streaming
answers drawn as they come, sources as chips that open the file in the
app, the conversation list, files attached from Files. The button at the
top of the main screens (section 0).

The working display matches the web's (Hearth 7b875faa, copilot-parity;
Hearth's decisions.md 2026-12-02, "No workings in the Copilot's chat";
Maintainer: "same for copilot"):
- While an answer is written: one line under the question, three small
  dots (the moving one in the accent; still with reduced motion), the
  running step's own words (the stream's step label; "Thinking" while
  the model thinks), one line, a chevron; it changes in place. Tapping it
  opens the Summary.
- Summary: a sheet on phones, a dialog on tablets and the Mac, "Summary"
  and Close; a timeline of the steps that did not fail (an icon by kind:
  globe for web, PubMed, arXiv, preprints and papers; search; mail;
  calendar for events, tasks, invites; picture for figures, charts, pages,
  presentations, reports, infographics; file otherwise), each titled by
  what it did ("Searched the web") and subtitled by its label (with its
  note for steps without a view); each thought a dot row with its first
  line, whole on tap; "Thinking…" last while live. It updates live.
  Failed steps are never shown (Maintainer: "No need for errors").
- Done: the answer replaces the line; "Summary" in the answer's actions
  (when the turn had steps or thoughts) reopens the sheet.
- Results (figures, data charts, pages, presentations, reports,
  infographics) are one card each, no step line above. Pages
  (make_page, edit_page; GET /api/v1/copilot/pages/{key}) and .html files
  (files/content?page=true) are fetched with the session and shown as a
  string in an isolated web view with scripts on and no network or
  session; Show in Files, Open, Download. Figures show their path in
  Files under the picture.
- Model failures arrive as plain sentences ("error" event), shown as they
  are. Settings' Show steps: Summary, Listed, Hidden.

## 7b. Hearth in the phone's own file picker

Maintainer (2026-12-02): Hearth appears in the phone's own file picker and
nowhere else for documents: the iOS File Provider extension (Hearth in
the Files app and in every app's picker, WhatsApp's and Mail's
included) and Android's DocumentsProvider. Edits made in other apps save
back to Hearth (the providers' writes, as the core's conditional
uploads). No "Open in Hearth" (office documents excepted, Maintainer
2026-12-04: they go into a folder picked and open in Office;
decisions.md). The share target that imported files went (polish-15,
2026-12-03) and came back on 2026-12-10 as the share sheet's Files
(decisions.md, "The share sheet: Files or Note"); sending
a file out of Hearth (the item's Send a copy) stays. In Hearth Talk the attach sheet is Camera, Photo
library and Files (Hearth reached through Files). Queued after the Talk
design directions, with the native Files, Notes, Library, PDF and
Copilot screens.

## 8. Send to Matrix

From Files (a file's menu) and the share sheet: pick a Matrix room and
send the file, or a share link to it. No bridge: Hearth keeps the
person's Matrix homeserver and access token (Maintainer runs Tuwunel; set
once in the web's settings), lists their joined rooms and posts through
the homeserver's client API (media upload for a file, a message with the
link for a share). The apps ask Hearth, never the homeserver directly.

## 9. Admin manual: device profiles

A short page in Hearth's admin manual: pushing the standard profiles
Hearth already makes (Exchange ActiveSync for mail, CardDAV and CalDAV)
through a device-management service. Nothing else of device management
is planned (Maintainer, 2026-12-01: no managed app configuration, client
certificates or managed distribution).

## 9b. Passwords: not in the apps

Maintainer (2026-12-03): no Passwords in the apps; Passwords stays on the web
only. Planned the same day and dropped.

## Order and people

1. Hearth Talk: the Talk crate and its crypto (one builder, with a crypto
   review), the second app's skeleton with the shared sign-in (one
   builder), then the Talk screens and calls per platform (one builder
   each).
2. PDF engine in the core (one builder), then the reader and editor
   screens (one builder each).
3. Library and reader (after the PDF reader), Notes with Quick capture,
   Copilot, Scan, Send to Matrix.
4. Mail out of the apps once the Mail payload is in the profile. Talk is
   out of Hearth's app already (2026-12-03).

Each part lands on main behind its place only when its screens, tests,
budgets and pictures are done; the web place stays until then, so no
build loses a place.
