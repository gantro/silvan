"""Run B1 against the original keyed tree and a forced full-refresh oracle."""
import argparse
import json
import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from statistics import median

from cad import ROOT
from collect import cpu, source_revision
from freeze import HERE, check_fixture, sha
from validate import percentiles, require
from consumer import project, target_dir, cargo


def build():
    check_fixture()
    name = "cad-updates"
    target = target_dir()
    with project(target, name, {name: "probe.rs"}, ["default", "headless", "devtools"]) as work:
        for f in ("contracts.rs", "update.rs", "replay.rs"):
            shutil.copyfile(HERE / f, work / f)
        # Reuse the original model, font, display-list and selected-key checks.
        src = (HERE / "probe.rs").read_text(encoding="utf-8")
        src = src.replace("mod contracts;", "mod contracts;\nmod update;")
        src = src.replace('Some("tree") => {', 'Some("updates") => update::run(),\n        Some("tree") => {')
        (work / "probe.rs").write_text(src, encoding="utf-8")
        cargo(work, "build", "--offline", "--release")
    return target / "release" / (name + (".exe" if os.name == "nt" else ""))


SIGNAL = ["inspected", "added", "removed", "evaluations", "cleanup_ns"]
PAN = ["visited", "restyled", "projected", "editors", "semantic_visits", "shaped",
       "reflowed", "layouts", "painted", "raster_bytes", "slug_bytes", "patches",
       "refresh_ns", "projection_ns"]
SIZES = (1000, 2000, 5000, 10000)


def parse(output):
    run = {"signals": {}}
    for line in output.splitlines():
        group, *fields = line.split("\t")
        require(group not in run, "duplicate group")
        if group == "adapter":
            backend, adapter, driver = fields
            run[group] = dict(backend=backend.lower(), adapter=adapter, driver=driver.strip())
        elif group == "signal":
            size, live, work, removal, times = map(json.loads, fields)
            key = f"{size}.{live}"
            require(key not in run["signals"], "duplicate signal measurement")
            run["signals"][key] = dict(work=work, unmount=removal, samples_ns=times)
        elif group == "pan":
            work, full, other, times, select = map(json.loads, fields)
            run[group] = dict(work=work, forced=full, simultaneous_tree_work=other,
                              samples_ns=times, select_ns=select)
        elif group == "replay":
            counts, checks, end = map(json.loads, fields)
            run[group] = dict(actions=counts, comparisons=checks, final_seed=end)
        else:
            raise ValueError(line)
    return run


def counts(values, n):
    require(len(values) == n and all(type(x) is int and x >= 0 for x in values), "invalid counters")


def timing(values):
    counts(values, 256)
    require(min(values) > 0, "missing timing")
    return percentiles(values)


def validate(run):
    signal = run["signals"]
    require(set(signal) == {f"{s}.{n}" for s in SIZES for n in (s, s//2)}, "missing signal case")
    for key, data in signal.items():
        size, n = map(int, key.split("."))
        before, after = data["work"], data["unmount"]
        counts(before, len(SIGNAL))
        counts(after, len(SIGNAL))
        keep = size//2 if size == n else 0
        require(before[0] >= n*288 and before[1:4] == [n*576, n*576, n*288],
                "duplicate or missing subscription")
        require(after[3] == keep and after[2]-after[1] == 2*(n-keep), "unmounted subscriber")
        timing(data["samples_ns"])
    ratios = {}
    for small in (1000, 5000):
        for div in (1, 2):
            def total(n):
                trace = signal[f"{n}.{n//div}"]
                return sum(trace["work"][:3]) + sum(trace["unmount"][:3])
            ratio = total(2*small) / total(small)
            require(ratio <= 2.5, "superlinear subscription work")
            ratios[f"{small}.{small//div}"] = ratio
    pan = run["pan"]
    for name in ("work", "forced"):
        counts(pan[name], len(PAN))
    require(pan["work"][:12] == [0]*11+[288] and pan["work"][-1] == 0, "unrelated pan work")
    require(pan["forced"][2] > 10000 and pan["forced"][3] and pan["forced"][7]
            and pan["forced"][8], "missing full-refresh control")
    require(pan["simultaneous_tree_work"] == 0, "unrelated simultaneous edit work")
    r = run["replay"]
    require(r["actions"] == [8400]+[100]*16 and r["comparisons"] == 1700
            and r["final_seed"] == 2564300112, "incomplete differential replay")
    return dict(work_ratios=ratios, pan_ms=timing(pan["samples_ns"]), select_ms=timing(pan["select_ns"]))


def evaluate(report):
    runs = report["runs"]
    require(len(runs) >= 5 and report["seed"] == 0x0600, "missing B1 runs or wrong seed")
    require(all(r["adapter"] == runs[0]["adapter"] and r["adapter"]["backend"] == report["backend"]
                for r in runs), "adapter mismatch")
    stats = [validate(r) for r in runs]
    return dict(b1="passed", trials=stats, max_work_ratio=max(max(s["work_ratios"].values()) for s in stats),
                median_p95_ms={name: median(t[name+"_ms"]["p95"] for t in stats)
                               for name in ("pan", "select")})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("dx12","vulkan","metal","gl"))
    parser.add_argument("--output", type=Path, default=ROOT/"target/update.json")
    parser.add_argument("--validate", type=Path)
    args = parser.parse_args()
    if args.validate:
        report = json.loads(args.validate.read_text(encoding="utf-8"))
        require(report["summary"] == evaluate(report), "summary mismatch")
    else:
        if not args.backend:
            parser.error("choose --backend")
        binary = build()
        report = dict(utc=datetime.now(timezone.utc).isoformat(), revision=source_revision(), command=sys.argv,
                      backend=args.backend, cpu=cpu(), os=platform.platform(),
                      power=(subprocess.check_output(["powercfg","/getactivescheme"],text=True).strip()
                             if os.name=="nt" else "unreported"),
                      display="offscreen, no presentation", semantic_scale=1.5,
                      rustc=subprocess.check_output(["rustc","--version"],text=True).strip(),
                      profile="release, default + headless + devtools", scale=1, seed=0x0600,
                      sizes_px=[[1440,720],[360,200]], font="Inter", cache="fresh process, warm OS and driver",
                      warmup=32, measured=256, signal_columns=SIGNAL, pan_columns=PAN,
                      inputs={**check_fixture()["fixtures"], **{p.name:sha(p) for p in
                              (HERE/"update.rs", HERE/"replay.rs", Path(__file__))}}, runs=[])
        for index in range(5):
            print(f"B1 run {index+1}/5",flush=True)
            output = subprocess.check_output([binary,"updates"], text=True, encoding="utf-8",
                env={**os.environ, "WGPU_BACKEND":args.backend}, timeout=300)
            run = parse(output)
            print(validate(run),flush=True)
            report["runs"].append(run)
        report["summary"] = evaluate(report)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, allow_nan=False)+"\n",encoding="utf-8")
    print(report["summary"]["b1"], report["summary"]["median_p95_ms"])


if __name__ == "__main__":
    main()
