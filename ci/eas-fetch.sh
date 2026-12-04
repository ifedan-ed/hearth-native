#!/bin/bash
# ci/eas-fetch.sh BUILD - wait for an EAS job (ci/eas-run.sh printed its
# id) and bring its results to Linux.
# ci/eas-fetch.sh --workflow RUN - the same for an Android job (an EAS
# Workflows run; ci/eas-run.sh printed this command): .work/eas/<run>/
# gets out/ (the lane's output: shots/, instrument-*.txt, logcat-*.txt,
# budgets.txt, unit/, apks/ with the lint reports, reports/<module>/ with
# Gradle's pages, the emulator's log), log.txt (the job's whole log) and
# times.txt (from the run's start to the job's first log line, and the
# job's own first to last line: what the worker was billed for).
#
# For an Apple build: .work/eas/<build>/ gets the
# screenshots (talk-ui/shots, apple-ui/shots or desktop-mac/shots), result bundles and logs
# the job packed, and times.txt (how long the build waited for a worker
# and how long it ran); for a signed build (job talk-adhoc), the IPA and
# ios/ with its verification report. Prints the screenshots' paths. Look
# at every one.
#
# Exit status: 0 when the job passed; 1 when it failed (the results are
# fetched all the same); 2 when the build was cancelled or left nothing.
set -uo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
kind=build
if [ "${1:-}" = --workflow ]; then kind=workflow; shift; fi
id=${1:?usage: ci/eas-fetch.sh BUILD_ID | ci/eas-fetch.sh --workflow RUN_ID}
# shellcheck source=/dev/null
. "$here/ci/eas/settings.sh"
dir="$here/.work/eas/$id"
mkdir -p "$dir"
# eas-cli runs in, and reads its project from, a folder of its own (EAS_PROJECT_ROOT
# below), not from the git checkout this sits in.
project="$here/.work/eas/project"
mkdir -p "$project"
eas_project_files "$project"
cd "$dir"

# An Android job: one custom job in a workflow run.
fetch_workflow() {
  local view status job
  while :; do
    view=$(cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas workflow:view "$id" --non-interactive --json) || { echo "could not read run $id" >&2; exit 2; }
    status=$(echo "$view" | jq -r .status)
    case "$status" in
      SUCCESS | FAILURE | CANCELED) break ;;
    esac
    sleep 30
  done
  echo "$view" > run.json
  job=$(jq -r '.jobs[0].id' run.json)
  (cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas workflow:logs "$job" --non-interactive --json) > log.json ||
    echo "could not read the job's log" >&2
  jq -r 'to_entries[] | .key as $step | .value[] | [.time, $step, .msg] | @tsv' log.json > log.txt 2>/dev/null
  # The run's start, the job's first and last log lines (ISO times).
  local created first last
  created=$(jq -r .createdAt run.json)
  first=$(cut -f1 log.txt | sort | head -1)
  last=$(cut -f1 log.txt | sort | tail -1)
  secs() { echo $(($(date -d "$2" +%s) - $(date -d "$1" +%s))); }
  {
    echo "run $id: $status ($(jq -r '.workflow.fileName' run.json), job $(jq -r '.jobs[0].name' run.json))"
    if [ -n "$first" ]; then
      echo "waited for a worker: $(secs "$created" "$first") s"
      echo "ran: $(secs "$first" "$last") s"
    fi
    echo "started $created, ended $(jq -r .updatedAt run.json)"
  } | tee times.txt
  local url
  url=$(jq -r '[.jobs[0].artifacts[]? | select(.name == "results")][0].downloadUrl // empty' run.json)
  [ -n "$url" ] || { echo "run $id left no results (log.txt)" >&2; tail -40 log.txt >&2; exit 2; }
  curl -fsSL "$url" -o eas-out.tgz || { echo "could not download the results" >&2; exit 2; }
  # The pack holds .work/out and .work/eas-status: out/ and eas-status here.
  tar -xzf eas-out.tgz --strip-components=1 && rm eas-out.tgz
  [ -f eas-status ] && echo "the job's own exit status: $(cat eas-status)"
  [ -f out/budgets.txt ] && cat out/budgets.txt
  find "$dir" -name '*.png' | sort
  [ "$status" = SUCCESS ]
  exit
}
[ "$kind" = workflow ] && fetch_workflow

while :; do
  view=$(cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas build:view "$id" --json) || { echo "could not read build $id" >&2; exit 2; }
  status=$(echo "$view" | jq -r .status)
  case "$status" in
    FINISHED | ERRORED | CANCELED) break ;;
  esac
  sleep 30
done
echo "$view" > build.json

# EAS's own measures of the build, in milliseconds.
seconds() { jq -r --arg k "$1" '.metrics[$k] / 1000 | round' build.json; }
{
  echo "build $id: $status ($(jq -r .message build.json))"
  echo "waited for a worker: $(seconds buildQueueTime) s"
  echo "ran: $(seconds buildDuration) s"
  echo "started $(jq -r .createdAt build.json), ended $(jq -r .completedAt build.json)"
} | tee times.txt

# A signed build's app file (job talk-adhoc); named below, once the
# results say what the lane called it.
app=$(jq -r '.artifacts.applicationArchiveUrl // empty' build.json)
if [ -n "$app" ]; then
  curl -fsSL "$app" -o app.ipa || { echo "could not download the app file" >&2; exit 2; }
fi
url=$(jq -r '.artifacts.buildArtifactsUrl // empty' build.json)
[ -n "$url" ] || { echo "build $id left no results (ci/eas-log.sh $id)" >&2; exit 2; }
curl -fsSL "$url" -o eas-out.tgz || { echo "could not download the results" >&2; exit 2; }
# The pack holds the job's folders under one top folder (.work/ for the
# test jobs: talk-ui, apple-ui, the build logs; out/ for a signed
# build: ios/); they come out directly in this folder.
tar -xzf eas-out.tgz --strip-components=1 && rm eas-out.tgz
# EAS stores the app file under a name of its own; the lane's name is
# its verification report's (ios/<app>-<version>-<build>.ipa.verify.txt).
if [ -f app.ipa ]; then
  report=$(ls ios/*.ipa.verify.txt) || { echo "no verification report beside the IPA" >&2; exit 2; }
  mv app.ipa "${report%.verify.txt}"
  ls -l "$dir"/ios
fi
# The test jobs record their own exit status (ci/eas/job.sh).
[ -f eas-status ] && echo "the job's own exit status: $(cat eas-status)"
find "$dir" -name '*.png' | sort
[ "$status" = FINISHED ]
