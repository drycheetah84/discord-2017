#!/usr/bin/env node
// Local static server for the recovered 2017-11-11 Discord web bundle (the UI oracle).
// Serves login.html for SPA routes (/login, /app, /channels/...) and /assets/* files,
// with API calls rewritten to http://localhost:8080/api (the Go emulator).
// Usage: node server.mjs [--port 8090] [--dir ../../artifacts/web-oracle]
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const port = Number(opt("--port", "8090"));
const root = path.resolve(opt("--dir", path.join(here, "../../artifacts/web-oracle")));
const indexFile = path.join(root, "login.html");

const MIME = {
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".ico": "image/x-icon",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".json": "application/json",
  ".map": "application/json",
  ".webm": "video/webm",
};

const server = http.createServer((req, res) => {
  const url = new URL(req.url, "http://localhost");
  let p = decodeURIComponent(url.pathname);
  if (p === "/favicon.ico") { res.writeHead(204); res.end(); return; }

  if (p.startsWith("/assets/")) {
    const file = path.join(root, "assets", path.basename(p));
    fs.readFile(file, (err, data) => {
      if (err) { res.writeHead(404, { "Content-Type": "text/plain" }); res.end("not archived: " + p); return; }
      res.writeHead(200, { "Content-Type": MIME[path.extname(file)] ?? "application/octet-stream", "Access-Control-Allow-Origin": "*" });
      res.end(data);
    });
    return;
  }
  // SPA routes -> login.html
  fs.readFile(indexFile, (err, data) => {
    if (err) { res.writeHead(500); res.end("missing login.html"); return; }
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(data);
  });
});
server.listen(port, "127.0.0.1", () => console.log(`oracle server: http://localhost:${port}/login  (root ${root})`));
