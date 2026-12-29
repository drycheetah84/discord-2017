#!/usr/bin/env node
// Summarize an Electron app.asar without extracting it.
// Usage: node asar_info.mjs <app.asar> [--grep <regex>] [--max <n>]
import fs from "node:fs";
import path from "node:path";

const [, , asarPath, ...rest] = process.argv;
if (!asarPath) {
  console.error("usage: node asar_info.mjs <app.asar> [--grep <regex>] [--max <n>]");
  process.exit(1);
}
let grep = null, max = 12;
for (let i = 0; i < rest.length; i++) {
  if (rest[i] === "--grep") grep = new RegExp(rest[i + 1], "i");
  if (rest[i] === "--max") max = Number(rest[i + 1]);
}

const fd = fs.openSync(asarPath, "r");
const prefix = Buffer.alloc(16);
fs.readSync(fd, prefix, 0, 16, 0);
const headerPickleSize = prefix.readUInt32LE(4);
const jsonLength = prefix.readUInt32LE(12);
const jsonBuf = Buffer.alloc(jsonLength);
fs.readSync(fd, jsonBuf, 0, jsonLength, 16);
const header = JSON.parse(jsonBuf.toString("utf8"));
const dataStart = 8 + headerPickleSize;

const files = [];
function walk(node, rel) {
  for (const [name, e] of Object.entries(node.files ?? {})) {
    const p = rel ? `${rel}/${name}` : name;
    if (e.files) walk(e, p);
    else if (!e.link && !e.unpacked) files.push({ p, size: Number(e.size), offset: Number(e.offset) });
  }
}
walk(header, "");
const fileSize = fs.fstatSync(fd).size;
const offsetsOk = files.every((f) => Number.isFinite(f.offset));

const top = new Map();
for (const f of files) {
  const k = f.p.includes("/") ? f.p.split("/")[0] + "/" : f.p;
  top.set(k, (top.get(k) ?? 0) + f.size);
}
const total = files.reduce((a, f) => a + f.size, 0);
console.log(`asar=${path.basename(path.dirname(path.dirname(asarPath)))}/${path.basename(path.dirname(asarPath))}  fileMB=${(fileSize / 1048576).toFixed(1)}  files=${files.length}  payloadMB=${(total / 1048576).toFixed(1)}`);

function readAt(offset, size) {
  const buf = Buffer.alloc(size);
  let r = 0;
  while (r < size) {
    const n = fs.readSync(fd, buf, r, size - r, dataStart + offset + r);
    if (n <= 0) break;
    r += n;
  }
  return buf;
}
const actualOffset = (f) => (offsetsOk ? f.offset : (() => {
  // fall back to sequential order only when offsets are missing
  let c = 0;
  for (const x of files) { if (x === f) return c; c += x.size; }
  return 0;
})());

const pkg = files.find((f) => f.p === "package.json");
if (pkg && offsetsOk) {
  try {
    const pj = JSON.parse(readAt(pkg.offset, pkg.size).toString("utf8"));
    console.log(`package.json: name=${pj.name} main=${pj.main} deps=${pj.dependencies ? Object.keys(pj.dependencies).join(",") : "-"}`);
  } catch (e) { console.log("package.json: <unreadable>"); }
}

console.log("top-level:");
for (const [k, v] of [...top.entries()].sort((a, b) => b[1] - a[1]).slice(0, max)) {
  console.log(`  ${(v / 1048576).toFixed(2).padStart(8)} MB  ${k}`);
}

if (grep) {
  console.log(`matches for ${grep}:`);
  const hits = files.filter((f) => grep.test(f.p)).sort((a, b) => b.size - a.size);
  for (const f of hits.slice(0, max)) console.log(`  ${(f.size / 1048576).toFixed(2).padStart(8)} MB  ${f.p}`);
  console.log(`  (${hits.length} total)`);
}
fs.closeSync(fd);
