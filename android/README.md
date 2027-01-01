# The Android apps

Hearth and Hearth Talk for Android: what each screen does and how it is
built and tested, beside their code (moved from the README on
2026-12-13).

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
- When your account has Spaces, its chip or sidebar button opens the
  signed-in Spaces page over Files. This includes libraries that show
  readers only approved documents. Opening a library needs a connection.
- Trash: what was deleted, as Hearth lists it (newest first, with the
  folder each was in); Restore puts one back where it was, Delete forever
  and Empty trash are asked once.
- Folders and lists drawn from the core's offline store, then read again
  from Hearth (a 304 when unchanged). While the app is in front the
  folder on screen follows Hearth live (made, renamed or deleted on the
  web or another device: within a moment), and what changed while the
  app was behind or offline shows at its return. A folder made offline
  whose name Hearth has by then is that folder when Hearth's is one, or
  "Name (2)" when a file has the name; thumbnails; marks for favourites and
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
  rename, delete. Rename selects the name up to the final extension.
  You can edit the extension too. Folders and dotfiles start fully selected.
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
  ready on Wi-Fi, readied for the documents Files shows. Both Back
  controls ask Office to finish saving before leaving. If the editor
  cannot confirm, retry or cancel to keep editing. Low memory can
  release the idle page without discarding the open document.
  Turning the phone keeps the editor open. Another link saves and
  closes the document (a PDF too), then opens; if the save fails, it
  waits until you leave. Pull to refresh is off in Office and on
  shared links, where a pull could reload a document you are editing.
  Typst documents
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
  Replace, Discard), retry and cancel (at once, and for good); a waiting
  one says for what; changes made offline that Hearth refused, to drop.
- In the background: uploads and downloads the person starts go on with
  the app left or closed, with the transfers' notification. On Android 14
  and later they are a user-initiated data transfer job
  (transfers/TransferJobService.kt), which Android takes only while the
  app is on screen; before it, WorkManager's foreground service, asked for
  while the app is still in front. What Android refuses as such a job, a
  try again after Hearth could not take it, and kept folders' files go as
  WorkManager's ordinary work, without a notification on Android 14 and
  later. The app holds no permission for a data-sync service
  (`android.sh release` and `play` check it). WorkManager also catches up
  with Hearth (changes made offline, kept folders) whenever a network is
  there and every few hours.
- Report a problem (Settings): what the app's background work, its
  place in the Files app and a crash met (when, where, the error's kind
  and code; never a file's name or content), sent with one tap to the
  Hearth one is signed in to; with no network, the share sheet.
- The launcher's shortcuts (a long press on Hearth's icon, and the
  launcher's search): Upload files, Upload photos, Scan and the newest
  file, which is what a long press shows; New note, Quick note, Search
  and New task are found by the launcher's search. Hearth Talk's: New
  chat and the three newest chats. Signing out removes the file's and the
  chats' shortcuts, and takes the names off those a person dragged onto
  the home screen (shared: platform/PinnedShortcuts.kt).
- Hearth in Android's file picker and Files app (a DocumentsProvider):
  browse, search, thumbnails, open (files kept offline also with no
  network), write (saved over Hearth's file only if it is still the
  version it started from, a conflict otherwise), create, rename, move,
  delete. The folders a picker opened last are told of Hearth's changes
  (notifyChange) while the Hearth app is in front.

PDF screen (native, over hearth-core-pdf; pages drawn by PdfRenderer):
- Reading: the pages in a column (pinch to zoom), "3 of 12" with a tap
  to go to a page, the pages as small pictures, the contents (the PDF's
  outline, from a button: a tree that folds and filters), search with the
  hits listed as they are found; a link inside the PDF followed, with Back
  to where it was.
- Annotate offers the pen, highlighter, text box and shapes in five
  colours. The checkmark menu adds a black tick, cross or dot to a
  printed box. A tick on an interactive checkbox toggles its value.
  Delete annotation stays visible as the tools scroll. Undo and redo
  work until the PDF is saved. The page and its thumbnail show the
  marks, text and strokes, including when the file is opened again.
  Closing waits for the last field change. If a signed form asks for
  permission to edit, answer before closing. If Hearth cannot save or
  queue the new copy, retry or cancel to keep the PDF open. Discard
  closes the PDF and may lose changes.
- Fill in: the form a field at a time (text, tick boxes, radio buttons,
  lists), previous and next, a tap on a field goes to it. Forms that need
  their scripts open on Hearth's PDF page.
- Sign: a signature saved on Hearth, or one drawn or typed (saved there
  too), placed with a press; signed by Hearth with one's own certificate,
  Hearth's, or the picture alone, with its record kept as on the web. It
  starts in the form's first signature field; a press on or near a
  signature field puts it there, and the picture alone goes into the
  field itself (filling it, as the web's Fill & Sign does). Choosing
  Sign finishes the current text field. Signing waits for the edits
  to upload and keeps the signed copy open at the same page.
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
- An offline chat keeps its saved messages and offers Retry. The history
  list has its own Retry. Enter follows the Send button and keeps the
  draft while a file uploads or another question is queued.
  Tap Unsent to recover a refused question without losing newer text.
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
  model fails. While an answer is written the chat follows it only
  while the person is at its end (within 40 dp, the web's rule): any
  move up stops it, and Jump to latest or coming back to the end starts
  it again; what grows above or below never moves what is read.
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
  The bar above the keyboard holds Aa, checklist, table, attach and
  draw. Aa opens a format panel above the bar. The note scrolls to keep
  the active line visible when the panel opens or the keyboard moves.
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
  Hearth's changes arrive at once while the app is in front (a change
  heard on its live connection starts a sync), otherwise at the next
  sync (every hour, and on Sync now);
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
    gradle -Phearth.abis=x86_64 -Phearth.speedLane=off -Phearth.push=off assembleDebug testDebugUnitTest

The GitHub Android workflow uses Google's Maven Central mirror before
the Gradle Plugin Portal in the pinned Readium Kotlin toolkit's root
build and its separate `buildSrc`. The portal remains available for
plugins. Both apps still take Readium only from local Maven.

Hearth Talk's LiveKit comes from local Maven too: LiveKit's own 2.29.2
from Maven Central with one file of it mended (`android/livekit`), since
without that a phone sometimes sent nothing in a call. The Android lane
builds it before the apps; for a build without the lane, run
`ci/lanes/android.sh livekit` once (and `readium`, as above). To be dropped
when a LiveKit release holds its change 1097.

`hearth.abis` names the device ABIs to build the core for (`arm64-v8a`,
`x86_64`, or both, comma-separated).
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
                                   (HN_ONLY=transfers: the transfers going on with
                                   the app left, stopped, cancelled and gone on
                                   with; GitHub's android workflow runs it on
                                   another Android with its api input, 33 say;
                                   HN_ONLY=notes: Notes and folders, both devices,
                                   all three modes; HN_ONLY=capture: Quick
                                   capture's and Scan's flows alone, all three;
                                   HN_ONLY=pdf: the PDF screen's flow and
                                   PdfRenderer against the engine, both devices,
                                   all three modes, and its budgets: first page
                                   200 ms, a page turn 16 ms; HN_ONLY=copilot:
                                   the Copilot's flow alone, and its budgets;
                                   HN_ONLY=tasks: Tasks' flow and its budgets,
                                   the same way; HN_EMU_DNS=a,b: the
                                   emulator's DNS servers, for a host whose
                                   own resolver the emulator cannot use)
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
`/files/library` and `/reader` open the Library or reader. Hearth Talk
handles `/talk`. Calendar, `/files/spaces` and `/files/id/<id>` use
signed-in web screens. A library link in the app keeps its selected
document and review version. Published Spaces pages and Mail stay in
the browser. The emailed sign-in link uses `/app/signin/...`.

Updates come from the app stores only: no build has an updater or the
permission to install apps (docs/decisions.md, "The stores update the apps").

The server is typed in the Server field (empty at first, checked to be a
Hearth, then kept and offered again), each with its own data folder; the
address in `android/app/build.gradle.kts` is the host the App Links and
passkeys name. Debug and benchmark builds also take a Hearth from
the launch intent's `hearth.origin` extra (the stand-in, for tests).

## Hearth Talk for Android

The chat reports a read when a numbered bubble is visible between
the header and composer in the foreground. A pending send can sit
below it. After reconnecting the open chat fetches its latest page.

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
  Leave. Search filters the current list without reloading the previews.
  A new alert stays visible if it arrived after the last refresh began,
  even when an older copy of the list says the chat is read.
  Mute is Hearth's (the person's, on every device). The chat's
  photo and name open its details: Mute, a group's name and picture, the
  members (Add people, Remove for the owner, Leave), and its photos and
  videos, files and voice messages. New chat opens Saved Messages (the
  encrypted Note to self on the web) and searches Hearth's people, with the kind (Encrypted,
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
- Hearth Talk in the share sheet of any app (platform/Shares.kt): words, a
  link, photos, videos and files, one or several. Send to lists the chats
  with their search; the one chosen opens with the words in its field, to
  be sent by the person. Files are asked about once (Send to <name>?),
  then go as attached ones do (sent at once, one over 25 MB refused). Signed out, the sign-in comes first. The
  files are read while the activity lives (the sender's grant ends with
  it). A file's path, or an address of Talk's own providers, is refused:
  another app cannot have Talk send its private files.
- Call recovery keeps LiveKit's quick handoff retries, then waits two
  seconds between attempts and three towards the end of the minute.
- While a call connects, mute and camera controls decide which devices
  are published. Hanging up before the call id arrives tells Hearth as
  soon as it does. Late replies cannot start media or restart the clock.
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
- A call belongs to the app's process, not to a screen (app/OnCall.kt):
  closing or turning the screen changes nothing about it, and answering
  on a headset, declining, hanging up and hold work with Talk not open.
  Only the call buttons place calls, through one function, and they rest
  (dimmed) until left alone for 2.5 s after a call's screen has gone, so a second press of End or a
  cheek on the glass calls nobody back. Talk swiped away hangs up.
- Permissions: the microphone is asked for as a call starts or is
  answered, the camera in a video call or at its button (over the lock
  screen, after unlocking). The call goes on meanwhile, muted and with
  the camera off; each comes on once allowed. Refused for good, the button
  says so with the way to the app's settings.
- The call's service is a phone call that uses the microphone and, while
  it is on, the camera (Android's foreground service types), from dialing
  or answering to the end, so both go on behind other apps.
- Share screen in a call shares this phone's screen, over any app, as the
  web's does (1080p at 15 frames a second, the call's encryption;
  call/ScreenShare.kt). The system asks each time; on Android 14 and later
  the person chooses one app or the whole screen. The call says Sharing your
  screen, with Stop sharing there and in a notification. It ends by either,
  by the system's own stop, with the call, on hold, and on a move to or from
  a breakout room. The phone's own sound is not shared. Meetings from a link
  have no Share screen. The capture runs in LiveKit's service of the type
  mediaProjection. `HN_ONLY=talk HN_TALK_CLASS=share ci/lanes/android.sh
  emulator` checks it over a LiveKit server of its own (ShareScreenTest).
- A ring is the phone's own ringtone and vibration until it is taken
  (channel `calls-ring`; silent mode and do not disturb treat it as any
  call). It shows also where notifications are refused (Android 13 and
  later); where it cannot, the open app shows the ringing call. Settings
  says Off beside Notifications, and shows Calls on the lock screen where
  Android 14 took the full screen away. A call nobody took, or that came
  during another, leaves a missed call, whose tap opens the chat.
- The sound stays where the phone has it (a headset, the car); a video
  call starts on the speaker otherwise. With Bluetooth there, the speaker
  button opens the choice. An ordinary phone call puts Talk's on hold,
  with Resume. At the ear the screen goes off; with a picture it stays on.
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
`HN_TALK_CLASS=permissions` runs the calls on a phone that allowed Talk
nothing beforehand (CallPermissionsTest: each question as it comes, then
refused for good); every other flow has them granted.
To repeat the call model's JVM tests alone, use the `test` step with
`HN_UNIT_TESTS=com.danvics.hearth.talk.CallModelTest` and
`HN_UNIT_REPEAT` set to the number of runs. A fully qualified Talk
filter selects the Talk module. Each run must execute at least one case.
