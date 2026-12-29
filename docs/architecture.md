# Architecture & Roadmap

## Goal

A native **Rust** desktop client (no Electron, no WebView/Chromium) that looks and behaves like
the November 2017 Discord client, backed by **Go** services reimplementing the 2017 protocol.

## Components

### 1. Go backend — `services/` (module `discord2017/services`)

Single binary `discord2017-server` runs two listeners sharing one in-memory `store.Store`:

- **REST API v6** `:8080/api/v6`
  - `POST /auth/login` (any credentials → token for fixture user `retro#0001`), `POST /auth/logout`
  - `GET /users/@me`, `/users/@me/guilds`, `/users/@me/settings`, `/users/@me/channels`,
    `/users/@me/relationships`, `/users/@me/mentions`, `/users/@me/guilds/{id}/settings`
  - `GET /guilds/{id}`, `/guilds/{id}/channels`, `/guilds/{id}/members`, `/guilds/{id}/members/{uid}`,
    `/guilds/{id}/roles`
  - `GET/POST /channels/{id}/messages`, `PATCH/DELETE /channels/{id}/messages/{id}`,
    `POST /channels/{id}/typing`, `PUT .../reactions/{emoji}/@me`, `GET /channels/{id}/pins`
  - `GET /gateway` (advertises `ws://localhost:8081`), `GET /voice/regions`, `GET /voice/ice`,
    `GET /experiments`
  - CORS enabled for local oracle testing.
- **Gateway v6** `:8081/?v=6&encoding=json|etf&compress=zlib-stream`
  - HELLO (heartbeat_interval 41250), IDENTIFY → READY + GUILD_CREATE×N, HEARTBEAT→ACK,
    RESUME (history replay) / INVALID_SESSION, PRESENCE_UPDATE, VOICE_STATE_UPDATE +
    VOICE_SERVER_UPDATE, REQUEST_GUILD_MEMBERS → GUILD_MEMBERS_CHUNK, dispatch hub from store
    events (MESSAGE_CREATE/UPDATE/DELETE, TYPING_START, MESSAGE_REACTION_ADD).
  - ETF via `internal/protocol` (erlpack-compatible: version 131, MAP_EXT with atom keys,
    binaries for strings, small/int/big ints, NEW_FLOAT, lists, atoms; 32-bit safe).
  - `compress=zlib-stream`: shared `zlib.Writer` with `Flush()` per frame.
- **Voice** (planned `internal/voice`, `:8082`): voice gateway + UDP/RTP with Opus and
  `xsalsa20_poly1305` / `xsalsa20_poly1305_suffix` header encryption. Protocol notes from
  `discord_voice.node` + recovered bundle; handshake version still to be confirmed.

Fixtures: 4 users (`retro` me, `mika`, `jules`, `botty`), 2 guilds (`Discord 2017` with
#general/#memes/#Voice/#dev; `Retro Lounge` with #lobby/Lounge Voice), DM with mika, 8 seeded
messages. Snowflake IDs use the 2015-01-01 Discord epoch.

### 2. Rust core/client — `crates/`

- **`ds-core`** (sync, no runtime): `ids::Snowflake`, `permissions::Permissions` (2017 bit layout +
  enum constants), `model::{User,Guild,Channel,Member,Role,Message,...}`, `rest` endpoint map
  (mirrors the 2017 bundle `t.Endpoints`), `gateway` (opcodes, close codes, IDENTIFY/RESUME/
  HEARTBEAT builders, `gateway_url`), `etf` (serde_json::Value ↔ ETF), `zlib_stream`
  (`ZlibStreamDecoder`, ZLIB_SUFFIX `00 00 ff ff`).
- **`ds-client`**: `RestClient` (blocking `ureq`), `GatewayClient` (async
  `tokio-tungstenite`, json/etf + zlib-stream), `GatewaySession` (managed: HELLO 20 s timeout,
  heartbeat jitter + ACK tracking, RECONNECT/INVALID_SESSION/reconnect+resume, 180 s resume window).
- **`ds-cli`** (`ds2017`): end-to-end demo binary.
- **`ds-ui` / `ds-app`** (next, GPUI 0.3): native GPU-rendered client.

### 3. UI strategy (1:1)

- Source of truth: extracted 2017 CSS (7,047 rules / 3,074 classes / 1,504 CSS-module hashes) →
  `docs/ui-spec/tokens.json`; palette anchors: `#202225` rail/sidebar, `#2f3136` sidebar,
  `#36393f` chat, `#4f545c` inputs/buttons, `#7289da` blurple, `#43b581` green, `#f04747` red,
  `#b9bbbe` muted text, `#dcddde` body text, `#f6f6f7` headings; font stack Whitney fallback.
- Renderer: **GPUI** (same choice Discord made for its 2026 Rust rewrite).
- Layout tokens from 2017 client: guild rail 72 px, channel sidebar 240 px, member list 240 px,
  header 48 px, message composer ~44–80 px; window min 940×500, default 1280×720.
- Fidelity loop: run original 2017 web bundle in headless Chromium against this Go backend (the
  oracle) → golden screenshots per state → pixel-diff against Rust client.
- Fonts: Whitney is proprietary — local-only for comparisons; ship an open metric-compatible
  fallback.

## Roadmap

1. **Now**: finish GPUI hello window probe; scaffold `ds-ui` theme from tokens + static 2017
   shell (guild rail, channel list, chat viewport, composer, member list) with fixture data.
2. Wire `ds-app` to `ds-client` (login → GatewaySession → store → render), keyboard/mouse,
   message send via REST.
3. Oracle harness: serve recovered 2017 web app locally against Go API/Gateway, capture
   screenshots in headless Edge, diff vs Rust UI; port screens in order: login, chat, member
   list, popouts/modals, settings, voice UI.
4. Recover remaining lazy chunks (slow Wayback retry) to fill protocol gaps: full event set,
   voice gateway handshake, READY field shapes, i18n strings.
5. Go voice service: voice WS + UDP/IP discovery + RTP + xsalsa20_poly1305; Rust side audio via
   `cpal` + `opus`.
6. Native module RE with Capstone as needed (`discord_voice.node` details, overlay), docs in
   `docs/re/`.

## Conventions

- Go: stdlib + `gorilla/websocket`; packages under `services/internal/*`; table-driven tests.
- Rust: edition 2021 workspace; `serde`/`serde_json`; errors via `ClientError`/`EtfError`.
- Protocol changes always land in `docs/protocol.md` with `[obs]` (observed) or `[std]` tags.
