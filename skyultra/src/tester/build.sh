#!/usr/bin/env bash
# Build / test SkyUltraTester.exe (standalone Rust Win32 tester window).
#
#   ./build.sh          build ../../dist/SkyUltraTester.exe and patch it to the
#                       GUI subsystem (console exe first, then patch_gui.py)
#   ./build.sh test     compile and run the unit tests (rustc --test)
#   ./build.sh check    type-check only (rustc --emit=metadata)
#
# Requires only rustc (no Cargo, no third-party crates) and python for the
# GUI-subsystem patch step.
set -euo pipefail

RUSTC="${RUSTC:-$HOME/.cargo/bin/rustc.exe}"
PYTHON="${PYTHON:-python}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$HERE"

MODE="${1:-build}"
mkdir -p tmp

case "$MODE" in
  test)
    "$RUSTC" --edition 2021 --test main.rs -o tmp/tester_tests.exe
    ./tmp/tester_tests.exe
    ;;
  check)
    "$RUSTC" --edition 2021 --emit=metadata main.rs -o tmp/tester.rmeta
    ;;
  build)
    OUT="$HERE/../../dist/SkyUltraTester.exe"
    mkdir -p "$(dirname "$OUT")"
    "$RUSTC" --edition 2021 -O --crate-name SkyUltraTester main.rs -o "$OUT"
    "$PYTHON" -I "$HERE/../../tools/patch_gui.py" "$OUT"
    ;;
  *)
    echo "usage: $0 [build|test|check]" >&2
    exit 2
    ;;
esac
