"""Build the source kit and Cargo archives and verify them in clean directories."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

from verify_assets import ROOT, verify

SOURCE_DIRS = ("assets", "benchmarks", "crates", "docs", "examples", "tests", "tools")
SOURCE_FILES = ("Cargo.toml", "Cargo.lock", "LICENSE", "README.md", ".gitattributes")
EXTENSIONS = {".rs", ".toml", ".wgsl", ".html", ".css", ".svg", ".ttf", ".py", ".ps1", ".md", ".json"}


def cargo(args, cwd, offline):
    subprocess.run(["cargo", *args, *(["--offline"] if offline else [])], cwd=cwd, check=True)


def source_kit(path, prefix):
    paths = [ROOT / name for name in SOURCE_FILES]
    for folder in SOURCE_DIRS:
        paths.extend(p for p in (ROOT / folder).rglob("*") if p.is_file()
                     and not p.is_symlink() and (p.suffix in EXTENSIONS or p.name in {"LICENSE", "Inter-LICENSE", "NotoSans-LICENSE"}))
    with zipfile.ZipFile(path, "w") as archive:
        for p in sorted(paths):
            member = zipfile.ZipInfo(prefix + "/" + p.relative_to(ROOT).as_posix())
            member.external_attr = 0o100644 << 16
            data = p.read_bytes()
            if p.suffix != ".ttf" and p.name != "Inter-LICENSE":
                data = data.replace(b"\r\n", b"\n")
            archive.writestr(member, data, zipfile.ZIP_DEFLATED)


def verify_crates(archives, work, target, offline):
    members = []
    patches = []
    for archive in archives:
        with tarfile.open(archive) as src:
            src.extractall(work, filter="data")
        member = work / archive.stem
        manifest = tomllib.loads((member / "Cargo.toml").read_text(encoding="utf-8"))
        name = manifest["package"]["name"]
        if manifest["package"]["license"] != "MIT" or (member / "LICENSE").read_text() != (ROOT / "LICENSE").read_text():
            raise ValueError(f"{name}: missing MIT metadata or notice")
        members.append(f'"{member.name}"')
        patches.append(f'{name} = {{ path = "{member.name}" }}')
    (work / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = [' + ",".join(members)
                                     + ']\n[patch.crates-io]\n' + "\n".join(patches), encoding="utf-8")
    shutil.copyfile(ROOT / "Cargo.lock", work / "Cargo.lock")
    # Cargo prunes workspace-only targets/dev dependencies from normalized manifests.
    cargo(["test", "--workspace", "--all-features", "--lib", "--target-dir", str(target)], work, offline)
    cargo(["test", "--workspace", "--all-features", "--doc", "--locked", "--target-dir", str(target)], work, offline)
    def registry_pins(lock):
        return {(p["name"], p["version"], p["checksum"]) for p in tomllib.loads(lock.read_text())["package"] if "checksum" in p}
    if not registry_pins(work / "Cargo.lock") <= registry_pins(ROOT / "Cargo.lock"):
        raise ValueError("archive verification resolved dependencies outside the workspace lock")


def package(offline):
    verify()
    config = tomllib.loads((ROOT / "Cargo.toml").read_text())
    version = config["workspace"]["package"]["version"]
    prefix = "silvan-" + version
    metadata = subprocess.check_output(["cargo", "metadata", "--no-deps", "--locked", "--format-version=1"], cwd=ROOT)
    target = Path(json.loads(metadata)["target_directory"])
    cargo(["package", "--workspace", "--allow-dirty", "--locked", "--no-verify", "--target-dir", str(target)], ROOT, offline)
    archives = [target / "package" / (Path(member).name + "-" + version + ".crate")
                for member in config["workspace"]["members"]]
    dest = target / "dist" / prefix
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="release-") as staging:
        work = Path(staging)
        source = work / (prefix + "-source.zip")
        source_kit(source, prefix)
        with zipfile.ZipFile(source) as z:
            z.extractall(work)
        verify(work / prefix)
        cargo(["check", "--workspace", "--all-targets", "--all-features", "--locked", "--target-dir", str(target)], work / prefix, offline)
        cargo(["build", "-p", "silvan", "--example", "counter", "--locked", "--target-dir", str(target)], work / prefix, offline)
        verify_crates(archives, work / "crates-check", target, offline)
        sums = work / "SHA256SUMS"
        files = [*archives, source]
        sums.write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in files), encoding="ascii")
        for file in [*files, sums]:
            temporary = dest / (file.name + ".tmp")
            shutil.copyfile(file, temporary)
            os.replace(temporary, dest / file.name)
    print(dest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true")
    package(parser.parse_args().offline)
