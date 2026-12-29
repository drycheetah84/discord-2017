#!/usr/bin/env bash
# Install Discord 2017 Go backend as a NON-ROOT systemd --user service.
# Safe on shared VPS hosts: does NOT require sudo and never touches system Caddy,
# Cloudflare tunnels, ufw, or ports 80/443.
#
# Usage (on the VPS, as user `team` with Linger enabled):
#   1. Upload `discord2017-server-linux-amd64` next to this script.
#   2. bash vps-setup.sh <PUBLIC_IP_OR_HOST>
#
# Listeners created:
#   0.0.0.0:18090  REST API v6 (HTTP)
#   0.0.0.0:18091  Gateway WebSocket v6 (WS)
#   0.0.0.0:18092  Voice WebSocket v4
#   *:18093        Voice UDP relay
#   127.0.0.1:18089 Unified loopback listener (/api, /gw, /voice) for HTTPS reverse proxy
set -euo pipefail

PUBLIC_HOST="${1:-15.204.100.118}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC=""
for p in "$SCRIPT_DIR/discord2017-server-linux-amd64" "$SCRIPT_DIR/../services/bin/discord2017-server-linux-amd64"; do
  if [ -f "$p" ]; then BIN_SRC="$p"; break; fi
done
if [ -z "$BIN_SRC" ]; then
  echo "Could not find discord2017-server-linux-amd64 next to script." >&2
  exit 1
fi

APP_DIR="$HOME/discord2017"
UNIT_DIR="$HOME/.config/systemd/user"
mkdir -p "$APP_DIR/bin" "$APP_DIR/data" "$APP_DIR/backups" "$UNIT_DIR"

if [ -f "$APP_DIR/data/messages.json" ]; then
  cp -f "$APP_DIR/data/messages.json" "$APP_DIR/backups/messages-$(date +%Y%m%d-%H%M%S).json"
fi

cp "$BIN_SRC" "$APP_DIR/bin/discord2017-server.new"
chmod 0755 "$APP_DIR/bin/discord2017-server.new"
mv -f "$APP_DIR/bin/discord2017-server.new" "$APP_DIR/bin/discord2017-server"

cat > "$UNIT_DIR/discord2017.service" <<EOF
[Unit]
Description=Discord 2017 Go Backend (Prod Auth: REST 18090, GW 18091, Voice 18092/18093, Unified 127.0.0.1:18089)

[Service]
Type=simple
WorkingDirectory=%h/discord2017
ExecStart=%h/discord2017/bin/discord2017-server -http 0.0.0.0:18090 -gateway 0.0.0.0:18091 -voice 0.0.0.0:18092 -voice-udp 18093 -unified 127.0.0.1:18089 -gateway-url auto -data %h/discord2017/data/messages.json
Environment=DISCORD2017_VOICE_ENDPOINT=${PUBLIC_HOST}:18092
UMask=0077
NoNewPrivileges=yes
Restart=always
RestartSec=3
TimeoutStopSec=15

[Install]
WantedBy=default.target
EOF
chmod 0644 "$UNIT_DIR/discord2017.service"

systemctl --user daemon-reload
systemctl --user enable discord2017
systemctl --user restart discord2017
sleep 2

echo "Service status: $(systemctl --user is-active discord2017)"
curl -sS "http://127.0.0.1:18090/api/v6/gateway" && echo
echo "Note: auth is strict by default (fixture-token disabled). Pass -dev-auth only for local dev."
