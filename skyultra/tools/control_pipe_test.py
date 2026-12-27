#!/usr/bin/env python3
"""WP-C control-pipe test client for SkyUltra.

Connects to the named pipe published by SkyUltra (ControlPipePath under the
test registry key, or SKYULTRA_CONTROL_PIPE / --pipe), sends one JSON line per
request and prints the reply line.  Covers the 7 commands of
docs/spec/03-control-api.md plus protocol error cases.

Usage:
  python tools/control_pipe_test.py [--pipe \\\\.\\pipe\\skyultra-...] [--reg-key Software\\SkyUltraWpCTest] [--raw]
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import json
import os
import sys
import tempfile

GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
OPEN_EXISTING = 3
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.CreateFileW.restype = wt.HANDLE
kernel32.CreateFileW.argtypes = [
    wt.LPCWSTR, wt.DWORD, wt.DWORD, ctypes.c_void_p, wt.DWORD, wt.DWORD, wt.HANDLE,
]
kernel32.WriteFile.restype = wt.BOOL
kernel32.WriteFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.c_void_p]
kernel32.ReadFile.restype = wt.BOOL
kernel32.ReadFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.c_void_p]
kernel32.CloseHandle.restype = wt.BOOL
kernel32.CloseHandle.argtypes = [wt.HANDLE]
kernel32.WaitNamedPipeW.restype = wt.BOOL
kernel32.WaitNamedPipeW.argtypes = [wt.LPCWSTR, wt.DWORD]


def open_pipe(name):
    for _ in range(100):
        h = kernel32.CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, None, OPEN_EXISTING, 0, None)
        if h != INVALID_HANDLE_VALUE and h is not None:
            return h
        err = ctypes.get_last_error()
        if err not in (2, 231):  # FILE_NOT_FOUND / ERROR_PIPE_BUSY
            break
        if err == 231:
            kernel32.WaitNamedPipeW(name, 500)
        else:
            import time
            time.sleep(0.05)
    raise OSError("CreateFileW(%s) failed: win32 error %d" % (name, ctypes.get_last_error()))


def exchange(name, line):
    data = (line + "\n").encode("utf-8")
    h = open_pipe(name)
    try:
        written = wt.DWORD(0)
        if not kernel32.WriteFile(h, data, len(data), ctypes.byref(written), None):
            raise OSError("WriteFile failed: %d" % ctypes.get_last_error())
        buf = bytearray()
        chunk = ctypes.create_string_buffer(4096)
        while b"\n" not in buf:
            got = wt.DWORD(0)
            if not kernel32.ReadFile(h, chunk, 4096, ctypes.byref(got), None):
                raise OSError("ReadFile failed: %d" % ctypes.get_last_error())
            if got.value == 0:
                break
            buf.extend(chunk.raw[: got.value])
        return bytes(buf).split(b"\n", 1)[0].decode("utf-8", "replace")
    finally:
        kernel32.CloseHandle(h)


def discover_pipe(args):
    if args.pipe:
        return args.pipe
    env = os.environ.get("SKYULTRA_CONTROL_PIPE")
    if env:
        return env
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, args.reg_key) as k:
            val, _ = winreg.QueryValueEx(k, "ControlPipePath")
            if val:
                return val
    except OSError as e:
        print("registry lookup failed (%s): %s" % (args.reg_key, e), file=sys.stderr)
    raise SystemExit("cannot discover control pipe; pass --pipe or set SKYULTRA_CONTROL_PIPE")


class Runner:
    def __init__(self, pipe, raw):
        self.pipe = pipe
        self.raw = raw
        self.passed = 0
        self.failed = 0

    def call(self, label, req, check):
        line = req if isinstance(req, str) else json.dumps(req, separators=(",", ":"), ensure_ascii=False)
        try:
            resp = exchange(self.pipe, line)
        except OSError as e:
            print(">> %-26s %s" % (label, line))
            print("   REQUEST ERROR: %s" % e)
            self.failed += 1
            return None
        print(">> %-26s %s" % (label, line))
        shown = resp if self.raw or len(resp) <= 1800 else resp[:1800] + "...(truncated)"
        print("<< %-26s %s" % (label, shown))
        try:
            obj = json.loads(resp) if not self.raw else None
        except ValueError as e:
            obj = None
            if check is not None:
                print("   FAIL: reply is not JSON (%s)" % e)
                self.failed += 1
                return None
        if check is None:
            return obj
        try:
            ok, why = check(obj)
        except Exception as e:  # noqa: BLE001
            ok, why = False, "check raised %r" % (e,)
        if ok:
            self.passed += 1
            print("   PASS %s" % label)
        else:
            self.failed += 1
            print("   FAIL %s: %s" % (label, why))
        return obj


def want(cond, why):
    return (True, "ok") if cond else (False, why)


def is_ok(o):
    return isinstance(o, dict) and o.get("ok") is True


def is_err(o, text=None):
    return (
        isinstance(o, dict)
        and o.get("ok") is False
        and isinstance(o.get("error"), str)
        and (text is None or o.get("error") == text)
    )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pipe", default=None)
    ap.add_argument("--reg-key", default=r"Software\SkyUltraWpCTest")
    ap.add_argument("--raw", action="store_true", help="do not parse replies, just print")
    args = ap.parse_args()
    pipe = discover_pipe(args)
    print("pipe = %s" % pipe)
    r = Runner(pipe, args.raw)

    # ---- status ----
    def chk_status(o):
        need = [
            "ok", "pid", "socket", "pipe", "platform", "prerequisitesReady", "mirror",
            "mirrorMode", "mirrorWindows", "protectedWindows", "frames", "tapReady",
            "tapLevel", "mode", "scope", "counts", "vhid", "compat",
        ]
        miss = [k for k in need if k not in o]
        if miss:
            return False, "missing fields %s" % miss
        if not is_ok(o):
            return False, "ok != true"
        if o["platform"] != "windows" or o["socket"] != o["pipe"] or not o["socket"].startswith("\\\\.\\pipe\\skyultra-"):
            return False, "platform/socket/pipe"
        if not isinstance(o["pid"], int) or o["pid"] <= 0:
            return False, "pid"
        if o["prerequisitesReady"] != 1 or o["tapReady"] != 1 or o["mirrorMode"] != "global" or o["scope"] != "global":
            return False, "ready/mirrorMode/scope"
        if not isinstance(o["compat"], str) or not o["compat"]:
            return False, "compat"
        c = o["counts"]
        for k in ["vhidRelay", "vhidMouseMove", "unicodePassthrough", "physicalFastPath", "crossProcWdaBlocked"]:
            if not isinstance(c.get(k), int):
                return False, "counts.%s" % k
        v = o["vhid"]
        for k in ["bridgeOnline", "karabinerConnected", "driverActivated", "driverConnected",
                  "versionMismatch", "kbdReady", "pointingReady", "bridgePid", "reportsSent", "backend"]:
            if k not in v:
                return False, "vhid.%s" % k
        return True, "ok"
    r.call("status", {"cmd": "status"}, chk_status)

    # ---- mode ----
    r.call("mode off", {"cmd": "mode", "mode": "off"}, lambda o: want(is_ok(o) and o.get("mode") == "off", "want ok mode=off"))
    r.call("mode vhid", {"cmd": "mode", "mode": "vhid"}, lambda o: want(is_ok(o) and o.get("mode") == "vhid", "want ok mode=vhid"))
    r.call("mode on(alias)", {"cmd": "mode", "mode": "on"}, lambda o: want(is_ok(o) and o.get("mode") == "vhid", "alias on"))
    r.call("mode mode2(alias)", {"cmd": "mode", "mode": "mode2"}, lambda o: want(is_ok(o) and o.get("mode") == "vhid", "alias mode2"))
    r.call("mode mode2a(alias)", {"cmd": "mode", "mode": "mode2a"}, lambda o: want(is_ok(o) and o.get("mode") == "vhid", "alias mode2a"))
    r.call("mode bad", {"cmd": "mode", "mode": "usb"}, lambda o: want(is_err(o, "invalid mode (use off|vhid)"), "want invalid mode error"))
    r.call("mode missing", {"cmd": "mode"}, lambda o: want(is_err(o, "missing mode (off|vhid)"), "want missing mode error"))
    r.call("mode non-str", {"cmd": "mode", "mode": 1}, lambda o: want(is_err(o, "missing mode (off|vhid)"), "want missing mode error"))
    r.call("mode off again", {"cmd": "mode", "mode": "off"}, lambda o: want(is_ok(o) and o.get("mode") == "off", "off"))

    # ---- mirror ----
    # MirrorEnabled defaults to 1 when the registry value is absent (load_prefs),
    # so a fresh key reports mirror=1; only the shape is checked here.
    r.call("mirror read", {"cmd": "mirror"}, lambda o: want(is_ok(o) and o.get("mirror") in (0, 1, False, True), "mirror read ok"))
    r.call("mirror false first", {"cmd": "mirror", "enabled": False}, lambda o: want(is_ok(o) and o.get("mirror") in (0, False), "disable mirror"))
    r.call("mirror read off", {"cmd": "mirror"}, lambda o: want(is_ok(o) and o.get("mirror") in (0, False), "mirror read off"))
    r.call("mirror true", {"cmd": "mirror", "enabled": True}, lambda o: want(is_ok(o) and o.get("mirror") in (1, True), "enable mirror"))
    r.call("status after mirror", {"cmd": "status"}, lambda o: want(is_ok(o) and o.get("mirror") in (1, True) and o.get("mirrorWindows", 0) >= 0, "status mirror on"))
    r.call("mirror false", {"cmd": "mirror", "enabled": False}, lambda o: want(is_ok(o) and o.get("mirror") in (0, False), "disable mirror"))
    r.call("mirror bad type", {"cmd": "mirror", "enabled": "yes"}, lambda o: want(is_err(o, "invalid enabled (expected boolean)"), "invalid enabled"))
    r.call("mirror 1 numeric", {"cmd": "mirror", "enabled": 1}, lambda o: want(is_ok(o) and o.get("mirror") in (1, True), "numeric 1 ok"))
    r.call("mirror 0 numeric", {"cmd": "mirror", "enabled": 0}, lambda o: want(is_ok(o) and o.get("mirror") in (0, False), "numeric 0 ok"))

    # ---- vhid_status / inspect_windows ----
    r.call("vhid_status", {"cmd": "vhid_status"}, lambda o: want(is_ok(o) and "vhid" in o and "socket" in o, "vhid_status returns status"))
    def chk_windows(o):
        if not is_ok(o) or not isinstance(o.get("windows"), list):
            return False, "want ok + windows array"
        for w in o["windows"]:
            for k in ("hwnd", "pid", "owner", "affinity", "protected", "bounds"):
                if k not in w:
                    return False, "window missing %s" % k
            b = w["bounds"]
            if not all(k in b for k in ("x", "y", "w", "h")):
                return False, "bounds"
        return True, "ok (%d windows)" % len(o["windows"])
    r.call("inspect_windows", {"cmd": "inspect_windows"}, chk_windows)

    # ---- screenshot ----
    tmp = tempfile.gettempdir()
    shot1 = os.path.join(tmp, "wpc-default.png")
    shot2 = os.path.join(tmp, "wpc-rect.png")
    for p in (shot1, shot2):
        try:
            os.remove(p)
        except OSError:
            pass
    def chk_shot(o, expect_path=None):
        if not is_ok(o) or not isinstance(o.get("path"), str):
            return False, "want ok + path"
        if not os.path.isfile(o["path"]):
            return False, "file not created: %s" % o["path"]
        with open(o["path"], "rb") as f:
            sig = f.read(8)
        if sig != b"\x89PNG\r\n\x1a\n":
            return False, "not a PNG"
        if expect_path and os.path.normcase(o["path"]) != os.path.normcase(expect_path):
            return False, "path %s != %s" % (o["path"], expect_path)
        return True, "ok %s (%d bytes)" % (o["path"], os.path.getsize(o["path"]))
    r.call("screenshot default path", {"cmd": "screenshot", "rect": "0,0,64,64"}, lambda o: chk_shot(o))
    r.call("screenshot explicit path", {"cmd": "screenshot", "path": shot1, "rect": "0,0,32,32"}, lambda o: chk_shot(o, shot1))
    r.call("screenshot rect only", {"cmd": "screenshot", "path": shot2, "rect": "8,8,16,16"}, lambda o: chk_shot(o, shot2))
    r.call("screenshot wid ignored", {"cmd": "screenshot", "wid": 1, "rect": "0,0,8,8"}, lambda o: chk_shot(o))
    r.call("screenshot bad path type", {"cmd": "screenshot", "path": 123}, lambda o: want(is_err(o, "invalid path (expected string)"), "invalid path"))
    r.call("screenshot bad rect type", {"cmd": "screenshot", "rect": 5}, lambda o: want(is_err(o, "invalid rect (expected string)"), "invalid rect"))
    r.call("screenshot bad wid type", {"cmd": "screenshot", "wid": "1"}, lambda o: want(is_err(o, "invalid wid (expected number)"), "invalid wid"))
    r.call("screenshot outside temp", {"cmd": "screenshot", "path": r"C:\Windows\Temp\wpc-evil.png", "rect": "0,0,8,8"},
           lambda o: want(is_err(o), "outside temp must fail"))
    r.call("screenshot dotdot", {"cmd": "screenshot", "path": r"C:\Users\wpc-..\x.png", "rect": "0,0,8,8"},
           lambda o: want(is_err(o), "traversal must fail"))
    r.call("screenshot bad rect fmt", {"cmd": "screenshot", "path": shot1, "rect": "0,0,0,0"},
           lambda o: want(is_err(o), "zero-size rect must fail"))

    # ---- synth_click ----
    r.call("synth_click valid", {"cmd": "synth_click", "x": 100, "y": 200},
           lambda o: want(is_err(o, "synthetic input disabled (SendInput not used in this build)"), "mock: synthetic input disabled"))
    r.call("synth_click missing", {"cmd": "synth_click", "x": 100}, lambda o: want(is_err(o, "missing numeric x/y"), "missing y"))
    r.call("synth_click non-num", {"cmd": "synth_click", "x": "a", "y": 2}, lambda o: want(is_err(o, "missing numeric x/y"), "non numeric"))
    r.call("synth_click range", {"cmd": "synth_click", "x": 100001, "y": 0}, lambda o: want(is_err(o, "invalid or out-of-range x/y"), "out of range"))

    # ---- two concurrent clients ----
    import threading
    results = {}

    def worker(idx):
        try:
            results[idx] = exchange(pipe, json.dumps({"cmd": "status"}))
        except OSError as e:
            results[idx] = "ERR:%s" % e
    ts = [threading.Thread(target=worker, args=(i,)) for i in range(2)]
    for t in ts:
        t.start()
    for t in ts:
        t.join(30)
    ok = True
    for i in range(2):
        rep = results.get(i, "")
        print(">> concurrent[%d]           {\"cmd\":\"status\"}" % i)
        print("<< concurrent[%d]           %s" % (i, rep[:200]))
        try:
            if not is_ok(json.loads(rep)):
                ok = False
        except ValueError:
            ok = False
    if ok:
        r.passed += 1
        print("   PASS concurrent clients")
    else:
        r.failed += 1
        print("   FAIL concurrent clients")

    # ---- protocol errors ----
    r.call("invalid json", "{not json", lambda o: want(is_err(o, "invalid json"), "invalid json"))
    r.call("empty line", "", lambda o: want(is_err(o, "invalid json"), "empty line -> invalid json"))
    r.call("non-object json", "[1,2,3]", lambda o: want(is_err(o, "invalid json"), "top-level array -> invalid json"))
    r.call("missing cmd", "{}", lambda o: want(is_err(o, "missing cmd"), "missing cmd"))
    r.call("cmd non-string", {"cmd": 7}, lambda o: want(is_err(o, "missing cmd"), "cmd non-string"))
    r.call("unknown cmd", {"cmd": "frobnicate"}, lambda o: want(is_err(o, "unknown cmd: frobnicate"), "unknown cmd"))
    r.call("unknown cmd w/ space", {"cmd": "a b"}, lambda o: want(is_err(o, "unknown cmd: a b"), "unknown cmd"))

    # ---- final state back to off ----
    r.call("final mode off", {"cmd": "mode", "mode": "off"}, lambda o: want(is_ok(o) and o.get("mode") == "off", "final off"))
    r.call("final mirror off", {"cmd": "mirror", "enabled": False}, lambda o: want(is_ok(o) and o.get("mirror") in (0, False), "final mirror off"))
    r.call("final status", {"cmd": "status"}, lambda o: want(is_ok(o) and o.get("mode") == "off" and o.get("mirror") in (0, False), "final status off"))

    print("\nRESULT: %d passed, %d failed" % (r.passed, r.failed))
    return 1 if r.failed else 0


if __name__ == "__main__":
    sys.exit(main())
