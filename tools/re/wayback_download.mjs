#!/usr/bin/env node
// Download archived chunks found by wayback_exact.mjs (chunk_cdx.json), sequentially.
// Usage: node wayback_download.mjs [--delay 1500] [--only 35,37]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const opt = (name, def) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : def; };
const here = path.dirname(fileURLToPath(import.meta.url));
const wbDir = path.resolve(here, "../../artifacts/web-20171111/wayback");
const assetsDir = path.resolve(here, "../../artifacts/web-20171111/assets");
const delay = Number(opt("--delay", "1500"));
const only = opt("--only", null)?.split(",");
const cdx = JSON.parse(fs.readFileSync(path.join(wbDir, "chunk_cdx.json"), "utf8"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let ok = 0, fail = 0;
for (const [file, lines] of Object.entries(cdx)) {
  const id = file.split(".")[0];
  if (only && !only.includes(id)) continue;
  if (!lines || !Array.isArray(lines)) continue;
  const captures = lines.map((l) => l.split(" ")).filter((p) => p[2] === "200");
  if (captures.length === 0) continue;
  const dest = path.join(assetsDir, file);
  if (fs.existsSync(dest) && fs.statSync(dest).size > 200) { console.log(`[have] ${file}`); continue; }
  let done = false;
  for (const c of captures) {
    const ts = c[0];
    const url = `https://web.archive.org/web/${ts}id_/https://discordapp.com/assets/${file}`;
    for (let t = 0; t < 3 && !done; t++) {
      try {
        const res = await fetch(url, { signal: AbortSignal.timeout(150000), headers: { "User-Agent": "Mozilla/5.0" } });
        if (res.status === 429) { console.log(`[429] ${file} @${ts}, waiting`); await sleep(12000 * (t + 1)); continue; }
        if (!res.ok) { console.log(`[http ${res.status}] ${file} @${ts}`); break; }
        const buf = Buffer.from(await res.arrayBuffer());
        const head = buf.subarray(0, 120).toString("utf8");
        if (/^\s*<(?:!doctype|html)/i.test(head) || buf.length < 100) { console.log(`[bad content ${buf.length}B] ${file} @${ts}`); await sleep(2000); continue; }
        fs.writeFileSync(dest, buf);
        console.log(`[recovered] ${file} ${buf.length}B @${ts}`);
        ok++; done = true;
      } catch (e) {
        console.log(`[err] ${file} @${ts}: ${e}`);
        await sleep(3000 * (t + 1));
      }
    }
    if (done) break;
    await sleep(delay);
  }
  if (!done) { fail++; console.log(`[failed] ${file}`); }
  await sleep(delay);
}
console.log(`done ok=${ok} fail=${fail}`);
