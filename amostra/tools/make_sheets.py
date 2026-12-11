"""Builds the two review sheets and the gradient fidelity check.

    python tools/make_sheets.py

sheets/comparison.png   A and B (rasterised from the SVG sources by resvg)
                        next to Segoe UI Emoji (drawn by DirectWrite), at
                        160 px, 64 px and text size (20 px), light and dark.
sheets/directwrite.png  the COLRv1 fonts A and B, loaded from file (not
                        installed) and drawn by DirectWrite/Direct2D, with
                        Segoe UI Emoji through the same path for reference.
build/fidelity.txt      per-emoji colour difference between DirectWrite's
                        COLRv1 render and the SVG source, plus the
                        DrawTextLayout vs DrawPaintGlyphRun comparison.
"""

import subprocess
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from raster import render as svg_render

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "build"
DWTEST = BUILD / "dwtest" / "dwtest.exe"
FONTS = Path(r"C:\Windows\Fonts")

EMOJI = [  # (svg key, text)
    ("1f602", "\U0001F602"),
    ("2764", "\u2764\uFE0F"),
    ("1f44d", "\U0001F44D"),
    ("1f44d_1f3fd", "\U0001F44D\U0001F3FD"),
    ("1f525", "\U0001F525"),
    ("1f436", "\U0001F436"),
]
SENTENCE = [
    "kkkkk não aguento ", 0, " te amo ", 1, " fechou ", 2, 3, " tá pegando fogo ", 4,
    " olha o ", 5,
]
SETS = {
    "A": {"label": "A · Lustro", "sub": "brilho forte, volume, sombra macia",
          "font": ROOT / "fonts" / "ilha-emoji-a.ttf", "family": "Ilha Emoji A"},
    "B": {"label": "B · Seda", "sub": "suave, brilho chapado, contorno tonal",
          "font": ROOT / "fonts" / "ilha-emoji-b.ttf", "family": "Ilha Emoji B"},
    "S": {"label": "Segoe UI Emoji", "sub": "a do Windows 11 hoje",
          "font": "-", "family": "Segoe UI Emoji"},
}
BG = {"light": ("#f4f2ee", "#1f1f1f", "#6b6b6b"), "dark": ("#1c1c1f", "#ececec", "#9a9a9a")}
SIZES = [160, 64]
TEXT_PX = 20
# our fonts map the 128-unit viewBox to 1200 of 1024 units per em
OUR_EM_PER_BOX = 1024 / 1200


def font(name, px):
    return ImageFont.truetype(str(FONTS / name), px)


# ------------------------------------------------------------- DirectWrite --
def run_jobs(jobs, tag):
    tsv = BUILD / f"jobs-{tag}.tsv"
    tsv.write_text("\n".join("\t".join(str(c) for c in j) for j in jobs), encoding="utf-8")
    r = subprocess.run([str(DWTEST), str(tsv)], capture_output=True, text=True,
                       encoding="utf-8")
    if r.returncode:
        raise SystemExit(f"dwtest failed:\n{r.stdout}\n{r.stderr}")
    return [line.split("\t") for line in r.stdout.splitlines()]


def dw_job(out, w, h, bg, fg, set_key, size, mode, x, y, text):
    s = SETS[set_key]
    return [out, w, h, bg, fg, s["font"], s["family"], f"{size:.3f}", mode, x, y, text]


def ink_crop(im, thr=24):
    a = np.asarray(im)[:, :, 3]
    ys, xs = np.nonzero(a > thr)
    if not len(xs):
        return im
    return im.crop((xs.min(), ys.min(), xs.max() + 1, ys.max() + 1))


def segoe_scale():
    """Font size per px of our design box that makes Segoe's 😂 as wide as
    ours, so the comparison is at the same visual size."""
    out = BUILD / "cal"
    out.mkdir(parents=True, exist_ok=True)
    jobs = [dw_job(out / "segoe.png", 400, 400, "none", "000000", "S", 200, "layout", 50, 20,
                   "\U0001F602"),
            dw_job(out / "ours.png", 400, 400, "none", "000000", "A", 200, "layout", 50, 20,
                   "\U0001F602")]
    run_jobs(jobs, "cal")
    seg = ink_crop(Image.open(out / "segoe.png").convert("RGBA")).width / 200
    ours = ink_crop(Image.open(out / "ours.png").convert("RGBA")).width / 200
    # ours at font size f has 😂 width ours*f; our design box at f is f/OUR_EM_PER_BOX
    target_per_box = ours * OUR_EM_PER_BOX
    return target_per_box / seg


def render_singles(seg_scale):
    """Every emoji alone, transparent, for every set and size, via DirectWrite."""
    out = BUILD / "singles"
    out.mkdir(parents=True, exist_ok=True)
    jobs, index = [], {}
    for key in SETS:
        for box in SIZES + [TEXT_PX]:
            fs = box * (seg_scale if key == "S" else OUR_EM_PER_BOX)
            for svg_key, text in EMOJI:
                p = out / f"{key}_{box}_{svg_key}.png"
                c = int(box * 1.9) + 8
                jobs.append(dw_job(p, c, c, "none", "000000", key, fs, "layout",
                                   int(box * 0.3) + 4, 4, text))
                index[(key, box, svg_key)] = p
    run_jobs(jobs, "singles")
    return {k: ink_crop(Image.open(p).convert("RGBA")) for k, p in index.items()}


# ----------------------------------------------------------------- sheets ---
def svg_singles():
    out = {}
    for key in "AB":
        for box in SIZES + [TEXT_PX]:
            for svg_key, _ in EMOJI:
                im = svg_render(ROOT / "svg" / key / f"emoji_u{svg_key}.svg", box)
                out[(key, box, svg_key)] = ink_crop(im)
    return out


def paste_center(canvas, im, cx, cy):
    canvas.alpha_composite(im, (round(cx - im.width / 2), round(cy - im.height / 2)))


def draw_sentence(canvas, draw, x, baseline, emoji_imgs, fg):
    f = font("segoeui.ttf", TEXT_PX)
    for part in SENTENCE:
        if isinstance(part, str):
            draw.text((x, baseline), part, font=f, fill=fg, anchor="ls")
            x += draw.textlength(part, font=f)
        else:
            im = emoji_imgs[part]
            paste_center(canvas, im, x + TEXT_PX / 2 + 1, baseline - TEXT_PX * 0.36)
            x += TEXT_PX + 3
    return x


def comparison_sheet(dw_singles):
    imgs = dict(svg_singles())
    imgs.update({k: v for k, v in dw_singles.items() if k[0] == "S"})
    pad, gut, gap = 48, 120, 22
    col_w = len(EMOJI) * 160 + (len(EMOJI) - 1) * gap
    W = gut + 3 * col_w + 2 * 70 + pad
    head_h, band_h = 150, 510
    H = head_h + 2 * band_h
    sheet = Image.new("RGBA", (W, H), "#ffffff")
    d = ImageDraw.Draw(sheet)
    d.text((pad, 46), "ilha-emoji · amostra de estilo", font=font("seguisb.ttf", 40),
           fill="#1f1f1f")
    d.text((pad, 100), "A e B desenhadas do SVG (resvg); Segoe UI Emoji desenhada pelo "
           "DirectWrite. Mesmo tamanho visual nas três.", font=font("segoeui.ttf", 22),
           fill="#6b6b6b")
    for b, (name, (bg, fg, muted)) in enumerate(BG.items()):
        y0 = head_h + b * band_h
        d.rectangle((0, y0, W, y0 + band_h), fill=bg)
        d.text((pad, y0 + 22), "fundo claro" if name == "light" else "fundo escuro",
               font=font("seguisb.ttf", 20), fill=muted)
        rows = [(y0 + 130 + 80, 160), (y0 + 130 + 160 + 40 + 32, 64)]
        for cy, box in rows:
            d.text((pad, cy), f"{box} px", font=font("segoeui.ttf", 20), fill=muted, anchor="lm")
        text_base = y0 + 130 + 160 + 40 + 64 + 64
        d.text((pad, text_base), "texto", font=font("segoeui.ttf", 20), fill=muted, anchor="ls")
        for c, key in enumerate(SETS):
            x0 = gut + c * (col_w + 70)
            d.text((x0, y0 + 64), SETS[key]["label"], font=font("seguisb.ttf", 24), fill=fg)
            d.text((x0, y0 + 96), SETS[key]["sub"], font=font("segoeui.ttf", 18), fill=muted)
            for cy, box in rows:
                for i, (svg_key, _) in enumerate(EMOJI):
                    step = (160 + gap) if box == 160 else (box + 24)
                    cx = x0 + box / 2 + i * step
                    paste_center(sheet, imgs[(key, box, svg_key)], cx, cy)
            draw_sentence(sheet, d, x0, text_base,
                          [imgs[(key, TEXT_PX, k)] for k, _ in EMOJI], fg)
    out = ROOT / "sheets" / "comparison.png"
    out.parent.mkdir(exist_ok=True)
    sheet.convert("RGB").save(out)
    return out


def directwrite_sheet(seg_scale):
    """Rows rendered as real text by dwtest, straight onto the background."""
    out = BUILD / "dwrows"
    out.mkdir(parents=True, exist_ok=True)
    line = " ".join(t for _, t in EMOJI)
    sentence = "".join(p if isinstance(p, str) else EMOJI[p][1] for p in SENTENCE)
    jobs, rows = [], {}
    for name, (bg, fg, _) in BG.items():
        for key in SETS:
            per_box = seg_scale if key == "S" else OUR_EM_PER_BOX
            for mode in ("layout", "v1"):
                for box in SIZES:
                    p = out / f"{name}_{key}_{box}_{mode}.png"
                    jobs.append(dw_job(p, int(box * (8.6 if key == "S" else 7.6)), int(box * 1.55), bg[1:], fg[1:], key,
                                       box * per_box, mode, 4, 0, line))
                    rows[(name, key, box, mode)] = p
                p = out / f"{name}_{key}_text_{mode}.png"
                jobs.append(dw_job(p, 760, 40, bg[1:], fg[1:], key, TEXT_PX, mode, 4, 4,
                                   sentence))
                rows[(name, key, "text", mode)] = p
    log = run_jobs(jobs, "rows")

    pad, gut = 48, 120
    col_w = max(Image.open(rows[("light", k, 160, "layout")]).width for k in SETS)
    W = gut + 3 * (col_w + 40) + pad
    head_h, band_h = 170, 560
    sheet = Image.new("RGBA", (W, head_h + 2 * band_h), "#ffffff")
    d = ImageDraw.Draw(sheet)
    d.text((pad, 46), "ilha-emoji · fonte COLRv1 desenhada pelo DirectWrite",
           font=font("seguisb.ttf", 40), fill="#1f1f1f")
    d.text((pad, 100), "Fontes A e B carregadas do arquivo, sem instalar no Windows. "
           "Desenho por ID2D1DeviceContext::DrawTextLayout com cor ligada (o caminho de um "
           "app comum).", font=font("segoeui.ttf", 22), fill="#6b6b6b")
    d.text((pad, 130), "Segoe UI Emoji pelo mesmo caminho, como referência. Texto em "
           "Segoe UI 20 px com os emojis caindo na fonte de emoji pelo fallback.",
           font=font("segoeui.ttf", 22), fill="#6b6b6b")
    for b, (name, (bg, fg, muted)) in enumerate(BG.items()):
        y0 = head_h + b * band_h
        d.rectangle((0, y0, W, y0 + band_h), fill=bg)
        d.text((pad, y0 + 22), "fundo claro" if name == "light" else "fundo escuro",
               font=font("seguisb.ttf", 20), fill=muted)
        for c, key in enumerate(SETS):
            x0 = gut + c * (col_w + 40)
            label = SETS[key]["label"] + ("" if key == "S" else " (COLRv1)")
            d.text((x0, y0 + 64), label, font=font("seguisb.ttf", 24), fill=fg)
            y = y0 + 110
            for box in SIZES:
                im = Image.open(rows[(name, key, box, "layout")]).convert("RGBA")
                if c == 0:
                    d.text((pad, y + im.height / 2), f"{box} px", font=font("segoeui.ttf", 20),
                           fill=muted, anchor="lm")
                sheet.alpha_composite(im, (x0, y))
                y += im.height + 6
            im = Image.open(rows[(name, key, "text", "layout")]).convert("RGBA")
            if c == 0:
                d.text((pad, y + im.height / 2), "texto", font=font("segoeui.ttf", 20),
                       fill=muted, anchor="lm")
            sheet.alpha_composite(im, (x0, y + 8))
    outp = ROOT / "sheets" / "directwrite.png"
    sheet.convert("RGB").save(outp)
    return outp, rows, log


# ------------------------------------------------------------- fidelity -----
def fidelity(dw_singles, rows, log):
    lines = []
    lines.append("DirectWrite COLRv1 (DrawTextLayout) vs SVG source (resvg), 160 px box")
    lines.append("diff = |RGB| per pixel, 0..255, where both are opaque and >= 3 px from a colour edge")
    lines.append("emoji         set   mean    p99    >24 (%)")
    BUILD.joinpath("diff").mkdir(exist_ok=True)
    for key in "AB":
        for svg_key, _ in EMOJI:
            ref = ink_crop(svg_render(ROOT / "svg" / key / f"emoji_u{svg_key}.svg", 160))
            got = dw_singles[(key, 160, svg_key)]
            if got.size != ref.size:
                got = got.resize(ref.size, Image.LANCZOS)
            a = np.asarray(ref).astype(float)
            b = np.asarray(got).astype(float)
            mask = (a[:, :, 3] > 230) & (b[:, :, 3] > 230)
            diff = np.abs(a[:, :, :3] - b[:, :, :3]).max(axis=2)
            # crop/resize leaves up to ~1 px of misregistration, so every
            # colour edge lights up; compare away from edges, where a wrong
            # gradient would show and a shifted outline would not
            edge = np.zeros_like(mask)
            ref_rgb = a[:, :, :3]
            gy = np.abs(np.diff(ref_rgb, axis=0)).max(axis=2) > 18
            gx = np.abs(np.diff(ref_rgb, axis=1)).max(axis=2) > 18
            edge[:-1] |= gy
            edge[1:] |= gy
            edge[:, :-1] |= gx
            edge[:, 1:] |= gx
            for _ in range(2):
                grown = edge.copy()
                grown[1:] |= edge[:-1]
                grown[:-1] |= edge[1:]
                grown[:, 1:] |= edge[:, :-1]
                grown[:, :-1] |= edge[:, 1:]
                edge = grown
            mask &= ~edge
            diff = np.where(mask, diff, 0)
            vals = diff[mask]
            lines.append(f"{svg_key:<13} {key}   {vals.mean():6.2f} {np.percentile(vals, 99):6.1f} "
                         f"{(vals > 24).mean() * 100:8.2f}")
            heat = np.zeros((*diff.shape, 4), np.uint8)
            heat[..., 0] = np.clip(diff * 4, 0, 255)
            heat[..., 3] = 255
            pair = Image.new("RGBA", (ref.width * 3 + 20, ref.height), "#808080")
            pair.alpha_composite(ref, (0, 0))
            pair.alpha_composite(got, (ref.width + 10, 0))
            pair.alpha_composite(Image.fromarray(heat), (2 * ref.width + 20, 0))
            pair.save(BUILD / "diff" / f"{key}_{svg_key}.png")
    lines.append("")
    lines.append("DrawTextLayout vs explicit TranslateColorGlyphRun + DrawPaintGlyphRun:")
    for (name, key, box, mode), p in rows.items():
        if mode != "layout":
            continue
        a = np.asarray(Image.open(p).convert("RGB")).astype(int)
        b = np.asarray(Image.open(rows[(name, key, box, "v1")]).convert("RGB")).astype(int)
        lines.append(f"  {name:<5} {key} {str(box):<4} max diff {np.abs(a - b).max():3d}")
    lines.append("")
    lines.append("glyph image formats DirectWrite returned (v1 jobs):")
    seen = {}
    for parts in log:
        if parts[0].startswith("#"):
            lines.append("  " + " ".join(parts))
        elif "_v1" in parts[0]:
            seen.setdefault(Path(parts[0]).stem.split("_")[1], set()).update(parts[1].split(","))
    for k, v in seen.items():
        lines.append(f"  set {k}: {', '.join(sorted(v))}")
    text = "\n".join(lines)
    (BUILD / "fidelity.txt").write_text(text, encoding="utf-8")
    return text


def main():
    if not DWTEST.exists():
        raise SystemExit("build dwtest first: dwrite-test\\build.bat")
    scale = segoe_scale()
    singles = render_singles(scale)
    print(comparison_sheet(singles))
    dw, rows, log = directwrite_sheet(scale)
    print(dw)
    print(fidelity(singles, rows, log))


if __name__ == "__main__":
    main()
