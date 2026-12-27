"""Build guard for the pinned Interception driver package (gap-remediation §5.2-A).

Checks, before anything is packaged into dist/:
  1. src/driver_pkg.rt pins INTERCEPTION_ZIP_SHA256 as a 64-char hex SHA-256 that is
     not the all-zero placeholder;
  2. no other .rt source still contains a 64-char all-zero placeholder literal;
  3. the offline package (default ../probes/vhid/dl/Interception.zip) exists and its
     SHA-256 equals the pinned value (case-insensitive);
  4. INTERCEPTION_ZIP_NAME / INTERCEPTION_VERSION / INTERCEPTION_DOWNLOAD_URL are
     non-empty (needed for dist/driver/package.json).

Usage: python -I tools/check_driver_pkg.py [--rt src/driver_pkg.rt]
                                           [--zip ../probes/vhid/dl/Interception.zip]
                                           [--src-dir src]
Exit: 0 ok, 1 guard failure, 2 usage/IO error.
"""
import hashlib
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ALL_ZERO = "0" * 64


def parse_str_const(text, name):
    """Return the concatenated string literal(s) of `pub const <name> ... = "...";`."""
    m = re.search(
        r"pub\s+const\s+" + re.escape(name) + r"\s*:\s*&str\s*=\s*(.*?);",
        text,
        re.S,
    )
    if not m:
        return None
    body = m.group(1)
    parts = re.findall(r'"((?:[^"\\]|\\.)*)"', body)
    if not parts:
        return None
    return "".join(parts).replace("\\\\", "\\").replace('\\"', '"')


def is_hex64(s):
    return len(s) == 64 and all(c in "0123456789abcdefABCDEF" for c in s)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv):
    rt = os.path.join(ROOT, "src", "driver_pkg.rt")
    zip_path = os.path.join(ROOT, "..", "probes", "vhid", "dl", "Interception.zip")
    src_dir = os.path.join(ROOT, "src")
    args = argv[1:]
    i = 0
    while i < len(args):
        if args[i] == "--rt" and i + 1 < len(args):
            rt = args[i + 1]
            i += 2
        elif args[i] == "--zip" and i + 1 < len(args):
            zip_path = args[i + 1]
            i += 2
        elif args[i] == "--src-dir" and i + 1 < len(args):
            src_dir = args[i + 1]
            i += 2
        else:
            print("usage: check_driver_pkg.py [--rt FILE] [--zip FILE] [--src-dir DIR]")
            return 2

    failures = []
    try:
        with open(rt, "r", encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        print(f"check_driver_pkg: cannot read {rt}: {e}")
        return 2

    pinned = parse_str_const(text, "INTERCEPTION_ZIP_SHA256")
    if pinned is None:
        failures.append(f"{rt}: INTERCEPTION_ZIP_SHA256 constant not found")
        pinned = ""
    elif pinned.lower() == ALL_ZERO:
        failures.append(
            f"{rt}: INTERCEPTION_ZIP_SHA256 is still the all-zero placeholder "
            "(pin the real release SHA-256)"
        )
    elif not is_hex64(pinned):
        failures.append(
            f"{rt}: INTERCEPTION_ZIP_SHA256 is not 64 hex chars (len={len(pinned)})"
        )

    for name in ("INTERCEPTION_ZIP_NAME", "INTERCEPTION_VERSION", "INTERCEPTION_DOWNLOAD_URL"):
        v = parse_str_const(text, name)
        if not v:
            failures.append(f"{rt}: {name} missing or empty")

    # Placeholder sweep across every .rt source file (only 64-zero string literals).
    zero_re = re.compile(r'"' + ALL_ZERO + r'"')
    if os.path.isdir(src_dir):
        for fn in sorted(os.listdir(src_dir)):
            if not fn.endswith(".rt"):
                continue
            p = os.path.join(src_dir, fn)
            try:
                with open(p, "r", encoding="utf-8") as f:
                    body = f.read()
            except OSError:
                continue
            if zero_re.search(body):
                failures.append(f"{p}: contains an all-zero 64-hex placeholder literal")

    actual = None
    if not os.path.isfile(zip_path):
        failures.append(f"offline driver package missing: {zip_path}")
    else:
        actual = sha256_file(zip_path)
        if is_hex64(pinned) and pinned.lower() != actual.lower():
            failures.append(
                "pinned SHA-256 does not match the offline package: "
                f"pinned={pinned.upper()} actual={actual.upper()} ({zip_path})"
            )

    if failures:
        for msg in failures:
            print(f"check_driver_pkg: FAIL: {msg}")
        return 1

    print(
        "check_driver_pkg: OK pinned="
        + pinned.upper()
        + " zip="
        + actual.upper()
        + " file="
        + zip_path
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
