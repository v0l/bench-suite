#!/usr/bin/env python3
import re
import subprocess
import sys
import tempfile

from PIL import Image

PITCH = 19.3
SCALE = 4


def read(path):
    ocr = tempfile.mkstemp(suffix=".png")[1]
    shot = Image.open(path).convert("RGB")
    width, height = shot.size
    box = (width // 2 - 160, 300, width // 2 + 160, 640)
    crop = shot.crop(box)
    px = crop.load()
    w, h = crop.size
    mask = Image.new("L", (w, h), 255)
    mp = mask.load()
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y]
            if r + g + b > 330:
                mp[x, y] = 0
    bar = [y for y in range(h) if all(px[x, y] == (0, 0, 0) for x in range(w // 2 - 30, w // 2 + 30, 6))]
    bar_y = sum(bar) / len(bar) if bar else None
    mask.resize((w * SCALE, h * SCALE), Image.LANCZOS).save(ocr)
    tsv = subprocess.run(
        ["tesseract", ocr, "-", "--psm", "6", "tsv"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    lines = {}
    for row in tsv.splitlines()[1:]:
        cols = row.split("\t")
        if len(cols) < 12 or not cols[11].strip():
            continue
        key = (cols[2], cols[3], cols[4])
        top = (int(cols[7]) + int(cols[9]) / 2) / SCALE
        lines.setdefault(key, [top, []])[1].append((int(cols[6]), cols[11]))
    out = []
    for top, words in lines.values():
        words.sort()
        out.append((top, " ".join(t for _, t in words)))
    return sorted(out), bar_y


def main():
    path, pattern = sys.argv[1], sys.argv[2]
    rows, bar_y = read(path)
    if bar_y is None:
        print("no highlighted row on the screen", file=sys.stderr)
        sys.exit(2)
    for top, text in rows:
        if re.search(pattern, text):
            print(round((top - bar_y) / PITCH))
            return
    print("\n".join(t for _, t in rows), file=sys.stderr)
    sys.exit(1)


main()
