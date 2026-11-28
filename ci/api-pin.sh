#!/bin/bash
# ci/api-pin.sh URL - refresh core/api/openapi.json, the core's copy of
# Hearth's OpenAPI document, from a running Hearth (its
# /api/v1/openapi.json), and show what changed in the operations the core
# calls. The copy is reviewed like code: a change that removes or renames
# what the core uses becomes a compile error in crates/api.
#
#   ci/api-pin.sh https://hearth.example
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
url=${1:?usage: ci/api-pin.sh HEARTH_ORIGIN}
dest="$root/core/api/openapi.json"
new="$root/.work/openapi.new.json"
mkdir -p "$root/.work"
curl -fsS "${url%/}/api/v1/openapi.json" -o "$new"
python3 -I - "$dest" "$new" "$root/core/api/operations.txt" <<'PY'
import json, sys
old, new = (json.load(open(p)) for p in sys.argv[1:3])
ops = {l.split('#')[0].split()[0] for l in open(sys.argv[3]) if l.split('#')[0].strip()}
def by_id(d):
    return {o.get("operationId"): (m, p, o) for p, ms in d["paths"].items() for m, o in ms.items() if isinstance(o, dict)}
a, b = by_id(old), by_id(new)
for op in sorted(ops):
    if op not in b:
        print(f"GONE: {op} (the core calls it)")
    elif op not in a or json.dumps(a[op][2], sort_keys=True) != json.dumps(b[op][2], sort_keys=True):
        print(f"changed: {op} {b[op][0].upper()} {b[op][1]}")
print(f"operations: {len(a)} -> {len(b)}")
PY
mv "$new" "$dest"
echo "core/api/openapi.json updated; build the core and review git diff"
