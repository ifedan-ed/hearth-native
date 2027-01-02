# Hearth and Hearth Talk for Android

Two apps for a [Hearth](https://docs.hearthsuite.cloud) server, for
phones and tablets with Android 10 or later. They ask for your server's
address the first time they open and work with any Hearth server.

| App | What it does | Install |
| --- | --- | --- |
| Hearth | Files with background uploads and offline copies, scanning, notes, tasks, the Library, PDFs, office documents, the Copilot, and your contacts and calendars in the phone's own apps | [Google Play](https://play.google.com/store/apps/details?id=com.danvics.hearth) |
| Hearth Talk | Chats, voice and video calls, and meetings | [Google Play](https://play.google.com/store/apps/details?id=com.danvics.hearth.talk) |

How to use them is in the user guide:
[Phone apps](https://docs.hearthsuite.cloud/user/phone-apps.html) and
[Talk](https://docs.hearthsuite.cloud/user/talk.html).

## Building

[docs/android.md](../docs/android.md) lists the tools you need and two
steps to do once. Then, from this folder:

    gradle -Phearth.abis=arm64-v8a -Phearth.speedLane=off -Phearth.push=off assembleDebug

This builds both apps for a phone. They are
`app/build/outputs/apk/debug/app-debug.apk` and
`talk/build/outputs/apk/debug/talk-debug.apk`. For the emulator, use
`x86_64` instead of `arm64-v8a`.

To build the apps with your own ids, keys and push notifications, see
[For your own server](../docs/android.md#for-your-own-server).

## Testing

From the top of the repository:

    ci/lanes/android.sh test       # the tests that need no device
    ci/lanes/android.sh emulator   # the screens, on a phone and a tablet emulator

Both run against a stand-in server with made-up data, which the script
starts. The options are in
[docs/android.md](../docs/android.md#testing).

## Folders

    app/       Hearth
    talk/      Hearth Talk
    shared/    what both use: the Rust core and its Kotlin bindings,
               sign-in, push set-up, colours and icons
    gradle/    the versions of every library

The screens are Kotlin with Jetpack Compose. Signing in, sync, the
offline database and encryption are in the Rust core
([core/](../core)), which the Apple apps use too.

## More

- [Building and testing the Android apps](../docs/android.md)
- [Development](../docs/development.md): the whole repository and the core
- [Design notes](../docs/design.md) and [decisions](../docs/decisions.md)
- [Release builds](../docs/release.md)
