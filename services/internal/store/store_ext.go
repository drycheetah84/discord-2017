package store

import (
	"encoding/hex"
	"errors"
	"strings"
	"time"
)

// VoiceState tracks a connected user in a voice channel.
type VoiceState struct {
	GuildID   string
	ChannelID string // "" when disconnected
	UserID    string
	SessionID string
	Deaf      bool
	Mute      bool
	SelfDeaf  bool
	SelfMute  bool
}

func (s *Store) ensureAuxLocked() {
	if s.presences == nil {
		s.presences = map[string]string{
			"150000000000000001": "online",
			"150000000000000002": "online",
			"150000000000000003": "idle",
			"150000000000000004": "online",
		}
	}
	if s.voiceStates == nil {
		s.voiceStates = map[string]*VoiceState{}
	}
}

func presencePayload(userID, status string) map[string]any {
	if status == "" {
		status = "offline"
	}
	return map[string]any{
		"user":   map[string]any{"id": userID},
		"status": status,
		"game":   nil,
	}
}

// AllPresences returns presence objects for READY.
func (s *Store) AllPresences() []any {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.ensureAuxLocked()
	out := []any{}
	for id, st := range s.presences {
		out = append(out, presencePayload(id, st))
	}
	return out
}

func (s *Store) fillGuildExtrasLocked(g *Guild) {
	s.ensureAuxLocked()
	pres := []any{}
	vs := []any{}
	for _, m := range g.Members {
		if m.User == nil {
			continue
		}
		if st, ok := s.presences[m.User.ID]; ok {
			pres = append(pres, presencePayload(m.User.ID, st))
		}
	}
	for _, v := range s.voiceStates {
		if v.GuildID == g.ID && v.ChannelID != "" {
			vs = append(vs, voiceStatePayload(v))
		}
	}
	g.Presences = pres
	g.VoiceStates = vs
}

func voiceStatePayload(v *VoiceState) map[string]any {
	var ch any
	if v.ChannelID != "" {
		ch = v.ChannelID
	}
	return map[string]any{
		"guild_id":   v.GuildID,
		"channel_id": ch,
		"user_id":    v.UserID,
		"session_id": v.SessionID,
		"deaf":       v.Deaf,
		"mute":       v.Mute,
		"self_deaf":  v.SelfDeaf,
		"self_mute":  v.SelfMute,
		"suppress":   false,
	}
}

// SetStatus updates a user's online status and broadcasts PRESENCE_UPDATE.
func (s *Store) SetStatus(userID, status string) error {
	switch status {
	case "online", "idle", "dnd", "invisible", "offline":
	default:
		return errors.New("invalid status")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.users[userID]; !ok {
		return ErrNotFound
	}
	s.ensureAuxLocked()
	wire := status
	if status == "invisible" {
		wire = "offline"
	}
	s.presences[userID] = status
	s.persistLocked()
	s.publishLocked(Event{Type: "PRESENCE_UPDATE", Data: presencePayload(userID, wire)})
	return nil
}

// TouchOnline marks a user online without emitting a PRESENCE_UPDATE dispatch
// (used during gateway IDENTIFY before READY is built).
func (s *Store) TouchOnline(userID string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.users[userID]; !ok {
		return
	}
	s.ensureAuxLocked()
	s.presences[userID] = "online"
	s.persistLocked()
}

// MarkOffline marks a user offline when their last gateway session disconnects.
func (s *Store) MarkOffline(userID string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.users[userID]; !ok {
		return
	}
	s.ensureAuxLocked()
	if s.presences[userID] == "offline" {
		return
	}
	s.presences[userID] = "offline"
	s.persistLocked()
	s.publishLocked(Event{Type: "PRESENCE_UPDATE", Data: presencePayload(userID, "offline")})
}

// VoiceSet joins/moves/updates or leaves (channelID == "") a voice channel.
func (s *Store) VoiceSet(userID, guildID, channelID string, selfMute, selfDeaf bool) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.ensureAuxLocked()
	if _, ok := s.users[userID]; !ok {
		return ErrNotFound
	}
	if channelID == "" {
		delete(s.voiceStates, userID)
		s.publishLocked(Event{Type: "VOICE_STATE_UPDATE", Data: voiceStatePayload(&VoiceState{
			GuildID: guildID, UserID: userID, SelfMute: selfMute, SelfDeaf: selfDeaf,
		}), GuildID: guildID})
		return nil
	}
	g, ok := s.guilds[guildID]
	if !ok {
		return ErrNotFound
	}
	ch, ok := s.channels[channelID]
	if !ok || ch.GuildID != guildID {
		return ErrNotFound
	}
	_ = g
	vs := s.voiceStates[userID]
	if vs == nil {
		vs = &VoiceState{UserID: userID, SessionID: "sess-" + userID, GuildID: guildID}
		s.voiceStates[userID] = vs
	}
	vs.GuildID = guildID
	vs.ChannelID = channelID
	vs.SelfMute = selfMute
	vs.SelfDeaf = selfDeaf
	vs.Mute = selfMute
	vs.Deaf = selfDeaf
	s.publishLocked(Event{Type: "VOICE_STATE_UPDATE", Data: voiceStatePayload(vs), GuildID: guildID})
	return nil
}

// CreateGuild creates a guild with a default #general channel owned by userID.
func (s *Store) CreateGuild(ownerID, name string) (*Guild, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		name = "new server"
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	u, ok := s.users[ownerID]
	if !ok {
		return nil, ErrForbidden
	}
	gid := s.snow.Next()
	g := &Guild{
		ID: gid, Name: name, OwnerID: ownerID, Region: "local", AFKTimeout: 300,
		VerificationLevel: 0, DefaultMessageNotifications: 0, ExplicitContentFilter: 0,
		MFALevel: 0, Features: []string{}, JoinedAt: iso(time.Now()), MemberCount: 1,
		Emojis: []any{}, VoiceStates: []any{}, Presences: []any{},
		Roles: []Role{
			{ID: gid, Name: "@everyone", Color: 0, Position: 0, Permissions: 104324673},
		},
		Members: []*Member{{User: u, Roles: []string{}, JoinedAt: iso(time.Now())}},
	}
	cid := s.snow.Next()
	ch := &Channel{ID: cid, Type: ChannelGuildText, GuildID: gid, Name: slugChannel(name), Topic: "", Position: 0}
	// name general instead of guild name for clarity
	ch.Name = "general"
	g.Channels = []*Channel{ch}
	s.guilds[gid] = g
	s.guildOrder = append(s.guildOrder, gid)
	s.channels[cid] = ch
	s.messages[cid] = []*Message{}
	s.presences[ownerID] = "online"
	s.persistLocked()
	cp := cloneGuild(g)
	s.fillGuildExtrasLocked(cp)
	s.publishLocked(Event{Type: "GUILD_CREATE", Data: cp, GuildID: gid})
	return cloneGuild(g), nil
}

func slugChannel(s string) string {
	s = strings.ToLower(strings.TrimSpace(s))
	var b strings.Builder
	for _, r := range s {
		if (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') || r == '-' {
			b.WriteRune(r)
		} else if r == ' ' {
			b.WriteByte('-')
		}
	}
	if b.Len() == 0 {
		return "channel"
	}
	return b.String()
}

// CreateChannel adds a text or voice channel to a guild.
func (s *Store) CreateChannel(guildID, name string, kind int) (*Channel, error) {
	slug := slugChannel(name)
	s.mu.Lock()
	defer s.mu.Unlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return nil, ErrNotFound
	}
	if kind != ChannelGuildVoice {
		kind = ChannelGuildText
	}
	cid := s.snow.Next()
	ch := &Channel{ID: cid, Type: kind, GuildID: guildID, Name: slug, Position: len(g.Channels)}
	g.Channels = append(g.Channels, ch)
	s.channels[cid] = ch
	s.messages[cid] = []*Message{}
	s.persistLocked()
	ev := cloneChannel(ch)
	s.publishLocked(Event{Type: "CHANNEL_CREATE", Data: ev, GuildID: guildID, ChannelID: ch.ID})
	return cloneChannel(ch), nil
}

// RenameGuild updates a guild's name.
func (s *Store) RenameGuild(guildID, name string) (*Guild, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return nil, errors.New("empty name")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return nil, ErrNotFound
	}
	g.Name = name
	s.persistLocked()
	cp := cloneGuild(g)
	s.fillGuildExtrasLocked(cp)
	s.publishLocked(Event{Type: "GUILD_UPDATE", Data: cp, GuildID: guildID})
	return cp, nil
}

// OpenDM finds or creates a 1:1 DM channel strictly between userID and recipientID.
func (s *Store) OpenDM(userID, recipientID string) (*Channel, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.users[recipientID]; !ok {
		return nil, ErrNotFound
	}
	if userID == recipientID {
		return nil, ErrForbidden
	}
	for _, dm := range s.dmChannels {
		if len(dm.ParticipantIDs) != 2 {
			continue
		}
		p0, p1 := dm.ParticipantIDs[0], dm.ParticipantIDs[1]
		if (p0 == userID && p1 == recipientID) || (p0 == recipientID && p1 == userID) {
			return s.cloneChannelForViewerLocked(dm, userID), nil
		}
	}
	cid := s.snow.Next()
	dm := &Channel{
		ID: cid, Type: ChannelDM,
		Recipients:     []*User{s.users[recipientID]},
		ParticipantIDs: []string{userID, recipientID},
	}
	s.dmChannels = append(s.dmChannels, dm)
	s.channels[cid] = dm
	s.messages[cid] = []*Message{}
	s.persistLocked()
	s.publishLocked(Event{Type: "CHANNEL_CREATE", Data: cloneChannel(dm), ChannelID: dm.ID})
	return s.cloneChannelForViewerLocked(dm, userID), nil
}

// PinMessage pins or unpins a message and broadcasts MESSAGE_UPDATE.
func (s *Store) PinMessage(userID, channelID, messageID string, pin bool) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	c, ok := s.channels[channelID]
	if !ok {
		return ErrNotFound
	}
	if err := s.canAccessLocked(userID, c); err != nil {
		return err
	}
	for _, m := range s.messages[channelID] {
		if m.ID == messageID {
			m.Pinned = pin
			s.persistLocked()
			s.publishLocked(Event{Type: "MESSAGE_UPDATE", Data: cloneMessage(m), ChannelID: channelID})
			return nil
		}
	}
	return ErrNotFound
}

// SearchMessages returns messages in a channel whose content contains q (case-insensitive).
func (s *Store) SearchMessages(channelID, q string) ([]*Message, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if _, ok := s.channels[channelID]; !ok {
		return nil, ErrNotFound
	}
	q = strings.ToLower(strings.TrimSpace(q))
	out := []*Message{}
	if q == "" {
		return out, nil
	}
	list := s.messages[channelID]
	for i := len(list) - 1; i >= 0 && len(out) < 50; i-- {
		if strings.Contains(strings.ToLower(list[i].Content), q) {
			out = append(out, cloneMessage(list[i]))
		}
	}
	return out, nil
}

// PinnedMessages returns currently pinned messages in a channel.
func (s *Store) PinnedMessages(channelID string) []*Message {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := []*Message{}
	for _, m := range s.messages[channelID] {
		if m.Pinned {
			out = append(out, cloneMessage(m))
		}
	}
	return out
}

// VoiceGrant authorizes a voice gateway connection for a user/channel.
type VoiceGrant struct {
	Token     string
	UserID    string
	GuildID   string
	ChannelID string
}

// IssueVoiceToken creates a one-per-connection voice token (not persisted).
func (s *Store) IssueVoiceToken(userID, guildID, channelID string) string {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.voiceTokens == nil {
		s.voiceTokens = map[string]VoiceGrant{}
	}
	tok := "vg-" + s.snow.Next() + "-" + hex.EncodeToString([]byte(userID))[:8]
	s.voiceTokens[tok] = VoiceGrant{Token: tok, UserID: userID, GuildID: guildID, ChannelID: channelID}
	return tok
}

// ValidateVoiceToken checks a voice token against userID/serverID.
func (s *Store) ValidateVoiceToken(token, userID, guildID string) (VoiceGrant, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	g, ok := s.voiceTokens[token]
	if !ok || g.UserID != userID || g.GuildID != guildID {
		return VoiceGrant{}, false
	}
	return g, true
}
