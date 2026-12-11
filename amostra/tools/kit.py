"""Style kit for ilha-emoji.

Every emoji is drawn once, as hand-written geometry that only talks about
*materials* (skin, heart, fire...) and *effects* (gloss, drop shadow, blush,
rim). A Kit decides how those look. Swapping the kit restyles the whole set,
which is the point: the ~3,800 remaining emoji reuse the same calls.

Everything emitted stays inside the SVG subset that picosvg/nanoemoji turn
into COLRv1: paths and basic shapes, linear/radial gradients in user space,
fill-opacity, stop-opacity, clip-path, strokes (outlined by picosvg) and
transforms. No filters, no masks, no group opacity.
"""

from dataclasses import dataclass, field


def _hex(c):
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    """Linear mix of two hex colors, t=0 -> a, t=1 -> b."""
    ra, ga, ba = _hex(a)
    rb, gb, bb = _hex(b)
    return "#%02x%02x%02x" % (
        round(ra + (rb - ra) * t),
        round(ga + (gb - ga) * t),
        round(ba + (bb - ba) * t),
    )


# Shared palette: (highlight, base, shade) per material. Both kits use the
# same hues so the comparison is about rendering style, not color picking.
PALETTE = {
    "skin_yellow": ("#ffe680", "#ffc93c", "#f08c1a"),
    "skin_medium": ("#e6b083", "#c4824f", "#7f4626"),
    "heart":       ("#ff8f8f", "#f2283c", "#a3071d"),
    "fire_outer":  ("#ff8a3a", "#f2541b", "#c01f0e"),
    "fire_mid":    ("#ffd64e", "#ffa020", "#f26a1a"),
    "fire_core":   ("#fffde8", "#fff08a", "#ffc83a"),
    "tear":        ("#d2f4ff", "#5cc6f7", "#1f7ad2"),
    "fur":         ("#fbdcaa", "#eaab60", "#b06c2c"),
    "fur_dark":    ("#c08a5a", "#93582c", "#5a3214"),
    "muzzle":      ("#fffcf4", "#fcebd2", "#e6c49a"),
    "ink":         ("#6e4b2a", "#3f2713", "#1f1208"),
    "nose":        ("#615049", "#2b201d", "#0c0808"),
    "mouth":       ("#8a3020", "#561408", "#2c0604"),
    "tongue":      ("#ffa0ae", "#f25a6e", "#c22c46"),
    "teeth":       ("#ffffff", "#ffffff", "#e6ded6"),
    "blush":       ("#ff9a7a", "#ff7a6a", "#f05a5a"),
}

DEFAULT_LIGHT = (0.36, 0.28)   # fraction of the bbox the light comes from


def _stop(offset, color, alpha=1.0):
    a = "" if alpha >= 1 else f' stop-opacity="{alpha:.3f}"'
    return f'<stop offset="{offset:.3f}" stop-color="{color}"{a}/>'


def path(d):
    """Shape factory used by Kit.body: attrs -> <path>."""
    return lambda attrs: f'<path d="{d}" {attrs}/>'


def ellipse(cx, cy, rx, ry):
    return lambda attrs: f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" {attrs}/>'


def rrect(x, y, w, h, r):
    return lambda attrs: (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" ry="{r}" '
                          f'{attrs}/>')


@dataclass
class Kit:
    key: str
    name: str
    defs: list = field(default_factory=list)
    _n: int = 0

    def reset(self):
        self.defs = []
        self._n = 0

    def _id(self, tag):
        self._n += 1
        return f"{self.key}{tag}{self._n}"

    def linear(self, x1, y1, x2, y2, stops):
        gid = self._id("l")
        s = "".join(_stop(*st) for st in stops)
        self.defs.append(
            f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" '
            f'x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}">{s}</linearGradient>')
        return f"url(#{gid})"

    def radial(self, cx, cy, r, stops, fx=None, fy=None):
        gid = self._id("r")
        s = "".join(_stop(*st) for st in stops)
        focal = "" if fx is None else f' fx="{fx:.2f}" fy="{fy:.2f}"'
        self.defs.append(
            f'<radialGradient id="{gid}" gradientUnits="userSpaceOnUse" '
            f'cx="{cx:.2f}" cy="{cy:.2f}" r="{r:.2f}"{focal}>{s}</radialGradient>')
        return f"url(#{gid})"

    def clip(self, shape):
        cid = self._id("c")
        self.defs.append(f'<clipPath id="{cid}">{shape("")}</clipPath>')
        return f'clip-path="url(#{cid})"'

    def _unit_ellipse(self, cx, cy, rx, ry, rot, fill):
        # the gradient lives on a unit circle at (cx, cy); the transform
        # stretches circle and gradient together into the rotated ellipse
        return (f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="1" fill="{fill}" '
                f'transform="translate({cx:.3f} {cy:.3f}) rotate({rot:.2f}) '
                f'scale({rx:.3f} {ry:.3f}) translate({-cx:.3f} {-cy:.3f})"/>')

    def ink_stroke(self, d, width):
        """Line work (mouth lines, brows). Same in both kits on purpose:
        line weight is part of the drawing, not of the rendering style."""
        return (f'<path d="{d}" fill="none" stroke="{PALETTE["ink"][1]}" '
                f'stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>')

    def svg(self, body, size=128):
        return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" '
                f'width="{size}" height="{size}"><defs>{"".join(self.defs)}</defs>{body}</svg>')


class GlossKit(Kit):
    """Variation A, "Lustro": lit from the upper left, radial volume with a
    darkened rim, bounce light on the lower edge, bright specular highlights
    with soft falloff and a soft contact shadow."""

    def fill(self, material, box, light=DEFAULT_LIGHT):
        hi, base, sh = PALETTE[material]
        x0, y0, x1, y1 = box
        w, h = x1 - x0, y1 - y0
        lx, ly = light
        cx, cy = x0 + w * lx, y0 + h * ly
        # radius reaches the farthest corner so the rim lands on the edge
        r = max(((x - cx) ** 2 + (y - cy) ** 2) ** 0.5 for x in (x0, x1) for y in (y0, y1)) * 0.86
        return self.radial(cx, cy, r,
                           [(0.0, hi), (0.34, base), (0.80, mix(base, sh, 0.55)), (1.0, sh)],
                           fx=cx - w * 0.04, fy=cy - h * 0.06)

    def body(self, shape, material, box, rim=True, light=DEFAULT_LIGHT, bounce=True):
        hi, base, sh = PALETTE[material]
        x0, y0, x1, y1 = box
        out = [shape(f'fill="{self.fill(material, box, light)}"')]
        if bounce and light[1] < 0.5:
            b = self.linear(0, y1 - (y1 - y0) * 0.28, 0, y1,
                            [(0.0, hi, 0.0), (1.0, mix(hi, base, 0.35), 0.5)])
            out.append(shape(f'fill="{b}"'))
        return "".join(out)

    def gloss(self, cx, cy, rx, ry, rot=0, strength=1.0):
        g = self.radial(cx, cy, 1, [(0.0, "#ffffff", min(1.0, 0.95 * strength)),
                                    (0.45, "#ffffff", 0.62 * strength),
                                    (1.0, "#ffffff", 0.0)])
        return self._unit_ellipse(cx, cy, rx, ry, rot, g)

    def drop(self, cx, cy, rx, ry):
        g = self.radial(cx, cy, 1, [(0.0, "#4a2400", 0.26), (0.5, "#4a2400", 0.12),
                                    (1.0, "#4a2400", 0.0)])
        return self._unit_ellipse(cx, cy, rx, ry, 0, g)

    def blush(self, cx, cy, rx, ry):
        c = PALETTE["blush"][1]
        g = self.radial(cx, cy, 1, [(0.0, c, 0.42), (1.0, c, 0.0)])
        return self._unit_ellipse(cx, cy, rx, ry, 0, g)

    def spec(self, cx, cy, r):
        return f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="{r:.2f}" fill="#ffffff" fill-opacity="0.95"/>'


class SoftKit(Kit):
    """Variation B, "Seda": short-range top-down linear gradients, flat crisp
    highlight shapes at low opacity, a thin tonal rim that keeps shapes
    readable at text size and a flat offset shadow instead of a soft one."""

    def fill(self, material, box, light=DEFAULT_LIGHT):
        hi, base, sh = PALETTE[material]
        x0, y0, x1, y1 = box
        top, bottom = mix(hi, base, 0.45), mix(base, sh, 0.22)
        if light[1] > 0.5:          # lit from below (fire): flip the ramp
            top, bottom = bottom, top
        return self.linear(0, y0, 0, y1, [(0.0, top), (1.0, bottom)])

    def body(self, shape, material, box, rim=True, light=DEFAULT_LIGHT, bounce=True):
        hi, base, sh = PALETTE[material]
        out = []
        if rim:
            out.append(shape(f'fill="{mix(base, "#000000", 0.6)}" fill-opacity="0.12" '
                             f'transform="translate(0 2.5)"'))
            out.append(shape(f'fill="none" stroke="{mix(base, sh, 0.8)}" stroke-width="3" '
                             f'stroke-linejoin="round"'))
        out.append(shape(f'fill="{self.fill(material, box, light)}"'))
        return "".join(out)

    def gloss(self, cx, cy, rx, ry, rot=0, strength=1.0):
        return (f'<ellipse cx="{cx:.2f}" cy="{cy:.2f}" rx="{rx:.2f}" ry="{ry:.2f}" '
                f'fill="#ffffff" fill-opacity="{min(0.9, 0.34 * strength):.3f}" '
                f'transform="rotate({rot:.2f} {cx:.2f} {cy:.2f})"/>')

    def drop(self, cx, cy, rx, ry):
        return ""

    def blush(self, cx, cy, rx, ry):
        return (f'<ellipse cx="{cx}" cy="{cy}" rx="{rx * 0.8:.2f}" ry="{ry * 0.75:.2f}" '
                f'fill="{PALETTE["blush"][1]}" fill-opacity="0.28"/>')

    def spec(self, cx, cy, r):
        return f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="{r * 0.9:.2f}" fill="#ffffff" fill-opacity="0.9"/>'


def kits():
    return {"A": GlossKit("a", "Lustro"), "B": SoftKit("b", "Seda")}
