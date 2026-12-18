"""Verify a local candidate against HEAD, then run examples from a fresh source kit."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from package_release import (ROOT, source_bytes, source_files, verify_crate_files,
                             verify_document_links, verify_manifest, verify_versions)
from verify_assets import verify


def inspect(dist, revision, versions):
    kit = f"silvan-{versions['silvan']}-source.zip"
    wanted = {f"{name}-{v}.crate" for name, v in versions.items()} | {kit}
    sums = {}
    for line in (dist / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        digest, name = line.split()
        if name not in wanted or name in sums:
            raise ValueError(f"unexpected or repeated artifact {name}")
        if hashlib.sha256((dist / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"checksum mismatch for {name}")
        sums[name] = digest
    if wanted != sums.keys():
        raise ValueError(f"missing checksums for {wanted - sums.keys()}")
    for name in sorted(wanted - {kit}):
        archive = dist / name
        with tarfile.open(archive) as src:
            def read(file):
                return src.extractfile(f"{archive.stem}/{file}").read()

            vcs = json.loads(read(".cargo_vcs_info.json"))["git"]
            if vcs["sha1"] != revision or vcs.get("dirty"):
                raise ValueError(f"{name} does not match clean commit {revision}")
            verify_manifest(tomllib.loads(read("Cargo.toml").decode()), archive, versions)
            if read("LICENSE").replace(b"\r\n", b"\n") != (ROOT / "LICENSE").read_bytes().replace(b"\r\n", b"\n"):
                raise ValueError(f"invalid MIT notice in {name}")
    return dist / kit, sums


def check_source(src, prefix):
    expected = {prefix + "/" + name: path for name, path in source_files()}
    names = src.namelist()
    if len(names) != len(set(names)):
        raise ValueError("duplicate source-kit member")
    if expected.keys() != set(names):
        raise ValueError(f"source-kit inventory mismatch: {sorted(expected.keys() ^ set(names))}")
    for name, original in expected.items():
        if src.read(name) != source_bytes(original):
            raise ValueError(f"source mismatch for {name}")


def example(kit, name, *args, features=None, env=None):
    command = ["cargo", "run", "--locked", "-p", "silvan", "--example", name]
    if features:
        command += ["--no-default-features", "--features", features]
    return subprocess.run([*command, "--", *args], cwd=kit, env=env, check=True, timeout=600,
                          stdout=subprocess.PIPE, text=True).stdout


def check_workbench(kit, temp):
    session = temp / "session"
    features = "default,devtools,headless"
    def run(*args):
        return example(kit, "cad_workbench", *args, features=features)
    run("--smoke")
    run("--input-smoke")
    run("--recovery-smoke")
    log = run("--scenario", session)
    cycles = [line.split("\t") for line in log.splitlines() if line.startswith("cycle\t")]
    digest = "067b0b2c396a8559"
    if (len(cycles) != 2 or not log.splitlines()[-1].startswith("completed\t2\t")
            or any(row[1:7] != [str(i), "10000", digest, "4", "width", "[2,0]"]
                   or row[-1] != order for i, (row, order) in enumerate(zip(cycles, ["AB", "BA"]), 1))):
        raise ValueError("incomplete workbench replay or wrong saved state")
    image = temp / "plan.ppm"
    export = run("--export", session / "assembly.svnmodel", image)
    pixels = image.read_bytes()
    header = b"P6\n100 40\n255\n"
    if (not export.startswith(f"crop\t100x40\t2\t{digest}\t") or not pixels.startswith(header)
            or len(pixels) != len(header) + 12000 or pixels != (session / "assembly.ppm").read_bytes()):
        raise ValueError("workbench export differs from saved scenario")
    return dict(model=digest, close_orders=["AB", "BA"], crop_sha256=hashlib.sha256(pixels).hexdigest())


def verify_candidate(desktop, output):
    if subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=all"], cwd=ROOT):
        raise ValueError("candidate verification requires a clean checkout")
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd=ROOT))
    target = Path(meta["target_directory"])
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    versions = verify_versions(workspace, meta, tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8")))
    prefix = "silvan-" + versions["silvan"]
    archive, sums = inspect(target / "dist" / prefix, revision, versions)
    os.environ["CARGO_TARGET_DIR"] = str(target)
    checks = []
    details = {}
    with tempfile.TemporaryDirectory(dir=target) as temp:
        for name, version in versions.items():
            member = f"{name}-{version}"
            with tarfile.open(archive.parent / (member + ".crate")) as src:
                src.extractall(temp, filter="data")
            verify_crate_files(Path(temp) / member, name)
        checks.append("crate file lists and required assets")
    with tempfile.TemporaryDirectory(dir=target) as temp:
        kit = Path(temp) / prefix
        with zipfile.ZipFile(archive) as src:
            check_source(src, prefix)
            src.extractall(temp)
        verify(kit)
        verify_document_links(kit)
        checks.append("source, links and notices")
        if desktop:
            example(kit, "counter", "--smoke")
            example(kit, "viewport", "--smoke")
            example(kit, "gantt", env=dict(os.environ, SILVAN_GANTT_SMOKE="1"))
            checks.extend(["counter", "viewport", "gantt"])
            details["workbench"] = check_workbench(kit, Path(temp))
            checks.extend(["workbench edits, input and recovery", "both close orders", "workbench export"])
            if sys.platform == "win32":
                subprocess.run(["powershell", "-NoProfile", "-File", ROOT / "tests/tree_uia.ps1",
                                "-Executable", target / "debug/examples/viewport.exe"], cwd=kit,
                               check=True, timeout=100)
                checks.append("viewport tree via UI Automation")
        png = Path(temp) / "drawing.png"
        example(kit, "drafting_export", png, features="canvas,headless")
        if png.read_bytes()[:24] != bytes.fromhex("89504e470d0a1a0a0000000d49484452000002d000000190"):
            raise ValueError("expected 720 by 400 PNG")
        checks.append("drafting_export 720x400")
    report = dict(revision=revision, sha256=sums, verified=checks, **details)
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(revision, len(sums), "verified artifacts", checks)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", action="store_true", help="also launch the native examples")
    parser.add_argument("--output", type=Path)
    verify_candidate(**vars(parser.parse_args()))
