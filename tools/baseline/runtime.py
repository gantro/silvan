"""Replay the live editor in independent native processes alongside the frozen traces."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import platform
import subprocess
import sys

from consumer import ROOT, target_dir

sys.path.insert(0, str(ROOT / "benchmarks"))
from run import cpu, source_revision


def replay(output):
    subprocess.run(["cargo", "build", "--locked", "-p", "silvan", "--features",
                    "devtools,hot-reload", "--example", "editor_preview"], cwd=ROOT, check=True)
    binary = target_dir() / "debug/examples/editor_preview"
    if sys.platform == "win32":
        binary = binary.with_suffix(".exe")
    results = {}
    started = datetime.now(timezone.utc).isoformat()
    for order in ("editor-first", "preview-first", "child-first", "owner-first", "recovery-failure"):
        if order == "recovery-failure":
            flag, expected = "--runtime-smoke", ["recovery_failure=fatal final=0"]
        elif order in ("child-first", "owner-first"):
            flag = "--runtime-smoke"
            expected = ["cycles=100", "owner_first=" + str(order == "owner-first").lower(),
                        "idle_peer_frames=0", "failures=1 stale_saves=1", "survivor_reload=ok", "runtime final=0"]
        else:
            flag, expected = "--smoke", ["idle preview frames 0", "shared texture generations 2"]
        log = subprocess.check_output([binary, flag, order], cwd=ROOT, text=True,
                                      encoding="utf-8", timeout=180)
        print(log, end="", flush=True)
        if not all(token in log for token in expected):
            raise ValueError(f"incomplete {order} replay")
        results[order] = log.splitlines()
    if output:
        report = dict(utc=started, revision=source_revision(), profile="dev",
                      features="default + devtools + hot-reload", cpu=cpu(), os=platform.platform(),
                      cache="Fresh process per order, shared device within each group, OS and driver caches uncontrolled",
                      workload="tools/baseline/runtime.py", runs=results)
        output.parent.mkdir(exist_ok=True, parents=True)
        output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="save verified lifecycle observations")
    replay(parser.parse_args().output)
