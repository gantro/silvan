"""Measure the release workloads and check their timing and work-count budgets."""
import argparse
from datetime import datetime, timezone
from fnmatch import fnmatchcase
import hashlib
import json
import math
import os
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys
import tempfile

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


def source_revision():
    # Source kits have no .git. Identify their inputs, and distinguish uncommitted builds.
    try:
        desc = command(["git", "rev-parse", "--short=12", "HEAD"], capture_output=True, text=True).stdout.strip()
        changes = command(["git", "status", "--porcelain", "--", "Cargo.toml", "Cargo.lock",
                           "crates", "assets", "examples", "benchmarks", ":(exclude)benchmarks/results"],
                          capture_output=True, text=True).stdout
        if not changes:
            return desc
    except (FileNotFoundError, subprocess.CalledProcessError):
        desc = "source"
    digest = hashlib.sha256()
    files = [ROOT / "Cargo.toml", ROOT / "Cargo.lock"]
    for folder in ("crates", "assets", "examples", "benchmarks"):
        files.extend(p for p in (ROOT / folder).rglob("*") if p.is_file()
                     and p.suffix in {".rs", ".toml", ".wgsl", ".ttf", ".svg", ".css", ".html", ".py", ".json"}
                     and not p.is_relative_to(ROOT / "benchmarks/results"))
    for p in sorted(files):
        data = p.read_bytes()
        if p.suffix != ".ttf":
            data = data.replace(b"\r\n", b"\n")
        digest.update(p.relative_to(ROOT).as_posix().encode() + b"\0" + hashlib.sha256(data).digest())
    return desc + "+" + digest.hexdigest()[:16]


def evaluate(metrics, budgets, timed, desktop):
    failures = [f"invalid {k}: {v}" for k, v in metrics.items() if not math.isfinite(v) or v < 0]
    for probe in ("list", "p1_list", "p2_cards", "canvas", "dashboard"):
        for stage in ("instance_upload", "finish", "submit", "map_request", "wait",
                      "map_finish", "pixel_copy", "unmap"):
            key = f"{probe}.{stage}_p95_ms"
            if key not in metrics:
                failures.append(f"missing {key}")
        written = metrics.get(f"{probe}.instance_written_bytes", -1)
        payload = metrics.get(f"{probe}.instance_payload_bytes", -1)
        writes = metrics.get(f"{probe}.instance_write_calls", -1)
        ranges = metrics.get(f"{probe}.instance_changed_ranges", -1)
        if not (0 < written <= payload and 0 < writes <= ranges):
            failures.append(f"invalid {probe}.instance transfer counts")
        if probe == "dashboard" and written != metrics.get("dashboard.warm_instance_bytes"):
            failures.append("dashboard.warm_instance_bytes disagrees with the frame profiles")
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


EDITS = ("color", "grapheme", "resize", "stylesheet")
EDIT_COUNTS = ("nodes_visited", "nodes_restyled", "paragraphs_shaped", "layout_passes",
               "stylesheets_compiled", "instance_allocations", "instance_bytes", "raster_bytes",
               "slug_bytes", "image_bytes", "gradient_bytes", "uniform_bytes",
               "editor_frames", "preview_frames")


def check_edit(operation, phase, values):
    errors = []
    for key in (*EDIT_COUNTS, "present_ms"):
        value = values.get(key)
        if value is None or not math.isfinite(value) or value < 0:
            errors.append(f"invalid or missing {key}")
        elif key in EDIT_COUNTS and int(value) != value:
            errors.append(f"fractional {key}")
    if errors:
        return errors
    if values["editor_frames"] < 1:
        errors.append("editor did not present")
    if values["nodes_restyled"] > values["nodes_visited"]:
        errors.append("more style evaluations than node visits")
    if phase == "mount":
        if values["nodes_visited"] < 1000 or any(values[k] == 0 for k in (
                "preview_frames", "paragraphs_shaped", "layout_passes", "nodes_restyled",
                "stylesheets_compiled", "instance_allocations")):
            errors.append("missing initial document, stylesheet, layout, buffer or presentation work")
        if any(values[key] == 0 for key in ("instance_bytes", "raster_bytes", "slug_bytes",
                                            "image_bytes", "gradient_bytes", "uniform_bytes")):
            errors.append("a cold scene resource upload was not observed")
        return errors
    if values["preview_frames"] != 0:
        errors.append("settled preview submitted a frame")
    if values["stylesheets_compiled"] != int(operation == "stylesheet"):
        errors.append("unexpected stylesheet compilation count")
    if operation == "color" and (values["paragraphs_shaped"] or values["layout_passes"]):
        errors.append("color edit shaped a paragraph or ran box layout")
    if operation == "color" and not 0 < values["nodes_restyled"] <= 2:
        errors.append("color edit must restyle only the paragraph and its text")
    if operation == "grapheme" and not values["paragraphs_shaped"]:
        errors.append("grapheme edit did not shape the changed paragraph")
    if operation == "resize" and not values["layout_passes"]:
        errors.append("resize did not run box layout")
    return errors


def parse_probe(output):
    metrics, metadata, log = {}, {}, []
    for line in output.splitlines():
        fields = line.split("\t", 2)
        if len(fields) == 3 and fields[0] in ("metric", "meta"):
            kind, key, value = fields
            dest = metrics if kind == "metric" else metadata
            if key in dest:
                raise ValueError(f"duplicate {kind} {key}")
            dest[key] = float(value) if kind == "metric" else value.strip()
        else:
            log.append(line)
    return metrics, metadata, log


def measure_edits(executable, env, backend):
    samples, failures = [], []
    with tempfile.TemporaryDirectory(prefix="silvan-edit-") as temp:
        for op in EDITS:
            result = command([str(executable), op, str(Path(temp) / (op + ".css"))],
                             capture_output=True, text=True, env=env, timeout=90)
            metrics, meta, _ = parse_probe(result.stdout)
            if int(meta["editor_nodes"]) != 1000:
                raise ValueError("editor workload must mount exactly 1,000 nodes")
            scales = {}
            for window in ("editor", "preview"):
                if meta[window + "_backend"].lower() != backend:
                    raise ValueError(f"{window} did not use {backend}")
                scales[window] = float(meta[window + "_scale"])
                if not math.isfinite(scales[window]) or scales[window] <= 0:
                    raise ValueError(f"invalid {window} scale")
            for phase in ("mount", "cold", "warm"):
                values = {k.split(".", 1)[1]: v for k, v in metrics.items() if k.startswith(phase + ".")}
                failures.extend(f"{op}.{phase}: {e}" for e in check_edit(op, phase, values))
                samples.append({"workload": op, "cache_state": phase, "backend": backend,
                                "scale": scales, "editor_nodes": 1000,
                                "adapters": {w: meta[w + "_adapter"] for w in scales},
                                "drivers": {w: meta[w + "_driver"] for w in scales}, "metrics": values})
    return samples, failures


def check_long_notes(trials, budgets, timed):
    summary, errors = {}, []
    for op in ("edit", "caret"):
        samples = trials[op]
        if len(samples) != 3:
            raise ValueError("expected three fresh long-note processes per operation")
        summary[op] = {}
        for size in (1, 100, 1000):
            times = []
            for sample in samples:
                elapsed = sample[f"{size}.p95_us"]
                if not math.isfinite(elapsed) or elapsed <= 0:
                    errors.append(f"invalid long-note {op} timing for {size} lines")
                times.append(elapsed)
                for counter in ("max_shapes", "max_reflows"):
                    value = sample[f"{size}.{counter}"]
                    if value not in (0, int(op == "edit")):
                        errors.append(f"long-note {op} at {size} lines: unexpected {counter} {value}")
            summary[op][str(size)] = median(times)
        if timed:
            elapsed = summary[op]["1000"]
            limit = budgets["long_notes"][op + "_p95_us"]
            if elapsed > limit or (op == "caret" and elapsed == limit):
                errors.append(f"long-note {op} p95 {elapsed} us missed target {limit} us")
    return summary, errors


def measure_long_notes(executable, budgets, timed):
    trials = {}
    for op in ("edit", "caret"):
        trials[op] = [parse_probe(command([str(executable), op], capture_output=True,
                                         text=True, timeout=90).stdout)[0] for _ in range(3)]
    summary, errors = check_long_notes(trials, budgets, timed)
    return {"backend": "CPU only", "scale": 1, "features": "macros,devtools,accessibility",
            "cache": "Two warm-up pairs per size. The next 32 pairs reuse the focused view.",
            "samples_per_size": 64, "median_p95_us": summary, "trials": trials}, errors


def run(args):
    budgets = json.loads((ROOT / "benchmarks/budgets.json").read_text())
    env = dict(os.environ, WGPU_BACKEND=args.backend or "")
    desktop = not (args.offscreen_only or args.long_notes_only)
    render = not (args.editor_only or args.long_notes_only)
    cargo = ["cargo", "build", "--release", "--locked", *(["--offline"] if args.offline else [])]
    if render:
        command([*cargo, "-p", "silvan", "--features", "headless", "--example", "release_bench", "--example", "canvas_gallery"])
        command([*cargo, "-p", "silvan", "--features", "headless,devtools", "--example", "dashboard"])
    if not args.offscreen_only:
        command([*cargo, "-p", "silvan", "--no-default-features", "--features", "macros,devtools,accessibility",
                 "--example", "editor_long_notes"])
    if desktop:
        command([*cargo, "-p", "silvan", "--features", "devtools,hot-reload", "--example", "editor_bench"])
        if not args.editor_only:
            command([*cargo, "-p", "silvan-winit", "--example", "desktop_probe"])
    # CARGO_TARGET_DIR and project cargo configuration may relocate the executables.
    target = json.loads(command(["cargo", "metadata", "--no-deps", "--format-version=1"], capture_output=True, text=True).stdout)["target_directory"]
    folder = Path(target) / "release/examples"
    suffix = ".exe" if os.name == "nt" else ""
    metrics = {}
    machine = {"cpu": cpu(), "os": platform.platform(), "architecture": platform.machine(),
               "rustc": command(["rustc", "--version"], capture_output=True, text=True).stdout.strip()}
    probes = []
    if render:
        metrics["gallery.binary_bytes"] = (folder / ("canvas_gallery" + suffix)).stat().st_size
        probes.append(("release_bench", []))
        probes.append(("dashboard", ["--bench"]))
        if not args.offscreen_only:
            probes.append(("desktop_probe", [args.backend]))
    surface_log = []
    for name, options in probes:
        result = command([str(folder / (name + suffix)), *options], capture_output=True, text=True, env=env, timeout=300)
        measured, meta, log = parse_probe(result.stdout)
        if metrics.keys() & measured.keys():
            raise ValueError("duplicate metric across release probes")
        metrics.update(measured)
        machine.update(meta)
        surface_log.extend(log)
    if probes and machine["backend"].lower() != args.backend:
        raise ValueError(f"requested {args.backend}, selected {machine['backend']}")
    if probes and (machine["dashboard_backend"].lower() != args.backend
                   or machine["dashboard_adapter"] != machine["adapter"]):
        raise ValueError("dashboard and release workloads must use the same backend and adapter")
    if args.reference and args.long_notes_only and machine["cpu"] != budgets["cpu"]:
        raise ValueError("long-note timing budgets require the documented reference CPU")
    if args.reference and render and (machine["backend"].lower(), machine["adapter"], machine["cpu"]) != (budgets["backend"], budgets["adapter"], budgets["cpu"]):
        raise ValueError("timing budgets require the documented reference machine")
    failures = evaluate(metrics, budgets, args.reference, not args.offscreen_only) if probes else []
    revision = args.revision or source_revision()
    report = {"utc": datetime.now(timezone.utc).isoformat(), "revision": revision, "machine": machine, "profile": "release",
              "timing_budgets_checked": args.reference, "desktop": desktop, "surface_log": surface_log,
              "workloads": "benchmarks/README.md", "metrics": metrics, "failures": failures}
    if not args.offscreen_only:
        notes, errors = measure_long_notes(folder / ("editor_long_notes" + suffix), budgets, args.reference)
        report["long_notes"] = notes
        failures.extend(errors)
        print("Long-note median p95 (us)", notes["median_p95_us"])
    if desktop:
        samples, errors = measure_edits(folder / ("editor_bench" + suffix), env, args.backend)
        report["editor_edits"] = samples
        failures.extend(errors)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    if args.long_notes_only:
        print(f"Long-note trials in {args.output}")
    else:
        print(f"{len(metrics)} release metrics and {len(report.get('editor_edits', []))} editor samples in {args.output}")
    for failure in failures:
        print(failure, file=sys.stderr)
    return int(bool(failures))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"))
    p.add_argument("--output", type=Path, default=ROOT / "target/benchmark.json")
    p.add_argument("--reference", action="store_true", help="also enforce reference-machine latency and size budgets")
    scope = p.add_mutually_exclusive_group()
    scope.add_argument("--offscreen-only", action="store_true", help="omit native window workloads")
    scope.add_argument("--editor-only", action="store_true", help="measure the two retained windows and long notes")
    scope.add_argument("--long-notes-only", action="store_true", help="CPU-only typing and navigation without a window")
    p.add_argument("--revision", help="source revision for a checkout without Git metadata")
    p.add_argument("--offline", action="store_true")
    try:
        args = p.parse_args()
        if not args.backend and not args.long_notes_only:
            p.error("--backend is required for GPU workloads")
        if args.editor_only and args.reference:
            p.error("--reference timing ceilings apply to the full or offscreen release suite")
        sys.exit(run(args))
    except subprocess.CalledProcessError as err:
        if err.stderr:
            print(err.stderr, file=sys.stderr)
        raise
