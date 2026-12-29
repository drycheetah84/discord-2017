#!/usr/bin/env node
// Recover lazy webpack chunks for the archived 2017-11-11 Discord web build from the Wayback Machine.
// Usage: node wayback_chunks.mjs [--concurrency N] [--timestamp TS] [--out DIR] [--runtime FILE]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = opt("--out", path.resolve(here, "../../artifacts/web-20171111/assets"));
const runtimeFile = opt("--runtime", path.join(outDir, "e6d6455287ec7897c099.js"));
const stamp = opt("--timestamp", "20171111035145");
const concurrency = Number(opt("--concurrency", "5"));

const rt = fs.readFileSync(runtimeFile, "utf8");
const mapMatch = rt.match(/\{(0:"[0-9a-f]+".*?)\}\[e\]/);
if (!mapMatch) { console.error("chunk map not found in runtime"); process.exit(1); }
const pairs = [...mapMatch[1].matchAll(/(\d+):"([0-9a-f]+)"/g)].map((m) => [Number(m[1]), m[2]]);
const present = new Set(["117", "118"]); // shipped in HTML

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function fetchWithRetry(url, { asText = false, tries = 4, timeout = 45000 } = {}) {
  let lastErr;
  for (let t = 0; t < tries; t++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(timeout), headers: { "User-Agent": "Mozilla/5.0 (research; 2017 discord web bundle recovery)" } });
      if (res.status === 404) return { notFound: true };
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return asText ? { text: await res.text() } : { buf: Buffer.from(await res.arrayBuffer()) };
    } catch (e) {
      lastErr = e;
      await sleep(800 * (t + 1));
    }
  }
  throw lastErr;
}

const reportPath = path.join(outDir, "..", "wayback_chunks_report.json");
const report = { recovered: [], notFound: [], failed: [] };
const queue = pairs.filter(([id]) => !present.has(String(id)) && !fs.existsSync(path.join(outDir, `${id}.${pairs.find(p => p[0] === id)[1]}.js`)));

let idx = 0;
async function worker() {
  while (idx < queue.length) {
    const [id, hash] = queue[idx++];
    const name = `${id}.${hash}.js`;
    const dest = path.join(outDir, name);
    try {
      const av = await fetchWithRetry(`https://archive.org/wayback/available?url=discordapp.com/assets/${name}&timestamp=${stamp}`, { asText: true });
      if (!av.text) throw new Error("empty availability");
      const snap = JSON.parse(av.text).archived_snapshots?.closest;
      if (!snap || snap.status !== "200") { report.notFound.push(name); continue; }
      const rawTs = snap.timestamp;
      const dl = await fetchWithRetry(`https://web.archive.org/web/${rawTs}id_/https://discordapp.com/assets/${name}`, { timeout: 120000 });
      if (dl.notFound) { report.notFound.push(name); continue; }
      const head = dl.buf.subarray(0, 200).toString("utf8");
      if (/^\s*<(?:!doctype|html)/i.test(head)) { report.notFound.push(name); continue; }
      fs.writeFileSync(dest, dl.buf);
      report.recovered.push({ name, snapshot: rawTs, bytes: dl.buf.length });
      console.log(`[ok] ${name}  ${dl.buf.length}B  @${rawTs}`);
    } catch (e) {
      report.failed.push({ name, error: String(e) });
      console.log(`[fail] ${name}: ${e}`);
    }
    await sleep(150);
  }
}
await Promise.all(Array.from({ length: concurrency }, () => worker()));
fs.writeFileSync(reportPath, JSON.stringify(report, null, 2));
console.log(`done: recovered=${report.recovered.length} notFound=${report.notFound.length} failed=${report.failed.length}`);
