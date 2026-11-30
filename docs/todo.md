# To do

Work agreed but not started, newest first.

- iPad: a crash in SwiftUI's split view (NavigationColumnState
  .boundPathChange, an unexpected error) seen once in the UI tests
  (Apple run 13, 2026-11-30) when the sidebar was tapped while Files'
  stack had /Big open: a sidebar row may have been the folder shown.
  To reproduce by hand and fix in SplitShell's detail (its stack's path
  when the selection changes).

- Talk natively (2026-11-29): Talk is Hearth's web Talk in the app's frame
  for now. Later: a native Talk screen, calls through the system
  (CallKit on Apple, ConnectionService on Android) over the LiveKit calls
  the web is getting, and an unread count on Talk's tab (the core needs
  the rooms' unread from GET /talk/rooms first).
