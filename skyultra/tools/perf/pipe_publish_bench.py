#!/usr/bin/env python3
"""R11 perf harness — control-pipe latency and the publish() blocking cost.

Starts SkyUltra.exe --mock-ready under the test registry key (see proc_bench),
then measures through the control pipe:
  * steady-state `status` round trip
  * a command that triggers a Rattle `publish()` (`mirror enabled=false|true`),
    followed immediately by `status`: the follow-up `status` waits behind the
    publish on the Rattle event loop, so its round trip minus the steady-state
    round trip is the publish blocking time.
Also prints startup `status` ok time.

Usage: python -I tools/perf/pipe_publish_bench.py
"""
import json
import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proc_bench as pb  # noqa: E402


def main():
    probe = os.path.join(tempfile.gettempdir(), "sky_perf_menu_probe.txt")
    with open(probe, "w") as f:
        f.write("3")
    p, t_launch, off = pb.launch(probe)
    status_ms, reg_ms, obj = pb.wait_pipe(p, t_launch)
    print("startup: launch -> status ok = %.2f ms (pipe registered at %.2f ms)" % (status_ms, reg_ms))
    time.sleep(0.8)
    pipe = pb.read_pipe_path()
    lat = []

    def call(line):
        t0 = time.perf_counter()
        r = pb.exchange(pipe, line)
        d = (time.perf_counter() - t0) * 1000.0
        lat.append(d)
        return d, r

    for _ in range(5):
        call('{"cmd":"status"}')
    print("steady status round trip ms: min=%.2f p50=%.2f max=%.2f" % (min(lat), sorted(lat)[len(lat) // 2], max(lat)))
    pairs = []
    for i in range(6):
        d1, r1 = call('{"cmd":"mirror","enabled":%s}' % ("false" if i % 2 == 0 else "true"))
        d2, r2 = call('{"cmd":"status"}')
        pairs.append((d1, d2, json.loads(r1).get("ok"), json.loads(r2).get("ok")))
    for d1, d2, o1, o2 in pairs:
        print("mirror cmd %.2f ms ok=%s | next status %.2f ms ok=%s  => publish blocking ~ %.2f ms" % (
            d1, o1, d2, o2, d2 - 0.7))
    rc, ms = pb.quit_gracefully(p)
    print("exit rc=%s in %.1f ms" % (rc, ms if ms is not None else -1))


if __name__ == "__main__":
    main()
