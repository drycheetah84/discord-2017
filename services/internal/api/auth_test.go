package api_test

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/api"
	"discord2017/services/internal/gateway"
	"discord2017/services/internal/store"
)

type testEnv struct {
	st    *store.Store
	api   *httptest.Server
	gw    *httptest.Server
	gwURL string
}

func newTestEnv(t *testing.T, dataFile string) *testEnv {
	t.Helper()
	st := store.NewWithData(dataFile)
	gwSrv := gateway.New(st)
	gwTS := httptest.NewServer(gwSrv)
	gwURL := "ws" + strings.TrimPrefix(gwTS.URL, "http")
	apiTS := httptest.NewServer(api.New(st, gwURL))
	t.Cleanup(func() {
		apiTS.Close()
		gwTS.Close()
	})
	return &testEnv{st: st, api: apiTS, gw: gwTS, gwURL: gwURL}
}

func doJSON(t *testing.T, method, url, token string, body any) (int, map[string]any, []byte) {
	t.Helper()
	var rdr io.Reader
	if body != nil {
		b, _ := json.Marshal(body)
		rdr = bytes.NewReader(b)
	}
	req, err := http.NewRequest(method, url, rdr)
	if err != nil {
		t.Fatal(err)
	}
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if token != "" {
		req.Header.Set("Authorization", token)
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	raw, _ := io.ReadAll(resp.Body)
	var m map[string]any
	_ = json.Unmarshal(raw, &m)
	return resp.StatusCode, m, raw
}

func registerUser(t *testing.T, env *testEnv, email, username, password string) (string, store.User) {
	t.Helper()
	st, m, raw := doJSON(t, "POST", env.api.URL+"/api/v6/auth/register", "", map[string]any{
		"email": email, "username": username, "password": password,
	})
	if st != http.StatusOK {
		t.Fatalf("register %s failed: %d %s", email, st, raw)
	}
	tok, _ := m["token"].(string)
	ub, _ := json.Marshal(m["user"])
	var u store.User
	_ = json.Unmarshal(ub, &u)
	if tok == "" || u.ID == "" {
		t.Fatalf("bad register payload: %s", raw)
	}
	return tok, u
}

func TestAuthRegistrationValidationAndLogin(t *testing.T) {
	env := newTestEnv(t, "")

	// Validation errors must be plain strings in field keys (2017 React contract).
	st, m, _ := doJSON(t, "POST", env.api.URL+"/api/v6/auth/register", "", map[string]any{
		"email": "bad", "username": "x", "password": "short",
	})
	if st != http.StatusBadRequest {
		t.Fatalf("expected 400 for invalid form, got %d", st)
	}
	for _, k := range []string{"email", "username", "password"} {
		s, ok := m[k].(string)
		if !ok || s == "" {
			t.Fatalf("expected string error for %s, got %#v (%s)", k, m[k], m)
		}
	}

	// Valid registration + auto-join to community server.
	aliceTok, alice := registerUser(t, env, "Alice@Example.com", "Alice", "supersecret1")
	st, m, _ = doJSON(t, "GET", env.api.URL+"/api/v6/users/@me/guilds", aliceTok, nil)
	if st != 200 {
		t.Fatalf("get guilds: %d", st)
	}
	_ = m
	gst, _, raw := doJSON(t, "GET", env.api.URL+"/api/v6/users/@me", aliceTok, nil)
	if gst != 200 || strings.Contains(string(raw), "$2a$") || strings.Contains(string(raw), "password_hash") {
		t.Fatalf("user payload leaked secret or failed: %d %s", gst, raw)
	}

	// Duplicate email (case-insensitive) rejected.
	st, m, _ = doJSON(t, "POST", env.api.URL+"/api/v6/auth/register", "", map[string]any{
		"email": "alice@example.com", "username": "OtherName", "password": "supersecret1",
	})
	if st != http.StatusBadRequest {
		if _, ok := m["email"].(string); !ok {
			t.Fatalf("expected string email error on duplicate, got %v", m)
		}
		t.Fatalf("expected 400 on duplicate email, got %d %v", st, m)
	}

	// Same username with different discriminator works.
	_, alice2 := registerUser(t, env, "alice2@example.com", "alice", "supersecret2")
	if alice2.Discriminator == alice.Discriminator || alice2.ID == alice.ID {
		t.Fatalf("expected distinct discriminator and ID: %+v vs %+v", alice2, alice)
	}

	// Wrong password rejected, and fixture-token backdoor disabled in prod mode.
	st, m, _ = doJSON(t, "POST", env.api.URL+"/api/v6/auth/login", "", map[string]any{
		"email": "alice@example.com", "password": "wrong-password",
	})
	if st != http.StatusBadRequest {
		t.Fatalf("expected 400 on wrong password, got %d %v", st, m)
	}
	if s, ok := m["password"].(string); !ok || s == "" {
		t.Fatalf("expected string password error, got %v", m)
	}
	if st, _, _ = doJSON(t, "GET", env.api.URL+"/api/v6/users/@me", "fixture-token", nil); st != http.StatusUnauthorized {
		t.Fatalf("fixture-token must be rejected without dev auth, got %d", st)
	}

	// Login by email, by tag username#discriminator.
	lst, lm, _ := doJSON(t, "POST", env.api.URL+"/api/v6/auth/login", "", map[string]any{
		"email": "ALICE@example.com", "password": "supersecret1",
	})
	if lst != 200 || lm["token"] == nil || lm["token"] == "" {
		t.Fatalf("email login failed: %d %v", lst, lm)
	}
	lst, lm, _ = doJSON(t, "POST", env.api.URL+"/api/v6/auth/login", "", map[string]any{
		"email": fmt.Sprintf("%s#%s", alice2.Username, alice2.Discriminator), "password": "supersecret2",
	})
	if lst != 200 || lm["token"] == nil {
		t.Fatalf("tag login failed: %d %v", lst, lm)
	}

	// Logout revokes only that token.
	ltok := lm["token"].(string)
	if st, _, _ = doJSON(t, "POST", env.api.URL+"/api/v6/auth/logout", ltok, map[string]any{}); st != http.StatusNoContent {
		t.Fatalf("logout status %d", st)
	}
	if st, _, _ = doJSON(t, "GET", env.api.URL+"/api/v6/users/@me", ltok, nil); st != http.StatusUnauthorized {
		t.Fatalf("revoked token still accepted: %d", st)
	}
}

func TestAccountsAndTokensPersistAcrossRestart(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "messages.json")
	st1 := store.NewWithData(path)
	tok, user, err := st1.Register("persist@example.com", "persist", "longpassword99")
	if err != nil {
		t.Fatal(err)
	}
	tok2, _, err := st1.Login("persist@example.com", "longpassword99")
	if err != nil {
		t.Fatal(err)
	}

	// Simulate process restart from disk.
	st2 := store.NewWithData(path)
	u, ok := st2.UserByToken(tok)
	if !ok || u.ID != user.ID {
		t.Fatalf("token not valid after restart")
	}
	u2, ok := st2.UserByToken(tok2)
	if !ok || u2.ID != user.ID {
		t.Fatalf("second session token not valid after restart")
	}
	if _, _, err := st2.Login("persist@example.com", "longpassword99"); err != nil {
		t.Fatalf("bcrypt password hash did not survive restart: %v", err)
	}
	if _, _, err := st2.Login("persist@example.com", "wrongpassword99"); err == nil {
		t.Fatal("wrong password accepted after restart")
	}
}

func TestDMIsolationBetweenUsers(t *testing.T) {
	env := newTestEnv(t, "")
	aliceTok, alice := registerUser(t, env, "a@example.com", "AliceA", "password111")
	bobTok, bob := registerUser(t, env, "b@example.com", "BobB", "password222")
	charlieTok, _ := registerUser(t, env, "c@example.com", "CharlieC", "password333")

	// Alice opens DM with Bob.
	st, m, _ := doJSON(t, "POST", env.api.URL+"/api/v6/users/@me/channels", aliceTok, map[string]any{"recipient_id": bob.ID})
	if st != http.StatusCreated && st != http.StatusOK {
		t.Fatalf("openDM failed: %d %v", st, m)
	}
	dmID := m["id"].(string)

	// Bob sees the same DM but `recipients` is Alice, not Bob.
	_, _, raw := doJSON(t, "GET", env.api.URL+"/api/v6/users/@me/channels", bobTok, nil)
	var bobDMs []store.Channel
	_ = json.Unmarshal(raw, &bobDMs)
	found := false
	for _, d := range bobDMs {
		if d.ID == dmID {
			found = true
			if len(d.Recipients) != 1 || d.Recipients[0].ID != alice.ID {
				t.Fatalf("Bob's DM recipients wrong: %+v", d.Recipients)
			}
			if d.Recipients[0].Email != "" {
				t.Fatalf("recipient email leaked: %+v", d.Recipients[0])
			}
		}
	}
	if !found {
		t.Fatal("Bob does not see DM in his DM list")
	}

	// Alice-Bob DM does not appear for Charlie and Charlie cannot read/write it.
	_, _, raw = doJSON(t, "GET", env.api.URL+"/api/v6/users/@me/channels", charlieTok, nil)
	var charlieDMs []store.Channel
	_ = json.Unmarshal(raw, &charlieDMs)
	for _, d := range charlieDMs {
		if d.ID == dmID {
			t.Fatal("Charlie can see Alice-Bob DM in his DM list!")
		}
	}
	for _, req := range [][2]string{
		{"GET", "/api/v6/channels/" + dmID},
		{"GET", "/api/v6/channels/" + dmID + "/messages"},
		{"POST", "/api/v6/channels/" + dmID + "/messages"},
		{"POST", "/api/v6/channels/" + dmID + "/typing"},
	} {
		var body any
		if req[0] == "POST" {
			body = map[string]any{"content": "snoop"}
		}
		st, _, _ := doJSON(t, req[0], env.api.URL+req[1], charlieTok, body)
		if st != http.StatusForbidden && st != http.StatusNotFound {
			t.Fatalf("Charlie was not blocked from %s %s (status %d)", req[0], req[1], st)
		}
	}

	// Charlie opening a DM with Bob creates a separate channel, not Alice's DM.
	st, m, _ = doJSON(t, "POST", env.api.URL+"/api/v6/users/@me/channels", charlieTok, map[string]any{"recipient_id": bob.ID})
	if st != http.StatusCreated && st != http.StatusOK {
		t.Fatalf("Charlie openDM failed: %d %v", st, m)
	}
	if m["id"] == dmID {
		t.Fatal("Charlie got Alice-Bob DM channel instead of a new private channel!")
	}

	// Alice sends DM, both participants see it via REST, author email not leaked.
	st, _, raw = doJSON(t, "POST", fmt.Sprintf("%s/api/v6/channels/%s/messages", env.api.URL, dmID), aliceTok, map[string]any{"content": "secret hi bob"})
	if st != 200 || strings.Contains(string(raw), `"email"`) {
		t.Fatalf("post DM failed or leaked email: %d %s", st, raw)
	}
	_, _, raw = doJSON(t, "GET", fmt.Sprintf("%s/api/v6/channels/%s/messages", env.api.URL, dmID), bobTok, nil)
	if !strings.Contains(string(raw), "secret hi bob") {
		t.Fatalf("Bob could not read Alice's DM: %s", raw)
	}
}

type wsTestClient struct {
	c      *websocket.Conn
	events chan string
}

func wsConnectAndIdentify(t *testing.T, gwURL, token string) *wsTestClient {
	t.Helper()
	c, _, err := websocket.DefaultDialer.Dial(gwURL+"/?v=6&encoding=json", nil)
	if err != nil {
		t.Fatalf("ws dial: %v", err)
	}
	w := &wsTestClient{c: c, events: make(chan string, 256)}
	go func() {
		for {
			_, data, err := c.ReadMessage()
			if err != nil {
				close(w.events)
				return
			}
			var f struct {
				T string `json:"t"`
			}
			if json.Unmarshal(data, &f) == nil && f.T != "" {
				w.events <- f.T
			}
		}
	}()
	id, _ := json.Marshal(map[string]any{"op": 2, "d": map[string]any{"token": token}})
	if err := c.WriteMessage(websocket.TextMessage, id); err != nil {
		t.Fatalf("identify write: %v", err)
	}
	t.Cleanup(func() { _ = c.Close() })
	return w
}

func collectEventsFor(w *wsTestClient, dur time.Duration) []string {
	out := []string{}
	timer := time.NewTimer(dur)
	defer timer.Stop()
	for {
		select {
		case t, ok := <-w.events:
			if !ok {
				return out
			}
			out = append(out, t)
		case <-timer.C:
			return out
		}
	}
}

func TestGatewayFanOutIsolation(t *testing.T) {
	env := newTestEnv(t, "")
	aliceTok, _ := registerUser(t, env, "ga@example.com", "GA", "password111")
	bobTok, _ := registerUser(t, env, "gb@example.com", "GB", "password222")
	charlieTok, _ := registerUser(t, env, "gc@example.com", "GC", "password333")

	aliceWS := wsConnectAndIdentify(t, env.gwURL, aliceTok)
	bobWS := wsConnectAndIdentify(t, env.gwURL, bobTok)
	charlieWS := wsConnectAndIdentify(t, env.gwURL, charlieTok)

	// Drain READY + GUILD_CREATE initial dispatches.
	collectEventsFor(aliceWS, 300*time.Millisecond)
	collectEventsFor(bobWS, 300*time.Millisecond)
	collectEventsFor(charlieWS, 300*time.Millisecond)

	// Alice opens DM with Bob and sends a message.
	_, m, _ := doJSON(t, "POST", env.api.URL+"/api/v6/users/@me/channels", aliceTok, map[string]any{"recipient_id": mustUserID(t, env, bobTok)})
	dmID := m["id"].(string)
	collectEventsFor(aliceWS, 200*time.Millisecond)
	collectEventsFor(bobWS, 200*time.Millisecond)
	collectEventsFor(charlieWS, 200*time.Millisecond)

	doJSON(t, "POST", env.api.URL+"/api/v6/channels/"+dmID+"/messages", aliceTok, map[string]any{"content": "dm hello"})
	if !contains(collectEventsFor(aliceWS, 500*time.Millisecond), "MESSAGE_CREATE") {
		t.Fatal("Alice did not receive her DM MESSAGE_CREATE")
	}
	if !contains(collectEventsFor(bobWS, 500*time.Millisecond), "MESSAGE_CREATE") {
		t.Fatal("Bob did not receive Alice's DM MESSAGE_CREATE")
	}
	if contains(collectEventsFor(charlieWS, 400*time.Millisecond), "MESSAGE_CREATE") {
		t.Fatal("LEAK: Charlie received MESSAGE_CREATE for Alice-Bob DM over gateway!")
	}

	// Charlie creates a private guild: Alice and Bob must NOT get GUILD_CREATE or access it.
	st, g, _ := doJSON(t, "POST", env.api.URL+"/api/v6/guilds", charlieTok, map[string]any{"name": "Charlie Private Club"})
	if st != http.StatusCreated {
		t.Fatalf("createGuild failed: %d %v", st, g)
	}
	gid := g["id"].(string)
	if contains(collectEventsFor(aliceWS, 400*time.Millisecond), "GUILD_CREATE") {
		t.Fatal("LEAK: Alice received GUILD_CREATE for Charlie's private guild!")
	}
	if contains(collectEventsFor(bobWS, 300*time.Millisecond), "GUILD_CREATE") {
		t.Fatal("LEAK: Bob received GUILD_CREATE for Charlie's private guild!")
	}
	// Non-member REST access to Charlie's guild is forbidden.
	for _, p := range []string{"/api/v6/guilds/" + gid, "/api/v6/guilds/" + gid + "/channels", "/api/v6/guilds/" + gid + "/members"} {
		st, _, _ := doJSON(t, "GET", env.api.URL+p, aliceTok, nil)
		if st != http.StatusForbidden && st != http.StatusNotFound {
			t.Fatalf("Alice accessed Charlie's private guild route %s (%d)", p, st)
		}
	}
	// Ensure a brand new guild (not auto-join guild) only dispatches to its own members on messages.
	channelsResp, _, raw := doJSON(t, "GET", env.api.URL+"/api/v6/guilds/"+gid+"/channels", charlieTok, nil)
	_ = channelsResp
	var chans []store.Channel
	_ = json.Unmarshal(raw, &chans)
	collectEventsFor(charlieWS, 200*time.Millisecond)
	collectEventsFor(aliceWS, 100*time.Millisecond)
	if len(chans) > 0 {
		doJSON(t, "POST", env.api.URL+"/api/v6/channels/"+chans[0].ID+"/messages", charlieTok, map[string]any{"content": "secret guild msg"})
		if contains(collectEventsFor(aliceWS, 400*time.Millisecond), "MESSAGE_CREATE") {
			t.Fatal("LEAK: Alice received MESSAGE_CREATE for Charlie's private guild channel!")
		}
	}
}

func mustUserID(t *testing.T, env *testEnv, token string) string {
	t.Helper()
	st, m, raw := doJSON(t, "GET", env.api.URL+"/api/v6/users/@me", token, nil)
	if st != 200 {
		t.Fatalf("/users/@me failed: %s", raw)
	}
	id, _ := m["id"].(string)
	return id
}

func contains(list []string, want string) bool {
	for _, s := range list {
		if s == want {
			return true
		}
	}
	return false
}

func TestAuthRateLimit(t *testing.T) {
	env := newTestEnv(t, "")
	var saw429 bool
	for i := 0; i < 35; i++ {
		st, _, _ := doJSON(t, "POST", env.api.URL+"/api/v6/auth/login", "", map[string]any{
			"email": fmt.Sprintf("nobody%d@example.com", i), "password": "badpassword",
		})
		if st == http.StatusTooManyRequests {
			saw429 = true
			break
		}
	}
	if !saw429 {
		t.Fatal("expected 429 after repeated bad login attempts")
	}
}
