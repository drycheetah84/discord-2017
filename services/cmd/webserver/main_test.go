package main

import (
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestSPAHandlerRoutesAndTraversal(t *testing.T) {
	dir := t.TempDir()
	os.WriteFile(filepath.Join(dir, "index.html"), []byte("<html>2017 app</html>"), 0o644)
	os.WriteFile(filepath.Join(dir, "bootstrap.js"), []byte("var defaultServer = 1;"), 0o644)
	os.MkdirAll(filepath.Join(dir, "assets"), 0o755)
	os.WriteFile(filepath.Join(dir, "assets", "app.js"), []byte("console.log('ok')"), 0o644)
	os.WriteFile(filepath.Join(dir, "assets", "font.woff2"), []byte{0, 1, 2}, 0o644)

	srv := httptest.NewServer(spaHandler(dir))
	defer srv.Close()

	cases := []struct {
		path    string
		status  int
		ctPart  string
		bodyHas string
	}{
		{"/", 200, "text/html", "2017 app"},
		{"/login", 200, "text/html", "2017 app"},
		{"/register", 200, "text/html", "2017 app"},
		{"/channels/160000000000000001/170000000000000001", 200, "text/html", "2017 app"},
		{"/bootstrap.js", 200, "application/javascript", "defaultServer"},
		{"/assets/app.js", 200, "application/javascript", "ok"},
		{"/assets/font.woff2", 200, "font/woff2", ""},
		{"/healthz", 200, "text/plain", "ok"},
	}
	for _, tc := range cases {
		resp, err := http.Get(srv.URL + tc.path)
		if err != nil {
			t.Fatal(err)
		}
		b := make([]byte, 4096)
		n, _ := resp.Body.Read(b)
		resp.Body.Close()
		if resp.StatusCode != tc.status {
			t.Errorf("%s status=%d want %d", tc.path, resp.StatusCode, tc.status)
		}
		if ct := resp.Header.Get("Content-Type"); !strings.Contains(ct, tc.ctPart) {
			t.Errorf("%s Content-Type=%q want contains %q", tc.path, ct, tc.ctPart)
		}
		if tc.bodyHas != "" && !strings.Contains(string(b[:n]), tc.bodyHas) {
			t.Errorf("%s body=%q want contains %q", tc.path, b[:n], tc.bodyHas)
		}
	}

	// Path traversal outside root must never expose host files.
	for _, p := range []string{"/../../etc/passwd", "/..%2f..%2fetc%2fpasswd", "/assets/../../../etc/passwd"} {
		req, _ := http.NewRequest(http.MethodGet, srv.URL, nil)
		req.URL.Path = p
		req.URL.RawPath = ""
		resp, err := http.DefaultClient.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		b := make([]byte, 4096)
		n, _ := resp.Body.Read(b)
		resp.Body.Close()
		if strings.Contains(string(b[:n]), "root:") {
			t.Fatalf("path traversal leaked /etc/passwd for %s", p)
		}
	}
}
