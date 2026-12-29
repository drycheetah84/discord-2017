#!/usr/bin/env node
// Prepare the local oracle copy of the recovered 2017-11-11 web bundle:
//  - copies login.html + assets to artifacts/web-oracle
//  - rewrites the hardcoded API host (discordapp.com/api -> localhost:8080/api)
//  - strips SRI `integrity` attributes from the HTML (rewritten JS breaks hashes)
// Usage: node prepare.mjs
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const src = path.resolve(here, "../../artifacts/web-20171111");
const dst = path.resolve(here, "../../artifacts/web-oracle");
fs.rmSync(dst, { recursive: true, force: true });
fs.mkdirSync(path.join(dst, "assets"), { recursive: true });

let rewritten = 0;
for (const name of fs.readdirSync(path.join(src, "assets"))) {
  const from = path.join(src, "assets", name);
  if (!fs.statSync(from).isFile()) continue;
  const to = path.join(dst, "assets", name);
  if (name.endsWith(".js")) {
    const s = fs.readFileSync(from, "utf8");
    const n = s.split("discordapp.com/api").length - 1;
    rewritten += n;
    fs.writeFileSync(to, s.replaceAll("discordapp.com/api", "localhost:8080/api"));
  } else {
    fs.copyFileSync(from, to);
  }
}
const html = fs.readFileSync(path.join(src, "login.html"), "utf8");
const stripped = html.replace(/\s+integrity="[^"]*"/g, "");
fs.writeFileSync(path.join(dst, "login.html"), stripped);
console.log(`oracle ready in ${dst} (api host rewrites: ${rewritten}, integrity attrs stripped: ${(html.match(/integrity="/g) || []).length})`);
