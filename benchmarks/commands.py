"""Run the CPU command portion of B6 or validate a saved five-process report."""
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

LIMITS = {"dispatch": 1, "filter": 8, "submenu": 8}
TRACE = {
    "registry": "IDs 0..999 in order. 0 disabled. Multiples of 100 have Greek labels.",
    "dispatch": "Primary+G (999), then repeat, Primary+K, Escape outside timer",
    "filter": "Alternate Greek lowercase delta and Backspace. ArrowDown selects 100 or 1.",
    "submenu": "ArrowRight, then verify 1, wrap to 7, ArrowLeft to parent outside timer",
}


def build():
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan",
         "--example", "commands", "--features", "devtools,headless", "--message-format=json"],
        cwd=ROOT, text=True, encoding="utf-8")
    for line in output.splitlines():
        msg = json.loads(line)
        if msg.get("executable") and msg["target"]["name"] == "commands":
            return msg["executable"]
    raise ValueError("missing commands executable")


def launch(binary):
    output = subprocess.check_output([binary, "--bench"], cwd=ROOT, timeout=120,
                                     text=True, encoding="utf-8")
    run = {}
    for line in output.splitlines():
        kind, name, data = line.split("\t")
        if kind == "verified":
            require("checks" not in run, "duplicate checks")
            run["checks"] = [int(name), int(data)]
        else:
            require(kind == "series" and name in LIMITS and name not in run, "unexpected series")
            run[name] = json.loads(data)
    return run


def evaluate(report):
    timed, runs = report["reference"], report["runs"]
    require(type(timed) is bool and len(runs) == 5, "expected five B6 command runs")
    require(report["warmup"] == 32 and report["samples"] == 256 and report["trace"] == TRACE
            and report["seed"] == 0x0600 and report["profile"] == "release"
            and report["features"] == ["default", "devtools", "headless"]
            and report["scale"] == 1 and report["sizes"] == {"commands": [840, 650]}
            and report["fixture_sha256"] == check_fixture()["fixtures"], "wrong workload")
    if timed:
        machine = report["machine"]
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and report["backend"] == REFERENCE["backend"] and report["display"],
                "wrong reference machine")
    for run in runs:
        require(run.get("checks") == [1000, 288], "registry or action count changed")
        for name in LIMITS:
            require(len(run.get(name, [])) == 256 and
                    all(type(v) is int and v > 0 for v in run[name]), "invalid " + name)
    cases, failures = {}, []
    for name, limit in LIMITS.items():
        stats = [percentiles(run[name]) for run in runs]
        p95 = [s["p95"] for s in stats]
        cases[name] = dict(limit_ms=limit, runs_ms=stats, passes=sum(v <= limit for v in p95),
                           median_ms={k: median(s[k] for s in stats) for k in stats[0]},
                           ranges_ms={k: [min(s[k] for s in stats), max(s[k] for s in stats)]
                                      for k in stats[0]})
        if timed and exceeds(p95, limit):
            failures.append(f"{name} p95 exceeds {limit} ms")
    return dict(correctness="passed", cases=cases, failures=failures)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--validate", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "target/commands.json")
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
        report = metadata(["B6.commands"], "dx12" if args.reference else None, False, args.reference)
        report.update(seed=0x0600, warmup=32, samples=256, sizes={"commands": [840, 650]},
                      display=args.display or "CPU only", trace=TRACE,
                      cache="fresh process for each run, retained OS caches, warm view per case",
                      inputs={f: sha(ROOT / f) for f in ("examples/commands/main.rs",
                              "examples/commands/bench.rs", "benchmarks/commands.py")},
                      columns={"checks": ["registered", "handler_calls_including_warmup"],
                               "timings": "CPU ns, input through refresh plus scene for filter and submenu",
                               "gpu": "no renderer, native window, readback or presentation"})
        args.output.parent.mkdir(parents=True, exist_ok=True)
        for i in range(5):
            print(f"B6 commands process {i+1}/5", flush=True)
            report["runs"].append(launch(binary))
            args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
        report["summary"] = summary = evaluate(report)
        args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return int(bool(summary["failures"]))


if __name__ == "__main__":
    sys.exit(main())
