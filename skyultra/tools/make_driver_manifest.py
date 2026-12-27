"""Write dist/driver/package.json from the pinned constants in src/driver_pkg.rt.

The manifest shape is fixed by gap-remediation §5.2-A:
    {"file": <zip name>, "sha256": <64-hex, UPPERCASE>, "version": <ver>, "downloadUrl": <url>}

At runtime driver_pkg.rt::load_package() prefers this file next to the exe and falls
back to the built-in constants when it is missing or invalid. This script refuses to
write a manifest whose sha256 is still the all-zero placeholder.

Usage: python -I tools/make_driver_manifest.py [--rt src/driver_pkg.rt] [--out dist/driver/package.json]
Exit: 0 ok, 1 guard failure, 2 usage/IO error.
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ALL_ZERO = "0" * 64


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


def main(argv):
    rt = os.path.join(ROOT, "src", "driver_pkg.rt")
    out = os.path.join(ROOT, "dist", "driver", "package.json")
    args = argv[1:]
    i = 0
    while i < len(args):
        if args[i] == "--rt" and i + 1 < len(args):
            rt = args[i + 1]
            i += 2
        elif args[i] == "--out" and i + 1 < len(args):
            out = args[i + 1]
            i += 2
        else:
            print("usage: make_driver_manifest.py [--rt FILE] [--out FILE]")
            return 2

    try:
        with open(rt, "r", encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        print(f"make_driver_manifest: cannot read {rt}: {e}")
        return 2

    zip_name = parse_str_const(text, "INTERCEPTION_ZIP_NAME") or ""
    sha = (parse_str_const(text, "INTERCEPTION_ZIP_SHA256") or "").upper()
    version = parse_str_const(text, "INTERCEPTION_VERSION") or ""
    url = parse_str_const(text, "INTERCEPTION_DOWNLOAD_URL") or ""

    if not zip_name or not version or not url:
        print("make_driver_manifest: FAIL: name/version/downloadUrl constant missing")
        return 1
    if sha == ALL_ZERO or len(sha) != 64 or any(c not in "0123456789ABCDEF" for c in sha):
        print("make_driver_manifest: FAIL: INTERCEPTION_ZIP_SHA256 is not a pinned 64-hex value")
        return 1

    manifest = {
        "file": zip_name,
        "sha256": sha,
        "version": version,
        "downloadUrl": url,
    }
    try:
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        with open(out, "w", encoding="utf-8", newline="\n") as f:
            json.dump(manifest, f, indent=2)
            f.write("\n")
    except OSError as e:
        print(f"make_driver_manifest: cannot write {out}: {e}")
        return 2
    print(f"make_driver_manifest: wrote {out} sha256={sha}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
