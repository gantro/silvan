"""Measure the 0.5.0 combined substitute without modifying the checkout."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

from collect import archive_base, metadata, packages
from freeze import BASE, HERE, ROOT, check_fixture, sha
from validate import percentiles, require


def main(output, backend):
    check_fixture()
    target = ROOT/"target"
    src = HERE/"legacy_workbench.rs"
    producer = ROOT/"examples/cad_workbench/studio/boxes.rs"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        folder = Path(tmp)/"client"
        folder.mkdir()
        lib = Path(tmp)/"lib"
        with zipfile.ZipFile(archive_base(Path(tmp))) as z:
            z.extractall(lib)
        shutil.copyfile(src, folder/"main.rs")
        shutil.copyfile(lib/"Cargo.lock", folder/"Cargo.lock")
        shutil.copyfile(lib/"assets/fonts/InterVariable.ttf", folder/"InterVariable.ttf")
        shutil.copyfile(HERE/"boxes.wgsl", folder/"boxes.wgsl")
        shutil.copyfile(producer, folder/"boxes.rs")
        (folder/"Cargo.toml").write_text("""
[workspace]
[package]
name="legacy-workbench"
version="0.0.0"
edition="2024"
[[bin]]
name="legacy-workbench"
path="main.rs"
[dependencies]
silvan={path="../lib/crates/silvan", features=["headless","devtools"]}
""", encoding="utf8")
        subprocess.run(["cargo", "build", "--offline", "--release", "--target-dir", target],
                       cwd=folder, check=True)
        require(packages(folder/"Cargo.lock") <= packages(lib/"Cargo.lock"), "registry drift")
        binary = target/"release"/("legacy-workbench.exe" if os.name == "nt" else "legacy-workbench")
        log = subprocess.check_output([binary], text=True, env=dict(os.environ, WGPU_BACKEND=backend), timeout=600)
    report = metadata(["B7 substitute"], backend, True, False)
    rows = log.splitlines()
    tag, actual, adapter, nodes = rows.pop(0).split("\t")
    require(tag == "host" and actual.lower() == backend and int(nodes) >= 40000, "unexpected baseline host")
    report.update(revision=BASE, adapter=adapter, nodes=int(nodes), scale=[1,2], display="offscreen",
                  sizes={"logical":[1920,1080],"grid":10000,"boxes":10000,"properties":200},
                  inputs={p.name:sha(p) for p in (src, producer, HERE/"boxes.wgsl")},
                  cache="32 warmups per size, OS and driver caches retained",
                  columns=["scale","tick","cpu_ns","total_including_readback_ns","composition_ns"])
    report["runs"] = [list(map(int, r.removeprefix("sample\t").split("\t"))) for r in rows]
    require([r[:2] for r in report["runs"]] == [[s,i] for s in (1,2) for i in range(32,288)], "lost sample")
    report["ms"] = {str(s): percentiles([r[2] for r in report["runs"] if r[0] == s]) for s in (1,2)}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report)+"\n")
    print(report["ms"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--backend", required=True)
    args = parser.parse_args()
    main(args.output, args.backend)
