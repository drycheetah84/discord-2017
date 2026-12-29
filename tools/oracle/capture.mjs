#!/usr/bin/env node
// Headless Chrome/Edge capture of the 2017 web bundle (oracle).
// Usage: node capture.mjs [--route /login] [--out ../../artifacts/oracle/login-1280x720.png]
//        [--width 1280] [--height 720] [--dpr 1] [--wait 4000] [--login]
import { chromium } from "playwright-core";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const flag = (name) => args.includes(name);
const here = path.dirname(fileURLToPath(import.meta.url));
const route = opt("--route", "/login");
const width = Number(opt("--width", "1280"));
const height = Number(opt("--height", "720"));
const dpr = Number(opt("--dpr", "1"));
const wait = Number(opt("--wait", "4000"));
const out = path.resolve(opt("--out", path.join(here, "../../artifacts/oracle", `login-${width}x${height}.png`)));
const base = opt("--base", "http://localhost:8090");
const exe = process.env.BROWSER || "C:/Program Files/Google/Chrome/Application/chrome.exe";
fs.mkdirSync(path.dirname(out), { recursive: true });

const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--no-sandbox", "--disable-gpu", "--autoplay-policy=no-user-gesture-required"] });
const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: dpr });
const token = opt("--token", "");
const gatewayUrl = opt("--gateway", "ws://localhost:8081");
if (token) {
  await ctx.addInitScript(([tok, gw]) => {
    try {
      localStorage.setItem("token", JSON.stringify(tok));
      localStorage.setItem("gatewayURL", JSON.stringify(gw));
    } catch (e) {
      console.error("init storage failed", e);
    }
  }, [token, gatewayUrl]);
}
const page = await ctx.newPage();
const log = (...a) => console.log(...a);
page.on("console", (m) => {
  const t = m.text();
  if (m.type() === "error") log("[console.error]", t.slice(0, 300));
  else if (flag("--verbose")) log(`[console.${m.type()}]`, t.slice(0, 200));
});
page.on("pageerror", (e) => log("[pageerror]", String(e).slice(0, 500)));
page.on("requestfailed", (r) => log("[requestfailed]", r.url().replace(base, ""), r.failure()?.errorText));
page.on("response", (r) => {
  if (r.status() >= 400) log(`[http ${r.status()}]`, r.url().replace(base, ""));
  else if (flag("--verbose")) log(`[http ${r.status()}]`, r.url().replace(base, ""));
});

await page.goto(`${base}${route}`, { waitUntil: "domcontentloaded", timeout: 30000 });
await page.waitForTimeout(wait);

if (flag("--login")) {
  const email = page.locator('input[type="email"], input[name="email"], input[autocomplete="email"], input[type="text"]').first();
  const pass = page.locator('input[type="password"]').first();
  try {
    await email.waitFor({ state: "visible", timeout: 5000 });
    await email.fill(opt("--email", "retro@discord2017.local"));
    await pass.waitFor({ state: "visible", timeout: 5000 });
    await pass.fill(opt("--password", "hunter2"));
    log("[login] filled credentials");
    await pass.press("Enter");
    await page.waitForTimeout(Number(opt("--after-login-wait", "6000")));
  } catch (e) {
    log("[login] failed to drive form:", String(e).slice(0, 200));
  }
}

const info = await page.evaluate(() => {
  const mount = document.getElementById("app-mount");
  let storageKeys = [];
  try {
    storageKeys = Object.keys(window.localStorage);
  } catch (e) {
    storageKeys = ["<unavailable: " + String(e) + ">"];
  }
  return {
    title: document.title,
    path: location.pathname,
    mountChildren: mount ? mount.children.length : -1,
    mountHtmlLen: mount ? mount.innerHTML.length : -1,
    bodyText: document.body.innerText.replace(/\s+/g, " ").slice(0, 700),
    inputs: [...document.querySelectorAll("input")].map((i) => ({ type: i.type, name: i.name, placeholder: i.placeholder, autocomplete: i.autocomplete })).slice(0, 12),
    buttons: [...document.querySelectorAll("button")].map((b) => (b.innerText || b.getAttribute("aria-label") || "").trim()).slice(0, 14),
    localStorage: storageKeys,
    classes: [...new Set([...document.querySelectorAll("[class]")].slice(0, 400).map((e) => e.className).filter((c) => typeof c === "string"))].slice(0, 25),
  };
});
log(JSON.stringify(info, null, 1));
await page.screenshot({ path: out });
log("screenshot ->", out);
await browser.close();
