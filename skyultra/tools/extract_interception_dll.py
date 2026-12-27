"""Extract the x64 Interception API dll from the pinned archive into dist/driver/.

The app loads `interception.dll` at runtime through the PR17 search order
(exe dir -> exe dir\\driver -> %ProgramFiles%\\SkyUltra\\driver -> System32 ->
bare name). dist/ only shipped the zip, so a machine where the driver was
installed without the SkyUltra script (no %ProgramFiles%\\SkyUltra\\driver, no
copy in the exe directory) could not find the dll even though the kernel
driver services were RUNNING. This step puts the x64 dll next to the package
so `dist\\driver\\interception.dll` is always found by candidate #2.

Guarantees:
  - refuses to extract unless the archive SHA-256 equals the pinned
    INTERCEPTION_ZIP_SHA256 in src/driver_pkg.rt;
  - extracts only `Interception/library/x64/interception.dll` (a 64-bit PE);
  - the extracted bytes must hash to INTERCEPTION_DLL_SHA256 (the digest of
    the x64 dll recorded for Interception v1.0.1);
  - leaves the output untouched when it already holds the same bytes.

Usage: python -I tools/extract_interception_dll.py
           [--rt src/driver_pkg.rt] [--zip ../probes/vhid/dl/Interception.zip]
           [--out dist/driver/interception.dll]
Exit: 0 ok, 1 guard failure, 2 usage/IO error.
"""
import hashlib
import os
import re
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ALL_ZERO = "0" * 64

# SHA-256 of Interception/library/x64/interception.dll inside the pinned
# Interception v1.0.1 archive (probes/vhid/out/zip-extracted-sha256.txt).
INTERCEPTION_DLL_SHA256 = "AB88164C11B1B48488772D4C3BFAA4509D5B0AE9DBC5A691DC4F96F0260443C8"

MEMBER_SUFFIX = "library/x64/interception.dll"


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


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest().upper()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def find_member(names):
    hits = [n for n in names if n.replace("\\", "/").lower().endswith(MEMBER_SUFFIX)]
    if len(hits) != 1:
        return None
    return hits[0]


def main(argv):
    rt = os.path.join(ROOT, "src", "driver_pkg.rt")
    zip_path = os.path.join(ROOT, "..", "probes", "vhid", "dl", "Interception.zip")
    out = os.path.join(ROOT, "dist", "driver", "interception.dll")
    args = argv[1:]
    i = 0
    while i < len(args):
        if args[i] == "--rt" and i + 1 < len(args):
            rt = args[i + 1]
            i += 2
        elif args[i] == "--zip" and i + 1 < len(args):
            zip_path = args[i + 1]
            i += 2
        elif args[i] == "--out" and i + 1 < len(args):
            out = args[i + 1]
            i += 2
        else:
            print("usage: extract_interception_dll.py [--rt FILE] [--zip FILE] [--out FILE]")
            return 2

    try:
        with open(rt, "r", encoding="utf-8") as f:
            pinned = (parse_str_const(f.read(), "INTERCEPTION_ZIP_SHA256") or "").upper()
    except OSError as e:
        print(f"extract_interception_dll: cannot read {rt}: {e}")
        return 2
    if len(pinned) != 64 or pinned == ALL_ZERO:
        print("extract_interception_dll: FAIL: INTERCEPTION_ZIP_SHA256 is not pinned")
        return 1
    if not os.path.isfile(zip_path):
        print(f"extract_interception_dll: FAIL: archive missing: {zip_path}")
        return 1
    zsha = sha256_file(zip_path).upper()
    if zsha != pinned:
        print(f"extract_interception_dll: FAIL: archive sha256={zsha} != pinned={pinned}")
        return 1

    try:
        with zipfile.ZipFile(zip_path, "r") as zf:
            member = find_member(zf.namelist())
            if member is None:
                print(f"extract_interception_dll: FAIL: {MEMBER_SUFFIX} not found in archive")
                return 1
            data = zf.read(member)
    except (OSError, zipfile.BadZipFile) as e:
        print(f"extract_interception_dll: cannot read archive {zip_path}: {e}")
        return 2

    if data[:2] != b"MZ":
        print("extract_interception_dll: FAIL: extracted file is not a PE image")
        return 1
    dsha = sha256_bytes(data).upper()
    if dsha != INTERCEPTION_DLL_SHA256:
        print(
            "extract_interception_dll: FAIL: x64 interception.dll sha256="
            f"{dsha} != expected {INTERCEPTION_DLL_SHA256}"
        )
        return 1

    try:
        if os.path.isfile(out):
            with open(out, "rb") as f:
                if sha256_bytes(f.read()) == dsha:
                    print(f"extract_interception_dll: up to date {out} sha256={dsha}")
                    return 0
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        tmp = out + ".tmp"
        with open(tmp, "wb") as f:
            f.write(data)
        os.replace(tmp, out)
    except OSError as e:
        print(f"extract_interception_dll: cannot write {out}: {e}")
        return 2
    print(f"extract_interception_dll: wrote {out} sha256={dsha}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
