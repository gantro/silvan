"""Build a facade-only consumer and collect the original assessment traces."""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

from freeze import BASE, CLIENT, HERE, ROOT, capture, check_fixture, sha

sys.path.insert(0, str(ROOT / "benchmarks"))
from run import cpu, source_revision

COLUMNS = ["input", "observed", "action_ns", "refresh_or_flush_ns", "scene_ns",
           "visited", "restyled", "shaped", "reflowed", "layouts"]
FRAME = ["index", "factories", "passes", "rgba", "readback_total_ns", "encode_ns",
         "submit_ns", "wait_ns", "gpu_composition_ns"]
EDIT = ["input", "draft", "value", "invalid", "revision", "elapsed_ns"]


def packages(lock):
    return {(p["name"], p["version"], p["checksum"])
            for p in tomllib.loads(lock.read_text(encoding="utf-8"))["package"] if "checksum" in p}


def build(target, baseline):
    expected = check_fixture()
    target.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="cad-") as tmp:
        client = Path(tmp) / "consumer"
        client.mkdir()
        source = ROOT
        if baseline:
            # Test a clean export even with a modified working tree. Never check out over user files.
            source = Path(tmp) / "base"
            with zipfile.ZipFile(archive_base(Path(tmp))) as archive:
                archive.extractall(source)
            if capture(source) != expected:
                raise ValueError("clean 0.5.0 source, budgets, consumers or feature graph differ")
        for name in CLIENT:
            shutil.copyfile(HERE / name, client / name)
        shutil.copyfile(source / "Cargo.lock", client / "Cargo.lock")
        fonts = client / "assets/fonts"
        fonts.mkdir(parents=True)
        for name in ("InterVariable.ttf", "Inter-LICENSE"):
            shutil.copyfile(source / "assets/fonts" / name, fonts / name)
            if sha(fonts / name) != expected["fixtures"]["assets/fonts/" + name]:
                raise ValueError("unexpected font or license")
        facade = (source / "crates/silvan").as_posix()
        (client / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname="silvan-cad-probe"\nversion="0.0.0"\nedition="2024"\n'
            '[[bin]]\nname="silvan-cad-probe"\npath="probe.rs"\n[dependencies]\n'
            f'silvan = {{ path={json.dumps(facade)}, features=["devtools","headless"] }}\n',
            encoding="utf-8")
        # Cargo removes unused workspace packages and adds the downstream client.
        # Resolve offline and forbid changes to locked registry package identities.
        subprocess.run(["cargo", "tree", "--offline", "--depth", "0"], cwd=client, check=True)
        if not packages(client / "Cargo.lock") <= packages(source / "Cargo.lock"):
            raise ValueError("downstream dependency drift")
        subprocess.run(["cargo", "build", "--locked", "--offline", "--release", "--target-dir", str(target)],
                       cwd=client, check=True)
    return target / "release" / ("silvan-cad-probe.exe" if os.name == "nt" else "silvan-cad-probe")


def archive_base(client):
    path = client / "source.zip"
    subprocess.run(["git", "archive", "--format=zip", "--output", str(path), BASE], cwd=ROOT, check=True)
    return path


def parse(output):
    result = {"samples": {}, "mounts": {}, "edits": [], "frames": []}
    for line in output.splitlines():
        tag, *data = line.split("\t")
        if tag == "mount":
            name, count, visible, ns = data
            if name in result["mounts"]:
                raise ValueError(f"duplicate mount {name}")
            result["mounts"][name] = dict(nodes=int(count), visible=int(visible), mount_scene_ns=int(ns))
        elif tag == "sample":
            name, step, action, observed, values = data
            samples = result["samples"].setdefault(name, [])
            if int(step) != len(samples):
                raise ValueError(f"{name} sample out of order")
            samples.append([int(action), int(observed), *json.loads(values)])
        elif tag == "edit":
            draft, field, value, invalid, revision, ns = data
            result["edits"].append([draft, field, value, int(invalid), int(revision), int(ns)])
        elif tag == "adapter" and "adapter" not in result:
            backend, name, driver = data
            result["adapter"] = dict(backend=backend.lower(), adapter=name, driver=driver.strip())
        elif tag == "frame":
            result["frames"].append([json.loads(v) for v in data])
        else:
            raise ValueError(f"unexpected probe output {line}")
    return result


def collect(cases, runs, backend, baseline, reference, paired=False):
    target = Path(json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version=1"], cwd=ROOT))["target_directory"])
    with tempfile.TemporaryDirectory(dir=target, prefix="cad-runs-") as tmp:
        jobs = []
        for base in ([True, False] if paired else [baseline]):
            binary = build(target, base)
            exe = shutil.copyfile(binary, Path(tmp) / (("base-" if base else "current-") + binary.name))
            jobs.append((exe, metadata(cases, backend, base, reference)))
        for index in range(runs):
            for exe, report in (reversed(jobs) if index % 2 else jobs):
                trial = {}
                for case in cases:
                    print(f"Run {index+1}/{runs} {exe.name} {case}", flush=True)
                    output = subprocess.check_output([exe, case], env={**os.environ, "WGPU_BACKEND": backend or ""},
                                                     text=True, encoding="utf-8", timeout=300)
                    trial[case] = parse(output)
                report["runs"].append(trial)
        return [report for _, report in jobs]


def metadata(cases, backend, baseline, reference):
    power = "unreported"
    if os.name == "nt":
        power = subprocess.check_output(["powercfg", "/getactivescheme"]).decode(errors="replace").strip()
    machine = dict(cpu=cpu(), os=platform.platform(), architecture=platform.machine(), power=power,
                   rustc=subprocess.check_output(["rustc", "--version"], text=True).strip())
    return dict(utc=datetime.now(timezone.utc).isoformat(), revision=BASE if baseline else source_revision(),
                  clean_export=baseline, machine=machine, backend=backend, reference=reference,
                  profile="release", features=["default", "devtools", "headless"],
                  scale=1, display="CPU and offscreen only, no display refresh",
                  sizes={"tree": [400, 720], "panes": [1200, 720], "producer": [32, 16]},
                  cache="fresh process per group and run, four warmups per CPU series, OS and driver caches retained",
                  fixture_sha256=check_fixture()["fixtures"], command=sys.argv,
                  columns={"samples": COLUMNS, "frames": FRAME, "edits": EDIT},
                  cases=cases, runs=[])
