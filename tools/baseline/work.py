"""Extra CPU work checks and optional two-display timing. No machine-specific time gates."""
import argparse
from collections import defaultdict
import json
import os
from pathlib import Path
import subprocess

from consumer import ROOT, HERE, cargo, project, target_dir
from replay import WORK, percentiles, source_revision


def extra(target):
    with project(target, "work-check", {"work-check": "main.rs"},
                 ["default", "devtools", "runtime-css", "system-fonts"]) as work:
        trace = (HERE / "traces.rs").read_text(encoding="utf-8")
        # Reuse the existing allocator, timings, font and scroll helpers verbatim.
        source = trace[:trace.index("fn contains_parts")] + trace[trace.index("fn scroll("):trace.index("fn table()")]
        source = source.replace('#[path = "examples/gantt/planner.rs"]\nmod planner;', '')
        source = source.replace("    cell::RefCell,\n", "")
        source += (HERE / "profile.rs").read_text(encoding="utf-8").replace("fn extra_profile()", "fn main()")
        (work / "main.rs").write_text(source, encoding="utf-8")
        cargo(work, "build", "--release", "--offline")
    return target / "release" / ("work-check.exe" if os.name == "nt" else "work-check")


def cpu_run(binary):
    rows = defaultdict(list)
    for row in subprocess.check_output([binary], text=True, timeout=90).splitlines():
        kind, name, *values = row.split("\t")
        assert kind == "sample" and len(values) == len(WORK) + 1
        rows[name].append(list(map(int, values)))
    return {key: dict(**percentiles([v[0] for v in data]), work={
        k: (max if k == "peak_extra_bytes" else sum)(values)
        for k, values in zip(WORK, list(zip(*data))[1:], strict=True)}) for key, data in rows.items()}


def window_run(binary):
    result = {"frames": [], "first": {}}
    for row in subprocess.check_output([binary, "dx12", "--trace"], text=True, timeout=30).splitlines():
        name, *v = row.split()
        if name == "frame":
            result["frames"].append(list(map(int, v)))
        elif name == "first":
            result[name][v[0]] = int(v[1])
        elif name in ("setup", "rebuild", "recovered", "idle", "move", "single"):
            result[name] = list(map(float, v))
        else:
            raise ValueError(row)
    frames = result["frames"]
    assert len(frames) == 60 and len(result["first"]) == 2 and result["idle"][0] >= 350_000_000
    assert "recovered" in result and ("move" in result or "single" in result)
    for i, f in enumerate(frames):
        assert f[0] == i and f[1:6] == sorted(f[1:6]) and f[9] == 104 and f[10] > f[11] > 0
    hz = result["setup"][5]
    for i, phase in enumerate(["steady", "burst", "reverse"]):
        group = frames[20*i:20*(i+1)]
        intervals = [b[4] - a[4] for a,b in zip(group, group[1:])]
        result[phase] = {"dispatch": percentiles([f[2]-f[1] for f in group]),
                         "prepare": percentiles([f[3]-f[2] for f in group]),
                         "draw": percentiles([f[4]-f[3] for f in group]),
                         "to_submit": percentiles([f[4]-f[1] for f in group]),
                         "interval": percentiles(intervals),
                         "missed": sum(max(0, round(t*hz/1e12)-1) for t in intervals) if hz else None}
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--desktop", action="store_true", help="use two real DX12 surfaces")
    args = parser.parse_args()
    target = target_dir()
    binary = extra(target)
    data = dict(revision=source_revision(), cpu=[cpu_run(binary) for _ in range(5)])
    if args.desktop:
        subprocess.run(["cargo", "build", "--locked", "--release", "-p", "silvan-winit",
                        "--features", "devtools", "--example", "desktop_probe"], cwd=ROOT, check=True)
        data["desktop"] = [window_run(target / "release/examples/desktop_probe.exe") for _ in range(5)]
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print("Saved", args.output)
