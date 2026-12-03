# Polish for build 15 (plan)

Maintainer on build 14 (1.5.1): "the app still trash". This is a screen by
screen critique of build 14 (main 7f59148) against Apple's own Files,
Notes and Photos on iPhone, iPad and Mac, and Google's Files on Android,
and what branch polish-15 changes. The pictures are CI's: Apple run
46914246929 (iPhone, Mac), 46997554293 (iPad), Android run 47018004982
(phone, tablet); names below are the screenshot files' (light, dark and
the largest text of each). Before and after pictures of every changed
screen are kept with the branch's work (.work/polish-15/before, after).

Severity: A, wrong or broken (a person notices at once); B, second-rate
next to Apple's or Google's own app; C, detail.

The Library and Talk are rebuilt natively by other branches, and Notes
by notes-native: their findings are listed for them, not changed here.
The web screens in CI show the stand-in's placeholder pages, so their
findings come from what the frame does around them.

## Apple

### Sign-in and the Server screen

server-01-empty, server-03-signin, demo-01-signin.

1. A. The sign-in form hides the grouped form's background
   (scrollContentBackground hidden on the white page): the fields float
   as bare text with hairlines and no cells, the disabled "Sign in" is
   grey text on white with no button shape. Apple's own sign-ins (Settings'
   Apple Account, iCloud for Windows' iOS sheet, App Store Connect) put
   grouped cells on the grouped background and one prominent button.
2. B. No mark of the app: a 34 pt "Hearth" and nothing else. Apple's
   own first screens show the app's icon over the title.
3. B. The Server screen is the same bare form with a pale "Continue" pill
   on grey.

### Home

demo-02-home (light, dark, xxxl).

4. A. At the largest text sizes Home runs off both edges: the three
   round actions (64 pt circles scaled by Dynamic Type, side by side)
   push the stack wider than the screen, and the Files-app card and
   Recent are cut ("Hearth in the", "ecent"). Nothing in Apple's apps
   ever clips at AX sizes.
5. B. The round quick actions stay iOS circles on the Mac (Finder and
   the Mac's Files-like apps have no such row: the toolbar's New does it).
6. B. Every Recent row has an Android "⋮" button (see 9).

### Files: the bar

demo-02-files, demo-03-documents, sort-01-menu.

7. A. Four controls crammed in one glass capsule, in an order that reads
   as random: Transfers (⇅), the avatar, New (+), Sort (another arrows
   glyph). Two arrow glyphs side by side mean nothing. Transfers shows
   even when there has never been a transfer. Apple's Files: "⋯" (view
   options and sort) and nothing else on the folder; transfers appear as
   a progress ring only while something moves.
8. B. The top of My files has no title (Files' own top says "Files" or
   the location's name in large type).

### Files: rows

9. A. The row's menu button is Android's vertical "⋮" (Fluent's
   more_vertical): on iPhone, iPad and in every Recent card. Apple's
   idiom is the horizontal ellipsis; Files itself puts the menu on a
   long press with a preview.
10. B. Folders show a chevron and the "⋮" beside it: two trailing marks
    on one row. Files' list rows show neither chevron nor button.
11. B. The row's separator stops short of the trailing edge (it is drawn
    under the row's tappable part, not under the button), so every line
    ends in a stub.
12. B. The long-press menu has no preview: Files and Photos lift the
    item's picture above the menu.
13. B. Thumbnails of documents (a white page) have no edge, so a page
    melts into the white list; Files draws a hairline round document
    thumbnails.
14. C. Swipes give no haptic as they cross the threshold, nor when the
    action runs; Mail's and Files' do.
15. B. The Mac draws the phone's 64 pt rows with 36 pt pictures (Finder:
    ~24 pt rows, 16 to 20 pt icons).

### Files: sheets, sharing, transfers

sharing-02-found, upload-02-conflict.

16. B. Sharing's People field calls up the keyboard's "Passwords" bar
    (iOS takes the field for a sign-in field).
17. C. Transfers' rows show the direction arrow in place of the file's
    kind; no progress bar while a transfer runs.

### Settings

demo-07-settings: native and grouped, close to Apple's. Kept.

### iPad and Mac

demo-02-home-ipad, demo-02-files-ipad, demo-02-home-mac,
demo-03-documents-mac.

18. B. The sidebar mixes icon sets: Home, Notes, Talk, Library in
    Fluent; the Files places (Recent, Favourites, Shared...) in SF
    Symbols, drawn at different weights side by side.
19. B. Home on iPad and the Mac stretches the phone's column across the
    full width (three circles far apart, a list of eight rows 900 pt
    wide).

### Web screens (Office, PDF, the reader; Notes, Talk, Library)

20. Office's, the PDF app's and the reader's frames: the app's bar with
    Done and the name, no white flash (WebPage.swift): kept. The PDF
    reader goes native with pdf-core's screens; Notes, Talk and the
    Library with their branches.

### File Provider

21. Hearth under Locations in the Files app (Maintainer's iPhone lists it);
    nothing of ours is drawn there. No change.

## Android

home, files, signin, settings, item-menu (phone, light, dark, large).

22. A. At font scale 2.0 the bottom bar's labels are cut to "Ho…",
    "Not…", "Libr…": Google's own bars stop scaling their labels at a
    point so they fit.
23. B. Two searches: the bar's search icon and the floating search field
    at the foot of the same screen (Files).
24. B. Dates carry the current year ("Nov 6, 2026"); Google's Files and
    Gmail leave this year out.
25. B. Sign-in's mark is a blue letter "H" drawn as text, not the app's
    icon.
26. C. Transfers' icon shows on every Files bar, also with no transfer.

## What polish-15 changes

Apple:
- Sign-in and Server: the grouped form on its own grouped background,
  the app's icon over the title, Sign in and Continue as the prominent
  button (1, 2, 3).
- Home: the quick actions in a grid that wraps at the largest sizes,
  the Files-app card stacked there; on the Mac no round actions (4, 5).
- Files' bar: New (+), then one "⋯" menu holding the sort; Transfers
  only while there are transfers; the avatar last (7). "Files" as the
  top's title (8).
- Rows: Fluent's more_horizontal; no chevron beside it; the separator to
  the trailing edge; the long-press menu with the thumbnail as preview;
  a hairline round thumbnails; haptics on swipes (9 to 14). Compact rows
  on the Mac (15).
- Sharing's People field no longer offered passwords (16).
- The sidebar's places in Fluent's icons (18). Home's column held to a
  readable width on iPad and the Mac (19).

Android:
- The bar's labels keep one line at any font scale (22); the bar's
  search icon goes where the floating field is (23); dates leave out the
  current year (24); sign-in shows the app's icon (25); Transfers only
  while there are transfers (26).

Not in this push, for the record: 17 (transfers' progress: with the
transfers screen's rework), the Mac's table view and an icon grid on
iPad (a view option of their own).

## Round two: redesign, not patches

Main's review of the first round's pictures (phone, largest text): the
tab labels fit and the dates are shorter, but Home still reads as a web
page: four big circles with wrapping labels, a permanent Files-app
banner, a grey Recent card, a search field floating over the tab bar and
a round button beside it. So:

27. A. Home is rebuilt as Google's Drive and Files and Apple's Files and
    Notes open. Android: a search bar at the top (the account's button
    at its end), Material's bottom navigation bar, New as the floating
    action button; Apple: the large title with search in the navigation
    bar, "+" and the account in the toolbar. No quick-action circles
    (upload, scan, a folder, a note are New's), no cards: Recent and
    Favourites are plain list rows under bold headings with "See all".
    The Files-app banner is a one-time tip row, shown on one Home only.
28. A. Android's floating search field and pill bar are gone everywhere:
    Files keeps the search button in its bar on phones too.
29. B. iPhone's place chips (a row of pills under the bar, Android's
    idiom) become a menu at the bar's start: the open place's icon, a tap
    lists the seven places with the open one checked; the place's name
    is the bar's title. Shared's segmented control goes with them.
30. B. Android Settings: Remove all downloads and Sign out were outlined
    buttons standing in the list; they are rows in the danger colour, as
    Google's settings end. Storage used takes the download icon (it had
    the check of a kept file), Version its number at the row's end.
31. A. The row's "⋯" on iPhone and iPad (the most un-Apple thing left,
    the lead's review): gone; the menu is a long press with the preview,
    and the swipes, as Files. Favourites' own lists drop the star. Names
    take one line, shortened in the middle (two broke mid-word at the
    largest text). Settings' action rows in the text colour with a
    chevron (they were accent-coloured link text).
