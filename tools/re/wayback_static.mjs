#!/usr/bin/env node
// Fetch static /assets files (svg, png, woff, webm, worker js, ...) of the 2017-11-11 build
// from the Wayback Machine using exact CDX lookups. Sequential + polite.
// Usage: node wayback_static.mjs [--list ../../artifacts/oracle/missing-assets.txt] [--delay 1200]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const assetsDir = path.resolve(here, "../../artifacts/web-20171111/assets");
const listPath = path.resolve(opt("--list", path.join(here, "../../artifacts/oracle/missing-assets.txt")));
const delay = Number(opt("--delay", "1200"));
const files = fs.readFileSync(listPath, "utf8").split(/\r?\n/).map((s) => s.trim()).filter((s) => s && !/^\d+\.[0-9a-f]{20}\.js$/.test(s));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function get(url, timeout, asText) {
  let last;
  for (let t = 0; t < 4; t++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(timeout), headers: { "User-Agent": "Mozilla/5.0" } });
      if (res.status === 404) return null;
      if (res.status === 429) { console.log(`  [429] wait ${8 * (t + 1)}s`); await sleep(8000 * (t + 1)); last = new Error("429"); continue; }
      if (!res.ok) { last = new Error("HTTP " + res.status); await sleep(1500 * (t + 1)); continue; }
      return asText ? await res.text() : Buffer.from(await res.arrayBuffer());
    } catch (e) { last = e; await sleep(2000 * (t + 1)); }
  }
  throw last;
}

let ok = 0, miss = 0, fail = 0;
for (const name of files) {
  const dest = path.join(assetsDir, name);
  if (fs.existsSync(dest) && fs.statSync(dest).size > 20) { console.log(`[have] ${name}`); continue; }
  try {
    const text = await get(`https://web.archive.org/cdx/search/cdx?url=discordapp.com/assets/${name}&output=text&fl=timestamp,original,statuscode,length&limit=10`, 45000, true);
    const lines = (text || "").split(/\r?\n/).filter((l) => /^\d{14} /.test(l)).map((l) => l.split(" ")).filter((p) => p[2] === "200");
    if (lines.length === 0) { console.log(`[not archived] ${name}`); miss++; await sleep(delay); continue; }
    // prefer capture closest to Nov 11 2017
    let best = lines[0];
    for (const c of lines) if (Math.abs(Number(c[0].slice(0, 8)) - 20171111) < Math.abs(Number(best[0].slice(0, 8)) - 20171111)) best = c;
    const buf = await get(`https://web.archive.org/web/${best[0]}id_/https://discordapp.com/assets/${name}`, 120000, false);
    if (!buf || buf.length === 0) { console.log(`[fail dl] ${name}`); fail++; await sleep(delay); continue; }
    fs.writeFileSync(dest, buf);
    console.log(`[ok] ${name} ${buf.length}B @${best[0]}`);
    ok++;
  } catch (e) {
    console.log(`[error] ${name}: ${e}`);
    fail++;
  }
  await sleep(delay);
}
console.log(`static assets done: ok=${ok} missing=${miss} fail=${fail} of ${files.length}`);
