"""Alternate the unchanged release and dashboard probes on two source revisions."""
import argparse
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

from consumer import ROOT, target_dir

sys.path.insert(0, str(ROOT / "benchmarks"))
from run import cpu, evaluate, parse_probe, source_revision


def compile_probes(root, target, name):
    programs = {}
    suffix = ".exe" if os.name == "nt" else ""
    for features, examples in [("headless", ["release_bench", "canvas_gallery"]),
                               ("headless,devtools", ["dashboard"])]:
        args = ["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan", "--features", features]
        for example in examples:
            args.extend(["--example", example])
        subprocess.run(args, cwd=root, check=True, env=dict(os.environ, CARGO_TARGET_DIR=str(target)))
        for example in examples:
            dest = target / f"{name}-{example}{suffix}"
            shutil.copy2(target / "release/examples" / (example + suffix), dest)
            programs[example] = dest
    return programs


def run(programs, budgets):
    metrics = {"gallery.binary_bytes": programs["canvas_gallery"].stat().st_size}
    for name, args in [("release_bench", []), ("dashboard", ["--bench"])]:
        measured, info, _ = parse_probe(subprocess.check_output([programs[name], *args], text=True, timeout=150))
        metrics.update(measured)
        prefix = "dashboard_" if name == "dashboard" else ""
        if (info[prefix + "backend"].lower(), info[prefix + "adapter"]) != (budgets["backend"], budgets["adapter"]):
            raise ValueError(info)
    return dict(metrics=metrics, failures=evaluate(metrics, budgets, True, False))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--repeat", type=Path, help="repeat the saved comparison using the existing executables")
    args = parser.parse_args()
    budgets = json.loads((ROOT / "benchmarks/budgets.json").read_text())
    if cpu() != budgets["cpu"]:
        parser.error("these timing comparisons require the reference machine")
    os.environ["WGPU_BACKEND"] = budgets["backend"]
    target = target_dir()
    rev = subprocess.check_output(["git", "rev-parse", "9de28b4"], text=True).strip()
    if args.repeat:
        previous = json.loads(args.repeat.read_text(encoding="utf-8"))
        if previous["before"]["revision"] != rev or previous["candidate"]["revision"] != source_revision():
            raise ValueError("comparison sources changed")
        suffix = ".exe" if os.name == "nt" else ""
        binaries = {name: {x: target / f"{name}-{x}{suffix}" for x in
                           ["release_bench", "canvas_gallery", "dashboard"]} for name in previous}
    else:
        with tempfile.TemporaryDirectory(dir=target) as temp:
            blob = subprocess.check_output(["git", "archive", "--format=zip", rev,
                                            "Cargo.toml", "Cargo.lock", "crates", "assets", "benchmarks", "examples", "tests"])
            with zipfile.ZipFile(io.BytesIO(blob)) as archive:
                archive.extractall(temp)
            before = compile_probes(Path(temp), target, "before")
        binaries = {"before": before, "candidate": compile_probes(ROOT, target, "candidate")}
    data = {"before": dict(revision=rev, runs=[]), "candidate": dict(revision=source_revision(), runs=[])}
    for i in range(6):
        for name in list(binaries)[::1 if i % 2 == 0 else -1]:
            report = run(binaries[name], budgets)
            print(name, i, report["failures"], flush=True)
            data[name]["runs"].append(report)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    if any(r["failures"] for build in data.values() for r in build["runs"]):
        raise SystemExit("inspect individual reference budget failures")
