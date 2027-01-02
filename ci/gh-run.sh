#!/bin/bash
# ci/gh-run.sh [SHA] [WORKFLOW] - wait for the public mirror's run of a
# commit (default: the mirror's main) and print each job's result; for a
# failed job, the lines around its errors. For agents on Linux, which see
# GitHub's runs only through gh.
#
#   ci/gh-run.sh                  the newest run of the mirror's main
#   ci/gh-run.sh 1a2b3c4 apple    the apple workflow's run of a commit
#
# The SHA is the mirror's (the filter rewrites hashes); a branch name works
# too. Exit status: 0 when every job passed.
set -uo pipefail
repo=Hearthsuite/hearth-native
ref=${1:-main}
wf=${2:-}
sha=$(gh api "repos/$repo/commits/$ref" --jq .sha) || exit 2
args=(-R "$repo" --commit "$sha" --limit 20 --json databaseId,workflowName,status)
for _ in $(seq 1 60); do
  ids=$(gh run list "${args[@]}" --jq ".[]|select(\"$wf\"==\"\" or (.workflowName|ascii_downcase)==\"$wf\")|.databaseId")
  [ -n "$ids" ] && break
  sleep 5
done
[ -n "$ids" ] || { echo "no run for ${sha:0:12} ${wf}" >&2; exit 2; }
rc=0
for id in $ids; do
  gh run watch "$id" -R "$repo" --exit-status >/dev/null 2>&1
  name=$(gh run view "$id" -R "$repo" --json workflowName --jq .workflowName)
  while read -r job conclusion jid; do
    echo "$name/$job: $conclusion (run $id)"
    if [ "$conclusion" != success ] && [ "$conclusion" != skipped ]; then
      rc=1
      gh api "repos/$repo/actions/jobs/$jid/logs" 2>/dev/null | cut -c30- |
        grep -E -B2 -A14 '^(error(\[|:)|warning: unused|thread .* panicked|test result: FAILED|failures:|FAILURE|e: |\*\* BUILD FAILED|error: )' | sed '/##\[error\]/q' | head -150
    fi
  done < <(gh run view "$id" -R "$repo" --json jobs --jq '.jobs[]|.name+" "+(.conclusion//"none")+" "+(.databaseId|tostring)' | sed 's/ \([^ ]*\) \([0-9]*\)$/\t\1\t\2/' | tr ' ' '_' | tr '\t' ' ')
done
exit $rc
