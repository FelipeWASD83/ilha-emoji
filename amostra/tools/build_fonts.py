"""Builds fonts/ilha-emoji-a.ttf and fonts/ilha-emoji-b.ttf (COLRv1) from svg/A
and svg/B with nanoemoji. Run with the Python that has nanoemoji installed."""

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main():
    scripts = Path(sys.executable).parent
    env = dict(os.environ, PATH=str(scripts) + os.pathsep + os.environ["PATH"])
    nano = shutil.which("nanoemoji", path=env["PATH"])
    (ROOT / "fonts").mkdir(exist_ok=True)
    for key in "AB":
        name = f"ilha-emoji-{key.lower()}.ttf"
        build = ROOT / "build" / f"nano-{key}"
        if build.exists():
            shutil.rmtree(build)
        svgs = sorted(str(p) for p in (ROOT / "svg" / key).glob("emoji_u*.svg"))
        subprocess.run([nano, "--color_format", "glyf_colr_1", "--family", f"Ilha Emoji {key}",
                        "--output_file", name, "--build_dir", str(build), *svgs],
                       check=True, env=env, capture_output=True)
        shutil.copy2(build / name, ROOT / "fonts" / name)
        print(ROOT / "fonts" / name)


if __name__ == "__main__":
    main()
