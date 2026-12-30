// Package api implements the subset of the 2017 Discord REST API (v6)
// needed to log in, fetch guilds/channels/messages, send messages and
// discover the gateway. Base URL: http://localhost:8080/api/v6
package api

import (
	"encoding/json"
	"errors"
	"net/http"
	"strconv"
	"strings"

	"discord2017/services/internal/store"
)

type Server struct {
	Store      *store.Store
	GatewayURL string
	mux        *http.ServeMux
}

func New(st *store.Store, gatewayURL string) *Server {
	s := &Server{Store: st, GatewayURL: gatewayURL}
	m := http.NewServeMux()
	m.HandleFunc("GET /api/v6/gateway", s.getGateway)
	m.HandleFunc("POST /api/v6/auth/login", s.rateLimitAuth("login", s.login))
	m.HandleFunc("POST /api/v6/auth/register", s.rateLimitAuth("register", s.register))
	m.HandleFunc("POST /api/v6/auth/logout", s.logout)
	m.HandleFunc("POST /api/v6/auth/forgot", func(w http.ResponseWriter, r *http.Request) {
		writeFieldErrors(w, http.StatusBadRequest, store.FieldErrors{"email": "Password reset email is not configured on this server."})
	})
	m.HandleFunc("GET /api/v6/users/@me", s.getMe)
	m.HandleFunc("GET /api/v6/users/@me/guilds", s.getMyGuilds)
	m.HandleFunc("GET /api/v6/users/@me/settings", s.getSettings)
	m.HandleFunc("GET /api/v6/users/@me/relationships", s.emptyArray)
	m.HandleFunc("GET /api/v6/users/@me/channels", s.getMyDMs)
	m.HandleFunc("GET /api/v6/users/@me/guilds/{guildID}/settings", s.getGuildSettings)
	m.HandleFunc("GET /api/v6/users/@me/mentions", s.emptyArray)
	m.HandleFunc("GET /api/v6/experiments", s.getExperiments)
	m.HandleFunc("GET /api/v6/voice/regions", s.getVoiceRegions)
	m.HandleFunc("GET /api/v6/voice/ice", s.getVoiceICE)
	m.HandleFunc("GET /api/v6/guilds/{guildID}", s.getGuild)
	m.HandleFunc("GET /api/v6/guilds/{guildID}/channels", s.getGuildChannels)
	m.HandleFunc("GET /api/v6/guilds/{guildID}/members", s.getGuildMembers)
	m.HandleFunc("GET /api/v6/guilds/{guildID}/members/{userID}", s.getGuildMember)
	m.HandleFunc("GET /api/v6/guilds/{guildID}/roles", s.getGuildRoles)
	m.HandleFunc("GET /api/v6/guilds/{guildID}/emojis", s.emptyArray)
	m.HandleFunc("GET /api/v6/channels/{channelID}", s.getChannel)
	m.HandleFunc("GET /api/v6/channels/{channelID}/messages", s.getMessages)
	m.HandleFunc("POST /api/v6/channels/{channelID}/messages", s.postMessage)
	m.HandleFunc("PATCH /api/v6/channels/{channelID}/messages/{messageID}", s.patchMessage)
	m.HandleFunc("DELETE /api/v6/channels/{channelID}/messages/{messageID}", s.deleteMessage)
	m.HandleFunc("POST /api/v6/channels/{channelID}/typing", s.postTyping)
	m.HandleFunc("PUT /api/v6/channels/{channelID}/messages/{messageID}/reactions/{emoji}/@me", s.putReaction)
	m.HandleFunc("GET /api/v6/channels/{channelID}/pins", s.getPins)
	m.HandleFunc("/", s.root)
	m.HandleFunc("POST /api/v6/guilds", s.createGuild)
	m.HandleFunc("POST /api/v6/guilds/{guildID}/channels", s.createGuildChannel)
	m.HandleFunc("PATCH /api/v6/guilds/{guildID}", s.patchGuild)
	m.HandleFunc("POST /api/v6/users/@me/channels", s.openDM)
	m.HandleFunc("GET /api/v6/users/{userID}", s.getUserByID)
	m.HandleFunc("GET /api/v6/channels/{channelID}/messages/search", s.searchChannelMessages)
	m.HandleFunc("PUT /api/v6/channels/{channelID}/pins/{messageID}", s.putPin)
	m.HandleFunc("DELETE /api/v6/channels/{channelID}/pins/{messageID}", s.deletePin)
	m.HandleFunc("PATCH /api/v6/users/@me/settings", s.patchSettings)
	m.HandleFunc("POST /api/v6/voice/state", s.postVoiceState)
	m.HandleFunc("POST /api/v6/channels/{channelID}/messages/{messageID}/ack", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{})
	})
	m.HandleFunc("POST /api/v6/channels/{channelID}/messages/ack", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{})
	})
	m.HandleFunc("POST /api/v6/channels/{channelID}/pins/ack", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{})
	})
	m.HandleFunc("POST /api/v6/track", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{})
	})
	m.HandleFunc("/api/", func(w http.ResponseWriter, r *http.Request) {
		writeErr(w, http.StatusNotFound, 0, "404: Not Found ("+r.URL.Path+")")
	})
	m.HandleFunc("GET /api/v2/scheduled-maintenances/upcoming.json", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{"scheduled_maintenances": []any{}})
	})
	for _, p := range []string{"/api/v2/scheduled-maintenances/active.json", "/api/v6/v2/scheduled-maintenances/active.json"} {
		m.HandleFunc("GET "+p, func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, http.StatusOK, map[string]any{"scheduled_maintenances": []any{}})
		})
	}
	for _, p := range []string{"/api/v2/incidents/unresolved.json", "/api/v6/v2/incidents/unresolved.json"} {
		m.HandleFunc("GET "+p, func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, http.StatusOK, map[string]any{"incidents": []any{}})
		})
	}
	s.mux = m
	return s
}

func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	hdr := w.Header()
	hdr.Set("Access-Control-Allow-Origin", "*")
	hdr.Set("Access-Control-Allow-Methods", "GET, POST, PUT, PATCH, DELETE, OPTIONS")
	allowHeaders := "Authorization, Content-Type, X-Super-Properties, X-Audit-Log-Reason, X-Fingerprint, X-RateLimit-Precision, X-Context-Properties, X-Requested-With"
	if reqHdrs := r.Header.Get("Access-Control-Request-Headers"); reqHdrs != "" {
		allowHeaders = allowHeaders + ", " + reqHdrs
	}
	hdr.Set("Access-Control-Allow-Headers", allowHeaders)
	hdr.Set("Access-Control-Max-Age", "86400")
	hdr.Set("Access-Control-Expose-Headers", "Content-Type, X-RateLimit-Remaining, X-RateLimit-Reset")
	hdr.Add("Vary", "Origin")
	if r.Method == http.MethodOptions {
		w.WriteHeader(http.StatusNoContent)
		return
	}
	s.mux.ServeHTTP(w, r)
}

func (s *Server) root(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, map[string]any{
		"name": "discord-2017-emulator", "api": "/api/v6", "gateway": s.GatewayURL,
	})
}

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

func writeErr(w http.ResponseWriter, status, code int, msg string) {
	writeJSON(w, status, map[string]any{"code": code, "message": msg})
}

func storeErr(w http.ResponseWriter, err error) {
	switch {
	case errors.Is(err, store.ErrNotFound):
		writeErr(w, http.StatusNotFound, 10003, "Unknown Channel")
	case errors.Is(err, store.ErrForbidden):
		writeErr(w, http.StatusForbidden, 50013, "Missing Permissions")
	default:
		writeErr(w, http.StatusInternalServerError, 0, "500: Internal Server Error")
	}
}

func (s *Server) auth(w http.ResponseWriter, r *http.Request) (*store.User, bool) {
	tok := authToken(r)
	u, ok := s.Store.UserByToken(tok)
	if !ok {
		writeErr(w, http.StatusUnauthorized, 0, "401: Unauthorized")
		return nil, false
	}
	return u, true
}

func readBody(r *http.Request, dst any) error {
	dec := json.NewDecoder(r.Body)
	return dec.Decode(dst)
}

func (s *Server) getGateway(w http.ResponseWriter, r *http.Request) {
	if s.GatewayURL == "auto" || s.GatewayURL == "" {
		writeJSON(w, http.StatusOK, map[string]any{"url": discoverGatewayURL(r)})
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"url": s.GatewayURL})
}

// discoverGatewayURL returns a gateway WS URL appropriate for how the client
// reached this server: wss://<host>/gw over HTTPS (reverse proxy / tunnel), or
// ws://<host>:gwPort for direct HTTP access.
func discoverGatewayURL(r *http.Request) string {
	proto := r.Header.Get("X-Forwarded-Proto")
	if proto == "" {
		if r.TLS != nil {
			proto = "https"
		} else {
			proto = "http"
		}
	}
	proto = strings.TrimSpace(strings.Split(proto, ",")[0])
	host := r.Host
	if fwdHost := r.Header.Get("X-Forwarded-Host"); fwdHost != "" && proto == "https" {
		host = strings.TrimSpace(strings.Split(fwdHost, ",")[0])
	}
	if proto == "https" {
		return "wss://" + host + "/gw"
	}
	switch {
	case strings.HasSuffix(host, ":18090"):
		host = strings.TrimSuffix(host, ":18090") + ":18091"
	case strings.HasSuffix(host, ":8080"):
		host = strings.TrimSuffix(host, ":8080") + ":8081"
	}
	return "ws://" + host
}

func writeFieldErrors(w http.ResponseWriter, status int, fe store.FieldErrors) {
	// March 2017 client renders errors[field] directly as a string in `( ... )`.
	body := map[string]any{
		"code":    50035,
		"message": fe.Summary(),
	}
	for k, msg := range fe {
		body[k] = msg
	}
	writeJSON(w, status, body)
}

func (s *Server) login(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Email    string `json:"email"`
		Login    string `json:"login"`
		Password string `json:"password"`
	}
	if err := readBody(r, &body); err != nil {
		writeFieldErrors(w, http.StatusBadRequest, store.FieldErrors{"email": "Invalid form body.", "password": "Invalid form body."})
		return
	}
	ident := body.Email
	if ident == "" {
		ident = body.Login
	}
	tok, user, err := s.Store.Login(ident, body.Password)
	if err != nil {
		var fe store.FieldErrors
		if errors.As(err, &fe) {
			writeFieldErrors(w, http.StatusBadRequest, fe)
			return
		}
		writeErr(w, http.StatusInternalServerError, 0, "500: Internal Server Error")
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"token": tok, "mfa_enabled": false, "mfa": false, "user": user,
	})
}

func (s *Server) register(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Email    string `json:"email"`
		Username string `json:"username"`
		Password string `json:"password"`
	}
	if err := readBody(r, &body); err != nil {
		writeFieldErrors(w, http.StatusBadRequest, store.FieldErrors{"email": "Invalid form body."})
		return
	}
	tok, user, err := s.Store.Register(body.Email, body.Username, body.Password)
	if err != nil {
		var fe store.FieldErrors
		if errors.As(err, &fe) {
			writeFieldErrors(w, http.StatusBadRequest, fe)
			return
		}
		writeErr(w, http.StatusInternalServerError, 0, "500: Internal Server Error")
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"token": tok, "mfa_enabled": false, "mfa": false, "user": user,
	})
}

func (s *Server) logout(w http.ResponseWriter, r *http.Request) {
	tok := authToken(r)
	if tok != "" {
		s.Store.Logout(tok)
	}
	w.WriteHeader(http.StatusNoContent)
}

func authToken(r *http.Request) string {
	tok := strings.TrimSpace(r.Header.Get("Authorization"))
	if strings.HasPrefix(tok, "Bearer ") {
		tok = strings.TrimSpace(strings.TrimPrefix(tok, "Bearer "))
	}
	return tok
}

func (s *Server) getMe(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	writeJSON(w, http.StatusOK, u)
}

func (s *Server) getMyGuilds(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	writeJSON(w, http.StatusOK, s.Store.GuildsForUser(u.ID))
}

func (s *Server) getUserByID(w http.ResponseWriter, r *http.Request) {
	if _, ok := s.auth(w, r); !ok {
		return
	}
	u, ok := s.Store.PublicUserByID(r.PathValue("userID"))
	if !ok {
		writeErr(w, http.StatusNotFound, 10013, "Unknown User")
		return
	}
	writeJSON(w, http.StatusOK, u)
}

func (s *Server) getMyDMs(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	writeJSON(w, http.StatusOK, s.Store.DMChannelsForUser(u.ID))
}

func (s *Server) getSettings(w http.ResponseWriter, r *http.Request) {
	if _, ok := s.auth(w, r); !ok {
		return
	}
	writeJSON(w, http.StatusOK, s.Store.UserSettings())
}

func (s *Server) getGuildSettings(w http.ResponseWriter, r *http.Request) {
	if _, ok := s.auth(w, r); !ok {
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"channel_overrides": []any{}, "muted": false, "mobile_push": true, "suppress_everyone": false,
	})
}

func (s *Server) getExperiments(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, map[string]any{})
}

func (s *Server) emptyArray(w http.ResponseWriter, r *http.Request) {
	if _, ok := s.auth(w, r); !ok {
		return
	}
	writeJSON(w, http.StatusOK, []any{})
}

func (s *Server) getVoiceRegions(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, []any{
		map[string]any{"id": "local", "name": "Local", "vip": false, "deprecated": false, "custom": false, "sample_hostname": "localhost", "sample_port": 8082},
	})
}

func (s *Server) getVoiceICE(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, map[string]any{"ice_servers": []any{}, "ttl": 86400})
}

func (s *Server) getGuild(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	g, err := s.Store.GuildForUser(u.ID, r.PathValue("guildID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, g)
}

func (s *Server) getGuildChannels(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	chs, err := s.Store.ChannelChannels(u.ID, r.PathValue("guildID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, chs)
}

func (s *Server) getGuildMembers(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.EnsureGuildAccess(u.ID, r.PathValue("guildID")); err != nil {
		storeErr(w, err)
		return
	}
	members, err := s.Store.Members(r.PathValue("guildID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	if limit, err := strconv.Atoi(r.URL.Query().Get("limit")); err == nil && limit > 0 && limit < len(members) {
		members = members[:limit]
	}
	writeJSON(w, http.StatusOK, members)
}

func (s *Server) getGuildMember(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.EnsureGuildAccess(u.ID, r.PathValue("guildID")); err != nil {
		storeErr(w, err)
		return
	}
	members, err := s.Store.Members(r.PathValue("guildID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	for _, m := range members {
		if m.User != nil && m.User.ID == r.PathValue("userID") {
			writeJSON(w, http.StatusOK, m)
			return
		}
	}
	writeErr(w, http.StatusNotFound, 10007, "Unknown Member")
}

func (s *Server) getGuildRoles(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	g, err := s.Store.GuildForUser(u.ID, r.PathValue("guildID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, g.Roles)
}

func (s *Server) getChannel(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	c, err := s.Store.ChannelForUser(u.ID, r.PathValue("channelID"))
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, c)
}

func (s *Server) getMessages(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	cid := r.PathValue("channelID")
	if _, err := s.Store.ChannelForUser(u.ID, cid); err != nil {
		storeErr(w, err)
		return
	}
	q := r.URL.Query()
	limit, _ := strconv.Atoi(q.Get("limit"))
	msgs, err := s.Store.Messages(cid, limit, q.Get("before"), q.Get("after"))
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, msgs)
}

func (s *Server) postMessage(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	cid := r.PathValue("channelID")
	var body struct {
		Content string `json:"content"`
		TTS     bool   `json:"tts"`
		Nonce   string `json:"nonce"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	if strings.TrimSpace(body.Content) == "" {
		writeErr(w, http.StatusBadRequest, 50006, "Cannot send an empty message")
		return
	}
	if len(body.Content) > 2000 {
		writeErr(w, http.StatusBadRequest, 50035, "Invalid Form Body")
		return
	}
	msg, err := s.Store.CreateMessage(cid, u.ID, body.Content, body.TTS, body.Nonce)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, msg)
}

func (s *Server) patchMessage(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	var body struct {
		Content string `json:"content"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	msg, err := s.Store.EditMessage(r.PathValue("channelID"), r.PathValue("messageID"), u.ID, body.Content)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, msg)
}

func (s *Server) deleteMessage(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.DeleteMessage(r.PathValue("channelID"), r.PathValue("messageID"), u.ID); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) postTyping(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.Typing(r.PathValue("channelID"), u.ID); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) putReaction(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if _, err := s.Store.AddReaction(r.PathValue("channelID"), r.PathValue("messageID"), u.ID, r.PathValue("emoji")); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) getPins(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	cid := r.PathValue("channelID")
	if _, err := s.Store.ChannelForUser(u.ID, cid); err != nil {
		storeErr(w, err)
		return
	}
	msgs, _ := s.Store.Messages(cid, 100, "", "")
	pins := []any{}
	for _, m := range msgs {
		if m.Pinned {
			pins = append(pins, m)
		}
	}
	writeJSON(w, http.StatusOK, pins)
}
