#!/bin/bash
# ci/eas-log.sh BUILD [LINES] - the last lines (default 60) of an EAS
# job's log while it runs or after: the worker's time, the step, the
# line. For a job that is taking long, or one that left no results.
# ci/eas-log.sh --workflow RUN [LINES] - the same for an Android job (an
# EAS Workflows run, as ci/eas-run.sh printed it).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
kind=build
if [ "${1:-}" = --workflow ]; then kind=workflow; shift; fi
id=${1:?usage: ci/eas-log.sh [--workflow] ID [LINES]}
lines=${2:-60}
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
if [ "$kind" = workflow ]; then
  view=$(cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas workflow:view "$id" --non-interactive --json)
  echo "$view" | jq -r .status
  job=$(echo "$view" | jq -r '.jobs[0].id')
  (cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas workflow:logs "$job" --non-interactive --json) |
    jq -r 'to_entries[] | .key as $step | .value[] | [(.time // "")[11:19], $step, .msg] | @tsv' | tail -n "$lines"
  exit 0
fi
view=$(cd "$project" && EAS_NO_VCS=1 EAS_PROJECT_ROOT="$project" eas build:view "$id" --json)
echo "$(echo "$view" | jq -r .status)"
# The log is one JSON object per line, in one file per phase.
echo "$view" | jq -r '.logFiles[]' | while IFS= read -r url; do curl -fsSL --compressed "$url"; echo; done > log.jsonl
jq -R -r 'fromjson? | [(.time // "")[11:19], (.buildStepDisplayName // .phase // ""), .msg] | @tsv' log.jsonl | tail -n "$lines"
