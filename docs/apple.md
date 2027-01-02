# Building and testing the Apple apps

For work on Hearth and Hearth Talk in `apple/`.
[apple/README.md](../apple/README.md) is the short introduction, and
[development.md](development.md) covers the Rust core and the rest of the
repository. Hearth Desktop for the Mac is a separate project in
`apple/Desktop`, described in [plans/desktop.md](plans/desktop.md).

## What you need

- a Mac with Xcode 26 (GitHub's builds use 26.6);
- [XcodeGen](https://github.com/yonaskolb/XcodeGen), which writes the Xcode
  project from `apple/project.yml`: `brew install xcodegen`;
- Rust through rustup. The build script adds the targets it needs.

The logic below the screens, `apple/HearthKit`, also builds and runs its
tests on Linux, so much of the work needs no Mac.

## Building

Fetch the PDF engine and Readium, the library that shows books, once:
[Pinned sources](development.md#pinned-sources). Then, from the top of the
repository:

    ci/apple/build-core.sh              # the Rust core, its Swift bindings, the stand-in server
    ci/apple/use-core.sh                # puts them into apple/HearthKit
    (cd apple && xcodegen generate)     # writes apple/Hearth.xcodeproj
    open apple/Hearth.xcodeproj

Run the first two again after a change in `core/`, and the third after a
change in `project.yml` or when files are added. The project is not in the
repository, so make lasting changes in `project.yml`. Its schemes are
Hearth and Talk.

To check that the code compiles for a device, without signing:

    xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Debug \
      -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO build

## For your own server

The apps ask for the server's address when they first open, so a build
needs no address in it. To run one on a device you need your own team and
ids, because a bundle id belongs to one Apple team:

1. In `apple/project.yml`, set `DEVELOPMENT_TEAM` and each
   `PRODUCT_BUNDLE_IDENTIFIER`. The ids of Hearth's extensions (`.files`,
   `.share`, `.widget`) must begin with Hearth's own, and those of Talk's
   (`.share`, `.broadcast`) with Talk's.
2. In `apple/Config/Hearth.xcconfig`, set the groups. `HEARTH_APP_GROUP`
   and `HEARTH_KEYCHAIN_GROUP` let Hearth and its extensions share the
   session and the files. `HANDOFF_KEYCHAIN_GROUP` is the only thing both
   apps share: a code to sign Talk in through Hearth passes through it.
   `TALK_KEYCHAIN_GROUP` and `TALK_SHARE_GROUP` are Talk's own, the second
   for its share sheet and a call's shared screen.
3. In the same file, set `HEARTH_ORIGIN` and `HEARTH_HOST` to your server.
   iOS opens links in the app, and lets the app ask for passkeys, only for
   hosts named in the build.
4. Give the ids these capabilities at Apple: App Groups (both apps and
   their extensions), Associated Domains and Push Notifications (both apps).
5. For the release scripts, also change `TEAM_ID` and `APPS` in
   `fastlane/Fastfile`.

Hearth tells iOS which apps may open its links in
`/.well-known/apple-app-site-association`. The team and ids in it are fixed
in the server's code (`internal/nativeapp/nativeapp.go`), so links and
passkeys with your own ids need the server built with them too.

Push notifications go from your server straight to Apple, with a key of
your team. Set these on the server
([the administrator's guide](https://docs.hearthsuite.cloud/admin/apps.html#sending-push-notifications)):

| Setting | Value |
| --- | --- |
| `PUSH_APNS_KEY_FILE`, `PUSH_APNS_KEY_ID`, `PUSH_APNS_TEAM_ID` | the key, its id and your team's id |
| `PUSH_APNS_TOPIC` | Hearth's bundle id |
| `PUSH_APNS_VOIP_TOPIC` | Talk's bundle id followed by `.voip`. Without it, a closed Talk does not ring |

`HEARTH_APNS_ENVIRONMENT` in `project.yml` chooses Apple's test service for
Debug builds and its real one for Release builds.

## Testing

| Command | What it does |
| --- | --- |
| `ci/lanes/swift.sh` | HearthKit's tests on Linux ([Containers](development.md#containers)) |
| `ci/apple/ui-tests.sh iphone`, `ipad` or `mac` | Hearth's screens and the speed limits. Add `ui` or `budgets` for one of the two |
| `ci/apple/talk-tests.sh iphone` or `ipad` | Talk's screens |
| `ci/apple/maestro.sh` | the flows in `flows/maestro/*-ios.yaml`. [Maestro](https://maestro.dev), which taps through an app as a person does, must be on the `PATH` |

The last three need a Mac, the generated project and the core in place.
They start the [stand-in server](development.md#building-and-testing)
themselves and run in light and dark and, on the simulators, in the
largest text. Results are in `.work/apple-ui`, `.work/talk-ui` and
`.work/apple-maestro`.

To run less, set:

| Variable | Effect |
| --- | --- |
| `HN_SWIFT_TESTS`, `HN_SWIFT_REPEAT` | `swift.sh`: a filter, and how often to run |
| `HN_UI_TESTS` | the tests to run, such as `"testChat testStandinChat"` |
| `HN_UI_MODES` | the modes, such as `"light:default dark:xxxl"` |
| `HN_UI_REPEAT` | Talk: run each test this many times, to judge one that fails now and then |
| `HN_SIM`, `HN_IOS` | another iPhone and iOS version than iPhone 17 and 26.5 |
| `HN_OUT` | another folder for the results |

`LIVE=1 ci/apple/ui-tests.sh iphone` runs the check against a real Hearth
with `HN_LIVE_ORIGIN`, `HN_LIVE_USER` and `HN_LIVE_PASSWORD`, an account made
for the test. See also [The live walk](development.md#the-live-walk) and
[Talk's live check](development.md#talks-live-check).

The workflow `.github/workflows/apple.yml` runs the same scripts, with the
same choices as inputs. `ci/apple-shots.sh RUN` fetches a run's screenshots
into `.work/shots/apple/RUN/`.

A simulator cannot share its screen: try a call's Share screen on a phone.

### Settings of test builds

Debug builds, and builds made with `-xcconfig apple/Config/CI.xcconfig`,
read settings named `HEARTH_TEST_*` from the environment they are started
with. `HEARTH_TEST_ORIGIN` is the server's address,
`HEARTH_TEST_RESET=1` starts signed out, and `HEARTH_TEST_TALK=samples` opens
Talk on made-up chats. Most are explained at the top of
`apple/Shared/LaunchSettings.swift`; `git grep HEARTH_TEST_ apple` finds the
rest.

`CI.xcconfig` signs for this machine only, with no team. macOS refuses
Keychain groups, App Groups and Associated Domains without a team's
profile, so the Mac test build has none of them and keeps its session in a
file.

## Where things are

Views are in `Hearth/Views` and `Talk/Views`. What they show and do is in
`HearthKit`, with Talk's part in `HearthKit/Sources/TalkKit`. Put logic
there, where the tests run on Linux.

| Task | Start at |
| --- | --- |
| Add a link that opens in the app | `HearthKit/Sources/HearthKit/Links.swift` |
| Uploads and downloads in the background | `Hearth/Platform/TransferRunner.swift`, `Shared/BackgroundTransfers.swift` |
| Hearth in the Files app | `FileProvider/FileProviderExtension.swift`, `HearthKit/Sources/HearthKit/ProviderCatalog.swift` |
| The share sheet | `CaptureExtension/ShareViewController.swift`, `TalkShare/`, what both take in: `HearthKit/Sources/ShareKit` |
| Office documents, shown in a web page kept loaded | `Hearth/Views/KeptOffice.swift` |
| Signing Talk in through Hearth | `Shared/HandoffBox.swift` |
| Push | `Hearth/Platform/HearthPush.swift`, `Talk/Platform/ChatPushes.swift`, whose push it is: `PushAccount` in `Shared/KeychainStore.swift` |
| Talk's calls and CallKit | `HearthKit/Sources/TalkKit/CallDesk.swift` |
| A call's shared screen | `Talk/Platform/ScreenShare.swift`, `TalkBroadcast/` |
| A call's sound | `HearthKit/Sources/TalkKit/CallSound.swift`, `Talk/Platform/CallAudio.swift` |
| The list of messages in a chat | `Talk/Views/MessageColumn.swift` |

Each of these files starts with a comment that says why it works as it
does. Paths are below `apple/`.
