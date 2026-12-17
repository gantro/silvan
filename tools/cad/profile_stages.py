"""Attribute B9 list waits and canvas preparation in temporary instrumented copies."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

from collect import archive_base, source_revision
from freeze import BASE, ROOT
from validate import require


def instrument(path):
    # Use the release fixtures verbatim except for timestamps and sample counts.
    main = path / "benchmarks/suite/main.rs"
    canvas = main.with_name("rendering.rs")
    for file in (main, canvas):
        require(file.read_text() == (ROOT / file.relative_to(path)).read_text(), "fixture drift")
    src = main.read_text().split('    list(\n        "p1_list",')[0]
    src += '    rendering::canvas()?;\n    Ok(())\n}\n'
    src = src.replace('    for _ in 0..32 {\n        let start = Instant::now();\n        view.handle',
                      '    let mut trace = Vec::with_capacity(288);\n    for _ in 0..288 {\n'
                      '        let start = Instant::now();\n        view.handle')
    src = src.replace("        frames.push(ms(start));", """        frames.push(ms(start));
        let r = gpu.last_readback().unwrap();
        trace.push([r.submit.as_nanos(), r.map_request.as_nanos(), r.wait.as_nanos(),
                    r.map_finish.as_nanos(), start.elapsed().as_nanos()]);""")
    src = src.replace('    metric(&format!("{name}.scroll_readback_p95_ms")',
                      '    println!("list\\t{trace:?}");\n    metric(&format!("{name}.scroll_readback_p95_ms")')
    main.write_text(src, encoding="utf8")
    src = canvas.read_text().replace("    for frame in 0..16 {",
                                    "    let mut trace = Vec::with_capacity(288);\n    for frame in 0..288 {")
    src = src.replace("        gpu.set_scene(&c.display_list(CLEAR))?;", """        let paths = start.elapsed().as_nanos();
        let scene = c.display_list(CLEAR);
        let display = start.elapsed().as_nanos();
        gpu.set_scene(&scene)?;
        drop(scene);
        let total = start.elapsed().as_nanos();
        trace.push([paths, display - paths, total - display, total]);""")
    src = src.replace('    metric("canvas.prepare_p95_ms"', '    println!("canvas\\t{trace:?}");\n    metric("canvas.prepare_p95_ms"')
    canvas.write_text(src, encoding="utf8")


def run(folder):
    controls = {k: json.loads((folder / f"{k}-1.json").read_text()) for k in ("base", "current")}
    require(controls["base"]["revision"] == BASE and
            controls["current"]["revision"] == source_revision(), "different source")
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as work:
        tmp = Path(work)
        env = dict(os.environ, WGPU_BACKEND="dx12")
        binaries = {}
        for tag in controls:
            path = tmp / tag
            path.mkdir()
            if tag == "base":
                with zipfile.ZipFile(archive_base(path)) as kit:
                    kit.extractall(path)
            else:
                for name in ("Cargo.toml", "Cargo.lock"):
                    shutil.copyfile(ROOT / name, path / name)
                for name in ("crates", "assets", "examples", "benchmarks/suite"):
                    shutil.copytree(ROOT / name, path / name)
            instrument(path)
            subprocess.run(["cargo", "build", "--locked", "--offline", "--release", "-p", "silvan",
                            "--features", "headless", "--example", "release_bench"],
                           cwd=path, env=dict(env, CARGO_TARGET_DIR=str(path / "target")), check=True)
            suffix = ".exe" if os.name == "nt" else ""
            binaries[tag] = path / "target/release/examples" / ("release_bench" + suffix)
        runs = []
        report = dict(utc=datetime.now(timezone.utc).isoformat(), machine=controls["current"]["machine"],
                      revisions={k: v["revision"] for k, v in controls.items()},
                      sha256={k: hashlib.sha256(p.read_bytes()).hexdigest() for k, p in binaries.items()},
                      profile="release, defaults + headless, profiled offscreen DX12 at 1x",
                      cache="fresh processes, 32 warmup and 256 measured rows, warm driver cache",
                      columns_ns=dict(list=["submit", "map_request", "wait", "map_finish", "frame"],
                                      canvas=["paths", "display_list", "set_scene_and_drop", "prepare"]),
                      warmup=32, runs=runs)
        for i in range(5):
            print("Stage pair", i+1, flush=True)
            for k in (("base", "current") if i % 2 else ("current", "base")):
                output = subprocess.check_output([binaries[k]], cwd=ROOT, env=env, text=True, timeout=120)
                samples = {t: json.loads(v) for t, v in (s.split("\t", 1) for s in output.splitlines()
                                                         if s.startswith(("canvas\t", "list\t")))}
                require("meta\tbackend\tDx12" in output and
                        "meta\tadapter\t" + report["machine"]["adapter"] in output and
                        all(len(samples[n]) == 288 for n in report["columns_ns"]), "missing DX12 samples")
                runs.append(dict(version=k, **samples))
                (folder / "stages.json").write_text(json.dumps(report, separators=(",", ":"))+"\n",
                                                    encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="B9 release pair directory")
    run(parser.parse_args().folder.resolve())
