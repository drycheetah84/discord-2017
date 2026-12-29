#!/usr/bin/env python3
"""Lightweight PE inspection with pefile + capstone (x86 and x64).

Usage:
  python pe_x64.py info <pe>
  python pe_x64.py exports <pe> [substr]
  python pe_x64.py functions <pe> [substr]
  python pe_x64.py dis <pe> <rva-hex|export-name> [count]
  python pe_x64.py strings <pe> [substr] [--min N]

Function boundaries: x64 comes from .pdata; x86 has no .pdata, so we use
exports + call-target discovery (E8 rel32 inside .text).
"""
import argparse
import re
import struct
import sys

import capstone
import pefile

SPECIAL = {
    "0": "ctor", "1": "dtor", "4": "operator=", "8": "operator==", "9": "operator!=",
    "B": "operator cast", "C": "operator->", "D": "operator*", "M": "operator<",
    "N": "operator>", "U": "operator new", "V": "operator delete",
}


def pretty_msvc(sym):
    """Partial MSVC demangler: enough to read scope::name for non-template symbols."""
    if not sym.startswith("?") or "$" in sym:
        return None
    s = sym[1:]
    kind = None
    if s.startswith("?"):
        code, rest = s[1], s[2:]
        if code == "_":
            kind = {"F": "vcall thunk", "E": "vector dtor"}.get(rest[0], "special")
            rest = rest[1:]
        else:
            kind = SPECIAL.get(code, "special")
        s = rest
    name_part = s.split("@@", 1)[0] if "@@" in s else None
    if not name_part:
        return None
    parts = name_part.split("@")
    orig, scopes = parts[0], parts[1:][::-1]
    if not orig:
        return None
    if kind in (None, "ctor"):
        full = scopes + [orig]
    elif kind == "dtor":
        full = scopes + ["~" + orig]
    elif kind == "vcall thunk":
        full = scopes + [orig, "[vcall thunk]"]
    elif kind in ("special", "vector dtor"):
        return None
    else:
        full = scopes + [orig, kind]
    return "::".join(full)


def load(path):
    pe = pefile.PE(path, fast_load=False)
    pe.parse_data_directories(directories=[
        pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_EXPORT"],
        pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
        pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_EXCEPTION"],
    ])
    return pe


def is_x64(pe):
    return pe.FILE_HEADER.Machine == 0x8664


def exports(pe):
    out = {}
    ed = getattr(pe, "DIRECTORY_ENTRY_EXPORT", None)
    for entry in ed.symbols if ed else []:
        if entry.name:
            out[entry.name.decode(errors="replace")] = entry.address
    return out


def label_for(name):
    p = pretty_msvc(name)
    return f"{p}  [{name}]" if p else name


def pdata_functions(pe):
    funcs = []
    for entry in getattr(pe, "DIRECTORY_ENTRY_EXCEPTION", []) or []:
        b, e = entry.struct.BeginAddress, entry.struct.EndAddress
        if e > b:
            funcs.append((b, e - b))
    funcs.sort()
    return funcs


def text_section(pe):
    for s in pe.sections:
        if s.Name.rstrip(b"\0") == b".text":
            return s
    return pe.sections[0]


def call_targets_x86(pe):
    """Collect E8 rel32 targets inside .text (cheap function-start heuristic)."""
    sec = text_section(pe)
    base = sec.VirtualAddress
    data = sec.get_data()
    targets = set()
    i = data.find(b"\xe8")
    while i != -1 and i + 5 <= len(data):
        rel = struct.unpack_from("<i", data, i + 1)[0]
        tgt = base + i + 5 + rel
        if base <= tgt < base + len(data):
            targets.add(tgt)
        i = data.find(b"\xe8", i + 1)
    return targets


def functions(pe):
    exps = exports(pe)
    by_rva = {rva: n for n, rva in exps.items()}
    if is_x64(pe):
        funcs = [(rva, size, by_rva.get(rva)) for rva, size in pdata_functions(pe)]
        for name, rva in exps.items():
            if rva not in {f[0] for f in funcs}:
                funcs.append((rva, 0, name))
        return sorted(funcs)
    sec = text_section(pe)
    tgt = call_targets_x86(pe) | set(exps.values())
    out = []
    for rva in sorted(tgt):
        if sec.VirtualAddress <= rva < sec.VirtualAddress + len(sec.get_data()):
            out.append((rva, 0, by_rva.get(rva)))
    return out


def nearest_export(rva, exps, limit=0x80):
    best = None
    for name, addr in exps.items():
        if addr <= rva < addr + limit:
            if best is None or addr > best[1]:
                best = (name, addr)
    return best[0] if best else None


def resolve_hex_targets(pe, insn, exps_by_addr, func_set):
    notes = []
    for tok in re.findall(r"0x[0-9a-fA-F]+", insn.op_str):
        node = int(tok, 16) - pe.OPTIONAL_HEADER.ImageBase
        ex = exps_by_addr.get(node)
        if ex:
            notes.append(pretty_msvc(ex) or ex)
        elif node in func_set:
            notes.append(f"func_0x{node:x}")
    return f"  ; -> {', '.join(notes)}" if notes else ""


def cmd_info(pe, _args):
    print(f"machine: 0x{pe.FILE_HEADER.Machine:x} ({'x64' if is_x64(pe) else 'x86'})  imagebase: 0x{pe.OPTIONAL_HEADER.ImageBase:x}")
    for s in pe.sections:
        print(f"  {s.Name.rstrip(b'\\0').decode(errors='replace'):8} va=0x{s.VirtualAddress:08x} vsize=0x{s.Misc_VirtualSize:x} raw=0x{s.PointerToRawData:x} rsize=0x{s.SizeOfRawData:x}")
    exps = exports(pe)
    print(f"exports: {len(exps)}")
    if is_x64(pe):
        print(f"functions (.pdata): {len(pdata_functions(pe))}")
    else:
        print(f"call-target candidates (.text): {len(call_targets_x86(pe))}")
    for imp in getattr(pe, "DIRECTORY_ENTRY_IMPORT", []) or []:
        dll = imp.dll.decode(errors="replace")
        names = [e.name.decode(errors="replace") if e.name else f"ord{e.ordinal}" for e in imp.imports]
        print(f"  import {dll}: {len(names)}  [{', '.join(names[:12])}{' ...' if len(names) > 12 else ''}]")


def cmd_exports(pe, args):
    sub = args[0].lower() if args else ""
    for name, addr in sorted(exports(pe).items(), key=lambda kv: kv[1]):
        if sub in name.lower():
            print(f"0x{addr:08x}  {label_for(name)}")


def cmd_functions(pe, args):
    sub = args[0].lower() if args else ""
    exps = exports(pe)
    for rva, size, name in functions(pe):
        label = label_for(name) if name else "(no export)"
        if sub and sub not in label.lower():
            continue
        sz = f" size=0x{size:x}" if size else ""
        print(f"0x{rva:08x}{sz}  {label}")


def cmd_dis(pe, args):
    target = args[0]
    exps = exports(pe)
    if target.lower().startswith("0x"):
        rva = int(target, 16)
    elif target in exps:
        rva = exps[target]
    else:
        matches = [n for n in exps if target.lower() in (pretty_msvc(n) or n).lower()]
        if len(matches) == 1:
            rva = exps[matches[0]]
            print(f"; matched export {matches[0]}")
        else:
            rva = int(target, 16)
    count = int(args[1]) if len(args) > 1 else 80
    sec = text_section(pe)
    if not (sec.VirtualAddress <= rva < sec.VirtualAddress + sec.Misc_VirtualSize):
        print(f"; 0x{rva:x} is outside .text (data/export thunk) - not disassembling")
        return
    data = pe.get_data(rva, 0x2000)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64 if is_x64(pe) else capstone.CS_MODE_32)
    funcs = {r: s for r, s, _ in functions(pe)}
    fsize = funcs.get(rva)
    exps_by_addr = {addr: name for name, addr in exps.items()}
    func_set = set(funcs)
    shown = 0
    for insn in md.disasm(data, pe.OPTIONAL_HEADER.ImageBase + rva):
        if shown and fsize and (insn.address - pe.OPTIONAL_HEADER.ImageBase - rva) >= fsize:
            break
        if shown >= count:
            break
        comment = resolve_hex_targets(pe, insn, exps_by_addr, func_set) if insn.mnemonic in ("call", "jmp", "push", "mov") else ""
        print(f"0x{insn.address:08x}: {insn.mnemonic:8} {insn.op_str}{comment}")
        shown += 1


def cmd_strings(pe, args, minlen=5):
    sub = args[0].lower() if args else ""
    # map raw image -> prefer full file bytes; offsets already file offsets in PE data
    raw = pe.__data__
    hits = []
    for m in re.finditer(rb"[\x20-\x7e]{%d,}" % minlen, raw):
        s = m.group().decode("ascii", "replace")
        rva = pe.get_rva_from_offset(m.start())
        if rva is not None and sub in s.lower():
            hits.append(("a", rva, s))
    for m in re.finditer(rb"(?:[\x20-\x7e]\x00){%d,}" % minlen, raw):
        s = m.group().decode("utf-16le", "replace")
        rva = pe.get_rva_from_offset(m.start())
        if rva is not None and sub in s.lower():
            hits.append(("w", rva, s))
    for kind, rva, s in sorted(hits, key=lambda x: x[1]):
        print(f"0x{rva:08x} [{kind}] {s[:240]}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["info", "exports", "functions", "dis", "strings"])
    ap.add_argument("pe")
    ap.add_argument("args", nargs="*")
    ap.add_argument("--min", type=int, default=5)
    a = ap.parse_args()
    pe = load(a.pe)
    if a.cmd == "strings":
        cmd_strings(pe, a.args, a.min)
    else:
        {"info": cmd_info, "exports": cmd_exports, "functions": cmd_functions, "dis": cmd_dis}[a.cmd](pe, a.args)


if __name__ == "__main__":
    sys.exit(main())
