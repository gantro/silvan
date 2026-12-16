"""Diagnostic follow-up for the short M0 flush and exact-pick samples."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
from statistics import median
import subprocess
import tempfile
import zipfile

from collect import archive_base, metadata, parse
from freeze import BASE, HERE, ROOT, capture, check_fixture, sha
from consumer import cargo, project, target_dir


def build(target, source, profiled, output):
    features = ["default", "headless"] + (["devtools"] if profiled else [])
    name = "cad-controls"
    with project(target, name, {name: "probe.rs"}, features) as work:
        manifest = work / "Cargo.toml"
        manifest.write_text(manifest.read_text(encoding="utf-8").replace(
            (ROOT / "crates/silvan").as_posix(), (source / "crates/silvan").as_posix()), encoding="utf-8")
        shutil.copyfile(source / "Cargo.lock", work / "Cargo.lock")
        shutil.copyfile(HERE / "contracts.rs", work / "contracts.rs")
        # Extend only the temporary copy. Keep exactly the same timer boundaries.
        code = (HERE / "probe.rs").read_text(encoding="utf-8")
        code = code.replace("panes(1_000);", "").replace("panes(10_000);", "")
        code = code.replace("0..4 {", "0..32 {").replace("[0., 3.]", "[0.]")
        code = code.replace('flush.{hidden}"), 16,', 'flush.{hidden}"), 256,')
        code = code.replace('{shape}.{tol}"), 64,', '{shape}.{tol}"), 256,')
        if not profiled:
            code = code.replace("Color, Counter,", "Color,")
            code = re.sub(r"const WORK:.*?\];", "const WORK: [u64; 5] = [0; 5];", code, flags=re.S)
            code = code.replace("WORK.map(Counter::read)", "WORK").replace("WORK[i].read()", "WORK[i]")
        (work / "probe.rs").write_text(code, encoding="utf-8")
        cargo(work, "build", "--offline", "--release")
        binary = target / "release" / (name + (".exe" if os.name == "nt" else ""))
        shutil.copy2(binary, output)


def measure(binary):
    samples = {}
    for case in ("panes", "pick"):
        data = subprocess.check_output([binary, case], text=True, encoding="utf-8", timeout=120)
        for key, rows in parse(data)["samples"].items():
            if key == "pan.0":
                continue
            for i, row in enumerate(rows):
                expected = 1 + i % 2 if key == "flush.0" else (i * 7919 + 23) % 10000
                if row[:2] != [expected, expected] or sum(row[2:5]) <= 0:
                    raise ValueError((key, i, row))
            samples[key] = [row[2:4] for row in rows]
    if {k: len(v) for k, v in samples.items()} != dict.fromkeys(("flush.0", "circle.0", "square.0"), 256):
        raise ValueError("unexpected control samples")
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    target = target_dir()
    report = metadata(["panes", "pick"], None, False, False)
    report.update(baseline=BASE, script_sha256=sha(Path(__file__)),
                  cache="fresh process per case, 32 warmups per series, OS caches retained",
                  columns=["action_ns", "flush_ns"], features=["default", "headless", "devtools if profiled"])
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        base = Path(tmp) / "base"
        with zipfile.ZipFile(archive_base(Path(tmp))) as archive:
            archive.extractall(base)
        if capture(base) != check_fixture():
            raise ValueError("baseline drift")
        jobs = {}
        for profile in ["profiled", "normal"]:
            for label, src in [("base", base), ("current", ROOT)]:
                name = f"{profile}_{label}"
                jobs[name] = Path(tmp) / (name + (".exe" if os.name == "nt" else ""))
                build(target, src, profile == "profiled", jobs[name])
        for i in range(5):
            report["runs"].append({k: measure(jobs[k]) for k in (reversed(jobs) if i % 2 else jobs)})
    for k in jobs:
        for case in report["runs"][0][k]:
            p95 = [sorted(map(sum, run[k][case]))[243] for run in report["runs"]]
            print(k, case, "p95 ns", p95, "median", median(p95))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
