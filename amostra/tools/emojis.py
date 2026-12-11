"""The five sample emoji, drawn by hand on a 128x128 grid.

Run:  python tools/emojis.py      -> writes svg/A/*.svg and svg/B/*.svg
File names follow the nanoemoji/Noto convention (emoji_u<codepoints>.svg).
"""

import re
from pathlib import Path

from kit import PALETTE, kits, path, ellipse, rrect

ROOT = Path(__file__).resolve().parent.parent

TOKEN = re.compile(r"[A-Za-z]|-?\d*\.?\d+")


def mirror(d):
    """Mirror an absolute-coordinate path across x = 64 (no arcs)."""
    out, n = [], 0
    for t in TOKEN.findall(d):
        if t.isalpha():
            out.append(t)
            n = 0
            continue
        v = float(t)
        if n % 2 == 0:
            v = 128 - v
        out.append(f"{v:g}")
        n += 1
    return " ".join(out)


def _bbox(d):
    nums = [float(t) for t in TOKEN.findall(d) if not t.isalpha()]
    xs, ys = nums[0::2], nums[1::2]
    return (min(xs), min(ys), max(xs), max(ys))


# ---------------------------------------------------------------- 😂 ----
def face_with_tears_of_joy(k):
    face = ellipse(64, 63, 55, 55)
    tear_l = ("M39 47 C31 48 19 50 12 57 C5 64 7 77 16 79 C25 81 31 72 33 64 "
              "C35 58 36 52 39 47 Z")
    mouth = path("M29 71 C45 76 83 76 99 71 C100 93 85 109 64 109 C43 109 28 93 29 71 Z")
    clip = k.clip(mouth)
    out = [
        k.drop(64, 119, 42, 6),
        k.body(face, "skin_yellow", (9, 8, 119, 118)),
        k.blush(31, 80, 11, 7), k.blush(97, 80, 11, 7),
        k.gloss(40, 27, 19, 9, -28, 0.75),
        # squeezed laughing eyes and raised brows
        k.ink_stroke("M33 55 Q43 40 54 54", 6.5),
        k.ink_stroke("M74 54 Q85 40 95 55", 6.5),
        k.ink_stroke("M30 36 Q38 28 49 31", 4.2),
        k.ink_stroke("M79 31 Q90 28 98 36", 4.2),
        k.body(mouth, "mouth", (29, 71, 99, 109), rim=False, bounce=False),
        f'<g {clip}>',
        k.body(rrect(26, 60, 76, 22, 6), "teeth", (26, 66, 102, 82), rim=False, bounce=False),
        k.body(ellipse(64, 112, 25, 14), "tongue", (39, 96, 89, 126), rim=False, bounce=False),
        '</g>',
    ]
    for d in (tear_l, mirror(tear_l)):
        out.append(k.body(path(d), "tear", _bbox(d)))
    out.append(k.gloss(15, 69, 3.6, 6, 20, 1.0))
    out.append(k.gloss(113, 69, 3.6, 6, -20, 1.0))
    return "".join(out)


# ---------------------------------------------------------------- ❤️ ----
HEART = ("M64 110 C60 108 46 99 34 88 C20 75 11 62 11 46 C11 29 24 17 40 17 "
         "C50 17 58 23 64 32 C70 23 78 17 88 17 C104 17 117 29 117 46 "
         "C117 62 108 75 94 88 C82 99 68 108 64 110 Z")


def red_heart(k):
    return "".join([
        k.drop(64, 117, 30, 5),
        k.body(path(HEART), "heart", (11, 17, 117, 110)),
        k.gloss(35, 38, 15, 8, -42, 0.95),
        k.spec(89, 31, 3.2),
    ])


# ---------------------------------------------------------------- 👍 ----
def finger(x0, yc, x1, h):
    """Curled finger seen from the back: full round knuckle on the left,
    slightly tapered rounded tip on the right."""
    top, bot = yc - h / 2, yc + h / 2
    r = h * 0.47
    return (f"M{x0 + 10:g} {top:g} L{x1 - r:g} {top + 1:g} "
            f"C{x1 - r * 0.45:g} {top + 1:g} {x1:g} {yc - r * 0.55:g} {x1:g} {yc:g} "
            f"C{x1:g} {yc + r * 0.55:g} {x1 - r * 0.45:g} {bot - 1:g} {x1 - r:g} {bot - 1:g} "
            f"L{x0 + 10:g} {bot:g} C{x0 + 3:g} {bot:g} {x0:g} {yc + h * 0.3:g} {x0:g} {yc:g} "
            f"C{x0:g} {yc - h * 0.3:g} {x0 + 3:g} {top:g} {x0 + 10:g} {top:g} Z")


def thumbs_up(material):
    def draw(k):
        # fat curled fingers, pinky first so each finger above overlaps the
        # one below; each is a bit shorter than the one above it
        fingers = [finger(49, 105, 96, 19), finger(49, 87, 103, 21),
                   finger(49, 68, 106, 21), finger(47, 49, 108, 23)]
        # back of the hand, wrist and a chunky thumb in one outline, so there
        # is no seam; the thumb's inner edge tucks under the index finger
        hand_d = ("M34 120 C26 110 21 97 21 84 C21 71 24 62 28 54 "
                  "C30 47 29 39 29 31 C29 18 36 8 47 7 C58 6 66 13 65 24 "
                  "C64 32 60 37 60 43 C60 47 62 49 66 50 "
                  "L72 52 L72 110 C64 116 55 120 46 121 C41 121 37 121 34 120 Z")
        crease = (f'<path d="M28 68 C37 62 45 59 53 59" fill="none" '
                  f'stroke="{PALETTE[material][2]}" stroke-opacity="0.35" '
                  f'stroke-width="2.2" stroke-linecap="round"/>')
        out = [k.drop(66, 122, 42, 4.5)]
        out.append(k.body(path(hand_d), material, (21, 7, 72, 121)))
        out.append(crease)
        # thumbnail, on the front of the tip
        out.append(k.body(path("M46 13 C49 8 60 8 62 16 C63 23 58 28 52 27 "
                               "C46 26 43 18 46 13 Z"), material, (43, 8, 63, 28),
                          rim=False, bounce=False))
        out.append(k.gloss(52, 14, 6, 2.8, -22, 0.75))
        out.append(k.gloss(31, 72, 3.6, 12, 6, 0.5))
        for d in fingers:
            out.append(k.body(path(d), material, _bbox(d)))
        out.append(k.gloss(80, 43, 15, 3, 1, 0.6))
        return "".join(out)
    return draw


# ---------------------------------------------------------------- 🔥 ----
FIRE_OUT = ("M64 119 C36 119 17 101 17 77 C17 57 29 46 35 30 C40 41 44 47 50 50 "
            "C48 33 56 15 70 5 C70 22 78 32 88 42 C92 36 93 29 91 21 "
            "C105 35 112 55 111 77 C110 102 92 119 64 119 Z")
FIRE_MID = ("M64 119 C46 119 34 107 34 92 C34 78 45 70 50 59 C54 67 58 71 62 72 "
            "C60 61 66 51 75 45 C75 58 81 66 87 74 C93 82 95 90 93 98 "
            "C91 111 81 119 64 119 Z")
FIRE_CORE = ("M64 119 C54 119 47 112 47 103 C47 94 55 88 59 81 C62 87 66 90 70 90 "
             "C70 86 72 82 75 79 C79 86 81 92 81 100 C81 112 74 119 64 119 Z")


def fire(k):
    below = (0.5, 0.82)
    return "".join([
        k.drop(64, 120, 34, 4.5),
        k.body(path(FIRE_OUT), "fire_outer", (17, 5, 111, 119), light=below),
        k.body(path(FIRE_MID), "fire_mid", (34, 45, 95, 119), rim=False, light=below),
        k.body(path(FIRE_CORE), "fire_core", (47, 79, 81, 119), rim=False, light=below),
        k.gloss(32, 66, 4, 12, 18, 0.45),
    ])


# ---------------------------------------------------------------- 🐶 ----
# drop ear: starts at the top of the head and hangs beside the cheek,
# wider at the bottom
EAR_L = ("M42 24 C33 21 23 24 17 31 C9 40 6 54 8 68 C10 82 15 92 23 96 "
         "C30 99 36 94 37 85 C38 76 34 66 34 56 C34 44 37 33 42 24 Z")
EAR_FOLD_L = "M40 27 C33 26 26 29 21 34 C27 33 33 33 38 34 Z"


def dog_face(k):
    head = path("M64 20 C91 20 105 40 105 66 C105 93 87 112 64 112 "
                "C41 112 23 93 23 66 C23 40 37 20 64 20 Z")
    muzzle = path("M64 67 C82 67 93 77 93 89 C93 101 81 109 64 109 "
                  "C47 109 35 101 35 89 C35 77 46 67 64 67 Z")
    blaze = path("M64 27 C70 27 73 42 71 62 L57 62 C55 42 58 27 64 27 Z")
    tongue = path("M57 95 C57 106 60 111 64 111 C68 111 71 106 71 95 Z")
    nose = path("M52 75 C52 68 76 68 76 75 C76 82 70 87 64 87 C58 87 52 82 52 75 Z")
    out = [
        k.drop(64, 119, 38, 5),
        k.body(head, "fur", (23, 20, 105, 112)),
        k.body(blaze, "muzzle", (55, 27, 73, 62), rim=False, bounce=False),
        k.body(muzzle, "muzzle", (35, 67, 93, 109)),
        k.gloss(52, 30, 9, 4.5, -16, 0.5),
    ]
    for d, fold in ((EAR_L, EAR_FOLD_L), (mirror(EAR_L), mirror(EAR_FOLD_L))):
        out.append(k.body(path(d), "fur_dark", _bbox(d)))
        out.append(f'<path d="{fold}" fill="{PALETTE["fur_dark"][2]}" fill-opacity="0.35"/>')
    out.append(k.gloss(19, 50, 3.2, 11, 8, 0.4))
    out.append(k.gloss(109, 50, 3.2, 11, -8, 0.25))
    for cx in (45, 83):
        out.append(k.body(ellipse(cx, 58, 7, 8.5), "ink", (cx - 7, 49.5, cx + 7, 66.5),
                          rim=False, bounce=False))
        out.append(k.spec(cx + 2.4, 54.5, 2.6))
    out += [
        k.body(tongue, "tongue", (57, 95, 71, 111), rim=False, bounce=False),
        k.ink_stroke("M64 86 L64 92 C61 98 53 99 48 94 M64 92 C67 98 75 99 80 94", 3.6),
        k.body(nose, "nose", (52, 68, 76, 87), rim=False, bounce=False),
        k.gloss(60, 72.5, 5.5, 2.4, -8, 0.9),
    ]
    return "".join(out)


EMOJI = {
    "1f602": face_with_tears_of_joy,
    "2764": red_heart,
    "1f44d": thumbs_up("skin_yellow"),
    "1f44d_1f3fd": thumbs_up("skin_medium"),
    "1f525": fire,
    "1f436": dog_face,
}


def build():
    written = []
    for key, k in kits().items():
        out = ROOT / "svg" / key
        out.mkdir(parents=True, exist_ok=True)
        for cp, fn in EMOJI.items():
            k.reset()
            f = out / f"emoji_u{cp}.svg"
            f.write_text(k.svg(fn(k)), encoding="utf-8")
            written.append(f)
    return written


if __name__ == "__main__":
    for f in build():
        print(f.relative_to(ROOT))
