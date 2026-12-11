"""Proof through DirectWrite (Windows' own text engine), with fonts loaded from file, never installed:

1. every emoji-test.txt sequence, alone, in the font that apply would write (Twemoji merged with this PC's
   Segoe UI Emoji and renamed), gives one colour glyph and no .notdef: through the COLRv1 path (check1) and
   through the path of apps that predate COLRv1 (check0, COLRv0 only);
2. every code point Segoe UI Emoji maps exists in that font (no .notdef), the monochrome symbols included;
3. the colour fallback: a Twemoji copy with some emoji removed is merged again, and those emoji come back from
   Segoe UI Emoji, in colour, through both paths.

    python tests/dwrite_proof.py      (needs build/dwtest/dwtest.exe and app/target/release/IlhaEmoji.exe)
Writes build/proof/ and exits 1 on any failure.
"""

import subprocess
import sys
from pathlib import Path

from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "build" / "proof"
DWTEST = ROOT / "build" / "dwtest" / "dwtest.exe"
EXE = ROOT / "app" / "target" / "release" / "IlhaEmoji.exe"
SEGOE = Path(r"C:\Windows\Fonts\seguiemj.ttf")
TWEMOJI = ROOT / "app" / "assets" / "IslandEmoji-Twemoji.ttf"
EMOJI_TEST = ROOT / "build" / "font" / "emoji-test.txt"
# removed from the Twemoji copy for test 3: plain, keycap part, Emoji 15/16 ones Windows already has
REMOVED = [0x1F600, 0x2764, 0x1F525, 0x1FAE8, 0x1FA75, 0x1F426, 0x1F44D]


def run(cmd):
    r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(f"{cmd[0]} failed ({r.returncode}):\n{r.stdout}\n{r.stderr}")
    return r.stdout + r.stderr


def sequences():
    out = []
    for line in EMOJI_TEST.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#") or ";" not in line:
            continue
        if line.split(";")[1].split("#")[0].strip() == "component":
            continue
        out.append(line.split(";")[0].strip())
    return out


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    merged = OUT / "merged.ttf"
    print(run([EXE, "build-font", "--fallback", SEGOE, "--out", merged]).strip())

    seq_file = OUT / "emoji-sequences.txt"
    seq_file.write_text("\n".join(sequences()) + "\n", encoding="utf-8")
    segoe = TTFont(SEGOE, lazy=True)
    colored = {r.BaseGlyph for r in segoe["COLR"].table.BaseGlyphRecordArray.BaseGlyphRecord}
    cmap = segoe.getBestCmap()
    mono = [cp for cp, g in sorted(cmap.items()) if g not in colored and cp > 0x20 and cp not in (0xFE0E, 0xFE0F, 0x200D)]
    sym_file = OUT / "segoe-monochrome.txt"
    sym_file.write_text("\n".join(f"{cp:X}" for cp in mono) + "\n", encoding="utf-8")

    # test 3: a Twemoji copy without some emoji
    t = TTFont(TWEMOJI)
    for sub in t["cmap"].tables:
        for cp in REMOVED:
            sub.cmap.pop(cp, None)
    stripped = OUT / "twemoji-minus.ttf"
    t.save(stripped)
    merged_minus = OUT / "merged-minus.ttf"
    print(run([EXE, "build-font", "--source", stripped, "--fallback", SEGOE, "--out", merged_minus]).strip())
    rem_file = OUT / "removed.txt"
    rem_file.write_text("\n".join(f"{cp:X}" for cp in REMOVED) + "\n", encoding="utf-8")

    fam = "Segoe UI Emoji"
    jobs = [
        [OUT / "check1-emoji.txt", 0, 0, "none", "000000", merged, fam, 64, "check1", 0, 0, seq_file],
        [OUT / "check0-emoji.txt", 0, 0, "none", "000000", merged, fam, 64, "check0", 0, 0, seq_file],
        [OUT / "check-symbols.txt", 0, 0, "none", "000000", merged, fam, 64, "check1", 0, 0, sym_file, "mono"],
        [OUT / "check1-fallback-color.txt", 0, 0, "none", "000000", merged_minus, fam, 64, "check1", 0, 0, rem_file],
        [OUT / "check0-fallback-color.txt", 0, 0, "none", "000000", merged_minus, fam, 64, "check0", 0, 0, rem_file],
    ]
    tsv = OUT / "jobs-check.tsv"
    tsv.write_text("\n".join("\t".join(str(c) for c in j) for j in jobs) + "\n", encoding="utf-8")
    out = run([DWTEST, tsv])
    print(out.strip())
    failed = [ln for ln in out.splitlines() if "failures=" in ln and "failures=0" not in ln]

    # the removed emoji really came from Segoe UI Emoji: same COLRv0 layer outlines
    mm = TTFont(merged_minus)
    mc = mm.getBestCmap()
    mlayers = {r.BaseGlyph: r for r in mm["COLR"].table.BaseGlyphRecordArray.BaseGlyphRecord}
    slayers = {r.BaseGlyph: r for r in segoe["COLR"].table.BaseGlyphRecordArray.BaseGlyphRecord}
    for cp in REMOVED:
        a, b = mlayers.get(mc.get(cp)), slayers.get(cmap.get(cp))
        same = a is not None and b is not None and a.NumLayers == b.NumLayers
        print(f"U+{cp:04X}: {'Segoe UI Emoji layers' if same else 'NOT from Segoe UI Emoji'}"
              f" ({a.NumLayers if a else 0} layers)")
        if not same:
            failed.append(f"U+{cp:04X}")
    print("RESULT:", "ok" if not failed else f"{len(failed)} failing checks")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
