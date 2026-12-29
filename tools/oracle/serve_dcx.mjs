#!/usr/bin/env node
// Easy local viewer for Troplo/DiscordCX old Discord bundles, wired to our Go emulator backend.
// - No ?at= tokens, no reverse-proxy headers needed; version is remembered in a cookie (?v=YYYYMMDD to switch)
// - Patches HTML/JS to point REST at http://localhost:8080/api (Go backend) and gateway at ws://localhost:8081
// - Seeds a local fixture token so opening /channels/@me boots straight into chat
//
// Usage: node serve_dcx.mjs [--root "C:\\Users\\jj705\\Downloads\\DiscordCX-master\\DiscordCX-master"]
//        [--port 24100] [--version 20170330]
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const root = opt("--root", "C:\\Users\\jj705\\Downloads\\DiscordCX-master\\DiscordCX-master");
const port = Number(opt("--port", "24100"));
const defaultVersion = opt("--version", "20170330");
const API_TARGET = "localhost:8080/api";
const GATEWAY = "ws://127.0.0.1:8081";
const TOKEN = process.env.DCX_TOKEN || "";

const MIME = {
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".ico": "image/x-icon",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".otf": "font/otf",
  ".json": "application/json; charset=utf-8",
  ".map": "application/json",
  ".mp3": "audio/mpeg",
  ".ogg": "audio/ogg",
  ".webm": "video/webm",
  ".mp4": "video/mp4",
  ".txt": "text/plain; charset=utf-8",
};

function parseCookies(req) {
  const out = {};
  for (const part of (req.headers.cookie || "").split(";")) {
    const i = part.indexOf("=");
    if (i > 0) out[part.slice(0, i).trim()] = decodeURIComponent(part.slice(i + 1).trim());
  }
  return out;
}

function htmlPatched(raw) {
  let html = raw.replace(/^\s*<\?php[\s\S]*?\?>\s*/, "");
  html = html.replace(/\s+integrity="[^"]*"/g, "");
  html = html.replaceAll("wss://gateway.discord.gg", GATEWAY);
  const tokenJs = TOKEN ? `localStorage.setItem("token", JSON.stringify(${JSON.stringify(TOKEN)}));` : "";
  const inject = `<script>try{${tokenJs}localStorage.setItem("gatewayURL", JSON.stringify(${JSON.stringify(GATEWAY)}));}catch(e){}</script>`;
  if (html.includes("</head>")) html = html.replace("</head>", inject + "</head>");
  else html = inject + html;
  return html;
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://localhost");
  let version = defaultVersion;
  const ck = parseCookies(req).dcx_version;
  if (ck && /^\d{8}$/.test(ck)) version = ck;

  const vparam = url.searchParams.get("v");
  if (vparam && /^\d{8}$/.test(vparam)) {
    url.searchParams.delete("v");
    const qs = url.searchParams.toString();
    const target = url.pathname + (qs ? "?" + qs : "");
    res.writeHead(302, {
      "Set-Cookie": `dcx_version=${vparam}; Path=/; Max-Age=31536000`,
      Location: target,
    });
    res.end();
    return;
  }

  let p = decodeURIComponent(url.pathname);
  const verDir = path.join(root, version);
  if (!fs.existsSync(verDir)) {
    res.writeHead(404, { "Content-Type": "text/plain" });
    res.end(`Unknown version ${version} under ${root}`);
    return;
  }

  if (p.startsWith("/assets/")) {
    const rel = p.slice("/assets/".length);
    const safeBase = path.resolve(path.join(verDir, "assets"));
    const file = path.resolve(safeBase, rel);
    if (!file.startsWith(safeBase)) {
      res.writeHead(403);
      res.end();
      return;
    }
    if (fs.existsSync(file) && fs.statSync(file).isFile()) {
      let buf = fs.readFileSync(file);
      if (file.endsWith(".js")) {
        // Replace API hosts without corrupting subdomains like status.discordapp.com/api
        let s = buf.toString("utf8");
        s = s.replaceAll("https://status.discordapp.com/api", "http://" + API_TARGET);
        s = s.replaceAll("http://status.discordapp.com/api", "http://" + API_TARGET);
        s = s.replaceAll("status.discordapp.com/api", API_TARGET);
        s = s.replace(/(["'(=\s])\/\/discordapp\.com\/api/g, "$1//" + API_TARGET);
        s = s.replace(/https:\/\/discordapp\.com\/api/g, "http://" + API_TARGET);
        buf = Buffer.from(s, "utf8");
      }
      res.writeHead(200, {
        "Content-Type": MIME[path.extname(file).toLowerCase()] ?? "application/octet-stream",
        "Access-Control-Allow-Origin": "*",
        "Cache-Control": "no-cache",
      });
      res.end(buf);
      return;
    }
    // Fallback: ask Discord's CDN for legacy hashes and cache locally
    const ext = path.extname(file).toLowerCase();
    if ([".svg", ".png", ".jpg", ".gif", ".webp"].includes(ext) && !rel.includes("/")) {
      try {
        const r = await fetch(`https://canary.discord.com/assets/${path.basename(file)}`, { signal: AbortSignal.timeout(12000) });
        if (r.ok) {
          const buf = Buffer.from(await r.arrayBuffer());
          try { fs.writeFileSync(file, buf); } catch {}
          res.writeHead(200, { "Content-Type": r.headers.get("content-type") || MIME[ext], "Access-Control-Allow-Origin": "*" });
          res.end(buf);
          return;
        }
      } catch {}
    }
    res.writeHead(404, { "Content-Type": "text/plain" });
    res.end("asset not found: " + p);
    return;
  }

  const indexFile = path.join(verDir, "index.html");
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-cache" });
  res.end(htmlPatched(fs.readFileSync(indexFile, "utf8")));
});

server.listen(port, "127.0.0.1", () => {
  console.log(`DiscordCX viewer on http://localhost:${port}/channels/@me  (version ${defaultVersion}, switch via ?v=YYYYMMDD)`);
  console.log(`root: ${root}`);
});
