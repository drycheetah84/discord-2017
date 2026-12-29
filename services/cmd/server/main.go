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
	"syscall"
	"time"

	"discord2017/services/internal/api"
	"discord2017/services/internal/gateway"
	"discord2017/services/internal/store"
	"discord2017/services/internal/voice"
)

func main() {
	httpAddr := flag.String("http", ":8080", "REST API listen address")
	gwAddr := flag.String("gateway", ":8081", "Gateway WebSocket listen address")
	gwPublic := flag.String("gateway-url", "ws://localhost:8081", "Gateway URL advertised by GET /api/v6/gateway")
	dataFile := flag.String("data", "data/messages.json", "path to persisted message store ('' disables)")
	voiceAddr := flag.String("voice", ":8082", "Voice gateway WebSocket listen address")
	voiceUDP := flag.Int("voice-udp", 8083, "Voice UDP relay port (0 = ephemeral)")
	flag.Parse()

	st := store.NewWithData(*dataFile)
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

	sig := make(chan os.Signal, 1)
	signal.Notify(sig, os.Interrupt, syscall.SIGTERM)
	<-sig
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	_ = apiHTTP.Shutdown(ctx)
	_ = gwHTTP.Shutdown(ctx)
	_ = voiceHTTP.Shutdown(ctx)
}
