"""Collect two close orders on an existing Wayland session, X11 and isolated Cage."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess
import tempfile


def run(command, env):
    try:
        result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=50)
        lines = (result.stdout + result.stderr).splitlines()
        client = [line for line in lines if line and not re.match(r"^\d\d:\d\d:", line)]
        return result.returncode, client or lines
    except subprocess.TimeoutExpired:
        return None, ["process timed out after 50 seconds"]


def trials(args, session, runtime):
    env = dict(os.environ)
    env.pop("WAYLAND_SOCKET", None)
    command = []
    if session == "x11":
        env.pop("WAYLAND_DISPLAY", None)
    else:
        env.pop("DISPLAY", None)
    if session in ("cage", "labwc"):
        env.pop("WAYLAND_DISPLAY", None)
        env.update(XDG_RUNTIME_DIR=runtime, WLR_BACKENDS="headless", WLR_RENDERER="pixman",
                   WLR_HEADLESS_OUTPUTS="1")
        if session == "cage":
            command = [args.cage, "--"]
    for backend in ("vulkan", "gl"):
        env["WGPU_BACKEND"] = backend
        tests = ["surface", "editor-first", "preview-first"]
        if args.live:
            tests.extend(["viewport", "gantt", "recovery-failure"])
        for test in tests:
            if test == "surface":
                client = [args.bin_dir / "desktop_probe", backend]
                marker = "idle_submissions=0"
            elif test == "viewport":
                client = [args.bin_dir / test, "--smoke"]
                marker = "Drag released, presented and idle"
            elif test == "gantt":
                client = ["env", "SILVAN_GANTT_SMOKE=1", args.bin_dir / test]
                marker = "Gantt presented with one selected task."
            elif test == "recovery-failure":
                client = [args.bin_dir / "editor_preview", "--runtime-smoke", test]
                marker = "recovery_failure=fatal final=0"
            else:
                client = [args.bin_dir / "editor_preview", "--smoke", test]
                first = test.split("-")[0].capitalize()
                marker = f"closed {first} first; surviving "
            launch = command + client
            if session == "labwc":
                launch = [args.labwc, "-C", runtime, "-S",
                          shlex.join(["env", "-u", "DISPLAY", *map(str, client)])]
            code, lines = run(launch, env)
            passed = code == 0 and any(marker in line for line in lines)
            print(session, backend, test, code, passed, flush=True)
            yield dict(display=session, backend=backend, test=test, exit=code, passed=passed,
                       log=[line for line in lines if not line.startswith("metric\t")][-10:])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--cage", default="cage")
    parser.add_argument("--live", action="store_true", help="exercise both current sessions without a nested compositor")
    parser.add_argument("--labwc", help="collect only the supplementary multi-window control")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--rustc", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--profile", default="dev")
    parser.add_argument("--features", help="feature set used to build the tested executables")
    args = parser.parse_args()
    if not all(os.environ.get(name) for name in ("DISPLAY", "WAYLAND_DISPLAY")):
        parser.error("both DISPLAY and WAYLAND_DISPLAY are required")
    packages = subprocess.check_output(["dpkg-query", "-W", "mesa-vulkan-drivers",
                                        "libgl1-mesa-dri"], text=True).splitlines()
    report = dict(utc=datetime.now(timezone.utc).isoformat(), revision=args.revision,
                  host=args.host, os=platform.freedesktop_os_release()["PRETTY_NAME"],
                  kernel=platform.release(), rustc=args.rustc, profile=args.profile,
                  driver=packages, compositor="current display" if args.live else subprocess.check_output([args.labwc or args.cage, "-v"], text=True,
                                                               stderr=subprocess.STDOUT).strip(),
                  renderer="see surface log" if args.live else "headless pixman",
                  features=args.features or ("default + hot-reload + devtools" if args.live else "default + hot-reload"),
                  requested_sizes_css_px={"editor": [420, 530], "preview": [470, 460]},
                  workload="surface, both close orders, viewport, Gantt, recovery" if args.live else
                           "desktop_probe and editor_preview --smoke, new process per trial",
                  cache="fresh app state, OS and driver caches uncontrolled", trials=[])
    with tempfile.TemporaryDirectory() as runtime:
        sessions = ["labwc"] if args.labwc else ["wayland", "x11", "cage"]
        for session in (["wayland", "x11"] if args.live else sessions):
            for row in trials(args, session, runtime):
                report["trials"].append(row)
                args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if any(not row["passed"] for row in report["trials"]):
        raise SystemExit("Review failed native trials in the output file.")


if __name__ == "__main__":
    main()
