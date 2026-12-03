#!/bin/bash
# ci/eas/ipa.sh APP TYPE - a signed iOS build on an EAS macOS worker
# (ci/eas/ipa.yml, after job.sh's setup and core steps): the release
# workflow's ios job (.github/workflows/release.yml), the same lane of
# the same Fastfile with the same pinned fastlane. APP is hearth or
# talk, TYPE adhoc or appstore (ci/eas-run.sh starts adhoc only).
#
# The signing material is the EAS project's secret environment
# variables, under the names the workflow's secrets have
# (IOS_DIST_P12_B64, IOS_DIST_P12_PASSWORD, ASC_KEY_ID, ASC_ISSUER_ID,
# ASC_KEY_P8); it is never in the upload. Hearth's host comes with the
# upload (ci/eas/release-host.txt, written by ci/eas-run.sh, which also
# puts the placeholder where the lane expects it).
#
# Leaves out/ios/: the IPA, its verification report and version.txt.
set -euo pipefail
cd "$(dirname "$0")/../.."
app=${1:?usage: ci/eas/ipa.sh hearth|talk adhoc|appstore}
type=${2:?usage: ci/eas/ipa.sh hearth|talk adhoc|appstore}
for name in IOS_DIST_P12_B64 IOS_DIST_P12_PASSWORD ASC_KEY_ID ASC_ISSUER_ID ASC_KEY_P8; do
  [ -n "${!name:-}" ] || { echo "$name is not set in the EAS project's environment" >&2; exit 1; }
done

ci/apple/use-core.sh
(cd apple && xcodegen generate)

# The pinned fastlane: the Gemfile of the shared lanes' repository at
# the commit the release workflow names for its setup-fastlane action.
pin=$(sed -n 's|.*ifedan-ed/app-release/actions/setup-fastlane@\([0-9a-f]\{40\}\).*|\1|p' .github/workflows/release.yml | head -1)
[ -n "$pin" ] || { echo "release.yml names no setup-fastlane commit" >&2; exit 1; }
rm -rf .work/app-release && mkdir -p .work/app-release
git -C .work/app-release init -q
git -C .work/app-release fetch -q --depth 1 https://github.com/ifedan-ed/app-release "$pin"
git -C .work/app-release checkout -q FETCH_HEAD
export BUNDLE_GEMFILE="$PWD/.work/app-release/Gemfile"
bundle install --jobs 4 --quiet

HEARTH_RELEASE_HOST=$(cat ci/eas/release-host.txt)
# version.txt's commit line: this build's commit (on GitHub, the mirror's).
GITHUB_SHA=$(cat ci/eas/commit.txt)
export HEARTH_RELEASE_HOST GITHUB_SHA
bundle exec fastlane ios release "app:$app" "type:$type" renew:false
ls -l out/ios
