"""Acceptance check for the packaged skyultra/dist/ tree (WP-H).

Verifies, against the build contract in docs/plan/gap-remediation.md §5.2-A and
the dist layout documented in skyultra/README.md:
  1. the three artifacts exist and are non-empty: SkyUltra.exe, winbridge.dll,
     SkyUltraTester.exe;
  2. SkyUltra.exe and SkyUltraTester.exe are PE32+ GUI-subsystem (2) binaries
     (so no console window is allocated);
  3. dist/scripts/ holds install_vhid.ps1 + uninstall_vhid.ps1, byte-identical to
     skyultra/scripts/;
  4. dist/driver/Interception.zip exists, its SHA-256 equals the pinned
     INTERCEPTION_ZIP_SHA256 in src/driver_pkg.rt, and dist/driver/package.json
     carries the same {file, sha256, version, downloadUrl};
  4b. dist/driver/interception.dll is the x64 interception.dll from that zip
     (the runtime-loaded VHID backend dll the winbridge probe looks for);
  5. --self-test passes for both exes (skip with --no-selftest).

Usage: python -I tools/verify_dist.py [--dist dist] [--no-selftest]
Exit: 0 all checks pass, 1 any failure.
"""
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def parse_str_const(text, name):
    m = re.search(
        r"pub\s+const\s+" + re.escape(name) + r"\s*:\s*&str\s*=\s*(.*?);",
        text,
        re.S,
    )
    if not m:
        return None
    parts = re.findall(r'"((?:[^"\\]|\\.)*)"', m.group(1))
    if not parts:
        return None
    return "".join(parts)


def pe_subsystem(path):
    """Return (magic, subsystem) of a PE file, or (None, None) if not PE."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:2] != b"MZ":
        return None, None
    if len(data) < 0x40:
        return None, None
    e_lfanew = struct.unpack_from("<I", data, 0x3C)[0]
    if data[e_lfanew:e_lfanew + 4] != b"PE\0\0":
        return None, None
    opt = e_lfanew + 24
    magic = struct.unpack_from("<H", data, opt)[0]
    subsystem = struct.unpack_from("<H", data, opt + 68)[0]
    return magic, subsystem


def run_selftest(exe, cwd):
    try:
        p = subprocess.run(
            [exe, "--self-test"],
            cwd=cwd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=60,
        )
    except (OSError, subprocess.TimeoutExpired) as e:
        return False, f"could not run ({e})"
    out = p.stdout.decode("utf-8", errors="replace")
    return p.returncode == 0, f"rc={p.returncode} bytes={len(p.stdout)}"


def main(argv):
    dist = os.path.join(ROOT, "dist")
    selftest = True
    args = argv[1:]
    i = 0
    while i < len(args):
        if args[i] == "--dist" and i + 1 < len(args):
            dist = os.path.abspath(args[i + 1])
            i += 2
        elif args[i] == "--no-selftest":
            selftest = False
            i += 1
        else:
            print("usage: verify_dist.py [--dist DIR] [--no-selftest]")
            return 2

    checks = 0
    failures = []

    def check(cond, msg):
        nonlocal checks
        checks += 1
        if not cond:
            failures.append(msg)

    # 1. three artifacts
    for name in ("SkyUltra.exe", "winbridge.dll", "SkyUltraTester.exe"):
        p = os.path.join(dist, name)
        size = os.path.getsize(p) if os.path.isfile(p) else 0
        check(size > 0, f"missing or empty artifact: dist/{name}")

    # 2. GUI subsystem for both exes
    for name in ("SkyUltra.exe", "SkyUltraTester.exe"):
        p = os.path.join(dist, name)
        if os.path.isfile(p):
            magic, sub = pe_subsystem(p)
            check(
                magic == 0x20B and sub == 2,
                f"dist/{name}: expected PE32+ GUI subsystem (2), got magic={magic} subsystem={sub}",
            )

    # 3. scripts copied byte-identically
    for name in ("install_vhid.ps1", "uninstall_vhid.ps1"):
        src = os.path.join(ROOT, "scripts", name)
        dst = os.path.join(dist, "scripts", name)
        ok = (
            os.path.isfile(src)
            and os.path.isfile(dst)
            and sha256_file(src) == sha256_file(dst)
        )
        check(ok, f"dist/scripts/{name} missing or differs from skyultra/scripts/{name}")

    # 4. driver package + manifest against the pinned constant
    rt_path = os.path.join(ROOT, "src", "driver_pkg.rt")
    pinned = ""
    try:
        with open(rt_path, "r", encoding="utf-8") as f:
            rt_text = f.read()
        pinned = (parse_str_const(rt_text, "INTERCEPTION_ZIP_SHA256") or "").upper()
    except OSError:
        rt_text = ""
    check(len(pinned) == 64 and pinned != "0" * 64, "src/driver_pkg.rt: pin missing/placeholder")

    zip_dst = os.path.join(dist, "driver", "Interception.zip")
    check(os.path.isfile(zip_dst), "missing dist/driver/Interception.zip")
    if os.path.isfile(zip_dst):
        zsha = sha256_file(zip_dst).upper()
        check(
            zsha == pinned,
            f"dist/driver/Interception.zip sha256={zsha} != pinned={pinned}",
        )

    manifest_path = os.path.join(dist, "driver", "package.json")
    check(os.path.isfile(manifest_path), "missing dist/driver/package.json")
    if os.path.isfile(manifest_path):
        try:
            with open(manifest_path, "r", encoding="utf-8") as f:
                man = json.load(f)
        except (OSError, ValueError) as e:
            man = None
            check(False, f"dist/driver/package.json is not valid JSON: {e}")
        if isinstance(man, dict):
            check(
                man.get("file") == (parse_str_const(rt_text, "INTERCEPTION_ZIP_NAME") or ""),
                f"package.json file={man.get('file')!r} does not match driver_pkg.rt",
            )
            check(
                str(man.get("sha256", "")).upper() == pinned,
                f"package.json sha256={man.get('sha256')!r} does not match pinned",
            )
            check(
                man.get("version") == (parse_str_const(rt_text, "INTERCEPTION_VERSION") or ""),
                f"package.json version={man.get('version')!r} does not match driver_pkg.rt",
            )
            check(
                man.get("downloadUrl") == (parse_str_const(rt_text, "INTERCEPTION_DOWNLOAD_URL") or ""),
                f"package.json downloadUrl={man.get('downloadUrl')!r} does not match driver_pkg.rt",
            )
            if os.path.isfile(zip_dst):
                check(
                    man.get("file") == "Interception.zip"
                    and os.path.basename(zip_dst) == man.get("file"),
                    f"package.json file={man.get('file')!r} does not name the packaged zip",
                )

    # 4b. x64 interception.dll next to the package (winbridge vhid probe loads
    #     `exe dir\driver\interception.dll`; without it a machine whose driver was
    #     installed outside the SkyUltra script never reaches the Interception backend).
    dll_dst = os.path.join(dist, "driver", "interception.dll")
    if not os.path.isfile(dll_dst):
        check(False, "missing dist/driver/interception.dll")
    else:
        dll_sha = sha256_file(dll_dst).upper()
        try:
            with zipfile.ZipFile(zip_dst, "r") as zf:
                member = None
                for n in zf.namelist():
                    if n.replace("\\", "/").lower().endswith("library/x64/interception.dll"):
                        member = n
                        break
                zip_dll_sha = (
                    hashlib.sha256(zf.read(member)).hexdigest().upper() if member else ""
                )
        except (OSError, zipfile.BadZipFile, KeyError):
            zip_dll_sha = ""
        check(
            zip_dll_sha != "" and dll_sha == zip_dll_sha,
            f"dist/driver/interception.dll sha256={dll_sha} != zip x64 interception.dll {zip_dll_sha}",
        )

    # 5. self-tests
    if selftest:
        exe = os.path.join(dist, "SkyUltra.exe")
        if os.path.isfile(exe):
            ok, info = run_selftest(exe, dist)
            check(ok, f"SkyUltra.exe --self-test failed ({info})")
            print(f"verify_dist: SkyUltra.exe --self-test {info}")
        tester = os.path.join(dist, "SkyUltraTester.exe")
        if os.path.isfile(tester):
            ok, info = run_selftest(tester, dist)
            check(ok, f"SkyUltraTester.exe --self-test failed ({info})")
            print(f"verify_dist: SkyUltraTester.exe --self-test {info}")

    if failures:
        for msg in failures:
            print(f"verify_dist: FAIL: {msg}")
        return 1
    print(f"verify_dist: OK ({checks} checks)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
