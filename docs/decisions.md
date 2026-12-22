# Decisions

Choices with lasting effect, and why. Newest first.

## Passkeys on any server (2026-12-22)

Maintainer: passkeys must work for everyone who hosts Hearth, on Android as on
iPhone, in Hearth and in Hearth Talk. The server's side and the flow's
reasons are in Hearth's docs/decisions.md, "The apps signed in through the
browser".

- iPhone, iPad and Mac: the app asks for the passkey itself for the two
  servers in its entitlement, as before (Hearth Talk now too). Every other
  server's own sign-in page asks, in ASWebAuthenticationSession.
- Android: the app asks itself on any server whose assetlinks.json names it
  and the key it is signed with; the app reads that file first (port 443, no
  redirect, as Google does). Anywhere else the page asks, in a Custom Tab.
  Also when the device then cannot after all: no Google Play services or
  other passkey provider, no passkey in it, or a server Google cannot
  reach. A person who closes the prompt gets no page after it.
- The page brings every way that server signs in, so the organisation's
  sign-in has a button of its own (`webSignin.sso`), and a passkey asked as
  the second step goes to the page too where the app cannot ask.
- A server that does not say `webSignin` is from before this: no button.
- The sheet on Apple is ephemeral: nobody stays signed in in Safari for
  signing in to the app. On Android the tab is the browser's own; Hearth
  ends the browser session made only for this.
- Signed in, the app says as whom: that was decided on the page.
- The core holds the verifier and the state, ten minutes at most, in the secret store (Android
  may end the app behind the browser), takes an answer once, only with its
  state and only when `iss` is the server it began with. The page must be
  on the address in the Server field, or the app says which one is.
- Talk's key: the passkey's PRF output comes only to an app that may ask for
  the passkey itself, and the page does not pass it on. Most people never
  need it (Hearth's sealed copy opens Talk after any sign-in). Someone who
  has no sealed copy, on a server the app cannot ask for, is told that
  Talk opens in the browser there, with a button for it and Sign out.

## A server may ask only for its own passkeys (2026-12-22)

The core hands a passkey prompt to the system only when its `rpId` is the
host the app talks to. The system lets the app use the passkeys of every
server it is associated with and cannot know which one asks, so a hostile
server could pass on another Hearth's challenge under that Hearth's name and
sign in there with the answer. Equal, not "equal or a domain above": Hearth
sends PUBLIC_URL's host name and has no setting for another. Someone who
types another address of the same server (an alias) is refused a passkey
there; the server's own address works. Talk's unlock makes its own prompt
and always named its own host.

Nor may a sign-in carry WebAuthn extensions, either way. PRF has a passkey
give a secret, and Talk's keys open with the secret for one published input:
a dishonest server could ask for it in an ordinary sign-in and open the
person's Talk key with the wrap it keeps. Hearth asks for no extension at
sign-in, so the core takes all of them out of the prompt and sends none of
their results; a new one that Hearth needs is let through by name.

## The built-in address moves with Hearth (2026-12-06)

Hearth moves from its first address to hearth.example with no
redirect; the first address is retired. The address in Hearth.xcconfig
and build.gradle.kts (the host of the passkey and link associations, and
the server whose data folder has no suffix) becomes the new one, in one
commit, and builds made from it are released only after the move.

- Two hosts are associated for passkeys and links: the new address and
  hearthsuite.cloud, the public Hearth there may be (Maintainer, 2026-12-06:
  the one he would build in; other people's servers are typed like
  anyone's). Both platforms take two: Apple's entitlement is a list
  (webcredentials and applinks for each), Android's filter names two
  hosts and the passkey button shows for either. Each host is checked
  against the file it serves: on Apple and on Android 12 and later by
  itself, on Android 10 and 11 together, so there the links open in
  the browser until both hosts serve Hearth's assetlinks.json. The
  first address is dropped: it serves nothing after the move. The
  public host is in the sources as it is; the owner's own stays the
  placeholder in the public copy.
- Passkeys on any other server: Android's passkeys are checked against
  the server's own assetlinks.json (which every Hearth serves for this
  app and its key), so the button could show for any server there; an
  iPhone app can use passkeys only for the domains in its entitlement,
  so there it needs the sign-in to happen in the system's browser sheet
  (ASWebAuthenticationSession), where the passkey belongs to the web
  page. Built 2026-12-22 ("Passkeys on any server").
- An installed build keeps working by typing the new address: the person
  signs out (the app does it with Hearth out of reach), types the
  server, signs in. Until a build names the new host, that sign-in is by
  password (no passkey button) and Hearth's links open in the browser.
- No stored data crosses over. A server's data folder is named after
  it; signing out removes the account's stores from the folder in use,
  and a core that starts signed out removes any account's store it
  finds (remove_files), so the unsuffixed folder, which was the first
  address's, is emptied before the new address's account uses it. A
  folder left by a build that reached the new address under its
  suffixed name stays unused on the device until the app is removed;
  transfers still queued in it are not sent, so they are let finish
  before updating.
- The in-app updater asks the Hearth the app is signed in to and trusts
  the built-in release key, so it follows the move once the new
  deployment serves the releases folder.
- The public copy's placeholder stays one name. release/release.sh sets
  the release environment's HEARTH_RELEASE_HOST from main's
  build.gradle.kts at each release (and refuses when the Apple setting
  differs), so nothing beside main has to be remembered.

## Files' bytes over HTTP/1.1 (2026-12-05)

The core sends and fetches files' bytes (a small upload's PUT, a chunked
upload's chunks, downloads and their ranges) on an HTTP client of its
own, HTTP/1.1 only (`hearth_core_api::BULK_TRANSPORT`); calls and the
event stream stay on the main client, HTTP/2 where Hearth offers it.
Measured against Hearth behind Caddy 2.11 on a shaped 1 Gbit line
(the web repository's transfer-speed rig):

- Uploads over HTTP/2 are held by the server's receive window: Go's
  HTTP/2 server gives 1 MiB per connection, shared by every stream on
  it, and Caddy has no setting for it. A chunked upload moved 51 MB/s
  at 20 ms and 6.8 MB/s at 150 ms, however many chunks went at once.
  The client cannot raise a server's receive window. Over HTTP/1.1 each
  chunk has its own connection: one moved 17 MB/s at 150 ms, six at
  once 47 to 50 MB/s, and at 20 ms the line's 98 to 109 MB/s.
- Downloads over HTTP/2 share one TCP connection: four ranges at once
  moved 27.1 MB/s at 150 ms, no more than one stream (25.2); four over
  HTTP/1.1 moved 48.8 MB/s. Larger HTTP/2 windows (16 MiB a stream,
  32 MiB the connection) would lift the core's old 2 MiB-a-round-trip
  cap on one stream (about 13 MB/s at 150 ms) but not the one shared
  connection, so HTTP/1.1 is used for downloads too.

The core's own measurement (HN_TRANSFER_MEASURE=1: a local server with
HTTP/2 windows at hyper's defaults, behind a proxy that delays every byte,
so only the protocols' windows bind; 2026-12-05 on the x86 machine) shows
the same caps at 150 ms: four chunks up 6.2 to 6.3 MB/s over HTTP/2
whatever the client's windows, 134 MB/s over HTTP/1.1; one stream down
12.8 MB/s with the old 2 MiB window, 79 with 16 MiB, 231 over HTTP/1.1.

At most twelve requests carry bytes at once (three transfers, four
chunks or ranges each), so at most twelve connections. A server that
offers only HTTP/2 is not supported for files' bytes; there is no
fallback to it. The background URLSession steps on Apple are the
system's and unchanged. `HN_TRANSFER_MEASURE=1` and the transfers
crate's `measure_against_a_real_hearth` (README) measure it again.

## The Library's open judged against the web reader on the same device (2026-12-05)

The rule is "never slower than the web", and a speed only compares on
one machine. The iPhone and iPad budgets judged the native "book opened
at its place" against 453 ms, the web's median on live Hearth timed in
a browser on another machine. The simulator's native open is now judged
against Hearth's web reader timed in Safari on the same simulator, in
the same run, and 453 ms is no longer used for it.

- The web app is Hearth's real one as the built-in Hearth serves it:
  its page and built files are fetched (ci/apple/web-app.py), nothing
  built, and the stand-in serves them (`--web`), signed in as demo by a
  cookie, with its own reader API behind them. The book, its place and
  chapter, the server and the machine are the native open's.
- Chosen over pointing Safari at live Hearth (another server, the
  network's time in every open) and over building the web app on the
  worker (Node and the app's dependencies for each run, and a build that
  may differ from the one people use).
- Both are timed from the tap on the book a second after the shelf is
  up to the words at the place: the native's when its page answers with
  its words, the web's in the frame its words are laid out at the place
  (the next frame's time, on screen, is logged too). Each opens in a
  freshly started app (Safari, Hearth), the first not counted.
- No figure, no judging: if the web app cannot be fetched or fewer than
  five of Safari's opens reach the place, the open is not judged and the
  budgets fail, saying so. The shelf (412 ms) and the chapter jump
  (81 ms) still use the live figures until they are timed the same way;
  so does Android's lane (453 ms).

## The speed lane's switch (2026-12-04)

The live speed lane times one stream against ranged downloads through a
core switch, `set_downloads_one_stream_for_test`. A shipped app must not
have it, and the lane must, so:

- The switch exists only with the FFI's `speed-lane` feature. Gradle's
  `hearth.speedLane` (on or off, required, no default) picks it for the
  device libraries and for the host library the Kotlin bindings come
  from.
- `coreSwitchCheck` runs before every build of the shared module and
  reads what was built: llvm-nm on each ABI's libhearth_core.so and the
  generated Kotlin bindings. Off with the switch present, or on with it
  missing, fails the build with one line. There is no way to skip it.
- Off is checked only where a release core is built anyway, so it costs
  no extra build and checks the build that ships: the lane's release
  step (`ci/lanes/android.sh release`, part of the test machine's full lane) and
  fastlane's release and Play builds. The debug lanes (android-quick,
  android-ui, GitHub's android workflow) build with on, for
  LiveTransferSpeed, and check that side. A separate off pass in every
  debug lane cost about 7 minutes on EAS and was dropped.
## Talk's photos (2026-12-04)

Before Google Play's review (its photo and video permissions policy):
Hearth Talk for Android asks no permission to the device's photos. The
attach sheet is Camera, Photo library and Files; Photo library is the
system's photo picker (PickMultipleVisualMedia), which hands over only
what the person picks and needs no permission. The strip of recent
photos, which read MediaStore under READ_MEDIA_IMAGES, is gone with it.
ci/lanes/android.sh fails a Talk build that declares READ_MEDIA_IMAGES,
READ_MEDIA_VISUAL_USER_SELECTED or READ_EXTERNAL_STORAGE.
## A kept session belongs to one Hearth (2026-12-04)

The secret stores name their items per app, not per server (one Keychain
service, one sealed file), and the server can change (the Server field,
Talk's handoff). So the core keeps the session's origin beside its token
and reads the token only for that origin: over another server the app is
signed out and nothing is sent, and the session stays kept for its own
Hearth. Chosen over secret names per server: one rule in the core covers
both platforms, every extension and any later way of changing server,
and a store written before the rule needs no renaming (a session with no
origin kept is bound to the server in use at the first start).

Hearth Talk takes the app handoff's answer only as the reply to a
request it has just opened itself while signed out (a nonce in memory,
two minutes): its URL scheme can be opened by anything, so a link alone
never changes the server or the account.

The answer itself (the one-time code) never travels in a link, since a
scheme can be claimed by any app: on Apple it passes through a Keychain
access group the two apps alone hold. A universal link to Talk was the
other choice; it works only for the built-in Hearth's host and needs an
associated domain Talk's App ID does not have. This is the one thing
the two apps share; each keeps its session in a group of its own.

## Hearth's own Readium for iPhone and iPad (2026-12-04)

Maintainer: fork Readium's Swift toolkit, as Hearth's PDF engine is forked.
Stock Readium 3.11.1 waits a fixed 0.2 s after every chapter loads,
0.3 s more before showing a place inside a chapter, and 0.3 s before it
says where the page is, so a book can never open at its place as fast as
the web's reader (453 ms) or jump chapters as fast (81 ms).

- The fork, projects/hearth-readium-swift on Forgejo, is upstream's
  3.11.1 with one small commit: the page says when its layout has
  settled (two animation frames) instead of the fixed waits, and the
  place is reported as soon as the page shown has loaded.
- The app pins it by commit. Readium's BSD-3 licence and notice stay.
- Nothing goes upstream, ever.
- Android's Readium is measured the same way and forked only if it
  shows the same fixed waits.

## In-app updates (2026-12-01)

Maintainer: native code cannot be replaced over the air, so the apps check
Hearth for a newer signed build and offer it; they never install
silently.

- Trust is a signature, not the connection: Hearth signs a small JSON
  manifest (platform, package, version, build, the file's path, size and
  SHA-256) with an Ed25519 key whose private half stays on the server.
  The apps carry the public half, built in and written once per platform
  like Hearth's address (`hearthReleaseKey` in build.gradle.kts,
  `HEARTH_RELEASE_KEY` in Hearth.xcconfig). The core
  (hearth-core-updates) checks the signature over the manifest's exact
  bytes before reading them, then the platform, the package and that the
  build is higher than the running one (no downgrade, no same build);
  after a download, the size and the SHA-256 before the platform sees
  the file. A failed check is just no update.
- Ed25519 through ring, which rustls already links: no second crypto
  library in the apps.
- Asked at start and then at most once a day (each start of the app's
  screen makes one Updater, which keeps Hearth's last answer for a day);
  the apps call it whenever they come to the front. Only an answer counts
  (an offer, none, or a refused offer): a check that found Hearth
  unreachable or unable to answer (a 5xx, 408, 429) is asked again at the
  next call, and the apps try again by themselves after the core's wait
  (15 s, doubling up to 15 minutes). 2026-12-08: a check made while
  Hearth restarted (503) had counted as the day's answer, and an iPhone
  was not offered the new build.
- Android: the core downloads, the app hands the checked APK to
  PackageInstaller (a session, REQUEST_INSTALL_PACKAGES, user action
  required). The system's confirmation always shows and Android installs
  only over the same signing key. iOS (ad hoc builds): Install opens
  Hearth's short-lived itms-services link; iOS asks.
- Store builds have no updater, one explicit rule per platform, decided
  when the app is built. Android (2026-12-04, before Play's review; it
  replaced a check of the installer package at run time, which left
  REQUEST_INSTALL_PACKAGES in Play's build): Gradle's required
  `hearth.distribution`, no default. `direct` (the APK on Get the apps,
  and every debug, benchmark and test build) has the updater and the
  permission; `play` (fastlane's play lane, the AAB) is Play's to update
  (its policy, its key): BuildConfig.HEARTH_DISTRIBUTION turns the
  updater off (updates/Distribution.kt) and src/play/AndroidManifest.xml
  removes the permission and the installation receiver from the merged
  manifest. fastlane's release lane names `direct`, its play lane `play`
  and checks the AAB has no such permission; ci/lanes/android.sh's
  release and play steps dump both builds' permissions and fail on a
  wrong one. Hearth Talk has no updater and never the permission. Apple: a build setting, `HEARTH_UPDATER`,
  `NO` in Hearth.xcconfig (what Xcode Cloud's App Store and TestFlight
  archives read), and set for each type by the release lane
  (fastlane/Fastfile: `YES` for adhoc, `NO` for appstore; CI.xcconfig
  `YES` for the UI tests). The Mac has no updater.
- Shown as one row in Settings ("Update available", the version, Update
  or Install), label and control only, above the version.
- Tests use a test key pair made in the tests or the stand-in's own fixed
  test seed (core/crates/standin/src/releases.rs), never the real key.

## A Server field at sign-in (2026-11-30)

Asked how the App Store listing should treat a self-hosted product,
Maintainer chose "C": a server field at sign-in, as Nextcloud's app has,
with his Hearth filled in, so anyone who hosts Hearth can use the same
store app. This is an exception, for Hearth's apps alone, to his rule
that apps carry their address built in.

- Then (same day): "No address in Hearth, empty. Let me and they
  input." No server is filled in or assumed: an app with none shows the
  Server screen (the field, empty, and Continue); sign-in offers the last
  one used in its own Server field. Typed text becomes an origin (https
  unless http is typed; path dropped) and is checked to be a Hearth
  (GET /api/v1/apps/native) before it is kept; no web address, nothing
  answering and not a Hearth each have their own words. App Review gets
  the demo server's address in the review notes.
- An install from before the field that is signed in keeps the built-in
  server (its kept session), so the update neither signs anyone out nor
  asks for an address.
- A chosen server is kept on the device (Apple: the App Group, so the
  File Provider and share extensions use it; Android: preferences read
  by everything that makes the core) and the app starts again over a
  new core. Each server has its own data folder; the built-in Hearth's
  keeps the folder it always had.
- Passkeys are offered only for the Hearth that registered them: the
  apps' associated domains and assetlinks name its host. Universal links and App Links
  likewise open only the built-in Hearth's addresses.

## Offline files, favourites and sorting (2026-11-30)

Maintainer on build 1.4.0 (10): "What of offline downloads? Make available
offline? Favorites? Folders first in iOS if wanted etc?"

- The sort lives in the core, not the apps: the store's page queries
  take a sort (name, date modified, size, kind; ascending or descending;
  folders first or mixed), so a folder of 10,000 entries is still read a
  page at a time from an index (one per key, folders and files read as
  two ranges, each walked forwards or backwards). Sorting in the apps
  would have meant reading every row first. The system's file browsers
  (File Provider, DocumentsProvider) keep asking by name; they sort for
  themselves.
- The sort is kept per device in the account's store (the settings
  table), not per folder: one setting the web also has once
  (localStorage), so a person's order is the same in every folder. Two
  sorts, not one: Recent keeps its own, newest first, as that is what it
  is for. Home's cards show Hearth's own order. Kind is the MIME type
  Hearth found; the web's sort has Name, Size and Modified, folders always
  first; the apps add Kind and the folders-first switch.
- Only on Wi-Fi is the core's (Transfers::set_metered plus a setting in
  the store): the platform says whether the network is metered (Android's
  NOT_METERED capability; Apple's expensive or constrained path) and the
  downloads that keep files offline wait while it is. Uploads and opening
  a file go on, as the person is waiting for those. The setting is in the
  store so the app and its extensions read the same one.
- Remove all downloads removes every copy and pin and cancels the queued
  keep downloads, but never a copy an unsent upload still reads (an edit
  made on the device), so nothing unsent is lost.
- Apple's Files app: iOS's SDK has no keep-downloaded policy for
  third-party providers (.downloadEagerlyAndKeepDownloaded and
  requestDownloadForItem are macOS only, API_UNAVAILABLE(ios)), and no
  item field lets the Files app set a content policy, so the Files app
  cannot offer "keep downloaded". Kept files open there offline all the
  same (fetchContents hands over the core's kept copy). Favourites do go
  both ways there: favoriteRank marks Hearth's favourite folders under
  the Files app's Favorites, and one added or removed there is sent to
  Hearth (modifyItem, .favoriteRank).
- iPhone: Files' places are chips under the bar (and Shared's three a
  segmented control), as on Android, instead of a menu in the bar, so
  Favourites and Offline are one tap away.

## Contacts, calendars and tasks in the system (2026-11-29)

Maintainer: "Remember the contacts setup, like Nextcloud does automatically
in iOS: contacts, calendar and tasks. Android: I don't want it to
require DAVx5."

- One credential, the platforms' own way: an app password made for the
  device from the app's session (Hearth's native-dav-account-create,
  native-dav-profile), never the person's password, revocable alone
  (Remove, sign-out, or the web's app passwords). Apple's platforms get it
  inside a configuration profile carrying a CardDAV and a CalDAV account,
  downloaded once from a one-time address (the profile is made by Hearth,
  as Nextcloud's server makes its own); Contacts, Calendar and Reminders
  are then the system's. Android gets a system account of the app's own
  type with two sync adapters.
- On Android the adapters speak CardDAV and CalDAV through the core
  (hearth-core-dav), not the JSON changes call the plan names for N4's
  own screens (plan section 6, item 9): the system account is the same
  account the standards define, with the same tokens, ETags and
  conditions Apple's and DAVx5's use, so Hearth serves one protocol to
  every system account and no second change feed is needed for it. The
  core keeps each resource's text as last agreed: the base of a three-way
  merge when an edit meets a change made on Hearth (field by field, the
  phone's edit winning a field both changed), and what Android's columns
  cannot hold, written back unchanged. N4's native Calendar and Contacts
  screens may still use the JSON call.
- No Contacts, Calendar or Tasks screens in the app (Maintainer, 2026-11-29:
  the app keeps the mobile essentials; contacts sync with the phone): one
  Settings entry and the one-time offer. Tasks: Android has no system
  store for them, so they go into OpenTasks' provider when OpenTasks is
  installed (a third sync adapter, the same core sync); otherwise they
  stay on Hearth. jtx Board's provider is not written.
- Battery: an hourly periodic sync (one ctag compare per collection when
  nothing changed), an upload sync started by Android on any edit, and
  Sync now; push from Hearth (D6) is to replace the hourly wait.
- The profile is not signed (iOS shows it as unverified); signing it
  with the site's certificate needs that key inside Hearth's container.
## What the apps hold (2026-11-29)

Maintainer: "App must not have everything. Just things people need to be on
mobile: Word edit, PDF, Reader, Contacts (we expect to sync with the app),
Mail maybe", then "Talk in mobile too" and "No need for open in browser".
So the apps hold Home, Files, Library, Talk and Mail, and open office
documents (to edit), PDFs and books full screen; contacts, calendars and
tasks sync into the phone's own apps. The list of every Hearth app (More)
is gone: what a phone does not need stays on the web. Five places fit the
pill beside the New button at 320 dp; Mail stays in it because it is used
daily.

## The apps' look and navigation (2026-11-29)

Maintainer on build 4: "The native app is trash", "Ugly", "the way it shows
as apps", the apps "open as browsers". So, replacing D4's Apps tab:

- No launcher. The app opens on Home (Dropbox's: round quick actions, a
  soft card of recent files); phones have a floating pill of main places
  (Home, Files, Mail, More), the round New button and the search field
  (Maintainer's reference, Dropbox for iOS); More lists the other apps as
  rows. Tablets a sidebar with every place, as Outlook and OneDrive.
- Web screens in the app's frame: the web page leaves out its own header
  when its user agent says HearthApp (Hearth's web/src/lib/inApp.ts), the
  app's bar names the screen, the view is kept warm, never shows white
  before its first paint, pulls to refresh. A screen still reads as the
  app's while it is not native yet.
- Fluent System Icons in both apps (MIT, one SVG path each, generated
  from design/icons.json), not Material Icons or SF Symbols: one set, so a
  place looks the same on Android and Apple, beside Microsoft's own apps.
  The web keeps Material Design Icons.
- Light screens stand on white, cards on the web's grey (#f5f5f5); dark
  cards on Fluent's #1f1f1f rather than the web's #292929 panel grey.

## Android: the secrets in one sealed file (2026-11-28)

The core's secrets (the session's token, the kept account, the sync
token) live in one file sealed with AES-GCM by a key that never leaves the
Android Keystore, not one Keystore entry or one encrypted preference per
key. The cold start reads two of them; one Keystore operation instead of
several is what the 400 ms budget can afford. androidx.security-crypto,
the usual wrapper, is deprecated. A file the key cannot open (the key was
removed with the lock screen) reads as empty: sign-in, which is all that
can be done without the key.

## Android: the speed budgets on a release build (2026-11-28)

A debuggable build runs Compose several times slower than an installed
app, so the budgets are measured on the benchmark build type: the release
build (R8, debuggable off, the baseline profile) signed with the debug key
and taking the stand-in's address from the launch intent like a debug
build. The cold start is `am start` on it, installed over a debug build
that signed in and cached the folders, first as installed and then after
the compile Android does when the device is idle; the 10,000-entry
folder's first rows are a tap found through uiautomator and the app's own
trace span. Macrobenchmark was not used: it needs a module of its own and
its own build of the app, for the same two numbers.

## Android: AGP 8.13 and Compose 1.11 while Gradle is 8.14.3 (2026-11-28)

The native image pins Gradle 8.14.3 (no wrapper jar in git). AGP 9 needs
Gradle 9, and the AndroidX releases since mid-2026 (Compose 1.12, core
1.19) ask for AGP 9.1 and compileSdk 37. So the app is on AGP 8.13.2,
Kotlin 2.3.21 and the Compose BOM 2026.06.01 (Compose 1.11, Material 3
1.4), all compiling against SDK 36. Raising Gradle, AGP and SDK 37 is one
change, with the image.

## UniFFI 0.32 for every platform (2026-11-28)

The C# generator (NordSecurity/uniffi-bindgen-cs) follows UniFFI with a
lag; its v0.12.0 targets UniFFI 0.32.0, the version hearth/crypt's ffi
already uses. The core is on 0.32 and the core workflow builds the C#
bindings on every change, so a UniFFI raise that the C# side cannot
follow fails at once instead of when the Windows app starts.

## Our own generator for the API client (2026-11-28)

crates/api/build.rs generates types and calls for the operations in
api/operations.txt from Hearth's document. A general generator
(progenitor) reads OpenAPI 3.0 only (Hearth's document is 3.1) and makes
closed enums and strict structs: an installed app would then fail to
read an answer once the server adds a value or a member. Ours makes
every enum a String and reads past unknown members; a removal or rename
of something the core uses still fails the build. Only the listed
operations are generated (Hearth has 570), so the core builds fast.

## rustls with ring, Mozilla's roots (2026-11-28)

No OpenSSL and no cmake (aws-lc-rs) in the cross builds for iOS and
Android. The roots are webpki-roots, compiled in; a Hearth behind a
private certificate authority would need the platform verifier
(rustls-platform-verifier), which needs JNI set-up on Android: added
when someone needs it.

## The address in the public mirror (2026-11-28)

Hearth's address is built into the apps but the public mirror carries no
host names: its filter writes hearth.example. Builds from the mirror are
test builds (the stand-in server); a release build takes the real address
from its own settings (Xcode Cloud's environment, the test machine's Android
build from the Forgejo checkout).

## One kept page for Office opens (2026-11-29)

Each office document opened as a new web view: a web ticket, Hearth's
exchange, Hearth's code and the person's data, then the engine, about
12 s on a phone, and the head starts Hearth's web Files gives (the
editor's code fetched ahead, an editor kept ready) never ran, as the
app's Files is native. The app keeps one Hearth page hidden for opens
instead and asks of it through Hearth's window.hearthApp bridge. Chosen
over a native call to Hearth's prime and standby endpoints: the editor
kept ready is a frame inside a Hearth page and can only be handed over
inside that page. It is made only on an unmetered network and dropped at
Android's memory signals (running low, or in the background), as one
web view holding an editor is the app's largest single use of memory.

## Open in Hearth for office documents (Maintainer, 2026-12-04)

Build 15 removed the share target that imported any file into Files
(docs/plans/native-everything.md, 7b). Maintainer's 2026-12-04 decision adds
one back for office documents only: Word, Excel, PowerPoint and
OpenDocument files (the kinds Hearth's Office edits; FileEntry.office on
Apple, WebKind.OFFICE and OfficeDocs.MIMES on Android) opened or shared
from another app go into Hearth and open in Office, whose saves go to
that file. iPhone, iPad and Mac: CFBundleDocumentTypes for those types,
not opened in place (the system hands a copy, removed once staged).
Android: MainActivity's ACTION_VIEW and ACTION_SEND filter on their MIME
types. No other file is taken.

Where it goes: the person picks the folder; the one offered is the folder
the last document went to (per account), else My files. Never over a
file already there: a taken name becomes "Name (2).docx", Hearth's own
rule for new documents (the core's office_import, which sends it at once
because the editor needs it on Hearth). Hearth out of reach at the start:
nothing is queued and the app says so.

Typst documents open at their own address in Hearth's web, /typst/<id>
(Hearth branch typst-route), as office files at /office/<id>; a new one
at /typst/<id>?edit=1, straight in the editor. Files' address
(/files/all/<path>) was tried first: it drew the file over a web Files
list the app's Done does not reach, under a second bar. In the app's web
view the editor's bar keeps Edit, View, Cite and Export (PDF, under the
web's rule); the app's bar has the rest. New Typst documents
start from Hearth's templates, copied into the core
(core/crates/files/typst) at Hearth commit 135420ae.

## The share sheet: Files or Note (Maintainer, 2026-12-10)

Hearth in another app's share sheet offered only Quick capture, which
made a note; Maintainer shared photos from Photos meaning to upload them and
could not. The sheet now has one segmented choice at the top, Files or
Note, on iPhone, iPad and Android:

- Files starts for anything that is a file (photos, films, documents);
  Note (Quick capture) for words and links alone. Either can be picked.
- Files uploads each item into a folder: the one the last share went to
  (per account on Apple, the App Group's shared values; the "share"
  preferences on Android), else My files (Hearth has no folder of its
  own for phone uploads). Each keeps its own name and format: Photos'
  original (HEIC as the camera kept it, never converted), the file's own
  name, else "Photo <date> <time>.<ext>"; two of one name in one share
  become "Name (2).ext", and so does a name the folder already has on
  Hearth (the core's upload_new: a taken name goes on to the next free
  "Name (n)" when Hearth refuses it; a share never replaces a file and
  never leaves a conflict to settle).
- Android: one Hearth in the share sheet. An office document shared
  alone shows Files with Open in place of Save: brought into the folder
  (office_import, as Open in Hearth) and opened in Office. MainActivity
  keeps only VIEW for office files ("Open with"). On iPhone the app's
  document types still put Hearth's "Open in" beside the extension: an
  extension cannot open its app.
- Apple: the files are read once as files (no image is decoded in the
  extension beyond ImageIO thumbnails at the size shown) and moved into
  the core's staging folder in the App Group; Save queues them and hands
  the first steps to a background session of the App Group's container
  (com.danvics.hearth.share), which the app reconnects to for the answers
  and the rest. Android: copied into staging as uploads, sent by
  WorkManager under the transfers' notification.
- Save says what happened before the sheet closes: Apple shows a tick
  with "Uploading" or "Saved" (a spinner while it works, the error in an
  alert with the sheet left open); Android says "Uploading" or "Added to
  Quick Notes" (or the error) as a toast.

Files' New menu (Maintainer, 2026-12-10): New note did nothing when tapped,
and Quick capture there was taken out for a day; with New note working
again both are back (his second word, the same day), and New text file
is added beside them: Text.txt as the web's New text file
names it (Text (2).txt when taken), made on Hearth at once and opened in
the app's text editor (Apple: a sheet with the system's text view;
Android: the text viewer's Edit), which saves the words as an edit of
the file. Quick capture is also in Notes' bar. New note did nothing because
the shell watched the request Notes' place had already taken in the
same update; the shells now count requests (NoteRequests.asked) instead.


## The apps are MIT (Maintainer, 2026-12-12)

The repository's own code is under the MIT License, "Hearth contributors"
as the holder (LICENSE), as Hearth's server is. core/Cargo.toml and
pdf-parity say MIT, and deny.toml no longer needs exceptions for the own
crates (AGPL before). Others' code is unchanged: only permissive licences
and MPL-2.0 (UniFFI), listed in NOTICE. The PDF engine stays a private
repository; the public copy of these apps does not include its source.

## The apps are AGPL-3.0-or-later (Maintainer, 2026-12-15)

Supersedes "The apps are MIT". The repository's own code is under the
GNU Affero General Public License, version 3 or later, "Hearth
contributors" as the holder, as Hearth's server now is: MIT let a closed
fork be run or shipped without its source, and the AGPL matches
Nextcloud, Hearth Office's AGPL engine, the sync engine and Hearth Mail.
LICENSE is the FSF's text; NOTICE carries the notice; core/Cargo.toml and
pdf-parity say AGPL-3.0-or-later, and deny.toml names the own crates as
exceptions again (others' code is still permissive or MPL-2.0 only). The
App Store builds are the owner's to publish because he holds the
copyright of every line; code from anyone else needs his licence to do
the same before it is merged. The PDF engine stays MIT OR Apache-2.0 (a
private fork of PdfCraft). Copies published before today stay MIT; the
apps carry the change in their next normal build. No screen named a
licence, so none changed.
