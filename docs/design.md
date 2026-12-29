# The apps' design

How Hearth's native apps look and are laid out, on Android (Jetpack
Compose, Material 3) and Apple (SwiftUI). The apps share Hearth's
identity with the web (its colours, type ramp, corners and the accent's
derivation: Hearth's docs/design-system.md, Fluent 2) and otherwise feel
native on each platform. The bar for polish: Microsoft's OneDrive and
Outlook, Dropbox, Google's own apps. Calm: neutral surfaces, the accent
only where it marks something, no gradients, no heavy shadows, generous
whitespace, 16 dp gutters. Label and control only: no sentences telling
anyone what to do.

Where this page and a screen disagree, the screen is wrong.

## Tokens

The colours, corners and type sizes come from design/tokens.json (the
web's web/src/styles.css, written by design/tokens.py into
android/.../design/Tokens.kt and the Apple app's HearthDesign). The
accent comes from the account's primary colour through the core's
`paletteOf` (the web's own derivation), so a pale or dark organisation
colour still gives readable buttons and links. Dynamic colour (Material
You) is off on Android: the wallpaper never repaints Hearth.

| Role | Light | Dark | Compose | SwiftUI |
| --- | --- | --- | --- | --- |
| Page, bars, lists | #ffffff (--surface) | #141414 (--page-bg) | background, surface | Color(.systemBackground) mapped to the token |
| Fill: cards, round actions, search, chips | #f5f5f5 (--surface-2) | #1f1f1f (Fluent colorNeutralBackground2) | hearthColours.fill | Hearth.fill |
| Fill, selected (the open tab's pill) | #ebebeb (--surface-3) | #292929 (--surface) | hearthColours.fillStrong | Hearth.fillStrong |
| Menus, sheets, dialogs | #ffffff | #292929 (--surface) | surfaceContainer* | .regularMaterial is not used: solid surface |
| Hairline edge (floating bars) | #e0e0e0 (--border-dark) | #3d3d3d (--border) | hearthColours.edge | Hearth.edge |
| Divider | #f0f0f0 (--border) | #3d3d3d | outlineVariant | Hearth.divider |
| Text | #242424 | #ffffff | onSurface | .primary |
| Secondary text, icons beside text | #616161 | #adadad | onSurfaceVariant | .secondary |
| Accent (primary buttons, links, the New button, selection) | paletteOf accent (#006da9 for Hearth's blue) | dark accent (#2e99d3) | primary | Hearth.accent (also .tint) |
| Accent soft (the open sidebar item, chips selected, avatar) | brand160 #e6f3fa | brand20 #002a40 | primaryContainer | Hearth.accentSoft |
| Folder icon | #3da0d6 (brand100) | #5cafdc (brand110) | hearthColours.folder | Hearth.folder |
| Danger | #b10e1c | #e37d80 | error | Hearth.danger |

The dark fill departs from the web's --surface: on a phone a card resting
on the page reads as raised at #292929; Fluent's Background2 (#1f1f1f) is
one quiet step up, as Outlook's dark lists are.

File kinds take their own colour on the row's icon (as OneDrive shows
them): documents #185abd, sheets #107c41, slides #c43e1c, PDFs #c50f1f,
pictures and videos #8764b8 (lighter in dark: FileKind.colour). Every
other icon is the text or the muted colour.

## Type

Fluent 2's ramp on the system font (Roboto, San Francisco). Phones read a
step larger than the web: names in lists and fields are 16.

| Use | Size / line | Weight | Compose | SwiftUI |
| --- | --- | --- | --- | --- |
| A main screen's large title (Home, More) | 32 / 40 | semibold | displaySmall | .largeTitle (34, the system's) |
| Sign-in's title | 28 / 36 | semibold | headlineLarge | .title |
| A bar's title | 20 / 28 | semibold | titleLarge | .headline in the navigation bar (inline) |
| A section's or card's title | 16 / 22 | semibold | titleMedium | .headline |
| Names in lists, fields, body | 16 / 22 | regular | bodyLarge | .body (17) |
| Secondary lines, round actions' labels | 14 / 20 | regular | bodyMedium | .subheadline |
| Captions | 12 / 16 | regular | bodySmall | .caption |
| Buttons | 14 / 20 | semibold | labelLarge | .body.weight(.semibold) |
| The pill's labels | 12 / 16 | medium | labelMedium | .caption2.weight(.medium) |

Apple keeps Dynamic Type's own sizes (each style above follows the
person's text size); Android's sp scale with the font size the same way.

## Spacing and corners

- Gutter: 16 dp from the screen's edges, on every screen.
- Rows: 56 dp for one line, 64 to 72 dp for two (a file with its size and
  date). Icons 24 dp; a file's picture 40 dp.
- Between cards: 8 dp; inside a card: 16 dp.
- Corners: 4 (fields' inner parts), 8 (menu items, the sidebar's items,
  thumbnails), 12 (fields, small cards), 20 (Home's cards), 28 (sheets'
  tops), full (the pill, the search field, chips, buttons, avatars, the
  round New button).
- Elevation: none for anything resting on the page. The pill and the
  search field float with a hairline edge only; the round New button
  alone has a light 2 dp shadow. Sheets and menus their platform's own.

## Icons

Fluent System Icons (Microsoft, MIT; @fluentui/svg-icons), 24 px,
outline, the filled one for the open place in the navigation and for a
state (a favourite's star, a kept file's check, a folder). The list is
design/icons.json; tools/icons/generate.py writes Android's vector
drawables and the Apple app's asset catalogue from it. Never Material
Icons on Android nor SF Symbols for Hearth's own things on Apple: one set
in both apps, so a place looks the same on both. The system's own
controls (the keyboard, share sheets, pickers) keep theirs.

Calls and meetings in Talk draw Hearth's own line icons (Maintainer,
2026-12-23: finer, the whiteboard's above all): the web's drawings, in
design/call-icons, 24 px with lines 1.5 wide, never filled. A control's
state is its fill and the slash, not a heavier icon.

The web uses Material Design Icons; the apps use Fluent's because they
stand beside Microsoft's and Google's apps on the same phone, and
Fluent's outline set is drawn for 24 px on a touch screen. The places'
icons match the web's meaning one to one (AppDestinations).

## Navigation

The app opens on Home, never on a grid of apps. It holds what people need
on a phone (Maintainer, 2026-11-29: "App must not have everything. Just things
people need to be on mobile"; 2026-11-30: "No notes? It's important.";
2026-12-01: Mail out, the phone's own Mail app over ActiveSync; the
Library a main place; 2026-12-03: Talk out, Hearth Talk is an app of its
own): Home, Files, Notes and the reader's Library, each when the account
has the app. A Talk link opens Hearth Talk at that chat (its
"hearthtalk:" scheme on Apple, its package on Android); when it is not
installed, a small sheet offers the same place in the browser. Office
documents (to edit), PDFs and books open from Files and Home full screen.
Contacts and calendars sync into the phone's own apps (Settings turns it
on). Tasks is native on Android (2026-12-03) without a place in the
phone's bar, which keeps its four: a Tasks row on Home (under the search
bar, with today's open count) opens it over the shell as Settings opens;
on tablets it is a place of the sidebar; the launcher's New task opens
the Inbox with quick add ready. Everything else of Hearth stays in the
browser.

- Phones (polish-15: as Google's Files and Drive, Apple's Files): on
  Android Material's bottom navigation bar with Home, Files, Notes and
  Library, the open one in the bar's
  indicator with its icon filled, labels growing with the font size up
  to 1.3 times; the New button a floating action button at the content's
  bottom end above the bar (where something can be made), hiding while
  the content scrolls on and back as it scrolls back or reaches its end
  (the lists leave 88 dp under their last row for it). Search is at
  the top: Home's search bar (the account's button at its end), Files'
  bar's search button; nothing floats over the foot but New. On Apple
  the system's tab bar, New ("+") and the account in the navigation bar,
  search in the navigation bar (searchable). The New button makes things
  where one is: in Files into the folder shown, on Home into one's top
  folder, in Notes a new note; its sheet (and Files' New menu on tablets
  and Apple) starts with New note and Quick capture when the account has
  Notes, then New text file. Quick capture is also in Notes' bar. Settings
  opens from the account's button in the bars. Bars and New hide while
  the keyboard is up.
- Tablets (600 dp and wider): a sidebar (264 dp) with Hearth's name, the
  same places, and Settings at the foot. Files keeps its places column and
  details pane beside its list.
- A file opened in Office, the PDF app or the reader covers the screen
  with the app's bar (back, the file's name).
- Back: walks the open screen (a folder, a web page's history) first;
  from another main place it goes to Home; from Home it leaves the app.
- Apple: a TabView with the same places on iPhone; a NavigationSplitView
  sidebar on iPad and Mac. The system's tab bar (Liquid Glass) is
  accepted (decision D5); the New button is a toolbar button on Apple,
  where a floating round button is not the platform's way.

## The system's search and quick actions

The apps are reached from the system as its own apps are: no screen of
the app is about it, and each action lands on the screen the same tap
inside the app would.

- Apple: Siri, Spotlight and the Shortcuts app offer Search Hearth (a
  phrase; Files' search opens with it), Open Recent File (one of the
  recent files, opened as a tap on its row) and, on iPhone and iPad, Scan
  Document (the document camera, saving into the top folder); with Notes,
  New Note and Quick Note. Spotlight also finds the recent and favourite
  files themselves (up to 500), with the file's kind, folder, date and
  thumbnail; a tap opens the file, or the folder in Files.
- The icon held on the Home Screen, on both: Upload files, Upload photos,
  Scan and the newest file, four being what an iPhone and Android's
  launchers show. On Android the launcher's search also finds New note,
  Quick note, Search and New task; their icons are Hearth's own (Fluent)
  on a white tile. Hearth Talk's: New chat and the three chats with the
  newest messages, by name and never with a word of them, as its
  notifications. A file or chat dragged from there onto an Android home
  screen cannot be taken off it by the app: at a sign-out or a wipe it
  becomes a greyed "File" or "Chat" that opens nothing, and gets its name
  back when its own account signs in again. An iPhone set never to show what notifications say
  shows no chats there.
- The labels are the action's name only ("Search", "Scan").
- Only what is already on the device is shown to the system, and nothing
  of it stays after sign-out or a wipe.

## Tasks (Android)

One family with Hearth's web and Todoist, in Material's manner. The view
shown heads its own list: its name large (a list's colour beside it),
under it the day (Today) and how many are left; Today has a ring that
closes as its tasks are done. All of it scrolls away and the bar takes
the name. On a phone the views and lists are chips in one line under the
name, each with its open count, and the bar's Lists opens them all in a
sheet; on a tablet they are a 280 dp pane beside.

Headings are Overdue (red, with Move to today), the days, or a list's
sections (each with its menu: rename, remove), with their open count; a
tap folds one. The rows of a heading are one card on the fill colour: 20
dp corners at its ends, 4 dp and a 2 dp gap between rows, as Android
groups its own lists. A row: the tick, a ring in its priority's colour
(high red, medium orange, low blue) with a breath of it inside; the
title; then a line at 14 sp that wraps: the list with its dot (outside a
list's own view), the due (red when late; only the time under its own
day's heading), repeat, subtasks done, notes, labels.

A tick springs in green with a tap under the finger, the row stays half
a second so it is seen, then leaves; Undo is offered at the list's foot.
Swiped towards the end a row is ticked (green), towards the start it is
put off by a day (the accent, the day named), also with Undo; both are
the row's actions for a screen reader. The day finished says All done
with how many.

Quick add sits at the foot above the keyboard, a rounded field on the
fill colour that names the list it adds to: what Hearth read is
highlighted in the accent as one types, and set above the field. The
caret stays after Enter for the next task, and the new row is brought
into sight at the foot of the list.

A task opens in a bottom sheet, or, on a tablet with 960 dp for Tasks, in
a 360 dp pane at the end beside its list: the tick and title, the notes,
then chips behind an icon each: the day (Today, Tomorrow, Weekend, Pick
date), its time, repeat and No date once it has one, the priority, the
list and section; the labels; Delete in the danger colour.

More ends with Use another tasks app: a sheet with the address and the
username to copy, Create app password (the web's page), and the steps for
Tasks.org and DAVx5 as numbered rows in those apps' own words.

## Home

Google's Drive and Files, Apple's Files and Notes are the model: no
buttons on the page for making things (New does that), no cards.

1. Android: the search bar at the top (a full-width pill in the fill
   colour: the search icon, "Search", the account's button at its end;
   a tap opens Files' search). Apple: the large title "Home" with search
   in the navigation bar, New ("+") and the account in the toolbar.
2. Once: a tip row for Hearth in the system's Files app, with Open and a
   close button, on the first Home after sign-in only (marked seen as it
   shows). Android opens the Files app on Hearth's root; Apple registers
   the File Provider domain at sign-in so Hearth is under Locations.
3. Recent: a heading with "See all" (Files' Recent), then the recent
   files (five, so the favourites start above the fold) as plain list rows, pictures' thumbnails as the rows'
   pictures. Drawn from the device's cache first; Hearth's answer follows
   behind. No spinner: the list's place is held until the first answer.
4. Favourites: the same, the first five, shown only when there are any;
   Hearth's order.

## Contacts and Calendar (Apple)

Offered once per account after sign-in, as a sheet: the title "Contacts
and Calendar", the three apps' symbols (Contacts, Calendar, Reminders) in
the accent, Add and Not now. Settings has a row of the same name with the
state (Added, Downloaded, Not added) at its end; its screen shows the
state, then the steps in the system as numbered rows (an SF Symbol in the
muted colour and a short label: "Settings", "Profile Downloaded",
"Install"), Open Settings, Add or Remove (in the danger colour). These
steps point at the system's own screens, so they take the system's
symbols, not Fluent's.

## Settings: Offline

A section of its own between Files and Sync: Storage used (the bytes of
kept and opened files, at the row's end), Only on Wi-Fi (a switch), and
Remove all downloads (in the danger colour, asked once, disabled when
nothing is on the device).

## Lists

- A row: the picture (a thumbnail with 8 dp corners, or the kind's icon
  in its colour; folders filled in the folder blue), the name (16,
  ellipsised in the middle so the extension shows), the second line
  (muted: size and date, or who shared it) with the marks (kept offline,
  favourite) before it, and on Android the menu button (muted, "⋮").
  Apple's rows end clean, as Files' do: the menu is a long press, the
  item's picture lifted above it (Files' preview), with the swipes; the
  Mac's compact rows keep a folder's chevron and the right click. Names
  take one line, shortened in the middle. The separator runs under the
  whole row to its trailing edge. Rows in Favourites' own lists carry no
  star. Thumbnails carry a hairline edge, so a white page shows on a white
  list. Dates leave out the current year ("28 Nov"; other years
  "28 Nov 2025"). Apple's Settings: action rows in the text colour with a
  chevron, no accent-coloured link text; rows that remove something red.
- Rows stand on whatever is behind them (clear, never white boxes on a
  grey page).
- Places in Files: Android phones, soft pill chips under the bar (My
  files, Recent, Favourites, Shared, Offline), the open one in the
  accent's soft fill, Shared's three lists as tabs under them; iPhone, a
  menu at the bar's start (the open place's icon, the available places, the
  open one checked) with the place's name as the bar's title; a column
  or the sidebar on tablets.
- For accounts that have Spaces, its button in Files opens the signed-in
  page over the current place. Closing the page returns to that place.
  Spaces needs a connection, including when a draft is stored locally.
- Marks before the second line: kept offline (Fluent's filled check
  circle in the accent; Apple: the filled arrow-down circle), a small
  ring filling with the download while a kept file is on its way (empty
  while it waits for a network or for Wi-Fi), opened (the check in the
  muted colour), the favourite's star in the favourite colour.
- Swipes on every row in one's files: towards the end, Make available
  offline or Remove download (the accent behind, Fluent's arrow-down
  circle or download-off icon, white); towards the start, Add to or
  Remove from favourites (the favourite colour, the star or star-off).
  Past the threshold the action runs and the row springs back with its
  new mark; the same two are in the item's sheet or menu.
- Sort: Android, a quiet head over the list (the sort icon, the key and
  its arrow, "Name ↑", as the web's column heads) opening a menu: Name,
  Date modified, Size, Kind (the one chosen again turns its direction),
  Ascending, Descending, Folders first, each with a check when on. Apple,
  the bar's "⋯" menu with the same choices (pickers and a toggle, the
  system's own).
- Files' bar, in this order: Transfers (only once something was sent or
  fetched), the "⋯" menu (Apple), New (Apple), the account last. On
  Apple New stands in the same spot, the last before the account, on
  Home, Files and Notes ("+"; Notes' is the compose glyph); none on the
  Library (it comes with the native Library). Android's New is the
  standard 56 dp floating button, 16 dp above the bottom bar, on the
  same three. The share sheet (Maintainer, 2026-12-10): Hearth's sheet has
  Files and Note as one segmented choice at the top, Files for photos and
  files, Note (Quick capture) for words and links. Android
  phones search from the floating field alone; the bar's search button is
  the tablets'.
- Haptics (Apple): a tick as a swipe crosses its threshold either way, a
  success when its action runs.

## Sheets

An item's actions, the New button's choices: a bottom sheet from the
platform (Material's ModalBottomSheet; SwiftUI's .sheet with detents or
a confirmation dialog), never a small menu at the row's edge on a phone.
The sheet starts with the item (picture and name), then one 52 dp row per
action, icon at the gutter in the muted colour, the label in body text;
Delete last, in the danger colour.

## Bars

- Inner screens: the platform's bar, the page's own colour (no fill, no
  tint while scrolled, no shadow), back at the start, the title in 20
  semibold, a few icon actions at the end.
- Main screens (Home, More): the large title instead, in the content.

## Web screens

Areas not native yet (Mail, Calendar, the others) are Hearth's web app
inside the app's frame, and must not read as a browser:

- The app's own bar with the area's name (and back where the screen was
  pushed); the web page leaves out its own header in app mode (Hearth's
  web/src/lib/inApp.ts: the web view's user agent ends with
  "HearthApp/<version>").
- The page follows the device's light or dark, as the app does.
- No white flash: the view stands on the theme's ground and shows from
  the page's first paint; a 2 dp line in the accent under the bar while a
  page loads, never a spinner on a blank screen.
- One view per place, kept for the session: going back to Mail shows it
  as it was, at once. Notes and the Library start loading a moment after
  the first screen is up.
- Pull to refresh (only when the touched pane is at its top), and the
  back gesture walks the page's history before leaving.
- Links off this Hearth open in the browser.

The web screens today: Notes, the Library, and files opened in Office,
the PDF app and the reader, and share links. Native: sign-in, Home, Files
(with its sheets, sharing and transfers), Settings. Talk is Hearth Talk,
an app of its own (docs/plans/native-everything.md, section 1).

## Sign-in and the Server screen

The app's icon (80, in the platform's rounded square) and "Hearth" over
the fields; Apple: the grouped form on its grouped ground (cells for the
fields), no bar title; the main action (Sign in, Continue) a full-width
prominent button. Home keeps a 720 pt column on iPad and the Mac.

## Empty states

A 48 dp icon in the muted colour and one short label ("Nothing here",
"Empty folder"), centred. Never advice, never an illustration.

## Motion

The platform's own: Compose's and SwiftUI's default transitions, sheets'
and the keyboard's. Nothing animates for decoration. With reduced motion
asked for, the system's setting rules.

## Speed

Looks never cost speed (AGENTS.md, Standards 3; the plan's budgets).
Every native screen draws from the device's cache in its first frame,
then refreshes behind; a tap answers within 100 ms; web places are kept
warm. docs/progress.md records each round's measurements.

## Hearth Talk

Hearth Talk is an app of its own (docs/plans/native-everything.md,
section 1). Its screens began as direction B of three mockups (Maintainer,
2026-12-02); the chat itself was redone on 2026-12-10, when he called
its bubbles amateur and asked for a chat built the way the mature
messengers build theirs (Telegram's was the example): the section
"Bubbles" below is that chat, and is written so the web's Talk can
follow it. It is Hearth's own look: its tokens, a plain ground, no
wallpaper, no one else's colours or icons.

Talk departs from the rules above in one place, on purpose: the
iPhone's top buttons are round floating glass buttons (Liquid Glass)
over the content rather than a bar. (The gradients of direction B, on
the ground and on one's own bubbles, are gone.)

Colours (light / dark; the accent follows the account's primary colour
as everywhere, the values below are Hearth's blue):

| Role | Light | Dark |
| --- | --- | --- |
| Chat ground | #f5f5f5 (the fill; Android #f2f4f6) | #141414 (the page; Android #111416) |
| Own bubble | the accent, 82% white (#d1e6f1 for Hearth's blue), text the page's text | the dark accent, 45% black (#195474), text white |
| Other's bubble | the surface: #ffffff, text the page's text | #292929 (Android #272a2d), text white |
| Time in a bubble | the bubble's text at 58% (own), 50% (others') | the same |
| Ticks | sent: the time's colour; read: the accent | read: white |
| A member's name at a run's head (groups) | their initials' own colour (the table's last row) | the same |
| Quote and card inside a bubble | the bar and the name in the accent, on a wash of the accent at 12% | the bar and name in white on one's own bubble (the accent on others'), on a wash of the same at 12% |
| Code inside a bubble | a wash: black at 6 to 7% | white at 6 to 7% |
| Hairlines in a bubble (a rule, a table) | black at 16% | white at 16% |
| Day's pill | black at 7%, its words #3c3c43 at 75% | white at 7%, #ebebf5 at 75% |
| Voice note | play: an accent disc with a white glyph; bars the text at 30% (own) / #b4bcc6, played the accent | bars white at 30% / #5d6470, played white (own) / the accent |
| Reaction chip | white on a 2 dp ring of the ground | #2a2b2f |
| Unread badge | the accent fill (#0f6cbd), muted chats' #aeaeb2 (iOS) / #8b9198 (Android) | #2e99d3, muted #636366 / #5b6168 |
| Initials avatars | #dbe8f5/#1d4f7a, #e3e0f2/#4a3d7a, #d8ece6/#255a4a, #f2e4d6/#7a4a1d (picked from the name) | #1d3a55/#cfe3f6, #33304f/#ddd8f6, #1f3f36/#cfeee3, #4a3626/#f6e1cc |

### Bubbles

What a chat's column draws, the same in both apps (the grouping is each
app's ChatModel, tested there; the words are read by the core). A room's
kind changes none of it: Encrypted and Standard chats are one set of
views.

Sides and width:

- One's own messages stand at the trailing side in the tint, others' at
  the leading side on the surface colour. 8 dp from the screen's edge to
  the bubble's gutter.
- A bubble is as wide as its words need, and at most four fifths of the
  column (never more than 560 dp, on a tablet). A quote, a card or a rule
  inside it is as wide as the bubble, and never widens it past the words.
- Corners 18 dp. Padding 12 x 7 dp.

Runs. Two neighbours are one run when one sender wrote both (the same
id and the same name: the server writes for many bots under one id), on
one day, no more than five minutes apart, and neither is a notice (a
line about the room, which stands alone, centred and muted) nor a call's
line (a call is an event, not part of what was said: it stands alone,
with the gap between runs above it and above the line after it).

- A run's bubbles sit tight: 2 dp between them, 8 dp above a run's
  first.
- Only the last bubble of a run has the tail: at the foot of the
  sender's side, the side's edge curves out 6 dp to a point level with
  the bubble's foot, starting 12 dp up. Every bubble keeps those 6 dp
  free at its sender's side (the gutter), so bubbles with and without
  the tail stand in one line. A photo, a sticker or a GIF has no tail.
- In a group, a member's name stands once, inside the first bubble of
  their run at its top (13.5, semibold, in their initials' colour), and
  their round picture (30 dp) once, beside the run's last bubble at its
  foot; the other bubbles of the run keep the picture's room. One's own
  bubbles have neither. A direct chat has neither.
- What no member wrote (a bot's, a guest's message) has its writer's
  line over the run instead, as before.

Inside a bubble:

- The time (11.5, the caption size) and, for one's own, the ticks sit at
  the end of the last line, and the words wrap around them: when the last
  line has room they follow it, else they take the corner of a line of
  their own. Under something that is not words (code, a table, a rule, a
  card) they have their own line, at the trailing end. The time grows
  with the text to the largest ordinary size and stops there (at the
  accessibility sizes it took a line as large as the words); the ticks
  grow with it.
- A reply's quote is at the bubble's top: a 3 dp bar in the accent flush
  with its leading edge, the name (semibold, the accent), one line of the
  quoted words without their marks, a 36 dp thumbnail when a photo is
  quoted; 7 dp corners.
- A link to something in Hearth (a file, a folder, a note, a document)
  is a preview card: the same bar, what it is in the accent (12,
  semibold), the title (semibold, two lines at most), a line or two
  more, and a 44 dp picture of its kind at the trailing end; 12 dp
  corners; a tap opens it. A web link has no card: nothing in a
  message's format carries a page's title or picture, and the apps fetch
  nothing a sender names (docs/decisions.md would have to say who
  fetches before there is one).
- A call's line is a compact bubble: a phone or a camera, white in a
  36 dp round of the accent, "Call" or "Video call" in semibold, the time
  under it.
- A photo stands alone (236 dp square, 18 dp corners, the time on a dark
  chip in its corner) with its caption as a bubble under it; a sticker or
  GIF stands alone with no bubble.
- A reaction chip (28 dp high) overlaps the bubble's foot by 8 dp at its
  trailing end (own) or leading end (others').
- Ticks are drawn, not icons (Fluent has no double tick): a clock while
  sending, one check for sent, two for read (Hearth has no delivered
  state); failed is the error icon.

Markdown (Hearth's docs/talk-markdown.md has every rule; the core's
`talk_markdown` reads a message once into blocks for both apps, held to
core/crates/talk/testdata/markdown.json): bold is semibold; inline code
is the monospaced face on the wash; a link is the accent on others'
bubbles and the text's colour underlined on one's own; a heading is one
step over the words for `#` (22 pt / 20 sp), half a step for `##` (20 /
18), the words' size in semibold below; a list's mark (a bullet, the
number typed, a task's box drawn 15 dp, filled with the accent and
ticked when done) hangs in a 20 dp column, nested lists 20 dp deeper; a
quote stands behind a 3 dp bar in the accent, one bar per level; a code
block is the monospaced face in a box of the wash with 8 dp corners,
scrolling sideways, Copy code at its top trailing corner (40 dp) in a
column of its own, so a long line scrolls under nothing; a rule
is a hairline; a table has its head in semibold, a hairline under each
row and round its 8 dp corners, columns aligned as typed, a cell's words
wrapping past 240, the whole scrolling sideways when wider than the
bubble. A blank line's gap between blocks is 8 dp, 3 dp between a list's
lines.

Between days there is a pill: the day's name ("Today", "Yesterday", the
weekday within a week, else the date), 12.5 semibold, centred, in a
capsule of the day's fill, 12 dp above it and 4 dp under.

The pinned message is a slim bar under the header: a 3 dp bar in the
accent, "Pinned" (or "Pinned 2 of 3") in the accent over one line of the
message without its marks, a muted pin at the end; a tap goes on to the
next. It meets the header with no gap, and grows with the text to the
largest ordinary size only, as the title does. The column slips under
the top bars and the floating composer through a short fade into the
ground; nothing of it shows under the system's own bar at the foot.

The column is lazy on both platforms: a chat of any length builds and
lays out only the rows on screen (Compose's LazyColumn; on Apple a
collection view whose cells hold the SwiftUI rows: apple/Talk/Views/
MessageColumn.swift says why not SwiftUI's lazy stack). It opens at its
newest message, stays at its foot while its foot is in view, and reads an
older page of 50 when its top comes near. On Apple the column measures
each row once, when it comes, and again only when its message, the
width, the text size or selecting changes; the layout knows every height
(cells that sized themselves under an estimate made UIKit correct the
offset row by row from the foot up until it gave up and crashed).

Chat list: the large title "Chats"; the pinned chats as a row of three
large round photos (84 pt iPhone, 76 dp Android) with the name under and
an unread badge on the photo's shoulder; then the rows: a 58 pt / 56 dp
round photo, the name in semibold (17), the time (the accent when
unread), two muted lines of the last message without its marks (the
group's sender first, a mic for voice, a sticker or file icon, ticks for
one's own, "typing…" in the accent; two lines' room always, so every row
is one height), the unread count in a pill or the muted mark at the end.
No dividers.
iPhone: round glass buttons (More, New chat) above the title, the tab
bar (Chats, Calls, Settings) and search as the system's floating bar;
Android: the search field at the top with the account's photo in it, the
navigation bar (Chats, Calls, Settings) and a New chat FAB.

Chat: iPhone, the person's photo and a glass pill with the name and
"online" (the accent) at the top centre, back on the left, video and call
in one glass capsule on the right; Android, the platform's bar (back,
photo, name and status, video, call). One bottom bar floating over the
column, which scrolls beneath it: attach (+) at the leading end, the
rounded field with the camera inside its end, and the microphone, which
becomes Send while there is text. The field rides on the keyboard.
At accessibility sizes in a compact Apple window, Stickers and Camera
sit above Attach and the microphone in their own 44 pt circles.
The field fills the gap between the pairs. The hint stays inside the
field even in a narrow window. The draft keeps the chosen text size.

Standard rooms (Hearth can read them; docs/plans/talk-core.md, section
10): a small open lock (Fluent lock_open, muted, 14 to 16) after the name
in the list's row and the chat's header, read out as "Standard"; an
Encrypted room has no mark. New chat starts with the kind as a segmented
control (Encrypted with a closed lock, Standard with an open one;
Encrypted chosen) and a New group row; New group has the name, the same
control (Standard chosen), then people to tick. A message no member wrote
has its writer's name (12 to 13 semibold, muted) over its run, after a
small bot mark (Fluent bot) for a bot or before "Guest" for a guest; a
bot's refusal is in italics; a poll is a bubble with the question
(semibold), then a row per answer: a ring (filled with the accent when it
is one's vote), the answer, its count.

Call: the other person's video full screen (their photo, blurred and
dimmed, with audio only); the name and duration top left; switch camera
top right on iPhone; the self-view a 112 x 164 dp rounded tile at the
top right; one dark glass bar at the foot: mute (white when on), speaker,
video, end (red).

Talk 13's additions, drawn in this look (no restyle; Maintainer,
2026-12-12, "Don't rebuild, just add those features"): the sticker
button in the field opens the picker as a sheet (Stickers, GIFs while
GIPHY is on, xkcd; a search field; the packs' row, recent and each pack
as a grid); selected words offer Format in the system's selection menu;
held, the microphone shows a lock (slide up to lock, left to discard) and
a locked recording takes the bar's place (Discard, the time with pause,
Send); a voice note has Transcribe beside its length where the device
recognises speech, its words under a hairline in the bubble, and an
accent dot while not yet played; the preview of a draft's link sits over
the bar as a reply's quote does, and a sent one is a card under the
words drawn as a quote (a bar, the site, the title, the description,
the picture); a forwarded message has "Forwarded from <name>" at its
top; a call started here says Calling and plays the ringback until
someone joins.

Attach: the platform's sheet with Camera, Photo library and Files as
large soft round buttons with labels. Nothing else. On Android there is
no strip of recent photos: Photo library is the system's photo picker,
and the app holds no permission to the photos (decisions.md, "Talk's
photos"); iPhone keeps its strip of recent photos (selectable, a
numbered check) above the buttons.

Shared from another app: Send to, a full page as New chat is:
back and Search chats in the top bar, then the chats as Forward lists
them (photo, name, the kind's mark where the chat list has it). With
files, which go as the chat is chosen, a tap asks once first: a dialog
"Send to <name>?" ("Send 3 files to <name>?" for several), Cancel, back
to the list, and Send. Words or a link alone go into the field unasked.
On iPhone and iPad the share sheet's own page comes first, as iOS lets no
share extension open its app: a spinner with Cancel, then a check over
"Open Hearth Talk". It closes by itself as Talk's notification "Send to"
("2 files", "Link" or "Text", never the words) comes, whose tap opens
Talk; it stays until Done where Talk may show none, or when something
could not be read (said in red under it). Send to is then what Talk shows,
Cancel at its top leading edge.

The sample chats in the test builds' screenshots use the invented art in
design/talk-samples (people, photos and a sticker drawn for the mockups;
no one's real data).
