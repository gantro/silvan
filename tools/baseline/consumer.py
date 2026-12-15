"""Isolated 0.4.1 consumers. Never depend on a sibling behind the facade."""
from contextlib import contextmanager
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURES = HERE / "fixtures"


def target_dir():
    return Path(json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"],
        cwd=ROOT))["target_directory"])


def check_fixtures():
    expected = {}
    for line in (FIXTURES / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split("  ")
        expected[name] = digest
    actual = {p.relative_to(FIXTURES).as_posix():
              hashlib.sha256(p.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
              for p in FIXTURES.rglob("*") if p.is_file() and p.name != "SHA256SUMS"}
    if expected != actual:
        raise ValueError("frozen 0.4.1 consumer sources have changed")


def migrate_gantt(work):
    """Adapt only the temporary copy. Keep the original sources and their hashes intact."""
    folder = work / "examples/gantt"
    bar = folder / "bar.rs"
    old = bar.read_text(encoding="utf-8")
    call, = [line for line in old.splitlines() if ".with_custom_element(" in line]
    bar.write_text(old.replace(call, call + '.expect("empty custom leaf")'), encoding="utf-8")
    planner = folder / "planner.rs"
    old = planner.read_text(encoding="utf-8")
    for col in ["0", "_"]:
        for value, direction in [("true", "Ascending"), ("false", "Descending")]:
            old = old.replace(f"Some(({col}, {value}))", f"Some(({col}, silvan::SortDirection::{direction}))")
    planner.write_text(old, encoding="utf-8")


@contextmanager
def project(target, name, bins, features, *, alias="silvan", png=False):
    check_fixtures()
    target.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="silvan-baseline-", dir=target) as tmp:
        work = Path(tmp)
        shutil.copytree(FIXTURES, work, dirs_exist_ok=True)
        fonts = work / "assets/fonts"
        fonts.mkdir(parents=True)
        font = ROOT / "assets/fonts/InterVariable.ttf"
        shutil.copyfile(font, fonts / font.name)
        shutil.copyfile(font.with_name("Inter-LICENSE"), fonts / "Inter-LICENSE")
        shutil.copyfile(font, work / "tests/downstream_assets/font.ttf")
        shutil.copyfile(ROOT / "Cargo.lock", work / "Cargo.lock")
        manifest = (
            f'[workspace]\n[package]\nname = "{name}"\nversion = "0.0.0"\n'
            'edition = "2024"\nautobins = false\nautoexamples = false\nautotests = false\n'
            f'[dependencies]\n{alias} = {{ package = "silvan", '
            f'path = "{(ROOT / "crates/silvan").as_posix()}", default-features = false, '
            f'features = {json.dumps(features)} }}\n'
        )
        if png:
            manifest += 'png = "0.18.1"\n'
        if alias == "ui":
            manifest += '[features]\npixels = ["ui/headless"]\n'
        for binary, path in bins.items():
            manifest += f'[[bin]]\nname = "{binary}"\npath = "{path}"\n'
        (work / "Cargo.toml").write_text(manifest, encoding="utf-8")
        yield work


def cargo(work, *args, failure=None):
    # Cargo prunes unused packages on the first build in each isolated project.
    command = ["cargo", *args]
    if failure:
        command.append("--message-format=json")
    result = subprocess.run(command, cwd=work, text=True, stdout=subprocess.PIPE,
                            env={**os.environ, "CARGO_TARGET_DIR": str(work.parent)})
    if not failure:
        result.check_returncode()
        return result.stdout.strip()
    errors = []
    for line in result.stdout.splitlines():
        message = json.loads(line).get("message")
        if message and message["level"] == "error":
            errors.append(((message["code"] or {}).get("code"), message["message"]))
    code, *fragments = failure
    if (result.returncode == 0 or any(c != code for c, _ in errors)
            or not all(any(part in msg for _, msg in errors) for part in fragments)):
        raise AssertionError(f"expected {failure}, got {errors}")
    print(f"Expected {code}: {', '.join(fragments)}")
