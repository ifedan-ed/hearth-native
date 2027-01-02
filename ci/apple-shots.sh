#!/bin/bash
# ci/apple-shots.sh RUN|BRANCH - fetch an Apple run's screenshots to Linux.
#
# Waits for the public mirror's apple workflow run (a run id, or the newest
# run of a branch), downloads its screenshot artifacts (apple-shots-<device>-<mode>:
# the PNGs the UI tests wrote, the end-of-run screens, the budgets) into
# .work/shots/apple/<run>/<device>-<mode>/, and prints the list and the budgets.
# For a failed run it prints first, per failed job, the failing tests' log
# lines and its last screenshot's path.
#
#   ci/apple-shots.sh apple          the newest apple run of branch apple
#   ci/apple-shots.sh 19876543210    that run
set -uo pipefail
cd "$(dirname "$0")/.."
repo=Hearthsuite/hearth-native
ref=${1:?usage: ci/apple-shots.sh RUN_ID|BRANCH}
if [[ "$ref" =~ ^[0-9]+$ ]]; then
  run=$ref
else
  run=$(gh run list -R "$repo" --workflow apple.yml --branch "$ref" --limit 1 --json databaseId --jq '.[0].databaseId')
  [ -n "$run" ] || { echo "no apple run on $ref" >&2; exit 2; }
fi
echo "run $run: https://github.com/$repo/actions/runs/$run"
gh run watch "$run" -R "$repo" --exit-status >/dev/null 2>&1
conclusion=$(gh run view "$run" -R "$repo" --json conclusion --jq .conclusion)
dir=.work/shots/apple/$run
rm -rf "$dir" && mkdir -p "$dir"
for name in $(gh api "repos/$repo/actions/runs/$run/artifacts" --jq '.artifacts[].name' | grep '^apple-shots-'); do
  gh run download "$run" -R "$repo" -n "$name" -D "$dir/${name#apple-shots-}" >/dev/null 2>&1 ||
    echo "could not download $name" >&2
done

if [ "$conclusion" != success ]; then
  echo "== the run's conclusion: $conclusion"
  while read -r jid job; do
    echo "-- $job"
    gh api "repos/$repo/actions/jobs/$jid/logs" 2>/dev/null | cut -c30- |
      grep -E "FAILED|error:|failed \(|did not appear|OVER|no measurement|XCTAssert|BUILD FAILED" | head -40
    # "full (iphone light-default)": its artifact's folder, iphone-light-default.
    device=$(echo "$job" | sed -n 's/^full (\(iphone\|ipad\|mac\) \([a-z-]*\)).*/\1-\2/p')
    if [ -n "$device" ] && [ -d "$dir/$device" ]; then
      last=$(ls -t "$dir/$device"/shots/*.png 2>/dev/null | head -1)
      [ -n "$last" ] && echo "   last screenshot: $last"
    fi
  done < <(gh run view "$run" -R "$repo" --json jobs \
    --jq '.jobs[]|select(.conclusion!="success" and .conclusion!="skipped")|"\(.databaseId) \(.name)"')
fi

echo "== screenshots in $dir"
find "$dir" -name '*.png' | sort
cat "$dir"/*/budgets-*.txt 2>/dev/null
[ "$conclusion" = success ]
