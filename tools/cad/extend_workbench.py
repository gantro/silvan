"""Exercise the published guide as a package with exactly one direct dependency."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"tools"))
from package_release import source_kit, verify_document_links


def run():
    target = ROOT/"target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        folder = Path(tmp)
        archive = folder/"kit.zip"
        source_kit(archive, "kit")
        with zipfile.ZipFile(archive) as z:
            z.extractall(folder)
        kit = folder/"kit"
        verify_document_links(kit)
        client = folder/"consumer"
        client.mkdir()
        for path in ("examples/cad_workbench", "assets/fonts"):
            shutil.copytree(kit/path, client/path)
        for path in ("Cargo.lock", "benchmarks/desktop/heap.rs"):
            (client/path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(kit/path, client/path)
        (client/"Cargo.toml").write_text("""
[workspace]
[package]
name="guide-client"
version="0.0.0"
edition="2024"
autoexamples=false
[[bin]]
name="guide-client"
path="examples/cad_workbench/main.rs"
[features]
default=["accessibility", "devtools", "headless"]
accessibility=["silvan/accessibility"]
devtools=["silvan/devtools"]
headless=["silvan/headless"]
[dependencies]
silvan={path="../kit/crates/silvan"}
""", encoding="utf8")
        page = (kit/"docs/workbench.md").read_text(encoding="utf8")
        code, = re.findall(r'^\x60{3}rust\n(.*?)^\x60{3}$', page, flags=re.S | re.M)
        with (client/"examples/cad_workbench/main.rs").open("a", encoding="utf8") as out:
            out.write("\n"+code)
        for src in client.rglob("*.rs"):
            if re.search(r'\bsilvan_\w+::|\bsilvan::__', src.read_text(encoding="utf8")):
                raise ValueError(f"private import in {src}")
        env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true")
        for args in (["tree", "--depth", "1"], ["test", "--locked", "--release", "downstream_extension"]):
            subprocess.run(["cargo", *args], cwd=client, env=env, check=True)
        print("Guide client passed. Kit SHA256", hashlib.sha256(archive.read_bytes()).hexdigest())


if __name__ == "__main__":
    run()
