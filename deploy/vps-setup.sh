#!/usr/bin/env bash
# Discord 2017 Go backend VPS installer (Ubuntu/Debian).
# Usage:
#   1. Upload discord2017-server-linux-amd64 and this script to your VPS (e.g. /tmp or /root)
#   2. Run as root:
#        sudo bash vps-setup.sh <DOMAIN-or-IP>
#      Examples:
#        sudo bash vps-setup.sh api.myvps.example.com     # TLS via Caddy on https://api.myvps.example.com
#        sudo bash vps-setup.sh 203.0.113.10              # plain HTTP on port 8080 (no domain needed)
set -euo pipefail

HOST="${1:-}"
if [ -z "$HOST" ]; then
  echo "Usage: sudo bash $0 <domain-or-IP>" >&2
  exit 1
fi

# Find uploaded binary next to script or /tmp or current dir
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC=""
for p in "$SCRIPT_DIR/discord2017-server-linux-amd64" "/tmp/discord2017-server-linux-amd64" "$PWD/discord2017-server-linux-amd64"; do
  if [ -f "$p" ]; then BIN_SRC="$p"; break; fi
done
if [ -z "$BIN_SRC" ]; then
  echo "Could not find discord2017-server-linux-amd64 next to script or in /tmp. Upload it first." >&2
  exit 1
fi

mkdir -p /opt/discord2017 /var/lib/discord2017
cp "$BIN_SRC" /opt/discord2017/server
chmod 0755 /opt/discord2017/server

if [[ "$HOST" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  # Direct IP mode: listen on all interfaces on 8080/8081, advertise public WS URL.
  GW_URL="ws://${HOST}:8081"
  BIND_HTTP="0.0.0.0:8080"
  BIND_GW="0.0.0.0:8081"
  BIND_VOICE="0.0.0.0:8082"
  PUBLIC_URL="http://${HOST}:8080"
else
  # Domain mode: bind loopback and put Caddy in front on 80/443 with automatic TLS.
  GW_URL="wss://${HOST}/gw"
  BIND_HTTP="127.0.0.1:8080"
  BIND_GW="127.0.0.1:8081"
  BIND_VOICE="127.0.0.1:8082"
  PUBLIC_URL="https://${HOST}"
fi

cat > /etc/systemd/system/discord2017.service <<EOF
[Unit]
Description=Discord 2017 Go Emulator Backend
After=network.target

[Service]
Type=simple
WorkingDirectory=/var/lib/discord2017
ExecStart=/opt/discord2017/server -http ${BIND_HTTP} -gateway ${BIND_GW} -voice ${BIND_VOICE} -gateway-url ${GW_URL} -data /var/lib/discord2017/messages.json
Environment=DISCORD2017_VOICE_ENDPOINT=${HOST}:8083
Restart=always
RestartSec=3
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable --now discord2017
systemctl restart discord2017

if [[ ! "$HOST" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Installing Caddy reverse proxy with automatic HTTPS..."
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq debian-keyring debian-archive-keyring apt-transport-https curl >/dev/null
  if ! command -v caddy >/dev/null 2>&1; then
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg 2>/dev/null || true
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' > /etc/apt/sources.list.d/caddy-stable.list
    apt-get update -qq
    apt-get install -y -qq caddy >/dev/null
  fi
  cat > /etc/caddy/Caddyfile <<EOF
${HOST} {
    encode gzip
    @gateway_ws path /gw /gw/*
    handle @gateway_ws {
        reverse_proxy 127.0.0.1:8081
    }
    handle /voice-ws* {
        reverse_proxy 127.0.0.1:8082
    }
    handle {
        reverse_proxy 127.0.0.1:8080
    }
}
EOF
  systemctl enable caddy
  systemctl restart caddy
  if command -v ufw >/dev/null 2>&1; then
    ufw allow 80/tcp >/dev/null 2>&1 || true
    ufw allow 443/tcp >/dev/null 2>&1 || true
  fi
else
  if command -v ufw >/dev/null 2>&1; then
    ufw allow 8080/tcp >/dev/null 2>&1 || true
    ufw allow 8081/tcp >/dev/null 2>&1 || true
    ufw allow 8082/tcp >/dev/null 2>&1 || true
  fi
fi

sleep 2
systemctl is-active discord2017 && echo "OK: discord2017 service running"
curl -sS "http://127.0.0.1:8080/api/v6/gateway" || true
echo ""
echo "Backend ready at: ${PUBLIC_URL}  (gateway: ${GW_URL})"
