# Discord 2017 Protocol Notes (working RE spec)

Sources:
- Archived web bundle from `web.archive.org` capture of `https://discordapp.com/login` (2017-11-11 03:51:45 UTC)
  → `artifacts/web-20171111/` (`login.html`, runtime, chunks 117/118, full CSS)
- Desktop host asars (`artifacts/asar/*`) and bootstrap native modules (`artifacts/native/dec-0.0.7608-bootstrap/*`)
- Raw constant dump: [`docs/re/constants-20171111.js.txt`](re/constants-20171111.js.txt)

Confidence tags: **[obs]** = observed directly in extracted code/strings, **[std]** = standard Discord API v6 knowledge, to be re-verified against recovered lazy chunks.

---

## 1. Architecture (Nov 2017 desktop)

- Electron host (`app.asar`) loads `https://{discordapp.com|<channel>.discordapp.com}/app?_=<Date.now()>` via `BrowserWindow.loadURL` **[obs]** (`startup.js:74-75`, `index.js:477-500`).
- Web app is served from discordapp.com (HTML + hashed `/assets/*.js` + `/assets/*.css`). Same bundle the browser web client used.
- Native addons are unpacked from `resources/bootstrap/*.zip` into Electron's modules dir: `discord_voice`, `discord_erlpack`, `discord_utils`, `discord_game_utils`, `discord_overlay2`, `discord_rpc`, `discord_toaster` **[obs]**.
- `discord_erlpack.node` is used as the gateway ETF codec when running in Electron (`window.__require` exists → `encoding=etf`) **[obs]** (`login.html` inline fast-connect script).

## 2. REST API

- Base URL: `location.protocol + "//discordapp.com/api" + (versioned ? "/v6" : "")` **[obs]** (`getAPIBaseURL` in bundle).
- Host constant: `discordapp.com/api` **[obs]**.
- CDN: `//cdn.discordapp.com/` (avatars `/avatars/{user}/{avatar}.png?size=`, guild icons `/icons/{guild}/{hash}.jpg?size=`, emojis `/emojis/{id}.png`, splashes `/splashes/...`, game assets `/games/{id}/assets/{hash}.png`) **[obs]**.
- Auth: `POST /auth/login` → token; token persisted client-side; sent as `Authorization: <token>` (no `Bearer` in 2017; we accept both in the emulator) **[std]**.

### Endpoints map (verbatim keys from `t.Endpoints`) **[obs]**

```
USER_RELATIONSHIPS(user=@me)  /users/{user}/relationships
USER_PROFILE                  /users/{id}/profile
USER_CHANNELS                 /users/{id}/channels
USER_ACTIVITY_JOIN/SPECTATE/JOIN_REQUEST(/INVITE)
ACTIVITIES                    /activities
USER_GAMES_NOTIFICATIONS      /users/@me/settings/game-notifications
USER_GAMES_NOTIFICATIONS_OVERRIDES /users/@me/settings/game-notifications/overrides
USER_GAMES_FOLLOWING          /users/@me/following/games
GAMES_DATABASE                /games
UNVERIFIED_GAMES              /unverified-games
UNVERIFIED_GAMES_ICONS        /unverified-games/icons
GAME_NEWS                     /game-news
GUILD_ACK                     /guilds/{guild}/ack
GUILD_CHANNELS                /guilds/{guild}/channels
GUILD_MEMBERS                 /guilds/{guild}/members
GUILD_MEMBER                  /guilds/{guild}/members/{user}
GUILD_INTEGRATIONS            /guilds/{guild}/integrations
GUILD_BANS                    /guilds/{guild}/bans
GUILD_BAN                     /guilds/{guild}/bans/{user}
GUILD_ROLES                   /guilds/{guild}/roles
GUILD_ROLE                    /guilds/{guild}/roles/{role}
GUILD_INSTANT_INVITES         /guilds/{guild}/invites
GUILD_EMBED                   /guilds/{guild}/embed
GUILD_VANITY_URL              /guilds/{guild}/vanity-url
GUILD_MFA                     /guilds/{guild}/mfa
GUILD_PRUNE                   /guilds/{guild}/prune
GUILD_ICON                    /guilds/{guild}/icons/{hash}.jpg
GUILD_EMOJIS                  /guilds/{guild}/emojis
GUILD_EMOJI                   /guilds/{guild}/emojis/{emoji}
GUILD_AUDIT_LOG               /guilds/{guild}/audit-logs
EMOJI                         /emojis/{emoji}.png
GUILD_SPLASH                  /guilds/{guild}/splashes/{hash}.jpg
GUILDS                        /guilds
GUILD                         /guilds/{guild}
CHANNELS                      /channels
AVATAR                        /users/{user}/avatars/{hash}.jpg
MESSAGES                      /channels/{channel}/messages
MESSAGES_ACK                  /channels/{channel}/messages/{message}/ack
PINS_ACK                      /channels/{channel}/pins/ack
PINS                          /channels/{channel}/pins
PIN                           /channels/{channel}/pins/{message}
INSTANT_INVITES               /channels/{channel}/invites
TYPING                        /channels/{channel}/typing
CHANNEL_PERMISSIONS           /channels/{channel}/permissions
CHANNEL_RECIPIENTS            /channels/{channel}/recipients
CHANNEL_ICON                  /channels/{channel}/icons/{hash}.jpg
CHANNEL_CONVERT               /channels/{channel}/convert
CHANNEL_ACK                   /channels/{channel}/messages/ack
FRIEND_SUGGESTIONS            /friend-suggestions
TUTORIAL                      /tutorial
TUTORIAL_INDICATORS           /tutorial/indicators
USERS                         /users
ME                            /users/@me
DELETE_ACCOUNT                /users/@me/delete
DEVICES                       /users/@me/devices
SETTINGS                      /users/@me/settings
PHONE                         /users/@me/phone
VERIFY_PHONE                  /users/@me/phone/verify
CONNECTIONS                   /users/@me/connections
CONNECTIONS_AUTHORIZE         /connections/{type}/authorize
CONNECTIONS_CALLBACK          /connections/{type}/callback
CONNECTION                    /users/@me/connections/{type}/{id}
CONNECTION_ACCESS_TOKEN       /users/@me/connections/{type}/{id}/access-token
NOTES                         /users/@me/notes
MENTIONS                      /users/@me/mentions
MENTIONS_MESSAGE_ID           /users/@me/mentions/{id}
CAPTCHA                       /users/@me/captcha/verify
EXPERIMENTS                   /experiments
LOGIN                         /auth/login
LOGIN_MFA                     /auth/mfa/totp
LOGOUT                        /auth/logout
REGISTER                      /auth/register
INVITE                        /invite
TRACK                         /track
SSO                           /sso
VERIFY                        /auth/verify
AUTHORIZE_IP                  /auth/authorize-ip
VERIFY_RESEND                 /auth/verify/resend
FORGOT_PASSWORD               /auth/forgot
RESET_PASSWORD                /auth/reset
REGIONS                       /voice/regions (or /guilds/{guild}/regions)
ICE                           /voice/ice
REPORT                        /report
INTEGRATIONS                  /integrations
INTEGRATIONS_JOIN             /integrations/{id}/join
GATEWAY                       /gateway
USER_GUILD_SETTINGS           /users/@me/guilds/{guild}/settings
GAME_ASSET                    /games/{id}/assets/{hash}.png
APPLICATIONS                  /applications
APPLICATION_ICON              /applications/{id}/app-icons/{hash}.png
APPLICATION_RPC               /oauth2/applications/{id}/rpc
APPLICATION_ASSETS            /oauth2/applications/{id}/assets
OAUTH2_AUTHORIZE              /oauth2/authorize
OAUTH2_AUTHORIZE_WEBHOOK_CHANNELS /oauth2/authorize/webhook-channels
OAUTH2_CURRENT_AUTH           /oauth2/@me
OAUTH2_RPC_TOKEN              /oauth2/token/rpc
OAUTH2_TOKENS                 /oauth2/tokens
OAUTH2_TOKEN                  /oauth2/tokens/{id}
OAUTH2_WHITELIST_ACCEPT       /oauth2/whitelist/accept
MFA_TOTP_ENABLE               /users/@me/mfa/totp/enable
MFA_TOTP_DISABLE              /users/@me/mfa/totp/disable
MFA_CODES                     /users/@me/mfa/codes
CALL                          /channels/{channel}/call
CALL_RING                     /channels/{channel}/call/ring
CALL_STOP_RINGING             /channels/{channel}/call/stop-ringing
MOBILE_TEXT_LINK              /download/sms
DISABLE_EMAIL_NOTIFICATIONS   /users/disable-email-notifications
CHANNEL_WEBHOOKS              /channels/{channel}/webhooks
GUILD_WEBHOOKS                /guilds/{guild}/webhooks
WEBHOOK                       /webhooks/{id}
WEBHOOK_INTEGRATION           /webhooks/{id}/{token}
REACTIONS                     /channels/{channel}/messages/{message}/reactions/{emoji}
REMOVE_REACTIONS              /channels/{channel}/messages/{message}/reactions
REACTION                      /channels/{channel}/messages/{message}/reactions/{emoji}/{user}
SEARCH_GUILD                  /guilds/{guild}/messages/search
SEARCH_CHANNEL                /channels/{channel}/messages/search
BILLING                       /users/@me/billing
BILLING_PREMIUM_SUBSCRIPTION  /users/@me/billing/premium-subscription
BILLING_PAYMENT_SOURCE        /users/@me/billing/payment-source
BILLING_HISTORY               /users/@me/billing/payments
USER_AGREEMENTS               /users/@me/agreements
HANDOFF                       /auth/handoff
HANDOFF_EXCHANGE              /auth/handoff/exchange
```

(Param names are inferred from the builder functions; paths are verbatim.)

Routes (client-side): `/`, `/activity`, `/channels/@me`, `/channels/@me` (default), `/channels/{guild}`, `/channels/{guild}/{channel}`, `/channels/{guild}/{channel}?jump={msg}`, `/login`, `/register`, `/invite/{code}`, `/invite-proxy/{code}`, `/channels/welcome/{guild}/{channel}/{msg}`, `/verify`, `/reset`, `/apps`, `/connections/{type}`, `/oauth2/authorize`, `/oauth2/authorized`, `/oauth2/error`, `/settings/{section}` **[obs]**.

## 3. Gateway (v6)

From the inline fast-connect script in `login.html` (2017-11-11 capture) **[obs]**:

```js
// localStorage keys: "token", "gatewayURL" (JSON encoded)
var encoding = window.__require != null ? "etf" : "json";
var url = gatewayURL + "/?encoding=" + encoding + "&v=6";
if (window.Uint8Array !== undefined) url += "&compress=zlib-stream";
var ws = new WebSocket(url);
ws.binaryType = "arraybuffer";
```

- Gateway URL is obtained from `GET /gateway` (stored as `gatewayURL` in localStorage for fast reconnect) **[obs/std]**.
- `v=6` **[obs]**, `encoding=json|etf` **[obs]**, `compress=zlib-stream` **[obs]**. ETF in Electron via `discord_erlpack` (`pack`/`unpack`, zlib `uncompress`) **[obs]**.
- Compressed stream: shared zlib stream, each payload ends with `00 00 ff ff` (ZLIB_SUFFIX) **[std]**.

### Opcodes (v6) — verified in GatewaySocket (recovered chunk 106) **[obs]**

| op | name | direction | payload |
|---|---|---|---|
| 0 | DISPATCH | S→C | `t` event name, `s` seq, `d` data |
| 1 | HEARTBEAT | C→S | `d`: last seq (`send(1, seq, false)`) |
| 2 | IDENTIFY | C→S | see below (`send(2, ..., false)`) |
| 3 | PRESENCE_UPDATE | C→S | `{status, since, game, afk}` |
| 4 | VOICE_STATE_UPDATE | C→S | `{guild_id, channel_id, self_mute, self_deaf, self_video}` |
| 5 | VOICE_SERVER_PING | C→S | `null` |
| 6 | RESUME | C→S | `{token, session_id, seq}` |
| 7 | RECONNECT | S→C | — client closes with 4000 and re-discovers |
| 8 | REQUEST_GUILD_MEMBERS | C→S | `{guild_id, query, limit}` |
| 9 | INVALID_SESSION | S→C | `d`: truthy = can resume → `_doResumeOrIdentify()`, false → `_doIdentify()` |
| 10 | HELLO | S→C | `{heartbeat_interval, _trace}` |
| 11 | HEARTBEAT_ACK | S→C | — |
| 12 | SYNC_GUILDS | C→S | `d`: `syncedGuilds` list from local sync store |
| 13 | CALL_CONNECT | C→S | `{channel_id}` (DM calls) |

`send(op, d, allowWhenNotEstablished = true)` builds `{op, d}` with the negotiated encoder; it refuses to send unless the session is established (`READY`/`RESUMED` seen) except for IDENTIFY/RESUME/heartbeat calls that pass `false`.

### IDENTIFY (verified) **[obs]**

```js
send(2, {
  token,
  properties,            // super properties (client build info / OS / browser)
  large_threshold: 100,  // _.LARGE_THRESHOLD = 100
  synced_guilds: [],     // from local sync store
  presence: { status, since, afk, game },
  compress: compressionHandler.usesLegacyCompression() // true only for legacy per-message zlib, NOT zlib-stream
}, false)
```

No `intents` field in 2017. If no connection info/token → close 4004.

### Connection lifecycle (verified) **[obs]**

- Gateway discovery: `GET /gateway` → `{url}`; URL cached in `localStorage["gatewayURL"]`; sticky while backoff fails ≤ 4, otherwise re-discovered; on discovery failure cache is removed.
- Connect: `endpoint + "/?encoding=" + encoding + "&v=6"` and if compression algorithm: `+ "&compress=" + algorithm`. 20 s timeout waiting for OP_HELLO.
- Encoding name: `"etf"` when `discord_erlpack` is available (`window.__require` / Electron), else `"json"`. ETF encoder: `wantsString=false`, uses `erlpack.pack`/`unpack`; JSON encoder: `JSON.stringify`/`JSON.parse`.
- Compression adapters (first usable wins): `zlib-stream` (browser; pako `Inflate`, chunkSize 65536, string output for json / Uint8Array for etf); legacy per-message zlib inflate (algorithm `null`, `usesLegacyCompression()=true`); native desktop `DCDCompressionManager.enableZlibStreamSupport` (zlib-stream); (more native variants follow).
- `zlib-stream` flush detection: frame length ≥ 4 and `DataView.getUint32(len-4, false /* little-endian */) === 65535`, i.e. trailing `00 00 ff ff`; on end-of-flush collected chunks are joined (string or concatenated Uint8Array) and decoded as one gateway payload.
- On socket message: decode `{op, s, t, d}`; update `seq` when `s != null`; switch: 10 → HELLO (`heartbeat_interval`, `_startHeartbeater`), 7 → RECONNECT, 9 → INVALID_SESSION, 1 → `_sendHeartbeat()` (server can ask for an immediate heartbeat), 11 → ACK (`heartbeatAck = true`, `lastHeartbeatAckTime = now`), 0 → DISPATCH.
- Heartbeater: first heartbeat after `random() * heartbeat_interval` ms; then every interval: if `heartbeatAck` → set false and send heartbeat; else → ACK timeout (unless an expedited heartbeat is pending) → close(4000), backoff, reconnect. Expedited heartbeats on power resume (5 s) and network online/offline.
- Resume vs identify on (re)connect: if `sessionId != null` and (`lastHeartbeatAckTime == null` or `now - lastHeartbeatAckTime <= 180000`) → RESUME, else IDENTIFY. `_doIdentify` resets `seq = 0`, `sessionId = null`.
- Close codes: 4004 → full reset, no auto-reconnect `_reset(true, 4004, reason)`; other closes → exponential backoff (1 s..64 s), reset after > 4 fails. RECONNECT and heartbeat timeout close with 4000 and reconnect.

### READY fields the client consumes (verified) **[obs]**

`READY.d` must include: `v` (6), `user`, `private_channels`, `guilds` (entries either `{id, unavailable: true}` or full guilds; full ones have `channels` and `voice_states`), `session_id`, `read_state`, `user_guild_settings`, `user_settings`, `tutorial`, `relationships`, `friend_suggestion_count`, `presences`, `notes`, `analytics_token`, `experiments`, `connected_accounts`, `guild_experiments`, `required_action`. `bot` users receive READY and are logged out.

`GUILD_CREATE.d` full guild must include `channels[]`, `voice_states[]`, `members[]`, `roles[]`, `emojis[]`, `presences[]` (client calls `.forEach` on `voice_states` unguarded). Unavailable stub → `GUILD_UNAVAILABLE`.

### Events handled by GatewaySocket (verified) **[obs]**

`READY`, `RESUMED`, `TYPING_START`, `ACTIVITY_START`, `MESSAGE_CREATE` (routed via `receiveMessage(channel_id, message)`), `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `MESSAGE_DELETE_BULK`, `MESSAGE_ACK`, `CHANNEL_PINS_ACK`, `CHANNEL_PINS_UPDATE`, `CHANNEL_CREATE/UPDATE/DELETE`, `CHANNEL_RECIPIENT_ADD/REMOVE`, `GUILD_CREATE` (unavailable → `GUILD_UNAVAILABLE`; else `createGuild` + voice state updates), `GUILD_UPDATE/DELETE`, `GUILD_SYNC`, `GUILD_MEMBERS_CHUNK`, `GUILD_BAN_ADD/REMOVE`, `GUILD_MEMBER_ADD/UPDATE/REMOVE`, `GUILD_ROLE_CREATE/UPDATE/DELETE`, `GUILD_EMOJIS_UPDATE`, `GUILD_INTEGRATIONS_UPDATE`, `VOICE_STATE_UPDATE` (`{user_id, session_id, channel_id, mute, deaf, self_mute, self_deaf, self_video, suppress}`), `VOICE_SERVER_UPDATE` (`{guild_id, channel_id, endpoint, token}` → connects voice engine), `RELATIONSHIP_ADD/UPDATE/REMOVE`, `PRESENCE_UPDATE`, `PRESENCES_REPLACE`, `USER_UPDATE`, etc.

Raw dumps: [`docs/re/gateway-socket-20171111.js.txt`](re/gateway-socket-20171111.js.txt), [`docs/re/ready-handler-20171111.js.txt`](re/ready-handler-20171111.js.txt), [`docs/re/gateway-compression-20171111.js.txt`](re/gateway-compression-20171111.js.txt), [`docs/re/gateway-encoding-20171111.js.txt`](re/gateway-encoding-20171111.js.txt), [`docs/re/voice-connection-20171111.js.txt`](re/voice-connection-20171111.js.txt).

## 4. Enums / constants (extracted verbatim from bundle)

- **Permissions** (`t.Permissions`): `CREATE_INSTANT_INVITE 1`, `KICK_MEMBERS 2`, `BAN_MEMBERS 4`, `ADMINISTRATOR 8`, `MANAGE_CHANNELS 16`, `MANAGE_GUILD 32`, `ADD_REACTIONS 64`, `VIEW_AUDIT_LOG 128`, `VIEW_CHANNEL 1024`, `SEND_MESSAGES 2048`, `SEND_TSS_MESSAGES 4096`, `MANAGE_MESSAGES 8192`, `EMBED_LINKS 16384`, `ATTACH_FILES 32768`, `READ_MESSAGE_HISTORY 65536`, `MENTION_EVERYONE 1<<17`, `USE_EXTERNAL_EMOJIS 1<<18`, `CONNECT 1<<20`, `SPEAK 1<<21`, `MUTE_MEMBERS 1<<22`, `DEAFEN_MEMBERS 1<<23`, `MOVE_MEMBERS 1<<24`, `USE_VAD 1<<25`, `CHANGE_NICKNAME 1<<26`, `MANAGE_NICKNAMES 1<<27`, `MANAGE_ROLES 1<<28`, `MANAGE_WEBHOOKS 1<<29`, `MANAGE_EMOJIS 1<<30` **[obs]**
- **MessageTypes**: `DEFAULT 0, RECIPIENT_ADD 1, RECIPIENT_REMOVE 2, CALL 3, CHANNEL_NAME_CHANGE 4, CHANNEL_ICON_CHANGE 5, CHANNEL_PINNED_MESSAGE 6, GUILD_MEMBER_JOIN 7` **[obs]**
- **GuildFeatures** (known at the time): `INVITE_SPLASH, VIP_REGIONS, VANITY_URL, MORE_EMOJI, VERIFIED` **[obs]**
- **RTCConnectionStates**: `DISCONNECTED, AWAITING_ENDPOINT, AUTHENTICATING, CONNECTING, CONNECTED, RTC_DISCONNECTED, RTC_CONNECTING, RTC_CONNECTED, NO_ROUTE, ICE_CHECKING` **[obs]**
- **RTCConnectionQuality**: `unknown, bad, average, fine`; **StatusTypes**: `online, offline, idle, dnd, invisible, unknown, muted, deafened`; **OverlayDisplayNames/Users**; **TextareaTypes** **[obs]**
- **VerificationLevels**: `NONE 0, LOW 1, MEDIUM 2, HIGH 3, VERY_HIGH 4`; **VerificationCriteria**: `ACCOUNT_AGE 5, MEMBER_AGE 10`; **MFALevels**: `NONE 0, ELEVATED 1`; **ExplicitContentFilterTypes**: `DISABLED 0, NON_FRIENDS 1, FRIENDS_AND_NON_FRIENDS 2`; **GuildExplicitContentFilterTypes**: `DISABLED 0, MEMBERS_WITHOUT_ROLES 1, ALL_MEMBERS 2` **[obs]**
- **RelationshipTypes**: `NONE 0, FRIEND 1, BLOCKED 2, PENDING_INCOMING 3, PENDING_OUTGOING 4`; **MessageStates**: `SENT, SENDING, SEND_FAILED` **[obs]**
- **OAuth2Scopes**: `identify, email, connections, guilds, guilds.join, gdm.join, rpc, rpc.api, rpc.notifications.read, webhook.incoming, bot` (+ more; see raw dump) **[obs]**
- **RPC**: local WebSocket at `ws://127.0.0.1:<port>/?v=<RPC_VERSION>`, DISCONNECTED/STARTING port logic **[obs]**.
- **Default routes**: `DEFAULT_ROUTE = /activity`, `MIN_WIDTH 940`, `MIN_HEIGHT 500`, `DEFAULT_WIDTH 1280`, `DEFAULT_HEIGHT 720` (host window constraints) **[obs]**.

## 5. Voice

- Native voice engine: `discord_voice.node` (x86, 9.57 MB, WebRTC + Opus) **[obs]**.
- Exported C++ surface (partial MSVC demangle) **[obs]**:
  - `discord::Discord`: `Create`, `Destroy`, `Instance`, `Connect(transportId, host, port, ssrc, onConnected)`, `GetDevices`, `GetPlayoutDevices`, `GetRecordingDevices`, `GetVideoInputDevices`, `SetDeviceChangeCallback`, `SetPTTActive`, `SetMicVolume`, `SetSpeakerVolume`, `SetAutomaticGainControl`, `SetNoiseSuppression`, `SetEchoCancellation`, `EnableBuiltInAEC`, `SetDuckingPreference`, `SetIdleJitterBufferFlush`, `PlayLocalSound`/`StopLocalSound`/`SetLocalSoundVolume`, `SetLocalVoiceLevelChangedCallback`, `GetSupportedVideoCodecs`, `SetVideoInputDevice`, `SetVideoOutputSink`, `SignalVideoOutputSinkReady`, `GetStats`, `OpenKeepAliveChannel`/`CloseKeepAliveChannel`
  - `discord::voice::Connection`: `ApplySettings`, `ConnectUser`, `DisconnectUser`, `GetEncryptionModes`, `GetPingHistory`, `MuteUser`, `SetPTTActive`, `SetRemoteUserSpeaking`, `SetUserPlayoutVolume`, `SetUserPlayoutPan`, `SetNoAudioInputCallback`, `SetNoAudioInputThreshold`, `SetDesktopSource`, `SetOnDesktopSourceEnded`, `SetOnVideoCallback`, `SetVideoBroadcast`
  - `discord::media::VideoFrameI420/Rgba`, `DeviceDescription`, `ConnectionInfo`, `EncryptionSettings`
- **Encryption modes** in binary: `xsalsa20_poly1305`, `xsalsa20_poly1305_suffix` (log: `SetEncryptionSettings mode: %s error: expected %u byte key, received %u bytes`; `unknown mode %s`) **[obs]**
- RTP header extension `urn:ietf:params:rtp-hdrext:ssrc-audio-level`; opus fmtp `minptime=10;useinbandfec=1;usedtx=1`; `maxptime=60`; `abs-send-time` ext for non-Firefox **[obs]**
- `discord_voice/index.js` capabilities declared: `voice_sound_stop_loop`, `voice_relative_sounds`, `voice_panning`, `voice_multiple_connections`, `media_devices`, `media_video`, and on win32 `voice_legacy_subsystem` **[obs]**
- REST helpers: `/voice/regions` (or `/guilds/{id}/regions`), `/voice/ice` **[obs]**.
- Voice gateway handshake specifics (version, opcodes, IP discovery, RTP header layout) — to be confirmed from recovered lazy chunks + native strings.

## 6. Native modules (0.0.7608, Dec 21 2017, x86)

| module | size | notes |
|---|---|---|
| `discord_voice.node` | 9.57 MB | WebRTC, exported classes above |
| `discord_erlpack.node` | 500 KB | `pack`/`unpack`, bytes `0x83` version prefix, uses zlib `uncompress` from `node.dll` |
| `discord_rpc.node` | 2.6 MB | uWebSockets embedded server for Rich Presence |
| `discord_utils.node` | 1.47 MB | Windows integration |
| `discord_game_utils.node` | 1.48 MB | game detection |
| `discord_overlay2.node` | 1.73 MB | overlay + `DiscordOverlay.dll`, `DiscordOverlay64.dll`, helpers |

## 7. Open items

- Lazy webpack chunks (`0–116`, `119–127`) from Wayback: recovery in progress (`tools/re/wayback_chunks.mjs`), 7 of 126 confirmed present so far.
- Gateway opcode/close-code enum, IDENTIFY/READY shapes, voice WS handshake → confirm from chunks once loaded.
- UI spec: `docs/ui-spec/tokens.json` (extracted from CSS; 7,047 rules, 3,074 classes, 1,504 hashed CSS-module classes).
