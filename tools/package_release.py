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

# The source kit builds the workspace, examples and Rust integration tests.
# Only the enumerated guides and benchmark files accompany those targets.
SOURCE_DIRS = ("assets", "benchmarks", "crates", "examples", "tests")
SOURCE_FILES = (
    "docs/workbench.md", "docs/v0.6.0.md", "docs/release-0.6.0.md",
    "benchmarks/results/v0.6.0-windows-dx12.json",
    "Cargo.toml", "Cargo.lock", "LICENSE", "README.md", "assets/README.md", "examples/README.md",
    "benchmarks/README.md", "benchmarks/run.py", "benchmarks/budgets.json",
    "benchmarks/results/v0.4.0-windows-dx12.json", "benchmarks/results/v0.4.1-windows-dx12.json",
    "docs/getting-started.md", "docs/installation.md", "docs/features.md", "docs/collections.md",
    "docs/input.md", "docs/css-support.md", "docs/web-standards-support.md", "docs/canvas.md",
    "docs/release-0.5.0.md", "docs/v0.4.0.md", "docs/v0.4.1.md", "docs/v0.5.0.md",
    "benchmarks/results/v0.5.0-windows-dx12.json", "benchmarks/results/v0.5.0-runtime-windows.json",
)
BINARY = {".ttf", ".png", ".apng"}
EXTENSIONS = {".rs", ".toml", ".wgsl", ".html", ".css", ".svg"} | BINARY


def cargo(args, cwd, offline):
    subprocess.run(["cargo", *args, *(["--offline"] if offline else [])], cwd=cwd, check=True)


def source_files():
    paths = [ROOT / name for name in SOURCE_FILES]
    paths.extend(ROOT.glob("crates/*/README.md"))
    paths.extend(p for p in (ROOT / "docs/media").iterdir() if p.suffix in {".apng", ".png"})
    for folder in SOURCE_DIRS:
        paths.extend(p for p in (ROOT / folder).rglob("*") if p.is_file()
                     and not p.is_symlink() and (p.suffix in EXTENSIONS or p.name in {"LICENSE", "Inter-LICENSE", "NotoSans-LICENSE"}))
    for p in sorted(paths):
        if p.is_symlink() or not p.is_file() or not p.resolve().is_relative_to(ROOT):
            raise ValueError(f"invalid source-kit path: {p}")
        yield p.relative_to(ROOT).as_posix(), p


def source_bytes(p):
    data = p.read_bytes()
    if p.suffix not in BINARY and p.name != "Inter-LICENSE":
        data = data.replace(b"\r\n", b"\n")
    return data


def source_kit(path, prefix):
    with zipfile.ZipFile(path, "w") as archive:
        for name, p in source_files():
            member = zipfile.ZipInfo(prefix + "/" + name)
            member.external_attr = 0o100644 << 16
            archive.writestr(member, source_bytes(p), zipfile.ZIP_DEFLATED)


def verify_document_links(root):
    for page in root.rglob("*.md"):
        for dest in re.findall(r"\[[^\]\n]*\]\(([^)\s]+)\)", page.read_text(encoding="utf-8")):
            url = urlsplit(dest)
            if url.scheme or url.netloc:
                continue
            linked = (page.parent / unquote(url.path) if url.path else page).resolve()
            if not linked.is_relative_to(root.resolve()) or not linked.exists():
                raise ValueError(f"{page.relative_to(root)}: missing source-kit link {dest}")
            if url.fragment and linked.suffix == ".md":
                headings = re.findall(r"^#{1,6} (.+)$", linked.read_text(encoding="utf-8"), re.M)
                anchors = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
                if unquote(url.fragment) not in anchors:
                    raise ValueError(f"{page.relative_to(root)}: missing heading {dest}")


def verify_versions(workspace, metadata, lock):
    names = {Path(member).name for member in workspace["members"]}
    # A patch can reuse unchanged siblings at their previous version.
    versions = {name: workspace["dependencies"][name]["version"] for name in names - {"silvan"}}
    if "silvan" in names:
        versions["silvan"] = workspace["package"]["version"]
    for source, packages in [("Cargo.lock", lock["package"]), ("cargo metadata", metadata["packages"])]:
        actual = sorted((p["name"], p["version"]) for p in packages if p["name"] in names)
        if actual != sorted(versions.items()):
            raise ValueError(f"{source}: expected {sorted(versions.items())}, got {actual}")
    return versions


def verify_manifest(manifest, archive, versions):
    package = manifest["package"]
    name = package["name"]
    version = versions.get(name)
    if not version or package["version"] != version or archive.name != f"{name}-{version}.crate":
        raise ValueError(f"{archive.name}: expected {name} at {version}")
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for dep, spec in manifest.get(section, {}).items():
            sibling = spec.get("package", dep)
            if sibling in versions and (spec.get("version") != versions[sibling] or "path" in spec):
                raise ValueError(f"{name}: expected normalized {sibling} dependency at {versions[sibling]}")


def verify_crate_files(member, name):
    required = {"Cargo.toml", "README.md", "LICENSE", "src/lib.rs"}
    generated = {"Cargo.toml.orig", "Cargo.lock", ".cargo_vcs_info.json"}
    if name == "silvan-compiler":
        required.add("tests/fixtures/inline_separators.html")
    if name == "silvan":
        required.add("src/controls.css")
    if name == "silvan-wgpu":
        required.update({"src/quad.wgsl", "src/slug.wgsl"})
    files = {p.relative_to(member).as_posix() for p in member.rglob("*") if p.is_file()}
    extra = sorted(f for f in files - required - generated if not (f.startswith("src/") and f.endswith(".rs")))
    if extra or required - files:
        raise ValueError(f"{name}: unexpected files {extra}, missing {sorted(required - files)}")
    readme = (member / "README.md").read_text(encoding="utf-8")
    if not readme.strip() or readme != (ROOT / "crates" / name / "README.md").read_text(encoding="utf-8"):
        raise ValueError(f"{name}: package README does not match the crate")
    verify_document_links(member)


def verify_crates(archives, work, target, offline, consumer_target, versions):
    version = versions["silvan"]
    members = []
    patches = []
    for archive in archives:
        with tarfile.open(archive) as src:
            src.extractall(work, filter="data")
        member = work / archive.stem
        manifest = tomllib.loads((member / "Cargo.toml").read_text(encoding="utf-8"))
        verify_manifest(manifest, archive, versions)
        name = manifest["package"]["name"]
        verify_crate_files(member, name)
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
    # Compile the desktop README example and run its window-free example against
    # the packaged crates. Neither needs a display or a font at build time.
    readme = (work / f"silvan-{version}/README.md").read_text(encoding="utf-8")
    binding, counter = re.findall(r"```rust\n(.*?)```", readme, re.S)
    examples = consumer / "examples"
    examples.mkdir()
    (examples / "binding.rs").write_text(binding, encoding="utf-8")
    # Keep the kit's counter executable intact in the shared target directory.
    (examples / "readme_counter.rs").write_text(counter, encoding="utf-8")
    shutil.copyfile(work / "Cargo.lock", consumer / "Cargo.lock")
    cargo(["run", "--target-dir", str(target)], consumer, offline)
    cargo(["run", "--example", "binding", "--locked", "--target-dir", str(target)], consumer, offline)
    cargo(["build", "--example", "readme_counter", "--locked", "--target-dir", str(target)], consumer, offline)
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
    versions = verify_versions(config["workspace"], metadata, tomllib.loads((ROOT / "Cargo.lock").read_text()))
    target = Path(metadata["target_directory"])
    cargo(["package", "--workspace", "--allow-dirty", "--locked", "--no-verify", "--target-dir", str(target)], ROOT, offline)
    archives = [target / "package" / f"{name}-{versions[name]}.crate" for name in sorted(versions)]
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
        cargo(["check", "--workspace", "--all-targets", "--all-features", "--locked", "--target-dir", str(target)], work / prefix, offline)
        cargo(["build", "-p", "silvan", "--example", "counter", "--example", "gantt",
               "--example", "cad_workbench", "--features", "devtools,headless",
               "--locked", "--target-dir", str(target)], work / prefix, offline)
        gantt = target / "debug/examples" / ("gantt.exe" if os.name == "nt" else "gantt")
        notice = subprocess.check_output([gantt, "--font-license"], cwd=work / prefix)
        if notice != (work / prefix / "assets/fonts/Inter-LICENSE").read_bytes():
            raise ValueError("Gantt's embedded Inter notice differs from the source kit")
        verify_crates(archives, work / "crates-check", target, offline, consumer_target, versions)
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
