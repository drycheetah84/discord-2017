#!/usr/bin/env python3
"""Extract design tokens (colors, type scale, radii, shadows, variables, fonts)
from the archived 2017-11-11 Discord stylesheet.

Usage: python extract_css_tokens.py [css ...] [--out DIR]
"""
import argparse
import collections
import json
import pathlib
import re
import sys

DEFAULT_CSS = pathlib.Path(__file__).resolve().parents[2] / "artifacts/web-20171111/assets/faa43a29f16f8fc484bbfbbe5feaed2b.css"


def parse(css: str):
    rules = []
    # strip comments
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    for m in re.finditer(r"([^{}]+)\{([^{}]*)\}", css):
        sel = m.group(1).strip()
        body = m.group(2).strip()
        if not body:
            continue
        decls = []
        for d in body.split(";"):
            if ":" not in d:
                continue
            k, v = d.split(":", 1)
            decls.append((k.strip(), v.strip()))
        rules.append((sel, decls))
    return rules


def extract(css: str):
    rules = parse(css)
    props = collections.Counter()
    colors = collections.Counter()
    font_families = collections.Counter()
    font_sizes = collections.Counter()
    font_weights = collections.Counter()
    radii = collections.Counter()
    shadows = collections.Counter()
    variables = {}
    keyframes = set(re.findall(r"@keyframes\s+([\w-]+)", css))
    for sel, decls in rules:
        for k, v in decls:
            props[k] += 1
            if k.startswith("--"):
                variables[k] = v
            if k in ("color", "background-color", "background", "border-color", "fill", "stroke", "box-shadow", "border", "outline-color"):
                for c in re.findall(r"#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)", v):
                    colors[c.lower()] += 1
            if k == "font-family":
                font_families[v] += 1
            if k == "font-size":
                font_sizes[v] += 1
            if k == "font-weight":
                font_weights[v] += 1
            if k == "border-radius":
                radii[v] += 1
            if k == "box-shadow" and v != "none":
                shadows[v] += 1
    classes = set()
    for sel, _ in rules:
        classes.update(re.findall(r"\.(-?[A-Za-z_][\w-]*)", sel))
    hashed = sorted(c for c in classes if re.search(r"-[0-9a-zA-Z]{6}$", c))
    data = {
        "rule_count": len(rules),
        "class_count": len(classes),
        "hashed_class_count": len(hashed),
        "property_frequency": dict(props.most_common()),
        "colors": dict(colors.most_common()),
        "font_families": dict(font_families.most_common()),
        "font_sizes_px": dict(sorted(font_sizes.items(), key=lambda kv: float(re.sub(r"[^\d.]", "", kv[0]) or 0))),
        "font_weights": dict(font_weights.most_common()),
        "radii": dict(radii.most_common()),
        "shadows": dict(shadows.most_common(40)),
        "variables": variables,
        "keyframes": sorted(keyframes),
        "hashed_classes": hashed,
    }
    return data


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("css", nargs="*", default=[str(DEFAULT_CSS)])
    ap.add_argument("--out", default=str(DEFAULT_CSS.parents[3] / "docs/ui-spec"))
    a = ap.parse_args()
    css = "\n".join(pathlib.Path(p).read_text(encoding="utf-8", errors="replace") for p in a.css)
    data = extract(css)
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "tokens.json").write_text(json.dumps(data, indent=1), encoding="utf-8")
    print(f"rules={data['rule_count']} classes={data['class_count']} hashed={data['hashed_class_count']}")
    print("top-level font-families:", list(data["font_families"])[:4])
    print("font sizes:", " ".join(f"{k}x{v}" for k, v in data["font_sizes_px"].items()))
    print("top colors:", ", ".join(f"{k}({v})" for k, v in list(data["colors"].items())[:18]))
    print("radii:", ", ".join(list(data["radii"])[:10]))
    print("variables:", ", ".join(f"{k}" for k in list(data["variables"])[:12]))
    print("keyframes:", len(data["keyframes"]), "shadows:", len(data["shadows"]))
    print("->", out / "tokens.json")


if __name__ == "__main__":
    sys.exit(main())
