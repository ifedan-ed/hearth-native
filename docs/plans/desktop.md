# Hearth Desktop

State (2026-12-15): N5 under way. The real service is in: hearth-sync's
desktop host (merged there as e6c654e, pinned in desktop/HEARTH_SYNC_REV
and its public mirror's commit) gives asks 1, 3, 4 and 7; the
shared crate reads its lines field for field; the end-to-end run
(ci/desktop-e2e, core/crates/desktop/tests/live.rs) passes on the test machine
against a throwaway Hearth. Linux is complete on the real service;
Windows and the Mac still draw against the stand-in, since the engine
has a file system for Linux only (ask 5). No public release before the
sync engine's 7-day soak passes.

Hearth's own desktop app for Windows, macOS and Linux (Maintainer,
2026-12-04: "I need hearth desktop"; no fork of the Nextcloud client).
It keeps a folder on the computer and the person's Hearth files the same,
with a tray (menu bar) icon, a small window and settings, at the polish of
Dropbox's and OneDrive's clients. The engine is Hearth's sync engine
(projects/hearth-sync); this plan is everything around it.

The engine's own plan is Hearth's docs/sync.md: 6.2 (a service and a
tray), 4.6 (signing in a device), 6.6 (files on demand) and 12 (signing
and stores). Where this plan and that one meet, that one decides for the
engine; this one for the apps.

## 1. The shape

Two programs per computer, as sync.md 6.2 has it:

    the app (one per OS, native UI)          the sync service (one per account)
    ------------------------------           ---------------------------------
    tray / menu bar icon, window,            hearth-sync run --home <account>
    sign-in, settings, activity,    <---->   the engine, the watcher, the
    conflicts, selective sync,      control  transfers, the state database,
    updates                         socket   the device's token

- The service is hearth-sync's own host (crates/cli `run`), unchanged in
  kind: one process per account (one home is one synced folder and one
  device), headless, started at sign-in by the OS. It syncs whether the
  app is open, closed, crashed or being updated.
- The app draws, and asks the service. It never touches the engine, the
  state database or the token. It reaches the service through the
  service's control endpoint: one line of JSON asked, one answered, per
  connection (crates/cli/src/control.rs). A Unix socket in the home
  (mode 0600) on Linux and macOS, a named pipe limited to the same person
  on Windows.
- The shared Rust code of the apps is one crate in the core,
  `hearth-core-desktop` (core/crates/desktop): the control protocol's
  types and client, the tray state, accounts, settings, the sign-in
  driver, the QR code of a sign-in page, the updates check. Linux's app
  links it as Rust; Windows' (C#) and the Mac's (Swift) through
  `hearth-core-desktop-ffi` (UniFFI 0.32: Swift, and C# with
  uniffi-bindgen-cs 0.12, docs/decisions.md "UniFFI 0.32 for every
  platform"). It is not linked into the phone apps (their size budget).
- A stand-in service (core/crates/desktop-standin, `hearth-sync-standin`)
  answers the same commands and the same control protocol with scenes
  (up to date, syncing, paused, offline, conflicts, a large removal
  waiting, stopped, a sign-in that is allowed or denied). Every screen is
  built and tested against it. Dropping the engine in is pointing the
  app at the real `hearth-sync` program instead: nothing in the app
  changes.

## 2. Each OS

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| UI | WinUI 3 (Windows App SDK), C#, Fluent 2, Mica | the existing Hearth app's Mac target (SwiftUI, HIG) | GTK 4 + libadwaita (Rust, gtk4-rs), GNOME HIG |
| Tray | notification area icon (Shell_NotifyIcon through H.NotifyIcon.WinUI), a flyout window as OneDrive's | MenuBarExtra (window style) | StatusNotifierItem (ksni), its menu; the window is the app's main window |
| Service | `hearth-sync.exe run`, started by the app at sign-in (the package's StartupTask) | LaunchAgent (SMAppService) | systemd user unit (XDG autostart where there is no systemd) |
| Control | named pipe `\\.\pipe\hearth-sync-<account>-<hash>` (section 5, ask 8) | Unix socket in the home | Unix socket in the home |
| Token | Credential Manager | Keychain | Secret Service; a file only by the one explicit setting (sync.md 4.6) |
| Folder, first version | a plain folder (`%USERPROFILE%\Hearth`) | a plain folder (`~/Hearth`) | a plain folder (`~/Hearth`) |
| Files on demand, later | Cloud Files API: a registered sync root, placeholders, Explorer's cloud, tick and pin states | File Provider (replicated), the folder under ~/Library/CloudStorage | FUSE, last |
| File manager states, later | from the Cloud Files states | from File Provider | a Nautilus and a Dolphin extension |
| Installers | MSIX through the Microsoft Store (the Store signs and updates); the same MSIX on winget | universal, signed and notarised .app in a DMG (Developer ID, needed from Maintainer) | Flatpak from Hearth's own repository; AppImage; deb |
| In-app updater | none in the Store build; on in the side-loaded MSIX | on | AppImage only (Flatpak and deb update from their repositories) |

Files on demand comes when sync.md 6.6 says: after plain sync has been in
daily use, with its own gates, since that is where sync clients lose
files. Its engine part (fetching on open, pinning) is the engine's; the
app's part is per OS: the "Always keep on this device" and "Free up
space" actions, and the states Explorer and Finder already draw. The
first version's folder is plain on every OS.

Linux on GNOME: GNOME shows no tray icons without the AppIndicator
extension (Ubuntu and Fedora's default installs carry it). Without a tray
host the app keeps its window in the background portal's list and its
notifications; closing the window does not stop syncing (the service
does that). Flatpak: the app needs the host's `hearth-sync` service
outside the sandbox (sync.md 6.2: the sandbox strains against a sync
client), so the Flatpak installs the service as a systemd user unit
through the background portal and talks to it over the socket in the
home, which is the one path it is granted.

## 3. Screens

The same set everywhere; each drawn in the OS's own way. Label and
control only; no sentences telling the person what to do.

1. Sign in: Server (empty, typed by the person, checked to be a Hearth,
   then kept and offered again), the folder (default `Hearth` in the
   home folder, Change...), Continue. Then the grant: Hearth's page opens
   in the system browser (passwords, second factors and passkeys stay
   there, as on the phones); for a code grant only, the window shows the
   page's QR code for a phone that is signed in and the code (a browser
   grant's page is opened on this computer and never shown to carry
   elsewhere: sync-api.md 3.1); Cancel. Allowed: the first sync starts and the
   window shows the tray's panel. Denied or expired: back, with the
   reason.
2. The tray panel (Windows' flyout, the Mac's menu bar window, Linux's
   window): the state line with its icon (Up to date, Syncing N files,
   Paused, Offline, Needs attention), the transfers in progress with
   their progress, recent activity (name, folder, what happened, when;
   Open, Show in folder), and at the foot Open folder, Open Hearth,
   Pause/Resume, Settings, Quit.
3. Needs attention: the service's stop reasons and the large removal
   that waits (count, examples, "this device" or "Hearth"), with Allow
   and, for the others, the one action each needs (Confirm server,
   Confirm folder, Try again). Items not synced, with their reasons.
4. Conflicts: each conflict copy (its name, the original beside it, the
   device and time from its name), Open both, Show in folder, Keep this
   copy (the other goes to the OS's trash), Keep both.
5. Settings, in the OS's own settings form:
   - Account: the person, the server, the device's name, the folder;
     Sign out (disconnect; the folder stays), Add account.
   - Folders: selective sync, a tree of Hearth's folders with checks
     (`folders`, `folders exclude|include`); waiting choices shown.
   - Network: upload and download limits (none, or a rate in KB/s).
   - General: start at login, notifications, updates (version, Check now,
     install when one is offered).
6. The about box is the OS's own (version, licence).

The tray icon's states: up to date, syncing (animated), paused, offline,
needs attention, signed out. Fluent System Icons from design/icons.json
(tools/icons/generate.py writes each OS's files), monochrome where the
OS draws tray icons monochrome (macOS, GNOME), the accent colour only on
the attention badge.

## 4. The shared crate

`hearth-core-desktop`, one module per job, no UI:

- `protocol`: the control protocol's request and reply types, as the
  service writes them (crates/cli control.rs and status.rs in
  hearth-sync). Kept equal by a contract test that reads fixtures the
  real service wrote; when hearth-sync publishes its protocol as a crate
  of its own, this module becomes a re-export.
- `link`: one request, one reply, over the endpoint of an account's
  service; a service that is not running is an answer of its own, not an
  error.
- `tray`: the tray state and its one-line label from a status report
  (a pure function, tested per state).
- `accounts`: the accounts this app connected (server, user, folder, the
  service's home), in the app's config folder.
- `settings`: the app's own settings (start at login, notifications,
  limits), one explicit value each, saved whole.
- `connect`: the sign-in driver: starts the service's `connect` in its
  machine mode and turns its lines into grant, connected, denied,
  expired or failed.
- `qr`: the QR code of the grant's page as a square of modules each app
  draws.
- `updates`: the desktop's use of hearth-core-updates (platform
  `windows`, `macos` or `linux`, package `com.danvics.hearth.desktop`).

## 5. What the service must add (asks to hearth-sync)

The app needs these from the service. Done in hearth-sync (the desktop
host, merged 2026-12-15 as e6c654e): 1 (`connect --events`), 3 (`activity` and
`transfers`), 4 (the limits in force in the status; the `limits`
request was already there, with `keep`, `off` and `to`), 7
(`stop_kind`, with the engine's own kinds: `mass_change`,
`temp_folder_unreadable` and `volume_changed` beside the ones below; the
engine has no "disk full" stop: a full disk lists the downloads that do
not fit and goes on). Ask 5 on Windows starts with one engine decision: Windows has no atomic
swap of two names, and the engine's replace of a file by a download
rests on one (hearth-sync docs/core-design.md, the volume probe's open
Windows item: the layer chooses the call, proves on NTFS that the
replaced file ends whole under the temporary name with nothing half
done, and the probe measures it). Then the Windows `Fs` (names held to
NTFS's rules, long paths, sharing violations as "in use"), its watcher
(ReadDirectoryChangesW), the host on Windows (the home's rights, the
named pipe of ask 8, the stop), each through hearth-sync's second
reading, and a GitHub Windows run that installs the MSIX and syncs with
a throwaway Hearth. Open: 2 (the token is kept in its file,
`--token-store file`, the one store the service has), 5, 6, 8 and 9 (the
service refuses `release_latest` and the updater shows that).

1. `connect --events`: the grant as JSON lines on stdout (`grant`
   with the page, the code and the expiry; then `connected` with the
   user and the device, or `denied`, `expired`, `failed` with the
   reason), no browser opened by the service (the app opens it and shows
   the QR code).
2. `--token-store system`: Credential Manager, Keychain, Secret Service
   (sync.md 4.6 already plans it).
3. In the status report: `activity` (the last 50 finished operations:
   path, kind, when) and `transfers` (path, direction, bytes done, size).
4. A `limits` request: upload and download rates, kept in the home's
   settings.
5. Windows and macOS: the file system crate and the named pipe (sync.md
   6.2; Linux first by Maintainer's order of 2026-11-24).
6. The protocol types as a crate the app can depend on
   (`hearth-sync-control`), so they are not written twice.
7. In the status report: `stop_kind`, the engine's `StopReason` by name
   or `PauseReason` (`signed_out`, `client_refused`, `forbidden`,
   `api_version`, `instance_changed`, `root_unavailable`, `disk_full`;
   a kind the app does not know reads as `other`), so the app offers the one action
   each stop needs (Confirm server, Confirm folder, Sign in again, Try
   again) without reading the sentence. Until then a stop is offered
   Try again.
8. On Windows the pipe is `\\.\pipe\hearth-sync-<account>-<hash>`, the
   hash of the `--home` path (FNV-1a, 64 bits, hex): pipe names are one
   namespace for the whole computer, and account ids are each person's
   own (hearth-core-desktop's `link::pipe_name`).
9. `release_latest {platform}` (answered `release {latest: {manifest,
   signature} | null}`, Hearth's answer passed on unchanged) and
   `release_fetch {path, dest}` (the file written to `dest`): the
   updater's courier, with the device's sync token.

## 6. Updates

The signed manifest of hearth-core-updates (docs/decisions.md, "In-app
updates"), one per desktop platform (`windows`, `macos`, `linux`, package
`com.danvics.hearth.desktop`), published by release/release.sh.
hearth-core-desktop's `updates` does the checks (the phones' own) over
a fetcher the app hands in; whether a build updates itself is one
setting per build (Store, repository, or downloaded from Hearth).

Decided 2026-12-05: Hearth's desktop platforms' release addresses
(`releases/{windows,macos,linux}/latest` and their files) also accept a
sync device's token, read-only, and nothing else of the releases does;
no new public address. The app asks its service, which holds the
token (`release_latest`, `release_fetch`: ask 9 below), and checks the
manifest and the file itself; the service is only a courier.
The app asks Hearth, verifies the manifest against the release key built
in, downloads and checks the file, then: Windows side-loaded MSIX,
App Installer; Mac, the new .app replaces the old after its signature is
checked (as Sparkle does, without Sparkle); AppImage, the new file
replaces the old. The service is told to stop between two steps first
and is started again by the new app. Store, Flatpak and deb builds have
no updater.

## 7. Builds and tests

- The shared crates: the core lane (ci/lanes/core.sh) and core.yml, like
  every core crate.
- Linux: `desktop/linux` (its own Cargo workspace: GTK stays out of the
  core's). ci/lanes/desktop-linux.sh on the test machine and
  .github/workflows/desktop-linux.yml: clippy, tests, and every
  screen in light, dark and the largest text against the stand-in,
  rendered by the app itself to PNG under Xvfb (GTK draws its own title
  bar, so the picture is the whole window).
- Windows: `desktop/windows` (a .NET solution: the app and its UI tests).
  .github/workflows/desktop-windows.yml on GitHub's free Windows runners: the core
  for x64 and arm64, the C# bindings, the build, the tests, the
  screenshots of each screen (light, dark, the largest text) against the
  stand-in, and the MSIX.
- macOS: the Hearth app's Mac target (apple/), the menu bar and settings
  scenes; .github/workflows/desktop-mac.yml on GitHub's macOS runners or an EAS macOS worker (ci/eas-run.sh,
  started by the main session).
- Live: a temporary Hearth account per run, made and deleted, never
  Maintainer's; once the engine lands, the same flows against the real
  service and Hearth.

Speed budgets (tests that fail): the tray panel shows within 150 ms of a
click with the service running; a status ask answers within 20 ms on an
idle service; the app idles under 60 MB of memory with its window closed
(sync.md 6.2: nothing heavy in memory while the window is closed).

## 8. Steps

1. This plan; the shared crate and the stand-in with their tests.
2. Linux, Windows and the Mac's shells against the stand-in, every
   screen pictured on each OS.
3. CI on the public mirror for all three.
4. The engine lands: the real service in place of the stand-in, the
   end-to-end runs on Linux first (Maintainer's order), then Windows, then
   macOS. Linux done 2026-12-15 (ci/desktop-e2e/run.sh on the test machine: two
   computers sign in through the browser grant, sync both ways, a
   conflict kept on both, pause and resume, a cut line and its return,
   sign out; a refused sign-in ends as denied). Windows and macOS wait
   for the engine's file system on those systems (ask 5).
5. Installers and the updater; the Store listing (Maintainer reserves the
   name in Partner Center) and the Developer ID certificate (Maintainer).
   Hearth's Administration > Get the apps lists the Windows, macOS and
   Linux builds once their releases exist, so every app installs from
   one place (a Hearth web change; the sync-token read of desktop
   releases merged there 2026-12-04).
6. Files on demand and file manager states, after plain sync is in daily
   use.
