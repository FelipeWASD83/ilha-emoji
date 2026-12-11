"""Checks a merged font (IlhaEmoji.exe build-font) against the Segoe UI Emoji it was merged with: the family
is Segoe UI Emoji, every code point Segoe UI Emoji maps is mapped, and every glyph copied or filled from it has
the same outline (points compared one by one).

    python tests/check_merge.py merged.ttf [seguiemj.ttf]
"""
import sys
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen

merged = TTFont(sys.argv[1])
segoe = TTFont(sys.argv[2] if len(sys.argv) > 2 else r"C:\Windows\Fonts\seguiemj.ttf")
# joiners and selectors stay zero-width on purpose (Segoe UI Emoji gives them 2812)
ZERO_WIDTH = {0x200D, 0xFE0E, 0xFE0F, 0x20E3, *range(0xE0020, 0xE0080)}
fails = []
name = merged["name"].getDebugName(1)
if name != "Segoe UI Emoji":
    fails.append(f"family is {name!r}")
mc, sc = merged.getBestCmap(), segoe.getBestCmap()
colr = merged["COLR"].table
colored = {r.BaseGlyph for r in colr.BaseGlyphRecordArray.BaseGlyphRecord}
mg, sg = merged.getGlyphSet(), segoe.getGlyphSet()
compared = 0
for cp, g in sc.items():
    if cp not in mc:
        fails.append(f"U+{cp:04X} not mapped")
        continue
    if mc[cp] in colored:
        continue
    a, b = DecomposingRecordingPen(mg), DecomposingRecordingPen(sg)
    mg[mc[cp]].draw(a)
    sg[g].draw(b)
    if a.value != b.value:
        fails.append(f"U+{cp:04X} outline differs")
    elif merged["hmtx"][mc[cp]][0] != segoe["hmtx"][g][0] and cp not in ZERO_WIDTH:
        fails.append(f"U+{cp:04X} advance differs")
    compared += 1
print(f"{len(sc)} Segoe UI Emoji code points, {compared} monochrome outlines compared, {len(fails)} failures")
for f in fails[:30]:
    print("  FAIL", f)
sys.exit(1 if fails else 0)
