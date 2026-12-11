"""Rasterise the SVG sources with resvg (pip package resvg-cli, pulled in by
nanoemoji). Used for the comparison sheet and for quick previews.

    python tools/raster.py preview      -> build/preview.png (A over B, 192 px)
"""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent


def resvg_exe():
    exe = shutil.which("resvg") or str(Path(sys.executable).parent / "resvg.exe")
    if not Path(exe).exists():
        raise SystemExit("resvg not found: run inside the venv that has nanoemoji")
    return exe


def render(svg, size):
    """SVG file -> RGBA PIL image, size x size px, straight from the vector."""
    with tempfile.TemporaryDirectory() as td:
        png = Path(td) / "o.png"
        subprocess.run([resvg_exe(), "-w", str(size), "-h", str(size), str(svg), str(png)],
                       check=True, capture_output=True)
        return Image.open(png).convert("RGBA").copy()


ORDER = ["1f602", "2764", "1f44d", "1f44d_1f3fd", "1f525", "1f436"]


def preview(size=192):
    sheet = Image.new("RGBA", (len(ORDER) * (size + 16) + 16, 2 * (size + 16) + 16), "#f4f1ec")
    for row, key in enumerate("AB"):
        for col, cp in enumerate(ORDER):
            im = render(ROOT / "svg" / key / f"emoji_u{cp}.svg", size)
            sheet.alpha_composite(im, (16 + col * (size + 16), 16 + row * (size + 16)))
    out = ROOT / "build" / "preview.png"
    out.parent.mkdir(exist_ok=True)
    sheet.save(out)
    return out


if __name__ == "__main__":
    print(preview())
