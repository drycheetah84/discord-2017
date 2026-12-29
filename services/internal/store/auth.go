package store

import (
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"net/mail"
	"strings"
	"sync"
	"time"

	"golang.org/x/crypto/bcrypt"
)

var (
	dummyHashOnce sync.Once
	dummyHash     []byte
)

// ErrInvalidCredentials is returned when login credentials do not match an account.
var ErrInvalidCredentials = errors.New("invalid email or password")

// FieldErrors maps form field names (email, username, password) to human-readable
// messages. The March 2017 web client renders these strings directly next to labels.
type FieldErrors map[string]string

func (f FieldErrors) Error() string {
	for _, v := range f {
		return v
	}
	return "invalid form body"
}

// Summary returns a concise top-level message suitable for the `message` field.
func (f FieldErrors) Summary() string {
	for _, k := range []string{"email", "username", "password"} {
		if m, ok := f[k]; ok {
			return m
		}
	}
	return f.Error()
}

func publicUser(u *User) *User {
	if u == nil {
		return nil
	}
	cp := *u
	cp.Email = "" // never expose other users' email addresses in guilds/messages/DMs
	return &cp
}

func newTokenLocked() string {
	buf := make([]byte, 32)
	_, _ = rand.Read(buf)
	return hex.EncodeToString(buf)
}

// SetDevAuth toggles legacy emulator shortcuts (e.g. the "fixture-token" login).
// It is OFF by default so production servers require real accounts.
func (s *Store) SetDevAuth(enabled bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.devAuth = enabled
}

// SetAutoJoinGuild configures the guild ID that newly registered users join
// automatically on sign-up ("" disables auto-join).
func (s *Store) SetAutoJoinGuild(guildID string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.autoJoinGuild = guildID
}

func (s *Store) issueTokenForUserLocked(userID string) string {
	tok := newTokenLocked()
	s.tokens[tok] = userID
	return tok
}

func bcryptHash(password string) (string, error) {
	h, err := bcrypt.GenerateFromPassword([]byte(password), bcrypt.DefaultCost)
	return string(h), err
}

// Register creates a new account with a bcrypt-hashed password, assigns a unique
// discriminator for the chosen username, optionally joins the default community
// guild, and returns an access token and the user.
func (s *Store) Register(email, username, password string) (string, *User, error) {
	email = strings.ToLower(strings.TrimSpace(email))
	username = strings.TrimSpace(username)
	username = strings.Join(strings.Fields(username), " ")

	fields := FieldErrors{}
	if email == "" {
		fields["email"] = "Email is required."
	} else if _, err := mail.ParseAddress(email); err != nil || len(email) > 254 {
		fields["email"] = "Please enter a valid email address."
	}
	uLen := len([]rune(username))
	if uLen < 2 || uLen > 32 {
		fields["username"] = "Username must be between 2 and 32 characters."
	}
	if strings.Contains(username, "#") {
		fields["username"] = "Username cannot contain #."
	}
	pLen := len([]byte(password))
	if pLen < 8 {
		fields["password"] = "Password must be at least 8 characters."
	} else if pLen > 72 {
		fields["password"] = "Password must be 72 characters or fewer."
	}
	if len(fields) > 0 {
		return "", nil, fields
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	for _, u := range s.users {
		if u.Email != "" && strings.ToLower(u.Email) == email {
			return "", nil, FieldErrors{"email": "Email is already registered."}
		}
	}

	// Pick lowest unused 4-digit discriminator for this username (case-insensitive).
	used := make(map[string]bool)
	for _, u := range s.users {
		if strings.EqualFold(u.Username, username) {
			used[u.Discriminator] = true
		}
	}
	disc := ""
	for i := 1; i <= 9999; i++ {
		cand := fmt.Sprintf("%04d", i)
		if !used[cand] {
			disc = cand
			break
		}
	}
	if disc == "" {
		return "", nil, FieldErrors{"username": "Username is unavailable. Please try another."}
	}

	hash, err := bcryptHash(password)
	if err != nil {
		return "", nil, errors.New("could not hash password")
	}

	u := &User{
		ID:            s.snow.Next(),
		Username:      username,
		Discriminator: disc,
		Avatar:        nil,
		Email:         email,
		Verified:      true,
		MFAEnabled:    false,
	}
	s.users[u.ID] = u
	s.passwordHashes[u.ID] = hash
	s.ensureAuxLocked()
	s.presences[u.ID] = "online"

	// Join the default community server so new users immediately land in a live server.
	if s.autoJoinGuild != "" {
		if g, ok := s.guilds[s.autoJoinGuild]; ok && findMember(g, u.ID) == nil {
			g.Members = append(g.Members, &Member{
				User: u, Roles: []string{}, JoinedAt: iso(time.Now()),
			})
			g.MemberCount = len(g.Members)
			s.publishLocked(Event{
				Type:    "GUILD_MEMBER_ADD",
				GuildID: g.ID,
				Data: map[string]any{
					"guild_id": g.ID, "user": publicUser(u), "roles": []string{},
					"joined_at": iso(time.Now()),
				},
			})
		}
	}

	tok := s.issueTokenForUserLocked(u.ID)
	s.persistLocked()
	cp := *u
	return tok, &cp, nil
}

// Login authenticates by email (case-insensitive), full tag `username#1234`, or
// username, verifying the password with bcrypt. Returns an access token on success.
func (s *Store) Login(identifier, password string) (string, *User, error) {
	identifier = strings.TrimSpace(identifier)
	if identifier == "" || password == "" {
		msg := "Invalid email or password."
		return "", nil, FieldErrors{"email": msg, "password": msg}
	}

	s.mu.Lock()
	// Collect matching candidates first while locked, then verify bcrypt outside lock
	// so hashing cost never blocks the whole store.
	cands := make([]*User, 0, 2)
	lowerID := strings.ToLower(identifier)
	isTag := strings.Contains(identifier, "#")
	tagUser, tagDisc := "", ""
	if isTag {
		parts := strings.SplitN(identifier, "#", 2)
		tagUser, tagDisc = strings.ToLower(parts[0]), parts[1]
	}
	for _, u := range s.users {
		match := false
		if u.Email != "" && strings.ToLower(u.Email) == lowerID {
			match = true
		} else if isTag && strings.ToLower(u.Username) == tagUser && u.Discriminator == tagDisc {
			match = true
		} else if !isTag && strings.ToLower(u.Username) == lowerID {
			match = true
		}
		if match {
			cands = append(cands, &User{ID: u.ID})
		}
	}
	s.mu.Unlock()

	dummyHashOnce.Do(func() {
		dummyHash, _ = bcrypt.GenerateFromPassword([]byte("timing-equalizer-not-a-user"), bcrypt.DefaultCost)
	})
	matchedUserID := ""
	for _, cand := range cands {
		s.mu.RLock()
		hash := s.passwordHashes[cand.ID]
		s.mu.RUnlock()
		if hash != "" && bcrypt.CompareHashAndPassword([]byte(hash), []byte(password)) == nil {
			matchedUserID = cand.ID
			break
		}
	}
	if len(cands) == 0 {
		_ = bcrypt.CompareHashAndPassword(dummyHash, []byte(password))
	}

	if matchedUserID == "" {
		msg := "Invalid email or password."
		return "", nil, FieldErrors{"email": msg, "password": msg}
	}

	s.mu.Lock()
	defer s.mu.Unlock()
	u, ok := s.users[matchedUserID]
	if !ok {
		msg := "Invalid email or password."
		return "", nil, FieldErrors{"email": msg, "password": msg}
	}
	tok := s.issueTokenForUserLocked(u.ID)
	s.ensureAuxLocked()
	if s.presences[u.ID] == "" || s.presences[u.ID] == "offline" {
		s.presences[u.ID] = "online"
	}
	s.persistLocked()
	cp := *u
	return tok, &cp, nil
}

// Logout revokes a single access token. Existing gateway sessions keep running
// until disconnect (matching Discord 2017 behavior).
func (s *Store) Logout(token string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.tokens[token]; !ok {
		return false
	}
	delete(s.tokens, token)
	s.persistLocked()
	return true
}
