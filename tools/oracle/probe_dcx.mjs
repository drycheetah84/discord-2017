#!/usr/bin/env node
// Probe DiscordCX viewer with full pageerror stacks and network status.
import { chromium } from "playwright-core";

const exe = "C:/Program Files/Google/Chrome/Application/chrome.exe";
const route = process.argv[2] || "/channels/@me";
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--no-sandbox"] });
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
const page = await ctx.newPage();
page.on("pageerror", (e) => console.log("[pageerror]", e.stack || String(e)));
page.on("console", (m) => { if (m.type() === "error") console.log("[console.error]", m.text().slice(0, 250)); });
page.on("response", (r) => { if (r.status() >= 400 && !r.url().includes(".js")) console.log(`[${r.status()}]`, r.url()); });
page.on("requestfailed", (r) => console.log("[reqfail]", r.url(), r.failure()?.errorText));
await page.goto("http://localhost:24100" + route, { waitUntil: "domcontentloaded" });
await page.waitForTimeout(Number(process.argv[3] || 8000));
await page.screenshot({ path: "artifacts/oracle/dcx-probe.png" });
const info = await page.evaluate(() => ({
  path: location.pathname,
  text: document.body.innerText.replace(/\s+/g, " ").slice(0, 500),
}));
console.log(JSON.stringify(info, null, 1));
await browser.close();
