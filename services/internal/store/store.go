// Package store is the in-memory 2017-era Discord backend state:
// users, tokens, guilds, channels and messages, plus a tiny pub/sub hub
// used by the gateway to push DISPATCH events.
package store

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"sync"
	"time"
)

const discordEpoch = 1420070400000

// Channel types (2017).
const (
	ChannelGuildText     = 0
	ChannelDM            = 1
	ChannelGuildVoice    = 2
	ChannelGroupDM       = 3
	ChannelGuildCategory = 4
)

// Message types (2017).
const (
	MessageDefault           = 0
	MessageRecipientAdd      = 1
	MessageRecipientRemove   = 2
	MessageCall              = 3
	MessageChannelNameChange = 4
	MessageChannelIconChange = 5
	MessageChannelPinned     = 6
	MessageGuildMemberJoin   = 7
)

var (
	ErrNotFound  = errors.New("not found")
	ErrForbidden = errors.New("forbidden")
)

// Snowflake generates Discord-style 64-bit IDs.
type Snowflake struct {
	mu     sync.Mutex
	lastMS int64
	seq    int64
}

func (s *Snowflake) Next() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	ms := time.Now().UnixMilli() - discordEpoch
	if ms < s.lastMS {
		ms = s.lastMS
	}
	if ms == s.lastMS {
		s.seq = (s.seq + 1) & 0xfff
		if s.seq == 0 {
			ms++
			s.lastMS = ms
		}
	} else {
		s.lastMS = ms
		s.seq = 0
	}
	return formatInt((ms << 22) | (1 << 17) | s.seq)
}

func formatInt(v int64) string {
	if v == 0 {
		return "0"
	}
	neg := v < 0
	var buf [20]byte
	i := len(buf)
	u := uint64(v)
	if neg {
		u = uint64(-v)
	}
	for u > 0 {
		i--
		buf[i] = byte('0' + u%10)
		u /= 10
	}
	if neg {
		i--
		buf[i] = '-'
	}
	return string(buf[i:])
}

func iso(t time.Time) string { return t.UTC().Format("2006-01-02T15:04:05.000000+00:00") }

type User struct {
	ID            string  `json:"id"`
	Username      string  `json:"username"`
	Discriminator string  `json:"discriminator"`
	Avatar        *string `json:"avatar"`
	Bot           bool    `json:"bot,omitempty"`
	Email         string  `json:"email,omitempty"`
	Verified      bool    `json:"verified,omitempty"`
	MFAEnabled    bool    `json:"mfa_enabled,omitempty"`
}

type Overwrite struct {
	ID    string `json:"id"`
	Type  string `json:"type"`
	Allow int64  `json:"allow"`
	Deny  int64  `json:"deny"`
}

type Channel struct {
	ID                   string      `json:"id"`
	Type                 int         `json:"type"`
	GuildID              string      `json:"guild_id,omitempty"`
	Name                 string      `json:"name,omitempty"`
	Topic                string      `json:"topic,omitempty"`
	Position             int         `json:"position"`
	NSFW                 bool        `json:"nsfw,omitempty"`
	LastMessageID        string      `json:"last_message_id,omitempty"`
	PermissionOverwrites []Overwrite `json:"permission_overwrites,omitempty"`
	Recipients           []*User     `json:"recipients,omitempty"`
	OwnerID              string      `json:"owner_id,omitempty"`
	ParticipantIDs       []string    `json:"-"`
}

type Role struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	Color       int    `json:"color"`
	Hoist       bool   `json:"hoist"`
	Position    int    `json:"position"`
	Permissions int64  `json:"permissions"`
	Managed     bool   `json:"managed"`
	Mentionable bool   `json:"mentionable"`
}

type Member struct {
	User     *User    `json:"user,omitempty"`
	Nick     string   `json:"nick,omitempty"`
	Roles    []string `json:"roles"`
	JoinedAt string   `json:"joined_at"`
	Deaf     bool     `json:"deaf"`
	Mute     bool     `json:"mute"`
}

type Guild struct {
	ID                          string     `json:"id"`
	Name                        string     `json:"name"`
	Icon                        *string    `json:"icon"`
	Splash                      *string    `json:"splash"`
	OwnerID                     string     `json:"owner_id"`
	Region                      string     `json:"region"`
	AFKChannelID                *string    `json:"afk_channel_id"`
	AFKTimeout                  int        `json:"afk_timeout"`
	EmbedChannelID              *string    `json:"embed_channel_id"`
	VerificationLevel           int        `json:"verification_level"`
	DefaultMessageNotifications int        `json:"default_message_notifications"`
	ExplicitContentFilter       int        `json:"explicit_content_filter"`
	Roles                       []Role     `json:"roles"`
	Emojis                      []any      `json:"emojis"`
	Features                    []string   `json:"features"`
	MFALevel                    int        `json:"mfa_level"`
	JoinedAt                    string     `json:"joined_at,omitempty"`
	Large                       bool       `json:"large,omitempty"`
	Unavailable                 bool       `json:"unavailable,omitempty"`
	MemberCount                 int        `json:"member_count,omitempty"`
	VoiceStates                 []any      `json:"voice_states"`
	Members                     []*Member  `json:"members"`
	Channels                    []*Channel `json:"channels"`
	Presences                   []any      `json:"presences"`
}

// GuildSummary is the shape returned by GET /users/@me/guilds.
type GuildSummary struct {
	ID          string  `json:"id"`
	Name        string  `json:"name"`
	Icon        *string `json:"icon"`
	Owner       bool    `json:"owner"`
	Permissions int64   `json:"permissions"`
}

type Emoji struct {
	ID   *string `json:"id"`
	Name string  `json:"name"`
}

type Reaction struct {
	Count int   `json:"count"`
	Me    bool  `json:"me"`
	Emoji Emoji `json:"emoji"`
}

type Message struct {
	ID              string     `json:"id"`
	ChannelID       string     `json:"channel_id"`
	Author          *User      `json:"author"`
	Content         string     `json:"content"`
	Timestamp       string     `json:"timestamp"`
	EditedTimestamp *string    `json:"edited_timestamp"`
	TTS             bool       `json:"tts"`
	MentionEveryone bool       `json:"mention_everyone"`
	Mentions        []*User    `json:"mentions"`
	MentionRoles    []string   `json:"mention_roles"`
	Attachments     []any      `json:"attachments"`
	Embeds          []any      `json:"embeds"`
	Reactions       []Reaction `json:"reactions,omitempty"`
	Nonce           string     `json:"nonce,omitempty"`
	Pinned          bool       `json:"pinned"`
	Type            int        `json:"type"`
}

// Event published to gateway subscribers. GuildID, ChannelID, and UserID scope
// delivery so private DMs and non-member guild traffic are never leaked.
type Event struct {
	Type      string
	Data      any
	GuildID   string
	ChannelID string
	UserID    string
}

type Store struct {
	mu             sync.RWMutex
	snow           Snowflake
	meID           string
	users          map[string]*User
	tokens         map[string]string
	passwordHashes map[string]string
	guilds         map[string]*Guild
	guildOrder     []string
	channels       map[string]*Channel
	messages       map[string][]*Message
	dmChannels     []*Channel
	subs           map[chan Event]struct{}
	dataPath       string
	presences      map[string]string
	voiceStates    map[string]*VoiceState
	voiceTokens    map[string]VoiceGrant
	autoJoinGuild  string
	devAuth        bool
}

type persistedState struct {
	Messages       map[string][]*Message `json:"messages"`
	Guilds         map[string]*Guild     `json:"guilds,omitempty"`
	GuildOrder     []string              `json:"guild_order,omitempty"`
	Channels       map[string]*Channel   `json:"channels,omitempty"`
	DMChannels     []*Channel            `json:"dm_channels,omitempty"`
	Presences      map[string]string     `json:"presences,omitempty"`
	Users          map[string]*User      `json:"users,omitempty"`
	PasswordHashs  map[string]string     `json:"password_hashes,omitempty"`
	Tokens         map[string]string     `json:"tokens,omitempty"`
	DMParticipants map[string][]string   `json:"dm_participants,omitempty"`
}

// NewWithData creates a store that persists channel messages to dataPath (JSON) and
// reloads them on the next start. Pass "" to disable persistence.
func NewWithData(dataPath string) *Store {
	s := New()
	s.dataPath = dataPath
	if dataPath != "" {
		if b, err := os.ReadFile(dataPath); err == nil {
			var st persistedState
			if json.Unmarshal(b, &st) == nil {
				s.loadPersisted(&st)
			}
		}
	}
	s.mu.Lock()
	s.persistLocked()
	s.mu.Unlock()
	return s
}

func (s *Store) loadPersisted(st *persistedState) {
	s.ensureAuxLocked()
	if st.Guilds != nil {
		s.guilds = st.Guilds
	}
	if len(st.GuildOrder) > 0 {
		s.guildOrder = st.GuildOrder
	}
	if st.Channels != nil {
		s.channels = st.Channels
	}
	if st.Users != nil {
		for id, u := range st.Users {
			if u != nil {
				s.users[id] = u
			}
		}
	}
	if st.PasswordHashs != nil {
		for id, h := range st.PasswordHashs {
			if _, ok := s.users[id]; ok {
				s.passwordHashes[id] = h
			}
		}
	}
	if st.Tokens != nil {
		for tok, uid := range st.Tokens {
			if _, ok := s.users[uid]; ok {
				s.tokens[tok] = uid
			}
		}
	}
	if st.DMChannels != nil {
		s.dmChannels = st.DMChannels
		for _, c := range s.dmChannels {
			if ids, ok := st.DMParticipants[c.ID]; ok && len(ids) > 0 {
				c.ParticipantIDs = append([]string(nil), ids...)
			} else if len(c.ParticipantIDs) == 0 && len(c.Recipients) > 0 {
				// Legacy fixture DMs belonged to the fixture user plus listed recipients.
				pids := []string{s.meID}
				for _, u := range c.Recipients {
					if u != nil && u.ID != s.meID {
						pids = append(pids, u.ID)
					}
				}
				c.ParticipantIDs = pids
			}
			s.channels[c.ID] = c
		}
	}
	if st.Presences != nil {
		for id, p := range st.Presences {
			s.presences[id] = p
		}
	}
	s.ensureAuxLocked()
	for uid := range s.users {
		if _, ok := s.presences[uid]; !ok {
			s.presences[uid] = "offline"
		}
	}
	for _, g := range s.guilds {
		linked := make([]*Channel, 0, len(g.Channels))
		for _, gc := range g.Channels {
			if c, ok := s.channels[gc.ID]; ok {
				linked = append(linked, c)
			} else {
				s.channels[gc.ID] = gc
				linked = append(linked, gc)
			}
		}
		g.Channels = linked
		g.MemberCount = len(g.Members)
		for _, m := range g.Members {
			if m.User != nil {
				if canonical, ok := s.users[m.User.ID]; ok {
					m.User = canonical
				}
			}
		}
	}
	for cid, msgs := range st.Messages {
		if _, ok := s.channels[cid]; !ok {
			continue
		}
		s.messages[cid] = msgs
		if n := len(msgs); n > 0 {
			s.channels[cid].LastMessageID = msgs[n-1].ID
		} else if n == 0 {
			s.messages[cid] = []*Message{}
		}
	}
	for cid := range s.channels {
		if _, ok := s.messages[cid]; !ok {
			s.messages[cid] = []*Message{}
		}
	}
	for _, msgs := range s.messages {
		for _, m := range msgs {
			if m.Author != nil {
				if canonical, ok := s.users[m.Author.ID]; ok {
					m.Author = canonical
				}
			}
		}
	}
}

func (s *Store) persistLocked() {
	if s.dataPath == "" {
		return
	}
	s.ensureAuxLocked()
	dmParts := make(map[string][]string, len(s.dmChannels))
	for _, dm := range s.dmChannels {
		dmParts[dm.ID] = append([]string(nil), dm.ParticipantIDs...)
	}
	st := persistedState{
		Messages:       s.messages,
		Guilds:         s.guilds,
		GuildOrder:     s.guildOrder,
		Channels:       s.channels,
		DMChannels:     s.dmChannels,
		Presences:      s.presences,
		Users:          s.users,
		PasswordHashs:  s.passwordHashes,
		Tokens:         s.tokens,
		DMParticipants: dmParts,
	}
	b, err := json.MarshalIndent(st, "", " ")
	if err != nil {
		return
	}
	_ = os.MkdirAll(filepath.Dir(s.dataPath), 0o755)
	tmp := s.dataPath + ".tmp"
	if os.WriteFile(tmp, b, 0o644) == nil {
		_ = os.Rename(tmp, s.dataPath)
	}
}

func New() *Store {
	s := &Store{
		users:          map[string]*User{},
		tokens:         map[string]string{},
		passwordHashes: map[string]string{},
		guilds:         map[string]*Guild{},
		channels:       map[string]*Channel{},
		messages:       map[string][]*Message{},
		subs:           map[chan Event]struct{}{},
		presences:      map[string]string{},
		voiceStates:    map[string]*VoiceState{},
		autoJoinGuild:  "160000000000000001",
	}
	s.seed()
	return s
}

func (s *Store) seed() {
	me := &User{ID: "150000000000000001", Username: "retro", Discriminator: "0001", Email: "retro@discord2017.local", Verified: true}
	mika := &User{ID: "150000000000000002", Username: "mika", Discriminator: "0002"}
	jules := &User{ID: "150000000000000003", Username: "jules", Discriminator: "0003"}
	botty := &User{ID: "150000000000000004", Username: "botty", Discriminator: "0004", Bot: true}
	// Seed showcase users with unusable random passwords (they exist as guild
	// members/history authors; real users register their own accounts).
	s.mu.Lock()
	s.passwordHashes = make(map[string]string, 4)
	raw := make([]byte, 24)
	_, _ = rand.Read(raw)
	seedHash, _ := bcryptHash(hex.EncodeToString(raw))
	for _, u := range []*User{me, mika, jules, botty} {
		s.users[u.ID] = u
		s.passwordHashes[u.ID] = seedHash
	}
	s.mu.Unlock()
	s.meID = me.ID

	now := time.Now().UTC()
	joined := iso(now.Add(-72 * time.Hour))

	// --- Guild 1: Discord 2017 ---
	g1 := &Guild{
		ID:                          "160000000000000001",
		Name:                        "Discord 2017",
		OwnerID:                     me.ID,
		Region:                      "local",
		AFKTimeout:                  300,
		VerificationLevel:           1,
		DefaultMessageNotifications: 0,
		ExplicitContentFilter:       0,
		MFALevel:                    0,
		Features:                    []string{"INVITE_SPLASH"},
		JoinedAt:                    joined,
		MemberCount:                 4,
		Emojis:                      []any{},
		VoiceStates:                 []any{},
		Presences:                   []any{},
		AFKChannelID:                nil,
		EmbedChannelID:              nil,
		Roles: []Role{
			{ID: g1GuildID, Name: "@everyone", Color: 0, Position: 0, Permissions: 104324673},
			{ID: "160000000000000011", Name: "Admin", Color: 0x7289DA, Hoist: true, Position: 1, Permissions: 8, Mentionable: true},
		},
		Members: []*Member{
			{User: me, Roles: []string{"160000000000000011"}, JoinedAt: joined, Deaf: false, Mute: false},
			{User: mika, Roles: []string{}, JoinedAt: joined},
			{User: jules, Roles: []string{}, JoinedAt: joined},
			{User: botty, Roles: []string{}, JoinedAt: joined},
		},
	}
	g1Channels := []*Channel{
		{ID: "170000000000000001", Type: ChannelGuildText, GuildID: g1.ID, Name: "general", Topic: "2017 Discord, brought back from the archive", Position: 0},
		{ID: "170000000000000002", Type: ChannelGuildText, GuildID: g1.ID, Name: "memes", Topic: "dank 2017 maymays", Position: 1},
		{ID: "170000000000000003", Type: ChannelGuildVoice, GuildID: g1.ID, Name: "Voice", Position: 2},
		{ID: "170000000000000004", Type: ChannelGuildText, GuildID: g1.ID, Name: "dev", Topic: "reverse engineering talk", Position: 3},
	}
	g1.Channels = g1Channels

	// --- Guild 2: Retro Lounge ---
	g2 := &Guild{
		ID:                          "160000000000000002",
		Name:                        "Retro Lounge",
		OwnerID:                     mika.ID,
		Region:                      "local",
		AFKTimeout:                  300,
		VerificationLevel:           0,
		DefaultMessageNotifications: 0,
		ExplicitContentFilter:       0,
		MFALevel:                    0,
		Features:                    []string{},
		JoinedAt:                    iso(now.Add(-48 * time.Hour)),
		MemberCount:                 2,
		Emojis:                      []any{},
		VoiceStates:                 []any{},
		Presences:                   []any{},
		Roles: []Role{
			{ID: "160000000000000002", Name: "@everyone", Color: 0, Position: 0, Permissions: 104324673},
		},
		Members: []*Member{
			{User: mika, Roles: []string{}, JoinedAt: joined},
			{User: me, Roles: []string{}, JoinedAt: joined},
		},
	}
	g2Channels := []*Channel{
		{ID: "170000000000000011", Type: ChannelGuildText, GuildID: g2.ID, Name: "lobby", Topic: "welcome to the lounge", Position: 0},
		{ID: "170000000000000012", Type: ChannelGuildVoice, GuildID: g2.ID, Name: "Lounge Voice", Position: 1},
	}
	g2.Channels = g2Channels

	for _, g := range []*Guild{g1, g2} {
		s.guilds[g.ID] = g
		s.guildOrder = append(s.guildOrder, g.ID)
		for _, c := range g.Channels {
			s.channels[c.ID] = c
			s.messages[c.ID] = []*Message{}
		}
	}

	// DM with mika (belongs to fixture user + mika)
	dm := &Channel{ID: "180000000000000001", Type: ChannelDM, Recipients: []*User{mika}, ParticipantIDs: []string{me.ID, mika.ID}}
	s.channels[dm.ID] = dm
	s.messages[dm.ID] = []*Message{}
	s.dmChannels = []*Channel{dm}

	// Seed messages
	seed := []struct {
		channel string
		author  *User
		content string
		ago     time.Duration
		nonce   string
	}{
		{"170000000000000001", mika, "yo this place looks exactly like 2017", 42 * time.Minute, "seed-1"},
		{"170000000000000001", jules, "the css module hashes are all here lol", 40 * time.Minute, "seed-2"},
		{"170000000000000001", botty, "Gateway v6 ready. encoding=json|etf, compress=zlib-stream.", 38 * time.Minute, "seed-3"},
		{"170000000000000001", me, "welcome back to 2017 :^)", 35 * time.Minute, "seed-4"},
		{"170000000000000002", jules, "when the erlpack hits", 20 * time.Minute, "seed-5"},
		{"170000000000000004", mika, "reminder: discord_voice.node is 32-bit x86", 12 * time.Minute, "seed-6"},
		{"170000000000000011", mika, "lounge is open", 60 * time.Minute, "seed-7"},
		{"180000000000000001", mika, "hey! dm works too", 15 * time.Minute, "seed-8"},
	}
	for _, m := range seed {
		ts := iso(now.Add(-m.ago))
		msg := &Message{
			ID: s.snow.Next(), ChannelID: m.channel, Author: m.author, Content: m.content,
			Timestamp: ts, TTS: false, Mentions: []*User{}, MentionRoles: []string{},
			Attachments: []any{}, Embeds: []any{}, Nonce: m.nonce, Type: MessageDefault,
		}
		s.messages[m.channel] = append(s.messages[m.channel], msg)
		s.channels[m.channel].LastMessageID = msg.ID
	}
}

const g1GuildID = "160000000000000001"

// MeID returns the legacy fixture user's ID (used only when dev auth is enabled).
func (s *Store) MeID() string { return s.meID }

func (s *Store) UserByToken(token string) (*User, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if token == "" {
		return nil, false
	}
	id, ok := s.tokens[token]
	if !ok && token == "fixture-token" && s.devAuth {
		id, ok = s.meID, true
	}
	if !ok {
		return nil, false
	}
	u, ok := s.users[id]
	if !ok {
		return nil, false
	}
	cp := *u
	return &cp, true
}

func (s *Store) UserByID(id string) *User {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return s.users[id]
}

// PublicUserByID returns a copy of a user safe to show to other users (no email).
func (s *Store) PublicUserByID(id string) (*User, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	u, ok := s.users[id]
	if !ok {
		return nil, false
	}
	return publicUser(u), true
}

// GuildsForUser returns the guild summaries visible to user.
func (s *Store) GuildsForUser(userID string) []GuildSummary {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := []GuildSummary{}
	for _, gid := range s.guildOrder {
		g := s.guilds[gid]
		if findMember(g, userID) == nil {
			continue
		}
		var perms int64
		owner := g.OwnerID == userID
		if owner {
			perms = 8
		} else {
			perms = 104324673
		}
		out = append(out, GuildSummary{ID: g.ID, Name: g.Name, Icon: g.Icon, Owner: owner, Permissions: perms})
	}
	return out
}

func findMember(g *Guild, userID string) *Member {
	for _, m := range g.Members {
		if m.User != nil && m.User.ID == userID {
			return m
		}
	}
	return nil
}

// GuildForUser returns a full guild (as used in GUILD_CREATE) if user is a member.
func (s *Store) GuildForUser(userID, guildID string) (*Guild, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return nil, ErrNotFound
	}
	if findMember(g, userID) == nil {
		return nil, ErrForbidden
	}
	cp := cloneGuild(g)
	s.fillGuildExtrasLocked(cp)
	return cp, nil
}

// GuildsForReady lists guilds (full) the user is a member of.
func (s *Store) GuildsForReady(userID string) []*Guild {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.ensureAuxLocked()
	out := []*Guild{}
	for _, gid := range s.guildOrder {
		g := s.guilds[gid]
		if findMember(g, userID) != nil {
			cp := cloneGuild(g)
			s.fillGuildExtrasLocked(cp)
			out = append(out, cp)
		}
	}
	return out
}

func (s *Store) ChannelForUser(userID, channelID string) (*Channel, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	c, ok := s.channels[channelID]
	if !ok {
		return nil, ErrNotFound
	}
	if err := s.canAccessLocked(userID, c); err != nil {
		return nil, err
	}
	return s.cloneChannelForViewerLocked(c, userID), nil
}

func (s *Store) canAccessLocked(userID string, c *Channel) error {
	if userID == "" {
		return ErrForbidden
	}
	if c.GuildID == "" {
		for _, id := range c.ParticipantIDs {
			if id == userID {
				return nil
			}
		}
		return ErrForbidden
	}
	g := s.guilds[c.GuildID]
	if g == nil || findMember(g, userID) == nil {
		return ErrForbidden
	}
	return nil
}

// CanAccessChannel reports whether userID can read/write a channel.
func (s *Store) CanAccessChannel(userID, channelID string) bool {
	s.mu.RLock()
	defer s.mu.RUnlock()
	c, ok := s.channels[channelID]
	if !ok {
		return false
	}
	return s.canAccessLocked(userID, c) == nil
}

// EnsureGuildAccess returns ErrNotFound if guild does not exist or ErrForbidden
// if userID is not a member.
func (s *Store) EnsureGuildAccess(userID, guildID string) error {
	s.mu.RLock()
	defer s.mu.RUnlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return ErrNotFound
	}
	if findMember(g, userID) == nil {
		return ErrForbidden
	}
	return nil
}

// IsGuildMember reports whether userID belongs to guildID.
func (s *Store) IsGuildMember(userID, guildID string) bool {
	return s.EnsureGuildAccess(userID, guildID) == nil
}

func (s *Store) ChannelChannels(userID, guildID string) ([]*Channel, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return nil, ErrNotFound
	}
	if findMember(g, userID) == nil {
		return nil, ErrForbidden
	}
	out := make([]*Channel, 0, len(g.Channels))
	for _, c := range g.Channels {
		out = append(out, cloneChannel(c))
	}
	return out, nil
}

func (s *Store) DMChannelsForUser(userID string) []*Channel {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]*Channel, 0, len(s.dmChannels))
	for _, c := range s.dmChannels {
		if s.canAccessLocked(userID, c) == nil {
			out = append(out, s.cloneChannelForViewerLocked(c, userID))
		}
	}
	return out
}

// cloneChannelForViewerLocked returns a DM channel with `recipients` containing
// only the *other* participants (what the 2017 client expects for each user).
func (s *Store) cloneChannelForViewerLocked(c *Channel, viewerID string) *Channel {
	cp := cloneChannel(c)
	if c.GuildID != "" {
		return cp
	}
	recips := make([]*User, 0, len(c.ParticipantIDs))
	if len(c.ParticipantIDs) > 0 {
		for _, id := range c.ParticipantIDs {
			if id == viewerID {
				continue
			}
			if u, ok := s.users[id]; ok {
				recips = append(recips, publicUser(u))
			}
		}
	} else {
		for _, u := range c.Recipients {
			if u != nil && u.ID != viewerID {
				recips = append(recips, publicUser(u))
			}
		}
	}
	cp.Recipients = recips
	return cp
}

func (s *Store) Members(guildID string) ([]*Member, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	g, ok := s.guilds[guildID]
	if !ok {
		return nil, ErrNotFound
	}
	out := make([]*Member, 0, len(g.Members))
	for _, m := range g.Members {
		cp := *m
		cp.User = publicUser(m.User)
		cp.Roles = append([]string{}, m.Roles...)
		out = append(out, &cp)
	}
	return out, nil
}

// Messages returns channel messages, newest first.
func (s *Store) Messages(channelID string, limit int, before, after string) ([]*Message, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if _, ok := s.channels[channelID]; !ok {
		return nil, ErrNotFound
	}
	if limit <= 0 || limit > 100 {
		limit = 50
	}
	list := s.messages[channelID]
	out := []*Message{}
	for i := len(list) - 1; i >= 0 && len(out) < limit; i-- {
		m := list[i]
		if before != "" && compareIDs(m.ID, before) >= 0 {
			continue
		}
		if after != "" && compareIDs(m.ID, after) <= 0 {
			continue
		}
		out = append(out, cloneMessage(m))
	}
	return out, nil
}

// compareIDs compares two numeric snowflake strings without parsing (length then lexical).
func compareIDs(a, b string) int {
	if len(a) != len(b) {
		if len(a) < len(b) {
			return -1
		}
		return 1
	}
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

func (s *Store) CreateMessage(channelID, authorID, content string, tts bool, nonce string) (*Message, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	c, ok := s.channels[channelID]
	if !ok {
		return nil, ErrNotFound
	}
	if err := s.canAccessLocked(authorID, c); err != nil {
		return nil, err
	}
	author := s.users[authorID]
	if author == nil {
		return nil, ErrForbidden
	}
	if nonce == "" {
		nonce = s.snow.Next()
	}
	msg := &Message{
		ID: s.snow.Next(), ChannelID: channelID, Author: author, Content: content,
		Timestamp: iso(time.Now()), TTS: tts, Mentions: []*User{}, MentionRoles: []string{},
		Attachments: []any{}, Embeds: []any{}, Nonce: nonce, Type: MessageDefault,
	}
	s.messages[channelID] = append(s.messages[channelID], msg)
	c.LastMessageID = msg.ID
	s.persistLocked()
	ev := cloneMessage(msg)
	s.publishLocked(Event{Type: "MESSAGE_CREATE", Data: ev, ChannelID: channelID})
	return cloneMessage(msg), nil
}

func (s *Store) EditMessage(channelID, messageID, authorID, content string) (*Message, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	list := s.messages[channelID]
	for _, m := range list {
		if m.ID == messageID {
			if m.Author == nil || m.Author.ID != authorID {
				return nil, ErrForbidden
			}
			m.Content = content
			ts := iso(time.Now())
			m.EditedTimestamp = &ts
			s.persistLocked()
			ev := cloneMessage(m)
			s.publishLocked(Event{Type: "MESSAGE_UPDATE", Data: ev, ChannelID: channelID})
			return cloneMessage(m), nil
		}
	}
	return nil, ErrNotFound
}

func (s *Store) DeleteMessage(channelID, messageID, authorID string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	list := s.messages[channelID]
	for i, m := range list {
		if m.ID == messageID {
			if m.Author == nil || m.Author.ID != authorID {
				return ErrForbidden
			}
			s.messages[channelID] = append(list[:i], list[i+1:]...)
			s.persistLocked()
			s.publishLocked(Event{Type: "MESSAGE_DELETE", Data: map[string]any{"id": messageID, "channel_id": channelID}, ChannelID: channelID})
			return nil
		}
	}
	return ErrNotFound
}

// AddReaction adds a reaction to a message (emoji is a unicode name or custom "name:id" not parsed).
func (s *Store) AddReaction(channelID, messageID, userID, emoji string) (*Message, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if c, ok := s.channels[channelID]; !ok {
		return nil, ErrNotFound
	} else if err := s.canAccessLocked(userID, c); err != nil {
		return nil, err
	}
	list := s.messages[channelID]
	for _, m := range list {
		if m.ID != messageID {
			continue
		}
		for i := range m.Reactions {
			if m.Reactions[i].Emoji.Name == emoji && m.Reactions[i].Emoji.ID == nil {
				m.Reactions[i].Count++
				data := map[string]any{"user_id": userID, "channel_id": channelID, "message_id": messageID, "emoji": m.Reactions[i].Emoji}
				s.publishLocked(Event{Type: "MESSAGE_REACTION_ADD", Data: data, ChannelID: channelID})
				out := cloneMessage(m)
				for j := range out.Reactions {
					if out.Reactions[j].Emoji.Name == emoji {
						out.Reactions[j].Me = true
					}
				}
				return out, nil
			}
		}
		r := Reaction{Count: 1, Me: false, Emoji: Emoji{Name: emoji}}
		m.Reactions = append(m.Reactions, r)
		s.persistLocked()
		data := map[string]any{"user_id": userID, "channel_id": channelID, "message_id": messageID, "emoji": r.Emoji}
		s.publishLocked(Event{Type: "MESSAGE_REACTION_ADD", Data: data, ChannelID: channelID})
		out := cloneMessage(m)
		for j := range out.Reactions {
			if out.Reactions[j].Emoji.Name == emoji {
				out.Reactions[j].Me = true
			}
		}
		return out, nil
	}
	return nil, ErrNotFound
}

func (s *Store) Typing(channelID, userID string) error {
	s.mu.RLock()
	defer s.mu.RUnlock()
	c, ok := s.channels[channelID]
	if !ok {
		return ErrNotFound
	}
	if err := s.canAccessLocked(userID, c); err != nil {
		return err
	}
	s.publishLocked(Event{Type: "TYPING_START", Data: map[string]any{
		"channel_id": channelID, "user_id": userID, "timestamp": time.Now().Unix(),
	}, ChannelID: channelID})
	return nil
}

// Subscribe registers a listener for store events. The returned func unsubscribes.
func (s *Store) Subscribe() (chan Event, func()) {
	ch := make(chan Event, 128)
	s.mu.Lock()
	s.subs[ch] = struct{}{}
	s.mu.Unlock()
	return ch, func() {
		s.mu.Lock()
		delete(s.subs, ch)
		s.mu.Unlock()
	}
}

func (s *Store) publishLocked(ev Event) {
	for ch := range s.subs {
		select {
		case ch <- ev:
		default: // slow consumer: drop
		}
	}
}

// UserSettings is the local user settings object sent in READY (`user_settings`)
// and returned by GET /users/@me/settings.
func (s *Store) UserSettings() map[string]any {
	return map[string]any{
		"theme":                     "dark",
		"locale":                    "en-US",
		"show_current_game":         true,
		"inline_attachment_media":   true,
		"render_embeds":             true,
		"render_reactions":          true,
		"message_display_compact":   false,
		"enable_tts_command":        false,
		"status":                    "online",
		"guild_positions":           []string{},
		"restricted_guilds":         []string{},
		"developer_mode":            false,
		"convert_emoticons":         true,
		"animate_emoji":             true,
		"notify_desktop":            true,
		"notify_email":              false,
		"default_guilds_restricted": false,
	}
}

func cloneChannel(c *Channel) *Channel {
	cp := *c
	cp.ParticipantIDs = append([]string(nil), c.ParticipantIDs...)
	if c.Recipients != nil {
		cp.Recipients = make([]*User, 0, len(c.Recipients))
		for _, u := range c.Recipients {
			cp.Recipients = append(cp.Recipients, publicUser(u))
		}
	}
	if c.PermissionOverwrites != nil {
		cp.PermissionOverwrites = append([]Overwrite{}, c.PermissionOverwrites...)
	}
	return &cp
}

func cloneMessage(m *Message) *Message {
	cp := *m
	cp.Author = publicUser(m.Author)
	if m.EditedTimestamp != nil {
		t := *m.EditedTimestamp
		cp.EditedTimestamp = &t
	}
	cp.Mentions = make([]*User, 0, len(m.Mentions))
	for _, u := range m.Mentions {
		cp.Mentions = append(cp.Mentions, publicUser(u))
	}
	cp.MentionRoles = append([]string{}, m.MentionRoles...)
	cp.Attachments = append([]any{}, m.Attachments...)
	cp.Embeds = append([]any{}, m.Embeds...)
	if m.Reactions != nil {
		cp.Reactions = append([]Reaction{}, m.Reactions...)
	}
	return &cp
}

func cloneGuild(g *Guild) *Guild {
	cp := *g
	cp.Roles = append([]Role{}, g.Roles...)
	cp.Features = append([]string{}, g.Features...)
	cp.Emojis = append([]any{}, g.Emojis...)
	cp.Members = make([]*Member, 0, len(g.Members))
	for _, m := range g.Members {
		mc := *m
		mc.User = publicUser(m.User)
		mc.Roles = append([]string{}, m.Roles...)
		cp.Members = append(cp.Members, &mc)
	}
	cp.Channels = make([]*Channel, 0, len(g.Channels))
	for _, c := range g.Channels {
		cp.Channels = append(cp.Channels, cloneChannel(c))
	}
	return &cp
}
