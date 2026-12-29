// Package voice implements the 2017-era voice gateway (signaling + UDP audio relay)
// for the emulator. Voice WS: /?v=4 with op codes (0 IDENTIFY, 1 SELECT_PROTOCOL,
// 2 READY, 4 SESSION_DESCRIPTION, 5 SPEAKING, 6 HEARTBEAT_ACK, 8 HELLO, 9 RESUMED),
// plus raw RTP-style UDP packets relayed between members of the same voice channel.
package voice

import (
	"crypto/rand"
	"encoding/binary"
	"encoding/json"
	"errors"
	"log"
	"net"
	"net/http"
	"sync"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/store"
)

const (
	OpIdentify           = 0
	OpSelectProtocol     = 1
	OpReady              = 2
	OpHeartbeat          = 3
	OpSessionDescription = 4
	OpSpeaking           = 5
	OpHeartbeatACK       = 6
	OpResume             = 7
	OpHello              = 8
	OpResumed            = 9
)

type client struct {
	srv    *Server
	conn   *websocket.Conn
	wmu    sync.Mutex
	userID string
	guild  string
	chanID string
	ssrc   uint32
	udpMu  sync.RWMutex
	udpA   *net.UDPAddr
	dead   bool
}

func (c *client) sendJSON(v any) error {
	c.wmu.Lock()
	defer c.wmu.Unlock()
	return c.conn.WriteJSON(v)
}

func (c *client) setUDPAddr(a *net.UDPAddr) {
	c.udpMu.Lock()
	c.udpA = a
	c.udpMu.Unlock()
}

func (c *client) getUDPAddr() *net.UDPAddr {
	c.udpMu.RLock()
	defer c.udpMu.RUnlock()
	return c.udpA
}

type Server struct {
	Store    *store.Store
	upgrader websocket.Upgrader

	udp     *net.UDPConn
	udpPort int

	mu      sync.Mutex
	clients map[*client]struct{}
	bySSRC  map[uint32]*client
}

// New starts a voice server with a UDP listener on 0.0.0.0:udpPort (0 = ephemeral).
func New(st *store.Store, udpPort int) (*Server, error) {
	uconn, err := net.ListenUDP("udp", &net.UDPAddr{IP: net.IPv4zero, Port: udpPort})
	if err != nil {
		uconn, err = net.ListenUDP("udp", &net.UDPAddr{IP: net.IPv4zero, Port: 0})
		if err != nil {
			return nil, err
		}
	}
	s := &Server{
		Store: st,
		upgrader: websocket.Upgrader{
			CheckOrigin:     func(r *http.Request) bool { return true },
			ReadBufferSize:  8192,
			WriteBufferSize: 8192,
		},
		udp:     uconn,
		udpPort: uconn.LocalAddr().(*net.UDPAddr).Port,
		clients: map[*client]struct{}{},
		bySSRC:  map[uint32]*client{},
	}
	go s.udpLoop()
	return s, nil
}

// UDPPort returns the bound UDP port.
func (s *Server) UDPPort() int { return s.udpPort }

// Close stops the UDP listener.
func (s *Server) Close() error { return s.udp.Close() }

// ServeHTTP handles the voice WebSocket upgrade.
func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	conn, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	c := &client{srv: s, conn: conn}
	_ = c.sendJSON(map[string]any{
		"op": OpHello,
		"d":  map[string]any{"heartbeat_interval": 13750},
	})
	c.readLoop()
	c.cleanup()
}

func (c *client) cleanup() {
	s := c.srv
	s.mu.Lock()
	if c.dead {
		s.mu.Unlock()
		return
	}
	c.dead = true
	delete(s.clients, c)
	if c.ssrc != 0 {
		delete(s.bySSRC, c.ssrc)
	}
	s.mu.Unlock()
	_ = c.conn.Close()
}

func (c *client) readLoop() {
	for {
		mt, data, err := c.conn.ReadMessage()
		if err != nil {
			return
		}
		if mt == websocket.PingMessage {
			continue
		}
		var m map[string]json.RawMessage
		if err := json.Unmarshal(data, &m); err != nil {
			continue
		}
		var op int
		if err := json.Unmarshal(m["op"], &op); err != nil {
			continue
		}
		switch op {
		case OpIdentify:
			if err := c.handleIdentify(m["d"]); err != nil {
				_ = c.sendJSON(map[string]any{"op": OpHello, "d": map[string]any{"error": err.Error()}})
				return
			}
		case OpSelectProtocol:
			c.handleSelectProtocol(m["d"])
		case OpHeartbeat:
			_ = c.sendJSON(map[string]any{"op": OpHeartbeatACK, "d": json.RawMessage(m["d"])})
		case OpSpeaking:
			c.handleSpeaking(m["d"])
		case OpResume:
			_ = c.sendJSON(map[string]any{"op": OpResumed, "d": map[string]any{}})
		}
	}
}

func (c *client) handleIdentify(raw json.RawMessage) error {
	var d struct {
		ServerID  string `json:"server_id"`
		UserID    string `json:"user_id"`
		SessionID string `json:"session_id"`
		Token     string `json:"token"`
	}
	if err := json.Unmarshal(raw, &d); err != nil {
		return errors.New("bad identify")
	}
	grant, ok := c.srv.Store.ValidateVoiceToken(d.Token, d.UserID, d.ServerID)
	if !ok {
		return errors.New("invalid voice token")
	}
	var b [4]byte
	_, _ = rand.Read(b[:])
	ssrc := binary.BigEndian.Uint32(b[:]) | 1

	c.srv.mu.Lock()
	if c.ssrc != 0 {
		delete(c.srv.bySSRC, c.ssrc)
	}
	c.userID = grant.UserID
	c.guild = grant.GuildID
	c.chanID = grant.ChannelID
	c.ssrc = ssrc
	c.srv.clients[c] = struct{}{}
	c.srv.bySSRC[ssrc] = c
	c.srv.mu.Unlock()

	log.Printf("voice: IDENTIFY ok user=%s guild=%s chan=%s ssrc=%d", d.UserID, d.ServerID, grant.ChannelID, ssrc)
	return c.sendJSON(map[string]any{
		"op": OpReady,
		"d": map[string]any{
			"ssrc":  ssrc,
			"ip":    "127.0.0.1",
			"port":  c.srv.udpPort,
			"modes": []string{"plain"},
			"codecs": []map[string]any{
				{"name": "pcm_s16le", "payload": 120},
			},
		},
	})
}

func (c *client) handleSelectProtocol(raw json.RawMessage) {
	var d struct {
		Protocol string `json:"protocol"`
		Data     struct {
			Address string `json:"address"`
			Port    int    `json:"port"`
			Mode    string `json:"mode"`
		} `json:"data"`
	}
	if err := json.Unmarshal(raw, &d); err != nil {
		return
	}
	if d.Data.Address != "" && d.Data.Port > 0 {
		if ip := net.ParseIP(d.Data.Address); ip != nil {
			c.setUDPAddr(&net.UDPAddr{IP: ip, Port: d.Data.Port})
		}
	}
	_ = c.sendJSON(map[string]any{
		"op": OpSessionDescription,
		"d": map[string]any{
			"mode":       "plain",
			"secret_key": []int{},
		},
	})
}

func (c *client) handleSpeaking(raw json.RawMessage) {
	var d struct {
		Speaking bool `json:"speaking"`
	}
	if err := json.Unmarshal(raw, &d); err != nil {
		return
	}
	ev := map[string]any{
		"op": OpSpeaking,
		"d": map[string]any{
			"user_id":  c.userID,
			"speaking": d.Speaking,
			"ssrc":     c.ssrc,
		},
	}
	c.srv.mu.Lock()
	others := []*client{}
	for o := range c.srv.clients {
		if o != c && o.guild == c.guild && o.chanID == c.chanID {
			others = append(others, o)
		}
	}
	c.srv.mu.Unlock()
	for _, o := range others {
		_ = o.sendJSON(ev)
	}
}

// udpLoop relays RTP-style packets (12-byte header, big-endian SSRC in bytes 8..12)
// from a voice channel's sender to every other participant in the same channel.
func (s *Server) udpLoop() {
	buf := make([]byte, 2048)
	for {
		n, src, err := s.udp.ReadFromUDP(buf)
		if err != nil {
			return
		}
		if n < 12 {
			continue
		}
		ssrc := binary.BigEndian.Uint32(buf[8:12])
		s.mu.Lock()
		sender, ok := s.bySSRC[ssrc]
		if !ok || sender.dead {
			s.mu.Unlock()
			continue
		}
		sender.setUDPAddr(src)
		targets := []*net.UDPAddr{}
		for o := range s.clients {
			if o != sender && !o.dead && o.guild == sender.guild && o.chanID == sender.chanID {
				if a := o.getUDPAddr(); a != nil {
					targets = append(targets, a)
				}
			}
		}
		s.mu.Unlock()
		for _, dst := range targets {
			_, _ = s.udp.WriteToUDP(buf[:n], dst)
		}
	}
}
