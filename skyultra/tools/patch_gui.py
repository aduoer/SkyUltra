"""Patch a PE32+ exe from console subsystem (3) to GUI subsystem (2).

Usage: python -I tools/patch_gui.py <SkyUltra.exe> [out.exe]

Rattle always emits a console-subsystem exe; SkyUltra is a tray app and must
not allocate a console window. Only the Subsystem field of the optional
header changes; the file is otherwise untouched (idempotent).
"""
import struct
import sys


def main(argv):
    if len(argv) < 2:
        print("usage: patch_gui.py <exe> [out.exe]")
        return 2
    src = argv[1]
    dst = argv[2] if len(argv) > 2 else src
    with open(src, "rb") as f:
        data = bytearray(f.read())
    if data[:2] != b"MZ":
        print(f"patch_gui: {src} is not a PE file")
        return 1
    e_lfanew = struct.unpack_from("<I", data, 0x3C)[0]
    if data[e_lfanew:e_lfanew + 4] != b"PE\0\0":
        print(f"patch_gui: {src} has no PE signature")
        return 1
    opt = e_lfanew + 24
    magic = struct.unpack_from("<H", data, opt)[0]
    if magic != 0x20B:
        print(f"patch_gui: {src} is not PE32+ (magic=0x{magic:x})")
        return 1
    old = struct.unpack_from("<H", data, opt + 68)[0]
    struct.pack_into("<H", data, opt + 68, 2)
    with open(dst, "wb") as f:
        f.write(data)
    print(f"patched subsystem {old} -> 2 in {dst}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
