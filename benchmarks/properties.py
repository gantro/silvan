"""Run or audit the B6 property editor and pending-worker B2 replays."""
import argparse
import json
from pathlib import Path
from statistics import median
import subprocess
import sys

from cad import ROOT
from collect import metadata
from freeze import check_fixture, sha
from validate import REFERENCE, exceeds, percentiles, require

LOCALES = ("point", "comma")
LIMITS = {f"{op}.{locale}": {"p95": limit}
          for locale in LOCALES for op, limit in (("edit", 4), ("apply", 16), ("reject", 16))}
PAN = {f"{kind}.{size}": {"p95": p95, "p99": p99}
       for size, p95, p99 in [(0, 2, 4), (1000, 2, 4), (10000, 4, 8), (100000, 5, 10)]
       for kind in ("pan", "pan_access")}
SIZES = {"workbench": [1080, 660], "pan": [1680, 720], "inspector_px": [480, 720],
         "canvas": [800, 720], "parts": [1000, 1099], "properties": 200, "page": 8}
SOURCES = ("examples/cad_workbench/main.rs", "examples/cad_workbench/bench.rs",
           "examples/cad_workbench/navigation.rs", "examples/cad_workbench/controller.rs",
           "examples/cad_workbench/input_replay.rs",
           "examples/cad_workbench/units.rs", "benchmarks/properties.py")


def build():
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan",
         "--example", "cad_workbench", "--features", "devtools,headless", "--message-format=json"],
        cwd=ROOT, text=True, encoding="utf-8")
    for line in output.splitlines():
        msg = json.loads(line)
        if msg.get("executable") and msg["target"]["name"] == "cad_workbench":
            return msg["executable"]
    raise ValueError("missing cad_workbench executable")


def launch(binary):
    output = subprocess.check_output([binary, "--bench"], cwd=ROOT, timeout=120,
                                     text=True, encoding="utf-8")
    run = {}
    for line in output.splitlines():
        key, payload = line.split("\t")
        require(key not in run, "duplicate measurement")
        run[key] = json.loads(payload)
    return run


def evaluate(report):
    timed, runs = report["reference"], report["runs"]
    require(type(timed) is bool and len(runs) == 5, "expected five B6 property runs")
    require(report["warmup"] == 32 and report["samples"] == 256 and report["delay_ms"] == 500
            and report["seed"] == 0x0600 and report["profile"] == "release"
            and report["features"] == ["default", "devtools", "headless"]
            and report["scale"] == 1 and report["sizes"] == SIZES
            and report["fixture_sha256"] == check_fixture()["fixtures"], "wrong workload")
    if timed:
        machine = report["machine"]
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and report["backend"] == REFERENCE["backend"] and report["display"],
                "wrong reference machine")
    trace = [[25 + (i * 17 + 0x0600) % 30, int(i % 2 == 0)] for i in range(32, 288)]
    cases, failures, completion = {}, [], []
    for run in runs:
        for locale in LOCALES:
            require(run.get("checks." + locale) == [200, 100, 576, 0]
                    and run.get("trace." + locale) == trace, "invalid mixed edit " + locale)
        for key in PAN:
            row = run.get("worker." + key, [])
            require(len(row) == 5 and all(type(v) is int for v in row)
                    and row[0] >= 500_000_000 and row[1] >= 288 and row[2:] == [0, 33, 2],
                    "invalid worker result " + key)
            completion.append(row[0] / 1e6)
    for key, limits in (LIMITS | PAN).items():
        for run in runs:
            require(len(run.get(key, [])) == 256 and
                    all(type(v) is int and v > 0 for v in run[key]), "invalid " + key)
        stats = [percentiles(run[key]) for run in runs]
        passes = {}
        for metric, limit in limits.items():
            samples = [s[metric] for s in stats]
            passes[metric] = sum(v <= limit for v in samples)
            if timed and exceeds(samples, limit):
                failures.append(f"{key} {metric} exceeds {limit} ms")
        cases[key] = dict(limits_ms=limits, passes=passes, runs_ms=stats,
                          median_ms={k: median(s[k] for s in stats) for k in stats[0]},
                          ranges_ms={k: [min(s[k] for s in stats), max(s[k] for s in stats)]
                                     for k in stats[0]})
    return dict(correctness="passed", cases=cases, failures=failures,
                worker_ms=dict(n=len(completion), median=median(completion),
                               minimum=min(completion), maximum=max(completion)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "target/properties.json")
    parser.add_argument("--display", help="reference display, scale, graphics adapter and driver")
    args = parser.parse_args()
    if args.validate:
        report = json.loads(args.validate.read_text(encoding="utf-8"))
        require(not args.reference or report["reference"], "portable run")
        summary = evaluate(report)
        require(summary == report["summary"], "summary mismatch")
    else:
        if args.reference and not args.display:
            parser.error("supply --display for reference runs")
        binary = build()
        report = metadata(["B6.properties"], "dx12" if args.reference else None, False, args.reference)
        report.update(seed=0x0600, warmup=32, samples=256, sizes=SIZES, delay_ms=500,
                      display=args.display or "CPU only", inputs={f: sha(ROOT / f) for f in SOURCES},
                      cache="fresh process per run, OS caches retained, 32 warmups per timed case",
                      columns={"timing": "CPU ns through scene without presentation or readback",
                               "checks": ["properties", "selected", "revision_a", "revision_b"],
                               "trace": ["integer_mm_before_adding_0.25", "invalid_draft"],
                               "worker": ["completion_ns", "pans", "projected_nodes", "mounted", "revision"],
                               "camera": "translate x by -[100 - abs((i % 200) - 100)] px, i starts at 1"})
        args.output.parent.mkdir(parents=True, exist_ok=True)
        for i in range(5):
            print(f"B6 properties process {i+1}/5", flush=True)
            report["runs"].append(launch(binary))
            args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
        report["summary"] = summary = evaluate(report)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
