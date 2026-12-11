"""Apply / Revert / status end to end, in the test mode of the app (ILHA_EMOJI_TEST_ROOT): the registry value lives
in HKCU\\Software\\IlhaEmojiTest\\Fonts and the Fonts folder is a test folder. Nothing in Windows changes.

    python tests/apply_test.py [path to IlhaEmoji.exe]
"""

import json
import os
import shutil
import subprocess
import sys
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "app" / "target" / "release" / "IlhaEmoji.exe"
TEST = ROOT / "build" / "apptest"
KEY = r"Software\IlhaEmojiTest\Fonts"
NAME = "Segoe UI Emoji (TrueType)"
SEGOE = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "Fonts" / "seguiemj.ttf"

env = dict(os.environ, ILHA_EMOJI_TEST_ROOT=str(TEST))
fails = []


def check(cond, what):
    print(("ok   " if cond else "FAIL ") + what)
    if not cond:
        fails.append(what)


def run(*args):
    p = subprocess.run([str(EXE), *args], env=env, capture_output=True, text=True, encoding="utf-8")
    return p.returncode, p.stdout


def status():
    code, out = run("status", "--json")
    assert code == 0, out
    return json.loads(out)


def reg_get():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
            return winreg.QueryValueEx(k, NAME)
    except FileNotFoundError:
        return None


def reg_set(v, kind=winreg.REG_SZ):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY) as k:
        winreg.SetValueEx(k, NAME, 0, kind, v)


def ours():
    return sorted(p.name for p in (TEST / "Fonts").glob("IslandEmoji-*.ttf"))


# fresh test folder: a copy of this PC's Segoe UI Emoji and the value as Windows ships it
shutil.rmtree(TEST, ignore_errors=True)
(TEST / "Fonts").mkdir(parents=True)
shutil.copy2(SEGOE, TEST / "Fonts" / "seguiemj.ttf")
reg_set("seguiemj.ttf")

s = status()
check(s["state"] == "original" and s["test"], "starts original")

code, out = run("apply")
check(code == 0, f"apply exits 0 ({out.strip()!r})")
v = reg_get()
check(v is not None and v[0].startswith("IslandEmoji-") and v[1] == winreg.REG_SZ, f"registry points at our file ({v})")
check(len(ours()) == 1 and (TEST / "Fonts" / v[0]).is_file(), "one font file written")
check((TEST / "Fonts" / "seguiemj.ttf").stat().st_size == SEGOE.stat().st_size, "seguiemj.ttf untouched")
backup = json.loads((TEST / "data" / "backup.json").read_text(encoding="utf-8"))
check(backup["value"] == {"data": "seguiemj.ttf", "kind": 1} and not backup["assumed"], "backup keeps the original value")
s = status()
check(s["state"] == "applied" and s["source"] == "twemoji", "status applied (twemoji)")
first = v[0]

# the written font: named Segoe UI Emoji, with every Segoe code point (checked in depth by check_merge.py)
from fontTools.ttLib import TTFont  # noqa: E402

f = TTFont(TEST / "Fonts" / first)
seg = TTFont(SEGOE)
check(f["name"].getDebugName(1) == "Segoe UI Emoji", "family name is Segoe UI Emoji")
missing = set(seg.getBestCmap()) - set(f.getBestCmap())
check(not missing, f"every Segoe code point is in it ({len(missing)} missing)")
check(f["COLR"].version == 1 and len(f["COLR"].table.BaseGlyphRecordArray.BaseGlyphRecord) > 3000, "COLRv1 with v0 layers")

# apply again: same file, the backup is not overwritten with our own value
code, _ = run("apply")
check(code == 0 and reg_get()[0] == first and ours() == [first], "apply again keeps the same file")
check(json.loads((TEST / "data" / "backup.json").read_text(encoding="utf-8"))["value"]["data"] == "seguiemj.ttf", "backup still original")

# an imported font (the Twemoji file itself, under another name) replaces ours
imp = TEST / "minha-fonte.ttf"
shutil.copy2(ROOT / "app" / "assets" / "IslandEmoji-Twemoji.ttf", imp)
code, out = run("apply", "--source", str(imp))
check(code == 0, f"apply --source exits 0 ({out.strip()!r})")
s = status()
check(s["state"] == "applied" and s["source"] == "imported" and s["source_name"] == "minha-fonte.ttf", "status says imported")
check((TEST / "data" / "imported" / "minha-fonte.ttf").is_file(), "imported font kept for applying again")
check(len(ours()) == 1, f"old file removed ({ours()})")

# a Windows update writes the original back
reg_set("seguiemj.ttf")
check(status()["state"] == "undone-by-windows", "undone by Windows is noticed")
code, _ = run("apply")
check(code == 0 and status()["state"] == "applied", "apply after Windows undid it")
check(json.loads((TEST / "data" / "backup.json").read_text(encoding="utf-8"))["value"]["data"] == "seguiemj.ttf", "backup still original after re-apply")

# our file gone
cur = reg_get()[0]
(TEST / "Fonts" / cur).unlink()
check(status()["state"] == "broken", "missing file is noticed")

# revert puts back exactly the saved value, removes our files and the backup
code, out = run("revert")
check(code == 0, f"revert exits 0 ({out.strip()!r})")
check(reg_get() == ("seguiemj.ttf", winreg.REG_SZ), f"registry back to the original ({reg_get()})")
check(ours() == [], "our files removed")
check(not (TEST / "data" / "backup.json").exists(), "backup removed")
check(status()["state"] == "original", "status original")

# revert keeps the type: an original REG_EXPAND_SZ with a full path comes back the same
reg_set(r"%SystemRoot%\Fonts\seguiemj.ttf", winreg.REG_EXPAND_SZ)
run("apply")
run("revert")
check(reg_get() == (r"%SystemRoot%\Fonts\seguiemj.ttf", winreg.REG_EXPAND_SZ), "REG_EXPAND_SZ value restored as it was")

# revert with nothing applied is harmless
reg_set("seguiemj.ttf")
code, _ = run("revert")
check(code == 0 and reg_get() == ("seguiemj.ttf", winreg.REG_SZ), "revert when original changes nothing")

# a bad source is refused before anything changes
code, _ = run("apply", "--source", str(TEST / "nao-existe.ttf"))
check(code == 2 and reg_get()[0] == "seguiemj.ttf", "missing source refused, registry untouched")
bad = TEST / "texto.ttf"
bad.write_bytes(b"not a font")
code, _ = run("apply", "--source", str(bad))
check(code == 1 and reg_get()[0] == "seguiemj.ttf" and ours() == [], "broken font refused, nothing written")

winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)
try:
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\IlhaEmojiTest")
except OSError:
    pass
print(f"\n{len(fails)} failure(s)")
sys.exit(1 if fails else 0)
