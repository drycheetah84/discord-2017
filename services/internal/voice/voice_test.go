package voice_test

import (
	"encoding/binary"
	"net"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/store"
	"discord2017/services/internal/voice"
)

func TestVoiceSignalingAndUDPRelay(t *testing.T) {
	st := store.New()
	v, err := voice.New(st, 0) // ephemeral UDP port
	if err != nil {
		t.Fatal(err)
	}
	defer v.Close()
	ts := httptest.NewServer(v)
	defer ts.Close()
	wsBase := "ws" + strings.TrimPrefix(ts.URL, "http")

	const guild = "160000000000000001"
	const chanID = "170000000000000003"
	userA := "150000000000000001"
	userB := "150000000000000002"

	connectClient := func(userID string) (*websocket.Conn, uint32) {
		tok := st.IssueVoiceToken(userID, guild, chanID)
		c, _, err := websocket.DefaultDialer.Dial(wsBase+"/?v=4", nil)
		if err != nil {
			t.Fatalf("dial: %v", err)
		}
		// HELLO
		var hello map[string]any
		c.SetReadDeadline(time.Now().Add(3 * time.Second))
		if err := c.ReadJSON(&hello); err != nil {
			t.Fatalf("hello: %v", err)
		}
		// IDENTIFY
		err = c.WriteJSON(map[string]any{
			"op": 0,
			"d": map[string]any{
				"server_id": guild, "user_id": userID, "session_id": "sess-" + userID, "token": tok,
			},
		})
		if err != nil {
			t.Fatalf("identify write: %v", err)
		}
		var ready map[string]any
		if err := c.ReadJSON(&ready); err != nil {
			t.Fatalf("ready: %v", err)
		}
		if int(ready["op"].(float64)) != 2 {
			t.Fatalf("expected READY op 2, got %v", ready)
		}
		d := ready["d"].(map[string]any)
		ssrc := uint32(d["ssrc"].(float64))
		// SELECT_PROTOCOL (advertise UDP port; will also be learned from packets)
		_ = c.WriteJSON(map[string]any{
			"op": 1,
			"d": map[string]any{
				"protocol": "udp",
				"data": map[string]any{"address": "127.0.0.1", "port": 0, "mode": "plain"},
			},
		})
		var sess map[string]any
		if err := c.ReadJSON(&sess); err != nil {
			t.Fatalf("session description: %v", err)
		}
		if int(sess["op"].(float64)) != voice.OpSessionDescription {
			t.Fatalf("expected SESSION_DESCRIPTION, got %v", sess)
		}
		return c, ssrc
	}

	a, ssrcA := connectClient(userA)
	defer a.Close()
	b, ssrcB := connectClient(userB)
	defer b.Close()

	// Two UDP sockets (one per simulated client).
	ua, err := net.ListenUDP("udp", &net.UDPAddr{IP: net.ParseIP("127.0.0.1"), Port: 0})
	if err != nil {
		t.Fatal(err)
	}
	defer ua.Close()
	ub, err := net.ListenUDP("udp", &net.UDPAddr{IP: net.ParseIP("127.0.0.1"), Port: 0})
	if err != nil {
		t.Fatal(err)
	}
	defer ub.Close()

	serverUDP := &net.UDPAddr{IP: net.ParseIP("127.0.0.1"), Port: v.UDPPort()}
	// Both send keepalive header packets so server learns their UDP addresses.
	for _, pair := range []struct {
		sock *net.UDPConn
		ssrc uint32
	}{{ua, ssrcA}, {ub, ssrcB}} {
		hdr := make([]byte, 12)
		hdr[0] = 0x80
		hdr[1] = 120
		binary.BigEndian.PutUint32(hdr[8:12], pair.ssrc)
		if _, err := pair.sock.WriteToUDP(hdr, serverUDP); err != nil {
			t.Fatal(err)
		}
	}
	time.Sleep(150 * time.Millisecond)
	// Drain any keepalive packets relayed to A from B during address learning.
	ua.SetReadDeadline(time.Now().Add(50 * time.Millisecond))
	{
		drain := make([]byte, 2048)
		for {
			if _, _, err := ua.ReadFromUDP(drain); err != nil {
				break
			}
		}
	}

	// Client A sends a PCM frame (RTP header + 4 samples)
	pktA := make([]byte, 12+8)
	pktA[0] = 0x80
	pktA[1] = 120
	binary.BigEndian.PutUint16(pktA[2:4], 7)
	binary.BigEndian.PutUint32(pktA[8:12], ssrcA)
	copy(pktA[12:], []byte{1, 2, 3, 4, 5, 6, 7, 8})
	if _, err := ua.WriteToUDP(pktA, serverUDP); err != nil {
		t.Fatal(err)
	}

	// Client B must receive A's packet, Client A must NOT receive its own packet back.
	ub.SetReadDeadline(time.Now().Add(2 * time.Second))
	buf := make([]byte, 2048)
	n, _, err := ub.ReadFromUDP(buf)
	if err != nil {
		t.Fatalf("B did not receive relayed voice packet: %v", err)
	}
	if string(buf[:n]) != string(pktA) {
		t.Fatalf("B received unexpected bytes: %x", buf[:n])
	}

	ua.SetReadDeadline(time.Now().Add(200 * time.Millisecond))
	if _, _, err := ua.ReadFromUDP(buf); err == nil {
		t.Fatal("A should not receive its own packet back")
	}

	// Speaking event forwarding: A speaks -> B receives op 5 SPEAKING.
	_ = a.WriteJSON(map[string]any{"op": 5, "d": map[string]any{"speaking": true}})
	var sp map[string]any
	b.SetReadDeadline(time.Now().Add(2 * time.Second))
	if err := b.ReadJSON(&sp); err != nil {
		t.Fatalf("B reading SPEAKING: %v", err)
	}
	if int(sp["op"].(float64)) != voice.OpSpeaking {
		t.Fatalf("expected SPEAKING op 5, got %v", sp)
	}
}
