# Discord 2017 — RE + Rust client + Go services

Reverse-engineering the November 2017 Discord client and rebuilding it as a native Rust
desktop client talking to a clean-room Go reimplementation of the 2017 backend
(REST **v6**, Gateway **v6**, voice engine protocol).

> **Why:** research / preservation / interoperability against a self-hosted emulator.
> No Discord binaries, fonts (Whitney), or copyrighted assets are committed to this repo
> (`artifacts/` is git-ignored and holds the locally extracted RE material only).

## Repo layout

```
crates/
  ds-core/     pure Rust: 2017 protocol types, permissions, snowflakes, REST endpoint map,
               Gateway v6 payloads/opcodes, ETF (erlpack) codec, zlib-stream decoder
  ds-client/   Rust client: blocking REST v6 client, async Gateway client, managed
               GatewaySession (HELLO/IDENTIFY/heartbeat/resume/reconnect)
  ds-cli/      `ds2017` smoke CLI: login → gateway → identify → READY/GUILD_CREATE →
               REST send message → receive MESSAGE_CREATE (json / etf / zlib-stream)
services/      Go module `discord2017/services`
  cmd/server/          runs REST API (:8080) + Gateway (:8081)
  internal/store/      in-memory users/tokens/guilds/channels/messages + pub/sub hub
  internal/api/        REST v6 subset (login, users/@me, guilds, channels, messages,
                       reactions, typing, gateway discovery, voice regions/ice)
  internal/gateway/    Gateway v6: HELLO, IDENTIFY, READY, GUILD_CREATE, HEARTBEAT/ACK,
                       RESUME, presence, voice state, REQUEST_GUILD_MEMBERS, dispatch;
                       json / etf, zlib-stream
  internal/protocol/   ETF codec (erlpack-compatible subset)
tools/
  re/          pe_x64.py (PE + Capstone, x86/x64, partial MSVC demangle), unpack_asar.mjs,
               asar_info.mjs, scan_asars.mjs, wayback_chunks.mjs, wayback_retry.mjs
  ui/          extract_css_tokens.py
docs/
  protocol.md          working RE spec (verified against recovered 2017-11-11 bundle)
  architecture.md      system design / roadmap
  ui-spec/tokens.json  extracted CSS tokens (7047 rules, 3074 classes, 1504 hashed)
  re/                  raw extracted snippets (GatewaySocket, READY handler, constants, ...)
artifacts/             (git-ignored) extracted asars, native modules, archived web bundle
```

## Prerequisites

Already installed on the dev laptop: Python 3.12 (`capstone`, `pefile`), Node 24,
Go 1.27, Rust 1.101 (MSVC toolchain).

```powershell
# PATH refresh for this shell (both were installed during setup)
$env:Path = "C:\Program Files\Go\bin;C:\Program Files\Rust stable MSVC 1.101\bin;$env:Path"
```

## Quick start

```powershell
# 1. build + run the Go emulator backend (REST :8080, Gateway :8081)
cd services
go build -o bin\discord2017-server.exe ./cmd/server
.\bin\discord2017-server.exe

# 2. in another shell: run the Rust smoke client (three transport modes)
cd ..
cargo build --workspace
.\target\debug\ds2017.exe --encoding json --quiet
.\target\debug\ds2017.exe --encoding etf  --quiet
.\target\debug\ds2017.exe --encoding json --compress --quiet
```

Expected output (all three modes): login → `HELLO` → `READY v=6` with 2 guilds → `HEARTBEAT_ACK`
→ `GUILD_CREATE` ×2 → REST `POST /channels/{id}/messages` → `MESSAGE_CREATE` echo.

```powershell
# tests
cd services; go test ./...
cd ..; cargo test --workspace
```

## What we recovered (Nov 2017)

- **Desktop builds** (`Downloads\2017\*`, 31 builds Jan–Dec 2017, dev/ptb/stable): `app.asar` is
  Electron **host code only**; every build loads the web app remotely from
  `https://{discordapp.com|ptb.|canary.|development.}discordapp.com/app`.
- **Native modules** (`resources/bootstrap/*.zip`): `discord_voice.node` (9.57 MB, WebRTC + Opus,
  x86), `discord_erlpack.node`, `discord_rpc.node` (uWebSockets), `discord_utils.node`,
  `discord_game_utils.node`, `discord_overlay2.node`.
- **Web app** (Wayback capture of `discordapp.com/login`, 2017-11-11): HTML + full CSS +
  webpack runtime + main chunks + recovered lazy chunks **106** (GatewaySocket, compression,
  encoding), **122**, **123**, **109**, **112**, **121** — see `docs/protocol.md`.

## Status

| Area | State |
|---|---|
| Desktop asars + native modules scanned | done |
| 2017 web bundle recovered | partial: runtime + 117/118 + 6 lazy chunks (slow Wayback retry running) |
| Protocol spec | verified gateway v6 lifecycle, IDENTIFY/READY shapes, opcodes 0–13, ETF, zlib-stream, voice enc modes, REST v6 endpoint map, permissions |
| Go backend (REST v6 + Gateway v6) | working, Go tests incl. ETF + zlib-stream integration |
| Rust ds-core | working, unit tests (ids, permissions, model, rest map, gateway, etf, zlib-stream) |
| Rust ds-client + ds2017 CLI | working end-to-end against Go server in json/etf/zlib-stream; managed GatewaySession (heartbeat/resume/reconnect) |
| Rust UI (GPUI 0.3) | **frontend pass v4**: GPUI native window with login screen + session persistence + logout; TextField with cursor/clipboard/Shift+Enter; guild switching & **create server**, guild dropdown (invite copy-link, create channel, rename); text & voice channels + create channel; Home/DM list + profile modal -> "Message @user" opens DM; grouped scrollback history, Edit/Delete/Pin-Unpin, quick reactions (fire/heart/thumbs/laugh/party) with live chips, `NEW MESSAGES` divider, pins panel; **emoji picker** popover; **channel search** + results view; **presence** selector (online/idle/dnd/invisible) + READY/PRESENCE_UPDATE sync; **typing indicator**; **voice lobby UI** (join voice channels, connected users, mute/deafen/leave); **settings modal** (compact mode, 24h timestamps, status, logout). REST UTF-8 charset fixed (`from_reader` + `; charset=utf-8`). Not yet pixel-perfect vs oracle, and no audio media transport yet |
| Oracle harness (`tools/oracle/`) | **WORKING ORACLE** 🎉 `prepare.mjs` → `artifacts/web-oracle` (API host → localhost:8080, SRI stripped), `server.mjs` (:8090), `capture.mjs` (headless Chrome + playwright-core). Original 2017 app (build 7157, hash 46745eaa…) boots on `/channels/@me` with `--token fixture-token --gateway ws://localhost:8081` (localStorage seeded; skips the missing login chunk 120), connects its real `GatewaySocket` to our Go gateway (`zlib-stream`, type 7 IDENTIFY compress=true → READY → GUILD_CREATE), and **renders our Go fixture guild/channels/messages/members** in the authentic 2017 UI. Golden: `artifacts/oracle/oracle-channels-me.png` (1280×720); run log `artifacts/oracle/oracle-run.log`. Still 404: several lazy chunks (85,86,37,71,51,27,…) + static svg/png/woff assets → some icons/default avatars/fonts missing and a late `forEach` pageerror |
| Voice media server (UDP/RTP/Opus/xsalsa20) | pending (protocol notes gathered) |
| 1:1 UI + pixel-diff vs original bundle | oracle golden captured; Rust UI (`artifacts/oracle/rust-shell-current.png`) still a coarse first pass vs golden — next: port real details (PTT banner, rail labels, channel member icon, member role groups, message block styling, search box, fonts/icons) and build diff metric |
| Remaining lazy webpack chunks | 2017-11-11 build: on disk = runtime, 117, 118, 106, 109, 112, 121, 122, 123. Exact-CDX scan found **17 more archived**: 27, 29, 35, 37, 39, 44, 51, 57, 66, 71, 72, 78, 79, 85, 86, 91, 119 (`wayback/chunk_cdx.json`) — downloads currently blocked by Wayback **HTTP 429**; retry later with `tools/re/wayback_download.mjs`. Chunks 120–127 (and most others) are not archived; chunk 120 blocks the oracle's `/login` route |

### Oracle quick start (when chunks allow)

```powershell
node tools/oracle/prepare.mjs
node tools/oracle/server.mjs            # :8090 serves the 2017 web bundle, API -> localhost:8080
node tools/oracle/capture.mjs --route /login --out artifacts/oracle/login-1280x720.png --verbose
```

See [`docs/architecture.md`](docs/architecture.md) for the roadmap.


## Discord 2017 Desktop (real 2017 UI in a Rust native shell)

`crates/ds-desktop` (`discord2017-desktop.exe`) is a native Rust desktop shell (`tao` window +
`wry` / OS WebView2, no Electron) running the **genuine March 2017 Discord web UI** from
DiscordCX (`20170330` snapshot) against our Go REST v6 / Gateway v6 / Voice services.
It is 1:1 because it *is* the original 2017 client bundle, backed by our Go emulator.

```powershell
# Build and launch (auto-starts Go backend on :8080/:8081/:8082 and the bundle viewer on :24100 if not running)
cargo build -p ds-desktop
.\target\debug\discord2017-desktop.exe
# Options: --devtools  (enable WebView2 devtools)   --url <url>  (override URL)   --no-spawn (assume servers running)
```

In the window: press `Esc` to close the "What's New (Mar 30, 2017)" modal, click a guild
icon (`D2` / `H` / `RL`) then `# general`. `Ctrl+K` Quick Switcher, channel search, reactions,
pins, notifications panel and the rest of the original client UI are live against our Go backend.

Serve viewer manually: `node tools/oracle/serve_dcx.mjs` -> `http://localhost:24100` (`?v=YYYYMMDD` switches DiscordCX version).


## Tauri Desktop + iOS Sideload Build (Tauri v2)

The recommended cross-platform frontend is now **Tauri v2** (`src-tauri/`): native Rust shell on desktop,
WKWebView on iOS, hosting the real 2017 UI bundled into `ui-dist/` by `scripts/build-ui.mjs`.

```powershell
node scripts/build-ui.mjs
npm ci
npm run tauri build          # release exe: src-tauri/target/release/discord2017-tauri.exe
```

- Push to GitHub + trigger iOS build: `gh auth login -h github.com -p https -w` then
  `.\scripts\push-github.ps1 -RepoName discord-2017-rebuilt -Visibility private`
- GitHub Actions workflows: `.github/workflows/ios-unsigned-ipa.yml` (unsigned IPA for AltStore/Sideloadly sideloading)
  and `.github/workflows/windows-tauri.yml` (Windows installers).
- Full guide (connecting iOS over LAN, ATS/firewall, sideload steps): [`docs/TAURI_AND_IOS.md`](docs/TAURI_AND_IOS.md).
