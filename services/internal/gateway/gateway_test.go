package gateway_test

import (
	"bytes"
	"compress/zlib"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/api"
	"discord2017/services/internal/gateway"
	"discord2017/services/internal/protocol"
	"discord2017/services/internal/store"
)

type frame struct {
	Op int             `json:"op"`
	T  string          `json:"t"`
	S  int64           `json:"s"`
	D  json.RawMessage `json:"d"`
}

type env struct {
	store  *store.Store
	api    *httptest.Server
	gw     *httptest.Server
	token  string
	userID string
}

func setup(t *testing.T) *env {
	t.Helper()
	st := store.New()
	gwSrv := gateway.New(st)
	gwTS := httptest.NewServer(gwSrv)
	apiTS := httptest.NewServer(api.New(st, "ws"+strings.TrimPrefix(gwTS.URL, "http")))
	t.Cleanup(func() { apiTS.Close(); gwTS.Close() })

	resp, err := http.Post(apiTS.URL+"/api/v6/auth/register", "application/json", strings.NewReader(`{"email":"alice@example.com","username":"alice","password":"correct-horse-battery"}`))
	if err != nil {
		t.Fatalf("register: %v", err)
	}
	defer resp.Body.Close()
	var out struct {
		Token string      `json:"token"`
		User  *store.User `json:"user"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		t.Fatalf("decode register: %v", err)
	}
	if out.Token == "" || out.User == nil || out.User.Username != "alice" {
		t.Fatalf("bad register response: %+v", out)
	}
	e := &env{store: st, api: apiTS, gw: gwTS, token: out.Token, userID: out.User.ID}
	return e
}

func (e *env) wsURL(enc string, compress bool) string {
	u := "ws" + strings.TrimPrefix(e.gw.URL, "http") + "/?v=6&encoding=" + enc
	if compress {
		u += "&compress=zlib-stream"
	}
	return u
}

func (e *env) postMessage(t *testing.T, channelID, content string) *store.Message {
	t.Helper()
	req, _ := http.NewRequest(http.MethodPost, e.api.URL+"/api/v6/channels/"+channelID+"/messages", strings.NewReader(`{"content":`+mustJSON(content)+`,"nonce":"nonce-1"}`))
	req.Header.Set("Authorization", e.token)
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatalf("post message: %v", err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		b, _ := io.ReadAll(resp.Body)
		t.Fatalf("post message status=%d body=%s", resp.StatusCode, b)
	}
	var m store.Message
	if err := json.NewDecoder(resp.Body).Decode(&m); err != nil {
		t.Fatalf("decode message: %v", err)
	}
	return &m
}

func mustJSON(v any) string {
	b, _ := json.Marshal(v)
	return string(b)
}

func readJSONFrame(t *testing.T, c *websocket.Conn) frame {
	t.Helper()
	_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
	_, data, err := c.ReadMessage()
	if err != nil {
		t.Fatalf("read gateway frame: %v", err)
	}
	var f frame
	if err := json.Unmarshal(data, &f); err != nil {
		t.Fatalf("decode gateway frame %q: %v", data, err)
	}
	return f
}

func identifyFrame(t *testing.T, token string) []byte {
	b, err := json.Marshal(map[string]any{
		"op": 2,
		"d": map[string]any{
			"token": token,
			"properties": map[string]any{
				"$os": "Windows", "$browser": "Discord Client", "$device": "desktop", "$referrer": "",
			},
			"compress":        false,
			"large_threshold": 250,
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func TestGatewayJSONIdentifyHeartbeatAndDispatch(t *testing.T) {
	e := setup(t)
	c, _, err := websocket.DefaultDialer.Dial(e.wsURL("json", false), nil)
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	defer c.Close()

	hello := readJSONFrame(t, c)
	if hello.Op != 10 {
		t.Fatalf("expected HELLO, got %+v", hello)
	}
	var helloD struct {
		HeartbeatInterval int `json:"heartbeat_interval"`
	}
	_ = json.Unmarshal(hello.D, &helloD)
	if helloD.HeartbeatInterval != gateway.HeartbeatMillis {
		t.Fatalf("heartbeat_interval=%d", helloD.HeartbeatInterval)
	}

	if err := c.WriteMessage(websocket.TextMessage, identifyFrame(t, e.token)); err != nil {
		t.Fatal(err)
	}
	ready := readJSONFrame(t, c)
	if ready.Op != 0 || ready.T != "READY" || ready.S != 1 {
		t.Fatalf("expected READY dispatch, got %+v", ready)
	}
	var readyD struct {
		V           int               `json:"v"`
		SessionID   string            `json:"session_id"`
		Guilds      []json.RawMessage `json:"guilds"`
		User        store.User        `json:"user"`
		PrivateChan []json.RawMessage `json:"private_channels"`
	}
	if err := json.Unmarshal(ready.D, &readyD); err != nil {
		t.Fatalf("ready decode: %v (raw=%s)", err, ready.D)
	}
	if readyD.V != 6 || readyD.SessionID == "" || readyD.User.ID != e.userID || len(readyD.Guilds) != 1 {
		t.Fatalf("unexpected READY: %s", ready.D)
	}

	gc1 := readJSONFrame(t, c)
	if gc1.T != "GUILD_CREATE" || gc1.S != 2 {
		t.Fatalf("expected GUILD_CREATE seq 2, got %+v", gc1)
	}
	var guild map[string]any
	_ = json.Unmarshal(gc1.D, &guild)
	if guild["name"] != "Discord 2017" {
		t.Fatalf("guild=%v", guild["name"])
	}
	if chs, _ := guild["channels"].([]any); len(chs) != 4 {
		t.Fatalf("guild channels=%d", len(chs))
	}

	// Heartbeat -> ACK
	if err := c.WriteMessage(websocket.TextMessage, []byte(`{"op":1,"d":3}`)); err != nil {
		t.Fatal(err)
	}
	ack := readJSONFrame(t, c)
	if ack.Op != 11 {
		t.Fatalf("expected HEARTBEAT_ACK, got %+v", ack)
	}

	// REST POST -> MESSAGE_CREATE dispatch
	msg := e.postMessage(t, "170000000000000001", "hello from the integration test")
	ev := readJSONFrame(t, c)
	if ev.Op != 0 || ev.T != "MESSAGE_CREATE" {
		t.Fatalf("expected MESSAGE_CREATE, got %+v", ev)
	}
	var got store.Message
	if err := json.Unmarshal(ev.D, &got); err != nil {
		t.Fatal(err)
	}
	if got.ID != msg.ID || got.Content != "hello from the integration test" || got.Author == nil || got.Author.ID != e.userID {
		t.Fatalf("unexpected message event: %+v", got)
	}
	if got.Nonce != "nonce-1" || msg.Nonce != "nonce-1" {
		t.Fatalf("nonce must round-trip for optimistic message dedup: rest=%q gw=%q", msg.Nonce, got.Nonce)
	}
	if ev.S != 3 {
		t.Fatalf("expected seq 3, got %d", ev.S)
	}

	// REST GET returns newest first
	req, _ := http.NewRequest(http.MethodGet, e.api.URL+"/api/v6/channels/170000000000000001/messages?limit=2", nil)
	req.Header.Set("Authorization", e.token)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var msgs []store.Message
	_ = json.NewDecoder(resp.Body).Decode(&msgs)
	if len(msgs) != 2 || msgs[0].ID != msg.ID {
		t.Fatalf("GET messages: %+v", msgs)
	}
}

func TestGatewayETFIdentify(t *testing.T) {
	e := setup(t)
	c, _, err := websocket.DefaultDialer.Dial(e.wsURL("etf", false), nil)
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	defer c.Close()

	readETF := func() map[string]any {
		_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
		mt, data, err := c.ReadMessage()
		if err != nil {
			t.Fatalf("read etf: %v", err)
		}
		if mt != websocket.BinaryMessage {
			t.Fatalf("expected binary frame, got %d", mt)
		}
		v, err := protocol.DecodeETF(data)
		if err != nil {
			t.Fatalf("decode etf: %v", err)
		}
		return v.(map[string]any)
	}
	hello := readETF()
	if op, _ := protocol.GetInt(hello["op"]); op != 10 {
		t.Fatalf("expected HELLO etf, got %v", hello)
	}

	// Build IDENTIFY in ETF (erlang map with atom keys, binary values).
	ident, err := protocol.EncodeETF(map[string]any{
		"op": int64(2),
		"d": map[string]any{
			"token": e.token,
			"properties": map[string]any{
				"$os": "Windows", "$browser": "Discord Client", "$device": "desktop",
			},
			"compress":        false,
			"large_threshold": int64(250),
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	if err := c.WriteMessage(websocket.BinaryMessage, ident); err != nil {
		t.Fatal(err)
	}
	ready := readETF()
	if protocol.KeyString(ready["t"]) != "READY" {
		t.Fatalf("expected READY etf, got %v", ready)
	}
	seq, _ := protocol.GetInt(ready["s"])
	if seq != 1 {
		t.Fatalf("expected seq 1, got %d", seq)
	}
	d := ready["d"].(map[string]any)
	if v, _ := protocol.GetInt(d["v"]); v != 6 {
		t.Fatalf("ready v=%v", d["v"])
	}
	if user, ok := d["user"].(map[string]any); !ok || protocol.KeyString(user["username"]) != "alice" {
		t.Fatalf("ready user=%v", d["user"])
	}
	_ = readETF() // GUILD_CREATE
}

// wsStreamReader adapts websocket messages to an io.Reader for a continuous zlib stream.
type wsStreamReader struct {
	c *websocket.Conn
	r io.Reader
}

func (w *wsStreamReader) Read(p []byte) (int, error) {
	for {
		if w.r == nil {
			_, r, err := w.c.NextReader()
			if err != nil {
				return 0, err
			}
			w.r = r
		}
		n, err := w.r.Read(p)
		if err == io.EOF {
			w.r = nil
			if n > 0 {
				return n, nil
			}
			continue
		}
		return n, err
	}
}

func TestGatewayJSONZlibStream(t *testing.T) {
	e := setup(t)
	c, _, err := websocket.DefaultDialer.Dial(e.wsURL("json", true), nil)
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	defer c.Close()

	_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
	zr, err := zlib.NewReader(&wsStreamReader{c: c})
	if err != nil {
		t.Fatalf("zlib reader: %v", err)
	}
	dec := json.NewDecoder(zr)
	var f frame

	if err := dec.Decode(&f); err != nil {
		t.Fatalf("decode hello: %v", err)
	}
	if f.Op != 10 {
		t.Fatalf("expected HELLO, got %+v", f)
	}
	if err := c.WriteMessage(websocket.TextMessage, identifyFrame(t, e.token)); err != nil {
		t.Fatal(err)
	}
	if err := dec.Decode(&f); err != nil {
		t.Fatalf("decode ready: %v", err)
	}
	if f.T != "READY" {
		t.Fatalf("expected READY, got %+v", f)
	}
	if err := dec.Decode(&f); err != nil {
		t.Fatalf("decode guild create: %v", err)
	}
	if f.T != "GUILD_CREATE" {
		t.Fatalf("expected GUILD_CREATE, got %+v", f)
	}
	if !bytes.Contains(f.D, []byte(`"name":"Discord 2017"`)) {
		t.Fatalf("unexpected guild payload: %s", f.D)
	}
}

func TestGatewayRejectsBadToken(t *testing.T) {
	e := setup(t)
	c, _, err := websocket.DefaultDialer.Dial(e.wsURL("json", false), nil)
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	defer c.Close()
	_ = readJSONFrame(t, c) // HELLO
	if err := c.WriteMessage(websocket.TextMessage, identifyFrame(t, "not-a-token")); err != nil {
		t.Fatal(err)
	}
	_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
	_, _, err = c.ReadMessage()
	if err == nil {
		t.Fatal("expected close error for invalid token")
	}
	if !websocket.IsCloseError(err, 4004) {
		t.Fatalf("expected close 4004, got %v", err)
	}
}
