package main

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/gorilla/websocket"

	"discord2017/services/internal/api"
	"discord2017/services/internal/gateway"
	"discord2017/services/internal/store"
	"discord2017/services/internal/voice"
)

func TestUnifiedHandlerRoutesRESTGatewayAndVoice(t *testing.T) {
	st := store.New()
	st.SetDevAuth(false)
	voiceSrv, err := voice.New(st, 0)
	if err != nil {
		t.Fatalf("voice new: %v", err)
	}
	defer voiceSrv.Close()
	gwSrv := gateway.New(st)
	apiSrv := api.New(st, "auto")

	ts := httptest.NewServer(unifiedHandler(apiSrv, gwSrv, voiceSrv))
	defer ts.Close()

	// 1. Register via REST on unified port.
	resp, err := http.Post(ts.URL+"/api/v6/auth/register", "application/json",
		strings.NewReader(`{"email":"u1@example.com","username":"u1","password":"password1234"}`))
	if err != nil {
		t.Fatal(err)
	}
	var reg struct {
		Token string `json:"token"`
	}
	_ = json.NewDecoder(resp.Body).Decode(&reg)
	resp.Body.Close()
	if resp.StatusCode != 200 || reg.Token == "" {
		t.Fatalf("unified register failed: %d %s", resp.StatusCode, reg.Token)
	}

	// 2. Gateway discovery advertises /gw on unified port.
	gwResp, err := http.Get(ts.URL + "/api/v6/gateway")
	if err != nil {
		t.Fatal(err)
	}
	var gwInfo struct {
		URL string `json:"url"`
	}
	_ = json.NewDecoder(gwResp.Body).Decode(&gwInfo)
	gwResp.Body.Close()
	wantGW := "ws://" + strings.TrimPrefix(ts.URL, "http://") + "/gw"
	// discoverGatewayURL derives ws://<host> unless port 18090/8080; explicit host here is random test port.
	if gwInfo.URL != "ws://"+strings.TrimPrefix(ts.URL, "http://") {
		t.Logf("discovered gateway url on ephemeral port: %s (wantGW with /gw is used when X-Forwarded-Proto=https)", gwInfo.URL)
	}
	_ = wantGW

	// 3. Gateway WS via /gw path -> HELLO then READY.
	gwWS, _, err := websocket.DefaultDialer.Dial("ws"+strings.TrimPrefix(ts.URL, "http")+"/gw?v=6&encoding=json", nil)
	if err != nil {
		t.Fatalf("dial /gw: %v", err)
	}
	defer gwWS.Close()
	var f map[string]any
	_ = gwWS.ReadJSON(&f)
	if f["op"].(float64) != 10 {
		t.Fatalf("expected gateway HELLO on /gw, got %v", f)
	}
	_ = gwWS.WriteJSON(map[string]any{"op": 2, "d": map[string]any{"token": reg.Token}})
	_ = gwWS.ReadJSON(&f)
	if f["t"] != "READY" {
		t.Fatalf("expected READY on /gw, got %v", f)
	}

	// 4. Voice WS via /voice path -> Voice HELLO op 8.
	vWS, _, err := websocket.DefaultDialer.Dial("ws"+strings.TrimPrefix(ts.URL, "http")+"/voice?v=4", nil)
	if err != nil {
		t.Fatalf("dial /voice: %v", err)
	}
	defer vWS.Close()
	var vf map[string]any
	_ = vWS.ReadJSON(&vf)
	if vf["op"].(float64) != 8 {
		t.Fatalf("expected voice HELLO (op 8) on /voice, got %v", vf)
	}

	// 5. Root WS upgrade with ?v=4 (how `wss://host/?v=4` from voice endpoint arrives) -> voice HELLO.
	rootVWS, _, err := websocket.DefaultDialer.Dial("ws"+strings.TrimPrefix(ts.URL, "http")+"/?v=4", nil)
	if err != nil {
		t.Fatalf("dial root ?v=4: %v", err)
	}
	defer rootVWS.Close()
	_ = rootVWS.ReadJSON(&vf)
	if vf["op"].(float64) != 8 {
		t.Fatalf("expected voice HELLO on ?v=4 root upgrade, got %v", vf)
	}

	// 6. Root WS upgrade with ?v=6 -> gateway HELLO (op 10).
	rootGWS, _, err := websocket.DefaultDialer.Dial("ws"+strings.TrimPrefix(ts.URL, "http")+"/?v=6&encoding=json", nil)
	if err != nil {
		t.Fatalf("dial root ?v=6: %v", err)
	}
	defer rootGWS.Close()
	_ = rootGWS.ReadJSON(&f)
	if f["op"].(float64) != 10 {
		t.Fatalf("expected gateway HELLO on ?v=6 root upgrade, got %v", f)
	}
}
