#!/usr/bin/env bash
# ci/windows/hearth.sh SERVER WORK - the throwaway Hearth of the Windows
# end-to-end run (ci/windows/live.ps1), inside WSL as root: a Windows
# runner has no Linux containers, so the server program, its Postgres and
# its Valkey (Redis) run here, where Windows' programs reach them at
# localhost. Two servers, each with its own database, files and temporary
# account (deske2e; the password in WORK/password):
#   http://localhost:8411  reached directly (the installed apps)
#   http://localhost:8412  its address is the relay of the live test
#                          (core/crates/desktop/tests/live.rs), which cuts
#                          the line; the server itself is at 8413
# Writes WORK/ready when both answer, and stays until it is ended: WSL
# keeps the servers only while something of it runs.
set -euo pipefail
[ "$#" -eq 2 ] || { sed -n '2,15p' "$0"; exit 2; }
server=$1 out=$2
work=/root/hearth-run
mkdir -p "$work"
# PostgreSQL 18, as Hearth's own deployment runs (PGDG).
install -d /usr/share/postgresql-common/pgdg
curl -fsS -o /usr/share/postgresql-common/pgdg/apt.postgresql.org.asc https://www.postgresql.org/media/keys/ACCC4CF8.asc
echo "deb [signed-by=/usr/share/postgresql-common/pgdg/apt.postgresql.org.asc] https://apt.postgresql.org/pub/repos/apt noble-pgdg main" > /etc/apt/sources.list.d/pgdg.list
apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq postgresql-18 redis-server >/dev/null
pg_ctlcluster 18 main start
pass=$(head -c 18 /dev/urandom | base64 | tr -d '/+=')
su postgres -c "psql -q -c \"ALTER USER postgres PASSWORD '$pass'\""
redis-server --daemonize yes --port 6379 --save '' --appendonly no >/dev/null
install -m 755 "$server" "$work/hearth"
head -c 18 /dev/urandom | base64 | tr -d '/+=' > "$work/password"

# start NAME PUBLIC_PORT LISTEN_PORT VALKEY_DB
start() {
  local dir=$work/$1
  mkdir -p "$dir"
  su postgres -c "psql -q -c 'CREATE DATABASE $1'"
  head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$dir/master.key"
  export PUBLIC_URL="http://localhost:$2" LISTEN="127.0.0.1:$3"
  export DATABASE_URL="postgres://postgres:$pass@127.0.0.1:5432/$1?sslmode=disable"
  export VALKEY_URL="redis://127.0.0.1:6379/$4"
  export MASTER_KEY_FILE="$dir/master.key" STORAGE=local STORAGE_DIR="$dir/files"
  export SYNC_LINEAGE_DIR="$dir/lineage" LOG_LEVEL=warn
  "$work/hearth" serve > "$out/server-$1.log" 2>&1 &
  local pid=$!
  until curl -fsS "http://127.0.0.1:$3/healthz" >/dev/null 2>&1; do
    kill -0 "$pid" 2>/dev/null || { cat "$out/server-$1.log"; exit 1; }
    sleep 0.5
  done
  "$work/hearth" new-account-folders set --none >/dev/null
  "$work/hearth" user create --username deske2e --display-name "Desktop end to end" < "$work/password" >/dev/null
}
start direct 8411 8411 0
start relayed 8412 8413 1
cp "$work/password" "$out/password"
touch "$out/ready"
wait
