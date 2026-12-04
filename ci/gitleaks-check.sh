#!/bin/bash
# ci/gitleaks-check.sh - proves the public scan's allowlist (.gitleaks.toml)
# is no wider than its listed files: in a scratch repository holding this
# config, a real-looking key in an ordinary file must fail the scan, the
# same key in a listed vector file must pass, and in a file beside the
# vectors (same folder, another name) must fail. Same pinned gitleaks as
# tools/export/public-mirror.sh.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
GITLEAKS=ghcr.io/gitleaks/gitleaks:v8.28.0
work="$root/.work/gitleaks-check"
# A key of the shape the generic rule catches, made fresh each run (never
# written into this file, which the scan reads too).
newkey() {
  key="\"key\": \"$(python3 -I -c 'import secrets, string; print("".join(secrets.choice(string.ascii_letters + string.digits) for _ in range(36)))')\""
}

scan() { # scan FILE [CONFIG] -> gitleaks's exit: 0 nothing found, 1 a leak found
  local config="${2:-$root/.gitleaks.toml}"
  rm -rf "$work" && mkdir -p "$work/repo/$(dirname "$1")"
  [ "$config" = none ] || cp "$config" "$work/repo/.gitleaks.toml"
  printf '{\n %s\n}\n' "$key" > "$work/repo/$1"
  git -C "$work/repo" init -q && git -C "$work/repo" add -A
  git -C "$work/repo" -c user.name=check -c user.email=check@example.org commit -qm check
  docker run --rm -v "$work/repo:/repo:ro" "$GITLEAKS" git /repo --no-banner >/dev/null 2>&1
}

# The generic rule has its own allowlist (stopwords such as "user", a few
# patterns), which lets about one random key in a hundred through: such a
# key would make every "must be caught" case below fail and the "passes"
# case pass for nothing. So the key is first proven caught by gitleaks's
# own rules alone (no .gitleaks.toml), drawing a fresh one if not; a check
# that cannot get a caught key refuses.
tries=0
while :; do
  newkey
  rc=0
  scan core/crates/talk/src/keys.json none || rc=$?
  [ "$rc" = 1 ] && break
  [ "$rc" = 0 ] || { echo "FAIL: gitleaks did not run (exit $rc)"; rm -rf "$work"; exit 2; }
  tries=$((tries + 1))
  [ "$tries" -lt 10 ] || { echo "FAIL: no key the default rules catch in $tries tries"; rm -rf "$work"; exit 2; }
done

fail=0
expect() { # expect WANT FILE WHAT: the scan of FILE must exit WANT
  local rc=0
  scan "$2" || rc=$?
  if [ "$rc" = "$1" ]; then echo "ok: $3"; else echo "FAIL: $3 (gitleaks exited $rc)"; fail=1; fi
}
expect 1 core/crates/talk/src/keys.json "a key in an ordinary file is caught"
expect 1 core/crates/talk/tests/other-vectors.json "a key beside the vectors is caught"
expect 1 core/crates/crypt/vectors/new.json "a new file among the crypto vectors is caught"
expect 0 core/crates/talk/tests/web-vectors.json "a listed vector file passes"
rm -rf "$work"
exit $fail
