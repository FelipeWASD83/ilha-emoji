"""Draws the review sheets through DirectWrite (build/dwtest/dwtest.exe), fonts loaded from file:

    python tools/make_sheets.py

sheets/todos-os-emojis.png  every emoji in emoji-test.txt (skin tones, ZWJ, flags) and the monochrome symbols
                            that come from this PC's Segoe UI Emoji, in the font apply would write. Every strip
                            is drawn with no font fallback, so a missing glyph would show as a box; the number of
                            .notdef glyphs DirectWrite drew is printed on the sheet (it has to be 0).
sheets/comparacao.png       Twemoji (as applied) next to the Segoe UI Emoji of this PC, at 160, 64 and 20 px
                            (text), on light and dark.
Needs build/proof/merged.ttf (tests/dwrite_proof.py makes it).
"""

import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "build" / "sheets"
SHEETS = ROOT / "sheets"
DWTEST = ROOT / "build" / "dwtest" / "dwtest.exe"
MERGED = ROOT / "build" / "proof" / "merged.ttf"
EMOJI_TEST = ROOT / "build" / "font" / "emoji-test.txt"
SYMBOLS = ROOT / "build" / "proof" / "segoe-monochrome.txt"
FONTS = Path(r"C:\Windows\Fonts")

GROUP_PT = {
    "Smileys & Emotion": "Carinhas e emoções", "People & Body": "Pessoas e corpo (com tons de pele)",
    "Component": "Componentes", "Animals & Nature": "Animais e natureza", "Food & Drink": "Comida e bebida",
    "Travel & Places": "Viagem e lugares", "Activities": "Atividades", "Objects": "Objetos",
    "Symbols": "Símbolos", "Flags": "Bandeiras",
}


def font(name, px):
    return ImageFont.truetype(str(FONTS / name), px)


def run_jobs(jobs, tag):
    BUILD.mkdir(parents=True, exist_ok=True)
    tsv = BUILD / f"jobs-{tag}.tsv"
    tsv.write_text("\n".join("\t".join(str(c) for c in j) for j in jobs) + "\n", encoding="utf-8")
    r = subprocess.run([str(DWTEST), str(tsv)], capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(f"dwtest failed:\n{r.stdout}\n{r.stderr}")
    out = {}
    for line in r.stdout.splitlines():
        if line.startswith("#"):
            continue
        parts = line.split("\t")
        out[parts[0]] = dict(notdef=int(parts[1].split("=")[1]), seen=parts[2] if len(parts) > 2 else "")
    return out


def cps_text(hexes: str) -> str:
    return "".join(chr(int(h, 16)) for h in hexes.split())


def groups():
    out, cur = [], None
    for line in EMOJI_TEST.read_text(encoding="utf-8").splitlines():
        if line.startswith("# group:"):
            cur = [line.split(":", 1)[1].strip(), []]
            out.append(cur)
        elif line and not line.startswith("#") and ";" in line:
            status = line.split(";")[1].split("#")[0].strip()
            if status in ("fully-qualified", "component"):
                cur[1].append(line.split(";")[0].strip())
    return out


def all_emoji_sheet():
    px, cols, cell = 40, 56, 60
    left, width = 48, 48 + 56 * 60 + 48
    strips, jobs = [], []
    sections = [(GROUP_PT.get(g, g), seqs) for g, seqs in groups()]
    sym = [s for s in SYMBOLS.read_text(encoding="utf-8").split() if s]
    sections.append(("Símbolos monocromáticos (vêm da Segoe UI Emoji deste PC)", sym))
    for si, (title, seqs) in enumerate(sections):
        rows = [seqs[i:i + cols] for i in range(0, len(seqs), cols)]
        for ri, row in enumerate(rows):
            text = "".join(cps_text(s) + ("  " if s in sym else "") for s in row)
            out = BUILD / f"all-{si:02d}-{ri:02d}.png"
            # each emoji in its own cell: drawn one per job row would be slow; a row with fixed advance is enough
            jobs.append([out, width - left, cell, "none", "1f1f1f", MERGED, "Segoe UI Emoji", px, "layout", 0, 8,
                         text, "self"])
            strips.append((si, title, out))
    res = run_jobs(jobs, "all")
    notdef = sum(v["notdef"] for v in res.values())
    head_h, sec_h = 150, 64
    n_rows = len(strips)
    h = head_h + sec_h * len(sections) + cell * n_rows + 60
    im = Image.new("RGB", (width, h), "#f6f5f2")
    d = ImageDraw.Draw(im)
    d.text((left, 36), "Emojis da Ilha · todos os emojis desenhados pelo DirectWrite", font=font("seguisb.ttf", 34),
           fill="#1f1f1f")
    total = sum(len(s) for _, s in sections)
    d.text((left, 84), f"{total} itens: {sum(len(s) for _, s in sections[:-1])} do emoji-test.txt (Unicode 17) e "
           f"{len(sym)} símbolos monocromáticos. Fonte que o Aplicar grava (Twemoji + o que falta, da Segoe UI Emoji "
           f"deste PC), carregada do arquivo, sem fallback.", font=font("segoeui.ttf", 18), fill="#555555")
    d.text((left, 110), f"Glifos .notdef (quadrado vazio) desenhados: {notdef}", font=font("seguisb.ttf", 18),
           fill="#0a7a2f" if notdef == 0 else "#c62828")
    y = head_h
    last = None
    for si, title, path in strips:
        if si != last:
            d.text((left, y + 22), title, font=font("seguisb.ttf", 22), fill="#1f1f1f")
            y += sec_h
            last = si
        strip = Image.open(path).convert("RGBA")
        im.paste(strip, (left, y), strip)
        y += cell
    SHEETS.mkdir(exist_ok=True)
    im.save(SHEETS / "todos-os-emojis.png", optimize=True)
    print("todos-os-emojis.png", total, "items, notdef", notdef)
    return notdef


BIG = ["1F602", "2764 FE0F", "1F44D 1F3FD", "1F1E7 1F1F7", "1F525"]
COMPARE = ["1F602", "2764 FE0F", "1F44D 1F3FD", "1F64F 1F3FF", "1F469 200D 1F4BB", "1F468 200D 1F469 200D 1F467 200D 1F466",
           "1F9D1 1F3FE 200D 1F91D 200D 1F9D1 1F3FB", "1F3F3 FE0F 200D 1F308", "1F1E7 1F1F7",
           "1F3F4 E0067 E0062 E0073 E0063 E0074 E007F", "1FAE9", "0023 FE0F 20E3"]
SENTENCE = ("kkkkk não aguento \U0001F602 te amo \u2764\uFE0F fechou \U0001F44D\U0001F3FD tá pegando fogo \U0001F525 "
            "olha o \U0001F436 bora \U0001F1E7\U0001F1F7 família \U0001F468\u200D\U0001F469\u200D\U0001F467")
BG = {"light": ("f4f2ee", "1f1f1f", "#6b6b6b", "Fundo claro"), "dark": ("1c1c1f", "ececec", "#9a9a9a", "Fundo escuro")}
SETS = [("Twemoji (Emojis da Ilha)", MERGED), ("Segoe UI Emoji (Windows 11, hoje)", "-")]


def comparison_sheet():
    col_w, left = 1560, 150
    width = left + 2 * col_w + 40
    plan = [("160 px", 160, BIG, 210), ("64 px", 64, COMPARE, 100), ("20 px, no texto", 20, None, 60)]
    jobs, place = [], []
    y = 140
    for bg_key, (bg, fg, sub, label) in BG.items():
        y += 110
        for size_label, px, seqs, h in plan:
            for ci, (title, ff) in enumerate(SETS):
                out = BUILD / f"cmp-{bg_key}-{px}-{ci}.png"
                if seqs is None:
                    text, fam_mode = SENTENCE, ""
                else:
                    text, fam_mode = "  ".join(cps_text(s) for s in seqs), ""
                jobs.append([out, col_w - 40, h, bg, fg, ff, "Segoe UI Emoji", px, "layout", 0, 6, text] +
                            ([fam_mode] if fam_mode else []))
                place.append((bg_key, size_label, ci, out, y))
            y += h + 40
        y += 30
    res = run_jobs(jobs, "cmp")
    im = Image.new("RGB", (width, y + 40), "#ffffff")
    d = ImageDraw.Draw(im)
    d.text((40, 30), "Emojis da Ilha · Twemoji x Segoe UI Emoji", font=font("seguisb.ttf", 34), fill="#1f1f1f")
    d.text((40, 80), "Os dois desenhados pelo DirectWrite (DrawTextLayout com cor, o caminho de um app comum). "
           "Twemoji: a fonte que o Aplicar grava, carregada do arquivo. Segoe UI Emoji: a instalada neste PC.",
           font=font("segoeui.ttf", 18), fill="#555555")
    seen_bg = set()
    for bg_key, size_label, ci, out, yy in place:
        bg, fg, sub, label = BG[bg_key]
        if bg_key not in seen_bg:
            seen_bg.add(bg_key)
            top = yy - 110
            bottom = max(p[4] for p in place if p[0] == bg_key) + 100
            d.rectangle([0, top, width, bottom], fill="#" + bg)
            d.text((40, top + 20), label, font=font("seguisb.ttf", 22), fill=sub)
            for k, (title, _) in enumerate(SETS):
                d.text((left + k * col_w, top + 62), title, font=font("seguisb.ttf", 22), fill="#" + fg)
        if ci == 0:
            d.text((40, yy + 10), size_label.split(",")[0], font=font("segoeui.ttf", 16), fill=sub)
        strip = Image.open(out).convert("RGBA")
        im.paste(strip, (left + ci * col_w, yy), strip)
    im.save(SHEETS / "comparacao.png", optimize=True)
    print("comparacao.png, notdef", sum(v["notdef"] for v in res.values()))


if __name__ == "__main__":
    nd = all_emoji_sheet()
    comparison_sheet()
    sys.exit(1 if nd else 0)
