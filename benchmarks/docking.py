"""Run the B6 workspace, offscreen and native detach checks or audit a retained five-process report."""
import argparse
import json
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

from cad import ROOT
from collect import metadata
from freeze import sha, check_fixture
from validate import REFERENCE, exceeds, percentiles, require

LIMITS = {"split_ns": 8, "release_ns": 8, "restore_ns": 50, "native_ns": None}
SIZES = {"workspace": [1080, 640], "offscreen": [320, 230], "native_request": [320, 245]}
SOURCES = ("examples/workspace/main.rs", "examples/workspace/bench.rs",
           "examples/workspace/native.rs", "benchmarks/docking.py")


def build():
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan",
         "--example", "workspace", "--features", "devtools,headless", "--message-format=json"],
        cwd=ROOT, text=True, encoding="utf-8")
    for line in output.splitlines():
        msg = json.loads(line)
        if msg.get("executable") and msg["target"]["name"] == "workspace":
            return msg["executable"]
    raise ValueError("missing workspace executable")


def launch(binary, backend, mode):
    output = subprocess.check_output([binary, mode], cwd=ROOT,
                                     env={**os.environ, "WGPU_BACKEND": backend},
                                     timeout=240, text=True, encoding="utf-8")
    run = {}
    for line in output.splitlines():
        key, _, payload = line.partition("\t")
        require(key not in run, "duplicate measurement")
        if key == "adapter":
            device, name = payload.split("\t")
            run[key] = [device.lower(), name.strip()]
        else:
            run[key] = json.loads(payload)
    return run


def evaluate(report):
    runs, timed = report["runs"], report["reference"]
    require(type(timed) is bool and len(runs) == 5, "expected five B6 workspace runs")
    require(report["sizes"] == SIZES and report["warmup"] == 32 and report["cycles"] == 100
            and report["samples"] == 256 and report["scale"] == 1 and report["scales"] == [1, 2]
            and report["seed"] == 0x0600 and report["profile"] == "release"
            and report["features"] == ["default", "devtools", "headless"]
            and report["fixture_sha256"] == check_fixture()["fixtures"], "wrong workload")
    adapter = runs[0]["adapter"]
    require(adapter[0] == report["backend"] and adapter[1], "wrong backend")
    scale = runs[0]["native_scale"]
    require(type(scale) in (float, int) and math.isfinite(scale) and scale > 0, "invalid native scale")
    if timed:
        machine = report["machine"]
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and adapter[0] == REFERENCE["backend"] and adapter[1].startswith(REFERENCE["adapter"] + " ")
                and report["display"], "wrong reference machine")
    expected = [[x, x + 5] for x in (630 + (i * 71 + 0x0600) % 238 for i in range(32, 288))]
    sizes = [[11, 320, 230], [11, 640, 460], [12, 320, 230], [12, 640, 460]] * 25
    for run in runs:
        require(run["adapter"] == adapter and run["native_scale"] == scale, "device or scale changed")
        require(run.get("checks") == [12, 8, 288, 288] and run.get("trace") == expected,
                "wrong splitter or restore workload")
        require(run.get("scale_cycles") == sizes, "incorrect two-scale replay")
        require(run.get("native_checks") == [100, 1, 0], "missing rollback, cycle or orphan")
        for key in LIMITS:
            require(len(run.get(key, [])) == (100 if key == "native_ns" else 256) and
                    all(type(v) is int and v > 0 for v in run[key]), "invalid " + key)
    cases, failures = {}, []
    for key, limit in LIMITS.items():
        stats = [percentiles(run[key]) for run in runs]
        p95 = [s["p95"] for s in stats]
        cases[key] = dict(limit_ms=limit, runs_ms=stats,
                          passes=None if limit is None else sum(v <= limit for v in p95),
                          median_ms={k: median(s[k] for s in stats) for k in stats[0]},
                          ranges_ms={k: [min(s[k] for s in stats), max(s[k] for s in stats)]
                                     for k in stats[0]})
        if timed and limit is not None and exceeds(p95, limit):
            failures.append(f"{key} p95 exceeds {limit} ms")
    return dict(correctness="passed", cases=cases, failures=failures)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"))
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "target/docking.json")
    parser.add_argument("--display", help="physical display resolution and refresh rate")
    args = parser.parse_args()
    if args.validate:
        report = json.loads(args.validate.read_text(encoding="utf-8"))
        require(not args.reference or report["reference"], "portable run")
        summary = evaluate(report)
        require(summary == report["summary"], "summary mismatch")
    else:
        if not args.backend or not args.display or args.reference and args.backend != "dx12":
            parser.error("supply --display and --backend, dx12 for the reference machine")
        binary = build()
        report = metadata(["B6.docking"], args.backend, False, args.reference)
        report.update(seed=0x0600, warmup=32, samples=256, cycles=100, sizes=SIZES, scales=[1, 2],
                      display=args.display, inputs={f: sha(ROOT / f) for f in SOURCES},
                      cache="fresh process per mode per run, OS and driver caches retained, warm CPU cases",
                      columns={"trace": ["move_x", "release_x"],
                               "checks": ["panels", "drawing_tabs", "drags", "restores"],
                               "scale_cycles": ["panel", "width_px", "height_px"],
                               "native_checks": ["returns", "rollbacks", "orphans"],
                               "native_ns": "request to first destination presentation, separate process",
                               "other_ns": "CPU input or parse through layout and scene, no GPU"})
        args.output.parent.mkdir(parents=True, exist_ok=True)
        for i in range(5):
            print(f"B6 workspace run {i+1}/5", flush=True)
            run = launch(binary, args.backend, "--bench")
            native = launch(binary, args.backend, "--native")
            require(run.keys().isdisjoint(native), "overlapping series")
            report["runs"].append(run | native)
            args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
        report["summary"] = summary = evaluate(report)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
