#!/usr/bin/env python3
"""R11 perf harness — process-level baseline of SkyUltra.exe --mock-ready.

Measures (no driver, no real input emitted by the app; the app is a mock-ready
instance under a dedicated test registry key `Software\\SkyUltraR11Perf`):

  startup : launch -> control pipe answering `status` ok (stopwatch)
            + log-relative milestones (first log line -> started ready=1 -> control pipe rc=0)
  memory  : working set / private bytes / commit (K32GetProcessMemoryInfo)
  idle    : per-thread CPU time over 10 s (GetThreadTimes) + per-thread context
            switch delta (Win32_PerfRawData_PerfProc_Thread) + thread names/priority
            (GetThreadDescription / GetThreadPriority)

The app is started with SKYULTRA_PANEL_NOACTIVATE=1 and DisclaimerAcceptedVersion=1
pre-seeded so no window takes focus; it is shut down gracefully by choosing the
tray-menu quit command through SKYULTRA_MENU_PROBE_FILE (cmd 3) + a posted
WM_APP_TRAY right-click — the same probe the R8 acceptance pass used.

Usage: python -I tools/perf/proc_bench.py [--startup-runs N] [--idle-seconds S]
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import winreg

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))  # skyultra/
EXE = os.path.join(ROOT, "dist", "SkyUltra.exe")
TEST_KEY = r"Software\SkyUltraR11Perf"

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)
psapi = ctypes.WinDLL("psapi", use_last_error=True)

INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
OPEN_EXISTING = 3

kernel32.CreateFileW.restype = wt.HANDLE
kernel32.CreateFileW.argtypes = [wt.LPCWSTR, wt.DWORD, wt.DWORD, ctypes.c_void_p, wt.DWORD, wt.DWORD, wt.HANDLE]
kernel32.WriteFile.restype = wt.BOOL
kernel32.WriteFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.c_void_p]
kernel32.ReadFile.restype = wt.BOOL
kernel32.ReadFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.c_void_p]
kernel32.CloseHandle.restype = wt.BOOL
kernel32.CloseHandle.argtypes = [wt.HANDLE]
user32.FindWindowW.restype = wt.HWND
user32.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
user32.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]

kernel32.OpenProcess.restype = wt.HANDLE
kernel32.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
kernel32.OpenThread.restype = wt.HANDLE
kernel32.OpenThread.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
kernel32.GetThreadDescription.restype = ctypes.c_long
kernel32.GetThreadDescription.argtypes = [wt.HANDLE, ctypes.POINTER(ctypes.c_void_p)]
kernel32.GetThreadPriority.restype = ctypes.c_int
kernel32.GetThreadPriority.argtypes = [wt.HANDLE]
kernel32.CreateToolhelp32Snapshot.restype = wt.HANDLE
kernel32.CreateToolhelp32Snapshot.argtypes = [wt.DWORD, wt.DWORD]
kernel32.LocalFree.restype = ctypes.c_void_p
kernel32.LocalFree.argtypes = [ctypes.c_void_p]
psapi.GetProcessMemoryInfo.restype = wt.BOOL
psapi.GetProcessMemoryInfo.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD]

TH32CS_SNAPTHREAD = 0x00000004
THREAD_QUERY_INFORMATION = 0x0040
THREAD_QUERY_LIMITED_INFORMATION = 0x0800
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


class THREADENTRY32(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ThreadID", wt.DWORD),
        ("th32OwnerProcessID", wt.DWORD), ("tpBasePri", ctypes.c_long), ("tpDeltaPri", ctypes.c_long),
        ("dwFlags", wt.DWORD),
    ]


class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("cb", wt.DWORD), ("PageFaultCount", wt.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


class FILETIME(ctypes.Structure):
    _fields_ = [("dwLowDateTime", wt.DWORD), ("dwHighDateTime", wt.DWORD)]


kernel32.GetThreadTimes.argtypes = [wt.HANDLE, ctypes.POINTER(FILETIME), ctypes.POINTER(FILETIME),
                                    ctypes.POINTER(FILETIME), ctypes.POINTER(FILETIME)]
kernel32.GetThreadTimes.restype = wt.BOOL
kernel32.GetProcessTimes.argtypes = [wt.HANDLE, ctypes.POINTER(FILETIME), ctypes.POINTER(FILETIME),
                                     ctypes.POINTER(FILETIME), ctypes.POINTER(FILETIME)]
kernel32.GetProcessTimes.restype = wt.BOOL


def ft_ms(ft):
    return ((ft.dwHighDateTime << 32) | ft.dwLowDateTime) / 10000.0


def thread_times(handle):
    c, e, k, u = FILETIME(), FILETIME(), FILETIME(), FILETIME()
    if not kernel32.GetThreadTimes(handle, ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u)):
        return None
    return ft_ms(k) + ft_ms(u)  # ms of kernel + user


def thread_name(handle):
    p = ctypes.c_void_p()
    try:
        hr = kernel32.GetThreadDescription(handle, ctypes.byref(p))
        if hr < 0 or not p.value:
            return ""
        return ctypes.wstring_at(p.value)
    finally:
        if p.value:
            kernel32.LocalFree(p)


def snapshot_threads(pid):
    out = {}
    snap = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    if snap == INVALID_HANDLE_VALUE:
        return out
    te = THREADENTRY32()
    te.dwSize = ctypes.sizeof(THREADENTRY32)
    try:
        ok = kernel32.Thread32First(snap, ctypes.byref(te))
        while ok:
            if te.th32OwnerProcessID == pid:
                tid = int(te.th32ThreadID)
                h = kernel32.OpenThread(THREAD_QUERY_INFORMATION | THREAD_QUERY_LIMITED_INFORMATION, False, tid)
                if h:
                    try:
                        ms = thread_times(h)
                        out[tid] = {
                            "tid": tid,
                            "name": thread_name(h) or "(unnamed)",
                            "prio": kernel32.GetThreadPriority(h),
                            "cpu_ms": ms if ms is not None else 0.0,
                        }
                    finally:
                        kernel32.CloseHandle(h)
            ok = kernel32.Thread32Next(snap, ctypes.byref(te))
    finally:
        kernel32.CloseHandle(snap)
    return out


def process_times_ms(pid):
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h:
        return None
    try:
        c, e, k, u = FILETIME(), FILETIME(), FILETIME(), FILETIME()
        if not kernel32.GetProcessTimes(h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u)):
            return None
        return ft_ms(k) + ft_ms(u)
    finally:
        kernel32.CloseHandle(h)


def memory_mb(pid):
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h:
        return None
    try:
        pmc = PROCESS_MEMORY_COUNTERS()
        pmc.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS)
        if not psapi.GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb):
            return None
        return {
            "working_set_mb": pmc.WorkingSetSize / (1024 * 1024),
            "peak_working_set_mb": pmc.PeakWorkingSetSize / (1024 * 1024),
            "private_mb": pmc.PrivateUsage / (1024 * 1024),
            "commit_mb": pmc.PagefileUsage / (1024 * 1024),
            "page_faults": pmc.PageFaultCount,
        }
    finally:
        kernel32.CloseHandle(h)


def cim_raw_threads(pid):
    """Context switches (raw cumulative) + PriorityCurrent from Win32_PerfRawData."""
    cmd = ('Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess=%d" | '
           'Select-Object IDThread,ContextSwitchesPersec,PercentProcessorTime,PriorityCurrent,ThreadState | '
           'ConvertTo-Json -Compress' % pid)
    r = subprocess.run(["powershell", "-NoProfile", "-Command", cmd], capture_output=True, text=True)
    if r.returncode != 0 or not r.stdout.strip():
        return {}
    data = json.loads(r.stdout)
    if isinstance(data, dict):
        data = [data]
    return {int(d["IDThread"]): d for d in data}


def exchange(pipe_name, line):
    data = (line + "\n").encode("utf-8")
    h = kernel32.CreateFileW(pipe_name, GENERIC_READ | GENERIC_WRITE, 0, None, OPEN_EXISTING, 0, None)
    if h == INVALID_HANDLE_VALUE or not h:
        raise OSError("CreateFileW(%s) err=%d" % (pipe_name, ctypes.get_last_error()))
    try:
        written = wt.DWORD(0)
        if not kernel32.WriteFile(h, data, len(data), ctypes.byref(written), None):
            raise OSError("WriteFile err=%d" % ctypes.get_last_error())
        buf = bytearray()
        chunk = ctypes.create_string_buffer(4096)
        deadline = time.time() + 3.0
        while b"\n" not in buf and time.time() < deadline:
            got = wt.DWORD(0)
            if not kernel32.ReadFile(h, chunk, 4096, ctypes.byref(got), None):
                raise OSError("ReadFile err=%d" % ctypes.get_last_error())
            if got.value == 0:
                break
            buf.extend(chunk.raw[:got.value])
        return bytes(buf).split(b"\n", 1)[0].decode("utf-8", "replace")
    finally:
        kernel32.CloseHandle(h)


def log_path():
    return os.path.join(os.environ["LOCALAPPDATA"], "SkyUltra", "logs", "skyultra.log")


def log_growth(offset):
    p = log_path()
    try:
        with open(p, "rb") as f:
            f.seek(offset)
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def parse_lines(text):
    out = []
    for ln in text.splitlines():
        m = re.match(r"^\[(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3})\] (.*)$", ln)
        if m:
            t = time.mktime(time.strptime(m.group(1)[:19], "%Y-%m-%d %H:%M:%S")) + int(m.group(1)[20:23]) / 1000.0
            out.append((t, m.group(2)))
    return out


def seed_reg():
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, TEST_KEY) as k:
        winreg.SetValueEx(k, "DisclaimerAcceptedVersion", 0, winreg.REG_DWORD, 1)
        winreg.SetValueEx(k, "MirrorEnabled", 0, winreg.REG_DWORD, 1)
        try:
            winreg.DeleteValue(k, "ControlPipePath")
        except OSError:
            pass


def read_pipe_path():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, TEST_KEY) as k:
            v, _ = winreg.QueryValueEx(k, "ControlPipePath")
            return v
    except OSError:
        return None


def launch(probe_file):
    seed_reg()
    lp = log_path()
    os.makedirs(os.path.dirname(lp), exist_ok=True)
    off = os.path.getsize(lp) if os.path.exists(lp) else 0
    env = dict(os.environ)
    env["SKYULTRA_REG_KEY"] = TEST_KEY
    env["SKYULTRA_PANEL_NOACTIVATE"] = "1"
    env["SKYULTRA_MENU_PROBE_FILE"] = probe_file
    t_launch = time.perf_counter()
    p = subprocess.Popen([EXE, "--mock-ready", "--reg-key=" + TEST_KEY], env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, close_fds=True)
    return p, t_launch, off


def wait_pipe(p, t_launch, timeout=10.0):
    pipe = None
    while time.perf_counter() - t_launch < timeout:
        pipe = read_pipe_path()
        if pipe:
            break
        if p.poll() is not None:
            return None, None, None
        time.sleep(0.0005)
    if not pipe:
        return None, None, None
    t_reg = time.perf_counter() - t_launch
    status_ms = None
    for _ in range(400):
        try:
            resp = exchange(pipe, '{"cmd":"status"}')
            obj = json.loads(resp)
            if obj.get("ok") is True:
                status_ms = (time.perf_counter() - t_launch) * 1000.0
                return status_ms, t_reg * 1000.0, obj
        except Exception:
            pass
        if p.poll() is not None:
            break
    return status_ms, t_reg * 1000.0, None


def quit_gracefully(p, timeout=8.0):
    h = user32.FindWindowW("SkyUltraBridge", None)
    t0 = time.perf_counter()
    if h:
        user32.PostMessageW(h, 0x8001, 1, 0x0205)  # WM_APP_TRAY, right-button up -> probe menu -> 3=quit
    try:
        rc = p.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        p.kill()
        return None, None
    return rc, (time.perf_counter() - t0) * 1000.0


def milestone(lines, needle):
    for t, m in lines:
        if needle in m:
            return t, m
    return None, None


def run_startup(n):
    probe = os.path.join(tempfile.gettempdir(), "sky_perf_menu_probe.txt")
    with open(probe, "w") as f:
        f.write("3")
    rows = []
    for i in range(n):
        p, t_launch, off = launch(probe)
        status_ms, reg_ms, obj = wait_pipe(p, t_launch)
        time.sleep(0.4)
        lines = parse_lines(log_growth(off))
        rc, exit_ms = quit_gracefully(p)
        first_t, first_m = lines[0] if lines else (None, None)
        started_t, started_m = milestone(lines, "skyultra: started")
        pipe_t, pipe_m = milestone(lines, "skyultra: control pipe")
        rows.append({
            "run": i + 1,
            "launch_to_status_ok_ms": status_ms,
            "launch_to_pipe_reg_ms": reg_ms,
            "log_first_line": first_m,
            "first_line_to_started_ms": None if not (first_t and started_t) else (started_t - first_t) * 1000.0,
            "first_line_to_pipe_listening_ms": None if not (first_t and pipe_t) else (pipe_t - first_t) * 1000.0,
            "exit_rc": rc,
            "exit_ms": exit_ms,
            "status_ok": bool(obj and obj.get("ok")),
            "started_line": started_m,
        })
    return rows


def run_idle(seconds):
    probe = os.path.join(tempfile.gettempdir(), "sky_perf_menu_probe.txt")
    with open(probe, "w") as f:
        f.write("3")
    p, t_launch, off = launch(probe)
    status_ms, reg_ms, obj = wait_pipe(p, t_launch)
    if not obj:
        print("startup failed; aborting idle")
        quit_gracefully(p)
        return
    pid = p.pid
    time.sleep(2.5)  # settle (first mirror pass, tray refresh, etc.)
    mem = memory_mb(pid)
    # CIM sample 1, then thread-time snapshot, sleep, snapshot, CIM sample 2
    cim1 = cim_raw_threads(pid)
    s0 = snapshot_threads(pid)
    p0 = process_times_ms(pid)
    t_s0 = time.perf_counter()
    cim_t1 = time.perf_counter()
    time.sleep(seconds)
    t_s1 = time.perf_counter()
    s1 = snapshot_threads(pid)
    p1 = process_times_ms(pid)
    cim2 = cim_raw_threads(pid)
    cim_t2 = time.perf_counter()

    out = []
    out.append("== idle window %.3f s (pid %d)" % (t_s1 - t_s0, pid))
    out.append("memory: working_set=%.1f MB peak_ws=%.1f MB private=%.1f MB commit=%.1f MB page_faults=%d" % (
        mem["working_set_mb"], mem["peak_working_set_mb"], mem["private_mb"], mem["commit_mb"], mem["page_faults"]))
    total_ms = (p1 - p0) if (p1 is not None and p0 is not None) else 0.0
    out.append("process CPU: %.2f ms in %.2fs = %.4f %% of one core (%.4f %% of %d logical CPUs)" % (
        total_ms, seconds, 100.0 * total_ms / (seconds * 1000.0), 100.0 * total_ms / (seconds * 1000.0) / os.cpu_count(), os.cpu_count()))
    # cim deltas
    cim_win = max(1e-6, cim_t2 - cim_t1)
    out.append("")
    out.append("%-8s %-24s %5s %10s %10s %10s %10s" % (
        "tid", "name", "prio", "cpu_ms", "cpu_%%1core", "ctx_sw/s", "wait_state"))
    for tid, info in sorted(s1.items(), key=lambda kv: -((kv[1]["cpu_ms"] - s0.get(kv[0], {}).get("cpu_ms", kv[1]["cpu_ms"])))):
        d = info["cpu_ms"] - s0.get(tid, {}).get("cpu_ms", info["cpu_ms"])
        c1 = cim1.get(tid, {})
        c2 = cim2.get(tid, {})
        csw = None
        if c1 and c2:
            csw = (int(c2.get("ContextSwitchesPersec", 0)) - int(c1.get("ContextSwitchesPersec", 0))) / cim_win
        out.append("%-8d %-24s %5d %10.3f %10.4f %10s %10s" % (
            tid, info["name"][:24], info["prio"], d, 100.0 * d / (seconds * 1000.0),
            ("%.1f" % csw) if csw is not None else "n/a",
            "%s/%s" % (c2.get("ThreadState", ""), c2.get("PriorityCurrent", "")) if c2 else "n/a"))
    out.append("")
    out.append("cim delta window=%.2fs" % cim_win)
    if obj:
        out.append("status: mode=%s prereq=%s vhid=%s counts=%s" % (
            obj.get("mode"), obj.get("prerequisitesReady"), obj.get("vhid"), obj.get("counts")))
    rc, exit_ms = quit_gracefully(p)
    out.append("exit rc=%s in %.1f ms" % (rc, exit_ms if exit_ms is not None else -1))
    print("\n".join(out))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--startup-runs", type=int, default=3)
    ap.add_argument("--idle-seconds", type=float, default=10.0)
    ap.add_argument("--only", choices=["startup", "idle"], default=None)
    a = ap.parse_args()
    print("proc_bench: exe=%s exe_size=%d key=%s" % (EXE, os.path.getsize(EXE), TEST_KEY))
    if a.only in (None, "startup"):
        rows = run_startup(a.startup_runs)
        print("== startup (mock-ready, reg key %s, NOACTIVATE)" % TEST_KEY)
        for r in rows:
            print(json.dumps(r, ensure_ascii=False))
    if a.only in (None, "idle"):
        time.sleep(1.0)
        run_idle(a.idle_seconds)


if __name__ == "__main__":
    main()
