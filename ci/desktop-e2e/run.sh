#!/usr/bin/env bash
# ci/desktop-e2e/run.sh HEARTH_SERVER POSTGRES_CONF SYNC_PROGRAM TEST_PROGRAM WORK OUT
#
# The desktop apps' end-to-end run (core/crates/desktop/tests/live.rs)
# against a throwaway Hearth: the server program given (built from
# Hearth's main), on its own Postgres and Valkey containers, with one
# temporary account; the real sync service (hearth-sync, built from the
# commit desktop/HEARTH_SYNC_REV pins); the test program (the live test
# of hearth-core-desktop, built with --no-run). Everything it made is
# removed when the test ends: the two containers by their exact names,
# the server, the services the test started, and the run's folders.
#
# The server's PUBLIC_URL is the address the test's relay listens on, and
# the server itself listens on another port behind it: a browser grant's
# page is then at the address the devices signed in to, and cutting the
# relay takes the line away as a lost network does. Runs on a test
# machine with Docker (the test machine), never on the live server.
#
# Its shape follows hearth-sync's tools/e2e/with-hearth.sh, which puts the
# server where the devices reach it directly and so cannot cut their line
# under a browser grant.
set -euo pipefail
[ "$#" -eq 6 ] || { sed -n '2,21p' "$0"; exit 2; }
server=$1 pgconf=$2 sync=$3 test=$4
mkdir -p "$5" "$6"
work=$(cd "$5" && pwd)/run.$$ out=$(cd "$6" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$work/devices"
pg=hd-e2e-pg-$$ kv=hd-e2e-kv-$$
pid=
cleanup() {
  pid=$(cat "$work/server.pid" 2>/dev/null || echo "$pid")
  # The moved server is not this shell's child: nothing to wait for then.
  [ -z "$pid" ] || { kill "$pid" && wait "$pid"; } 2>/dev/null || true
  # The services the test started (each signed-in account's hearth-sync),
  # by their exact command line under this run's folder.
  pkill -u "$(id -u)" -f "^$sync --home $work/" 2>/dev/null || true
  docker rm -f "$pg" "$kv" >/dev/null 2>&1 || true
  cp "$work/server.log" "$out/server.log" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
free_port() { python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }

pass=$(head -c 18 /dev/urandom | base64 | tr -d '/+=')
docker run -d --name "$pg" -e POSTGRES_PASSWORD="$pass" -e POSTGRES_DB=hearth -p 127.0.0.1::5432 \
  --tmpfs /var/lib/postgresql --shm-size 256m -v "$pgconf:/etc/postgresql/postgresql.conf:ro" \
  postgres:18.6-alpine postgres -c config_file=/etc/postgresql/postgresql.conf -c shared_buffers=128MB >/dev/null
docker run -d --name "$kv" -p 127.0.0.1::6379 valkey/valkey:9.1.2-alpine >/dev/null
pgport=$(docker port "$pg" 5432/tcp | head -1 | sed 's/.*://')
kvport=$(docker port "$kv" 6379/tcp | head -1 | sed 's/.*://')
until docker exec "$pg" pg_isready -q -U postgres -d hearth 2>/dev/null; do sleep 0.5; done
# The image restarts Postgres once while it sets itself up.
sleep 2
until docker exec "$pg" pg_isready -q -U postgres -d hearth 2>/dev/null; do sleep 0.5; done

public=$(free_port) backend=$(free_port)
head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$work/master.key"
export PUBLIC_URL="http://localhost:$public" LISTEN="127.0.0.1:$backend"
export DATABASE_URL="postgres://postgres:$pass@127.0.0.1:$pgport/hearth?sslmode=disable"
export VALKEY_URL="redis://127.0.0.1:$kvport/0"
export MASTER_KEY_FILE="$work/master.key" STORAGE=local STORAGE_DIR="$work/files"
export SYNC_LINEAGE_DIR="$work/lineage" LOG_LEVEL=warn
"$server" serve > "$work/server.log" 2>&1 &
pid=$!
echo "$pid" > "$work/server.pid"
until curl -fsS "http://127.0.0.1:$backend/healthz" >/dev/null 2>&1; do
  kill -0 "$pid" 2>/dev/null || { cat "$work/server.log" >&2; exit 1; }
  sleep 0.2
done
# Hearth's starter folders for new accounts: none, so what the devices
# hold is the test's alone.
"$server" new-account-folders set --none >/dev/null
head -c 18 /dev/urandom | base64 | tr -d '/+=' > "$work/password"
"$server" user create --username deske2e --display-name "Desktop end to end" < "$work/password" >/dev/null

export HEARTH_DESKTOP_E2E_URL="http://localhost:$public" HEARTH_DESKTOP_E2E_BACKEND="127.0.0.1:$backend"
export HEARTH_DESKTOP_E2E_USER=deske2e HEARTH_DESKTOP_E2E_PASSWORD_FILE="$work/password"
export HEARTH_DESKTOP_E2E_WEB="$here/web.py" HEARTH_DESKTOP_E2E_PYTHON=python3 HEARTH_SYNC_PROGRAM="$sync"
export HEARTH_DESKTOP_E2E_WORK="$work/devices" HEARTH_DESKTOP_E2E_OUT="$out"
# The test's last part: the same Hearth at another address, which it prints.
moved=$(free_port)
cat > "$work/move.sh" <<EOF
#!/usr/bin/env bash
set -euo pipefail
kill "\$(cat '$work/server.pid')"
while curl -fsS "http://127.0.0.1:$backend/healthz" >/dev/null 2>&1; do sleep 0.2; done
PUBLIC_URL="http://localhost:$moved" LISTEN="127.0.0.1:$moved" "$server" serve >> "$work/server.log" 2>&1 &
echo "\$!" > "$work/server.pid"
for i in \$(seq 300); do
  curl -fsS "http://127.0.0.1:$moved/healthz" >/dev/null 2>&1 && { echo "http://localhost:$moved"; exit 0; }
  sleep 0.2
done
exit 1
EOF
chmod +x "$work/move.sh"
export HEARTH_DESKTOP_E2E_MOVE="$work/move.sh"
# HEARTH_DESKTOP_E2E_SHOTS (ci/desktop-e2e/shots.sh, or empty) is the
# caller's: the Linux app's screens on the real service need its image.
export HEARTH_DESKTOP_E2E_SHOTS=${HEARTH_DESKTOP_E2E_SHOTS?set it to ci/desktop-e2e/shots.sh or to nothing}
status=0
"$test" --ignored --nocapture --test-threads 1 || status=$?
# Each device's service log, for a failed run's story.
for log in "$work"/devices/*/hearth-desktop/accounts/*/service.log; do
  [ -f "$log" ] && cp "$log" "$out/$(basename "$(dirname "$(dirname "$(dirname "$(dirname "$log")")")")")-service.log"
done
if [ "$status" != 0 ]; then
  echo "--- the server's log (last lines) ---" >&2
  tail -40 "$work/server.log" >&2
fi
exit "$status"
