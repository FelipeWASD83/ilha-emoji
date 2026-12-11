"""Turns nanoemoji's COLRv1 output into the shipped Island Emoji font.

- COLRv0 records next to the COLRv1 paints, for every colour glyph. Renderers that only
  know COLRv0 (DirectWrite through the old TranslateColorGlyphRun, WPF, many Win32 apps)
  use them; COLRv1 renderers use the paints. Segoe UI Emoji ships both the same way.
  Twemoji has no gradients, so the v0 layers are the same picture, not an approximation.
- One ligature for every qualification variant in emoji-test.txt (fully-qualified,
  minimally-qualified, unqualified), so text with or without U+FE0F hits the same glyph.
- Zero-width empty glyphs for the joiners and selectors (ZWJ, VS15/16, tags, keycap).
- Segoe UI Emoji's vertical metrics, so swapping fonts keeps every line height.
- Names and credits: family "Island Emoji"; the Twemoji credit and CC-BY 4.0 in the
  name table. The app renames the family on the person's PC when it applies the font.
"""

from collections import defaultdict
from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.misc.transform import Identity, Transform
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables import otTables as ot

FE0F = 0xFE0F
ZERO_WIDTH = {0x200D, 0xFE0E, FE0F, 0x20E3} | set(range(0xE0020, 0xE0080))

# Segoe UI Emoji 1.70 vertical metrics (numbers only, so line heights do not move).
METRICS = dict(hhea_ascent=1491, hhea_descent=-431, line_gap=269,
               win_ascent=2210, win_descent=514, x_height=1024, cap_height=1434)

CREDIT = "Emoji art: Twemoji, by Twitter and contributors, licensed under CC-BY 4.0."
LICENSE = ("Emoji graphics from Twemoji (https://github.com/jdecked/twemoji), copyright Twitter, Inc. "
           "and other contributors, licensed under CC-BY 4.0 (https://creativecommons.org/licenses/by/4.0/). "
           "Turned into a COLR font by Island Emoji (MIT). Changes: converted from SVG to COLRv0/COLRv1 "
           "outlines, resized to Segoe UI Emoji metrics.")


def sequences_from_font(font: TTFont) -> dict[tuple[int, ...], str]:
    """Codepoint sequence -> glyph, from nanoemoji's cmap and its ligatures."""
    cmap = font.getBestCmap()
    rev = {}
    for cp, g in cmap.items():
        rev.setdefault(g, cp)
    out = {(cp,): g for cp, g in cmap.items()}
    for lookup in font["GSUB"].table.LookupList.Lookup:
        for sub in lookup.SubTable:
            if lookup.LookupType == 7:
                sub = sub.ExtSubTable
            if getattr(sub, "LookupType", lookup.LookupType) != 4:
                continue
            for first, ligs in sub.ligatures.items():
                for lig in ligs:
                    names = [first, *lig.Component]
                    if all(n in rev for n in names):
                        out[tuple(rev[n] for n in names)] = lig.LigGlyph
    return out


def read_emoji_test(path: Path) -> list[tuple[tuple[int, ...], str]]:
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#") or ";" not in line:
            continue
        cps = tuple(int(c, 16) for c in line.split(";")[0].split())
        status = line.split(";")[1].split("#")[0].strip()
        out.append((cps, status))
    return out


def key(seq) -> tuple[int, ...]:
    return tuple(c for c in seq if c != FE0F)


class ColrV0:
    """Flattens each COLRv1 paint tree into COLRv0 layers (glyph, palette index)."""

    def __init__(self, font: TTFont):
        self.font = font
        self.colr = font["COLR"].table
        self.layers = self.colr.LayerList.Paint if self.colr.LayerList else []
        self.paints = {r.BaseGlyph: r.Paint for r in self.colr.BaseGlyphList.BaseGlyphPaintRecord}
        self.palette = font["CPAL"].palettes[0]
        self.alpha_colors = {}
        self.baked = {}
        self.glyphset = font.getGlyphSet()

    def color(self, solid) -> int:
        if solid.Format not in (2, 3):
            raise ValueError(f"paint format {solid.Format} has no COLRv0 equivalent")
        idx, alpha = solid.PaletteIndex, solid.Alpha
        if idx == 0xFFFF or alpha >= 0.999:
            return idx
        base = self.palette[idx]
        k = (idx, round(alpha, 4))
        if k not in self.alpha_colors:
            c = type(base)(red=base.red, green=base.green, blue=base.blue,
                           alpha=round(base.alpha * alpha))
            self.alpha_colors[k] = len(self.palette)
            self.palette.append(c)
        return self.alpha_colors[k]

    def glyph(self, name: str, tf: Transform) -> str:
        if tf == Identity:
            return name
        k = (name, tuple(round(v, 6) for v in tf))
        if k not in self.baked:
            rec = DecomposingRecordingPen(self.glyphset)
            self.glyphset[name].draw(rec)
            pen = TTGlyphPen(None)
            rec.replay(TransformPen(pen, tf))
            new = f"{name}.t{len(self.baked)}"
            self.font["glyf"][new] = pen.glyph()
            self.font["hmtx"].metrics[new] = (0, 0)
            self.baked[k] = new
        return self.baked[k]

    def flatten(self, paint, tf: Transform = Identity):
        f = paint.Format
        if f == 1:  # PaintColrLayers
            for p in self.layers[paint.FirstLayerIndex:paint.FirstLayerIndex + paint.NumLayers]:
                yield from self.flatten(p, tf)
        elif f == 10:  # PaintGlyph
            yield self.glyph(paint.Glyph, tf), self.color(paint.Paint)
        elif f == 11:  # PaintColrGlyph
            yield from self.flatten(self.paints[paint.Glyph], tf)
        elif f in (12, 13):  # PaintTransform
            t = paint.Transform
            yield from self.flatten(paint.Paint, tf.transform((t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)))
        elif f in (14, 15):  # PaintTranslate
            yield from self.flatten(paint.Paint, tf.translate(paint.dx, paint.dy))
        elif f in (16, 17):  # PaintScale
            yield from self.flatten(paint.Paint, tf.scale(paint.scaleX, paint.scaleY))
        elif f in (20, 21):  # PaintScaleUniform
            yield from self.flatten(paint.Paint, tf.scale(paint.scale))
        else:
            raise ValueError(f"paint format {f} is not handled")

    def build(self) -> int:
        layers = {}
        for base, paint in self.paints.items():
            layers[base] = list(self.flatten(paint))
        gid = {g: i for i, g in enumerate(self.font.getGlyphOrder())}
        bases, records = [], []
        for base in sorted(layers, key=gid.__getitem__):
            b = ot.BaseGlyphRecord()
            b.BaseGlyph, b.FirstLayerIndex, b.NumLayers = base, len(records), len(layers[base])
            bases.append(b)
            for g, idx in layers[base]:
                r = ot.LayerRecord()
                r.LayerGlyph, r.PaletteIndex = g, idx
                records.append(r)
        t = self.colr
        t.BaseGlyphRecordArray = ot.BaseGlyphRecordArray()
        t.BaseGlyphRecordArray.BaseGlyphRecord = bases
        t.BaseGlyphRecordCount = len(bases)
        t.LayerRecordArray = ot.LayerRecordArray()
        t.LayerRecordArray.LayerRecord = records
        t.LayerRecordCount = len(records)
        self.font["CPAL"].numPaletteEntries = len(self.palette)
        return len(layers)


def add_empty_glyph(font: TTFont, cp: int) -> str:
    name = f"uni{cp:04X}" if cp <= 0xFFFF else f"u{cp:05X}"
    if name not in font.getGlyphOrder():
        font["glyf"][name] = TTGlyphPen(None).glyph()
        font["hmtx"].metrics[name] = (0, 0)
    for t in font["cmap"].tables:
        if t.isUnicode() and (cp <= 0xFFFF or t.format == 12):
            t.cmap[cp] = name
    return name


def ligatures(font: TTFont, glyphmap, tests) -> tuple[dict, list]:
    by_key = {key(seq): g for seq, g in glyphmap.items()}
    ligs: dict[tuple[int, ...], str] = {}
    missing = []
    for seq, g in glyphmap.items():
        if len(seq) > 1:
            ligs[seq] = g
    for seq, status in tests:
        g = by_key.get(key(seq))
        if g is None:
            missing.append((seq, status))
            continue
        for variant in (seq, key(seq)):
            if len(variant) > 1:
                ligs.setdefault(variant, g)
    return ligs, missing


def write_gsub(font: TTFont, ligs: dict) -> None:
    cmap = font.getBestCmap()
    for seq in ligs:
        for cp in seq:
            if cp not in cmap:
                add_empty_glyph(font, cp)
    cmap = font.getBestCmap()
    by_len = defaultdict(list)
    for seq, g in ligs.items():
        by_len[len(seq)].append((seq, g))
    lines = ["languagesystem DFLT dflt;", "languagesystem latn dflt;", "", "feature ccmp {"]
    for n in sorted(by_len, reverse=True):
        for seq, g in sorted(by_len[n]):
            lines.append(f"  sub {' '.join(cmap[c] for c in seq)} by {g};")
    lines.append("} ccmp;")
    for tag in ("GSUB", "GPOS"):
        if tag in font:
            del font[tag]
    addOpenTypeFeaturesFromString(font, "\n".join(lines) + "\n")


def set_metrics(font: TTFont) -> None:
    m = METRICS
    hhea, os2 = font["hhea"], font["OS/2"]
    hhea.ascent, hhea.descent, hhea.lineGap = m["hhea_ascent"], m["hhea_descent"], m["line_gap"]
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = m["hhea_ascent"], m["hhea_descent"], m["line_gap"]
    os2.usWinAscent, os2.usWinDescent = m["win_ascent"], m["win_descent"]
    if os2.version < 4:
        os2.version = 4
    os2.sxHeight, os2.sCapHeight = m["x_height"], m["cap_height"]
    os2.usDefaultChar, os2.usBreakChar, os2.usMaxContext = 0, 32, max(getattr(os2, "usMaxContext", 0), 10)
    os2.fsSelection = 0x40
    os2.fsType = 0
    os2.usWeightClass = 400
    font["head"].macStyle = 0
    for cp in ZERO_WIDTH:
        for t in font["cmap"].tables:
            g = t.cmap.get(cp)
            if g:
                font["hmtx"].metrics[g] = (0, 0)


def set_names(font: TTFont, tag: str) -> None:
    name = font["name"]
    name.names = []
    version = tag.lstrip("v")
    entries = {
        0: CREDIT,
        1: "Island Emoji",
        2: "Regular",
        3: f"Island Emoji Twemoji {version}",
        4: "Island Emoji",
        5: f"Version 1.000; Twemoji {version}",
        6: "IslandEmoji-Regular",
        10: "Twemoji as a Windows colour font (COLRv0 and COLRv1). " + CREDIT,
        11: "https://github.com/FelipeWASD83/ilha-emoji",
        13: LICENSE,
        14: "https://creativecommons.org/licenses/by/4.0/",
    }
    for nid, text in entries.items():
        name.setName(text, nid, 3, 1, 0x409)
    font["head"].fontRevision = 1.0


def set_meta(font: TTFont) -> None:
    meta = newTable("meta")
    meta.data = {"dlng": "Zsye", "slng": "Zsye"}
    font["meta"] = meta


def run(raw: Path, emoji_test: Path, out: Path, tag: str) -> str:
    font = TTFont(raw)
    for tag_ in ("fvar", "gvar", "avar", "HVAR", "STAT", "DSIG"):
        if tag_ in font:
            del font[tag_]
    glyphmap = sequences_from_font(font)
    tests = read_emoji_test(emoji_test)

    color = ColrV0(font)
    n_color = color.build()
    ligs, missing = ligatures(font, glyphmap, tests)
    write_gsub(font, ligs)
    for cp in (FE0F, 0xFE0E, 0x200D, 0x20E3):
        if cp not in font.getBestCmap():
            add_empty_glyph(font, cp)
    set_metrics(font)
    set_names(font, tag)
    set_meta(font)
    font["post"].formatType = 3.0
    font["post"].glyphOrder = None
    font.save(out)

    statuses = defaultdict(int)
    for _, s in tests:
        statuses[s] += 1
    lines = [
        f"Twemoji {tag}: {sum(1 for k in glyphmap if len(k) > 1)} sequences, {sum(1 for k in glyphmap if len(k) == 1)} code points",
        f"colour glyphs: {n_color} (COLRv1 paints and COLRv0 layers), baked transforms: {len(color.baked)}, "
        f"alpha colours added: {len(color.alpha_colors)}",
        f"ligatures: {len(ligs)}",
        f"emoji-test.txt sequences: {len(tests)} ({', '.join(f'{k} {v}' for k, v in sorted(statuses.items()))})",
        f"emoji-test.txt sequences without a Twemoji glyph: {len(missing)}",
    ]
    lines += ["  " + " ".join(f"{c:04X}" for c in seq) + f" ({s})" for seq, s in missing]
    return "\n".join(lines) + "\n"
