"""Run or audit B4. See cad-v0.6.0.md for the input sequences and limits."""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys

from cad import ROOT
from collect import metadata
from consumer import project, cargo, target_dir
from freeze import HERE, sha, check_fixture
from validate import REFERENCE, require, percentiles, exceeds


SOURCES = ("geometry.rs", "oracle.rs", "precision.rs")
SIZES = {"10000": [100, 100], "100000": [1000, 100], "overlap": 10000, "logical": [128, 96]}
LIMITS = {f"pick.{size}.{t}.{case}": (1.5 if size == 100000 else 0.5 if t else 0.05)
          for size in (10000, 100000) for t in (0, 3, 6) for case in ("center", "edge", "miss")}
LIMITS.update(crossing=4, enclosed=4)
LIMITS.update({f"overlap.{case}": None for case in ("first", "all", "miss")})


def build():
    check_fixture()
    name = "cad-geometry"
    target = target_dir()
    with project(target, name, {name: SOURCES[0]}, ["default", "devtools", "headless"]) as work:
        for filename in SOURCES:
            shutil.copyfile(HERE / filename, work / filename)
        cargo(work, "build", "--offline", "--release")
    return target / "release" / (name + (".exe" if os.name == "nt" else ""))


def launch(binary, backend):
    run = {"series": {}, "check": {}, "build": {}}
    data = subprocess.check_output([binary], env={**os.environ, "WGPU_BACKEND": backend},
                                   timeout=240, text=True, encoding="utf-8")
    for line in data.splitlines():
        tag, key, payload = line.split("\t")
        if tag == "adapter":
            require("adapter" not in run, "duplicate adapter")
            run["adapter"] = [key.lower(), payload.strip()]
        else:
            require(tag in ("series", "build", "check") and key not in run[tag], "unexpected record")
            run[tag][key] = json.loads(payload)
    return run


def positive(values, count):
    return len(values) == count and all(type(v) is int and v > 0 for v in values)


def evaluate(report):
    runs, timed = report["runs"], report["reference"]
    require(type(timed) is bool and len(runs) == 5, "missing B4 runs")
    require(report["sizes"] == SIZES and report["warmup"] == 32 and report["seed"] == 0x0600
            and report["scale"] == [1, 1.5, 2] and report["profile"] == "release"
            and report["features"] == ["default", "devtools", "headless"], "wrong workload")
    require(report["fixture_sha256"] == check_fixture()["fixtures"], "fixture drift")
    adapter = runs[0]["adapter"]
    require(adapter[0] == report["backend"] and adapter[1], "wrong backend")
    if timed:
        machine = report["machine"]
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and adapter[0] == REFERENCE["backend"] and adapter[1].startswith(REFERENCE["adapter"] + " "),
                "wrong reference machine")
    for run in runs:
        require(run["adapter"] == adapter and run["series"].keys() == LIMITS.keys(), "missing series or adapter")
        require(all(positive(samples, 256) for samples in run["series"].values()), "invalid timing samples")
        require(run["build"].keys() == {"10000", "100000"}
                and all(positive(item, 2) for item in run["build"].values()), "missing build or memory")
        checks = run["check"]
        require(checks["pans.10000"] == checks["pans.100000"] == 1000 and checks["recovery"] == 2,
                "pan or device replay incomplete")
        for case, length in [("point", 5), ("area", 3)]:
            hits = checks[case]
            require(positive(hits, length) and hits[0] == 10000 and hits == runs[0]["check"][case],
                    "oracle coverage or result drift")
        cases, picks, error, drift, pixels = checks["precision"]
        require((cases, picks) == (63, 144) and
                all(type(x) in (int, float) and math.isfinite(x) and 0 <= x <= limit
                    for x, limit in [(error, 0.01), (drift, 0.25), (pixels, 1)]), "precision or pixel mismatch")
    summary, failures = {}, []
    for name, limit in LIMITS.items():
        stats = [percentiles(run["series"][name]) for run in runs]
        p95 = [s["p95"] for s in stats]
        if timed and limit is not None and exceeds(p95, limit):
            failures.append(f"{name} p95 exceeds {limit} ms")
        summary[name] = dict(median_ms={k: median(s[k] for s in stats) for k in stats[0]},
                             p95_range_ms=[min(p95), max(p95)], limit_ms=limit, runs_ms=stats)
    index = {}
    for size in ("10000", "100000"):
        build, memory = zip(*(r["build"][size] for r in runs))
        index[size] = dict(median_ms=median(build)/1e6, max_ms=max(build)/1e6, peak_bytes=max(memory))
    return dict(correctness="passed", reference=timed, failures=failures, series=summary, index=index,
                precision_max=[max(col) for col in zip(*(r["check"]["precision"][2:] for r in runs))])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"))
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "target/geometry.json")
    args = parser.parse_args()
    if args.validate:
        report = json.loads(args.validate.read_text(encoding="utf-8"))
        require(not args.reference or report["reference"], "portable run")
        summary = evaluate(report)
        require(summary == report["summary"], "summary mismatch")
    else:
        if not args.backend or args.reference and args.backend != "dx12":
            parser.error("select a backend, dx12 for the reference machine")
        binary = build()
        report = metadata(["B4"], args.backend, False, args.reference)
        report.update(seed=0x0600, warmup=32, sizes=SIZES, scale=[1, 1.5, 2],
                      cache="five fresh processes, cold index, 32 warmups, OS and driver caches retained",
                      inputs={**{f: sha(HERE / f) for f in SOURCES}, "geometry.py": sha(Path(__file__))},
                      columns={"series": "nanoseconds", "build": ["ns", "bytes"],
                               "point": ["cases", "rings", "strokes", "rectangles", "handles"],
                               "area": ["cases", "crossing", "enclosed"],
                               "precision": ["cases", "keys", "logical_error", "physical_drift", "pixel_offset"]})
        for i in range(5):
            print(f"B4 process {i+1}/5", flush=True)
            report["runs"].append(launch(binary, args.backend))
        report["summary"] = summary = evaluate(report)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    for name, values in summary["series"].items():
        print(name, values["median_ms"]["p95"], "ms p95")
    print(summary["index"], summary["precision_max"], summary["failures"])
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
