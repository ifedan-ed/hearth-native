#!/bin/bash
# ci/eas/job.sh STEP - what an EAS macOS worker runs for one Apple job
# (ci/eas/apple.yml calls the steps in this order; ci/eas-run.sh starts
# the build). The same commands as .github/workflows/apple.yml, for a
# branch that should not wait for GitHub's macOS runners.
#
#   setup  checks the worker's Xcode is the one GitHub's runners use,
#          installs XcodeGen and jq, and makes the upload a git folder
#          (the upload has no .git; ci/apple/build-core.sh lists core/
#          with git)
#   core   the core for Apple (ci/apple/build-core.sh) unless the
#          worker's cache step restored .work/apple-core for this core
#          hash; installs Rust first, only then
#   run    the job named by HN_EAS_JOB (eas.json sets it per profile):
#            quick        the workflow's quick job: HearthKit's tests,
#                         the voice probe, the app built for iOS and
#                         macOS, and Hearth Talk for iOS where the
#                         checkout has a Talk target
#            talk-iphone  the workflow's "talk (iphone)" job
#            talk-ipad    the workflow's "talk (ipad)" job
#            full-iphone  the workflow's "full (iphone)" job: UI tests
#                         and screenshots, then the speed budgets
#            walk-iphone  the live walk (ci/apple/walk.sh): both apps
#                         as a person has them on an iPhone simulator,
#                         used by Maestro's flows against a real Hearth
#                         with two temporary accounts, which
#                         ci/eas-run.sh put into ci/eas/walk.env of the
#                         upload (made for the run, deleted after it)
#            desktop-mac  the desktop-mac workflow's kit and ui jobs:
#                         DesktopKit's tests against the stand-in sync
#                         service, then the Mac app's sync screens
#                         (ci/apple/desktop-tests.sh)
#   pack   .work/eas-out.tgz for the artifact step: the screenshots,
#          result bundles, logs and budgets the job left (run even
#          after a failed job, so a failure still brings its pictures)
#
# The job's own exit status is kept in .work/eas-status and returned by
# "pack", after the pack is written: a custom build's run steps stop at
# the first failure, and the pictures of a failed run are the ones
# needed most.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
step=${1:?usage: ci/eas/job.sh setup|core|run|pack}
# What the image must hold (eas.json names the image; GitHub's macos-26
# runners select the same Xcode).
xcode_want=26.6
rust_want=$(sed -n 's/^channel = "\(.*\)"/\1/p' core/rust-toolchain.toml)
mkdir -p .work

setup() {
  set -e
  sw_vers
  sysctl -n hw.ncpu hw.memsize
  local have
  have=$(xcodebuild -version | sed -n 's/^Xcode //p')
  [ "$have" = "$xcode_want" ] || { echo "Xcode $have on this worker, the jobs need $xcode_want (ci/eas/eas.json image)" >&2; exit 1; }
  xcrun simctl list runtimes
  brew install xcodegen jq
  # The scripts list files with git (the core's hash); the upload is a
  # plain folder of the commit's files, so every file is added as it is.
  git init -q
  git add -A -f core ci/apple/build-core.sh ci/apple/build-desktop-core.sh
}

core() {
  set -e
  local want
  want=$(cat ci/eas/core-hash.txt)
  if [ -f .work/apple-core/HearthCoreFFI.xcframework.zip ]; then
    echo "core $want from the cache"
    return
  fi
  echo "core $want not cached: building it"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$rust_want"
  export PATH="$HOME/.cargo/bin:$PATH"
  ci/apple/build-core.sh
}

# The workflow's Set up step of the quick, full and talk jobs.
project() {
  ci/apple/use-core.sh
  chmod +x .work/apple-core/hearth-standin
  (cd apple && xcodegen generate)
}

quick() {
  set -e
  project
  .work/apple-core/hearth-standin --listen 127.0.0.1:18990 &
  # Stopped with the job: a step ends only when its children have.
  trap "kill $!" EXIT
  # HN_SWIFT_TEST_ARGS from ci/eas-run.sh, for diagnosis only (empty:
  # the whole suite as always). Unquoted on purpose: its words are
  # separate arguments.
  local args=""
  [ -f ci/eas/swift-test-args.txt ] && args=$(cat ci/eas/swift-test-args.txt)
  [ -z "$args" ] || echo "swift test $args (HN_SWIFT_TEST_ARGS)"
  # shellcheck disable=SC2086
  # A crash of the test process (a signal) says nothing more in the log:
  # its crash report's crashed thread is printed, then the job fails.
  (cd apple/HearthKit && HN_STANDIN_ORIGIN=http://127.0.0.1:18990 swift test $args) || {
    for f in $(ls -t "$HOME"/Library/Logs/DiagnosticReports/*.ips 2>/dev/null | head -3); do
      echo "== crash report $f"
      python3 - "$f" <<'PY' || head -c 6000 "$f"
import json, sys
text = open(sys.argv[1]).read()
head, _, body = text.partition("\n")
r = json.loads(body)
print(json.loads(head).get("name"), r.get("exception"), r.get("termination", {}).get("indicator"))
images = r.get("usedImages", [])
for t in r.get("threads", []):
    if not t.get("triggered"):
        continue
    for fr in t.get("frames", [])[:40]:
        img = images[fr["imageIndex"]].get("name", "?") if fr.get("imageIndex", -1) < len(images) else "?"
        print(" ", img, fr.get("symbol", "?"), fr.get("sourceFile", ""), fr.get("sourceLine", ""))
PY
    done
    exit 1
  }
  ci/apple/voice-probe.sh
  xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Debug \
    -destination 'generic/platform=iOS' -derivedDataPath .work/derived \
    CODE_SIGNING_ALLOWED=NO build > .work/build-ios.log 2>&1 || { grep -E -A5 'error:' .work/build-ios.log | head -80; exit 1; }
  grep -c 'warning:' .work/build-ios.log || true
  # Hearth Talk is a target of the branches that have it.
  if grep -q '^  Talk:' apple/project.yml; then
    xcodebuild -project apple/Hearth.xcodeproj -scheme Talk -configuration Debug \
      -destination 'generic/platform=iOS' -derivedDataPath .work/derived \
      CODE_SIGNING_ALLOWED=NO build > .work/build-talk.log 2>&1 || { grep -E -A5 'error:' .work/build-talk.log | head -80; exit 1; }
  fi
  xcodebuild -project apple/Hearth.xcodeproj -scheme Hearth -configuration Debug \
    -destination 'generic/platform=macOS' -derivedDataPath .work/derived \
    -xcconfig apple/Config/CI.xcconfig build > .work/build-mac.log 2>&1 || { grep -E -A5 'error:' .work/build-mac.log | head -80; exit 1; }
  grep -E 'warning:' .work/build-mac.log | grep -v '/HearthCore.swift' | sort -u | head -40 || true
}

# The workflow's "talk (iphone)" or "talk (ipad)" job, narrowed when
# ci/eas-run.sh asked for some modes or tests (HN_UI_MODES, HN_UI_TESTS,
# read by ci/apple/talk-tests.sh).
talk() {
  set -e
  project
  if [ -s ci/eas/ui-narrow.env ]; then
    set -a; . ci/eas/ui-narrow.env; set +a
    echo "narrowed: modes '${HN_UI_MODES:-all}', tests '${HN_UI_TESTS:-all}'"
  fi
  ci/apple/talk-tests.sh "$1"
}

full_iphone() {
  project || return 1
  local rc=0
  # A narrower run asked for by ci/eas-run.sh (HN_UI_MODES, HN_UI_TESTS):
  # those modes and tests only, and no budgets.
  if [ -s ci/eas/ui-narrow.env ]; then
    set -a; . ci/eas/ui-narrow.env; set +a
    # HN_UI_MODES=budgets: the speed budgets alone (the fourth job beside
    # the four modes' jobs, so no job runs past EAS's two hours).
    if [ "${HN_UI_MODES:-}" = budgets ]; then
      echo "narrowed: budgets only"
      ci/apple/ui-tests.sh iphone budgets || rc=1
      return $rc
    fi
    # HN_UI_MODES=webreader: the budgets' web reader step alone (Safari
    # timing Hearth's web reader on the simulator), for work on it.
    if [ "${HN_UI_MODES:-}" = webreader ]; then
      echo "narrowed: the web reader's step only"
      ci/apple/ui-tests.sh iphone webreader || rc=1
      return $rc
    fi
    echo "narrowed: modes '${HN_UI_MODES:-all}', tests '${HN_UI_TESTS:-all}'"
    ci/apple/ui-tests.sh iphone ui || rc=1
    return $rc
  fi
  ci/apple/ui-tests.sh iphone ui || rc=1
  # The workflow runs the budgets after a failed UI step too.
  ci/apple/ui-tests.sh iphone budgets || rc=1
  return $rc
}

# The live walk: the accounts and the narrowing from ci/eas/walk.env.
walk_iphone() {
  project || return 1
  [ -s ci/eas/walk.env ] || { echo "no ci/eas/walk.env (ci/eas-run.sh writes it from HN_LIVE_*)" >&2; return 1; }
  set -a; . ci/eas/walk.env; set +a
  rm -f ci/eas/walk.env
  ci/apple/walk.sh
}

# The desktop-mac workflow's kit and ui jobs on one worker.
desktop_mac() {
  project || return 1
  local rc=0
  (cd apple/HearthKit && HN_SYNC_STANDIN="$root/.work/apple-core/hearth-sync-standin" \
    swift test --filter DesktopKitTests) > .work/build-desktopkit.log 2>&1 || { tail -60 .work/build-desktopkit.log; rc=1; }
  ci/apple/desktop-tests.sh || rc=1
  return $rc
}

run() {
  local job=${HN_EAS_JOB:?HN_EAS_JOB is not set (ci/eas/eas.json sets it per profile)}
  echo "job $job, commit $(cat ci/eas/commit.txt)"
  local started=$SECONDS rc
  case "$job" in
    quick) (quick) ;;
    talk-iphone) (talk iphone) ;;
    talk-ipad) (talk ipad) ;;
    full-iphone) (full_iphone) ;;
    walk-iphone) (walk_iphone) ;;
    desktop-mac) (desktop_mac) ;;
    *) echo "unknown job $job" >&2; (exit 2) ;;
  esac
  rc=$?
  echo "$rc" > .work/eas-status
  echo "job $job ended with status $rc after $((SECONDS - started)) s"
}

pack() {
  # Only what exists: each job leaves its own folders.
  local paths=() p
  for p in .work/talk-ui/shots .work/talk-ui/results .work/talk-ui/logs \
    .work/apple-ui/shots .work/apple-ui/results .work/apple-ui/logs .work/apple-ui/budgets-*.txt \
    .work/desktop-mac/shots .work/desktop-mac/results .work/desktop-mac/logs \
    .work/walk .work/build-*.log .work/eas-status; do
    [ -e "$p" ] && paths+=("$p")
  done
  tar -czf .work/eas-out.tgz "${paths[@]}"
  ls -l .work/eas-out.tgz
  [ -f .work/eas-status ] || { echo "the job never ran" >&2; exit 1; }
  exit "$(cat .work/eas-status)"
}

case "$step" in
  setup | core | run | pack) "$step" ;;
  *) echo "unknown step $step" >&2; exit 2 ;;
esac
