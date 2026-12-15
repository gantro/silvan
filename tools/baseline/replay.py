"""Replay 0.4.1 client traces. Timing never decides whether a trace is correct."""
import argparse
from collections import defaultdict
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path
import platform
import shutil
from statistics import median
import subprocess
import sys
import time

from consumer import HERE, ROOT, cargo, migrate_gantt, project, target_dir

sys.path.insert(0, str(ROOT / "benchmarks"))
from run import cpu, source_revision

EXPECTED = {
    "parts.pick_sum": "323015", "table.restored": "Housing", "gantt.start": "2026-06-05",
    "gantt.finish": "2026-06-11", "gantt.selected": "16", "editor.bytes": "12000",
    "document.closed": "101",
}
WORK = ["allocations", "retained_delta_bytes", "peak_extra_bytes", "nodes_visited",
        "nodes_restyled", "paragraphs_shaped", "paragraphs_reflowed", "layout_passes"]
SAMPLES = {
    "parts.pan": 64, "parts.pick": 64, "table.scroll": 64, "gantt.drag": 60,
    "gantt.wheel": 56, "editor.insert": 32, "editor.delete": 32,
    "document.open": 100, "document.close": 100,
}
VIEWPORTS = {"parts": [800, 600], "table": [420, 320], "gantt": [940, 556],
             "editor": [420, 320], "windows": [420, 320]}


def launch(binary, *args):
    start = time.perf_counter_ns()
    log = subprocess.check_output([binary, *args], text=True, encoding="utf-8", timeout=120)
    elapsed = time.perf_counter_ns() - start
    states, samples = {}, []
    for line in log.splitlines():
        kind, name, *fields = line.split("\t")
        if kind == "state":
            states[name], = fields
        else:
            samples.append((kind, name, fields))
    expected = {"windows.closed": "2"} if args else EXPECTED
    if states != expected:
        raise ValueError(f"expected {expected}, got {states}")
    return samples, elapsed


def percentiles(values):
    ordered = sorted(values)
    return {"n": len(ordered), "p50_ns": median(ordered),
            "p95_ns": ordered[math.ceil(0.95 * len(ordered)) - 1]}


def cpu_trace(binary):
    records, elapsed = launch(binary)
    phases = defaultdict(list)
    for kind, name, fields in records:
        if kind != "sample" or len(fields) != len(WORK) + 1:
            raise ValueError((kind, name, fields))
        phases[name].append(tuple(map(int, fields)))
    for phase, count in SAMPLES.items():
        if len(phases[phase]) != count:
            raise ValueError(f"expected {count} samples of {phase}")
    timing, work = {}, {}
    for phase, rows in phases.items():
        ns, *columns = zip(*rows)
        timing[phase] = percentiles(ns)
        work[phase] = {key: (max(col) if key == "peak_extra_bytes" else sum(col))
                       for key, col in zip(WORK, columns, strict=True)}
    return {"whole_process_ns": elapsed, "timing": timing, "work": work}


def desktop_trace(binary):
    records, elapsed = launch(binary, "--desktop")
    surfaces, intervals = {}, defaultdict(list)
    for kind, name, fields in records:
        if kind == "interval":
            intervals[name].append(int(fields[0]))
        elif kind == "surface":
            ns, backend, adapter, driver, info, scale, width, height, frame = fields
            if frame != "1":
                raise ValueError("missing first presentation")
            surfaces[name] = dict(first_present_ns=int(ns), backend=backend, adapter=adapter,
                                  driver=driver, driver_info=info, scale=float(scale),
                                  physical_pixels=[int(width), int(height)])
        else:
            raise ValueError(kind)
    if set(surfaces) != {"0", "1"} or any(len(intervals[i]) != 24 for i in surfaces):
        raise ValueError("expected 25 successful presentations on each window")
    for index, surface in surfaces.items():
        surface["intervals_ns"] = intervals[index]
        surface["summary"] = percentiles(intervals[index])
    return {"whole_process_ns": elapsed, "surfaces": surfaces}


def fingerprint():
    digest = hashlib.sha256()
    for path in ("traces.rs", "consumer.py", "replay.py", "fixtures/SHA256SUMS"):
        digest.update((HERE / path).read_bytes().replace(b"\r\n", b"\n"))
    return digest.hexdigest()


def replay(runs, desktop, output):
    target = target_dir()
    with project(target, "baseline-traces", {"silvan-traces": "traces.rs"},
                 ["default", "devtools"]) as work:
        migrate_gantt(work)
        shutil.copyfile(HERE / "traces.rs", work / "traces.rs")
        cargo(work, "build", "--release")
        binary = target / "release" / ("silvan-traces.exe" if sys.platform == "win32" else "silvan-traces")
        started = datetime.now(timezone.utc).isoformat()
        traces = [cpu_trace(binary) for _ in range(runs)]
        windows = [desktop_trace(binary) for _ in range(runs)] if desktop else []
    print("Verified", EXPECTED)
    if windows:
        print(f"Verified {runs} pairs of preconfigured windows and retired addresses.")
    if not output:
        return
    summary = {}
    for phase in SAMPLES:
        values = [trace["timing"][phase]["p95_ns"] for trace in traces]
        summary[phase] = dict(samples_per_run=SAMPLES[phase], median_ns=median(values),
                              min_ns=min(values), max_ns=max(values))
    report = dict(utc=started, revision=source_revision(), harness_sha256=fingerprint(),
                  profile="release", features="default + devtools",
                  machine=dict(cpu=cpu(), os=platform.platform(), architecture=platform.machine(),
                               rustc=subprocess.check_output(["rustc", "--version"], text=True).strip()),
                  logical_viewports=VIEWPORTS, cpu_scale=1,
                  dataset="tools/baseline/README.md", cache="new process per run, prime phases excluded from warm p95s, OS and driver caches uncontrolled",
                  warm_run_p95=summary, cpu_runs=traces, presentation_runs=windows)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Saved {runs} independent runs to {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", action="store_true", help="also open two native windows per run")
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--output", type=Path, help="save phase metrics separately from assertions")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("at least one run is required")
    replay(**vars(args))
