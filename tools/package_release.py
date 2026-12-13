"""Build the source kit and Cargo archives and verify them in clean directories."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
from urllib.parse import unquote, urlsplit

from verify_assets import ROOT, verify

SOURCE_DIRS = ("assets", "benchmarks", "crates", "docs", "examples", "tests", "tools")
SOURCE_FILES = ("Cargo.toml", "Cargo.lock", "LICENSE", "README.md", "AGENTS.md", ".gitattributes",
                "silvan_technical_architecture.docx", ".github/workflows/ci.yml")
BINARY = {".ttf", ".docx", ".png", ".apng"}
EXTENSIONS = {".rs", ".toml", ".wgsl", ".html", ".css", ".svg", ".py", ".ps1", ".md", ".json"} | BINARY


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
            if p.suffix not in BINARY and p.name != "Inter-LICENSE":
                data = data.replace(b"\r\n", b"\n")
            archive.writestr(member, data, zipfile.ZIP_DEFLATED)


def verify_document_links(root):
    for page in root.rglob("*.md"):
        for dest in re.findall(r"\[[^\]\n]*\]\(([^)\s]+)\)", page.read_text(encoding="utf-8")):
            url = urlsplit(dest)
            if url.scheme or url.netloc or not url.path:
                continue
            linked = (page.parent / unquote(url.path)).resolve()
            if not linked.is_relative_to(root.resolve()) or not linked.exists():
                raise ValueError(f"{page.relative_to(root)}: missing source-kit link {dest}")


def verify_versions(workspace, metadata, lock):
    version = workspace["package"]["version"]
    names = {Path(member).name for member in workspace["members"]}
    for source, packages in [("Cargo.lock", lock["package"]), ("cargo metadata", metadata["packages"])]:
        actual = sorted((p["name"], p["version"]) for p in packages if p["name"] in names)
        if actual != sorted((name, version) for name in names):
            raise ValueError(f"{source}: expected one {version} entry per workspace member, got {actual}")
    for name in names - {"silvan"}:
        if workspace["dependencies"][name]["version"] != version:
            raise ValueError(f"{name}: update workspace dependency to {version}")
    return names


def verify_manifest(manifest, archive, names, version):
    package = manifest["package"]
    name = package["name"]
    if name not in names or package["version"] != version or archive.name != f"{name}-{version}.crate":
        raise ValueError(f"{archive.name}: expected {name} at {version}")
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for dep, spec in manifest.get(section, {}).items():
            sibling = spec.get("package", dep)
            if sibling in names and (spec.get("version") != version or "path" in spec):
                raise ValueError(f"{name}: expected normalized {sibling} dependency at {version}")


def verify_crates(archives, work, target, offline, consumer_target, version, names):
    members = []
    patches = []
    for archive in archives:
        with tarfile.open(archive) as src:
            src.extractall(work, filter="data")
        member = work / archive.stem
        manifest = tomllib.loads((member / "Cargo.toml").read_text(encoding="utf-8"))
        verify_manifest(manifest, archive, names, version)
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
    consumer = work / "consumer"
    consumer.mkdir()
    (consumer / "src").mkdir()
    (consumer / "Cargo.toml").write_text(
        '[workspace]\n[package]\nname = "archive-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
        f'[dependencies]\nsilvan = "={version}"\n[patch.crates-io]\n'
        + "\n".join(line.replace('path = "', 'path = "../') for line in patches), encoding="utf-8")
    (consumer / "src/main.rs").write_text(
        'use silvan::{Document, html};\nfn main() {\n'
        '    let mut doc = Document::new();\n    let id = doc.mount(html! { <p id="note">"Field note"</p> });\n'
        '    assert_eq!(doc.find_id(id, "note"), Some(id));\n}\n', encoding="utf-8")
    shutil.copyfile(work / "Cargo.lock", consumer / "Cargo.lock")
    cargo(["run", "--target-dir", str(target)], consumer, offline)
    if consumer_target:
        cargo(["build", "--locked", "--target", consumer_target, "--target-dir", str(target)], consumer, offline)
    def registry_pins(lock):
        return {(p["name"], p["version"], p["checksum"]) for p in tomllib.loads(lock.read_text())["package"] if "checksum" in p}
    pins = registry_pins(work / "Cargo.lock") | registry_pins(consumer / "Cargo.lock")
    unexpected = pins - registry_pins(ROOT / "Cargo.lock")
    if unexpected:
        raise ValueError(f"archive verification resolved dependencies outside the workspace lock: {sorted(unexpected)}")


def package(offline, consumer_target):
    verify()
    config = tomllib.loads((ROOT / "Cargo.toml").read_text())
    version = config["workspace"]["package"]["version"]
    prefix = "silvan-" + version
    metadata = subprocess.check_output(["cargo", "metadata", "--no-deps", "--locked", "--format-version=1"], cwd=ROOT)
    metadata = json.loads(metadata)
    names = verify_versions(config["workspace"], metadata, tomllib.loads((ROOT / "Cargo.lock").read_text()))
    target = Path(metadata["target_directory"])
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
        verify_document_links(work / prefix)
        if (work / prefix / "silvan_technical_architecture.docx").read_bytes() != (ROOT / "silvan_technical_architecture.docx").read_bytes():
            raise ValueError("source kit changed the architecture document")
        cargo(["check", "--workspace", "--all-targets", "--all-features", "--locked", "--target-dir", str(target)], work / prefix, offline)
        cargo(["build", "-p", "silvan", "--example", "counter", "--locked", "--target-dir", str(target)], work / prefix, offline)
        verify_crates(archives, work / "crates-check", target, offline, consumer_target, version, names)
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
    parser.add_argument("--consumer-target", help="also build the archive-only consumer for this installed target")
    package(**vars(parser.parse_args()))
