# Tauri Build, GitHub Push & iOS Sideload Guide

## Why Tauri for this

- **Desktop (Windows/macOS/Linux):** Tauri v2 uses a **native Rust shell** with the OS webview (WebView2 on Windows — no Electron/Chromium bundled).
- **iOS:** Tauri v2 supports iOS natively (`tauri ios ...`), using **WKWebView** (Apple requires WebKit on iOS anyway).
- The frontend is the **real March 2017 Discord web bundle** (`20170330` snapshot from `Troplo/DiscordCX`), packaged locally into `ui-dist/` by `scripts/build-ui.mjs`. Our Go services implement REST v6, Gateway v6, and Voice.

## How the UI connects to Go services

`scripts/build-ui.mjs` produces `ui-dist/` containing:
- `index.html` + `bootstrap.js`
- `assets/` — only the bundles, chunks, icons, avatars, and fonts the client loads (~10–30 MB)

`bootstrap.js` sets:
- `window.__DS2017_API_BASE__` → `<server>/api` (rewritten into the JS bundles so scheme `tauri://` works)
- `localStorage.gatewayURL` → `ws(s)://<same-host>:8081` (so LAN servers work automatically)
- `localStorage.token` → stored token or `"fixture-token"`

Server URL resolution order:
1. `?server=http://...` URL parameter (also `?config=1` forces the connection screen)
2. `localStorage.ds2017_server`
3. Desktop default `http://127.0.0.1:8080`; on iOS (or if the server doesn't respond within ~4s) it shows a **"Connect to Server"** screen.

## Run locally (Windows desktop Tauri)

Prereqs: Node, Rust MSVC toolchain, Go 1.27+ (all installed on the dev laptop), WebView2 (installed).

```powershell
# 1. Start Go backend (serves REST :8080, Gateway :8081, Voice :8082 / UDP :8083)
cd services
go build -o bin/discord2017-server.exe ./cmd/server
.\bin\discord2017-server.exe -gateway-url ws://127.0.0.1:8081
# open a second terminal for Tauri:

cd <repo root>
npm ci
node scripts/build-ui.mjs      # builds ui-dist/ (auto-fetches DiscordCX 20170330 if missing)
npm run tauri dev              # hot dev window
# or release .exe (+ installer bundles in src-tauri/target/release/bundle):
npm run tauri build
```

## Pushing to GitHub

GitHub CLI (`gh`) is installed. `scripts/push-github.ps1` handles commit + repo creation + push + triggering the iOS workflow:

```powershell
# Sign in to GitHub (opens browser):
gh auth login -h github.com -p https -w

# Push as a PRIVATE repo (recommended — runs workflows just the same):
.\scripts\push-github.ps1 -RepoName discord-2017-rebuilt -Visibility private
```

Private repos can use GitHub Actions free minutes (`macos-latest` costs 10x minutes per minute — free plan includes 2,000 Linux-equivalent minutes/month; an iOS build takes ~20–35 min → roughly 6–12 runs/month on the free tier). Public repos have unlimited standard runner minutes.

### Copyright note (what gets pushed)

- **Not committed:** Discord's original JS/CSS/SVG/PNG/WOFF bundles, native `.node` binaries, asars, fonts (`artifacts/`, `ui-dist/`, `data/`, `.cache/` are git-ignored).
- CI **downloads** `20170330` from public `github.com/Troplo/DiscordCX` at build time (`scripts/build-ui.mjs` sparse-clones it) and packages it into the IPA locally on the runner. This keeps your repository free of proprietary Discord assets/fonts.

## Building the iOS IPA via GitHub Actions

Workflow: `.github/workflows/ios-unsigned-ipa.yml` — runs on `macos-latest` (Apple Silicon + Xcode). It:
1. Installs Rust (`aarch64-apple-ios`) and npm deps.
2. Builds `ui-dist` (`scripts/build-ui.mjs` sparse-clones DiscordCX on the runner).
3. Runs `npx tauri ios init --ci --skip-targets-install`.
4. Generates iOS icons (`npx tauri icon`).
5. Adds ATS keys (`NSAllowsArbitraryLoads`, `NSAllowsLocalNetworking`) so plain HTTP LAN IPs work on iOS.
6. Builds an **unsigned** `Release-iphoneos/*.app` with `xcodebuild` (`CODE_SIGNING_ALLOWED=NO`) and packages it as `Discord2017-unsigned.ipa` (`Payload/*.app` zip).
7. Uploads artifact **`Discord2017-iOS-unsigned-ipa`**.

Trigger & download from CLI (once `gh auth login` is done):
```powershell
gh workflow run ios-unsigned-ipa.yml
gh run list --workflow=ios-unsigned-ipa.yml
gh run watch            # pick the iOS run and watch until complete
gh run download --name Discord2017-iOS-unsigned-ipa
```

## Sideloading the IPA onto an iPhone

The IPA is **unsigned by design** — your sideloading tool signs it with your own Apple ID.

### Option A — Sideloadly (easiest first time, USB)
1. Download **Sideloadly** on your PC, install iTunes (non-Microsoft-Store version recommended for drivers).
2. Connect iPhone via USB, trust the computer.
3. Drag `Discord2017-unsigned.ipa` into Sideloadly, enter your **Apple ID**, click **Start**.
4. On iPhone: **Settings → General → VPN & Device Management** → trust your Apple ID profile.
5. Free Apple ID apps expire after **7 days** (re-sideload to refresh); max 3 sideloaded apps.

### Option B — AltStore / SideStore (Wi-Fi refresh after initial USB)
1. Install **AltServer** on Windows, install **AltStore** on iPhone via AltServer (uses iTunes Wi-Fi sync).
2. In AltStore → **My Apps → +** → choose `Discord2017-unsigned.ipa` → sign in Apple ID.

## Connecting the iOS app to your Go server

Because iOS `localhost` is the phone itself, run the Go backend on your PC and connect over Wi-Fi:

1. On your PC, start the server (it binds all interfaces by default):
   ```powershell
   .\services\bin\discord2017-server.exe -data data/messages.json
   ```
2. Allow Windows Firewall inbound for TCP `8080,8081,8082,8083` on Private networks (accept the prompt, or run as admin once):
   ```powershell
   New-NetFirewallRule -DisplayName "Discord2017 Go Backend" -Direction Inbound -Protocol TCP -LocalPort 8080,8081,8082,8083 -Action Allow -Profile Private
   ```
3. Find your PC's LAN IPv4 (`ipconfig` → e.g. `192.168.1.50`).
4. On iPhone (same Wi-Fi), open the sideloaded app → **Connect to Server** screen → enter `http://192.168.1.50:8080` → **Connect**.
   - Gateway WS is derived automatically as `ws://192.168.1.50:8081`.
   - Accounts use real registration and login (see **Production accounts & VPS backend** below). `fixture-token` is disabled unless `-dev-auth` is passed.
5. To switch servers later, open with `?config=1` (or clear app data).

## Windows Tauri workflow

`.github/workflows/windows-tauri.yml` builds a Windows installer on `windows-latest` with `tauri-apps/tauri-action@v0` and uploads `.msi`/`.exe` bundles as an artifact. Also manual-triggerable from Actions → **Build Windows Tauri Desktop**.

## Production accounts & VPS backend

The backend runs **real multi-user authentication** (no shared `retro` account):

- `POST /api/v6/auth/register` `{email, username, password}` creates an account, hashes the password with **bcrypt**, assigns a unique `username#0000` discriminator, and returns `{token}`. New accounts automatically join the community server `Discord 2017` so they land in `#general` with everyone.
- `POST /api/v6/auth/login` `{email, password}` verifies bcrypt and returns `{token}` (login UI uses email; API also accepts `username#1234`).
- `POST /api/v6/auth/logout` revokes the calling token.
- Users, bcrypt hashes, tokens (sessions survive server restarts), guilds, DMs, and messages persist in `messages.json`. Password hashes are never serialized into API responses.
- Per-user isolation on both REST and Gateway: DMs are only visible to their two participants; guild channels/messages/guilds only to members. Events fan out per user, never broadcast DM/private-guild traffic to others.
- Rate limiting on `/auth/login` and `/auth/register` per IP. Unauthenticated users are sent to the authentic March 2017 `/login` screen (with link to `/register`).

### Live VPS deployment (`15.204.100.118`)

Running as non-root user systemd service `team` (`discord2017.service`, `Linger=yes`, `enabled` + `Restart=always`):

| Service | Public address |
| --- | --- |
| REST API v6 | `http://15.204.100.118:18090/api/v6` |
| Gateway WS v6 | `ws://15.204.100.118:18091` (also advertised by `GET /api/v6/gateway`) |
| Voice WS v4 | `ws://15.204.100.118:18092` (`15.204.100.118:18092`) |
| Voice UDP relay | `15.204.100.118:18093` |
| Unified loopback listener | `127.0.0.1:18089` (`/api/...`, `/gw`, `/voice` on one port for an HTTPS reverse proxy/tunnel) |

- The **iOS IPA** built by `codemagic.yaml` bakes `https://chat.fluxless.net` as its default server (encrypted HTTPS + WSS through Cloudflare Tunnel), so on first launch the iPhone connects straight to the prod backend and opens the 2017 **Login** screen — tap **Register** to create an account, **Login** to sign in. Direct LAN/IP access via `http://15.204.100.118:18090` still works as a manual server override.
- Useful VPS management commands (SSH as `team`):
  - `systemctl --user status discord2017`
  - `systemctl --user restart discord2017`
  - `journalctl --user -u discord2017 -f`
- Update/redeploy from Windows after code changes:
  ```powershell
  python deploy/update_vps.py --host 15.204.100.118 --user team
  ```
- **HTTPS via dedicated Cloudflare named tunnel (active):**
  - Hostname: `https://chat.fluxless.net` (Gateway WS `wss://chat.fluxless.net/gw`, Voice WSS `wss://chat.fluxless.net/?v=4`).
  - Separate named tunnel `ds2017-chat` (`86ebf471-124f-4c3d-8d72-3ca7762b88cc`), user systemd unit `discord2017-tunnel.service`, config `~/discord2017/tunnel.yml` -> `http://127.0.0.1:18089`. Completely independent of `flux-api-tunnel` and `fluxless-tunnel`.
  - `GET /api/v6/gateway` is `auto`-aware: HTTPS clients get `wss://chat.fluxless.net/gw`, direct HTTP IP clients get `ws://15.204.100.118:18091`.
  - **Note for custom API scripts:** `fluxless.net` has Cloudflare Bot Fight Mode enabled — `Python-urllib` gets HTTP 403 (`error code: 1010`). Browsers, WKWebView, Tauri WebViews, curl, and Rust `ureq` all pass normally; for custom Python scripts set a normal browser `User-Agent`.

## Web version (`https://discord.fluxless.net`)

The full March 2017 web UI is hosted live over HTTPS at **https://discord.fluxless.net** — no download or sideload needed.

- Open `https://discord.fluxless.net` in any desktop or mobile browser -> lands on the 2017 **Login** page (or **Register**). Deep links like `/login`, `/register`, `/channels/<guild>/<channel>` work on direct load and refresh (SPA fallback).
- Shares the **same backend and accounts** as the iOS IPA and desktop Tauri clients: an account created on the web can log in on iOS and vice versa, and chats/DMs sync live between them.
- Frontend talks to `https://chat.fluxless.net` (REST over HTTPS, Gateway over `wss://chat.fluxless.net/gw`, Voice over WSS) so no mixed-content or iOS ATS issues occur.

### VPS components for the web host
| Unit (`systemctl --user ...` for user `team`) | Purpose |
| --- | --- |
| `discord2017-web.service` | Go static SPA server (`services/cmd/webserver`) serving `~/discord2017/ui-dist` on `127.0.0.1:18099` |
| `discord2017-web-tunnel.service` | Separate named Cloudflare Tunnel `ds2017-web` (`5fe9568a-d964-48cc-9270-eb57a319b032`), config `~/discord2017/tunnel-web.yml`, CNAME `discord.fluxless.net` -> tunnel -> `http://127.0.0.1:18099` |

Update the live web bundle from Windows after frontend changes:
```powershell
python deploy/update_web.py --host 15.204.100.118 --user team --api-origin https://chat.fluxless.net
```

