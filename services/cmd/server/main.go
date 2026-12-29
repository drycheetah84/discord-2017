// Command server runs the 2017 Discord emulator backend:
// REST API v6 (default :8080) and Gateway v6 (default :8081).
package main

import (
	"context"
	"errors"
	"flag"
	"log"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"discord2017/services/internal/api"
	"discord2017/services/internal/gateway"
	"discord2017/services/internal/store"
	"discord2017/services/internal/voice"
)

// unifiedHandler serves REST, Gateway WS, and Voice WS on one HTTP listener so a
// single TLS reverse proxy / tunnel hostname fronts everything.
//   - /api/...            -> REST API
//   - /gw or /gw/...      -> Gateway WebSocket (upgrade or normal)
//   - /voice or /voice/...-> Voice WebSocket
//   - other WS upgrades   -> v=4 goes to Voice, anything else to Gateway
//   - everything else     -> REST API
func unifiedHandler(apiH, gwH, voiceH http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		p := r.URL.Path
		switch {
		case p == "/gw" || strings.HasPrefix(p, "/gw/"):
			gwH.ServeHTTP(w, r)
			return
		case p == "/voice" || strings.HasPrefix(p, "/voice/") || strings.HasPrefix(p, "/voice-ws"):
			voiceH.ServeHTTP(w, r)
			return
		}
		if strings.EqualFold(r.Header.Get("Upgrade"), "websocket") {
			if strings.HasPrefix(r.URL.Query().Get("v"), "4") {
				voiceH.ServeHTTP(w, r)
			} else {
				gwH.ServeHTTP(w, r)
			}
			return
		}
		apiH.ServeHTTP(w, r)
	})
}

func main() {
	httpAddr := flag.String("http", ":8080", "REST API listen address")
	gwAddr := flag.String("gateway", ":8081", "Gateway WebSocket listen address")
	gwPublic := flag.String("gateway-url", "auto", "Gateway URL advertised by GET /api/v6/gateway ('auto' derives from request scheme/host)")
	unifiedAddr := flag.String("unified", "", "Optional extra single-port listener for REST + Gateway WS (/gw) + Voice WS (/voice)")
	dataFile := flag.String("data", "data/messages.json", "path to persisted message store ('' disables)")
	voiceAddr := flag.String("voice", ":8082", "Voice gateway WebSocket listen address")
	voiceUDP := flag.Int("voice-udp", 8083, "Voice UDP relay port (0 = ephemeral)")
	devAuth := flag.Bool("dev-auth", os.Getenv("DISCORD2017_DEV_AUTH") == "1", "Allow legacy fixture-token auth (local dev only, NEVER on prod)")
	autoJoin := flag.String("auto-join", "160000000000000001", "Guild ID new accounts auto-join on registration ('' disables)")
	flag.Parse()

	st := store.NewWithData(*dataFile)
	st.SetDevAuth(*devAuth)
	st.SetAutoJoinGuild(*autoJoin)
	apiSrv := api.New(st, *gwPublic)
	gwSrv := gateway.New(st)
	voiceSrv, err := voice.New(st, *voiceUDP)
	if err != nil {
		log.Fatalf("voice: %v", err)
	}
	defer voiceSrv.Close()

	apiHTTP := &http.Server{Addr: *httpAddr, Handler: apiSrv, ReadHeaderTimeout: 10 * time.Second}
	gwHTTP := &http.Server{Addr: *gwAddr, Handler: gwSrv, ReadHeaderTimeout: 10 * time.Second}
	voiceHTTP := &http.Server{Addr: *voiceAddr, Handler: voiceSrv, ReadHeaderTimeout: 10 * time.Second}
	var unifiedHTTP *http.Server
	if *unifiedAddr != "" {
		unifiedHTTP = &http.Server{
			Addr: *unifiedAddr, Handler: unifiedHandler(apiSrv, gwSrv, voiceSrv),
			ReadHeaderTimeout: 10 * time.Second,
		}
	}

	go func() {
		log.Printf("REST API listening on http://localhost%s/api/v6", *httpAddr)
		if err := apiHTTP.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			log.Fatalf("api: %v", err)
		}
	}()
	go func() {
		log.Printf("Gateway listening on ws://localhost%s/?v=6&encoding=json|etf&compress=zlib-stream", *gwAddr)
		if err := gwHTTP.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			log.Fatalf("gateway: %v", err)
		}
	}()

	go func() {
		log.Printf("Voice gateway listening on ws://localhost%s/?v=4 (UDP :%d)", *voiceAddr, voiceSrv.UDPPort())
		if err := voiceHTTP.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			log.Printf("voice ws: %v", err)
		}
	}()

	if unifiedHTTP != nil {
		go func() {
			log.Printf("Unified endpoint listening on http://localhost%s (REST /api, Gateway /gw, Voice /voice)", *unifiedAddr)
			if err := unifiedHTTP.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
				log.Printf("unified: %v", err)
			}
		}()
	}

	sig := make(chan os.Signal, 1)
	signal.Notify(sig, os.Interrupt, syscall.SIGTERM)
	<-sig
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	_ = apiHTTP.Shutdown(ctx)
	_ = gwHTTP.Shutdown(ctx)
	_ = voiceHTTP.Shutdown(ctx)
	if unifiedHTTP != nil {
		_ = unifiedHTTP.Shutdown(ctx)
	}
}
