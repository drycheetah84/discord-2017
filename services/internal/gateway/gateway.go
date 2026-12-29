// Package gateway implements the 2017 Discord gateway (v6) for the emulator:
// HELLO / IDENTIFY / READY / GUILD_CREATE / HEARTBEAT / RESUME / dispatch,
// with json or erlpack-compatible etf encoding and optional zlib-stream.
package gateway

import (
	"bytes"
	"compress/zlib"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"log"
	"net/http"
	"os"
	"strings"
	"sync"
	"time"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/protocol"
	"discord2017/services/internal/store"
)

const (
	OpDispatch            = 0
	OpHeartbeat           = 1
	OpIdentify            = 2
	OpPresenceUpdate      = 3
	OpVoiceStateUpdate    = 4
	OpVoiceServerPing     = 5
	OpResume              = 6
	OpReconnect           = 7
	OpRequestGuildMembers = 8
	OpInvalidSession      = 9
	OpHello               = 10
	OpHeartbeatACK        = 11

	closeAuthFailed = 4004
	HeartbeatMillis = 41250
)

type frame struct {
	op   int
	t    string
	s    int64
	hasS bool
	d    any
}

type histEntry struct {
	seq  int64
	t    string
	data any
}

type session struct {
	id     string
	userID string
	seq    int64
	hist   []histEntry
	c      *client
}

type client struct {
	srv      *Server
	conn     *websocket.Conn
	enc      string
	compress bool
	voiceEP  string
	send     chan frame
	done     chan struct{}
	once     sync.Once
	session  *session
}

// Server is the gateway HTTP handler.
type Server struct {
	Store    *store.Store
	upgrader websocket.Upgrader

	mu       sync.Mutex
	sessions map[string]*session
	clients  map[*client]struct{}
}

// New creates a gateway server and starts its store-event hub.
func New(st *store.Store) *Server {
	s := &Server{
		Store: st,
		upgrader: websocket.Upgrader{
			ReadBufferSize:  4096,
			WriteBufferSize: 4096,
			CheckOrigin:     func(r *http.Request) bool { return true },
		},
		sessions: map[string]*session{},
		clients:  map[*client]struct{}{},
	}
	ch, _ := st.Subscribe()
	go s.hubLoop(ch)
	return s
}

func (s *Server) hubLoop(ch chan store.Event) {
	for ev := range ch {
		// Snapshot connected clients briefly so store permission checks never run
		// while holding the gateway mutex (avoids lock-order inversions).
		s.mu.Lock()
		targets := make([]*client, 0, len(s.clients))
		for c := range s.clients {
			if c.session != nil {
				targets = append(targets, c)
			}
		}
		s.mu.Unlock()

		for _, c := range targets {
			s.mu.Lock()
			if c.session == nil {
				s.mu.Unlock()
				continue
			}
			uid := c.session.userID
			s.mu.Unlock()

			if !s.eventVisibleTo(ev, uid) {
				continue
			}
			d := ev.Data
			if ev.ChannelID != "" && (ev.Type == "CHANNEL_CREATE" || ev.Type == "CHANNEL_UPDATE") {
				if ch, err := s.Store.ChannelForUser(uid, ev.ChannelID); err == nil {
					d = ch
				}
			}
			s.mu.Lock()
			if c.session != nil && c.session.userID == uid {
				sess := c.session
				sess.seq++
				sess.hist = append(sess.hist, histEntry{sess.seq, ev.Type, d})
				if len(sess.hist) > 256 {
					sess.hist = sess.hist[len(sess.hist)-256:]
				}
				c.enqueue(frame{op: OpDispatch, t: ev.Type, s: sess.seq, hasS: true, d: d})
			}
			s.mu.Unlock()
		}
	}
}

// eventVisibleTo enforces per-user visibility for gateway dispatches.
func (s *Server) eventVisibleTo(ev store.Event, userID string) bool {
	if ev.UserID != "" {
		return ev.UserID == userID
	}
	if ev.ChannelID != "" {
		return s.Store.CanAccessChannel(userID, ev.ChannelID)
	}
	if ev.GuildID != "" {
		return s.Store.IsGuildMember(userID, ev.GuildID)
	}
	return true
}

// dispatchTo sends a DISPATCH to a single client.
func (s *Server) dispatchTo(c *client, t string, d any) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.dispatchLocked(c, t, d)
}

func (s *Server) dispatchLocked(c *client, t string, d any) {
	if c.session == nil {
		return
	}
	sess := c.session
	sess.seq++
	sess.hist = append(sess.hist, histEntry{sess.seq, t, d})
	if len(sess.hist) > 256 {
		sess.hist = sess.hist[len(sess.hist)-256:]
	}
	c.enqueue(frame{op: OpDispatch, t: t, s: sess.seq, hasS: true, d: d})
}

// ServeHTTP upgrades the request to a gateway WebSocket.
// Query: ?v=6&encoding=json|etf&compress=zlib-stream
func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	q := r.URL.Query()
	enc := q.Get("encoding")
	if enc != "etf" {
		enc = "json"
	}
	compress := q.Get("compress") == "zlib-stream"
	conn, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	c := &client{
		srv: s, conn: conn, enc: enc, compress: compress,
		voiceEP: voiceEndpointForRequest(r),
		send:    make(chan frame, 256), done: make(chan struct{}),
	}
	s.mu.Lock()
	s.clients[c] = struct{}{}
	s.mu.Unlock()

	go c.writeLoop()
	c.enqueue(frame{op: OpHello, d: map[string]any{
		"heartbeat_interval": HeartbeatMillis,
		"_trace":             []string{"discord-gateway-2017"},
	}})
	c.readLoop()
	c.cleanup()
}

func (c *client) cleanup() {
	s := c.srv
	s.mu.Lock()
	delete(s.clients, c)
	uid := ""
	if c.session != nil {
		uid = c.session.userID
		if c.session.c == c {
			c.session.c = nil
		}
	}
	c.session = nil
	stillOnline := false
	if uid != "" {
		for other := range s.clients {
			if other.session != nil && other.session.userID == uid {
				stillOnline = true
				break
			}
		}
	}
	s.mu.Unlock()
	if uid != "" && !stillOnline {
		s.Store.MarkOffline(uid)
	}
	c.once.Do(func() { close(c.done) })
	_ = c.conn.Close()
}

func (c *client) enqueue(f frame) {
	select {
	case <-c.done:
	case c.send <- f:
	default:
		// slow consumer; drop frame rather than blocking the hub
	}
}

func (c *client) writeLoop() {
	var zbuf bytes.Buffer
	var zw *zlib.Writer
	defer func() {
		if zw != nil {
			_ = zw.Close()
		}
	}()
	for {
		select {
		case <-c.done:
			return
		case f := <-c.send:
			raw, err := c.encodeFrame(f)
			if err != nil {
				fmtClose(c.conn, 1011, "encode error")
				return
			}
			if c.compress {
				if zw == nil {
					zw = zlib.NewWriter(&zbuf)
				}
				zbuf.Reset()
				if _, err := zw.Write(raw); err != nil {
					return
				}
				if err := zw.Flush(); err != nil {
					return
				}
				if err := c.conn.WriteMessage(websocket.BinaryMessage, zbuf.Bytes()); err != nil {
					return
				}
				continue
			}
			mt := websocket.TextMessage
			if c.enc == "etf" {
				mt = websocket.BinaryMessage
			}
			if err := c.conn.WriteMessage(mt, raw); err != nil {
				return
			}
		}
	}
}

func (c *client) encodeFrame(f frame) ([]byte, error) {
	if c.enc == "etf" {
		m := map[string]any{"op": int64(f.op)}
		if f.hasS {
			m["t"] = f.t
			m["s"] = f.s
			m["d"] = f.d
		} else if f.d != nil {
			m["d"] = f.d
		}
		return protocol.EncodeETF(m)
	}
	m := map[string]any{"op": f.op}
	if f.hasS {
		m["t"] = f.t
		m["s"] = f.s
		m["d"] = f.d
	} else if f.d != nil {
		m["d"] = f.d
	}
	return json.Marshal(m)
}

func (c *client) readLoop() {
	for {
		mt, data, err := c.conn.ReadMessage()
		if err != nil {
			return
		}
		payload, err := decodeIncoming(mt, data)
		if err != nil {
			continue
		}
		op, _ := protocol.GetInt(payload["op"])
		switch op {
		case OpHeartbeat:
			c.enqueue(frame{op: OpHeartbeatACK})
		case OpIdentify:
			if err := c.handleIdentify(payload); err != nil {
				fmtClose(c.conn, closeAuthFailed, "Authentication failed.")
				return
			}
		case OpPresenceUpdate:
			c.handlePresence(payload)
		case OpVoiceStateUpdate:
			c.handleVoiceState(payload)
		case OpResume:
			if err := c.handleResume(payload); err != nil {
				c.enqueue(frame{op: OpInvalidSession, d: false})
			}
		case OpRequestGuildMembers:
			// v6 REQUEST_GUILD_MEMBERS: respond with GUILD_MEMBERS_CHUNK containing all fixtures.
			c.handleGuildMembers(payload)
		}
	}
}

func decodeIncoming(mt int, data []byte) (map[string]any, error) {
	if mt == websocket.BinaryMessage {
		v, err := protocol.DecodeETF(data)
		if err != nil {
			return nil, err
		}
		m, ok := v.(map[string]any)
		if !ok {
			return nil, errors.New("etf payload is not a map")
		}
		return m, nil
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	var m map[string]any
	if err := dec.Decode(&m); err != nil {
		return nil, err
	}
	return m, nil
}

func asMap(v any) map[string]any {
	m, _ := v.(map[string]any)
	return m
}

func str(v any) string {
	if v == nil {
		return ""
	}
	return protocol.KeyString(v)
}

func (c *client) handleIdentify(payload map[string]any) error {
	d := asMap(payload["d"])
	user, ok := c.srv.Store.UserByToken(str(d["token"]))
	if !ok {
		return errors.New("authentication failed")
	}
	sess := &session{id: randID(), userID: user.ID}
	c.srv.mu.Lock()
	c.srv.sessions[sess.id] = sess
	c.session = sess
	sess.c = c
	c.srv.mu.Unlock()
	c.srv.Store.TouchOnline(user.ID)
	log.Printf("gateway: IDENTIFY user=%s#%s session=%s encoding=%s compress=%v", user.Username, user.Discriminator, sess.id, c.enc, c.compress)

	// READY: send full guild objects (both March & Nov 2017 clients handle full guilds in READY).
	fullGuilds := c.srv.Store.GuildsForReady(user.ID)
	guildStubs := []any{}
	for _, g := range fullGuilds {
		guildStubs = append(guildStubs, g)
	}
	ready := map[string]any{
		"v":                       6,
		"user":                    user,
		"private_channels":        c.srv.Store.DMChannelsForUser(user.ID),
		"guilds":                  guildStubs,
		"session_id":              sess.id,
		"read_state":              []any{},
		"user_guild_settings":     []any{},
		"user_settings":           c.srv.Store.UserSettings(),
		"tutorial":                map[string]any{"indicators_suppressed": false, "indicators_confirmed": []string{}},
		"relationships":           []any{},
		"friend_suggestion_count": 0,
		"presences":               c.srv.Store.AllPresences(),
		"notes":                   map[string]any{},
		"analytics_token":         "retro-analytics-token",
		"experiments":             []any{},
		"connected_accounts":      []any{},
		"guild_experiments":       []any{},
		"required_action":         nil,
		"_trace":                  []string{"discord-gateway-2017"},
	}
	c.srv.dispatchTo(c, "READY", ready)

	// GUILD_CREATE for each guild
	for _, g := range fullGuilds {
		c.srv.dispatchTo(c, "GUILD_CREATE", g)
	}
	return nil
}

func (c *client) handleResume(payload map[string]any) error {
	d := asMap(payload["d"])
	user, ok := c.srv.Store.UserByToken(str(d["token"]))
	if !ok {
		return errors.New("authentication failed")
	}
	sid := str(d["session_id"])
	lastSeq, _ := protocol.GetInt(d["seq"])
	s := c.srv
	s.mu.Lock()
	sess, ok := s.sessions[sid]
	if !ok || sess.userID != user.ID {
		s.mu.Unlock()
		return errors.New("unknown session")
	}
	if sess.c != nil && sess.c != c {
		old := sess.c
		old.session = nil
		sess.c = nil
		_ = old
	}
	c.session = sess
	sess.c = c
	log.Printf("gateway: RESUME user=%s session=%s from_seq=%d", user.Username, sid, lastSeq)
	replay := []histEntry{}
	for _, h := range sess.hist {
		if h.seq > lastSeq {
			replay = append(replay, h)
		}
	}
	s.mu.Unlock()

	for _, h := range replay {
		c.enqueue(frame{op: OpDispatch, t: h.t, s: h.seq, hasS: true, d: h.data})
	}
	c.srv.dispatchTo(c, "RESUMED", map[string]any{"_trace": []string{"discord-gateway-2017"}})
	return nil
}

func (c *client) handlePresence(payload map[string]any) {
	d := asMap(payload["d"])
	c.srv.mu.Lock()
	userID := ""
	if c.session != nil {
		userID = c.session.userID
	}
	c.srv.mu.Unlock()
	if userID == "" {
		return
	}
	st := str(d["status"])
	if st == "" {
		st = "online"
	}
	_ = c.srv.Store.SetStatus(userID, st)
}

func (c *client) handleVoiceState(payload map[string]any) {
	d := asMap(payload["d"])
	guildID := str(d["guild_id"])
	channelID := str(d["channel_id"])
	selfMute, _ := d["self_mute"].(bool)
	selfDeaf, _ := d["self_deaf"].(bool)

	c.srv.mu.Lock()
	if c.session == nil {
		c.srv.mu.Unlock()
		return
	}
	userID := c.session.userID
	c.srv.mu.Unlock()
	_ = c.srv.Store.VoiceSet(userID, guildID, channelID, selfMute, selfDeaf)

	if channelID != "" {
		c.srv.mu.Lock()
		if c.session != nil {
			ep := c.voiceEP
			c.srv.mu.Unlock()
			if ep == "" {
				ep = voiceAdvertiseEndpoint()
			}
			c.srv.dispatchTo(c, "VOICE_SERVER_UPDATE", map[string]any{
				"token": c.srv.Store.IssueVoiceToken(userID, guildID, channelID), "guild_id": guildID, "endpoint": ep,
			})
			return
		}
		c.srv.mu.Unlock()
	}
}

func (c *client) handleGuildMembers(payload map[string]any) {
	d := asMap(payload["d"])
	guildID := str(d["guild_id"])
	members, err := c.srv.Store.Members(guildID)
	if err != nil {
		return
	}
	anyMembers := make([]any, 0, len(members))
	for _, m := range members {
		anyMembers = append(anyMembers, m)
	}
	c.srv.dispatchTo(c, "GUILD_MEMBERS_CHUNK", map[string]any{
		"guild_id":    guildID,
		"members":     anyMembers,
		"chunk_index": 0, "chunk_count": 1,
	})
}

func randID() string {
	b := make([]byte, 16)
	_, _ = rand.Read(b)
	return hex.EncodeToString(b)
}

func fmtClose(conn *websocket.Conn, code int, reason string) {
	_ = conn.WriteControl(websocket.CloseMessage, websocket.FormatCloseMessage(code, reason), time.Now().Add(5*time.Second))
}

func voiceAdvertiseEndpoint() string {
	if v := os.Getenv("DISCORD2017_VOICE_ENDPOINT"); v != "" {
		return v
	}
	return "localhost:8082"
}

// voiceEndpointForRequest picks the voice gateway host a client can reach:
// when connected through an HTTPS proxy/tunnel, voice WebSocket upgrades arrive
// on the same TLS hostname (routed by v=4 / path), otherwise use env/direct host.
func voiceEndpointForRequest(r *http.Request) string {
	proto := r.Header.Get("X-Forwarded-Proto")
	if proto == "" {
		if r.TLS != nil {
			proto = "https"
		} else {
			proto = "http"
		}
	}
	if strings.HasPrefix(strings.TrimSpace(proto), "https") && r.Host != "" {
		return r.Host
	}
	return voiceAdvertiseEndpoint()
}
