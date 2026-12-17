"""Repeat B6 workloads in alternating pairs against the previous source kit."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
import tempfile
import zipfile

from freeze import ROOT, sha
from collect import metadata
from validate import REFERENCE, percentiles, require

sys.path.insert(0, str(ROOT / "benchmarks"))
import commands
import docking
import properties


def build(source, work, tag, extended=False):
    # The two source trees have identical package IDs. Keep Cargo artifacts separate.
    output = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--release", "--example", "workspace",
         "--example", "commands", *(["--example", "cad_workbench"] if extended else []),
         "-p", "silvan", "--features", "headless,devtools",
         "--message-format=json"], cwd=source, text=True, encoding="utf-8",
        env={**os.environ, "CARGO_TARGET_DIR": str(ROOT / "target" / ("inspector-" + tag))})
    result = {}
    for line in output.splitlines():
        item = json.loads(line)
        if item.get("executable"):
            binary = Path(item["executable"])
            result[binary.stem] = shutil.copy2(binary, work / (tag + "-" + binary.name))
    return result


def versions(candidate):
    if candidate == "m9":
        return "m8", "m9"
    require(candidate in ("m7", "m8"), "unknown candidate")
    return ("m7", "m8") if candidate == "m8" else ("m6", "m7")


def audit(report):
    old, new = versions(report.get("candidate", "m7"))
    require(all(report["executables_sha256"][old][name] != report["executables_sha256"][new][name]
                for name in ("commands", "workspace")), "expected two distinct builds")
    cases = {}
    require(report["profile"] == "release" and report["seed"] == 0x0600
            and report["warmup"] == 32 and report["samples"] == 256 and report["scale"] == 1
            and report["machine"]["cpu"] == REFERENCE["cpu"]
            and report["machine"]["os"].startswith("Windows-")
            and report["adapter"][0] == REFERENCE["backend"]
            and report["adapter"][1].startswith(REFERENCE["adapter"] + " "), "wrong reference setup")
    trace = [[x, x+5] for x in (630 + (i*71 + 0x600) % 238 for i in range(32, 288))]
    scales = [[11, 320, 230], [11, 640, 460], [12, 320, 230], [12, 640, 460]] * 25
    require(len(report["runs"]) == 5, "expected five pairs")
    for i, pair in enumerate(report["runs"]):
        require(pair["order"] == ([new, old] if i % 2 else [old, new]), "wrong launch order")
        for version in pair["order"]:
            run = pair[version]
            require(run["adapter"] == report["adapter"] and run["trace"] == trace
                    and run["checks"] == [12, 8, 288, 288] and run["scale_cycles"] == scales
                    and run["commands"]["checks"] == [1000, 288], "incorrect replay")
    limits = {**commands.LIMITS, **{k: v for k, v in docking.LIMITS.items() if v is not None}}
    for name, limit in limits.items():
        case = {"p95_limit_ms": limit}
        for version in (old, new):
            stats = []
            for pair in report["runs"]:
                run = pair[version]
                samples = (run["commands"] if name in commands.LIMITS else run)[name]
                require(len(samples) == 256 and all(type(n) is int and n > 0 for n in samples), name)
                stats.append(percentiles(samples))
            case[version] = dict(runs_ms=stats, passes=sum(s["p95"] <= limit for s in stats),
                                 median_p95_ms=median(s["p95"] for s in stats))
        cases[name] = case
    if new == "m9":
        require(report["executables_sha256"][old]["cad_workbench"] !=
                report["executables_sha256"][new]["cad_workbench"], "identical workbenches")
        for version in (old, new):
            rows = [p[version] for p in report["runs"]]
            dock = docking.evaluate(dict(report, sizes=docking.SIZES, cycles=100,
                                         scales=[1, 2], runs=rows))
            props = properties.evaluate(dict(report, sizes=properties.SIZES, delay_ms=500,
                                              runs=[r["properties"] for r in rows]))
            require(not dock["failures"] and not props["failures"], "B6 regression")
            for key, row in {"native_ns": dock["cases"]["native_ns"], **props["cases"]}.items():
                case = cases.setdefault(key, {})
                passes = None if key == "native_ns" else row["passes"]["p95"]
                case[version] = dict(runs_ms=row["runs_ms"], passes=passes,
                                     median_p95_ms=row["median_ms"]["p95"])
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path, help="trusted source ZIP for the previous milestone")
    parser.add_argument("--candidate", choices=("m7", "m8", "m9"), default="m7")
    parser.add_argument("--display", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    old, new = versions(args.candidate)
    digest = hashlib.sha256(args.kit.read_bytes()).hexdigest()
    sums = (args.kit.parent / "SHA256SUMS").read_text().splitlines()
    require(any(line.split() == [digest, args.kit.name] for line in sums), "source kit digest mismatch")
    report = metadata(["B6.commands", "B6.docking.cpu"], "dx12", False, True)
    report.update(candidate=new, kit_sha256=digest, driver_sha256=sha(Path(__file__)), display=args.display,
                  seed=0x0600, warmup=32, samples=256, sizes={"commands": [840, 650], "workspace": [1080, 640], "scales": [1, 2]},
                  columns={"durations": "CPU ns", "trace": ["move_x", "release_x"],
                           "scale_cycles": ["panel", "width_px", "height_px"]},
                  cache="fresh processes, alternating kit and current build, OS and driver caches retained")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        work = Path(tmp)
        with zipfile.ZipFile(args.kit) as archive:
            roots = {name.split("/")[0] for name in archive.namelist()}
            require(len(roots) == 1 and next(iter(roots)).startswith("silvan-"), "invalid kit root")
            archive.extractall(work)
        baseline = work / roots.pop()
        files = [f"examples/{folder}/{file}.rs" for folder, files in
                 [("commands", ["main", "bench"]), ("workspace", ["main", "bench", "native"])]
                 for file in files] + ["Cargo.lock"]
        hosts = set()
        if new == "m9":
            report["cases"].extend(["B6.docking.native", "B6.properties"])
            files.extend(f for f in properties.SOURCES if f.startswith("examples/"))
            # The two host applications changed to position floating panels and
            # project input. Keep both fingerprints and pin the benchmark drivers.
            hosts = {"examples/workspace/main.rs", "examples/workspace/native.rs",
                     "examples/cad_workbench/main.rs", "examples/cad_workbench/navigation.rs",
                     "examples/cad_workbench/input_replay.rs"}
        report["inputs"] = {name: sha(ROOT / name) for name in files}
        report["baseline_inputs"] = {name: sha(baseline / name) for name in files}
        require(all(report["baseline_inputs"][k] == v for k, v in report["inputs"].items()
                    if k not in hosts), "fixtures differ")
        bins = {old: build(baseline, work, old, new == "m9"),
                new: build(ROOT, work, new, new == "m9")}
        report["executables_sha256"] = {
            version: {name: hashlib.sha256(binary.read_bytes()).hexdigest()
                      for name, binary in programs.items()}
            for version, programs in bins.items()
        }
        require(all(report["executables_sha256"][old][name] != report["executables_sha256"][new][name]
                    for name in ("commands", "workspace")),
                "expected two distinct builds")
        for i in range(5):
            print(f"Paired B6 replay {i+1}/5", flush=True)
            pair = {"order": [new, old] if i % 2 else [old, new]}
            for version in pair["order"]:
                run = docking.launch(bins[version]["workspace"], "dx12", "--bench")
                report.setdefault("adapter", run["adapter"])
                run["commands"] = commands.launch(bins[version]["commands"])
                if new == "m9":
                    run.update(docking.launch(bins[version]["workspace"], "dx12", "--native"))
                    run["properties"] = properties.launch(bins[version]["cad_workbench"])
                pair[version] = run
            report["runs"].append(pair)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    report["summary"] = audit(report)
    args.output.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    for name, case in report["summary"].items():
        print(name, case[old]["median_p95_ms"], case[new]["median_p95_ms"])
    return int(any(c[new]["passes"] is not None and c[new]["passes"] < 4
                   for c in report["summary"].values()))


if __name__ == "__main__":
    sys.exit(main())
