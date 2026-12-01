# Native everything (plan)

Maintainer, 2026-12-01: "Fully native everything. PDF editors all things and
synced with web. You did it half assed." Talk, the Library and Notes
reached the apps as Hearth's web pages in the app's frame; that broke his
rule (docs/decisions.md, "What the apps hold"; AGENTS.md: SwiftUI and
Compose over one Rust core). This plan replaces every web place except
Office's editor, screen by screen, on iPhone, iPad and Mac (SwiftUI) and
Android (Compose), and says what the core and Hearth must add first.

Rules for every part:

- Everything reads from the core's store first and draws at once (also
  offline), then syncs; nothing waits on the network to show.
- Office document editing stays the editor's web view (KeptOffice). No
  other web view remains in the apps, except a share link's public page.
- The four standards; label and control only; light, dark and the largest
  text on every screen, pictured and looked at; speed budgets as tests.
- A failing test first for every bug Maintainer reports.

## 0. The frame

- Phones' bar: Home, Files, Notes, Talk, Library (Library a main tab
  again: Maintainer "loves it"). Mail leaves the apps: the phone's own Mail
  app over Hearth Mail's ActiveSync (the profile's Mail payload, the
  Contacts and Calendar helper's work); Mail stays on the web.
- Copilot: a button at the top of Home, Files, Notes and the Library
  (the bar's leading side; the account's button stays trailing), opening
  the native Copilot chat (section 7). Tablets: the same button in the
  detail's bar; the sidebar lists Home, Files' places, Notes, Talk,
  Library.
- New (the round button): New note, Scan, folder, photos, files; in Talk
  a new chat; in the Library, Add books.

## 1. Talk (first)

Hearth's Talk is end-to-end encrypted with one key per person (Hearth's
docs/plans/talk.md, internal/e2ee: X-Wing wrapping, Ed25519 signing, the
person's key opened by their passkey or Hearth's sealed copy). The apps
must do what the web's crypto does, in the core, once for both apps.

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

Budgets: chat list from cache 100 ms after the tab; a chat's last 50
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

## Order and people

1. Talk core and crypto (one builder, with a crypto review), then the
   Talk screens on both platforms (one builder each).
2. PDF engine in the core (one builder), then the reader and editor
   screens (one builder each).
3. Library and reader (after the PDF reader), Notes, Copilot, Scan.
4. Mail out of the apps once the Mail payload is in the profile.

Each part lands on main behind its tab only when its screens, tests,
budgets and pictures are done; the web place stays until then, so no
build loses a place.
