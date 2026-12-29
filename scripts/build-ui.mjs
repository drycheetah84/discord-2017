#!/usr/bin/env node
// Build a self-contained 2017 Discord UI bundle (`ui-dist/`) for Tauri (desktop + iOS).
//
// Pulls the March 30, 2017 Discord snapshot (`20170330`) from Troplo/DiscordCX (never committed
// to this repo — fetched from public GitHub via sparse clone if not already on disk), copies
// only the assets the client actually loads (main bundles, lazy chunks, CSS url() icons/fonts),
// rewrites API host calls to `window.__DS2017_API_BASE__`, and writes a `bootstrap.js` that
// lets the user point the client at any Go backend server (localhost on desktop, LAN IP on iOS).
//
// Usage:
//   node scripts/build-ui.mjs [--src <path-to-20170330>] [--out ui-dist] [--variant 2017e|original]

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
process.chdir(rootDir);

let src = opt("--src", process.env.DCX_SRC || null);
const outDir = path.resolve(opt("--out", "ui-dist"));
const variant = opt("--variant", process.env.UI_VARIANT || "2017e");
const defaultServerUrl = opt("--default-server", process.env.DS2017_DEFAULT_SERVER || "");

function exists(p) { return fs.existsSync(p) && fs.statSync(p).isDirectory(); }

function findSource() {
  if (src && exists(path.join(src, "assets"))) return path.resolve(src);
  const home = process.env.USERPROFILE || process.env.HOME || "";
  const candidates = [
    path.join(rootDir, "vendor", "20170330"),
    path.join(rootDir, ".cache", "dcx-repo", "20170330"),
    home ? path.join(home, "Downloads", "DiscordCX-master", "DiscordCX-master", "20170330") : "",
    home ? path.join(home, "Downloads", "DiscordCX", "20170330") : "",
  ].filter(Boolean);
  for (const c of candidates) {
    if (exists(path.join(c, "assets"))) return c;
  }
  // Download GitHub source tarball via codeload and extract ONLY `20170330/`
  // (avoids git partial-clone bugs and avoids other folders' invalid Windows '?' filenames).
  const cacheDir = path.join(rootDir, ".cache");
  const tgz = path.join(cacheDir, "dcx-master.tar.gz");
  const extractRoot = path.join(cacheDir, "dcx-tar");
  if (exists(path.join(extractRoot, "DiscordCX-master", "20170330", "assets"))) {
    return path.join(extractRoot, "DiscordCX-master", "20170330");
  }
  console.log("[ui] Fetching Troplo/DiscordCX tarball (20170330 subset)...");
  fs.mkdirSync(cacheDir, { recursive: true });
  const curlBin = process.platform === "win32" ? "curl.exe" : "curl";
  execFileSync(curlBin, ["-sS", "-L", "--retry", "3", "--fail", "-m", "600", "https://codeload.github.com/Troplo/DiscordCX/tar.gz/refs/heads/master", "-o", tgz], { stdio: "inherit" });
  fs.mkdirSync(extractRoot, { recursive: true });
  execFileSync("tar", ["-xzf", tgz, "-C", extractRoot, "DiscordCX-master/20170330"], { stdio: "inherit" });
  if (!exists(path.join(extractRoot, "DiscordCX-master", "20170330", "assets"))) {
    throw new Error("Failed to extract 20170330 from DiscordCX tarball");
  }
  return path.join(extractRoot, "DiscordCX-master", "20170330");
}

src = findSource();
const assetsSrc = path.join(src, "assets");
const assetsOut = path.join(outDir, "assets");
fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(assetsOut, { recursive: true });

const isOriginal = variant === "original";
const runtimeName = isOriginal ? "1e3a58e490f0498f9c54.js" : "2017e-1e3a58e490f0498f9c54.js";
const mainName = isOriginal ? "698a2e2c2da29ea18204.js" : "2017e-698a2e2c2da29ea18204.js";
const cssName = "698a2e2c2da29ea18204.css";
const iconName = "07dca80a102d4149e9736d4b162cff6f.ico";

const rtSrc = path.join(assetsSrc, runtimeName);
const mainSrc = path.join(assetsSrc, mainName);
if (!fs.existsSync(rtSrc) || !fs.existsSync(mainSrc)) {
  throw new Error(`Missing bundles in ${assetsSrc}: ${runtimeName} / ${mainName}`);
}
const rtText = fs.readFileSync(rtSrc, "utf8");
const mainText = fs.readFileSync(mainSrc, "utf8");
const cssText = fs.existsSync(path.join(assetsSrc, cssName)) ? fs.readFileSync(path.join(assetsSrc, cssName), "utf8") : "";

const toCopy = new Set([runtimeName, mainName, cssName, iconName]);

// 1. Lazy chunks from webpack runtime chunk map (object literal after `"."+` in script src builder)
const srcMap = rtText.match(/\.src\s*=\s*[^;]*?["']\.["']\s*\+\s*(\{[^}]*\})\s*\[/);
if (srcMap) {
  for (const m of srcMap[1].matchAll(/["']?(\d+)["']?\s*:\s*["']([0-9a-f]{16,24})["']/g)) {
    const fn = `${m[1]}.${m[2]}.js`;
    if (fs.existsSync(path.join(assetsSrc, fn))) toCopy.add(fn);
  }
}

// 2. Files referenced via CSS url(...)
for (const m of cssText.matchAll(/url\(\s*['"]?([^)'"]+)['"]?\s*\)/g)) {
  let u = m[1].trim();
  if (/^(data:|https?:)/i.test(u)) continue;
  u = u.split("?")[0].split("#")[0];
  const base = u.replace(/^\/assets\//, "").replace(/^\.\.\//, "").replace(/^\.\//, "");
  if (base && !base.includes("..")) toCopy.add(base);
}

// 3. Hashed static assets referenced anywhere in bundles/CSS (file-loader 32-hex hashes + workers)
const allSrc = rtText + "\n" + mainText + "\n" + cssText;
for (const m of allSrc.matchAll(/[0-9a-f]{32}\.(?:png|svg|jpg|jpeg|gif|webp|woff|woff2|ico|mp3|ogg|webm|mp4)/g)) {
  if (fs.existsSync(path.join(assetsSrc, m[0]))) toCopy.add(m[0]);
}
for (const m of allSrc.matchAll(/[0-9a-f]{16,24}\.worker\.js/g)) {
  if (fs.existsSync(path.join(assetsSrc, m[0]))) toCopy.add(m[0]);
}

let copied = 0, bytes = 0, missing = 0;
const apiBaseExpr = "(window.__DS2017_API_BASE__ || 'http://127.0.0.1:8080/api')";
function patchJs(s) {
  // Status API -> our Go API base (avoids HTTPS/CORS errors against real Discord status)
  s = s.replace(/["']https?:\/\/status\.discordapp\.com\/api["']/g, apiBaseExpr);
  s = s.replace(/["']\/\/status\.discordapp\.com\/api["']/g, apiBaseExpr);
  // Exact API base expressions -> configured absolute API base (scheme-safe on tauri://)
  s = s.replace(/location\.protocol\s*\+\s*["']\/\/discordapp\.com\/api["']/g, apiBaseExpr);
  s = s.replace(/["']https?:\/\/discordapp\.com\/api["']/g, apiBaseExpr);
  s = s.replace(/["']\/\/discordapp\.com\/api["']/g, apiBaseExpr);
  // CDN always over https
  s = s.replace(/location\.protocol\s*\+\s*["']\/\/cdn\.discordapp\.com["']/g, '"https://cdn.discordapp.com"');
  return s;
}

for (const name of toCopy) {
  if (/\.(js|css)\.\d+$/.test(name) || name.includes("..")) continue;
  let actual = name;
  let from = path.join(assetsSrc, actual);
  // Some webpack builds name lazy chunks `<hash>.js` without `<id>.` prefix.
  if (!fs.existsSync(from)) {
    const m = name.match(/^\d+\.([0-9a-f]{16,24}\.js)$/);
    if (m && fs.existsSync(path.join(assetsSrc, m[1]))) {
      actual = m[1];
      from = path.join(assetsSrc, actual);
    }
  }
  if (!fs.existsSync(from) || !fs.statSync(from).isFile()) { missing++; continue; }
  const toName = name.match(/^\d+\.([0-9a-f]{16,24}\.js)$/) ? name.replace(/^\d+\./, "") : name;
  const to = path.join(assetsOut, toName);
  fs.mkdirSync(path.dirname(to), { recursive: true });
  if (toName.endsWith(".js")) {
    fs.writeFileSync(to, patchJs(fs.readFileSync(from, "utf8")), "utf8");
  } else {
    fs.copyFileSync(from, to);
  }
  copied++;
  bytes += fs.statSync(to).size;
}

// Bounded, concurrent fallback for missing small icons/images from legacy CDN (max 40 files).
async function fetchMissingImages() {
  const cands = [...toCopy]
    .filter((n) => /\.(svg|png)$/i.test(n) && !fs.existsSync(path.join(assetsOut, n)))
    .slice(0, 40);
  let idx = 0;
  async function worker() {
    while (idx < cands.length) {
      const n = cands[idx++];
      try {
        const r = await fetch(`https://canary.discord.com/assets/${n}`, { signal: AbortSignal.timeout(3000) });
        if (r.ok) {
          const buf = Buffer.from(await r.arrayBuffer());
          fs.writeFileSync(path.join(assetsOut, n), buf);
          copied++;
          bytes += buf.length;
        }
      } catch {}
    }
  }
  await Promise.all(Array.from({ length: 8 }, () => worker()));
}
await fetchMissingImages();

const totalMB = (bytes / 1048576).toFixed(1);
console.log(`[ui] variant=${variant} copied ${copied} assets (${totalMB} MB), skipped ${missing} unarchived refs -> ${outDir}`);

// index.html + bootstrap.js (with iOS/remote server configuration screen)
const indexHtml = `<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no, viewport-fit=cover" />
  <meta name="apple-mobile-web-app-capable" content="yes" />
  <meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" />
  <title>Discord</title>
  <link rel="icon" href="/assets/${iconName}" />
</head>
<body style="margin:0;background:#2f3136;color:#dcddde;font-family:Whitney,'Helvetica Neue',Helvetica,Arial,sans-serif;">
  <div id="app-mount"></div>
  <script>
    window.__require = undefined;
    window.__OVERLAY__ = false;
  </script>
  <script src="/bootstrap.js"></script>
</body>
</html>
`;

const bootstrapJs = `// Configures server connection & loads the 2017 Discord web bundle.
(function () {
  var q = new URLSearchParams(location.search);
  var qServer = q.get('server');
  var savedServer = null;
  try { savedServer = localStorage.getItem('ds2017_server'); } catch (e) {}
  var isMobile = /iPhone|iPad|iPod|Android/i.test(navigator.userAgent || '');
  var defaultServer = '" + JSON.stringify(defaultServerUrl || "http://127.0.0.1:8080") + "';

  function normalize(s) {
    s = (s || '').trim();
    if (!s) return '';
    if (!/^https?:\\/\\//i.test(s)) s = 'http://' + s;
    return s.replace(/\\/+$/, '');
  }

  function applyServer(serverBase, token, gwOverride) {
    serverBase = normalize(serverBase) || 'http://127.0.0.1:8080';
    window.__DS2017_API_BASE__ = serverBase + '/api';
    var wsBase = serverBase.replace(/^http/i, 'ws').replace(/:8080$/, ':8081');
    var gw = gwOverride || q.get('gateway') || wsBase;
    try {
      localStorage.setItem('ds2017_server', serverBase);
      localStorage.setItem('gatewayURL', JSON.stringify(gw));
      if (token) localStorage.setItem('token', JSON.stringify(token));
      else if (!localStorage.getItem('token')) localStorage.setItem('token', JSON.stringify('fixture-token'));
    } catch (e) {}
  }

  function loadScripts(serverBase, token, gwOverride) {
    applyServer(serverBase, token, gwOverride);
    var overlay = document.getElementById('ds-config');
    if (overlay) overlay.remove();
    var link = document.createElement('link');
    link.rel = 'stylesheet';
    link.href = '/assets/${cssName}';
    document.head.appendChild(link);
    var s1 = document.createElement('script');
    s1.src = '/assets/${runtimeName}';
    s1.onload = function () {
      var s2 = document.createElement('script');
      s2.src = '/assets/${mainName}';
      document.body.appendChild(s2);
    };
    document.body.appendChild(s1);
  }

  function showConfig(initial, message) {
    var wrap = document.createElement('div');
    wrap.id = 'ds-config';
    wrap.style.cssText = 'position:fixed;inset:0;z-index:99999;background:#2f3136;display:flex;align-items:center;justify-content:center;font-family:Whitney,Helvetica Neue,Helvetica,Arial,sans-serif;';
    wrap.innerHTML =
      '<div style="background:#36393f;width:400px;max-width:90vw;border-radius:5px;padding:28px 30px;box-shadow:0 8px 24px rgba(0,0,0,.35);">' +
        '<div style="font-size:24px;font-weight:600;color:#fff;text-align:center;margin-bottom:6px;">Connect to Server</div>' +
        '<div style="font-size:15px;color:#b9bbbe;text-align:center;margin-bottom:22px;">Point Discord 2017 at your Go backend address.</div>' +
        '<label style="display:block;font-size:12px;font-weight:600;color:#b9bbbe;text-transform:uppercase;margin-bottom:8px;">Server URL</label>' +
        '<input id="ds-server-input" type="url" placeholder="http://192.168.1.50:8080" value="' + (initial || '') + '" style="width:100%;box-sizing:border-box;height:40px;padding:0 10px;border-radius:3px;border:none;background:#202225;color:#dcddde;font-size:15px;outline:none;margin-bottom:14px;" />' +
        '<label style="display:block;font-size:12px;font-weight:600;color:#b9bbbe;text-transform:uppercase;margin-bottom:8px;">Token (optional — defaults to emulator token)</label>' +
        '<input id="ds-token-input" type="text" placeholder="fixture-token" style="width:100%;box-sizing:border-box;height:40px;padding:0 10px;border-radius:3px;border:none;background:#202225;color:#dcddde;font-size:14px;outline:none;margin-bottom:16px;" />' +
        '<div id="ds-err" style="color:#f04747;font-size:13px;min-height:18px;margin-bottom:8px;">' + (message || '') + '</div>' +
        '<button id="ds-connect-btn" style="width:100%;height:42px;border:none;border-radius:3px;background:#7289da;color:#fff;font-size:16px;font-weight:600;cursor:pointer;">Connect</button>' +
      '</div>';
    document.body.appendChild(wrap);
    var inp = wrap.querySelector('#ds-server-input');
    var btn = wrap.querySelector('#ds-connect-btn');
    function go() {
      var v = normalize(inp.value);
      if (!v) { wrap.querySelector('#ds-err').textContent = 'Enter a server URL (e.g. http://192.168.1.20:8080)'; return; }
      var tok = wrap.querySelector('#ds-token-input').value.trim();
      btn.textContent = 'Connecting...';
      fetch(v + '/api/v6/gateway', { headers: { 'Authorization': tok || 'fixture-token' } })
        .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
        .then(function (j) { loadScripts(v, tok || undefined, j && j.url ? j.url : undefined); })
        .catch(function () {
          btn.textContent = 'Trying...';
          loadScripts(v, tok || undefined);
        });
    }
    btn.onclick = go;
    wrap.querySelector('#ds-server-input').onkeydown = function (e) { if (e.key === 'Enter') go(); };
    setTimeout(function () { try { inp.focus(); } catch (e) {} }, 100);
  }

  var initialServer = normalize(qServer || savedServer || defaultServer);
  if (qServer) {
    try { localStorage.setItem('ds2017_server', initialServer); } catch (e) {}
  }
  if (!initialServer || q.get('config') === '1') {
    showConfig(initialServer || 'http://');
  } else {
    // Quick health check with short timeout; fall back to config UI if unreachable.
    var done = false;
    var timer = setTimeout(function () { if (!done) { done = true; showConfig(initialServer, 'Server did not respond — check address or Wi-Fi network.'); } }, 4000);
    fetch(initialServer + '/api/v6/gateway', { signal: typeof AbortController !== 'undefined' ? (function () { var c = new AbortController(); setTimeout(function () { try { c.abort(); } catch (e) {} }, 3500); return c.signal; })() : undefined })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
      .then(function (j) { if (!done) { done = true; clearTimeout(timer); loadScripts(initialServer, undefined, j && j.url ? j.url : undefined); } })
      .catch(function () { if (!done) { done = true; clearTimeout(timer); showConfig(initialServer, 'Could not reach ' + initialServer + ' — make sure the Go server is running on your PC and both devices share Wi-Fi.'); } });
  }
})();
`;

fs.writeFileSync(path.join(outDir, "index.html"), indexHtml, "utf8");
fs.writeFileSync(path.join(outDir, "bootstrap.js"), bootstrapJs, "utf8");
console.log("[ui] wrote index.html and bootstrap.js");
