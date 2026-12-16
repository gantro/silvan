"""Independent checks of the frozen assessment trace. Never infer a pass from missing data."""
import json
import math
from statistics import median

from collect import COLUMNS, EDIT, FRAME
from freeze import BASE, ROOT, check_fixture

REFERENCE = json.loads((ROOT / "benchmarks/budgets.json").read_text())


def require(condition, message):
    if not condition:
        raise ValueError(message)


def counts(values):
    # Counters and durations originate as unsigned integers. In particular,
    # booleans, NaN and infinities cannot stand in for a duration.
    require(all(type(x) is int and x >= 0 for x in values), f"invalid counters or durations {values}")


def expected(name, i):
    kind, size = name.split(".")
    if kind == "toggle":
        return 1 - i % 2, 103 + (int(size) // 100 if i % 2 == 0 else 0)
    if kind == "pan":
        key = i
    elif kind in ("select", "flush"):
        key = 1 + i % 2
    elif kind in ("circle", "square"):
        key = (7919 * i + 23) % 10000
    else:
        raise ValueError(f"unknown workload {name}")
    return key, key


def validate_group(group, data, budget, baseline, backend):
    series = budget["samples"][group]
    require(data["samples"].keys() == series.keys(), f"{group}: unexpected or missing case")
    for name, rows in data["samples"].items():
        require(len(rows) == series[name], f"{name}: wrong sample count")
        for i, row in enumerate(rows):
            require(len(row) == len(COLUMNS), f"{name}: missing columns")
            counts(row)
            require(tuple(row[:2]) == expected(name, i), f"{name}: wrong input or result at {i}")
            require(sum(row[2:5]) > 0, f"{name}: zero total duration")
            if name.startswith(("pan.", "select.", "toggle.")):
                require(row[3] and row[4], f"{name}: missing refresh or scene")
            elif name.startswith("flush."):
                require(row[3] and row[4] == 0, f"{name}: missing flush or unexpected paint")
            else:
                require(row[3:5] == [0, 0], f"{name}: unexpected phases")

    mounts = {k: n for k, n in budget["mount_nodes"].items() if k.startswith(group + ".")}
    require(data["mounts"].keys() == mounts.keys(), f"{group}: missing or extra mount")
    for name, mount in data["mounts"].items():
        counts([mount["visible"], mount["nodes"], mount["mount_scene_ns"]])
        require(mount["visible"] == 103 and mount["nodes"] > 0 and mount["mount_scene_ns"] > 0,
                f"{name}: invalid initial state")
        if baseline:
            require(mount["nodes"] == mounts[name], f"{name}: 0.5.0 node count changed")

    edits = budget["editor"] if group == "editor" else []
    require([row[:-1] for row in data["edits"]] == edits, "wrong typed edit, stale value or revision")
    for row in data["edits"]:
        counts(row[3:])
        require(row[-1] > 0, "missing editor duration")

    frames = budget["producer"] if group == "producer" else []
    require([row[:4] for row in data["frames"]] == frames, "wrong producer pixel or lifecycle")
    require(("adapter" in data) == bool(frames), "unexpected or missing adapter")
    if frames:
        info = data["adapter"]
        require(info["backend"] == backend and backend in ("dx12", "vulkan", "metal", "gl")
                and info["adapter"], "wrong producer backend")
        for row in data["frames"]:
            require(len(row) == len(FRAME), "missing frame metrics")
            counts([*row[:3], *row[3], *row[4:8]])
            require(row[4] > 0, "missing readback interval")
            if row[8] is not None:
                counts([row[8]])


def percentiles(values):
    ordered = sorted(values)
    return {f"p{p}": ordered[math.ceil(len(values)*p/100)-1] / 1e6 for p in (50, 95, 99)}


def exceeds(times_ms, limit):
    require(times_ms and all(math.isfinite(t) and t >= 0 for t in times_ms), "invalid run statistic")
    return median(times_ms) > limit or 5 * sum(t <= limit for t in times_ms) < 4 * len(times_ms)


def compare(series, budget, timed):
    summary, failures = {}, []
    for name, trials in series.items():
        stats = [percentiles([sum(row[2:5]) for row in rows]) for rows in trials]
        medians = {key: median(s[key] for s in stats) for key in stats[0]}
        values = [s["p95"] for s in stats]
        entry = dict(n=len(trials[0]), median_ms=medians, per_run_ms=stats,
                     p95_range_ms=[min(values), max(values)])
        previous = budget["assessment_p95_ms"].get(name)
        if previous is not None:
            entry.update(assessment_p95_ms=previous, delta_ms=medians["p95"] - previous)
        limits = budget["limits_ms"].get(name, {})
        entry["limits_ms"] = limits
        if timed:
            for key, limit in limits.items():
                if exceeds([s[key] for s in stats], limit):
                    failures.append(f"{name} {key} median {medians[key]:.6f} ms, ceiling {limit} ms, "
                                    f"{sum(s[key] <= limit for s in stats)}/{len(stats)} runs passed")
        summary[name] = entry
    return summary, failures


def evaluate(report, budget, reference=False):
    cases = report["cases"]
    require(cases and len(set(cases)) == len(cases) and set(cases) <= budget["samples"].keys(),
            "invalid group selection")
    require(report["columns"] == {"samples": COLUMNS, "frames": FRAME, "edits": EDIT},
            "invalid sample schema")
    require(report["fixture_sha256"] == check_fixture()["fixtures"], "unrecognized fixture hashes")
    require(report["profile"] == "release" and type(report["scale"]) is int and report["scale"] == 1
            and report["features"] == ["default", "devtools", "headless"], "wrong build profile")
    require(report["sizes"] == {"tree": [400, 720], "panes": [1200, 720], "producer": [32, 16]},
            "wrong viewport size")
    require(("producer" in cases) == (report["backend"] is not None), "unexpected or missing backend")
    baseline = report["clean_export"]
    require(type(baseline) is bool and report["revision"] and (not baseline or report["revision"] == BASE),
            "wrong revision")
    require(type(report["reference"]) is bool, "invalid reference flag")
    timed = reference or report["reference"]
    machine = report["machine"]
    require(all(isinstance(machine[k], str) and machine[k].strip()
                for k in ("cpu", "os", "architecture", "power", "rustc")), "missing machine data")
    trials = report["runs"]
    require(trials, "missing runs")
    if timed:
        require(set(cases) == budget["samples"].keys(), "reference requires all cases")
        require(len(trials) >= budget["reference_runs"], "missing reference runs")
        require(machine["os"].startswith("Windows-") and machine["cpu"] == REFERENCE["cpu"]
                and machine["architecture"].lower() in ("amd64", "x86_64")
                and report["backend"] == REFERENCE["backend"], "wrong reference hardware")

    series = {}
    unavailable = {}
    adapter = None
    for trial in trials:
        require(set(trial) == set(cases), "missing or extra group")
        for group, data in trial.items():
            validate_group(group, data, budget, baseline, report["backend"])
            for name, rows in data["samples"].items():
                series.setdefault(name, []).append(rows)
            if group == "producer":
                adapter = adapter or data["adapter"]
                require(adapter == data["adapter"], "adapter changed between runs")
                if timed:
                    require(adapter["adapter"] == REFERENCE["adapter"] and adapter["driver"].strip(),
                            "wrong reference adapter")
                if any(row[-1] is None for row in data["frames"]):
                    unavailable["gpu_composition_ns"] = "GPU timestamp unavailable on at least one frame"
                    require(not timed, "missing reference GPU timestamp")
    if not adapter:
        unavailable["producer"] = "producer group not selected"
    if not timed:
        unavailable["timing_verdict"] = "reference hardware checks not requested"

    summary, failures = compare(series, budget, timed)
    return dict(revision=report["revision"], profile=budget["profile"], machine=machine, adapter=adapter,
                cases=cases, runs=len(trials), correctness="passed", timing_budgets_checked=timed,
                unavailable=unavailable, series=summary, failures=failures)
