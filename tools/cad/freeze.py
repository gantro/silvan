"""Verify the 0.5.0 consumer inputs and resolved feature profiles without editing the workspace."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent / "baseline"))
from api import PROFILES, options

BASE = "9c0c4f160df67fb92289290dda8fa98b9893e5f7"
SNAPSHOT = HERE / "snapshot-0.5.0.json"
CLIENT = ("probe.rs", "contracts.rs")
BUDGET = "benchmarks/cad-budgets-v0.6.0.json"


def sha(path):
    content = path.read_bytes()
    if path.suffix not in {".ttf", ".png"}:
        content = content.replace(b"\r\n", b"\n")
    return hashlib.sha256(content).hexdigest()


def fixtures():
    paths = [HERE / src for src in CLIENT]
    paths += [ROOT / BUDGET, ROOT / "assets/fonts/InterVariable.ttf", ROOT / "assets/fonts/Inter-LICENSE"]
    return {p.relative_to(ROOT).as_posix(): sha(p) for p in paths}


def workbench():
    # Future B7 inputs are separate from the CPU and offscreen measurements.
    return {name: sha(HERE / name) for name in ("workbench.json", "boxes.wgsl")}


def check_fixture():
    expected = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    if expected["revision"] != BASE or fixtures() != expected["fixtures"]:
        raise ValueError("CAD client, font or expectations changed since the 0.5.0 freeze")
    if expected["workbench"] != workbench():
        raise ValueError("B7 mesh, shader or replay changed since the freeze")
    return expected


def graph(root, profile, target):
    # Explicit target makes a Linux or macOS checkout able to check the Windows graph.
    rows = subprocess.check_output([
        "cargo", "tree", "--locked", "--offline", "-p", "silvan", "--target", target,
        "--edges", "normal", "--prefix", "depth", "--no-dedupe",
        "--format", "{p}\t{f}", *options(profile),
    ], cwd=root, text=True, encoding="utf-8").splitlines()
    # Remove checkout paths, preserve dependency depth, features and host proc macros.
    rows = [re.sub(r" \([^)]*\)(?=\t)", "", row) for row in rows]
    return {"sha256": hashlib.sha256("\n".join(rows).encode()).hexdigest(),
            "silvan": sorted({row.lstrip("0123456789") for row in rows
                              if row.lstrip("0123456789").startswith("silvan")})}


def capture(root):
    target = "x86_64-pc-windows-msvc"
    paths = ["Cargo.toml", "Cargo.lock", "benchmarks/budgets.json", "tools/baseline/api-0.5.0.json"]
    paths += [p.relative_to(root).as_posix() for p in (root / "crates").glob("*/Cargo.toml")]
    paths += [p.relative_to(root).as_posix() for p in (root / "examples").rglob("*") if p.is_file()]
    return {"revision": BASE, "target": target, "fixtures": fixtures(), "workbench": workbench(),
            "source": {p: sha(root / p) for p in sorted(paths)},
            "profiles": {p: graph(root, p, target) for p in PROFILES}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="write a separate inventory for review")
    args = parser.parse_args()
    snapshot = capture(ROOT)
    if args.output:
        snapshot["revision"] = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        args.output.write_text(json.dumps(snapshot, indent=2) + "\n", encoding="utf-8")
    elif snapshot != check_fixture():
        raise SystemExit("0.5.0 inputs or feature graph differ. Use --output to inspect.")
    print(f"Captured {len(snapshot['source'])} source files, {len(snapshot['fixtures'])} inputs, "
          f"{len(snapshot['profiles'])} profiles for {snapshot['target']}")
