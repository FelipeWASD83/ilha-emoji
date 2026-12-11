"""Checks a built emoji font with HarfBuzz: every sequence in emoji-test.txt (every
qualification) must shape to exactly one visible glyph that has both a COLRv1 paint and
COLRv0 layers. Exit code 1 on any failure.

    python tests/check_font.py [font.ttf] [emoji-test.txt]
"""

import sys
from pathlib import Path

import uharfbuzz as hb
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    font_path = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "app" / "assets" / "IslandEmoji-Twemoji.ttf"
    test_path = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "build" / "font" / "emoji-test.txt"
    ft = TTFont(font_path)
    order = ft.getGlyphOrder()
    colr = ft["COLR"].table
    v0 = {r.BaseGlyph for r in colr.BaseGlyphRecordArray.BaseGlyphRecord}
    v1 = {r.BaseGlyph for r in colr.BaseGlyphList.BaseGlyphPaintRecord}
    hmtx = ft["hmtx"]
    face = hb.Face(hb.Blob.from_file_path(str(font_path)))
    font = hb.Font(face)

    fails, total = [], 0
    for line in test_path.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#") or ";" not in line:
            continue
        cps = [int(c, 16) for c in line.split(";")[0].split()]
        status = line.split(";")[1].split("#")[0].strip()
        if status == "component":
            continue
        total += 1
        buf = hb.Buffer()
        buf.add_codepoints(cps)
        buf.guess_segment_properties()
        hb.shape(font, buf, {})
        glyphs = [order[i.codepoint] for i in buf.glyph_infos]
        visible = [g for g in glyphs if hmtx[g][0] > 0]
        ok = len(visible) == 1 and visible[0] in v0 and visible[0] in v1 and ".notdef" not in glyphs
        if not ok:
            fails.append((" ".join(f"{c:04X}" for c in cps), status, glyphs))
    print(f"{total} sequences shaped, {len(fails)} failures")
    print(f"COLRv0 base glyphs: {len(v0)}, COLRv1 base glyphs: {len(v1)}, same set: {v0 == v1}")
    for f in fails[:40]:
        print("  FAIL", *f)
    return 1 if fails or v0 != v1 else 0


if __name__ == "__main__":
    sys.exit(main())
