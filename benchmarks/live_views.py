"""Run the B5 native viewport lifecycle or audit a retained five-process report."""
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

SIZES = [[320, 240], [640, 480], [960, 540], [1280, 720], [1920, 1080]]
EXAMPLE = ROOT / "examples/live_views"
SOURCES = ("main.rs", "plates.wgsl", "producer.rs", "replay.rs")
LIMIT_MS = 100


def build():
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan",
         "--example", "live_views", "--features", "devtools,headless", "--message-format=json"],
        cwd=ROOT, text=True, encoding="utf-8")
    for line in output.splitlines():
        msg = json.loads(line)
        if msg.get("executable") and msg["target"]["name"] == "live_views":
            return msg["executable"]
    raise ValueError("missing live_views executable")


def launch(binary, backend):
    output = subprocess.check_output([binary, "--bench"], cwd=ROOT,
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
    require(type(timed) is bool and len(runs) == 5, "expected five B5 runs")
    require(report["sizes"] == SIZES and report["warmup"] == 32 and report["cycles"] == 100
            and report["seed"] == 0x0600 and report["profile"] == "release"
            and report["features"] == ["default", "devtools", "headless"]
            and report["fixture_sha256"] == check_fixture()["fixtures"], "wrong workload")
    adapter = runs[0]["adapter"]
    require(adapter[0] == report["backend"] and adapter[1], "wrong backend")
    scale = report["scale"]
    require(type(scale) in (float, int) and math.isfinite(scale) and scale > 0, "invalid scale")
    if timed:
        machine = report["machine"]
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and adapter[0] == REFERENCE["backend"] and adapter[1].startswith(REFERENCE["adapter"] + " ")
                and report["display"], "wrong reference machine")
    expected = [[i, *SIZES[1+i % 4], 480] for i in range(132)]
    for run in runs:
        if report.get("docking"):
            require(run.get("docking") == [132, 0], "incorrect viewport docking or orphan")
        require(run["adapter"] == adapter and run["window"] == [round(640*scale), round(240*scale), scale],
                "window or adapter changed")
        require(type(run["idle_frames"]) is int and run["idle_frames"] == 0, "unrelated submission")
        require(run["checks"] == [132, 132, 5, 12, 12] and run["trace"] == expected,
                "incorrect lifecycle, size or revision")
        for key, count in [("ready_ns", 100), ("pipeline_ns", 12), ("composition_ns", 100)]:
            allow_missing_clock = key == "composition_ns" and not timed
            require(len(run[key]) == count and all(type(v) is int and v >= (0 if allow_missing_clock else 1)
                                                    for v in run[key]), "invalid " + key)
    stats = [percentiles(r["ready_ns"]) for r in runs]
    ranges = {key: [min(s[key] for s in stats), max(s[key] for s in stats)] for key in stats[0]}
    p95 = [s["p95"] for s in stats]
    return dict(correctness="passed", limit_ms=LIMIT_MS, runs_ms=stats, ranges_ms=ranges,
                median_ms={key: median(s[key] for s in stats) for key in stats[0]},
                pipeline_pair_median_ms=[median(r["pipeline_ns"])/1e6 for r in runs],
                passes=sum(v <= LIMIT_MS for v in p95),
                failures=["warm registration p95 exceeds 100 ms"] if timed and exceeds(p95, LIMIT_MS) else [])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"))
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "target/live_views.json")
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
        report = metadata(["B5"], args.backend, False, args.reference)
        report.update(seed=0x0600, warmup=32, cycles=100, sizes=SIZES, display=args.display, docking=True,
                      cache="fresh processes, precompiled pipelines, OS and driver caches retained",
                      inputs={**{f: sha(EXAMPLE / f) for f in SOURCES}, "live_views.py": sha(Path(__file__))},
                      columns={"window": ["physical_width", "physical_height", "scale"],
                               "checks": ["retired", "size_retries", "recoveries", "first_factories", "second_factories"],
                               "trace": ["cycle", "resized_width", "resized_height", "worker_revision"],
                               "ready_ns": "register through first native presentation, excluding warmups",
                               "pipeline_ns": "build color and pick pipelines on each device",
                               "composition_ns": "offscreen composition after resize, zero if timestamps unavailable"})
        args.output.parent.mkdir(parents=True, exist_ok=True)
        for i in range(5):
            print(f"B5 process {i+1}/5", flush=True)
            report["runs"].append(launch(binary, args.backend))
            report["scale"] = report["runs"][0]["window"][2]
            args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
        report["summary"] = summary = evaluate(report)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    print(summary)
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
