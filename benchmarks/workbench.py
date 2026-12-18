"""Collect the integrated CAD replay. Qualifying and reduced sessions are distinguished."""
import argparse
import gzip
import hashlib
import json
import math
import os
import subprocess
import sys
import tempfile
import threading
from collections import Counter
from pathlib import Path
from statistics import median

from cad import ROOT
from collect import metadata
from freeze import workbench
from properties import build
from validate import require, percentiles

KINDS = ("pan", "orbit", "drag", "burst")
FIELDS = ("revision tick first_ns latest_ns dispatch_ns redraw_ns submitted_ns presented_ns "
          "dispatch_work_ns draw_ns acquire_ns encode_ns submit_ns draws flush_ns projection_ns "
          "layout_update_ns paint_ns refresh_ns layouts painted semantic effects instance_bytes "
          "prepare_ns producer_ns composition_ns span_ns").split()
LIMITS = {"active": (8, None), "span": (10, None), "latency": (25, 40), "interval": (18.5, 33.5)}
COUNTS = ("windows documents render_targets access_adapters captures pickers rows effects handlers "
          "signal_subscriptions producer_bindings producer_targets").split()


def frames(kind, scale, log, seconds, fields=FIELDS):
    lines = log.splitlines()
    tag, size, factor, native, refresh, adapter, driver, backend = lines[0].split("\t")
    require(tag == "display" and json.loads(size) == [1920*scale, 1080*scale]
            and float(factor) == scale, "wrong physical size or render scale")
    idle = json.loads(lines[1].removeprefix("idle\t"))
    require(idle == [0, 0, 0], "idle submission")
    data = [json.loads(line.removeprefix("frame\t")) for line in lines[2:]]
    require(len(data) >= 2, "missing submissions")
    failures = []
    previous = None
    late = []
    samples = {name: [] for name in (*LIMITS, "callback", "acquire", "producer", "composition",
                                     "dispatch", "redraw", "encode", "submit", "first_age")}
    for i, row in enumerate(data):
        require(len(row) == len(fields) and all(type(n) is int and n >= 0 for n in row),
                "invalid frame or missing device timestamps")
        rev, tick, first, last, dispatch, draw, submitted, present, work, render, acquire = row[:11]
        expected = tick + 1 + (480*(tick//30+1) if kind == "burst" else 0)
        require(rev == expected and first <= last <= dispatch <= draw <= submitted <= present
                and render == submitted-draw and render >= acquire + row[11]+row[12]
                and row[13] > 0 and row[-2] > 0 and row[-1] >= row[-3]+row[-2]-1,
                f"invalid counters, clocks or revision on frame {i}")
        if previous:
            require(previous[0] < rev and previous[3] <= first and submitted > previous[6]
                    and present > previous[7], "reordered frames")
            interval = submitted-previous[6]
            samples["interval"].append(interval)
            samples["callback"].append(present-previous[7])
            if interval > 25_000_000:
                late.append(i)
        previous = row
        for name, n in dict(active=work+render-acquire, latency=submitted-last, span=row[-1],
                            producer=row[-3], composition=row[-2], first_age=submitted-first,
                            acquire=acquire, dispatch=work, redraw=render, encode=row[11], submit=row[12]).items():
            samples[name].append(n)
    total = seconds*(2040 if kind == "burst" else 120)
    require(previous[0] == total and previous[1] == seconds*120-1, "lost final input revision")
    require(previous[3] >= (seconds-1/120)*1e9-1000, "truncated schedule")
    times = {k: percentiles(v) for k, v in samples.items()}
    for key, limits in LIMITS.items():
        for p, limit in zip(("p95", "p99"), limits):
            if limit and times[key][p] > limit:
                failures.append(f"{key}.{p}")
    if len(late)/(len(data)-1) > .01:
        failures.append("late")
    elapsed = max(seconds*60, math.floor(previous[6]*60/1e9))
    if len(data) < .98*elapsed:
        failures.append("coverage")
    if refresh != "Some(60000)":
        failures.append("refresh")
    return dict(adapter=adapter, driver=driver, backend=backend, size=json.loads(size),
                scale=scale, native_scale=float(native), refresh_millihertz=refresh, kind=kind,
                idle=idle, intended=total, delivered=len(data), coalesced=total-len(data),
                refresh_periods=elapsed, final_revision=previous[0], late_indices=late,
                ms=times, failures=failures)


def model_hash(parts):
    data = f"silvan-plates-1 {parts//100} 4\n"
    for key in [1000, 1002, 1004]:
        data += f"{key} 1 14.7\n{key} 2 9\n"
    value = 0xcbf29ce484222325
    for b in data.encode():
        value = ((value ^ b)*0x100000001b3) % (1 << 64)
    return f"{value:016x}"


def redraw_summary(lines, cycles):
    """Replay host presentations and the exact boundaries of measured idle."""
    causes = Counter()
    frames = ended = waits = last = 0
    latest = None
    idle = awaiting_frame = False
    for row in lines:
        if row[0] != "redraw":
            continue
        (_, cycle, phase, now, count, start, presented, first, final, invalidated,
         requested, native, native_at) = row
        cycle, now, count = map(int, (cycle, now, count))
        require(0 <= int(start) <= int(presented) <= now and now >= last
                and all(0 <= int(t) <= now for t in (invalidated, requested, native_at)),
                "redraw timing")
        last = now
        require(cycle == (0 if frames == 0 else ended+1) and cycle <= cycles, "redraw cycle")
        require(first and final and native and (native != "-" or int(native_at) == 0),
                "missing redraw evidence")
        if phase == "present":
            require(not idle and first != "-" and (first == "native-paint" or final != "-"),
                    "idle presentation or missing cause")
            awaiting_frame = False
            frames += 1
            causes[first] += 1
            latest = start, presented
        elif phase in ("recovery-wait", "redraw-wait"):
            require(not idle and not awaiting_frame, "unexpected wait for presentation")
            require(phase == "recovery-wait" or first != "-", "missing pending redraw cause")
            awaiting_frame = True
            waits += phase == "recovery-wait"
        elif phase == "idle-begin":
            require(not idle and frames, "duplicate idle start")
            require(not awaiting_frame and first == "-", "pending redraw at idle start")
            idle = True
        elif phase == "idle-end":
            require(idle, "missing idle start")
            ended += 1
            idle = False
        else:
            raise ValueError(f"unexpected redraw phase {phase} at cycle {cycle}")
        require(count == frames, "unrecorded presentation")
        require((start, presented) == latest, "unrecorded presentation time")
    require(ended == cycles and not idle, "incomplete idle trace")
    return dict(idle_intervals=ended, presentations=frames, recovery_waits=waits,
                first_causes=dict(causes))


def endurance(log, cycles, *, backend=None, functional=False):
    lines = [s.split("\t") for s in log.splitlines()]
    require(lines[0][0] == "host" and lines[-1][:2] == ["completed", str(cycles)], "incomplete session")
    require(len(lines[0]) == 5 and (backend is None or lines[0][3].lower() == backend),
            "unexpected workbench backend")
    ms = int(lines[-1][2])
    runs = [r for r in lines if r[0] == "cycle"]
    require(len(runs) == cycles, "missing cycle")
    recoveries = []
    for i, (_, n, size, digest, rev, focus, depth, recovery, order) in enumerate(runs, 1):
        parts = 100_000 if i % 10 == 0 else 10_000
        require(int(n) == i and int(size) == parts and digest == model_hash(parts) and rev == "4"
                and focus == "width" and depth == "[2,0]" and order == ("AB" if i%2 else "BA"),
                f"bad state after cycle {i}")
        require((int(recovery) > 0) == (i == 1 or i % 20 == 0), f"bad recovery at cycle {i}")
        if int(recovery):
            recoveries.append(int(recovery))
    require(len(recoveries) == 1+cycles//20, "missing device recovery")
    points = [r for r in lines if r[0] == "checkpoint"]
    require([int(r[1]) for r in points] == sorted(set(range(50, cycles+1, 50)) | {cycles}),
            "checkpoint sequence")
    counts = json.loads(points[0][2])
    require(counts[:6] == [1,1,1,1,0,0] and counts[6] == 2 and counts[7] > 0 and
            counts[9] > 0 and counts[10:] == [0,0] and
            all(json.loads(p[2]) == counts for p in points), "resource retention")
    growth = {}
    failed = []
    diagnostics = {}
    for name, col, high, trend in (("heap", 3, 8, 2), ("gpu", 6, 32, 8)):
        values = [int(p[col]) for p in points]
        # wgpu 31 has no allocator report on Metal or GLES. The workbench
        # emits -1 for None. Never turn a missing sample into zero growth.
        if (name == "gpu" and functional and backend in ("metal", "gl")
                and all(v == -1 for v in values)):
            diagnostics["unavailable"] = ["gpu"]
            continue
        if min(values) < 0:
            failed.append(f"{name} unavailable")
            continue
        peak = max(values)-values[0]
        delta = median(values[-5:])-median(values[:5]) if len(points) >= 10 else None
        growth[name] = dict(max_extra_bytes=peak, median_growth_bytes=delta)
        if peak > high*2**20 or (delta is not None and delta > trend*2**20):
            failed.append(name)
    # Archived sessions predate per-presentation diagnostics.
    if any(r[0] == "redraw" for r in lines):
        diagnostics["redraw"] = redraw_summary(lines, cycles)
    if any(len(p) > 10 for p in points):
        require(all(len(p) == 11 for p in points), "incomplete Windows counters")
        native = [dict(working_set=int(p[9]), **json.loads(p[10])) for p in points]
        required = {"working_set", "private_ws", "private_commit", "handles", "gdi", "user"}
        keys = set(native[0])
        require(keys in (required, required | {"mutex", "section", "mapped"})
                and all(r.keys() == keys for r in native), "incomplete Windows counters")
        summary = {}
        for key in native[0]:
            values = [r[key] for r in native]
            require(all(isinstance(x, int) and x >= 0 for x in values), "invalid Windows counters")
            summary[key] = dict(low=min(values), high=max(values), first=values[0], last=values[-1],
                                median_change=median(values[-5:])-median(values[:5])
                                if len(values) >= 10 else None)
        diagnostics["windows"] = summary
    return dict(**diagnostics, cycles=cycles, elapsed_ms=ms, device_recoveries=len(recoveries),
                recovery_ms=percentiles(recoveries), counts=dict(zip(COUNTS, counts, strict=True)),
                growth=growth, failures=failed, full_duration=cycles >= 1000 and ms >= 28_800_000)


def write(path, result):
    path.write_text(json.dumps(result, indent=2, allow_nan=False)+"\n", encoding="utf-8")


def process_counters(process):
    if os.name == "nt":
        from windows_counters import sample
        ws, extra = sample(process)
        return f"{ws}\t{json.dumps(extra, sort_keys=True)}"
    elif sys.platform.startswith("linux"):
        path = Path(f"/proc/{process.pid}/statm")
        if path.exists():
            return str(int(path.read_text().split()[1])*os.sysconf("SC_PAGE_SIZE"))
    return "None"


def capture(binary, args, output, timeout, status=0):
    print("Running", *args, flush=True)
    # Only stdout carries the trace protocol. Inherit stderr so driver
    # warnings and panic diagnostics remain visible in the job log.
    with output.open("wb") as log, subprocess.Popen(
            [binary, *args], cwd=ROOT, stdout=subprocess.PIPE) as proc:
        timer = threading.Timer(timeout, proc.kill)
        timer.start()
        prompt = None
        try:
            for line in proc.stdout:
                if args[0] == "--monitor-walk" and line.startswith(b"Move Assembly A") and prompt != line:
                    prompt = line
                    print(line.decode().strip(), flush=True)
                if line.startswith(b"checkpoint\t"):
                    line = line.rstrip() + b"\t" + process_counters(proc).encode() + b"\n"
                log.write(line)
                if line.startswith((b"checkpoint", b"cycle", b"redraw")):
                    log.flush()
            proc.wait()
        finally:
            timer.cancel()
    require(proc.returncode == status, f"exit {proc.returncode}, see {output}")
    return output.read_text(encoding="utf-8")


def measure_frames(binary, dest, report, seconds, repeats):
    report.update(columns=FIELDS, trials=[], fixture=workbench(), seconds=seconds, warmup=32, repeats=repeats,
                  presentation="FIFO, two frames in flight, borderless scripted scale",
                  cache="Fresh process each trace, OS and driver caches retained")
    for trial in range(repeats):
        for scale in (1, 2):
            for kind in KINDS:
                name = f"{kind}-{scale}-{trial+1}.txt.gz"
                path = dest / name
                raw = path.with_suffix("")
                log = capture(binary, ["--frames", kind, str(scale), str(seconds)], raw, seconds+90)
                path.write_bytes(gzip.compress(log.encode(), mtime=0))
                raw.unlink()
                row = frames(kind, scale, log, seconds)
                require(row["backend"].lower() == report["backend"], "adapter mismatch")
                report["trials"].append(dict(file=name, **row))
                write(dest / "frames.json", report)
    report["summary"] = summarize(report)
    write(dest / "frames.json", report)


def summarize(report):
    repeats = report["repeats"]
    rows = report["trials"]
    require(repeats in (1, 5) and len(rows) == 8*repeats and report["seconds"] == 60,
            "incomplete series")
    failures = []
    cases = {}
    for scale in (1, 2):
        for kind in KINDS:
            name = f"{kind}.{scale}"
            group = [r for r in rows if r["kind"] == kind and r["scale"] == scale]
            require(len(group) == repeats, "wrong group size")
            for check in ("coverage", "refresh", "late"):
                if any(check in r["failures"] for r in group):
                    failures.append(f"{name}.{check}")
            cases[name] = {}
            for metric in group[0]["ms"]:
                summary = {}
                for index, key in enumerate(("p50", "p95", "p99")):
                    values = [r["ms"][metric][key] for r in group]
                    summary[key] = dict(median=median(values), low=min(values), high=max(values))
                    if index and metric in LIMITS and (limit := LIMITS[metric][index-1]):
                        passes = sum(v <= limit for v in values)
                        summary[key]["passes"] = passes
                        if median(values) > limit or passes*5 < repeats*4:
                            failures.append(f"{name}.{metric}.{key}")
                cases[name][metric] = summary
    return dict(full_sampling=repeats == 5, cases=cases, failures=failures)


def resize(log, walk, three_displays=False):
    rows = [line.split("\t") for line in log.splitlines() if line.startswith("resize\t")]
    require(len(rows) == 4 and log.splitlines()[-1] == "resize-idle\t[0, 0]", "missing resize or idle")
    route = [1, 1.5, 2, 1] if three_displays else [1.5, 1, 1, 1.5]
    samples = []
    for i, (_, size, pixels, factor, elapsed, hit, monitor) in enumerate(rows):
        logical = [[1100, 720], [1160, 760], [1140, 740], [1100, 720]][i]
        scale = float(factor)
        require(math.isfinite(scale) and scale > 0 and (not walk or scale == route[i]),
                "wrong native scale")
        physical = [math.floor(s*scale+0.5) for s in logical]
        require(json.loads(size) == logical and json.loads(pixels) == physical
                and hit == "1000" and int(elapsed) > 0, "resize or pointer mismatch")
        samples.append(dict(logical=logical, physical=physical, scale=scale, monitor=monitor,
                            request_to_present_ns=int(elapsed)))
    if walk:
        monitors = [s["monitor"] for s in samples]
        require(all(m.startswith("Some(") and m.endswith(")") and m[5:-1].isdigit() for m in monitors)
                and monitors[0] == monitors[-1] and len(set(monitors)) == len(set(route))
                and (three_displays or monitors[1] == monitors[2]),
                "expected distinct physical displays and a return to the starting display")
    return samples


def functional_run(report):
    """Hosted functional runs have no Windows startup timing requirement."""
    return (not report["reference"] and "--full" not in report["command"]
            and report["backend"] in ("metal", "gl", "vulkan"))


def launch_status(report, launches):
    require(len(launches) == 10 and all(type(n) is int and n > 0 for n in launches),
            "invalid launch measurements")
    if functional_run(report):
        return None
    return median(launches) <= 1.5e9 and max(launches) <= 2.5e9


def audit(dest):
    require(any((dest/(name+".json")).is_file()
                for name in ("frames", "lifecycle", "resize", "monitor-walk")), "no evidence")
    for name in ("resize", "monitor-walk"):
        if (dest/(name+".json")).exists():
            record = json.loads((dest/(name+".json")).read_text())
            walk = name == "monitor-walk"
            # Walk reports predating the two-display acceptance used three displays.
            count = record.get("displays", 3) if walk else 1
            require(not walk or count in (2, 3), "unsupported monitor count")
            require(record["samples"] == resize((dest/(name+".txt")).read_text(), walk, count == 3),
                    "altered resize report")
    if (dest/"frames.json").exists():
        r = json.loads((dest/"frames.json").read_text())
        require(r["columns"] in (FIELDS, FIELDS[:24]+FIELDS[-3:]) and r["fixture"] == workbench(), "wrong fixture")
        seen = set()
        for t in r["trials"]:
            name = t["file"]
            require(name not in seen and name == Path(name).name, "duplicate or invalid file")
            seen.add(name)
            raw = gzip.decompress((dest/name).read_bytes()).decode()
            require(dict(file=name, **frames(t["kind"], t["scale"], raw, r["seconds"], r["columns"])) == t, "altered trace")
        require(len(seen) > 0 and len(seen)%8 == 0 and all(
            sum(t["kind"] == k and t["scale"] == s for t in r["trials"]) == len(seen)//8
            for k in KINDS for s in [1,2]), "missing frame traces")
        if "repeats" in r:
            require(r.get("summary") == summarize(r), "altered or incomplete series")
    if (dest/"lifecycle.json").exists():
        r = json.loads((dest/"lifecycle.json").read_text())
        for case in ["scenario", "endurance"]:
            require(case in r, f"incomplete lifecycle report, inspect {case}.txt")
            raw = (dest/(case+".txt")).read_text(encoding="utf8")
            measured = endurance(raw, r[case]["cycles"], backend=r["backend"], functional=functional_run(r))
            require(measured == r[case], "altered checkpoint")
        snapshot = (dest/"recovery.model").read_bytes().replace(b"\r\n", b"\n")
        value = 0xcbf29ce484222325
        for b in snapshot:
            value = ((value ^ b)*0x100000001b3) % (1 << 64)
        require(r["recovered"] == model_hash(10000) == f"{value:016x}" and
                (dest/"recovery.txt").read_text().strip() == f"recovered\t{value:016x}\t4\twidth\t[0,0]",
                "recovery snapshot")
        require((dest/"fatal.txt").read_text().strip() == f"snapshot\t{value:016x}\t4", "failed writer")
        pixels = (dest/"crop.ppm").read_bytes()
        header = b"P6\n100 40\n255\n"
        require((dest/"export.txt").read_text().strip().lower() ==
                f"crop\t100x40\t2\t{value:016x}\t{r['backend']}" and pixels.startswith(header)
                and len(pixels) == len(header)+100*40*3
                and hashlib.sha256(pixels).hexdigest() == r["crop_sha256"], "changed export")
        require(r["launch_ok"] is launch_status(r, r["launch_ns"]), "launch measurements")
    print("Recomputed raw measurements", dest)


def integrated(binary, dest, report, cycles, seconds):
    with tempfile.TemporaryDirectory(dir=dest) as temp:
        root = Path(temp)
        snapshot = root/"recovery.model"
        capture(binary, ["--fatal", snapshot], dest/"fatal.txt", 20, 86)
        before = snapshot.read_bytes()
        (dest/"recovery.model").write_bytes(before)
        result = capture(binary, ["--recover", snapshot], dest/"recovery.txt", 30)
        require(snapshot.read_bytes() == before and result.strip() ==
                f"recovered\t{model_hash(10000)}\t4\twidth\t[0,0]", "fatal recovery")
        report["recovered"] = model_hash(10000)
        capture(binary, ["--export", snapshot, dest/"crop.ppm"], dest/"export.txt", 30)
        report["crop_sha256"] = hashlib.sha256((dest/"crop.ppm").read_bytes()).hexdigest()
        report["binary_bytes"] = Path(binary).stat().st_size
        launches = []
        for i in range(10):
            log = capture(binary, ["--launch"], root/f"launch{i}.txt", 60)
            event, elapsed = log.strip().split("\t")
            require(event == "launch_ns", "unexpected launch record")
            launches.append(int(elapsed))
        report.update(launch_ns=launches, launch_ok=launch_status(report, launches))
        for name, count, wait in [("scenario", 2, 0), ("endurance", cycles, seconds)]:
            args = ["--"+name, root/name]
            if name == "endurance":
                args.extend([str(count), str(wait)])
            raw = capture(binary, args, dest/(name+".txt"), wait+max(120, count*5))
            report[name] = endurance(raw, count, backend=report["backend"], functional=functional_run(report))
            require("redraw" in report[name], "missing redraw instrumentation")
            print(report[name], flush=True)
            write(dest/"lifecycle.json", report)


def suite(args):
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    if args.validate:
        audit(dest)
        return 0
    os.environ["WGPU_BACKEND"] = args.backend
    os.environ["CARGO_NET_OFFLINE"] = "true"
    flags = ["--reference"] if args.reference else []
    backend = ["--backend", args.backend]
    display = ["--display", args.display]
    cases = {
        "update": backend, "assembly": backend+flags, "geometry": backend+flags,
        "live_views": backend+display+flags, "commands": display+flags,
        "docking": backend+display+flags, "properties": display+flags, "devices": [],
        "run": backend+flags+["--offline"], "legacy": ["--desktop", "--runs", "5"],
        "substitute": backend, "build": [], "build-050": ["--revision", "9c0c4f1"],
        "cad": backend+flags+["--paired"],
    }
    failures = []
    if args.only in (None, "controls"):
        for case, options in cases.items():
            script = {"legacy":"tools/baseline/replay.py", "substitute":"tools/cad/legacy_workbench.py",
                      "build":"tools/baseline/build_cost.py", "build-050":"tools/baseline/build_cost.py"
                      }.get(case, f"benchmarks/{case}.py")
            output = [] if case.startswith("build") else ["--output"]
            cmd = [sys.executable, script, *options, *output, str(dest/(case+".json"))]
            print("Running", case, flush=True)
            result = subprocess.run(cmd, cwd=ROOT)
            if result.returncode:
                failures.append(case)
            write(dest/"controls.json", {"completed_through":case,"nonzero":failures})
    if args.only != "controls":
        binary = build()

        def info(case):
            m = metadata([case], args.backend, False, args.reference)
            for key in ("runs", "sizes", "columns", "scale"):
                m.pop(key)
            return dict(m, display=args.display, seed=1536, executable_sha256=hashlib.sha256(
                Path(binary).read_bytes()).hexdigest(), cache="new processes, warm OS and driver caches")

        if args.only in (None, "frames"):
            report = info("B7")
            measure_frames(binary, dest, report, 60, 5 if args.full else 1)
            if report["summary"]["failures"]:
                failures.append("frames")
        if args.only in (None, "resize", "monitor-walk"):
            walk = args.only == "monitor-walk"
            name = "monitor-walk" if walk else "resize"
            command = ["--"+name]
            if walk:
                if args.three_displays:
                    command.append("--three-displays")
                print("Follow each prompt, then leave both windows idle for ten seconds.", flush=True)
            log = capture(binary, command, dest/(name+".txt"), 600 if walk else 45)
            report = dict(info(name), samples=resize(log, walk, args.three_displays))
            if walk:
                report["displays"] = 3 if args.three_displays else 2
            write(dest/(name+".json"), report)
        if args.only in (None, "lifecycle"):
            report = info("B8")
            integrated(binary, dest, report, args.cycles, 28800 if args.full else 0)
            if (report["launch_ok"] is False or report["scenario"]["failures"] or report["endurance"]["failures"]
                    or (args.full and not report["endurance"]["full_duration"])):
                failures.append("lifecycle")
    print("Nonzero checks", failures, "Full sampling requested", args.full)
    return int(bool(failures))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=("controls", "frames", "resize", "monitor-walk", "lifecycle"))
    parser.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"), default="dx12")
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--three-displays", action="store_true",
                        help="use the extended 1x, 1.5x, 2x, 1x monitor route")
    parser.add_argument("--full", action="store_true", help="five B7 series and eight hours of B8")
    parser.add_argument("--cycles", type=int, default=1000)
    parser.add_argument("--display", default="unreported")
    parser.add_argument("--output", type=Path, default=ROOT/"target/m9")
    parser.add_argument("--validate", action="store_true")
    options = parser.parse_args()
    if options.three_displays and options.only != "monitor-walk":
        parser.error("--three-displays requires --only monitor-walk")
    if options.reference and (options.backend != "dx12" or options.display == "unreported"):
        parser.error("Reference measurements need DX12 and a display description")
    if options.full and options.cycles < 1000:
        parser.error("Full sessions require at least 1000 cycles")
    sys.exit(suite(options))
