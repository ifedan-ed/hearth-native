# Building and testing the Android apps

For work on Hearth and Hearth Talk in `android/`.
[android/README.md](../android/README.md) is the short introduction, and
[development.md](development.md) covers the Rust core and the rest of the
repository.

## What you need

- Linux (the build reads the libraries it made with the Linux tools of
  Android's NDK);
- JDK 21 and Gradle 8.14.3 (there is no Gradle wrapper in the repository);
- the Android SDK with platform 36, build-tools 36.0.0 and NDK r28c
  (28.2.13676358), `ANDROID_HOME` set to the SDK and `ANDROID_NDK_HOME` to
  the NDK;
- Rust 1.100.0 with the targets `aarch64-linux-android` and
  `x86_64-linux-android`, and cargo-ndk 3.5.4, which builds Rust for
  Android.

`ci/images/native.Dockerfile` makes a container image with all of it and
an emulator: [Containers](development.md#containers).

## Before the first build

1. Fetch the PDF engine and Readium, the library that shows books:
   [Pinned sources](development.md#pinned-sources).
2. Put Readium in the local Maven repository (`~/.m2`), the only place
   the build takes it from:

       ci/lanes/android.sh readium

   Do both again when `android/READIUM_REV` changes.
3. Do the same for LiveKit, the library under Talk's calls:

       ci/lanes/android.sh livekit

   It is LiveKit's own 2.29.2 with two of LiveKit's later changes. Without
   them a phone sometimes sent nothing in a call, and never knew who had
   sent it a packet. `android/livekit/build.gradle.kts` says when it can go.

## Building

    cd android
    gradle -Phearth.abis=x86_64 -Phearth.speedLane=off -Phearth.push=off \
      assembleDebug testDebugUnitTest

Gradle builds the core with cargo-ndk and writes its Kotlin bindings, so
neither is in the repository. The three properties are required and have
no default:

| Property | Value |
| --- | --- |
| `hearth.abis` | the processors to build for: `arm64-v8a` (phones), `x86_64` (the emulator), or both with a comma |
| `hearth.push` | `off`, or the path of Firebase's `google-services.json`, absolute or from `android/` |
| `hearth.speedLane` | `off`. `on` adds a switch for speed tests, which downloads in one stream instead of several. The build fails when the switch is in an `off` build |

There are three build types. `debug` is for development, `benchmark` is
the optimised build with the test settings, and `release` is optimised
and unsigned.

Library versions are in `android/gradle/libs.versions.toml`, which says
why some are held back.

## For your own server

The apps ask for the server's address when they first open, so they need
no build of their own to work with your server. Build your own for:

- **Links that open in the app.** Android opens links in an app only for
  the hosts named when it was built. Set `hearthOrigin` in
  `android/app/build.gradle.kts`; Hearth Talk reads it from there. The
  server must name the app as well: see the last point.
- **Push notifications.** They go from your server through your own
  Firebase project (Google's push service). Add both apps to the project
  (`com.danvics.hearth` and `com.danvics.hearth.talk`, or your own ids),
  download `google-services.json` and build with
  `-Phearth.push=<its path>`. Do not commit the file. On the server, set
  `PUSH_FCM_SERVICE_ACCOUNT_FILE` to a key of the same project
  ([the administrator's guide](https://docs.hearthsuite.cloud/admin/apps.html#sending-push-notifications)).
  A build with `off` gets no push, so a closed Hearth Talk does not ring.
- **Your own signing key.** `gradle ... assembleRelease` makes unsigned
  APKs; sign them with the SDK's `zipalign` and `apksigner`. Sign both
  apps with the same key. Talk offers to sign in through Hearth ("Continue
  as") only when the keys match.
- **Your own app ids**, for instance to install your build beside the one
  from Google Play. Change all of these together:
  - `applicationId` and the id given to `pushValues` in
    `app/build.gradle.kts` and `talk/build.gradle.kts`;
  - `android:targetPackage` in both `res/xml/shortcuts.xml`, and the
    `<package>` names under `<queries>` in both manifests;
  - the other app's id: `TALK` in `handoff/HandoffActivity.kt`, `PACKAGE`
    in `links/TalkHandoff.kt`, `HEARTH` in `signin/Handoff.kt` (shared) and
    `HEARTH_PACKAGE` in Talk's `settings/SettingsScreen.kt`;
  - the names Android allows once per phone: the handoff's authority and
    permission (`signin/Handoff.kt`, the app's and the shared manifest) and
    `account_type` in the app's `strings.xml`.
- **The server's side of ids and keys.** Hearth tells Android which apps
  may open its links in `/.well-known/assetlinks.json`. The ids and keys in
  it are fixed in the server's code (`internal/nativeapp/nativeapp.go`).
  With another id or key, change them there and build the server too.

## Testing

`ci/lanes/android.sh STEP` runs one step. With no step it runs `build`,
`test`, `emulator` and `release`. It starts the
[stand-in server](development.md#building-and-testing) itself and writes
to `.work/out` (or `HN_OUT`), with the screenshots in `shots/`.

| Step | What it does |
| --- | --- |
| `build` | the debug, benchmark and test APKs, and lint |
| `test` | the tests that need no device |
| `emulator` | the screens of both apps on a phone and a tablet emulator, in light, dark and large text, and the speed limits. Needs `/dev/kvm` |
| `attached` | the same on a device already running; `HN_DEVICE=phone` or `tablet` says which it is |
| `maestro` | the flows in `flows/maestro/*-android.yaml` on a device already running. [Maestro](https://maestro.dev) 2.13.0, which taps through an app as a person does, must be on the `PATH` |
| `release`, `play` | the unsigned release APKs, or the bundles for Google Play, and a check of their permissions |
| `play-start` | installs the Google Play bundle named by `HN_PLAY_AAB` and starts it |
| `live`, `walk`, `store` | the debug build, the release builds or the store's screenshots against a real Hearth |

To run less, set:

| Variable | Effect |
| --- | --- |
| `HN_UNIT_TESTS`, `HN_UNIT_REPEAT` | `test`: one class or test, and how often. Name a Talk class in full, `com.danvics.hearth.talk.CallModelTest` |
| `HN_ONLY` | `emulator`: one part, such as `talk`, `notes`, `pdf`, `library`, `copilot`, `tasks`, `office`, `capture`, `transfers`, `dav` or `narrow` |
| `HN_CLASS`, `HN_CLASS_MODES` | `emulator`: one test class of Hearth, in light unless the second names other modes |
| `HN_TALK_CLASS` | with `HN_ONLY=talk`: these Talk tests only. `share` checks screen sharing over a LiveKit server of its own; `permissions` runs the calls on a phone that has allowed nothing yet |
| `HN_UI_REPEAT` | `emulator`: run each test this many times, to judge one that fails now and then |
| `HN_TRACE=1` | with `HN_ONLY=talk-scroll`: also record a system trace |
| `HN_EMU_DNS`, `HN_GPU` | the emulator's DNS servers and its renderer |

The comments in the script describe each part. The workflow
`.github/workflows/android.yml` offers the same choices as inputs.

The speed limits fail the run when missed: 40 MB/s for a 64 MiB download
and 25 MB/s for its upload, 200 ms to a PDF's first page and 16 ms for a
page turn. On an emulator, the app's start is measured above the start of
an empty app in the same run.

### Against a real Hearth

Use accounts made for the test. `live` and `walk` take the server and
account from `HN_LIVE_ORIGIN`, `HN_LIVE_USER` and `HN_LIVE_PASSWORD`, and a
second account from `HN_LIVE_USER_B` and `HN_LIVE_PASSWORD_B`. With `live`,
`HN_ONLY` picks one check: `speed`, `dav`, `handoff`, `typst`, `walk`,
`talk-presence`, `talk-call`, `talk-pair` or `talk-typing`. See
[The live walk](development.md#the-live-walk) and
[Talk's live check](development.md#talks-live-check).

### Settings of test builds

Debug and benchmark builds read two extras from the intent that starts
them: `hearth.origin`, a server's address, and for Talk
`hearth.talk.samples`, which opens the made-up chats of
`design/talk-samples`. Release builds ignore both. Plain HTTP works only in
these builds and only to the device's own address, where the stand-in
server answers; a server needs HTTPS.

## Where things are

| Task | Start at |
| --- | --- |
| Add a link that opens in the app | `links/LinkRouter.kt` lists them all. Change it together with the manifest |
| Uploads and downloads in the background | `transfers/Work.kt`, `transfers/TransferJobService.kt` |
| Hearth in Android's file picker | `provider/HearthDocumentsProvider.kt` |
| Contacts, calendars and tasks in other apps | `accounts/SystemAccount.kt` |
| Office documents, shown in a web page kept loaded | `links/KeptOffice.kt` |
| Signing Talk in through Hearth | `shared/`: `signin/Handoff.kt` |
| Push | `shared/`: `platform/Push.kt`, whose push it is: `platform/PushAccount.kt` |
| Talk's calls | `talk/`: `app/OnCall.kt` holds the call, `platform/Calls.kt` the phone's own call handling |
| A call's shared screen | `talk/`: `call/ScreenShare.kt` |
| Talk in the share sheet | `talk/`: `platform/Shares.kt` |

Each of these files starts with a comment that says why it works as it
does. Paths are below `android/app/src/main/java/com/danvics/hearth/`
unless another folder is named.
