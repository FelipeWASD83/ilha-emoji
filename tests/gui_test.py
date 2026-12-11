"""The real window, off every screen and without focus, in the app's test mode (nothing in Windows changes):
opens it, measures its memory, clicks Apply with posted mouse messages, waits for the state to change, takes the
applied-state screenshots, then closes it with --quit.

    python tests/gui_test.py [path to IlhaEmoji.exe]
"""

import ctypes
import ctypes.wintypes as wt
import json
import os
import shutil
import subprocess
import sys
import time
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "app" / "target" / "release" / "IlhaEmoji.exe"
TEST = ROOT / "build" / "guitest"
SHOTS = ROOT / "build" / "shots"
KEY = r"Software\IlhaEmojiTest\Fonts"
NAME = "Segoe UI Emoji (TrueType)"
SEGOE = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "Fonts" / "seguiemj.ttf"

u32 = ctypes.windll.user32
k32 = ctypes.windll.kernel32
psapi = ctypes.windll.psapi
fails = []


def check(cond, what):
    print(("ok   " if cond else "FAIL ") + what)
    if not cond:
        fails.append(what)


class PMC(ctypes.Structure):
    _fields_ = [
        ("cb", wt.DWORD), ("PageFaultCount", wt.DWORD), ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t), ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t), ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t), ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t), ("PrivateUsage", ctypes.c_size_t),
    ]


def memory(pid):
    h = k32.OpenProcess(0x0400 | 0x0010, False, pid)
    pmc = PMC()
    pmc.cb = ctypes.sizeof(PMC)
    psapi.GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb)
    k32.CloseHandle(h)
    return pmc.WorkingSetSize / 2**20, pmc.PrivateUsage / 2**20


env = dict(os.environ, ILHA_EMOJI_TEST_ROOT=str(TEST), ILHA_EMOJI_HIDDEN="1")


def status():
    p = subprocess.run([str(EXE), "status", "--json"], env=env, capture_output=True, text=True, encoding="utf-8")
    return json.loads(p.stdout)


shutil.rmtree(TEST, ignore_errors=True)
(TEST / "Fonts").mkdir(parents=True)
shutil.copy2(SEGOE, TEST / "Fonts" / "seguiemj.ttf")
with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY) as k:
    winreg.SetValueEx(k, NAME, 0, winreg.REG_SZ, "seguiemj.ttf")
(TEST / "settings.json").write_text('{"language": "pt"}', encoding="utf-8")

t0 = time.perf_counter()
proc = subprocess.Popen([str(EXE)], env=env)
hwnd = 0
for _ in range(100):
    hwnd = u32.FindWindowW("IlhaEmojiWindow", None)
    if hwnd:
        break
    time.sleep(0.05)
check(bool(hwnd), f"window created ({time.perf_counter() - t0:.2f} s)")
time.sleep(2.0)
ws, priv = memory(proc.pid)
print(f"     memory: working set {ws:.1f} MB, private {priv:.1f} MB")
check(priv < 110, "private memory under 110 MB")
rect = wt.RECT()
u32.GetWindowRect(hwnd, ctypes.byref(rect))
check(rect.left <= -30000, f"window off screen ({rect.left}, {rect.top})")

# Apply sits at the bottom left: x = pad (3.5% of the width), y = height - 52 - 22 - 46/2 (DIP)
dpi = u32.GetDpiForWindow(hwnd) or 96
s = dpi / 96
cr = wt.RECT()
u32.GetClientRect(hwnd, ctypes.byref(cr))
w, h = cr.right / s, cr.bottom / s
pad = min(max(w * 0.035, 28), 72)
x, y = int((pad + 30) * s), int((h - 52 - 22 - 23) * s)
lp = (y << 16) | (x & 0xFFFF)
u32.PostMessageW(hwnd, 0x0200, 0, lp)  # move
u32.PostMessageW(hwnd, 0x0201, 1, lp)  # down
u32.PostMessageW(hwnd, 0x0202, 0, lp)  # up
state = None
for _ in range(100):
    time.sleep(0.1)
    state = status()["state"]
    if state == "applied":
        break
check(state == "applied", f"clicking Apply applied it (state {state})")
time.sleep(1.0)
ws2, priv2 = memory(proc.pid)
print(f"     memory after apply: working set {ws2:.1f} MB, private {priv2:.1f} MB")

# --quit closes it
subprocess.run([str(EXE), "--quit"], env=env)
try:
    proc.wait(5)
    check(True, "--quit closed the window")
except subprocess.TimeoutExpired:
    proc.kill()
    check(False, "--quit closed the window")

# prints of the applied state, then back to the original
for lang in ("pt", "en"):
    subprocess.run([str(EXE), "--screenshot", str(SHOTS), "--lang", lang, "--name", f"app-{lang}-3440x1440-aplicado.png"], env=env)
subprocess.run([str(EXE), "revert"], env=env)
check(status()["state"] == "original", "reverted after the test")

winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)
try:
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\IlhaEmojiTest")
except OSError:
    pass
print(f"\n{len(fails)} failure(s)")
sys.exit(1 if fails else 0)
