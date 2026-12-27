# To do

Work agreed but not started, newest first.

## Notes

- The diary's screens on iPhone, iPad and Mac (branch notes-diary) have not
  been compiled or seen: the Apple lanes on GitHub, testDiary among them,
  and its pictures in light, dark and the largest text.
- The diary on a real phone: a day written offline on two phones.

## Files app (iPhone)

- A new file saved into Hearth from another app and changed again before
  its first upload is confirmed (review of next-apps, 2026-12-22): if iOS
  then asks for the same item with the newer contents, the extension goes
  on with the first upload and says it is saved. An edit carries a stamp
  (size and time); a new file has none. See first, on a real iPhone, what
  iOS asks and whether a repeated request keeps the file's time: a stamp
  that changes by itself would bring a cancelled upload back.

## Tests

- testHeldIcon, run 51899895659, 2026-12-26: Upload files tapped in the menu
  did not open Hearth on iPhone dark-xxxl and iPad light-default; iPhone
  light-default and iPad dark-xxxl passed. The Home Screen never came to rest
  in the simulator (a minute's wait at every step).
- iPad, run 51789379136 on main (Hearth 1.6.8, Talk 0.2.9), 2026-12-26:
  testDemo, testShareALinkToANote and testHeldIcon failed by the tests' own
  taps (mended). testShareAVideoAndAPhotoToFiles: open, on an iPad Photos
  names no tile "Photo" (run 51899895659).
  testLibrary: the book's place, known. testCopilotDrawingOpens,
  testCopilotEditKeepsDraft and testDiary at the largest text: open. The
  Mac: testBell, testSystemActions as below, and testCopilotHistory ("no
  folder name field"). No Mac was free for the xxxl modes of iPhone light
  and dark and iPad light, nor for Talk on the iPad.
- Apple, full (iphone light-xxxl), run 51480484762 on main (Hearth 1.6.6),
  2026-12-24: testDemo's "settings.version" was not found while reading it.
- Apple, talk (ipad), same run: one to three tests in each of the four
  modes, different ones each time, went over their four minutes. The app
  was not busy: its main thread waited for events in the samples taken, its
  screens drawn. A slow runner is the likely cause; run them again.
- HearthKit on Linux, TalkStandinTests.typingShowsBothWays (run
  51474273484 on main, once, 2026-12-24): not signed in 46 ms after the
  password went, no reason kept. The test now says the reason.
- Android, CopilotFlowTest.selectCopyAndOpenALink (run 51393731184, tablet
  light, once, 2026-12-23): after the copy key the clipboard kept its old
  text for 20 s. The other modes and the next full run passed. Unproven.
- The test machine's emulators have no confirmed internet, so background transfers
  never start there: FilesActionsTest.itemActions stops at "keep offline"
  (16 of 16, 2026-12-23). Repeat such tests on GitHub.
- For the app itself: the same rule (WorkManager's CONNECTED network) may
  hold back uploads and downloads for a Hearth on a home network that has
  no internet. Seen only on those emulators; try it on a phone.

## Sharing in the apps

Found by the sharing walks of 27 December 2026 (Android; look at the iPhone
too):

- In a folder one may only view, New offers everything; New folder is then
  refused. Offer only what the folder allows.
- Where links must have a password (the sharing policy), the apps make a
  link without asking for one, so from the code it can only be refused. Ask
  for it first.
- Not in the apps, and the manual does not say so: a link's download limit,
  Hide download, its label, Send link by mail.
- iPhone: on GitHub's simulators the app can be busy for 1.5 to 16 seconds as
  the first long press of a fresh app begins, and then opens the folder in
  place of its menu (27 December 2026). The menu's code waits for nothing;
  the cause is not proven. The UI tests press again and print "NOTE: a long
  press on" in their log. Try the first long press after a restart on a real
  iPhone; if it is slow there too, look for what holds up the main thread.

## Talk

- Talk calls, someone taken out of a call (review of next-apps,
  2026-12-22): every phone still in it makes the next call key, where the
  web lets one device do it. Phones take call keys as they arrive, the web
  by Hearth's keySeq; two told out of order could leave phones and web
  unable to hear each other. Take none older than the one in use, read the
  call's keys again when a list brings room keys, and let one device make
  the key. Try it with two phones and the web.
- Talk (iPhone), the live check's outgoing call (simulator, runs of
  2026-12-17): CallKit asks the app to end its call 1.4 s after it starts
  (CXEndCallAction, not requested by the app: its log shows start, then
  the system's end). Compare the next live job's logs/call-service.txt
  with app-log.txt, and check on a real iPhone.
- Talk (iPhone), files from the web (branch talk-kinds, 2026-12-24): the
  screens are written and not compiled; run testFromTheWeb and testChat on
  a Mac. Look at the drawing opened (Quick Look shows its text) and at the
  HEIC and AVIF pictures.
- Talk, a file in a thread: on the iPhone a tap on it (or on a picture)
  does nothing there; it opens from the chat or Chat details.
- Talk (Android), a file no app on the phone opens: the tap does nothing.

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

Apple UI test failures left after Hearth 29 (Maintainer, 2026-12-13: note
the test-only ones and fix them later; each is marked "Known problem"
at its test in apple/HearthUITests/HearthUITests.swift). From runs
48932309839 (Mac), 48978095801 and 48985829082 (iPad), 48992778004
(iPhone).

- HearthKit on macOS (GitHub's quick job, run 49091420835):
  StandinTests aWipedDeviceRunsTheWipeAndSignsOut read the wipe's flag
  false once after the account was gone (suspected: the wipe closure
  runs after `account` turns nil); it held the branch's Talk jobs back
  until the job was run again. Marked "Known problem" at the test.
- Talk on iPad (run 49051639321, Talk 13's branch): testReplyAndCancel
  (and testFormatAndPreview's last step, run 49091420835)
  "the keyboard is lowered" in three of four modes while the screenshot
  shows no keyboard. The revised check requires a visible software key
  on iPad. Re-run both cases in all four modes. Also testLinks once (light default,
  the browser not seen opening) and testChat once (dark default, a UI
  query timed out). Run 49134322062: testHoldAndSwipe once on the iPad
  (light xxxl, "pinned.Ada did not appear"), and on the iPhone, dark
  default, the runner restarted after testHoldAndSwipe (testLinks' launch
  could not end the app; XCTest's own query held the main thread, the
  stall sample shows) and every test then passed, but the mode counts as
  failed. Marked "Known problem" at the tests in
  apple/TalkUITests/TalkUITests.swift.
- Talk on iPhone and iPad (run 50382706648). Repeat all four modes
  with the revised scrolling and keyboard checks. The old run lost
  five iPhone and seven iPad cases to the four-minute limit. On iPad
  some cases waited a minute for each animation to finish after sign-in.
  The available samples show an idle main thread during those waits.
  The time limit stays in place. The job summary now names the cases
  that exceed it.
- HearthKit on Linux (GitHub's linux job, run 49624991044):
  TalkStandinTests demoTalksWithBen found Ben's chat with no unread
  message (0, not 1) once; the same code passed the lane before and on
  the rerun. The two tests sharing Ben's chat now run in order.
  The first checks the read before either test sends a reply. Watch
  for recurrence on the Linux lane.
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
  landed on the keyboard. After an upper margin tap also opened
  Pages, the test now taps beside Read and checks both panels closed.
  Recheck all four modes after each close tap (pdf-01a-*,
  pdf-01b-before-contents).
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
  moves the chat. The test now uses the visible chat and composer
  bounds to position the wrapped answer. Recheck both xxxl modes.
- Mac, testCopilot, testCopilotParity, testCopilotDrawingOpens: the
  first Home after sign-in had no Copilot button, an app bug, fixed
  (branch mac-copilot-button: availability read from the app; run
  49053782035 found copilot.open and the Copilot opened and answered).
  Run 50724545015 showed the Summary and a 55 point overrun of the
  sheet. Repeat with the adjusted height, visible step checks and
  Mac scroll wheel and menus.
- Mac, testBell: the notification stays after Delete. Suspected: the
  test's menuItems["Delete"].firstMatch is the menu bar's Edit > Delete,
  not the row's context menu.
- Mac, testNotes. The table was drawn inside a text area with no
  accessible controls. Verify the cells, row creation and saved table.
- Mac, testOffice. Check the visible value of office.new.file. Its
  identifier and value were present in run 50724545015.
- Mac, testPdf. Run 50693305398 put Close and Contents below the
  window and left out the other actions. Check the new reader header
  in light and dark with a small window. Verify the form and signing
  steps through to the saved copy.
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
  Seen on 1.6.7 (51545245575, iPad dark): testLibrary's book opened with
  its place two paragraphs below the page's top, under the bar's end, and
  the paragraph above was told as the place: a book left and opened again
  on an iPad may go back a little each time. Aa is a card there that a
  swipe down leaves open, so the tap on Close only closed the card.
  The rest of that run's iPad jobs (dark and light at the largest text):
  the same tests, and testCopilotEditKeepsDraft ("The original question's
  Edit is covered"); testCopilotFollowsAfterContinue once in light
  (copilot.jump); no result, out of time, for testNotesPaste, testLibrary,
  testCopyAndTrash and testCaptureAndScan.
- iPhone, the same run (51545245575): each mode passed all but one or two.
  Out of time, a different test each time: testCaptureAndScan (light),
  testStalledUploadRecovers (light, largest text), testOffice (dark,
  largest text). testCopilotDrawingOpens once (dark, largest text): the
  system's viewer still said Loading when the test tapped Done, and stayed
  open; the test could wait for the picture and tap Done again.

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
  Recent holds the same file). Each to be fixed and put back.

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

- Back in both apps on both phones goes to the screen one came from, with
  its scroll, filter, tab and search words, and to the natural parent only
  when a page was opened from outside; an open viewer closes first, and
  unsaved changes still ask. The web has this since 24 December 2026 (its
  AGENTS.md, docs/design.md, web/src/lib/router.tsx goBack); the apps'
  screens are to be checked against it.
