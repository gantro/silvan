"""One clean consumer build, then five single-template edits with a warm target."""
import argparse
import json
import os
import io
import zipfile
from pathlib import Path
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from consumer import ROOT, project, target_dir

sys.path.insert(0, str(ROOT / "benchmarks"))
from run import source_revision


def measure(revision=None):
    if revision:
        revision = subprocess.check_output(["git", "rev-parse", revision], text=True).strip()
    with tempfile.TemporaryDirectory(dir=target_dir()) as temp:
        target = Path(temp)
        with project(target, "build-probe", {"build-probe": "main.rs"}, ["macros"]) as work:
            if revision:
                kit = target / "library"
                blob = subprocess.check_output(["git", "archive", "--format=zip", revision,
                                                "Cargo.toml", "Cargo.lock", "crates", "assets"])
                with zipfile.ZipFile(io.BytesIO(blob)) as archive:
                    archive.extractall(kit)
                manifest = work / "Cargo.toml"
                manifest.write_text(manifest.read_text(encoding="utf-8").replace(
                    (ROOT / "crates/silvan").as_posix(), (kit / "crates/silvan").as_posix()), encoding="utf-8")
                (work / "Cargo.lock").write_bytes((kit / "Cargo.lock").read_bytes())
            (work / "main.rs").write_text("""
use silvan::prelude::*;
fn main() {
    let mut doc = Document::new();
    let root = doc.mount(html_file!("view.html"));
    println!("{}", doc.node(root).unwrap().attribute("id").unwrap());
}
""", encoding="utf-8")
            env = dict(os.environ, CARGO_TARGET_DIR=temp, CARGO_INCREMENTAL="1",
                       CARGO_BUILD_JOBS="4", CARGO_PROFILE_DEV_DEBUG="0")
            binary = target / "debug" / ("build-probe.exe" if os.name == "nt" else "build-probe")
            edits = []
            for i in range(6):
                key = f"version-{i}"
                (work / "view.html").write_text(f'<div id="{key}">Part</div>', encoding="utf-8")
                start = perf_counter_ns()
                log = subprocess.check_output(["cargo", "build", "--offline", "--message-format=json"],
                                              cwd=work, env=env, text=True)
                elapsed = perf_counter_ns() - start
                built = [m["target"]["name"] for m in map(json.loads, log.splitlines())
                         if m["reason"] == "compiler-artifact" and not m["fresh"]]
                if i and built != ["build-probe"]:
                    raise ValueError(f"unexpected rebuild {built}")
                if subprocess.check_output([binary], text=True).strip() != key:
                    raise ValueError("stale asset")
                edits.append(elapsed)
            return dict(revision=revision or source_revision(), clean_ns=edits[0], template_edits_ns=edits[1:],
                        binary_bytes=binary.stat().st_size, rebuilt=built, profile="dev debug=0, incremental, 4 jobs, macros only")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--revision", help="build the library from a local Git revision")
    args = parser.parse_args()
    path = args.output
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(measure(args.revision), indent=2) + "\n", encoding="utf-8")
