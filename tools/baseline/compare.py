"""Interleave the original 0.4.1 trace with the pre-optimization and candidate builds."""
import argparse
from datetime import datetime, timezone
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import zipfile

from consumer import HERE, ROOT, cargo, migrate_gantt, project, target_dir
from replay import SAMPLES, VIEWPORTS, cpu, cpu_trace, desktop_trace, fingerprint, source_revision

BASES = {"original": "06fd0f3", "before": "9de28b4", "candidate": None}


def build(target, revision, name):
    filename = "silvan-traces.exe" if os.name == "nt" else "silvan-traces"
    with tempfile.TemporaryDirectory(dir=target) as sources, project(target, "baseline-traces", {"silvan-traces": "traces.rs"},
                 ["default", "devtools"]) as work:
        if revision:
            # Extract library sources only. Keep one shared compiler/dependency cache.
            blob = subprocess.check_output(["git", "archive", "--format=zip", revision,
                                            "Cargo.toml", "Cargo.lock", "crates", "assets"], cwd=ROOT)
            kit = Path(sources)
            with zipfile.ZipFile(io.BytesIO(blob)) as archive:
                archive.extractall(kit)
            manifest = work / "Cargo.toml"
            manifest.write_text(manifest.read_text(encoding="utf-8").replace(
                (ROOT / "crates/silvan").as_posix(), (kit / "crates/silvan").as_posix()), encoding="utf-8")
            shutil.copyfile(kit / "Cargo.lock", work / "Cargo.lock")
        if name != "original":
            migrate_gantt(work)
        shutil.copyfile(HERE / "traces.rs", work / "traces.rs")
        cargo(work, "build", "--release", "--offline")
        exe = target / f"{name}-{filename}"
        shutil.copyfile(target / "release" / filename, exe)
        exe.chmod(0o755)
        return exe


def run(args):
    target = target_dir()
    if args.repeat:
        previous = json.loads(args.repeat.read_text(encoding="utf-8"))
        filename = "silvan-traces.exe" if os.name == "nt" else "silvan-traces"
        binaries = {name: target / f"{name}-{filename}" for name in BASES}
    else:
        binaries = {name: build(target, rev, name) for name, rev in BASES.items()}
    revisions = {name: subprocess.check_output(["git", "rev-parse", rev], text=True).strip()
                 if rev else source_revision() for name, rev in BASES.items()}
    reports = {name: dict(revision=revisions[name], cpu_runs=[], presentation_runs=[],
                          executable_sha256=hashlib.sha256(exe.read_bytes()).hexdigest())
               for name, exe in binaries.items()}
    if args.repeat:
        for name, report in reports.items():
            if previous["harness_sha256"] != fingerprint() or any(
                previous["builds"][name][key] != report[key] for key in ("revision", "executable_sha256")
            ):
                raise ValueError("trace sources or binaries changed")
    orders = []
    for i in range(args.runs):
        # Balanced rotations and reversal keep each position in the launch order represented.
        order = list(binaries)
        order = order[i % 3:] + order[:i % 3]
        orders.append(order[::-1] if i % 2 else order)
    for order in orders:
        for name in order:
            reports[name]["cpu_runs"].append(cpu_trace(binaries[name]))
    if args.desktop:
        for order in orders[:6]:
            for name in order:
                reports[name]["presentation_runs"].append(desktop_trace(binaries[name]))
    for name, report in reports.items():
        summary = {}
        for phase, count in SAMPLES.items():
            values = [run["timing"][phase]["p95_ns"] for run in report["cpu_runs"]]
            summary[phase] = dict(samples_per_run=count, median_ns=statistics.median(values),
                                  min_ns=min(values), max_ns=max(values))
        report["warm_run_p95"] = summary
        print(name, {p: v["median_ns"] / 1000 for p, v in summary.items()})
    args.output.parent.mkdir(parents=True, exist_ok=True)
    result = dict(utc=datetime.now(timezone.utc).isoformat(), builds=reports,
                  features="release, default + devtools", harness_sha256=fingerprint(),
                  orders=orders, computer=cpu(), os=platform.platform(),
                  rustc=subprocess.check_output(["rustc", "--version"], text=True).strip(),
                  logical_viewports=VIEWPORTS, cpu_scale=1,
                  cache="fresh process per run, prime excluded, OS and driver caches left in place")
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--runs", type=int, default=12)
    parser.add_argument("--desktop", action="store_true")
    parser.add_argument("--repeat", type=Path, help="repeat a saved run with the same binaries")
    args = parser.parse_args()
    if args.runs < 6:
        parser.error("use at least six interleaved runs")
    run(args)
