"""Runs a command with a hard CPU ceiling for the whole process tree.

    python tools/run_capped.py [--cpu 20] -- <command> [args...]

This process joins a Windows Job Object with JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP
(the share of the whole machine, in percent) and idle priority, then runs the
command. Every child it spawns (ninja, picosvg, cargo, rustc...) lands in the same
job, so the ceiling holds for all of them together. Closing or killing this process
kills the tree (KILL_ON_JOB_CLOSE).
"""

import ctypes
import subprocess
import sys
from ctypes import wintypes

JobObjectExtendedLimitInformation = 9
JobObjectCpuRateControlInformation = 15
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000
JOB_OBJECT_CPU_RATE_CONTROL_ENABLE = 0x1
JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP = 0x4
IDLE_PRIORITY_CLASS = 0x40


class IO_COUNTERS(ctypes.Structure):
    _fields_ = [(n, ctypes.c_ulonglong) for n in (
        "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
        "ReadTransferCount", "WriteTransferCount", "OtherTransferCount")]


class BASIC_LIMIT(ctypes.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", ctypes.c_longlong),
        ("PerJobUserTimeLimit", ctypes.c_longlong),
        ("LimitFlags", wintypes.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", wintypes.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", wintypes.DWORD),
        ("SchedulingClass", wintypes.DWORD),
    ]


class EXTENDED_LIMIT(ctypes.Structure):
    _fields_ = [
        ("BasicLimitInformation", BASIC_LIMIT),
        ("IoInfo", IO_COUNTERS),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


class CPU_RATE(ctypes.Structure):
    _fields_ = [("ControlFlags", wintypes.DWORD), ("CpuRate", wintypes.DWORD)]


def enter_capped_job(percent: int) -> None:
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.CreateJobObjectW.restype = wintypes.HANDLE
    k32.GetCurrentProcess.restype = wintypes.HANDLE
    job = k32.CreateJobObjectW(None, None)
    if not job:
        raise OSError(ctypes.get_last_error(), "CreateJobObject")
    ext = EXTENDED_LIMIT()
    ext.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if not k32.SetInformationJobObject(wintypes.HANDLE(job), JobObjectExtendedLimitInformation,
                                       ctypes.byref(ext), ctypes.sizeof(ext)):
        raise OSError(ctypes.get_last_error(), "SetInformationJobObject(limits)")
    rate = CPU_RATE(JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
                    max(1, min(100, percent)) * 100)
    if not k32.SetInformationJobObject(wintypes.HANDLE(job), JobObjectCpuRateControlInformation,
                                       ctypes.byref(rate), ctypes.sizeof(rate)):
        raise OSError(ctypes.get_last_error(), "SetInformationJobObject(cpu rate)")
    me = wintypes.HANDLE(k32.GetCurrentProcess())
    if not k32.AssignProcessToJobObject(wintypes.HANDLE(job), me):
        raise OSError(ctypes.get_last_error(), "AssignProcessToJobObject")
    k32.SetPriorityClass(me, IDLE_PRIORITY_CLASS)
    # The handle stays open for the life of this process on purpose.
    enter_capped_job.job = job


def main(argv: list[str]) -> int:
    percent = 20
    if "--" not in argv:
        print(__doc__, file=sys.stderr)
        return 2
    split = argv.index("--")
    opts, cmd = argv[:split], argv[split + 1:]
    if "--cpu" in opts:
        percent = int(opts[opts.index("--cpu") + 1])
    enter_capped_job(percent)
    return subprocess.call(cmd)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
