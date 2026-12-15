"""Check the examples outside the workspace and test additive facade features."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "crates/silvan/Cargo.toml"
FACADE = tomllib.loads(MANIFEST.read_text(encoding="utf-8"))
FEATURES = sorted(FACADE["features"].keys() - {"default"})
LIB = MANIFEST.parent.as_posix()


def check(path, *args):
    subprocess.run(["cargo", "check", *args], cwd=path, check=True)


def manifest(app, name, body):
    app.mkdir(exist_ok=True)
    (app / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\n'
        'autoexamples = false\nautobins = false\n' + body, encoding="utf-8")


def features(app):
    # Both edges start minimal. Only the indirect dependency requests the feature.
    peer = app / "peer"
    dep = f'silvan = {{ path = "{LIB}", default-features = false }}\n'
    forwards = "".join(f'{f} = ["silvan/{f}"]\n' for f in FEATURES)
    manifest(peer, "peer", '[lib]\npath = "lib.rs"\n[dependencies]\n' + dep +
             '[features]\n' + forwards)
    (peer / "lib.rs").write_text("pub use silvan::Document;\n", encoding="utf-8")
    manifest(app, "feature-client", '[workspace]\n[[bin]]\nname = "client"\npath = "main.rs"\n'
             '[dependencies]\npeer = { path = "peer" }\n' + dep)
    (app / "main.rs").write_text(
        "fn main() { let _: peer::Document = silvan::Document::new(); }\n", encoding="utf-8")
    check(app)
    for f in FEATURES:
        check(ROOT, "--locked", "-p", "silvan", "--no-default-features", "--features", f)
        check(app, "--locked", "--features", "peer/" + f)
        print(f"Checked {f} directly and through peer", flush=True)


def examples(app):
    deps = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["dependencies"]
    # Keep source-relative asset paths and modules exactly as distributed.
    for folder in ("examples", "benchmarks", "assets"):
        shutil.copytree(ROOT / folder, app / folder, ignore=shutil.ignore_patterns("results", "__pycache__"))
    profiles = {}
    bins = []
    for item in FACADE["example"]:
        src = (MANIFEST.parent / item["path"]).resolve().relative_to(ROOT).as_posix()
        profile = tuple(sorted(item["required-features"]))
        profiles.setdefault(profile, []).extend(["--bin", item["name"]])
        bins.append(f'[[bin]]\nname = "{item["name"]}"\npath = "{src}"\n')
    manifest(app, "example-client", '[workspace]\n[dependencies]\n'
             f'silvan = {{ path = "{LIB}", default-features = false }}\n'
             f'png = "{deps["png"]}"\ntempfile = "{deps["tempfile"]}"\n'
             '[features]\n' + "".join(f'{f} = ["silvan/{f}"]\n' for f in FEATURES) + "".join(bins))
    check(app, "--bin", "counter", "--features", "silvan/default")
    for profile, selected in profiles.items():
        check(app, *selected, "--features", ",".join(profile))
    check(app, "--bins", "--all-features")
    print(f"Checked {len(bins)} facade targets, including benchmark drivers", flush=True)

    # The backend probe deliberately exercises internal scheduling and WGPU directly.
    probe = app / "probe"
    manifest(probe, "probe-client", '[workspace]\n[[bin]]\nname = "probe"\n'
             'path = "../benchmarks/desktop_probe.rs"\n[features]\ndevtools = ["silvan-core/devtools"]\n'
             f'[dependencies]\nwinit = "{deps["winit"]}"\n' +
             "".join(f'{name} = {{ path = "{(ROOT / "crates" / name).as_posix()}", default-features = false }}\n'
                     for name in ("silvan-core", "silvan-schema", "silvan-wgpu")))
    scheduler = Path("crates/silvan-winit/src/scheduler.rs")
    (app / scheduler).parent.mkdir(parents=True)
    shutil.copy2(ROOT / scheduler, app / scheduler)
    shutil.copy2(ROOT / "Cargo.lock", probe)
    check(probe, "--all-features")
    print("Checked standalone desktop probe", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=["features", "examples"])
    args = parser.parse_args()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version=1", "--no-deps"], cwd=ROOT))
    target = Path(metadata["target_directory"])
    target.mkdir(exist_ok=True, parents=True)
    os.environ["CARGO_TARGET_DIR"] = str(target)
    for step in (examples, features):
        if args.only is None or args.only == step.__name__:
            with tempfile.TemporaryDirectory(dir=target) as temp:
                shutil.copy2(ROOT / "Cargo.lock", temp)
                step(Path(temp))
