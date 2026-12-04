# To do

Work agreed but not started, newest first.

- Hearth Talk, after its first test build (2026-12-03):
  - Apple: testChat timed out once (light, largest text) evaluating the
    UI query over the sticker's full-screen viewer (Expo build 7a4123ba):
    find why the viewer's tree is slow there; the iPad Talk job to green.
  - Ringing a closed Android app: Firebase for com.danvics.hearth.talk
    (Maintainer), then the FCM message into CallPush.received.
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

