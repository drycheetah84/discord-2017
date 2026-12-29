#!/usr/bin/env node
// Recursively summarize every app.asar under a directory (no extraction).
// Usage: node scan_asars.mjs <root> [--read-webpack]
import fs from "node:fs";
import path from "node:path";

const root = process.argv[2];
const readWebpack = process.argv.includes("--read-webpack");
if (!root) { console.error("usage: node scan_asars.mjs <root>"); process.exit(1); }

function findAsars(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) findAsars(p, out);
    else if (e.name === "app.asar") out.push(p);
  }
  return out;
}

function openAsar(file) {
  const fd = fs.openSync(file, "r");
  const pre = Buffer.alloc(16);
  fs.readSync(fd, pre, 0, 16, 0);
  const headerPickleSize = pre.readUInt32LE(4);
  const jsonLength = pre.readUInt32LE(12);
  const jb = Buffer.alloc(jsonLength);
  fs.readSync(fd, jb, 0, jsonLength, 16);
  const header = JSON.parse(jb.toString("utf8"));
  const dataStart = 8 + headerPickleSize;
  const files = [];
  (function walk(node, rel) {
    for (const [name, e] of Object.entries(node.files ?? {})) {
      const p = rel ? `${rel}/${name}` : name;
      if (e.files) walk(e, p);
      else if (!e.link && !e.unpacked) files.push({ p, size: Number(e.size), offset: Number(e.offset) });
    }
  })(header, "");
  return {
    files,
    read(f, size = f.size) {
      const buf = Buffer.alloc(size);
      let r = 0;
      while (r < size) {
        const n = fs.readSync(fd, buf, r, size - r, dataStart + f.offset + r);
        if (n <= 0) break;
        r += n;
      }
      return buf;
    },
    close() { fs.closeSync(fd); },
  };
}

for (const file of findAsars(root)) {
  const a = openAsar(file);
  const rel = path.relative(root, file).replace(/\\/g, "/");
  const total = a.files.reduce((s, f) => s + f.size, 0);
  const top = new Map();
  for (const f of a.files) {
    const k = f.p.includes("/") ? f.p.split("/")[0] + "/" : f.p;
    top.set(k, (top.get(k) ?? 0) + f.size);
  }
  const topStr = [...top.entries()].sort((x, y) => y[1] - x[1]).slice(0, 5)
    .map(([k, v]) => `${k}:${(v / 1048576).toFixed(1)}`).join("  ");
  let main = "?", webpack = "";
  const pkg = a.files.find((f) => f.p === "package.json");
  if (pkg) {
    try { main = JSON.parse(a.read(pkg).toString("utf8")).main ?? "?"; } catch {}
  }
  if (readWebpack) {
    // look at big non-node_modules js files for webpackJsonp / app-mount markers
    const cands = a.files.filter((f) => /\.(js|html)$/i.test(f.p) && !f.p.includes("node_modules/") && f.size > 4000).sort((x, y) => y.size - x.size).slice(0, 8);
    let hits = 0, appMount = 0;
    for (const f of cands) {
      const s = a.read(f).toString("utf8");
      if (s.includes("webpackJsonp")) hits++;
      if (s.includes("app-mount")) appMount++;
    }
    webpack = `  | webpack hits=${hits} app-mount=${appMount}`;
  }
  console.log(`${rel}\n   files=${a.files.length} payload=${(total / 1048576).toFixed(1)}MB main=${main}\n   top: ${topStr}${webpack}`);
  a.close();
}
