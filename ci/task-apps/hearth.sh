#!/bin/bash
# ci/task-apps/hearth.sh DIR - a throwaway Hearth for ci/task-apps/check.py:
# the published image with its own compose file (the quick start's), behind
# Caddy at https://10.0.2.2.sslip.io:8443, the address an Android emulator reaches
# this machine at (added to the loopback, so this side uses it too), by a
# name that resolves to it: passkeys want a domain, so Hearth does. The
# tasks apps refuse plain HTTP, so the certificate comes from an authority
# made for this run (DIR/ca.pem), which check.py puts on the emulator.
set -euo pipefail
dir=$1; mkdir -p "$dir" && cd "$dir"
base=https://raw.githubusercontent.com/ifedan-ed/hearth-server/main/deploy
sudo ip addr add 10.0.2.2/32 dev lo 2>/dev/null || true

mkdir -p postgres secrets data/files data/sync-lineage tls
curl -fsSL --retry 5 "$base/compose/docker-compose.yml" -o docker-compose.yml
curl -fsSL --retry 5 "$base/postgres/postgresql.conf" -o postgres/postgresql.conf
touch livekit.yaml
openssl rand -hex 32 > secrets/master.key
chmod 755 postgres; chmod 644 postgres/postgresql.conf secrets/master.key
printf 'POSTGRES_PASSWORD=%s\nVALKEY_PASSWORD=%s\nHEARTH_TAG=%s\n' "$(openssl rand -hex 24)" "$(openssl rand -hex 32)" "${HEARTH_TAG:-latest}" > .env
sudo chown -R 65532:65532 data/files data/sync-lineage secrets/master.key
sudo chmod 700 data/sync-lineage

openssl req -x509 -newkey rsa:2048 -nodes -days 3 -subj /CN=task-apps-check -keyout ca.key -out ca.pem 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj /CN=10.0.2.2.sslip.io -keyout tls/key.pem -out leaf.csr 2>/dev/null
openssl x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 2 -out tls/leaf.pem \
  -extfile <(printf 'subjectAltName=DNS:10.0.2.2.sslip.io\nextendedKeyUsage=serverAuth\n') 2>/dev/null
chmod 644 tls/*
cat > tls/Caddyfile <<'C'
{
	default_sni 10.0.2.2.sslip.io
	auto_https off
}
https://10.0.2.2.sslip.io:8443 {
	tls /tls/leaf.pem /tls/key.pem
	reverse_proxy hearth:8080
}
C
sed -i 's|PUBLIC_URL: .*|PUBLIC_URL: https://10.0.2.2.sslip.io:8443|; s|TRUSTED_PROXIES: .*|TRUSTED_PROXIES: 172.31.184.0/24|' docker-compose.yml
cat > docker-compose.override.yml <<'C'
services:
  tls:
    image: caddy:2-alpine
    command: ["caddy", "run", "--config", "/tls/Caddyfile"]
    volumes: ["./tls:/tls:ro"]
    ports: ["8443:8443"]
    depends_on: [hearth]
C
docker compose up -d --wait --wait-timeout 300 || { docker compose ps; docker compose logs --tail 60; exit 1; }
curl -fsS --cacert ca.pem --retry 60 --retry-all-errors --retry-delay 2 https://10.0.2.2.sslip.io:8443/readyz; echo
printf 'task-apps-check-9' | docker compose exec -T hearth /hearth user create --username ada --email ada@example.org
