#!/bin/bash
# ci/apple/desktop-live.sh SERVER_FOLDER [DMG] - Hearth Desktop for the Mac
# on the real sync service and a throwaway Hearth, on GitHub's Macs alone
# (it signs in, syncs ~/Hearth and empties the app's state folder):
#
#   two devices of one account: this Mac's app (signed in through its
#   window, Hearth's page answered by ci/desktop-e2e/web.py; its services
#   run by the LaunchAgent) and hearth-sync by itself on another folder.
#   Files both ways, the services going on without the app, a pause, a
#   conflict, Quit and a new start, Sign Out; then the app from DMG, as a
#   person installs it: put into Applications, opened, and deleted.
#
# The app's own steps are LiveTests (apple/DesktopUITests); this does what
# lies between them, as the UI tests' runner is sandboxed. Needs
# `ci/apple/desktop-tests.sh build` with .work/hearth-sync there, and
# postgresql@18 and valkey from Homebrew. SERVER_FOLDER holds hearth-arm64
# (Hearth's server for macOS). Writes to .work/desktop-mac as
# desktop-tests.sh does.
set -euo pipefail
cd "$(dirname "$0")/../.."
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "on GitHub's Macs alone: it uses ~/Hearth and the app's own state" >&2; exit 2; }
[ "$#" -ge 1 ] || { sed -n '2,20p' "$0" >&2; exit 2; }
root=$PWD
out=$root/.work/desktop-mac
server=$1 dmg=${2:-}
mkdir -p "$out/shots" "$out/results" "$out/logs"
. ci/apple/desktop-xcode.sh
ulimit -n 10240

work=$(mktemp -d /tmp/hearth-live.XXXXXX)
state="$HOME/Library/Application Support/Hearth Desktop"
a=$HOME/Hearth b=$work/b
label=gui/$(id -u)/com.danvics.hearth.desktop.sync
sync=$root/.work/hearth-sync
pgbin=$(brew --prefix postgresql@18)/bin
rm -rf "$state" "$a"
mkdir -p "$b"

pids=()
cleanup() {
  code=$?
  launchctl print "$label" > "$out/logs/agent.txt" 2>&1 || true
  cp "$work/server.log" "$work/b.log" "$out/logs/" 2>/dev/null || true
  for log in "$state"/accounts/*/service.log; do [ ! -f "$log" ] || cp "$log" "$out/logs/app-service.log"; done
  launchctl kill SIGTERM "$label" 2>/dev/null || true
  [ "${#pids[@]}" = 0 ] || kill "${pids[@]}" 2>/dev/null || true
  "$pgbin/pg_ctl" -D "$work/pg" -m immediate stop >/dev/null 2>&1 || true
  [ "$code" = 0 ] || { echo "--- the app's service"; tail -20 "$out/logs/app-service.log"; echo "--- Hearth"; tail -20 "$work/server.log"; } 2>/dev/null
  exit "$code"
}
trap cleanup EXIT

step() { echo "== $* ($(date +%H:%M:%S))"; }
# until_true SECONDS WHAT COMMAND...: waits for COMMAND to succeed.
until_true() {
  local end=$((SECONDS + $1)) what=$2
  shift 2
  until "$@" >/dev/null 2>&1; do
    [ "$SECONDS" -lt "$end" ] || { echo "FAILED: $what" >&2; return 1; }
    sleep 0.5
  done
  echo "  ok: $what"
}
same() { diff -r -x .hearthsync -x .DS_Store "$a" "$b"; }
holds() { [ "$(cat "$1" 2>/dev/null)" = "$2" ]; }
services() { pgrep -f "/hearth-sync --home $state/accounts/" >/dev/null; }
no_services() { ! services; }
agent_runs() { launchctl print "$label" 2>/dev/null | grep -q 'state = running'; }
agent_ended() { ! agent_runs; }
ui() { ui_tests "live-$1" light "LiveTests/$1" TEST_RUNNER_HN_LIVE_SERVER="$url" TEST_RUNNER_HN_LIVE_BROWSER="$work/browser"; }

step "a throwaway Hearth"
free_port() { python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
secret() { head -c 18 /dev/urandom | base64 | tr -d '/+='; }
pgport=$(free_port) kvport=$(free_port) port=$(free_port)
url=http://localhost:$port
secret > "$work/pg.password"
"$pgbin/initdb" -D "$work/pg" -U postgres -A scram-sha-256 --pwfile="$work/pg.password" -E UTF8 --locale=C >/dev/null
"$pgbin/pg_ctl" -D "$work/pg" -w -l "$work/pg.log" \
  -o "-p $pgport -c listen_addresses=127.0.0.1 -c unix_socket_directories=" start >/dev/null
PGPASSWORD=$(cat "$work/pg.password") "$pgbin/createdb" -h 127.0.0.1 -p "$pgport" -U postgres hearth
"$(brew --prefix valkey)/bin/valkey-server" --port "$kvport" --bind 127.0.0.1 --save '' --appendonly no \
  --dir "$work" > "$work/valkey.log" 2>&1 &
pids+=($!)
head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$work/master.key"
install -m 755 "$server/hearth-$(uname -m)" "$work/hearth"
hearth() {
  env PUBLIC_URL="$url" LISTEN="127.0.0.1:$port" VALKEY_URL="redis://127.0.0.1:$kvport/0" \
    DATABASE_URL="postgres://postgres:$(cat "$work/pg.password")@127.0.0.1:$pgport/hearth?sslmode=disable" \
    MASTER_KEY_FILE="$work/master.key" STORAGE=local STORAGE_DIR="$work/files" SYNC_LINEAGE_DIR="$work/lineage" \
    LOG_LEVEL=warn "$work/hearth" "$@"
}
hearth serve > "$work/server.log" 2>&1 &
pids+=($!)
until_true 60 "Hearth answers" curl -fsS "$url/healthz"
hearth new-account-folders set --none >/dev/null
secret > "$work/password"
hearth user create --username macdesk --display-name "Mac desktop" < "$work/password" >/dev/null
web="python3 -I $root/ci/desktop-e2e/web.py $url macdesk $work/password allow"
# One page is left unanswered where `hold` is there.
printf '#!/bin/bash\nrm %s/hold 2>/dev/null && exit 0\nexec %s "$1" 2>>%s/browser.log\n' "$work" "$web" "$work" > "$work/browser"
chmod 755 "$work/browser"

step "the other device"
mkdir -p "$b/Docs"
echo "from the other device" > "$b/Docs/b.txt"
echo "first" > "$b/shared.txt"
"$sync" --home "$work/b-home" connect "$url" "$b" --name other --token-store file --events |
  while IFS= read -r line; do
    page=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1]).get("verify_url") or "")' "$line")
    [ -z "$page" ] || "$work/browser" "$page"
  done
"$sync" --home "$work/b-home" run > "$work/b.log" 2>&1 &
pids+=($!)

step "the app: the first start, a sign-in closed and another, the first sync"
touch "$work/hold"
ui testSignInAfterClosing
[ ! -e "$work/hold" ] || { echo "FAILED: the first sign-in opened no page" >&2; exit 1; }
until_true 60 "the other device's files are in ~/Hearth" same
until_true 5 "the LaunchAgent runs" agent_runs
until_true 5 "the services go on without the app" services

step "both ways, without the app"
mkdir -p "$a/Photos"
head -c 3000000 /dev/urandom > "$a/Photos/picture.bin"
echo "from the Mac" > "$a/Docs/a.txt"
until_true 60 "the Mac's files reach the other device" holds "$b/Docs/a.txt" "from the Mac"
echo "changed there" > "$b/Docs/b.txt"
until_true 60 "the other device's change reaches the Mac" holds "$a/Docs/b.txt" "changed there"
rm "$b/Docs/a.txt"
until_true 60 "a deletion reaches the Mac" test ! -e "$a/Docs/a.txt"
until_true 60 "both hold the same" same
ui testUpToDate

# conflict MAC OTHER: both change shared.txt while the Mac is paused, and
# both versions arrive on both.
both_kept() { for w in "$mine" "$theirs"; do grep -qxF "$w" "$1"/shared*.txt || return 1; done; }
conflict() {
  mine=$1 theirs=$2
  ui testPause
  echo "$mine" > "$a/shared.txt"
  echo "$theirs" > "$b/shared.txt"
  sleep 15
  holds "$a/shared.txt" "$mine" && holds "$b/shared.txt" "$theirs" || { echo "FAILED: a file moved while paused" >&2; exit 1; }
  echo "  ok: nothing moved while paused"
  ui testResume
  until_true 60 "both versions are on the Mac" both_kept "$a"
  until_true 60 "both versions are on the other device" both_kept "$b"
  until_true 60 "both hold the same" same
}
no_copies() { [ -z "$(find "$1" -name '*(conflict *' -o -name '*(replaced*')" ]; }

step "pause, and a conflict: Keep Both"
conflict "the Mac's words" "the other's words"
ui testKeepBoth
settled() { no_copies "$1" && both_kept "$1"; }
until_true 10 "Keep Both gave the copy a name of its own" settled "$a"
until_true 60 "on the other device too" settled "$b"

step "another: Keep This Copy"
conflict "the Mac's later words" "the other's later words"
ui testKeepThisCopy
settled() { no_copies "$1" && holds "$1/shared.txt" "$mine"; }
until_true 10 "the copy took the original's place" settled "$a"
until_true 60 "on the other device too" settled "$b"

step "a folder on each side takes one name: Keep Both"
mkdir -p "$a/Left" "$b/Right"
echo "from the left" > "$a/Left/l.txt"
echo "from the right" > "$b/Right/r.txt"
until_true 60 "the Mac's folder is on the other device" holds "$b/Left/l.txt" "from the left"
until_true 60 "both hold the same" same
ui testPause
"$sync" --home "$work/b-home" pause
sleep 2
mv "$a/Left" "$a/Trip"
mv "$b/Right" "$b/Trip"
"$sync" --home "$work/b-home" resume
sleep 10
ui testResume
set_aside() { [ -n "$(find "$a" -maxdepth 1 -type d -name 'Trip (conflict *')" ]; }
until_true 120 "one of the two is set aside on the Mac" set_aside
ui testKeepBoth
settled() {
  no_copies "$1" && [ "$(find "$1" -maxdepth 1 -type d -name 'Trip*' | wc -l)" -eq 2 ] &&
    grep -qx "from the left" "$1"/Trip*/l.txt && grep -qx "from the right" "$1"/Trip*/r.txt
}
until_true 10 "both folders have names of their own" settled "$a"
until_true 60 "on the other device too" settled "$b"

step "Quit, and a new start"
ui testQuit
until_true 60 "Quit ends the services" no_services
until_true 10 "and the LaunchAgent" agent_ended
echo "while quit" > "$b/Docs/later.txt"
sleep 10
[ ! -e "$a/Docs/later.txt" ] || { echo "FAILED: synced after Quit" >&2; exit 1; }
ui testUpToDate
until_true 60 "a new start syncs what came meanwhile" holds "$a/Docs/later.txt" "while quit"

step "Sign Out"
ui testSignOut
until_true 30 "its service is over" no_services
[ -f "$a/Docs/later.txt" ] || { echo "FAILED: the folder's files went with the sign-out" >&2; exit 1; }
echo "after the sign-out" > "$b/Docs/after.txt"
sleep 10
[ ! -e "$a/Docs/after.txt" ] || { echo "FAILED: synced after Sign Out" >&2; exit 1; }
echo "  ok: the files stay, nothing more is synced"
[ -n "$dmg" ] || exit 0

step "the app as a person installs it"
rm -rf "$a"
ui testSignIn
ui testQuit
until_true 60 "Quit ends the services" no_services
# One copy of the app on the Mac, as a person has it.
rm -rf "$app"
mnt=$work/dmg
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mnt" "$dmg"
ls -la "$mnt"
# Opened where it lies: it asks to be moved, and runs nothing.
open "$mnt/Hearth Desktop.app"
sleep 8
screencapture -x "$out/shots/from-the-image.png"
pgrep -f "$mnt/Hearth Desktop.app/Contents/MacOS/Hearth Desktop" >/dev/null || { echo "FAILED: the app in the image did not stay open" >&2; exit 1; }
agent_ended && no_services || { echo "FAILED: services run from the image" >&2; exit 1; }
echo "  ok: nothing runs from the image"
pkill -f "$mnt/Hearth Desktop.app/Contents/MacOS/Hearth Desktop"
sleep 2
installed="/Applications/Hearth Desktop.app"
ditto "$mnt/Hearth Desktop.app" "$installed"
hdiutil detach -quiet "$mnt"
codesign --verify --deep --strict --verbose=2 "$installed"
spctl --assess --type execute --verbose "$installed" || true
echo "before the installed app" > "$b/Docs/installed.txt"
open "$installed"
until_true 60 "the installed app's service syncs" holds "$a/Docs/installed.txt" "before the installed app"
# The agent goes by its bare name; the service it started has its path.
pgrep -fl "^$installed/Contents/MacOS/hearth-sync --home" || { echo "FAILED: another copy's agent runs" >&2; exit 1; }
screencapture -x "$out/shots/installed.png"
# As when the app is opened again before Quit has ended the services: the
# open app starts them once they have ended.
service_now() { pgrep -f "^$installed/Contents/MacOS/hearth-sync --home"; }
before=$(service_now)
launchctl kill SIGTERM "$label"
started_again() { local now; now=$(service_now) && [ "$now" != "$before" ]; }
until_true 60 "services that end while the app is open start again" started_again
rm -rf "$installed"
until_true 60 "deleting the app ends its services" no_services
until_true 10 "and the LaunchAgent" agent_ended
[ -f "$a/Docs/installed.txt" ] || { echo "FAILED: the folder's files went with the app" >&2; exit 1; }
echo "  ok: the files stay"

step "a first start, as the person sees it"
pkill -f "^$installed/Contents/MacOS/Hearth Desktop" || true
rm -rf "$state"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mnt" "$dmg"
ditto "$mnt/Hearth Desktop.app" "$installed"
hdiutil detach -quiet "$mnt"
open "$installed"
sleep 8
screencapture -x "$out/shots/first-start.png"
front=$(lsappinfo info -only name "$(lsappinfo front)")
echo "  in front: $front"
