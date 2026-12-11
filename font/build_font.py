"""Builds app/assets/IslandEmoji-Twemoji.ttf from the Twemoji SVGs.

    python font/build_font.py [--cpu 20] [--jobs 5] [--keep]

Steps (all under build/font, outside git):
  1. fetch Twemoji (jdecked/twemoji, tag TWEMOJI_TAG, only assets/svg) and emoji-test.txt
  2. stage the SVGs with Noto-style names (emoji_u1f44d_1f3fd.svg) for nanoemoji
  3. nanoemoji (picosvg) -> glyf + COLRv1, metrics matching Segoe UI Emoji
  4. postprocess.py: COLRv0 layers for old renderers, every qualification variant as a
     ligature, Segoe UI Emoji's vertical metrics, names, credits
The whole run sits in a Job Object with a hard CPU cap (tools/run_capped.py), so it
never takes more than --cpu percent of the machine.
"""

import argparse
import os
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from run_capped import enter_capped_job  # noqa: E402
import postprocess  # noqa: E402

TWEMOJI_REPO = "https://github.com/jdecked/twemoji.git"
TWEMOJI_TAG = "v17.0.3"
EMOJI_TEST_URL = "https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt"
BUILD = ROOT / "build" / "font"
OUT = ROOT / "app" / "assets" / "IslandEmoji-Twemoji.ttf"

# Segoe UI Emoji (Windows 11, version 1.70): 2048 units per em, emoji advance 2812,
# colour artwork in a 2018-unit square from y=-287 to y=1731.
UPEM = 2048
WIDTH = 2812
ASCENDER = 1731
DESCENDER = -287


def fetch(tw: Path) -> None:
    if (tw / "assets" / "svg").is_dir():
        return
    if tw.exists():
        shutil.rmtree(tw)
    subprocess.run(["git", "clone", "--depth", "1", "--branch", TWEMOJI_TAG, "--filter=blob:none",
                    "--sparse", TWEMOJI_REPO, str(tw)], check=True)
    subprocess.run(["git", "-C", str(tw), "sparse-checkout", "set", "assets/svg"], check=True)


def fetch_emoji_test(path: Path) -> None:
    if path.exists():
        return
    req = urllib.request.Request(EMOJI_TEST_URL, headers={"User-Agent": "ilha-emoji-build"})
    with urllib.request.urlopen(req, timeout=60) as r:
        path.write_bytes(r.read())


def stage(src: Path, dst: Path) -> int:
    if dst.exists():
        shutil.rmtree(dst)
    dst.mkdir(parents=True)
    n = 0
    for svg in sorted(src.glob("*.svg")):
        name = "emoji_u" + svg.stem.replace("-", "_") + ".svg"
        shutil.copyfile(svg, dst / name)
        n += 1
    return n


def nanoemoji(build: Path, jobs: int) -> Path:
    scripts = Path(sys.executable).parent
    nano = shutil.which("nanoemoji", path=str(scripts))
    ninja = shutil.which("ninja", path=str(scripts))
    if not nano or not ninja:
        sys.exit("nanoemoji/ninja not found next to this Python: install font/requirements.txt in a venv")
    config = build / "nanoemoji.toml"
    config.write_text(f"""family = "Island Emoji"
output_file = "twemoji-raw.ttf"
color_format = "glyf_colr_1"
upem = {UPEM}
width = {WIDTH}
ascender = {ASCENDER}
descender = {DESCENDER}
reuse_tolerance = -1

[axis.wght]
name = "Weight"
default = 400

[master.regular]
style_name = "Regular"
srcs = ["svg/*.svg"]

[master.regular.position]
wght = 400
""", encoding="utf-8")
    env = dict(os.environ, PATH=str(scripts) + os.pathsep + os.environ["PATH"])
    subprocess.run([nano, "--build_dir", "nano", "--noexec_ninja", "nanoemoji.toml"], cwd=build,
                   check=True, env=env)
    subprocess.run([ninja, "-j", str(jobs), "-C", "nano"], cwd=build, check=True, env=env)
    return build / "nano" / "twemoji-raw.ttf"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cpu", type=int, default=20, help="hard CPU cap, percent of the machine")
    ap.add_argument("--jobs", type=int, default=5)
    ap.add_argument("--skip-nanoemoji", action="store_true", help="reuse build/font/nano output")
    args = ap.parse_args()
    enter_capped_job(args.cpu)

    BUILD.mkdir(parents=True, exist_ok=True)
    tw = BUILD / "twemoji"
    fetch(tw)
    fetch_emoji_test(BUILD / "emoji-test.txt")
    raw = BUILD / "nano" / "twemoji-raw.ttf"
    if not args.skip_nanoemoji or not raw.exists():
        n = stage(tw / "assets" / "svg", BUILD / "svg")
        print(f"{n} SVGs staged")
        raw = nanoemoji(BUILD, args.jobs)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    report = postprocess.run(raw, BUILD / "emoji-test.txt", OUT, TWEMOJI_TAG)
    (BUILD / "report.txt").write_text(report, encoding="utf-8")
    print(report)
    print(OUT, OUT.stat().st_size, "bytes")


if __name__ == "__main__":
    main()
