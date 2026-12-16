"""Collect or audit M8 application input traces. All hardware input is simulated."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess

from properties import ROOT, SOURCES, build
from collect import metadata
from freeze import sha
from validate import require

LOCALES = ("point", "comma")
PEN = re.compile(r"device Sample\(Pen\(PenSample \{ id: 33, phase: (Down|Move), "
                 r"position: \[([\d.]+), ([\d.]+)\], pressure: Some\(([\d.]+)\), "
                 r"tilt: \[Some\(0.0\), None\] \}\)\)")


def digest(lines):
    return hashlib.sha256("\n".join(lines).encode()).hexdigest()


def audit(report):
    require(report["profile"] == "release" and report["scale"] == 1
            and report["sizes"] == {"window": [1080, 660], "parts": 10000, "documents": 2}
            and report["source"] == "scripted" and len(report["runs"]) == 5,
            "unexpected input profile")
    for locale in LOCALES:
        lines = report["traces"][locale]
        require(all(run[locale] == digest(lines) for run in report["runs"]), "trace mismatch")
        for name, line in zip(("search", "rename", "width"), lines):
            fields = line.split()
            require(len(fields) == 6 and fields[:2] == ["ime", name] and
                    all(math.isfinite(float(n)) and float(n) > 0 for n in fields[2:]), "IME caret")
        require(lines[3] == "keyboard 1000 1002 1004 14.7 3 1 0" and
                lines[-1] == "devices 480 1 0 0 0", "wrong final model or input ownership")
        pen = [PEN.fullmatch(s) for s in lines if s.startswith("device Sample(Pen")]
        require(len(pen) == 481 and all(pen), "missing pen samples")
        for i, match in enumerate(pen):
            phase, x, y, p = match.groups()
            require(phase == ("Move" if i else "Down") and
                    abs(float(x) - float(pen[0][2]) - i) < 0.001 and y == pen[0][3]
                    and abs(float(p) - i/480) < 1e-6, "pen order or pressure")
        axes = [s for s in lines if s.startswith("axis ")]
        require(len(axes) == 8 and axes[0] == "axis Connected" and axes[-2] == "axis Disconnected"
                and lines[-3:] == ["axis Disconnected", "axis Motion([1.0, 1.0, 1.0, 1.0, 1.0, 1.0])",
                                   "devices 480 1 0 0 0"]
                and sum(s.startswith("device Motion") for s in lines) == 4, "wrong controller trace")
        for prefix, count in [("device Sample(Button", 2), ("device Transform", 3),
                              ("device Sample(Trackpad", 3), ("device Cancel", 3)]:
            require(sum(s.startswith(prefix) for s in lines) == count, "unexpected " + prefix)
    return {"processes": 10, "moves_per_stroke": 480, "ime_cases_per_run": 3,
            "extra_button_activations_per_run": 1, "history_depth": [1, 0],
            "document_revisions": [3, 0], "stuck_buttons": 0, "captures": 0, "extra_edits": 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "target/devices.json")
    parser.add_argument("--validate", type=Path)
    args = parser.parse_args()
    if args.validate:
        report = json.loads(args.validate.read_text(encoding="utf-8"))
        require(audit(report) == report["summary"], "unexpected summary")
    else:
        binary = build()
        report = metadata(["M8.input"], None, False, False)
        report.update(source="scripted", sizes={"window": [1080, 660], "parts": 10000, "documents": 2},
                      cache="fresh process, warm OS caches, deterministic correctness only",
                      display="logical, no presentation", traces={},
                      inputs={name: sha(ROOT / name) for name in (*SOURCES, "benchmarks/devices.py")},
                      columns={"ime": ["editor", "caret_x", "caret_y", "width", "height"],
                               "keyboard": ["part1", "part2", "part3", "mm", "revision", "undo", "redo"],
                               "devices": ["moves", "activations", "held", "capture", "extra_edits"]})
        for i in range(5):
            pair = {}
            for locale in LOCALES:
                cmd = [binary, "--input-replay", "--trace-input"]
                if locale == "comma":
                    cmd.append("--comma")
                lines = subprocess.check_output(cmd, cwd=ROOT, text=True, encoding="utf-8",
                                                timeout=120).splitlines()
                pair[locale] = digest(lines)
                report["traces"].setdefault(locale, lines)
            report["runs"].append(pair)
            print(f"Completed input replay {i+1}/5 in both locales", flush=True)
        report["summary"] = audit(report)
        args.output.parent.mkdir(exist_ok=True, parents=True)
        args.output.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(report["summary"]))


if __name__ == "__main__":
    main()
