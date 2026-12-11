"""Cold, warm and reversing zoom qualification for the retained 10,000-glyph workload."""
import argparse
import json
import os
from pathlib import Path
import platform

from run import command, cpu, parse_probe, source_revision


ZOOMS = [0.5, 1, 2, 4, 8, 4, 2, 1, 0.5]
GLYPHS = 10_000


def verify(metrics, backend):
    for pose in ("axis", "rotate15"):
        for provider in ("raster", "slug", "auto"):
            for i in range(len(ZOOMS)):
                row = f"{pose}.{provider}.{i}"
                # Independent expectations for this fixed forward/reverse sequence.
                rotated_slug = pose == "rotate15" and (
                    backend == "vulkan" or (backend == "dx12" and i not in (4, 5)))
                selected = "slug" if rotated_slug else "raster"
                expected = selected if provider == "auto" else provider
                phases = ["step", "warm"]
                if i < 5:
                    phases.append("cold")
                    if provider == "auto" and metrics[f"{row}.coverage_mae"] != metrics[f"{pose}.{selected}.{i}.coverage_mae"]:
                        raise ValueError(f"{row} differs from the explicit provider image")
                for phase in phases:
                    key = f"{row}.{phase}"
                    for kind in ("raster", "slug"):
                        count = GLYPHS if kind == expected else 0
                        if metrics[f"{key}.{kind}_glyphs"] != count:
                            raise ValueError(f"{key} expected {count} {kind} glyphs")
                    for counter in ("shapes", "layouts", "restyles"):
                        if metrics[f"{key}.{counter}"] != 0:
                            raise ValueError(f"{key} unexpectedly performed {counter}")
                for counter in ("slug_bytes", "raster_bytes"):
                    if metrics[f"{row}.warm.{counter}"] != 0:
                        raise ValueError(f"{row} unexpectedly uploaded warm {counter}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    command(["cargo", "build", "--locked", "--release", "-p", "silvan", "--features",
             "headless,devtools", "--example", "release_bench"])
    target = json.loads(command(["cargo", "metadata", "--no-deps", "--format-version=1"],
                                capture_output=True, text=True).stdout)["target_directory"]
    exe = Path(target) / "release/examples" / ("release_bench.exe" if os.name == "nt" else "release_bench")
    output = command([str(exe), "--qualify-text"], capture_output=True, text=True,
                     env={**os.environ, "WGPU_BACKEND": args.backend})
    metrics, meta, _ = parse_probe(output.stdout)
    if meta["backend"].lower() != args.backend:
        raise ValueError(f"unexpected backend {meta}")
    verify(metrics, args.backend)
    report = {"revision": source_revision(), "machine": {**meta, "os": platform.platform(), "cpu": cpu()},
              "logical_font_px": 5, "glyphs": GLYPHS, "angles_degrees": [0, 15],
              "zooms": ZOOMS, "warm_frames": 5,
              "angular_sweep_degrees": [0.25, 0.5, 1, 2, 4, 8, 22.5, 45], "angular_sweep_zooms": [0.5, 2, 8],
              "quality": "alpha MAE over ink union against a 4x supersampled raster reference",
              "metrics": metrics}
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
