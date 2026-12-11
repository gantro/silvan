"""Compile and exercise the public table API from an independent Cargo workspace."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def verify():
    build = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    build.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=build, prefix="table-consumer-") as tmp:
        crate = Path(tmp)
        (crate / "src").mkdir()
        (crate / "src/main.rs").write_text("fn main() {}\n", encoding="utf-8")
        (crate / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname = "table-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
            '[[test]]\nname = "table"\n'
            f'path = "{(ROOT / "tests/virtual_table.rs").as_posix()}"\n'
            '[dependencies]\n'
            f'silvan = {{ path = "{(ROOT / "crates/silvan").as_posix()}", default-features = false, '
            'features = ["macros", "accessibility"] }\n', encoding="utf-8")
        shutil.copyfile(ROOT / "Cargo.lock", crate / "Cargo.lock")
        env = {**os.environ, "CARGO_TARGET_DIR": str(build)}
        subprocess.run(["cargo", "test", "--test", "table"], cwd=crate, env=env, check=True)
        shutil.copyfile(ROOT / "tests/downstream_table/wrong_cell_props.rs", crate / "src/main.rs")
        bad = subprocess.run(["cargo", "check", "--locked", "--bin", "table-consumer"],
                             cwd=crate, env=env, capture_output=True, text=True)
        if not (bad.returncode and "error[E0308]" in bad.stderr
                and re.search(r"expected .u8., found .&str.", bad.stderr)):
            raise AssertionError(f"expected an incorrect property type diagnostic\n{bad.stderr}")
        print("Verified downstream table navigation and the incorrect property type diagnostic.")


if __name__ == "__main__":
    verify()
