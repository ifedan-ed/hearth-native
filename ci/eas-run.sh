#!/bin/bash
# ci/eas-run.sh CHECKOUT JOB - start one job of a branch on EAS: an Apple
# job on a macOS worker, for when GitHub's macOS queue is long, or an
# Android job on a Linux worker, so Android builds and UI tests need not
# queue on the test machine. A release is made by release/release.sh, never from
# here.
#
#   ci/eas-run.sh ../talk-apps-apple-6 talk-iphone
#   HN_ONLY=talk ci/eas-run.sh ../b16-uploads android-ui
#
# CHECKOUT is any worktree of this repository; its HEAD commit is what
# runs (tracked changes not committed are refused, so a result always
# names a commit). JOB is one of ci/eas/eas.json's profiles:
#   quick        the apple workflow's quick job (builds, HearthKit tests)
#   talk-iphone  its "talk (iphone)" job (ci/apple/talk-tests.sh iphone)
#   talk-ipad    its "talk (ipad)" job (ci/apple/talk-tests.sh ipad)
#   full-iphone  its "full (iphone)" job (ci/apple/ui-tests.sh iphone)
#   walk-iphone  the live walk on an iPhone simulator (ci/apple/walk.sh):
#                both apps as a person has them, used by Maestro's flows
#                (flows/maestro/live) against a real Hearth. Needs the
#                same HN_LIVE_* as android-walk below and reads the same
#                HN_WALK_APPS, HN_WALK_FLOWS and HN_WALK_MODES; they go
#                up in the upload's ci/eas/walk.env (the accounts are
#                made for the run and deleted after it)
#   desktop-mac  the desktop-mac workflow's kit and ui jobs (DesktopKit's
#                tests, ci/apple/desktop-tests.sh)
#   talk-adhoc   not a test: Hearth Talk's signed ad hoc IPA, the release
#                workflow's ios job (ci/eas/ipa.sh), signed with the EAS
#                project's secret variables. The IPA stays on EAS as the
#                build's file until ci/eas-fetch.sh brings it here;
#                nothing publishes it (release/release.sh does that, from
#                GitHub's build of main).
# Android jobs are EAS Workflows custom jobs (ci/eas/android-*.yml), the
# same lane as the test machine's (ci/lanes/android.sh through
# ci/eas/android-job.sh):
#   android-quick  the lane's build (debug, benchmark and test APKs,
#                  lint) and its JVM tests, the core built there
#   android-ui     the lane's UI tests and screenshots on the worker's
#                  own emulator (a phone; HN_DEVICE=tablet the tablet),
#                  light, dark and large, against the stand-in on the
#                  worker; HN_CLASS as on the test machine, and an HN_ONLY the
#                  job acts on (dav, notes, transfer-budgets, or one the
#                  commit's lane checks in device_tests(); any other is
#                  refused), taken from this script's environment
#   android-walk   the live walk (the lane's walk step): the release
#                  builds of both apps on a phone, used by Maestro's
#                  flows (flows/maestro/live) against a real Hearth with
#                  two temporary accounts. HN_LIVE_ORIGIN, HN_LIVE_USER,
#                  HN_LIVE_PASSWORD, HN_LIVE_USER_B and
#                  HN_LIVE_PASSWORD_B are required in this script's
#                  environment (accounts made for the run and deleted
#                  after it: their passwords stay in the run's inputs);
#                  HN_WALK_APPS, HN_WALK_FLOWS and HN_WALK_MODES narrow
#                  it as the lane reads them
#
# What goes up is a folder made here, never the checkout itself: the
# commit's files (git archive), the PDF engine at the commit's
# ENGINE_REV less tools/export/engine-private-paths.txt (what GitHub's
# jobs get from the pdf-engine tag), Hearth's Readium at the commits the
# commit pins (ci/readium.sh), and this checkout's ci/eas/ (the
# worker's steps, so a branch from before them runs too) with the
# commit and the core's hash written beside them. Nothing is built on
# this server, and nothing goes through the public mirror.
#
# Two more forms, for the account's queue (each runs eas-cli in a project
# folder of its own under .work/eas/, as ci/eas-fetch.sh does):
#   ci/eas-run.sh runs                    recent builds and workflow runs
#                                         with their status (reads only)
#   ci/eas-run.sh cancel build|workflow ID  cancels one: an Apple job is a
#                                         build, an Android job a
#                                         workflow run (what eas-run
#                                         printed: "build ..." or "run ...")
#
# Prints the build's (an Android job: the workflow run's) id and page, and
# the command that waits for it and brings its screenshots back
# (ci/eas-fetch.sh).
#
# Settings: release/eas.env (the EAS account, project and token file;
# every one required). Each iOS build is billed by EAS per build, not
# per minute (the account's plan credit, then its pay-as-you-go price);
# an Android job per minute of its worker.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
jobs="quick|talk-iphone|talk-ipad|full-iphone|walk-iphone|desktop-mac|talk-adhoc|android-quick|android-ui|android-walk"

# eas-cli in a project folder of its own (it refuses to run outside one).
in_project() {
  # shellcheck source=/dev/null
  . "$here/ci/eas/settings.sh"
  local project="$here/.work/eas/project"
  mkdir -p "$project"
  eas_project_files "$project"
  (cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas "$@" < /dev/null)
}
case "${1:-}" in
  runs)
    echo "builds:"
    in_project build:list --limit 10 --json --non-interactive |
      jq -r '.[] | [.id, .platform, .status, .createdAt, (.message // "")] | @tsv'
    echo "workflow runs:"
    in_project workflow:runs --limit 10 --json |
      jq -r '.[] | [.id, (.workflowFileName // .workflowName // ""), .status, (.startedAt // .createdAt // "")] | @tsv'
    exit 0
    ;;
  cancel)
    [ $# = 3 ] || { echo "usage: ci/eas-run.sh cancel build|workflow ID" >&2; exit 2; }
    # Only one still waiting or running is cancelled; EAS answers a
    # finished one with a bare "GraphQL request failed".
    case "$2" in
      build) status=$(in_project build:view "$3" --json | jq -r .status) ;;
      workflow) status=$(in_project workflow:view "$3" --non-interactive --json | jq -r .status) ;;
      *) echo "cancel takes build or workflow, not $2" >&2; exit 2 ;;
    esac
    [ -n "$status" ] || { echo "could not read $2 $3" >&2; exit 1; }
    case "$status" in
      NEW | IN_QUEUE | IN_PROGRESS | PENDING_CANCEL | WAITING | ACTION_REQUIRED) ;;
      *) echo "$3 already $status; nothing to cancel"; exit 0 ;;
    esac
    case "$2" in
      build) in_project build:cancel "$3" --non-interactive ;;
      workflow) in_project workflow:cancel "$3" --non-interactive ;;
    esac
    exit
    ;;
esac
[ $# = 2 ] || { echo "usage: ci/eas-run.sh CHECKOUT $jobs | runs | cancel build|workflow ID" >&2; exit 2; }
checkout="$(cd "$1" && pwd)"
job=$2
case "$job" in
  quick | talk-iphone | talk-ipad | full-iphone | walk-iphone | desktop-mac | talk-adhoc) platform=ios ;;
  android-quick | android-ui | android-walk) platform=android ;;
  *) echo "unknown job $job ($jobs)" >&2; exit 2 ;;
esac
# shellcheck source=/dev/null
. "$here/ci/eas/settings.sh"

[ -z "$(git -C "$checkout" status --porcelain --untracked-files=no)" ] ||
  { echo "$checkout has changes that are not committed; commit them first" >&2; exit 1; }
commit=$(git -C "$checkout" rev-parse HEAD)
branch=$(git -C "$checkout" rev-parse --abbrev-ref HEAD)
# HN_ONLY is refused unless the job acts on it, as any other value would
# quietly run the whole suite. android-ui acts on the values
# ci/eas/android-job.sh sends to the lane's emulator step (dav, notes,
# transfer-budgets) and those the commit's own lane checks in
# device_tests() (talk, and whatever a branch adds there). For one flow,
# HN_CLASS names its test class.
if [ -n "${HN_ONLY:-}" ]; then
  [ "$job" = android-ui ] ||
    { echo "HN_ONLY is for android-ui only; $job does not read it" >&2; exit 2; }
  only_known="dav notes transfer-budgets $(git -C "$checkout" show "$commit:ci/lanes/android.sh" |
    awk '/^device_tests\(\) \{/,/^\}/' |
    sed -n 's/.*if \[ "\${HN_ONLY:-}" = \([a-z-]*\) \].*/\1/p' | tr '\n' ' ')"
  case " $only_known " in
    *" $HN_ONLY "*) ;;
    *) echo "HN_ONLY=$HN_ONLY is not one android-ui acts on at ${commit:0:12} ($only_known);" \
      "for one flow use HN_CLASS=com.danvics.hearth.<Name>FlowTest" >&2; exit 2 ;;
  esac
fi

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

# Hearth's own Readium (the Library's EPUB reader), for a commit that
# pins it (ci/readium.sh in the commit): unpacked by the checkout's own
# script from the forks' checkouts at apple/READIUM_REV and
# android/READIUM_REV, copied less tools/export/readium-private-paths.txt
# (what GitHub's jobs get from the readium-* tags). A missing checkout or
# commit stops here with one line.
if [ -f "$stage/ci/readium.sh" ]; then
  "$checkout/ci/readium.sh" unpack
  cp -a "$checkout/.engine/readium-swift" "$checkout/.engine/readium-kotlin" "$stage/.engine/"
  for r in "$stage/.engine/readium-swift" "$stage/.engine/readium-kotlin"; do
    (
      cd "$r"
      while IFS= read -r pattern; do
        case "$pattern" in '' | '#'*) continue ;; esac
        # Unquoted on purpose: the lines are shell patterns.
        for p in $pattern; do rm -rf -- "$p"; done
      done < "$here/tools/export/readium-private-paths.txt"
    )
  done
fi

# The worker's steps and settings, from this checkout.
rm -rf "$stage/ci/eas" && mkdir -p "$stage/ci/eas"
echo "$commit" > "$stage/ci/eas/commit.txt"
cp "$here/ci/eas/easignore" "$stage/.easignore"
eas_project_files "$stage"
# eas-cli looks for eas.json in every project folder (the Android jobs use
# none of its profiles).
cp "$here/ci/eas/eas.json" "$stage/eas.json"
if [ "$platform" = android ]; then
  cp "$here/ci/eas/android-job.sh" "$stage/ci/eas/"
  mkdir -p "$stage/.eas/workflows"
  cp "$here/ci/eas/$job.yml" "$stage/.eas/workflows/$job.yml"
  # The lane's selections, as the workflow's inputs. eas-cli reads them
  # from standard input when that is not a terminal (and waits for its
  # end), so they always go that way, from a file.
  inputs="$here/.work/eas/inputs-$job-${commit:0:12}.json"
  if [ "$job" = android-ui ]; then
    # HN_LIVE_* only for HN_ONLY=speed: a temporary account's password
    # stays in the run's inputs, so it is made for the run and deleted after.
    ( umask 077; jq -n --arg only "${HN_ONLY:-}" --arg class "${HN_CLASS:-}" --arg device "${HN_DEVICE:-phone}" \
      --arg origin "${HN_LIVE_ORIGIN:-}" --arg user "${HN_LIVE_USER:-}" --arg password "${HN_LIVE_PASSWORD:-}" \
      '{only: $only, class: $class, device: $device, live_origin: $origin, live_user: $user, live_password: $password}' > "$inputs" )
  elif [ "$job" = android-walk ]; then
    : "${HN_LIVE_ORIGIN:?android-walk needs two temporary accounts in HN_LIVE_*}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}" "${HN_LIVE_USER_B:?}" "${HN_LIVE_PASSWORD_B:?}"
    ( umask 077; jq -n --arg apps "${HN_WALK_APPS:-hearth talk}" --arg flows "${HN_WALK_FLOWS:-}" --arg modes "${HN_WALK_MODES:-light dark large}" \
      --arg origin "$HN_LIVE_ORIGIN" --arg user "$HN_LIVE_USER" --arg password "$HN_LIVE_PASSWORD" \
      --arg user_b "$HN_LIVE_USER_B" --arg password_b "$HN_LIVE_PASSWORD_B" \
      '{apps: $apps, flows: $flows, modes: $modes, live_origin: $origin, live_user: $user, live_password: $password,
        live_user_b: $user_b, live_password_b: $password_b}' > "$inputs" )
    # What the walk's APKs are built from, for the workflow's cache key
    # (the lane checks the kept APKs against the sources themselves).
    git -C "$checkout" rev-parse "$commit:android" "$commit:core" "$commit:core/crates/pdf/ENGINE_REV" > "$stage/ci/eas/walk-hash.txt"
  else
    echo '{}' > "$inputs"
  fi
  trap 'rm -rf "$stage" "$inputs"' EXIT
  cd "$stage"
  # EAS_NO_VCS and EAS_PROJECT_ROOT as for the Apple build below.
  out=$(EAS_NO_VCS=1 EAS_PROJECT_ROOT="$stage" eas workflow:run ".eas/workflows/$job.yml" --non-interactive --json \
    < "$inputs")
  id=$(echo "$out" | jq -r '.id')
  [ -n "$id" ] && [ "$id" != null ] || { echo "EAS did not start a run:" >&2; echo "$out" >&2; exit 1; }
  # The run's id last, on a line of its own: callers that keep only the
  # end of the output still get it.
  echo "$out" | jq -r '.url'
  echo "results: ci/eas-fetch.sh --workflow $id"
  echo "run $id: $job of $branch at ${commit:0:12}${HN_ONLY:+ HN_ONLY=$HN_ONLY}${HN_CLASS:+ HN_CLASS=$HN_CLASS}${HN_DEVICE:+ HN_DEVICE=$HN_DEVICE}"
  exit 0
fi
cp "$here/ci/eas/job.sh" "$here/ci/eas/ipa.sh" "$stage/ci/eas/"
# HN_SWIFT_TEST_ARGS: words added to the quick job's `swift test` of
# apple/HearthKit, for diagnosis (e.g. --no-parallel, --filter NAME).
# Empty: the job as always. Only quick reads it.
if [ -n "${HN_SWIFT_TEST_ARGS:-}" ] && [ "$job" != quick ]; then
  echo "HN_SWIFT_TEST_ARGS is for quick only; $job does not read it" >&2
  exit 2
fi
printf '%s\n' "${HN_SWIFT_TEST_ARGS:-}" > "$stage/ci/eas/swift-test-args.txt"
# HN_UI_MODES ("light:default dark:xxxl") and HN_UI_TESTS ("testCopilot
# testLibrary"): full-iphone narrowed to those modes and tests, without
# the budgets (ci/eas/job.sh), so a fix can be tried in minutes and the
# four modes can run as four jobs side by side; HN_UI_MODES=budgets runs
# the speed budgets alone, HN_UI_MODES=webreader the budgets' web reader
# step alone (Safari timing Hearth's web reader; no app built, about a
# quarter of a budgets run). talk-iphone and talk-ipad read the modes
# and the tests' names too (Talk's names; budgets and webreader are
# Hearth's alone).
case "$job" in
  full-iphone | talk-iphone | talk-ipad) ;;
  *)
    if [ -n "${HN_UI_MODES:-}" ] || [ -n "${HN_UI_TESTS:-}" ]; then
      echo "HN_UI_MODES and HN_UI_TESTS are for full-iphone, talk-iphone and talk-ipad only; $job does not read them" >&2
      exit 2
    fi
    ;;
esac
: > "$stage/ci/eas/ui-narrow.env"
[ -n "${HN_UI_MODES:-}" ] && printf 'HN_UI_MODES=%q\n' "$HN_UI_MODES" >> "$stage/ci/eas/ui-narrow.env"
[ -n "${HN_UI_TESTS:-}" ] && printf 'HN_UI_TESTS=%q\n' "$HN_UI_TESTS" >> "$stage/ci/eas/ui-narrow.env"
# HN_BUDGETS_ONLY (library) and HN_LIBRARY_OPENS (a count): the budgets
# run narrowed to the Library's part and the book opened that many times
# at its place (ci/apple/ui-tests.sh reads and checks both); only with
# HN_UI_MODES=budgets.
if { [ -n "${HN_BUDGETS_ONLY:-}" ] || [ -n "${HN_LIBRARY_OPENS:-}" ]; } && [ "${HN_UI_MODES:-}" != budgets ]; then
  echo "HN_BUDGETS_ONLY and HN_LIBRARY_OPENS are for HN_UI_MODES=budgets only" >&2
  exit 2
fi
[ -n "${HN_BUDGETS_ONLY:-}" ] && printf 'HN_BUDGETS_ONLY=%q\n' "$HN_BUDGETS_ONLY" >> "$stage/ci/eas/ui-narrow.env"
[ -n "${HN_LIBRARY_OPENS:-}" ] && printf 'HN_LIBRARY_OPENS=%q\n' "$HN_LIBRARY_OPENS" >> "$stage/ci/eas/ui-narrow.env"
# The live walk's accounts and narrowing, for ci/eas/job.sh.
if [ "$job" = walk-iphone ]; then
  : "${HN_LIVE_ORIGIN:?walk-iphone needs two temporary accounts in HN_LIVE_*}" "${HN_LIVE_USER:?}" "${HN_LIVE_PASSWORD:?}" "${HN_LIVE_USER_B:?}" "${HN_LIVE_PASSWORD_B:?}"
  ( umask 077
    for v in HN_LIVE_ORIGIN HN_LIVE_USER HN_LIVE_PASSWORD HN_LIVE_USER_B HN_LIVE_PASSWORD_B HN_WALK_APPS HN_WALK_FLOWS HN_WALK_MODES; do
      if [ -n "${!v:-}" ]; then printf '%s=%q\n' "$v" "${!v}"; fi
    done > "$stage/ci/eas/walk.env" )
  # What the walk's apps are built from, for the build's cache key.
  git -C "$checkout" rev-parse "$commit:apple" "$commit:core" "$commit:ci/apple/walk.sh" \
    "$commit:android/app/build.gradle.kts" "$commit:android/talk/build.gradle.kts" > "$stage/ci/eas/walk-hash.txt"
  cp "$here/ci/eas/walk.yml" "$stage/.eas/build/walk.yml"
fi
cp "$here/ci/eas/ipa.yml" "$stage/.eas/build/ipa.yml"
# eas-cli reads an Xcode project at ios/ before it uploads anything (the
# scheme, the target, its bundle identifier); the apps' own project is
# generated on the worker, so the upload carries a placeholder with one
# empty target. Nothing ever builds it.
cp -R "$here/ci/eas/ios" "$stage/ios"
cp "$here/ci/eas/apple.yml" "$stage/.eas/build/apple.yml"
(cd "$checkout" && ci/apple/build-core.sh --hash) > "$stage/ci/eas/core-hash.txt"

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
echo "build $id: $job of $branch at ${commit:0:12}${HN_SWIFT_TEST_ARGS:+ HN_SWIFT_TEST_ARGS=$HN_SWIFT_TEST_ARGS}${HN_UI_MODES:+ HN_UI_MODES=$HN_UI_MODES}${HN_UI_TESTS:+ HN_UI_TESTS=$HN_UI_TESTS}${HN_BUDGETS_ONLY:+ HN_BUDGETS_ONLY=$HN_BUDGETS_ONLY}${HN_LIBRARY_OPENS:+ HN_LIBRARY_OPENS=$HN_LIBRARY_OPENS}"
echo "https://expo.dev/accounts/$EAS_OWNER/projects/$EAS_SLUG/builds/$id"
echo "results: ci/eas-fetch.sh $id"
