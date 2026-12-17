"""Repeat B9 with the unchanged release suite in alternating checkout order."""
import argparse
import hashlib
import json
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


def compare(folder):
    series = {}
    failed = {}
    for tag in ("base", "current"):
        rows = []
        for i in range(5):
            path = folder/f"{tag}-{i+1}.json"
            entry = json.loads(path.read_text())
            require(entry["timing_budgets_checked"] and entry["desktop"], "incomplete controls")
            if entry["failures"]:
                failed[path.name] = entry["failures"]
            if tag == "base":
                require(entry["revision"] == BASE, "wrong baseline")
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
    report = dict(baseline=BASE, first=["base", "current", "base", "current", "base"],
                  budget_failures=failed, above_five_percent=changes)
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


def probes(folder):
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
        for tag in (("base", "current") if i%2 else ("current", "base")):
            process = subprocess.run([binaries[tag]], cwd=ROOT, capture_output=True, text=True,
                                     env=dict(os.environ, WGPU_BACKEND="dx12"), timeout=120, check=True)
            values, machine, _ = parse_probe(process.stdout)
            control = json.loads((folder/f"{tag}-1.json").read_text())
            require(all(control["machine"][k] == v for k, v in machine.items())
                    and values["p1_list.draw_calls"] == 80 and values["list.max_live_nodes"] == 52,
                    "different adapter or workload")
            runs.append(dict(version=tag, revision=control["revision"], machine=machine, metrics=values))
            (folder/"probes.json").write_text(json.dumps(data, allow_nan=False)+"\n", encoding="utf8")
    for name in json.loads((folder/"comparison.json").read_text())["above_five_percent"]:
        if name in values:
            print(name, *(median(x["metrics"][name] for x in runs if x["version"] == tag)
                          for tag in binaries))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--compare-only", action="store_true")
    parser.add_argument("--probes", action="store_true", help="repeat both saved release_bench programs")
    args = parser.parse_args()
    if args.probes:
        probes(args.output.resolve())
        sys.exit(0)
    if not args.compare_only:
        repeat(args.output.resolve())
    sys.exit(compare(args.output))
