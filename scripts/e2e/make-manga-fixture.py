#!/usr/bin/env python3
"""Draws a two-page "manga" (panels, speech bubbles, vertical Japanese text)
for the OCR end-to-end test, so the test needs no copyrighted pages:

    python3 scripts/e2e/make-manga-fixture.py tests/fixtures/sample-manga.cbz

Needs Pillow and a Japanese font (Noto Sans CJK JP)."""
import io
import sys
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONTS = ["/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Medium.ttc",
         "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"]
# Each bubble: centre, then its columns, read right to left.
PAGES = [
    [((870, 330), ["今日は", "いい天気だね"]), ((360, 420), ["散歩に", "行こうか"]), ((640, 1180), ["駅まで", "歩いて", "みよう"])],
    [((840, 380), ["猫が", "いるよ"]), ((380, 1150), ["かわいい", "名前は", "何かな"])],
]
SIZE = 46


def font():
    for path in FONTS:
        if Path(path).exists():
            return ImageFont.truetype(path, SIZE, index=0)
    sys.exit("no Japanese font found")


def page(bubbles, f):
    image = Image.new("RGB", (1200, 1700), "white")
    draw = ImageDraw.Draw(image)
    for box in [(40, 40, 1160, 820), (40, 860, 1160, 1660)]:
        draw.rectangle(box, outline="black", width=6)
    for (cx, cy), columns in bubbles:
        tallest = max(len(c) for c in columns) * (SIZE + 6)
        width = len(columns) * (SIZE + 20)
        draw.ellipse((cx - width // 2 - 70, cy - tallest // 2 - 70, cx + width // 2 + 70, cy + tallest // 2 + 70), fill="white", outline="black", width=5)
        for i, column in enumerate(columns):
            x = cx + width // 2 - (i + 1) * (SIZE + 20) + 10
            for j, ch in enumerate(column):
                draw.text((x, cy - tallest // 2 + j * (SIZE + 6)), ch, font=f, fill="black")
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


f = font()
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as cbz:
    for n, bubbles in enumerate(PAGES, 1):
        cbz.writestr(f"{n:03d}.png", page(bubbles, f))
print("wrote", sys.argv[1])
