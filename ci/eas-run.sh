#!/bin/bash
# ci/eas-run.sh CHECKOUT JOB - start one Apple job of a branch on an EAS
# macOS worker, for when GitHub's macOS queue is long. A release is made
# by release/release.sh, never from here.
#
#   ci/eas-run.sh ../talk-apps-apple-6 talk-iphone
#
# CHECKOUT is any worktree of this repository; its HEAD commit is what
# runs (tracked changes not committed are refused, so a result always
# names a commit). JOB is one of ci/eas/eas.json's profiles:
#   quick        the apple workflow's quick job (builds, HearthKit tests)
#   talk-iphone  its "talk (iphone)" job (ci/apple/talk-tests.sh iphone)
#   full-iphone  its "full (iphone)" job (ci/apple/ui-tests.sh iphone)
#   desktop-mac  the desktop-mac workflow's kit and ui jobs (DesktopKit's
#                tests, ci/apple/desktop-tests.sh)
#   talk-adhoc   not a test: Hearth Talk's signed ad hoc IPA, the release
#                workflow's ios job (ci/eas/ipa.sh), signed with the EAS
#                project's secret variables. The IPA stays on EAS as the
#                build's file until ci/eas-fetch.sh brings it here;
#                nothing publishes it (release/release.sh does that, from
#                GitHub's build of main).
#
# What goes up is a folder made here, never the checkout itself: the
# commit's files (git archive), the PDF engine at the commit's
# ENGINE_REV less tools/export/engine-private-paths.txt (what GitHub's
# jobs get from the pdf-engine tag), and this checkout's ci/eas/ (the
# worker's steps, so a branch from before them runs too) with the
# commit and the core's hash written beside them. Nothing is built on
# this server, and nothing goes through the public mirror.
#
# Prints the build's id and page, and the command that waits for it and
# brings its screenshots back (ci/eas-fetch.sh).
#
# Settings: release/eas.env (the EAS account, project and token file;
# every one required). Each iOS build is billed by EAS per build, not
# per minute (the account's plan credit, then its pay-as-you-go price).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
[ $# = 2 ] || { echo "usage: ci/eas-run.sh CHECKOUT quick|talk-iphone|full-iphone|desktop-mac|talk-adhoc" >&2; exit 2; }
checkout="$(cd "$1" && pwd)"
job=$2
case "$job" in
  quick | talk-iphone | full-iphone | desktop-mac | talk-adhoc) ;;
  *) echo "unknown job $job (quick, talk-iphone, full-iphone, desktop-mac, talk-adhoc)" >&2; exit 2 ;;
esac
# shellcheck source=/dev/null
. "$here/ci/eas/settings.sh"

[ -z "$(git -C "$checkout" status --porcelain --untracked-files=no)" ] ||
  { echo "$checkout has changes that are not committed; commit them first" >&2; exit 1; }
commit=$(git -C "$checkout" rev-parse HEAD)
branch=$(git -C "$checkout" rev-parse --abbrev-ref HEAD)

# The upload, on disk (never /tmp), removed when the build has started.
stage="$here/.work/eas/stage-$job-${commit:0:12}"
rm -rf "$stage" && mkdir -p "$stage/.eas/build" "$stage/.engine"
trap 'rm -rf "$stage"' EXIT
git -C "$checkout" archive "$commit" | tar -x -C "$stage"

# The engine: unpacked by the checkout's own script, copied less the
# paths the public copy leaves out.
"$checkout/ci/pdf-engine.sh" unpack
cp -a "$checkout/.engine/pdfcraft" "$stage/.engine/pdfcraft"
(
  cd "$stage/.engine/pdfcraft"
  while IFS= read -r pattern; do
    case "$pattern" in '' | '#'*) continue ;; esac
    # Unquoted on purpose: the lines are shell patterns.
    for p in $pattern; do rm -rf -- "$p"; done
  done < "$here/tools/export/engine-private-paths.txt"
)

# The worker's steps and settings, from this checkout.
rm -rf "$stage/ci/eas" && mkdir -p "$stage/ci/eas"
cp "$here/ci/eas/job.sh" "$here/ci/eas/ipa.sh" "$stage/ci/eas/"
cp "$here/ci/eas/ipa.yml" "$stage/.eas/build/ipa.yml"
# eas-cli reads an Xcode project at ios/ before it uploads anything (the
# scheme, the target, its bundle identifier); the apps' own project is
# generated on the worker, so the upload carries a placeholder with one
# empty target. Nothing ever builds it.
cp -R "$here/ci/eas/ios" "$stage/ios"
cp "$here/ci/eas/apple.yml" "$stage/.eas/build/apple.yml"
cp "$here/ci/eas/eas.json" "$stage/eas.json"
cp "$here/ci/eas/easignore" "$stage/.easignore"
echo "$commit" > "$stage/ci/eas/commit.txt"
(cd "$checkout" && ci/apple/build-core.sh --hash) > "$stage/ci/eas/core-hash.txt"
eas_project_files "$stage"

# A signed build: the release lane writes Hearth's host over the
# placeholder the public copy has in apple/Config/Hearth.xcconfig and
# refuses a file without it. This checkout has the host itself there, so
# the upload gets the placeholder on those two lines and the host in a
# file of its own for the lane.
if [ "$job" = talk-adhoc ]; then
  xcconfig="$stage/apple/Config/Hearth.xcconfig"
  host=$(sed -n 's/^HEARTH_HOST = //p' "$xcconfig")
  [ -n "$host" ] || { echo "no HEARTH_HOST in apple/Config/Hearth.xcconfig" >&2; exit 1; }
  echo "$host" > "$stage/ci/eas/release-host.txt"
  sed -i -e 's|^HEARTH_HOST = .*$|HEARTH_HOST = hearth.example|' \
    -e 's|^\(HEARTH_ORIGIN = https:/\$()/\).*$|\1hearth.example|' "$xcconfig"
fi

cd "$stage"
# EAS_NO_VCS: the folder is uploaded as it is (less .easignore), not a
# git commit of it. EAS_PROJECT_ROOT: this folder, not the git checkout
# it sits in (eas-cli would take the checkout's top otherwise).
out=$(EAS_NO_VCS=1 EAS_PROJECT_ROOT="$stage" eas build --platform ios --profile "$job" --non-interactive --no-wait --json \
  --message "$job $branch ${commit:0:12}")
id=$(echo "$out" | jq -r '.[0].id')
[ -n "$id" ] && [ "$id" != null ] || { echo "EAS did not start a build:" >&2; echo "$out" >&2; exit 1; }
echo "build $id: $job of $branch at ${commit:0:12}"
echo "https://expo.dev/accounts/$EAS_OWNER/projects/$EAS_SLUG/builds/$id"
echo "results: ci/eas-fetch.sh $id"
