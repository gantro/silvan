"""Repeat B9 with the unchanged release suite in alternating checkout order."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import zipfile

from collect import archive_base
from freeze import BASE, ROOT
from validate import require


def metrics(record):
    result = {k: v for k, v in record["metrics"].items() if k.endswith(("_ms", "_bytes"))}
    for op, rows in record["long_notes"]["median_p95_us"].items():
        for size, value in rows.items():
            result[f"notes.{op}.{size}_us"] = value
    for row in record["editor_edits"]:
        result[f"editor.{row['workload']}.{row['cache_state']}_ms"] = row["metrics"]["present_ms"]
    return result


def comparison(folder):
    series = {}
    failed = {}
    for tag in ("base", "current"):
        rows = []
        revision = None
        for i in range(5):
            path = folder/f"{tag}-{i+1}.json"
            entry = json.loads(path.read_text())
            require(entry["timing_budgets_checked"] and entry["desktop"], "incomplete controls")
            if entry["failures"]:
                failed[path.name] = entry["failures"]
            if tag == "base":
                require(entry["revision"] == BASE, "wrong baseline")
            revision = revision or entry["revision"]
            require(revision == entry["revision"], "changed revision within paired series")
            rows.append(metrics(entry))
        series[tag] = rows
    require(all(r.keys() == series["base"][0].keys() for v in series.values() for r in v),
            "different B9 metrics")
    changes = {}
    for key in series["base"][0]:
        old, new = ([r[key] for r in rows] for rows in series.values())
        a, b = median(old), median(new)
        if b > 1.05*a:
            changes[key] = dict(base=old, current=new, median_delta=b-a)
    return dict(baseline=BASE, first=["base", "current", "base", "current", "base"],
                budget_failures=failed, above_five_percent=changes)


def compare(folder):
    report = comparison(folder)
    failed, changes = report["budget_failures"], report["above_five_percent"]
    (folder/"comparison.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf8")
    print("Budget failures", failed, "Increases over 5%", list(changes))
    return int(bool(failed or changes))


def repeat(folder):
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT/"target") as tmp:
        old = Path(tmp)
        with zipfile.ZipFile(archive_base(old)) as kit:
            kit.extractall(old)
        for name in ("run.py", "budgets.json"):
            require((old/"benchmarks"/name).read_bytes().replace(b"\r\n", b"\n") ==
                    (ROOT/"benchmarks"/name).read_bytes().replace(b"\r\n", b"\n"), "suite drift")
        for i in range(5):
            for tag in (("current", "base") if i%2 else ("base", "current")):
                print(tag, i+1, flush=True)
                checkout = old if tag == "base" else ROOT
                output = folder/f"{tag}-{i+1}.json"
                command = [sys.executable, "benchmarks/run.py", "--reference", "--offline",
                           "--backend", "dx12", "--output", str(output)]
                env = os.environ.copy()
                if tag == "base":
                    command.extend(["--revision", BASE])
                    env["CARGO_TARGET_DIR"] = str(ROOT/"target"/"b9-050")
                result = subprocess.run(command, cwd=checkout, env=env)
                if result.returncode and not (output.exists() and json.loads(output.read_text())["failures"]):
                    result.check_returncode()


def probe_summary(folder, reverse=False):
    """Check the independent series even when a previous regression left the shortlist."""
    raw = json.loads((folder/("reverse.json" if reverse else "probes.json")).read_text())
    if reverse:
        require(raw["sha256"] == json.loads((folder/"probes.json").read_text())["sha256"],
                "probe binaries changed between runs")
    require(len(raw["runs"]) == 20 and set(raw["sha256"]) == {"base", "current"}
            and len(set(raw["sha256"].values())) == 2,
            "expected ten pairs of distinct executables")
    series = {"base": [], "current": []}
    controls = {tag: json.loads((folder/f"{tag}-1.json").read_text()) for tag in series}
    for i, row in enumerate(raw["runs"]):
        tag = ("current", "base", "base", "current")[(i + 2*reverse) % 4]
        control = controls[tag]
        require(row["version"] == tag and row["revision"] == control["revision"]
                and all(control["machine"][k] == row["machine"].get(k)
                        for k in ("adapter", "driver", "backend"))
                and row["metrics"]["p1_list.draw_calls"] == 80
                and row["metrics"]["list.max_live_nodes"] == 52,
                "mismatched probe pair")
        series[tag].append(row["metrics"])
    keys = series["base"][0].keys()
    require(all(r.keys() == keys for group in series.values() for r in group), "missing probe metric")
    summary = {}
    for key in sorted(keys):
        if key.endswith(("_ms", "_bytes")):
            old, new = ([r[key] for r in group] for group in series.values())
            require(all(math.isfinite(n) and n >= 0 for n in old+new), "invalid probe metric")
            summary[key] = dict(base=median(old), current=median(new),
                                above_five_percent=median(new) > 1.05*median(old),
                                pairs_above=sum(b > 1.05*a for a, b in zip(old, new)))
    return summary


def probes(folder, reverse=False):
    """Repeat only the unmodified offscreen executable, with no intervening builds."""
    sys.path.insert(0, str(ROOT/"benchmarks"))
    from run import parse_probe
    binaries = {tag: ROOT/path/"release/examples/release_bench.exe"
                for tag, path in (("base", "target/b9-050"), ("current", "target"))}
    runs = []
    data = dict(runs=runs, cache="Fresh processes, warm OS and driver caches, no compiling",
                sha256={k: hashlib.sha256(p.read_bytes()).hexdigest() for k, p in binaries.items()})
    for i in range(10):
        print("Probe pair", i+1, flush=True)
        for tag in (("base", "current") if (i+reverse)%2 else ("current", "base")):
            process = subprocess.run([binaries[tag]], cwd=ROOT, capture_output=True, text=True,
                                     env=dict(os.environ, WGPU_BACKEND="dx12"), timeout=120, check=True)
            values, machine, _ = parse_probe(process.stdout)
            control = json.loads((folder/f"{tag}-1.json").read_text())
            require(all(control["machine"][k] == v for k, v in machine.items())
                    and values["p1_list.draw_calls"] == 80 and values["list.max_live_nodes"] == 52,
                    "different adapter or workload")
            runs.append(dict(version=tag, revision=control["revision"], machine=machine, metrics=values))
            raw = folder/("reverse.json" if reverse else "probes.json")
            raw.write_text(json.dumps(data, allow_nan=False)+"\n", encoding="utf8")
    summary = probe_summary(folder, reverse)
    if not reverse:
        (folder/"probe-summary.json").write_text(json.dumps(summary, indent=2)+"\n", encoding="utf8")
    for name in comparison(folder)["above_five_percent"]:
        if name in summary:
            print(name, summary[name])


def companions(folder):
    """Repeat the dashboard, editor windows and long notes without rebuilding."""
    sys.path.insert(0, str(ROOT/"benchmarks"))
    import run
    budgets = json.loads((ROOT/"benchmarks/budgets.json").read_text())
    env = dict(os.environ, WGPU_BACKEND="dx12")
    programs = {tag: ROOT/path/"release/examples"
                for tag, path in (("base", "target/b9-050"), ("current", "target"))}
    data = dict(runs=[], cache="fresh processes, warm OS and driver caches, no compiling",
                sha256={tag: {name: hashlib.sha256((path/name).read_bytes()).hexdigest()
                              for name in ("dashboard.exe", "editor_long_notes.exe", "editor_bench.exe")}
                        for tag, path in programs.items()})
    for i in range(5):
        print("Companion pair", i+1, flush=True)
        for tag in (("base", "current") if i%2 else ("current", "base")):
            path = programs[tag]
            control = json.loads((folder/f"{tag}-1.json").read_text())
            process = run.command([str(path/"dashboard.exe"), "--bench"], capture_output=True,
                                  text=True, env=env, timeout=120)
            dashboard, machine, _ = run.parse_probe(process.stdout)
            require(all(control["machine"][k] == v for k, v in machine.items()), "different adapter")
            notes, failures = run.measure_long_notes(path/"editor_long_notes.exe", budgets, True)
            edits, errors = run.measure_edits(path/"editor_bench.exe", env, "dx12")
            # Reuse the release suite's cross-checks with the corresponding
            # complete control as the source of non-dashboard fields.
            require(dashboard.keys() == {k for k in control["metrics"] if k.startswith("dashboard.")},
                    "missing dashboard measurements")
            failures += errors + run.evaluate({**control["metrics"], **dashboard}, budgets, True, True)
            data["runs"].append(dict(version=tag, revision=control["revision"], machine=machine,
                                     metrics=dashboard, long_notes=notes, editor_edits=edits,
                                     failures=failures))
            (folder/"companions.json").write_text(json.dumps(data, allow_nan=False)+"\n", encoding="utf8")
    require(not any(row["failures"] for row in data["runs"]), "companion budget failure")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--compare-only", action="store_true")
    mode.add_argument("--probes", action="store_true", help="repeat both saved release_bench programs")
    mode.add_argument("--reverse", action="store_true", help="repeat probes in opposite launch order")
    mode.add_argument("--companions", action="store_true", help="repeat dashboard and editor programs")
    args = parser.parse_args()
    if args.companions:
        companions(args.output.resolve())
        sys.exit(0)
    if args.probes or args.reverse:
        probes(args.output.resolve(), args.reverse)
        sys.exit(0)
    if not args.compare_only:
        repeat(args.output.resolve())
    sys.exit(compare(args.output))
