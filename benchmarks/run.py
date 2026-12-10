"""Measure the six release workloads and compare against saved budgets."""
import argparse
from datetime import datetime, timezone
from fnmatch import fnmatchcase
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def command(args, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def cpu():
    if os.name == "nt":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            return winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
    if sys.platform == "linux":
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.partition(":")[2].strip()
    return platform.processor() or platform.machine()


def evaluate(metrics, budgets, timed, desktop):
    failures = [f"invalid {k}: {v}" for k, v in metrics.items() if not math.isfinite(v) or v < 0]
    # Require all providers and zooms. A missing sample must never pass a wildcard.
    for name in ("raster", "slug"):
        for zoom in ("05", "1", "2", "4", "8"):
            for suffix in ("cold_prepare_ms", "warm_prepare_p95_ms", "warm_encode_p95_ms",
                           "warm_upload_bytes", "resident_bytes", *(("cold_gpu_ms", "warm_gpu_p95_ms") if timed else ())):
                if f"text.{name}.{zoom}x.{suffix}" not in metrics:
                    failures.append(f"missing {name} {zoom}x {suffix}")
            if f"text.{zoom}x.mean_ink_delta" not in metrics:
                failures.append(f"missing image comparison at {zoom}x")
    for group in ("portable_ceilings", "exact", *(("ceilings",) if timed else ())):
        for pattern, limit in budgets[group].items():
            if not desktop and pattern.startswith(("windows.", "idle.")):
                continue
            matches = [k for k in metrics if fnmatchcase(k, pattern)]
            if not matches:
                failures.append(f"missing metric for {pattern}")
            for k in matches:
                v = metrics[k]
                if (v != limit if group == "exact" else v > limit):
                    failures.append(f"{k}: {v} (budget {limit})")
    return failures


def run(args):
    budgets = json.loads((ROOT / "benchmarks/budgets.json").read_text())
    env = dict(os.environ, WGPU_BACKEND=args.backend)
    cargo = ["cargo", "build", "--release", "--locked", *(["--offline"] if args.offline else [])]
    command([*cargo, "-p", "silvan", "--features", "headless", "--example", "release_bench", "--example", "canvas_gallery"])
    if not args.offscreen_only:
        command([*cargo, "-p", "silvan-winit", "--example", "desktop_probe"])
    # CARGO_TARGET_DIR and project cargo configuration may relocate the executables.
    target = json.loads(command(["cargo", "metadata", "--no-deps", "--format-version=1"], capture_output=True, text=True).stdout)["target_directory"]
    folder = Path(target) / "release/examples"
    suffix = ".exe" if os.name == "nt" else ""
    metrics = {"gallery.binary_bytes": (folder / ("canvas_gallery" + suffix)).stat().st_size}
    machine = {"cpu": cpu(), "os": platform.platform(), "architecture": platform.machine(),
               "rustc": command(["rustc", "--version"], capture_output=True, text=True).stdout.strip()}
    probes = [("release_bench", [])]
    if not args.offscreen_only:
        probes.append(("desktop_probe", [args.backend]))
    surface_log = []
    for name, options in probes:
        result = command([str(folder / (name + suffix)), *options], capture_output=True, text=True, env=env, timeout=300)
        for line in result.stdout.splitlines():
            fields = line.split("\t", 2)
            if len(fields) == 3 and fields[0] == "metric":
                if fields[1] in metrics:
                    raise ValueError(f"duplicate metric {fields[1]}")
                metrics[fields[1]] = float(fields[2])
            elif len(fields) == 3 and fields[0] == "meta":
                machine[fields[1]] = fields[2].strip()
            else:
                surface_log.append(line)
    if machine["backend"].lower() != args.backend:
        raise ValueError(f"requested {args.backend}, selected {machine['backend']}")
    if args.reference and (machine["backend"].lower(), machine["adapter"], machine["cpu"]) != (budgets["backend"], budgets["adapter"], budgets["cpu"]):
        raise ValueError("timing budgets require the documented reference machine")
    failures = evaluate(metrics, budgets, args.reference, not args.offscreen_only)
    report = {"utc": datetime.now(timezone.utc).isoformat(), "machine": machine, "profile": "release",
              "timing_budgets_checked": args.reference, "desktop": not args.offscreen_only, "surface_log": surface_log,
              "workloads": "benchmarks/README.md", "metrics": metrics, "failures": failures}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(f"{len(metrics)} measurements in {args.output}")
    for failure in failures:
        print(failure, file=sys.stderr)
    return int(bool(failures))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--backend", required=True, choices=("dx12", "vulkan", "metal", "gl"))
    p.add_argument("--output", type=Path, default=ROOT / "target/benchmark.json")
    p.add_argument("--reference", action="store_true", help="also enforce reference-machine latency and size budgets")
    p.add_argument("--offscreen-only", action="store_true", help="omit the two-window presentation and idle checks")
    p.add_argument("--offline", action="store_true")
    try:
        sys.exit(run(p.parse_args()))
    except subprocess.CalledProcessError as err:
        if err.stderr:
            print(err.stderr, file=sys.stderr)
        raise
