import { chromium } from "playwright-core";
const browser = await chromium.launch({ executablePath: "C:/Program Files/Google/Chrome/Application/chrome.exe", headless: true, args: ["--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
page.on("pageerror", (e) => console.log("[pageerror]", String(e.message || e).slice(0, 200)));
page.on("response", (r) => { if (r.status() >= 400 && r.url().includes("api/")) console.log(`[${r.status()}]`, r.url()); });
await page.goto("http://localhost:24100/channels/@me", { waitUntil: "domcontentloaded" });
await page.waitForTimeout(6000);
// Dismiss any changelog / notice popups
for (let i = 0; i < 3; i++) {
  await page.keyboard.press("Escape");
  await page.waitForTimeout(300);
  const closeBtns = page.locator('.close, [class*="closeButton"]:visible, button[aria-label*="Close" i]:visible');
  if (await closeBtns.count() > 0) {
    try { await closeBtns.first().click({ timeout: 1000 }); } catch {}
  }
}
await page.screenshot({ path: "artifacts/oracle/dcx-before-click.png" });
// Click the first guild icon with title/aria-label containing Discord 2017, else second guild circle
try {
  const guilds = page.locator('.guild-inner');
  console.log("guild count:", await guilds.count());
  if (await guilds.count() >= 2) await guilds.nth(1).click({ timeout: 3000 });
} catch (e) { console.log("guild click:", String(e.message || e).slice(0, 150)); }
await page.waitForTimeout(2000);
try {
  const ch = page.locator('span.channel-name:visible').filter({ hasText: /^general$/ }).first();
  await ch.click({ timeout: 4000 });
  console.log("clicked visible general");
} catch (e) { console.log("channel click failed:", String(e.message || e).slice(0, 200)); }
await page.waitForTimeout(4000);
await page.screenshot({ path: "artifacts/oracle/dcx-chat-opened.png" });
const txt = await page.evaluate(() => ({ path: location.pathname, text: document.body.innerText.replace(/\s+/g, " ").slice(0, 500) }));
console.log(JSON.stringify(txt, null, 1));
await browser.close();
