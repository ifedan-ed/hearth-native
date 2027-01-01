# Release builds

How release builds are made, signed and published.

## How a build is made

Release builds run on GitHub's runners with fastlane
(`.github/workflows/release.yml`, started by hand from `main` only):

- `fastlane/Fastfile` says what Hearth's apps are: the targets, their
  bundle identifiers and the version. The signing, building, verifying
  and uploading lanes are shared and come from
  [app-release](https://github.com/ifedan-ed/app-release) at a pinned tag.
- Android: the release APK for arm64-v8a, signed through the Android
  Gradle plugin's injected signing. Its signer is checked against the
  release certificate, and then a Maestro flow
  (`flows/maestro/release-smoke.yaml`) installs the signed APK on GitHub's
  emulator and checks that it starts on its sign-in screen. On request,
  the app's Google Play build (no
  REQUEST_INSTALL_PACKAGES, checked in the AAB) is also
  uploaded as an AAB to a Google Play track as a draft.
- iOS: the iPhone and iPad app, signed ad hoc for the registered devices
  or for the App Store (TestFlight through pilot), with one profile per
  target made through the App Store Connect API. codesign verifies it deep
  and strict.
- One version for both platforms: `hearthVersion` and `hearthBuild` in
  `android/app/build.gradle.kts`.
- No build has an updater or an install link (decisions.md, "The stores
  update the apps"); the iOS lane searches the IPA for one and fails.
- The workflow runs only in the `release` environment, which holds the
  signing material. A release build writes Hearth's real address over
  `hearth.example`, in exactly the two places that hold it. The address
  and the signer's name are masked in the log, and Xcode's own output is
  kept out of it. The results leave the runner only encrypted with
  [age](https://age-encryption.org) to the publishing server's key.

Every push to the public copy also runs `public-check`: gitleaks and a
private denylist over the whole history. A hit fails the run.

## Hearth Desktop for the Mac

Hearth Desktop for the Mac is downloaded, not sold in the App Store, so it
is signed with a Developer ID and notarised by Apple:

- The Mac run (`.github/workflows/desktop-mac.yml` with `live`) builds,
  tests and leaves `Hearth-Desktop.dmg`, which no Developer ID signed.
- `release/mac-sign.sh` does the rest on Linux, on the machine that holds
  the key: it signs the app, the LaunchAgent's program and the sync service
  with the hardened runtime and without entitlements, has the app notarised
  and staples its ticket, and does the same with a new disk image.
- It needs the Developer ID Application certificate with its key, and a team
  key of App Store Connect; Apple's notary service takes no individual key.
  Without the team key it makes a trial image and never contacts Apple.
- It signs only the image whose SHA-256 it is given: the tested run's.
- Last, the finished image is opened on a Mac by hand, which shows what
  Gatekeeper says.

## Checks on a device before a release

The release smoke check covers startup only. Do these by hand when the
release changes the part they name.

For changes to the PDF tools, the device checks in `PdfFlowTest` and
`testPdf` cover signing from a form and reading the signed copy in place.
Also try closing a signed form while its last field needs permission
and retry after a failed write to the upload queue. Check that the
previous alert cannot discard the new attempt. Rotate an Android
device while an Office save is pending and check the text after
cancelling. Delete a note from a folder while reaching the next page
and check the order against the device store.

For Files, `FilesActionsTest` and `testChanges` cover Rename with a
file extension.

For Spaces, open Files on a phone and tablet with a reader account. Follow
a library link to an approved PDF and an Office document while a newer
draft of each is pending. Compare the displayed text with the approved
copies. Confirm a stale review link reports the change, leaving the page
returns to Files and an offline open reports the missing connection.
Repeat with an account without Spaces and check the button is absent.

## The App Store listing

- `fastlane/metadata` holds the listing's text (en-US), its categories
  and copyright; `fastlane/rating_config.json` the age rating answers;
  `fastlane/review_notes.txt` the notes for App Review;
  `fastlane/screenshots` the screenshots.
- `.github/workflows/store-shots.yml` (`ci/apple/store-shots.sh`) makes
  the screenshots at the sizes App Store Connect asks for, in light
  mode, against the stand-in server's example data, and checks their
  pixel sizes.
- `fastlane ios listing [screenshots:true]` uploads the text, the age
  rating, App Review's details and, on request, the screenshots to the
  version `hearthVersion` names. It never uploads a build and never
  submits for review. App Review's demo account and contact come from
  the environment (`REVIEW_*`), never from this repository.
- Export compliance is answered in the app's Info.plist
  (`ITSAppUsesNonExemptEncryption`, set in `apple/project.yml`): the
  core's TLS uses standard, published algorithms; the app is not offered
  in France, the one place that asks for documents for that.
