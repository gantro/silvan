"""Build the published first-window instructions in a fresh directory outside the kit."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile


def verify(source, windows):
    with tempfile.TemporaryDirectory(prefix="silvan-quickstart-") as temp:
        root = Path(temp)
        with zipfile.ZipFile(source) as archive:
            archive.extractall(root)
        kit, = root.glob("silvan-*")
        guide = (kit / "docs/getting-started.md").read_text(encoding="utf-8")
        dependency, = re.findall(r"```toml\n(.*?)```", guide, re.S)
        program, = re.findall(r"```rust\n(.*?)```", guide, re.S)
        subprocess.run(["cargo", "new", "--bin", "first-window"], check=True, cwd=root)
        app = root / "first-window"
        with (app / "Cargo.toml").open("a", encoding="utf-8") as manifest:
            manifest.write(dependency)
        (app / "src/main.rs").write_text(program, encoding="utf-8")
        subprocess.run(["cargo", "build"], cwd=app, check=True)
        if windows:
            target = Path(os.environ.get("CARGO_TARGET_DIR", app / "target")).resolve()
            script = Path(__file__).with_name("quickstart_uia.ps1").resolve()
            subprocess.run(["powershell", "-NoProfile", "-File", script,
                            target / "debug/first-window.exe"], cwd=app, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--windows", action="store_true", help="exercise the button via UI Automation")
    verify(**vars(parser.parse_args()))
