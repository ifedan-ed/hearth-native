# To do

Work agreed but not started, newest first.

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
  - Ringing a closed Android app: Firebase for com.danvics.hearth.talk
    (Maintainer, later: 2026-12-06), then the FCM message into
    CallPush.received. What he provides: in the Firebase console, an
    Android app with the package com.danvics.hearth.talk (and one with
    com.danvics.hearth, for Hearth's own pushes), and the
    google-services.json downloaded after both are added, put in
    the secrets folder. The project the existing Firebase project already exists with its
    service account's key on this server
    (the secrets folder; it holds the other
    apps, none of Hearth's): added there, that key serves Hearth's
    PUSH_FCM_SERVICE_ACCOUNT_FILE and nothing more is needed; in a new
    project, also a service account key with the Firebase Cloud
    Messaging API role (Project settings, Service accounts, Generate new
    private key).
  - The App Group group.com.danvics.hearth on Talk's App ID (Maintainer), then
    "Continue as <name>" on iPhone; associated domains for passkeys.
  - Stickers, GIFs and Copilot in a chat (the core first).

- Android: Report a problem (the app keeps no problem records yet: record
  the core's and the providers' failures as Apple's Diagnostics does,
  then the same one-tap send through the core's send_report).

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

- Android at 600 dp wide (a 7-inch tablet upright): Hearth's sidebar,
  places column and file list side by side leave the list a few
  characters wide (names cut to letters); Hearth Talk's chat pane beside
  the list is too narrow for its header and composer. Seen in the Play
  store screenshots (ci/lanes/android.sh store at 1200x1920, 2026-12-03).

