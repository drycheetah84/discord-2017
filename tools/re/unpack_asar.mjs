#!/usr/bin/env node
// Unpack an Electron app.asar (Chromium pickle header + concatenated files).
// Usage: node unpack_asar.mjs <app.asar> <out-dir>
import fs from "node:fs";
import path from "node:path";

const [, , asarPath, outDir] = process.argv;
if (!asarPath || !outDir) {
  console.error("usage: node unpack_asar.mjs <app.asar> <out-dir>");
  process.exit(1);
}

const fd = fs.openSync(asarPath, "r");
const prefix = Buffer.alloc(16);
fs.readSync(fd, prefix, 0, 16, 0);
const headerPickleSize = prefix.readUInt32LE(4); // bytes following the first 8
const jsonLength = prefix.readUInt32LE(12);
const jsonBuf = Buffer.alloc(jsonLength);
fs.readSync(fd, jsonBuf, 0, jsonLength, 16);
const header = JSON.parse(jsonBuf.toString("utf8"));
const dataStart = 8 + headerPickleSize;
const fileSize = fs.fstatSync(fd).size;

let extracted = 0;
function readRange(offset, size) {
  const buf = Buffer.alloc(size);
  let read = 0;
  while (read < size) {
    const n = fs.readSync(fd, buf, read, size - read, dataStart + offset + read);
    if (n <= 0) throw new Error(`short read at ${offset}`);
    read += n;
  }
  return buf;
}

fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });

function collect(node, rel, out) {
  for (const [name, entry] of Object.entries(node.files ?? {})) {
    const p = path.join(rel, name);
    if (entry.files) {
      fs.mkdirSync(path.join(outDir, p), { recursive: true });
      collect(entry, p, out);
    } else if (entry.link) {
      fs.symlinkSync(entry.link, path.join(outDir, p));
    } else if (entry.unpacked) {
      console.log(`[unpacked] ${p} (lives in app.asar.unpacked)`);
    } else {
      out.push({ p, entry });
    }
  }
}

// Offsets are usually explicit; sequential traversal order is the fallback.
let cursor = 0;
const flat = [];
collect(header, "", flat);
const hasOffsets = flat.every((f) => typeof f.entry.offset === "string" || typeof f.entry.offset === "number");
let total = 0;
for (const { p, entry } of flat) {
  const off = hasOffsets ? Number(entry.offset) : cursor;
  const size = Number(entry.size);
  if (off + size > fileSize - dataStart) {
    console.warn(`[skip] ${p}: out of range (off=${off}, size=${size})`);
    continue;
  }
  cursor = off + size;
  const dest = path.join(outDir, p);
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, readRange(off, size));
  extracted++;
  total += size;
}
console.log(`extracted ${extracted} files (${(total / 1048576).toFixed(1)} MiB) -> ${outDir}`);
fs.closeSync(fd);
