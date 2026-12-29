package api

import (
	"net/http"
	"net/url"
	"strings"
)

func (s *Server) createGuild(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	var body struct {
		Name string `json:"name"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	g, err := s.Store.CreateGuild(u.ID, body.Name)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, g)
}

func (s *Server) createGuildChannel(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.EnsureGuildAccess(u.ID, r.PathValue("guildID")); err != nil {
		storeErr(w, err)
		return
	}
	var body struct {
		Name string `json:"name"`
		Type int    `json:"type"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	ch, err := s.Store.CreateChannel(r.PathValue("guildID"), body.Name, body.Type)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, ch)
}

func (s *Server) patchGuild(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.EnsureGuildAccess(u.ID, r.PathValue("guildID")); err != nil {
		storeErr(w, err)
		return
	}
	var body struct {
		Name string `json:"name"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	g, err := s.Store.RenameGuild(r.PathValue("guildID"), body.Name)
	if err != nil {
		storeErr(w, err)
		return
	}
	_ = u
	writeJSON(w, http.StatusOK, g)
}

func (s *Server) openDM(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	var body struct {
		RecipientID string `json:"recipient_id"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	dm, err := s.Store.OpenDM(u.ID, body.RecipientID)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, dm)
}

func (s *Server) searchChannelMessages(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	cid := r.PathValue("channelID")
	if _, err := s.Store.ChannelForUser(u.ID, cid); err != nil {
		storeErr(w, err)
		return
	}
	q := r.URL.Query().Get("content")
	if q == "" {
		if unesc, err := url.QueryUnescape(r.URL.RawQuery); err == nil {
			q = strings.TrimPrefix(unesc, "content=")
		}
	}
	msgs, err := s.Store.SearchMessages(cid, q)
	if err != nil {
		storeErr(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"messages": msgs, "total_results": len(msgs)})
}

func (s *Server) putPin(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.PinMessage(u.ID, r.PathValue("channelID"), r.PathValue("messageID"), true); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) deletePin(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	if err := s.Store.PinMessage(u.ID, r.PathValue("channelID"), r.PathValue("messageID"), false); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) patchSettings(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	var body struct {
		Status string `json:"status"`
	}
	_ = readBody(r, &body)
	if body.Status != "" {
		if err := s.Store.SetStatus(u.ID, body.Status); err != nil {
			writeErr(w, http.StatusBadRequest, 0, "Invalid status")
			return
		}
	}
	st := s.Store.UserSettings()
	if body.Status != "" {
		st["status"] = body.Status
	}
	writeJSON(w, http.StatusOK, st)
}

func (s *Server) postVoiceState(w http.ResponseWriter, r *http.Request) {
	u, ok := s.auth(w, r)
	if !ok {
		return
	}
	var body struct {
		GuildID   string  `json:"guild_id"`
		ChannelID *string `json:"channel_id"`
		SelfMute  bool    `json:"self_mute"`
		SelfDeaf  bool    `json:"self_deaf"`
	}
	if err := readBody(r, &body); err != nil {
		writeErr(w, http.StatusBadRequest, 50109, "The request body contains invalid JSON.")
		return
	}
	ch := ""
	if body.ChannelID != nil {
		ch = *body.ChannelID
	}
	if err := s.Store.VoiceSet(u.ID, body.GuildID, ch, body.SelfMute, body.SelfDeaf); err != nil {
		storeErr(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}
