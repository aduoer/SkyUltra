#!/usr/bin/env bash
# Build + run the R11 in-process relay hot-path benchmark (skyultra/tools/perf).
# Nothing here touches the driver, the desktop input state or a window; the
# exe is launched with --mock-ready and uses the in-memory sink for the relay
# engine numbers, plus mock-backend vhid::send_pointing in the micro section.
#
# Usage: tools/perf/run_hotpath.sh [latency|throughput|micro|gate]... > out.txt
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"   # skyultra/
RUSTC="${RUSTC:-$HOME/.cargo/bin/rustc.exe}"
OUT="${PERF_OUT:-$ROOT/tools/perf/out}"
mkdir -p "$OUT"
SRC="$ROOT/tools/perf/hotpath_bench.rs"
EXE="$OUT/hotpath_bench.exe"
needs=0
if [ ! -f "$EXE" ]; then needs=1; fi
if [ -n "$(find "$SRC" "$ROOT/src/winbridge" -maxdepth 1 -name '*.rs' -newer "$EXE" -print -quit)" ]; then needs=1; fi
if [ "$needs" = 1 ]; then
  echo "perf: rustc hotpath_bench.exe"
  "$RUSTC" --edition 2021 -O "$SRC" -o "$EXE" 2> "$OUT/hotpath_bench_build.log" || { cat "$OUT/hotpath_bench_build.log"; exit 1; }
fi
"$EXE" --mock-ready "$@"
