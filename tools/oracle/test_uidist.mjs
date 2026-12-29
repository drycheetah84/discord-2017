import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { chromium } from "playwright-core";

const root = path.resolve(process.argv[2] || "ui-dist");
const mime = { ".html":"text/html; charset=utf-8", ".js":"application/javascript; charset=utf-8", ".css":"text/css; charset=utf-8", ".svg":"image/svg+xml", ".png":"image/png", ".ico":"image/x-icon", ".woff":"font/woff", ".woff2":"font/woff2", ".ttf":"font/ttf", ".json":"application/json" };
const server = http.createServer((req, res) => {
  const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const f = path.join(root, p === "/" ? "index.html" : p);
  if (!fs.existsSync(f) || fs.statSync(f).isDirectory()) {
    if (p.startsWith("/assets/") || p.includes(".")) { res.writeHead(404); res.end("not found: "+p); return; }
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(fs.readFileSync(path.join(root, "index.html")));
    return;
  }
  res.writeHead(200, { "Content-Type": mime[path.extname(f)] || "application/octet-stream" });
  res.end(fs.readFileSync(f));
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const port = server.address().port;

const browser = await chromium.launch({ executablePath: "C:/Program Files/Google/Chrome/Application/chrome.exe", headless: true, args: ["--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
page.on("pageerror", (e) => console.log("[pageerror]", String(e.message || e).slice(0, 160)));
page.on("requestfailed", (r) => console.log("[reqfail]", r.url().slice(0,100), r.failure()?.errorText));
page.on("response", (r) => { if (r.status() >= 400) console.log(`[${r.status()}]`, r.url().slice(0, 120)); });
await page.goto(`http://127.0.0.1:${port}/`, { waitUntil: "domcontentloaded" });
await page.waitForTimeout(8000);
for (let i=0;i<3;i++){ await page.keyboard.press("Escape"); await page.waitForTimeout(200); }
try { await page.locator('.guild-inner').nth(1).click({ timeout: 3000 }); } catch (e) { console.log("guild click", String(e.message||e).slice(0,100)); }
await page.waitForTimeout(1200);
try { await page.locator('span.channel-name:visible').filter({ hasText: /^general$/ }).first().click({ timeout: 4000 }); } catch (e) { console.log("channel click", String(e.message||e).slice(0,100)); }
await page.waitForTimeout(3500);
await page.screenshot({ path: "artifacts/oracle/tauri-uidist-test.png" });
const txt = await page.evaluate(() => document.body.innerText.replace(/\s+/g," ").slice(0, 350));
console.log("TEXT:", txt);
await browser.close();
server.close();
