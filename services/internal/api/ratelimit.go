package api

import (
	"net"
	"net/http"
	"strings"
	"sync"
	"time"
)

type authLimiter struct {
	mu      sync.Mutex
	buckets map[string][]time.Time
}

func clientIP(r *http.Request) string {
	if cf := strings.TrimSpace(r.Header.Get("CF-Connecting-IP")); cf != "" {
		return cf
	}
	if xff := r.Header.Get("X-Forwarded-For"); xff != "" {
		if first := strings.TrimSpace(strings.Split(xff, ",")[0]); first != "" {
			return first
		}
	}
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err == nil {
		return host
	}
	return r.RemoteAddr
}

// rateLimitAuth caps brute-force attempts per IP for auth endpoints
// (30 login tries or 15 register tries per 5 minutes per IP).
func (s *Server) rateLimitAuth(scope string, next http.HandlerFunc) http.HandlerFunc {
	lim := &authLimiter{buckets: make(map[string][]time.Time)}
	limit := 30
	if scope == "register" {
		limit = 15
	}
	const window = 5 * time.Minute

	return func(w http.ResponseWriter, r *http.Request) {
		ip := clientIP(r)
		now := time.Now()

		lim.mu.Lock()
		cutoff := now.Add(-window)
		kept := lim.buckets[ip][:0]
		for _, t := range lim.buckets[ip] {
			if t.After(cutoff) {
				kept = append(kept, t)
			}
		}
		if len(kept) >= limit {
			retryAfter := 60
			if len(kept) > 0 {
				retryAfter = int(kept[0].Add(window).Sub(now).Seconds()) + 1
			}
			lim.buckets[ip] = kept
			lim.mu.Unlock()
			writeJSON(w, http.StatusTooManyRequests, map[string]any{
				"message": "You are being rate limited.", "retry_after": retryAfter, "global": false,
			})
			return
		}
		lim.buckets[ip] = append(kept, now)
		// Opportunistically drop old IPs to bound memory.
		if len(lim.buckets) > 20000 {
			for k, ts := range lim.buckets {
				if len(ts) == 0 || ts[len(ts)-1].Before(cutoff) {
					delete(lim.buckets, k)
				}
			}
		}
		lim.mu.Unlock()

		next(w, r)
	}
}
