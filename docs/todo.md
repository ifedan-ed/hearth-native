# To do

Work agreed but not started, newest first.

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
