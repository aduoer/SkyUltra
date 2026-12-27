#!/usr/bin/env bash
# Build SkyUltra into skyultra/dist/:
#   dist/winbridge.dll           - Rust cdylib (Win32 tray / panel / message loop / hooks / VHID / driver)
#   dist/SkyUltra.exe            - Rattle exe (app logic), patched to GUI subsystem
#   dist/SkyUltraTester.exe      - standalone Rust tester window, patched to GUI subsystem
#   dist/scripts/*.ps1           - driver install/uninstall scripts (copied from skyultra/scripts/)
#   dist/driver/Interception.zip - offline pinned Interception v1.0.1 package (from probes/vhid/dl/)
#   dist/driver/package.json     - {file, sha256, version, downloadUrl} manifest (from driver_pkg.rt)
#   dist/driver/interception.dll - x64 Interception API dll extracted from that zip (runtime-loaded)
#
# Usage: ./build.sh            full/incremental build + package + verify_dist.py
#        ./build.sh clean      remove dist/ first
# Each build step is skipped when its outputs are newer than its sources.
# The driver-package guard (tools/check_driver_pkg.py) runs first and fails the
# build when INTERCEPTION_ZIP_SHA256 is still the all-zero placeholder or does
# not match the offline Interception.zip (gap-remediation §5.2-A).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"
TC="$ROOT/toolchain"
DIST="$ROOT/dist"
WINBRIDGE="$ROOT/src/winbridge"
TESTER_SRC="$ROOT/src/tester"
TOOLS="$ROOT/tools"
SCRIPTS_SRC="$ROOT/scripts"
DRIVER_ZIP_SRC="${DRIVER_ZIP_SRC:-$ROOT/../probes/vhid/dl/Interception.zip}"
RUSTC="${RUSTC:-$HOME/.cargo/bin/rustc.exe}"
PYTHON="${PYTHON:-python}"
export RUSTC PYTHON

if [ "${1:-}" = "clean" ]; then
  rm -rf "$DIST"
  echo "build: cleaned dist/"
fi
mkdir -p "$DIST"

if [ ! -x "$RUSTC" ]; then
  echo "build: rustc not found at $RUSTC (set RUSTC=...)" >&2
  exit 1
fi
if [ ! -x "$TC/rattle.exe" ]; then
  echo "build: toolchain rattle.exe not found at $TC" >&2
  exit 1
fi

# ---- 0. Driver package guard (placeholder hash / offline zip) ---------------
echo "build: check driver package"
"$PYTHON" -I "$TOOLS/check_driver_pkg.py" \
  --rt "$ROOT/src/driver_pkg.rt" \
  --zip "$DRIVER_ZIP_SRC" \
  --src-dir "$ROOT/src"

# ---- 1. WinBridge DLL (Rust) -----------------------------------------------
DLL="$DIST/winbridge.dll"
need_dll=0
if [ ! -f "$DLL" ]; then
  need_dll=1
elif [ -n "$(find "$WINBRIDGE" -name '*.rs' -newer "$DLL" -print -quit)" ]; then
  need_dll=1
fi
if [ "$need_dll" = 1 ]; then
  echo "build: rustc winbridge.dll"
  "$RUSTC" --edition 2021 --crate-type cdylib -O --crate-name winbridge \
    "$WINBRIDGE/lib.rs" -o "$DLL"
  rm -f "$DIST/winbridge.dll.exp" "$DIST/winbridge.dll.lib" "$DIST/winbridge.pdb" \
        "$ROOT/winbridge.dll.exp" "$ROOT/winbridge.dll.lib" "$ROOT/winbridge.pdb"
else
  echo "build: winbridge.dll up to date"
fi

# ---- 2. Rattle exe ---------------------------------------------------------
EXE="$DIST/SkyUltra.exe"
need_exe=0
if [ ! -f "$EXE" ] || [ "$need_dll" = 1 ]; then
  need_exe=1
elif [ -n "$(find "$ROOT/src" -maxdepth 2 -name '*.rt' -newer "$EXE" -print -quit)" ]; then
  need_exe=1
fi
if [ "$need_exe" = 1 ]; then
  echo "build: rattle SkyUltra.exe"
  DLL_WIN="$(cd "$DIST" && pwd -W)/winbridge.dll"
  "$TC/rattle.exe" build --unproved --baseline --target x86_64-windows \
    --library-crates core,os,access,heap,global,alloc,std --crate-name main \
    --output "$EXE" --image "$DLL_WIN" \
    core="$TC/lib/core.rti" os="$TC/lib/os.rti" access="$TC/lib/access.rti" \
    heap="$TC/lib/heap.rti" global="$TC/lib/global.rti" alloc="$TC/lib/alloc.rti" \
    std="$TC/lib/std.rti" \
    "main=$ROOT/src/main.rt,core,os,access,heap,global,alloc,std"
  # GUI subsystem so no console window appears.
  "$PYTHON" -I "$TOOLS/patch_gui.py" "$EXE"
else
  echo "build: SkyUltra.exe up to date"
fi

# ---- 3. Tester exe (Rust, own build script in src/tester/build.sh) ---------
TESTER_EXE="$DIST/SkyUltraTester.exe"
need_tester=0
if [ ! -f "$TESTER_EXE" ]; then
  need_tester=1
elif [ -n "$(find "$TESTER_SRC" -maxdepth 1 -name '*.rs' -newer "$TESTER_EXE" -print -quit)" ]; then
  need_tester=1
fi
if [ "$need_tester" = 1 ]; then
  echo "build: SkyUltraTester.exe"
  bash "$TESTER_SRC/build.sh" build
  # src/tester/build.sh creates src/tester/tmp unconditionally; drop it when empty.
  rmdir "$TESTER_SRC/tmp" 2>/dev/null || true
else
  echo "build: SkyUltraTester.exe up to date"
fi

# ---- 4. dist/scripts: driver PowerShell scripts ----------------------------
echo "build: dist/scripts/"
rm -rf "$DIST/scripts"
mkdir -p "$DIST/scripts"
cp -R "$SCRIPTS_SRC"/. "$DIST/scripts/"

# ---- 5. dist/driver: offline package + manifest ----------------------------
echo "build: dist/driver/"
mkdir -p "$DIST/driver"
cp -f "$DRIVER_ZIP_SRC" "$DIST/driver/Interception.zip"
"$PYTHON" -I "$TOOLS/make_driver_manifest.py" \
  --rt "$ROOT/src/driver_pkg.rt" \
  --out "$DIST/driver/package.json"
# x64 interception.dll (API dll, loaded at runtime from dist/driver/ by the
# winbridge VHID probe: candidate `exe dir\driver\interception.dll`).
"$PYTHON" -I "$TOOLS/extract_interception_dll.py" \
  --rt "$ROOT/src/driver_pkg.rt" \
  --zip "$DRIVER_ZIP_SRC" \
  --out "$DIST/driver/interception.dll"

# ---- 6. Verify the packaged tree -------------------------------------------
echo "build: verify_dist.py"
"$PYTHON" -I "$TOOLS/verify_dist.py" --dist "$DIST"

echo "build: dist/"
ls -1 "$DIST"
echo "build: dist/scripts/"
ls -1 "$DIST/scripts"
echo "build: dist/driver/"
ls -1 "$DIST/driver"
