#!/usr/bin/env node
// Slow, polite retry for Wayback chunks that failed with HTTP 429.
// Usage: node wayback_retry.mjs [--delay 2500] [--timestamp 20171111035145]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const assetsDir = path.resolve(here, "../../artifacts/web-20171111/assets");
const reportPath = path.resolve(assetsDir, "../wayback_chunks_report.json");
const report = JSON.parse(fs.readFileSync(reportPath, "utf8"));
const delay = Number(opt("--delay", "2500"));
const stamp = opt("--timestamp", "20171111035145");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function get(url, asText, timeout = 60000) {
  let lastErr;
  for (let t = 0; t < 4; t++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(timeout), headers: { "User-Agent": "Mozilla/5.0 (research; 2017 discord web bundle recovery)" } });
      if (res.status === 404) return { notFound: true };
      if (res.status === 429) { await sleep(15000 * (t + 1)); lastErr = new Error("HTTP 429"); continue; }
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return asText ? { text: await res.text() } : { buf: Buffer.from(await res.arrayBuffer()) };
    } catch (e) { lastErr = e; await sleep(4000 * (t + 1)); }
  }
  throw lastErr;
}

const todo = report.failed.map((f) => f.name);
const stillFailed = [];
const ok = [];
const nf = [];
for (const name of todo) {
  const dest = path.join(assetsDir, name);
  if (fs.existsSync(dest)) { ok.push({ name, snapshot: "existing" }); continue; }
  try {
    await sleep(delay);
    const av = await get(`https://archive.org/wayback/available?url=discordapp.com/assets/${name}&timestamp=${stamp}`, true);
    const snap = av.text ? JSON.parse(av.text).archived_snapshots?.closest : null;
    if (!snap || snap.status !== "200") { nf.push(name); console.log(`[none] ${name}`); continue; }
    await sleep(delay);
    const dl = await get(`https://web.archive.org/web/${snap.timestamp}id_/https://discordapp.com/assets/${name}`, false, 120000);
    if (dl.notFound || /^\s*<(?:!doctype|html)/i.test(dl.buf.subarray(0, 100).toString("utf8"))) { nf.push(name); console.log(`[none] ${name}`); continue; }
    fs.writeFileSync(dest, dl.buf);
    ok.push({ name, snapshot: snap.timestamp, bytes: dl.buf.length });
    console.log(`[ok] ${name} ${dl.buf.length}B @${snap.timestamp}`);
  } catch (e) {
    stillFailed.push({ name, error: String(e) });
    console.log(`[fail] ${name}: ${e}`);
  }
}
report.failed = stillFailed;
report.recovered.push(...ok);
report.notFound.push(...nf);
fs.writeFileSync(reportPath, JSON.stringify(report, null, 2));
console.log(`retry done: ok=${ok.length} none=${nf.length} failed=${stillFailed.length}`);
