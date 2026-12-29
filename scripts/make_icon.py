#!/usr/bin/env python3
"""Generate a clean original 1024x1024 app icon PNG (no Pillow required)."""
import pathlib
import struct
import zlib

S = 1024
RADIUS = 220


def rounded_bg(x, y):
    dx = max(0, max(40 - x, x - (S - 41)))
    dy = max(0, max(40 - y, y - (S - 41)))
    # Superellipse-ish rounded square via distance to rounded box
    rx = RADIUS
    cx = min(max(x, rx), S - 1 - rx)
    cy = min(max(y, rx), S - 1 - rx)
    dist2 = (x - cx) ** 2 + (y - cy) ** 2
    return dist2 <= rx * rx


def pixel(x, y):
    if not rounded_bg(x, y):
        return (0, 0, 0, 0)
    # Blurple background gradient (#5865F2 -> #7289DA)
    t = y / S
    r = int(0x58 + (0x72 - 0x58) * t)
    g = int(0x65 + (0x89 - 0x65) * t)
    b = int(0xF2 + (0xDA - 0xF2) * t)
    # Stylized controller/face silhouette in white
    cx, cy = x - S / 2, y - S * 0.53
    body = (cx / 310) ** 2 + (cy / 210) ** 2 <= 1.0
    ear_l = ((x - 335) / 130) ** 2 + ((y - 330) / 150) ** 2 <= 1.0
    ear_r = ((x - 689) / 130) ** 2 + ((y - 330) / 150) ** 2 <= 1.0
    if body or ear_l or ear_r:
        # Eyes cut out in background color
        eye_l = ((x - 395) / 46) ** 2 + ((y - 520) / 58) ** 2 <= 1.0
        eye_r = ((x - 629) / 46) ** 2 + ((y - 520) / 58) ** 2 <= 1.0
        # Smile mouth cutout
        mouth = ((x - 512) / 120) ** 2 + ((y - 565) / 60) ** 2 <= 1.0 and y < 565
        if eye_l or eye_r or mouth:
            return (r, g, b, 255)
        return (255, 255, 255, 255)
    return (r, g, b, 255)


def main():
    raw = bytearray()
    for y in range(S):
        raw.append(0)  # filter type 0
        for x in range(S):
            raw.extend(pixel(x, y))

    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", S, S, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    out = pathlib.Path(__file__).resolve().parent / "icon.png"
    out.write_bytes(png)
    print(f"wrote {out} ({len(png)//1024} KB)")


if __name__ == "__main__":
    main()
