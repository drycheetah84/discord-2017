// Command webserver serves the self-contained Discord 2017 web bundle (`ui-dist`)
// with SPA history fallback (so /login, /register, /channels/... deep links work
// on direct navigation and refresh) and safe static caching headers.
package main

import (
	"flag"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"
)

var contentTypes = map[string]string{
	".html":      "text/html; charset=utf-8",
	".js":        "application/javascript; charset=utf-8",
	".mjs":       "application/javascript; charset=utf-8",
	".css":       "text/css; charset=utf-8",
	".json":      "application/json; charset=utf-8",
	".map":       "application/json; charset=utf-8",
	".svg":       "image/svg+xml",
	".png":       "image/png",
	".jpg":       "image/jpeg",
	".jpeg":      "image/jpeg",
	".gif":       "image/gif",
	".webp":      "image/webp",
	".ico":       "image/x-icon",
	".woff":      "font/woff",
	".woff2":     "font/woff2",
	".ttf":       "font/ttf",
	".otf":       "font/otf",
	".mp3":       "audio/mpeg",
	".ogg":       "audio/ogg",
	".mp4":       "video/mp4",
	".webm":      "video/webm",
	".txt":       "text/plain; charset=utf-8",
	".worker.js": "application/javascript; charset=utf-8",
	".wasm":      "application/wasm",
}

func resolveSafe(root, urlPath string) (string, bool) {
	clean := filepath.Clean("/" + urlPath)
	full := filepath.Join(root, clean)
	rel, err := filepath.Rel(root, full)
	if err != nil || strings.HasPrefix(rel, "..") {
		return "", false
	}
	return full, true
}

func spaHandler(root string) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/healthz" {
			w.Header().Set("Content-Type", "text/plain; charset=utf-8")
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write([]byte("ok"))
			return
		}
		if r.Method != http.MethodGet && r.Method != http.MethodHead {
			w.Header().Set("Allow", "GET, HEAD")
			w.WriteHeader(http.StatusMethodNotAllowed)
			return
		}
		w.Header().Set("X-Content-Type-Options", "nosniff")
		w.Header().Set("Referrer-Policy", "strict-origin-when-cross-origin")

		full, ok := resolveSafe(root, r.URL.Path)
		if ok {
			if info, err := os.Stat(full); err == nil && !info.IsDir() {
				serveFile(w, r, full)
				return
			}
		}
		// SPA fallback for client-side routes (/login, /register, /channels/..., etc.)
		indexPath := filepath.Join(root, "index.html")
		if _, err := os.Stat(indexPath); err != nil {
			http.Error(w, "UI bundle not built (index.html missing)", http.StatusServiceUnavailable)
			return
		}
		w.Header().Set("Cache-Control", "no-cache")
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		http.ServeFile(w, r, indexPath)
	})
}

func serveFile(w http.ResponseWriter, r *http.Request, full string) {
	ext := strings.ToLower(filepath.Ext(full))
	if strings.HasSuffix(strings.ToLower(full), ".worker.js") {
		w.Header().Set("Content-Type", contentTypes[".worker.js"])
	} else if ct, ok := contentTypes[ext]; ok {
		w.Header().Set("Content-Type", ct)
	}
	base := filepath.Base(full)
	if base == "index.html" || base == "bootstrap.js" {
		w.Header().Set("Cache-Control", "no-cache")
	} else if strings.HasPrefix(r.URL.Path, "/assets/") {
		w.Header().Set("Cache-Control", "public, max-age=31536000, immutable")
	} else {
		w.Header().Set("Cache-Control", "public, max-age=3600")
	}
	http.ServeFile(w, r, full)
}

func main() {
	addr := flag.String("addr", "127.0.0.1:8088", "Listen address")
	dir := flag.String("dir", "ui-dist", "Path to built ui-dist directory")
	flag.Parse()

	abs, err := filepath.Abs(*dir)
	if err != nil {
		log.Fatalf("webserver: bad dir %q: %v", *dir, err)
	}
	srv := &http.Server{
		Addr:              *addr,
		Handler:           spaHandler(abs),
		ReadHeaderTimeout: 10 * time.Second,
	}
	log.Printf("webserver: serving %s at http://%s", abs, *addr)
	if err := srv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
		log.Fatalf("webserver: %v", err)
	}
}
