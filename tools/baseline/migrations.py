"""Verify 0.4.1 callers against the 0.5 application contracts."""
import argparse
import re
from consumer import HERE, ROOT, cargo, project, target_dir


def verify(pixels=False, desktop=False, check_only=False):
    target = target_dir()
    with project(target, "minimal-client", {"types": "public_types.rs"}, []) as app:
        (app / "public_types.rs").write_bytes((HERE / "public_types.rs").read_bytes())
        cargo(app, "check", "--bin", "types")

    clients = {"old-counter": "examples/counter/main.rs", "old-gantt": "examples/gantt/main.rs",
               "old-handler": "tests/downstream_windows/legacy.rs", "contracts": "contracts.rs",
               "guide": "guide.rs", "counter": "counter.rs"}
    with project(target, "desktop-client", clients, ["default"]) as app:
        (app / "contracts.rs").write_bytes((HERE / "contracts.rs").read_bytes())
        guide = (ROOT / "docs/v0.5.0.md").read_text(encoding="utf-8")
        programs = re.findall(r"```rust\n(.*?)```", guide, re.S)
        if not programs:
            raise ValueError("missing migration examples")
        (app / "guide.rs").write_text("".join(
            f"pub mod example{i} {{\n{code}\n}}\n" for i, code in enumerate(programs)
        ) + "fn main() {}\n", encoding="utf-8")
        quickstart, = re.findall(r"```rust\n(.*?)```",
                                (ROOT / "docs/getting-started.md").read_text(encoding="utf-8"), re.S)
        (app / "counter.rs").write_text(
            quickstart.replace("../../silvan-0.5.0/assets/", "assets/"), encoding="utf-8")
        cargo(app, "check", "--bin", "old-handler", failure=("E0004", "non-exhaustive"))
        cargo(app, "check", "--bin", "old-counter", failure=("E0308", "mismatched types"))
        # Only the smoke-test error needs conversion. Keep all frozen sources intact.
        main = app / "examples/counter/main.rs"
        old_message = 'format!("expected counter to display {expected}")'
        migrated = main.read_text(encoding="utf-8").replace(old_message, old_message + ".into()")
        main.write_text(migrated, encoding="utf-8")
        bins = [arg for name in clients if name != "old-handler" for arg in ("--bin", name)]
        cargo(app, "check", *bins)
        cargo(app, "check", *bins, "--features", "silvan/hot-reload")
        if not check_only:
            print(cargo(app, "run", "--bin", "contracts"))

    if desktop:
        with project(target, "native-client", {"hosted": "hosted.rs"},
                     ["default", "hot-reload"]) as app:
            (app / "hosted.rs").write_bytes((HERE / "hosted.rs").read_bytes())
            print(cargo(app, "run", "--bin", "hosted"))

    with project(target, "alias-client", {"old-assets": "tests/downstream_assets/main.rs"},
                 ["default"], alias="ui") as app:
        cargo(app, "check")
        if not check_only and cargo(app, "run") != "first 84 16":
            raise AssertionError("renamed dependency or file-backed template changed")

    with project(target, "pixel-client", {"old-export": "examples/gpu_foundation/offscreen.rs",
                                          "typed": "typed.rs"}, ["headless"], png=True) as app:
        typed = app / "typed.rs"
        cargo(app, "check", "--bin", "old-export")
        if pixels:
            cargo(app, "run", "--locked", "--bin", "old-export", "--", "scene.png")
            header = (app / "scene.png").read_bytes()[:24]
            if header[:8] != b"\x89PNG\r\n\x1a\n" or header[16:24] != bytes.fromhex("00000280000001b8"):
                raise AssertionError("expected 640 by 440 PNG")
        typed.write_text("""
            use silvan::{DisplayList, ExternalTextures, OffscreenRenderer, graphics};
            pub fn factory(scene: &DisplayList, textures: &graphics::ExternalTextures)
                    -> silvan::Result<OffscreenRenderer> {
                let registry: &ExternalTextures = textures;
                OffscreenRenderer::with_textures(scene, registry)
            }
            pub fn adapter(renderer: &OffscreenRenderer) -> &graphics::wgpu::AdapterInfo {
                renderer.adapter_info()
            }
            fn main() {}
        """, encoding="utf-8")
        cargo(app, "check", "--bin", "typed")
        with typed.open("a", encoding="utf-8") as target_file:
            target_file.write("pub fn alias(t: &ExternalTextures) -> &silvan::canvas::ExternalTextures {t}")
        cargo(app, "check", "--bin", "typed", "--features", "silvan/canvas")
    print("Verified migrated counter, Gantt, handler, file templates, renamed assets and public types.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pixels", action="store_true", help="also render the original PNG on a GPU")
    parser.add_argument("--desktop", action="store_true", help="test startup and a real callback failure")
    parser.add_argument("--check-only", action="store_true", help="only compile migrated consumers")
    verify(**vars(parser.parse_args()))
