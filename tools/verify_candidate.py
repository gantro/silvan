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

from package_release import ROOT, verify_document_links, verify_manifest, verify_versions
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


def example(kit, name, *args, features=None, env=None):
    command = ["cargo", "run", "--locked", "-p", "silvan", "--example", name]
    if features:
        command += ["--no-default-features", "--features", features]
    subprocess.run([*command, "--", *args], cwd=kit, env=env, check=True, timeout=600)


def verify_candidate(desktop, output):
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
    with tempfile.TemporaryDirectory(dir=target) as temp:
        kit = Path(temp) / prefix
        with zipfile.ZipFile(archive) as src:
            for name in src.namelist():
                if not name.startswith(prefix + "/") or not (Path(temp) / name).resolve().is_relative_to(kit):
                    raise ValueError(f"unexpected archive path {name}")
                relative = name[len(prefix) + 1:]
                original = ROOT / relative
                if not original.is_file() or relative.startswith(("docs/internal/", "tools/", ".github/")):
                    raise ValueError(f"unexpected source file {name}")
                content = original.read_bytes()
                if src.read(name) not in (content, content.replace(b"\r\n", b"\n")):
                    raise ValueError(f"source mismatch for {name}")
            src.extractall(temp)
        verify(kit)
        verify_document_links(kit)
        checks.append("source, links and notices")
        if desktop:
            example(kit, "counter", "--smoke")
            example(kit, "viewport", "--smoke")
            example(kit, "gantt", env=dict(os.environ, SILVAN_GANTT_SMOKE="1"))
            checks.extend(["counter", "viewport", "gantt"])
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
    report = dict(revision=revision, sha256=sums, verified=checks)
    if output:
        output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(revision, len(sums), "verified artifacts", checks)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", action="store_true", help="also launch the native examples")
    parser.add_argument("--output", type=Path)
    verify_candidate(**vars(parser.parse_args()))
