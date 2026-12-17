# To do

Work agreed but not started, newest first.

## Talk

- Talk (iPhone), the live check's outgoing call (simulator, runs of
  2026-12-17): CallKit asks the app to end its call 1.4 s after it starts
  (CXEndCallAction, not requested by the app: its log shows start, then
  the system's end). Next: capture callservicesd's log in
  ci/apple/talk-live.sh and see why; check on a real iPhone.
- Talk (web), link previews: the web composer sends no link preview, so
  links from the web have no card in the apps (the apps make their own).

- Talk calls, reconnect after the network returns (Android live check on
  the x86 emulator, 2026-12-17, airplane mode on 15 s): Reconnecting showed
  for 23.6 s. Of that, after airplane mode went off, the emulator's Wi-Fi
  took 4.1 s to be the default network again; then the call stayed idle
  4.9 s (LiveKit's own retry wait: nothing in the app's log until its new
  signal socket), and the full reconnect took 1.5 s, live 6.4 s after the
  network was back. To cut the 4.9 s: on ConnectivityManager's default
  network becoming available while Reconnecting, have the engine rejoin at
  once (the SDK has no public "retry now"; a rejoin through move() is the
  likely way, with a fresh token). iPhone (NWPathMonitor) not measured yet.

- Talk (Android), transcribing a web voice note (live check on the x86
  emulator, 2026-12-17): the platform's software decoder for the note's codec
  failed on the first sample ("work failed to complete: 14", then the codec
  uninitialised) and, the sample being read straight into the decoder's
  freed buffer, the app crashed (SIGSEGV in readSampleData). The crash is
  fixed (samples read into memory of our own first); why the decoder
  rejects the web's voice note is not known yet, so that note gets no
  transcript on such phones. Next: keep the note's file from a run and
  decode it on a phone and the emulator.

## Test stability (later)

- Talk (Android), MeetingLinkTest.aGuestJoinsThroughTheLobby (GitHub's
  phone emulator, dark, the talk-14b push run of 2026-12-17; light and
  large passed there, all six modes on the x86 emulator the same day):
  after Continue the join choice (meeting-join-audio) did not show within
  20 s. Nothing in Talk 14 touched the meeting screens. Next: its
  screenshot from a failing run, or HN_UI_REPEAT=20 on it.

- Talk (Android), ChatActionsTest.sendLater (the test machine, phone dark,
  2026-12-16, once in six modes; light, large and the tablet's three
  passed): the hold on Send right after the text was typed opened no Send
  later menu (later-menu never came; the screenshot shows the text in the
  field, the keyboard up). Test timing, not the app: a person's hold
  opens it. Next: wait for the keyboard to settle before the hold, or
  repeat with HN_UI_REPEAT=20 to see how often.

- Apple, iPhone light xxxl (run 49655860386, branch copilot-follow-apple,
  2026-12-16): testCopilotFollowsAfterContinue ran out of time because
  the app never went idle from Home on ("App animations complete
  notification not received" at every step, 60 s each); the other three
  modes and the iPad passed it. Something on Home kept animating once;
  not seen again yet.
- HearthKit on Linux (the test machine's swift lane, 2026-12-15, branch
  live-events): SystemRouteTests theIndexHearsOfTheStartSignInChanges-
  AndListsReadAgain (heard 1, not 2, after a fixed 50 ms) and
  NotesIndexTests spotlightFollowsTheDevicesNotes (p1 still held after
  its delete) failed in the whole suite in both runs and passed 10 of 10
  alone (HN_SWIFT_TESTS, HN_SWIFT_REPEAT). Suspected: their fixed waits
  on the main actor, with the stand-in suites' folders now redrawn by
  the live connection beside them. Marked "Known problem" at the tests.

Apple UI test failures left after Hearth 29 (Maintainer, 2026-12-13: note
the test-only ones and fix them later; each is marked "Known problem"
at its test in apple/HearthUITests/HearthUITests.swift). From runs
48932309839 (Mac), 48978095801 and 48985829082 (iPad), 48992778004
(iPhone).

- Android CopilotFlowTest on the test machine's tablet in light (the first
  mode after the tablet boots), 2026-12-14: once followsAfterContinue's
  Continue did not show within 20 s of Stop and askWatchTheStepsAndRead-
  TheAnswer then never saw the working steps; once (a repeat run)
  followsOnlyAtTheEnd found Jump to latest gone after the keyboard, which
  is right when the answer ended meanwhile (the check now asks that only
  while the answer is written). Every other mode and the phone passed.
  Again on branch live-events (2026-12-15): the whole lane's tablet in
  large (askWatchTheStepsAndReadTheAnswer, followsOnlyAtTheEnd: the
  answer finished before the check) and, the Copilot alone, the tablet's
  light; the phone's three modes and the other tablet modes passed.
  Marked "Known problem" at the tests.
- HearthKit on Linux (GitHub's linux job, run 49185377204):
  PdfStandinTests lockedFormSignedInItsField found markId 500 on the web
  where the signature it added was 501 (suspected: another test's
  signature on the shared stand-in in between); the test machine's swift lane
  and the release branch's linux job passed it. Marked "Known problem".
- Core, the stand-in's notes test lists_and_groups: Groceries is
  stamped 40 minutes before now, so a run between midnight and 00:40
  UTC finds it under Previous7, not Today (the test machine's core lane,
  2026-12-14 00:27). Marked "Known problem" at the test.
- HearthKit on macOS (GitHub's quick job, run 49091420835):
  StandinTests aWipedDeviceRunsTheWipeAndSignsOut read the wipe's flag
  false once after the account was gone (suspected: the wipe closure
  runs after `account` turns nil); it held the branch's Talk jobs back
  until the job was run again. Marked "Known problem" at the test.
- Talk on iPad (run 49051639321, Talk 13's branch): testReplyAndCancel
  (and testFormatAndPreview's last step, run 49091420835)
  "the keyboard is lowered" in three of four modes while the screenshot
  shows no keyboard (keyboardShown() suspected of counting the keyboard
  bar the composer's UITextView leaves); testLinks once (light default,
  the browser not seen opening) and testChat once (dark default, a UI
  query timed out). Run 49134322062: testHoldAndSwipe once on the iPad
  (light xxxl, "pinned.Ada did not appear"), and on the iPhone, dark
  default, the runner restarted after testHoldAndSwipe (testLinks' launch
  could not end the app; XCTest's own query held the main thread, the
  stall sample shows) and every test then passed, but the mode counts as
  failed. Marked "Known problem" at the tests in
  apple/TalkUITests/TalkUITests.swift.
- HearthKit on Linux (GitHub's linux job, run 49624991044):
  TalkStandinTests demoTalksWithBen found Ben's chat with no unread
  message (0, not 1) once; the same code passed the lane before and on
  the rerun. Suspected: another suite on the shared stand-in read the
  chat first. Marked "Known problem" at the test.
- iPhone, testNotes (run 49624991044, light default once): the tap on
  New note after going back from the note made no note and opened
  nothing within 15 s (failed-note.text: the list as it was). The other
  three modes, and all four in run 49521495222, passed the step.
  Suspected: the tap landed while the back navigation was still
  settling. Check whether a tap on New during the pop is lost in the
  app too.
- Notes on iPhone, testNotesFolderNewAndDelete since the live connection
  (runs 49789545784, 49847069824, every mode): once the lists' count has
  held for 5 s (3), opening a folder brings one whole read more (6), with
  no new event stream and no write to files. Harmless (one read too
  many). Suspected: the screen's own refreshIfStale not counting the
  core's live read as fresh, or the reverse; the start also reads twice
  (the screen's refresh and the opening's). Marked "Known problem" at
  the test (XCTExpectFailure, not strict).
- iPad, testCopilot (run 49849664843, dark default once): the live
  line ("Thinking") showed on screen in 03-working, the chat at the new
  turn, but the tap on copilot.working 5 s later found it with no frame
  ({inf, inf}) after a 15 s query, three times. The other iPad modes
  and the iPhone passed. Suspected: XCTest catching the line as its
  step changed, on a slow runner. Same run, iPhone light xxxl:
  testShareALinkToANote did not find Hearth in Safari's share sheet.
  Marked "Known problem" at testCopilot.
- Talk, testOwnCallNeverRings (run 49483656818, iPhone and iPad once
  each, passed on retry; run 49151083141 twice): "Failed to terminate
  com.danvics.hearth.talk" at launch(), as testLinks' launch in run
  49134322062. Same run: the iPad's keyboard flake in testReplyAndCancel
  and testFormatAndPreview again, and on the iPhone testFormatAndPreview
  once "Failed to get matching snapshot: Timed out while evaluating UI
  query". Marked "Known problem" at the test.
- The full job on iPhone and iPad ran into GitHub's six-hour limit with
  no log kept on main's runs since 2026-12-13 (49057911199, 49160048855,
  49483656818), before the live connection. Not a hang: run 49679496703,
  with each mode stopped at 90 minutes and its test named, showed every
  mode still walking the suite in order (testShare..., testStalled...,
  testUpload... at 90 minutes); four modes of 90 minutes and more do not
  fit one job. The full job now runs one job per device and mode. Also
  seen: macOS jobs cancelled after 15 minutes with no runner given (runs
  49570280184, 49624991044), passed on a rerun.
- iPad, testPdf's contents (pdf.outline.1), all four modes: the
  simulator's software keyboard covers the lower half and the More menu
  is still open; the test's blind tap to close the menu (dx 0.5, dy 0.9)
  lands on the keyboard. Suspected: that coordinate tap (or one before
  it) falls on the form's text field. Fix: a shared helper that closes
  menus and dismisses the keyboard before a tap; check whether a tap on
  the page while reading should ever focus a field (if so, an app bug).
  testPdf now takes screenshots after each close tap (pdf-01a-*,
  pdf-01b-before-contents) to show, on the next full run, which tap
  brings the keyboard up.
- iPad, photo shares (testShareAVideoAndAPhotoToFiles "no Select in
  Photos" and no "Photo" tile, testShareTwoPhotosToANote and
  testShareFivePhotosToAFolder "no outcome after Save",
  testShareOnePhotoToFiles kAXErrorServerNotFound): the same keyboard
  is suspected in some; Photos' own screens in the others.
- iPhone, testShareAVideoAndAPhotoToFiles, light default once: the sheet
  held only the photo ("1 is not 2"). Suspected: the film's tap in
  Photos' Select not taken; check that both tiles show as selected
  before Share, and tap again if not.
- iPhone, testCopilotSelect at the largest text, one xxxl mode per run:
  the answer's top stays at y 344 and showTop's 84-point drag never
  moves the chat. Suspected: settle timing; wait for the chat to stop
  laying out (hittable, frame unchanged) and drag at least a swipe's
  length.
- Mac, testCopilot, testCopilotParity, testCopilotDrawingOpens: the
  first Home after sign-in had no Copilot button, an app bug, fixed
  (branch mac-copilot-button: availability read from the app; run
  49053782035 found copilot.open and the Copilot opened and answered).
  The three now fail at later steps: copilot.summary not appearing after
  the live line's tap, "Unable to find hit point" for copilot.turns and
  for the app. Suspected: the Copilot sheet (at least 860 x 600) is
  taller than the runner's window, as the PDF sheet is.
- Mac, testBell: the notification stays after Delete. Suspected: the
  test's menuItems["Delete"].firstMatch is the menu bar's Edit > Delete,
  not the row's context menu.
- Mac, testNotes: note.block.table never found though the table is made
  (screenshot). Suspected: the block's identifier is not reported on
  the Mac.
- Mac, testOffice: office.new.file's label is "". Suspected: a Text's
  words are its value on the Mac, not its label.
- Mac, testPdf: pdf.pages and pdf.more not found; the PDF sheet (at
  least 900 x 640) is taller than the runner's window and its bar falls
  outside it. Suspected: the runner's small screen. Check on a real Mac
  whether a small window loses the bar too (then an app bug).
- Mac, testSystemActions: hearth:///search opens Files with an empty
  search field. An app problem. Runs 49053782035 and 49066720535: one
  window, My files selected, the field empty and the stack's query empty
  from the first sample (the list, not results, is shown). Not opening
  the field on the Mac did not help (reverted). Next: log each write of
  FilesStack's query in a test build (from the route, from the field)
  to see whether the toolbar's field writes its empty words back after
  the phrase is set; then hold the phrase until the field has it.
- Also failing on iPad before Hearth 29 and not looked at here:
  testContactsSetup, testCopilotParity, testCopilotLinkAndScroll,
  testCopilotDrawingOpens, testSharing, testLibrary, testBudgetsPrepare.

- GitHub's phone emulator job loses adb at a mode switch (2026-12-05):
  run 47506822655 (build 16 candidate 5d0dbbe5) attempts 1 and 2 passed
  the light pass (OK, 40 tests), switched to dark, and 6 to 8 s later
  `adb shell am instrument` ended with exit 255 before BackgroundWorkTest
  started; the emulator was still there to be killed, and its log shows
  "Failed to find ColorBuffer" errors through the run. Attempt 3 passed
  every mode, as did 7b70a5f2's run; the phone job at 50e69a78 dropped
  the same way at the large pass's start. The x86 and Dell emulators
  (KVM, the same lane) never have. The lane now waits for the device
  after each mode switch and records an adb loss as a failed run with
  its logcat instead of stopping (ci/lanes/android.sh device_ready).
  Still to do: find why the software-drawn emulator drops (try
  -gpu swangle_indirect, or more RAM for the AVD) from that logcat.

- Hearth Talk, after its first test build (2026-12-03):
  - Apple: the chat column is a plain VStack since the xxxl freeze
    (2026-12-05, fix-talk-xxxl-freeze): every row read is laid out, a
    page of 50 at first and one more per scroll to the top. Measure a
    chat scrolled back many pages on a phone; if it is slow, a lazy
    column needs rows whose height SwiftUI can know before it places
    them (the lazy stack's re-estimates were the loop).
  - Apple, iPad: some runs wait 60 s for "App animations complete" at
    every step from sign-in on and hit the four-minute allowance
    (e84a7050, e65cd1fc's testListAndPlaces, 2a64374d light:default);
    the screen shows nothing moving. Find what keeps animating. The
    stall sampler caught it in 46df3b01 (testCall, the first test of
    both light modes, after sign-in's submit): HearthTalk at 0% CPU, its
    main thread waiting in the run loop, the chat list drawn: the app
    is idle, XCTest's wait for "animations complete" is what hangs.
  - The App Group group.com.danvics.hearth on Talk's App ID (Maintainer), then
    "Continue as <name>" on iPhone; associated domains for passkeys.
  - Stickers, GIFs and Copilot in a chat (the core first).

- Quarantined Apple UI tests (skipped unless HN_QUARANTINED=1, so the
  lane's result means something): testContactsSystem1Install (Safari's
  and Settings' screens time out on GitHub's simulators),
  testContactsSystem2Apps (Contacts shows no synced card there),
  testFilesApp (the simulator's File Provider never starts; Hearth lists
  in the Files app on Maintainer's iPhone); on iPad only, testOfflineDownloads
  and testFavouritesBothWays (the swipe finds a row out of view: Home's
  Recent holds the same file). Android: UpdateFlowTest's
  offeredCheckedConfirmedBySystem (the system's installer screen is not
  always closed on GitHub's phone emulator and stays over every later
  step of the lane). Each to be fixed and put back.

- testFilesApp on the simulator: the extension's init never runs (the
  domain listed "disabled", -1000). Maintainer's iPhone on build 12 lists
  Hearth in the Files app (its records: start ready, top 45 items, a
  folder 19 items), so this looks like the simulator's ad hoc signing;
  check that (signing, entitlements on the simulator) before changing
  the extension.
- Build 14: offline-fav-sort (18297bc/85acbc7, its Apple lane unproven;
  the Library chip in its place chips), app-inset (74c0920), Report a
  problem uploaded to Hearth (POST /api/v1/apps/native/reports, listed
  for admins, purged after 30 days; the share sheet only offline), /mail
  out of Hearth's app links (internal/nativeapp/association.go) with the
  apps opening any /mail link in the browser; the bar: Home, Files,
  Notes, Talk, Library (Mail out of the apps; Talk leaves when Hearth
  Talk ships); the stand-in serving a Notes page like Hearth's, so the
  shots and tests show it; Notes in the app checked on live.

- Talk natively (2026-11-29): Talk is Hearth's web Talk in the app's frame
  for now. Later: a native Talk screen, calls through the system
  (CallKit on Apple, ConnectionService on Android) over the LiveKit calls
  the web is getting, and an unread count on Talk's tab (the core needs
  the rooms' unread from GET /talk/rooms first).
