#!/usr/bin/env node
// Exact-CDX lookup (fast, low-bandwidth) for every chunk of the 2017-11-11 build (7157).
// For each chunk filename queries the Wayback CDX API for captures, then downloads the
// first 200 capture that isn't already on disk.
// Usage: node wayback_exact.mjs [--concurrency 3] [--ids 35,37,39] [--dry]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const wbDir = path.resolve(here, "../../artifacts/web-20171111/wayback");
const assetsDir = path.resolve(here, "../../artifacts/web-20171111/assets");
const concurrency = Number(opt("--concurrency", "3"));
const onlyIds = opt("--ids", null)?.split(",").map((s) => s.trim());
const dry = args.includes("--dry");
const chunks = fs.readFileSync(path.join(wbDir, "our_chunks.txt"), "utf8").trim().split(/\r?\n/).map((l) => {
  const [id, hash, file] = l.split(" ");
  return { id, hash, file };
});
const cdxPath = path.join(wbDir, "chunk_cdx.json");
const cdx = fs.existsSync(cdxPath) ? JSON.parse(fs.readFileSync(cdxPath, "utf8")) : {};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function curlText(url, timeout = 45000) {
  let last;
  for (let t = 0; t < 4; t++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(timeout), headers: { "User-Agent": "Mozilla/5.0" } });
      if (res.status === 429) { await sleep(10000 * (t + 1)); last = new Error("429"); continue; }
      if (!res.ok) { last = new Error("HTTP " + res.status); await sleep(1500 * (t + 1)); continue; }
      const text = await res.text();
      if (/<html/i.test(text.slice(0, 200))) { last = new Error("html error page"); await sleep(2000 * (t + 1)); continue; }
      return text;
    } catch (e) { last = e; await sleep(1500 * (t + 1)); }
  }
  throw last;
}

async function getChunkBuf(url, timeout = 120000) {
  let last;
  for (let t = 0; t < 3; t++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(timeout), headers: { "User-Agent": "Mozilla/5.0" } });
      if (res.status === 404) return null;
      if (!res.ok) { last = new Error("HTTP " + res.status); await sleep(3000); continue; }
      const buf = Buffer.from(await res.arrayBuffer());
      if (/^\s*<(?:!doctype|html)/i.test(buf.subarray(0, 100).toString("utf8"))) return null;
      return buf;
    } catch (e) { last = e; await sleep(3000); }
  }
  throw last;
}

const todo = chunks.filter((c) => onlyIds ? onlyIds.includes(c.id) : !cdx[c.file]);
let idx = 0;
let recovered = 0, found = 0;
async function worker() {
  while (idx < todo.length) {
    const c = todo[idx++];
    const dest = path.join(assetsDir, c.file);
    if (fs.existsSync(dest)) continue;
    try {
      const text = await curlText(`https://web.archive.org/cdx/search/cdx?url=discordapp.com/assets/${c.file}&output=text&fl=timestamp,original,statuscode,length&limit=10`);
      const lines = text.split(/\r?\n/).filter((l) => /^\d{14} /.test(l));
      cdx[c.file] = lines;
      const ok = lines.map((l) => l.split(" ")).filter((p) => p[2] === "200");
      if (ok.length === 0) { console.log(`[not archived] ${c.id} ${c.file}`); continue; }
      found++;
      if (dry) { console.log(`[archived] ${c.id} ${c.file} -> ${ok[0][0]} (${ok[0][3]}B)`); continue; }
      for (const p of ok) {
        const buf = await getChunkBuf(`https://web.archive.org/web/${p[0]}id_/https://web.archive.org/web/${p[0]}id_/https://discordapp.com/assets/${c.file}`.replace("https://web.archive.org/web/" + p[0] + "id_/https://web.archive.org/web/" + p[0] + "id_/", "https://web.archive.org/web/" + p[0] + "id_/"));
        if (!buf) continue;
        fs.writeFileSync(dest, buf);
        recovered++;
        console.log(`[recovered] ${c.id} ${c.file} ${buf.length}B @${p[0]}`);
        break;
      }
      if (!fs.existsSync(dest)) console.log(`[download failed] ${c.id} ${c.file} captures=${ok.map((p) => p[0]).join(",")}`);
    } catch (e) {
      console.log(`[error] ${c.id} ${c.file}: ${e}`);
    }
    fs.writeFileSync(cdxPath, JSON.stringify(cdx, null, 1));
    await sleep(400);
  }
}
await Promise.all(Array.from({ length: concurrency }, () => worker()));
fs.writeFileSync(cdxPath, JSON.stringify(cdx, null, 1));
console.log(`done: found=${found} recovered=${recovered} checked=${todo.length}`);
