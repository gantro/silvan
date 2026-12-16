"""Benchmark the virtual explorer against the B2 and B3 reference limits."""
import argparse
import json
import shutil
import subprocess
import sys
import os
from pathlib import Path
from statistics import median

from cad import ROOT
from collect import metadata
from consumer import project, target_dir, cargo
from freeze import HERE, sha, check_fixture
from validate import percentiles, require, exceeds, REFERENCE


def build():
    check_fixture()
    name = "cad-assembly"
    target = target_dir()
    with project(target, name, {name: "probe.rs"}, ["default", "headless", "devtools"]) as work:
        for f in ("contracts.rs", "assembly.rs"):
            shutil.copyfile(HERE / f, work / f)
        src = (HERE / "probe.rs").read_text(encoding="utf-8")
        src = src.replace("mod contracts;", "mod contracts;\nmod assembly;")
        src = src.replace('Some("tree") => {', 'Some("assembly") => assembly::run(),\n        Some("tree") => {')
        (work / "probe.rs").write_text(src, encoding="utf-8")
        cargo(work, "build", "--offline", "--release")
    return target / "release" / (name + (".exe" if os.name == "nt" else ""))


SIZES = (10000, 100000)
LIMITS = {
    "select": (8, 10), "expand": (16, 20), "collapse": (16, 20),
    "scroll": (4, 5), "fraction": (4, 5), "jump": (4, 5),
    "reveal": (12, 20), "single": (50, 100), "tenth": (50, 100), "none": (50, 100),
}
ACCESS = {"select", "expand", "collapse", "scroll", "fraction", "jump"}


def limits():
    result = {}
    for size, p95 in [(0, 2), (1000, 2), (10000, 4), (100000, 5)]:
        for suffix in ("", "_access"):
            result[f"pan{suffix}.{size}"] = {"p95": p95, "p99": 2 * p95}
    for i, size in enumerate(SIZES):
        for name, pair in LIMITS.items():
            result[f"{name}.{size}"] = {"p95": pair[i]}
            if name in ACCESS:
                result[f"{name}_access.{size}"] = {"p95": pair[i]}
        for name in ("search_ui", "filter_frame"):
            result[f"{name}.{size}"] = {"max": 8}
    return result


def launch(binary, mode, backend):
    run = {"series": {}, "peak": {}, "cold": {}}
    output = subprocess.check_output([binary, "assembly", mode], text=True, encoding="utf-8",
                                     env={**os.environ, "WGPU_BACKEND": backend}, timeout=300)
    for line in output.splitlines():
        kind, key, data = line.split("\t")
        if kind == "adapter":
            require("adapter" not in run, "duplicate adapter")
            run["adapter"] = [key.lower(), data.strip()]
        else:
            require(kind in run and key not in run[kind], "unknown or duplicate record")
            run[kind][key] = json.loads(data)
    if mode == "cold":
        return run["cold"]["100000"]
    return run


def positive(values, length):
    require(len(values) == length and all(type(v) is int and v > 0 for v in values),
            "invalid sample count, timing or work count")


def evaluate(report):
    runs = report["runs"]
    cold = report["cold_100k"]
    reference = report["reference"]
    require(len(runs) == 5 and len(cold) == 10 and type(reference) is bool, "missing trials")
    require(report["fixture_sha256"] == check_fixture()["fixtures"], "fixture mismatch")
    require(report["warmup"] == 32 and report["scale"] == 1 and report["profile"] == "release"
            and report["sizes"] == {"tree": [400, 720], "panes": [1200, 720]}
            and report["features"] == ["default", "devtools", "headless"], "wrong configuration")
    machine = report["machine"]
    adapter = runs[0]["adapter"]
    require(adapter[0] == report["backend"] and adapter[1], "wrong backend")
    if reference:
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and adapter[0] == REFERENCE["backend"] and adapter[1].startswith(REFERENCE["adapter"] + " "),
                "wrong reference machine")
    cases = limits()
    for run in runs:
        require(run["adapter"] == adapter and run["series"].keys() == cases.keys(), "missing case or adapter")
        require(run["peak"].keys() == {"10000", "10000_access", "100000", "100000_access"},
                "incomplete structural evidence")
        for peak in run["peak"].values():
            positive(peak, 2)
            require(37 <= peak[0] <= 38 and peak[0]+4 <= peak[1] <= 512, "row or node peak")
        require(run["cold"].keys() == {"10000", "100000"}, "missing model costs")
        for values in run["cold"].values():
            positive(values, 4)
    for values in cold:
        positive(values, 4)
    summary, failures = {}, []
    for key, ceilings in cases.items():
        stats = []
        for run in runs:
            data = run["series"][key]
            positive(data, 768 if "max" in ceilings else 256)
            stats.append({**percentiles(data), "max": max(data)/1e6})
        p95 = [s["p95"] for s in stats]
        summary[key] = dict(median_ms={k: median(s[k] for s in stats) for k in stats[0]},
                            p95_range_ms=[min(p95), max(p95)], limits_ms=ceilings, runs_ms=stats)
        for measure, ceiling in ceilings.items():
            values = [s[measure] for s in stats]
            if reference and (max(values) > ceiling if measure == "max" else exceeds(values, ceiling)):
                failures.append(f"{key} {measure} exceeds {ceiling} ms")
    first = [v[1]/1e6 for v in cold]
    if reference and median(first) > 250:
        failures.append("100k cold mount exceeds 250 ms")
    return dict(correctness="passed", reference=reference, series=summary, failures=failures,
                cold_mount_median_ms=median(first), cold_mount_max_ms=max(first))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("dx12", "vulkan", "gl", "metal"))
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT/"target/assembly.json")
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
        report = metadata(["B2", "B3"], args.backend, False, args.reference)
        report["sizes"].pop("producer")
        report.update(warmup=32, cache="fresh processes, 32 warmups, OS and driver caches retained",
                      inputs={"assembly.rs": sha(HERE/"assembly.rs"), "assembly.py": sha(Path(__file__))},
                      columns={"series": "nanoseconds", "peak": ["rows", "nodes"],
                               "cold": ["model_ns", "mount_ns", "model_bytes", "search_bytes"]})
        report["cold_100k"] = [launch(binary, "cold", args.backend) for _ in range(10)]
        for i in range(5):
            print(f"B2/B3 process {i+1}/5", flush=True)
            report["runs"].append(launch(binary, "full", args.backend))
        report["summary"] = summary = evaluate(report)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    for key, case in summary["series"].items():
        print(key, case["median_ms"]["p95"], "ms p95")
    print("Cold mount", summary["cold_mount_median_ms"], "ms median", summary["failures"])
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
