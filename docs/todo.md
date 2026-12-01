# To do

Work agreed but not started, newest first.

- The Files app's Hearth (testFilesApp, build 13's progress entry): the
  extension's init never runs on the simulator; find why (principal
  class, the domain added disabled, the extension's launch) and prove it
  on Maintainer's iPhone.
- Build 14: offline-fav-sort (18297bc/85acbc7, its Apple lane unproven;
  the Library chip in its place chips), app-inset (74c0920), Report a
  problem uploaded to Hearth (POST /api/v1/apps/native/reports, listed
  for admins, purged after 30 days; the share sheet only offline), /mail
  out of Hearth's app links (internal/nativeapp/association.go) with the
  apps opening any /mail link in the browser.

- Talk natively (2026-11-29): Talk is Hearth's web Talk in the app's frame
  for now. Later: a native Talk screen, calls through the system
  (CallKit on Apple, ConnectionService on Android) over the LiveKit calls
  the web is getting, and an unread count on Talk's tab (the core needs
  the rooms' unread from GET /talk/rooms first).
