#!/usr/bin/env python3
"""Extract Natro Macro's embedded bitmaps (GPL-3.0, Natro Team) as PNG files.

Usage: natro_bitmaps.py NATRO_ROOT OUT_DIR
Reads nm_image_assets/**/bitmaps.ahk and lib/Walk.ahk. Writes OUT_DIR/<group>/<name>.png for
every `Gdip_BitmapFromBase64`, and OUT_DIR/solid.txt listing the one-colour bitmaps
(`Gdip_CreateBitmap(w,h)` + `Gdip_GraphicsClear(colour)`).
"""
import base64
import os
import re
import sys

root, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
B64 = re.compile(r'(\w+)((?:\[[^\]]+\])+)\s*:=\s*Gdip_BitmapFromBase64\("([A-Za-z0-9+/=]+)"\)')
SOLID = re.compile(r'bitmaps((?:\["[^"]+"\])+)\s*:=\s*Gdip_CreateBitmap\((\d+),\s*(\d+)\).*?Gdip_GraphicsClear\(\w+,\s*0x([0-9A-Fa-f]{8})\)')


def key(idx):
    return "-".join(p.strip('"') for p in re.findall(r'\[([^\]]+)\]', idx))


files = []
for d, _, names in os.walk(os.path.join(root, "nm_image_assets")):
    files += [os.path.join(d, n) for n in names if n == "bitmaps.ahk"]
files.append(os.path.join(root, "lib", "Walk.ahk"))
n_png = n_solid = 0
solid = []
for path in sorted(files):
    group = os.path.basename(os.path.dirname(path)) if path.endswith("bitmaps.ahk") else "walk"
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        text = f.read()
    os.makedirs(os.path.join(out, group), exist_ok=True)
    for var, idx, b64 in B64.findall(text):
        name = key(idx) if var == "bitmaps" else f"{var}-{key(idx)}"
        name = re.sub(r"[^A-Za-z0-9_+.-]", "_", name)
        with open(os.path.join(out, group, name + ".png"), "wb") as o:
            o.write(base64.b64decode(b64))
        n_png += 1
    for idx, w, h, argb in SOLID.findall(text):
        solid.append(f"{group}/{key(idx)} {w}x{h} #{argb[2:].upper()}")
        n_solid += 1
with open(os.path.join(out, "solid.txt"), "w") as o:
    o.write("\n".join(solid) + "\n")
print(f"{n_png} PNG bitmaps, {n_solid} one-colour bitmaps -> {out}")
