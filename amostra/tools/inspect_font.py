"""Print what ended up inside a built font: cmap, ligatures, COLR paints."""

import sys
from collections import Counter

from fontTools.ttLib import TTFont


def walk(paint, counter):
    counter[paint.getFormatName()] += 1
    for attr in ("Paint", "SourcePaint", "BackdropPaint"):
        p = getattr(paint, attr, None)
        if p is not None:
            walk(p, counter)
    layers = getattr(paint, "_layers", None)


def main(path):
    f = TTFont(path)
    colr = f["COLR"]
    print(path, "COLR v%d" % colr.version, "upem", f["head"].unitsPerEm)
    print("cmap:", {hex(k): v for k, v in sorted(f.getBestCmap().items())})
    if "GSUB" in f:
        for lookup in f["GSUB"].table.LookupList.Lookup:
            for st in lookup.SubTable:
                for first, ligs in getattr(st, "ligatures", {}).items():
                    for lig in ligs:
                        print("liga:", first, "+", lig.Component, "->", lig.LigGlyph)
    counter = Counter()
    for rec in colr.table.BaseGlyphList.BaseGlyphPaintRecord:
        walk(rec.Paint, counter)
    for layer in colr.table.LayerList.Paint:
        walk(layer, counter)
    print("paint formats:", dict(counter))
    print("CPAL colors:", len(f["CPAL"].palettes[0]))


if __name__ == "__main__":
    for p in sys.argv[1:]:
        main(p)
