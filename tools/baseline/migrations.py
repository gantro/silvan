"""Verify 0.4.1 callers against the 0.5 application contracts."""
import argparse
import re
import subprocess
import sys
import time
from consumer import HERE, ROOT, cargo, migrate_gantt, project, target_dir


def windows_key(app, binary):
    """Deliver F6 only to the prepared test window, without global keyboard input."""
    import ctypes as c
    from ctypes import wintypes as w
    ui = c.WinDLL("user32", use_last_error=True)
    ui.FindWindowW.restype = w.HWND
    ui.FindWindowW.argtypes = [w.LPCWSTR, w.LPCWSTR]
    ui.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
    ui.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
    with subprocess.Popen([binary, "--native-key"], cwd=app) as child:
        try:
            deadline = time.monotonic() + 30
            while not (app / "editor-ready").exists():
                if child.poll() is not None or time.monotonic() >= deadline:
                    raise AssertionError("test editor did not become ready")
                time.sleep(0.05)
            hwnd = ui.FindWindowW(None, f"Recoverable updates {child.pid}")
            owner = w.DWORD()
            if not hwnd or not ui.GetWindowThreadProcessId(hwnd, c.byref(owner)) or owner.value != child.pid:
                raise AssertionError("cannot identify the test window")
            # WM_KEYDOWN and WM_KEYUP, VK_F6, scan code 0x40.
            for message, flags in [(0x100, 0x00400001), (0x101, 0xC0400001)]:
                if not ui.PostMessageW(hwnd, message, 0x75, flags):
                    raise c.WinError(c.get_last_error())
            if child.wait(timeout=30):
                raise AssertionError("native input recovery failed")
        finally:
            if child.poll() is None:
                child.terminate()


def verify(pixels=False, desktop=False, check_only=False):
    target = target_dir()
    with project(target, "minimal-client", {"types": "public_types.rs", "write-window": "write.rs"}, []) as app:
        (app / "public_types.rs").write_bytes((HERE / "public_types.rs").read_bytes())
        cargo(app, "check", "--bin", "types")
        (app / "write.rs").write_text("""
            fn main() {
                let list = silvan::VirtualList::new(2, 24., 1).unwrap();
                list.window().set(silvan::RowWindow::default());
            }
        """, encoding="utf-8")
        cargo(app, "check", "--bin", "write-window", failure=("E0599", "no method named `set`"))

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
            re.sub(r"\.\./\.\./silvan-\d+\.\d+\.\d+/assets/", "assets/", quickstart), encoding="utf-8")
        cargo(app, "check", "--bin", "old-handler", failure=("E0004", "non-exhaustive"))
        cargo(app, "check", "--bin", "old-counter", failure=("E0308", "mismatched types"))
        cargo(app, "check", "--bin", "old-gantt", failure=("E0308", "mismatched types"))
        migrate_gantt(app)
        # Convert the counter smoke-test error only in the temporary source tree.
        main = app / "examples/counter/main.rs"
        old_message = 'format!("expected counter to display {expected}")'
        migrated = main.read_text(encoding="utf-8").replace(old_message, old_message + ".into()")
        main.write_text(migrated, encoding="utf-8")
        bins = [arg for name in clients if name != "old-handler" for arg in ("--bin", name)]
        cargo(app, "check", *bins)
        cargo(app, "check", *bins, "--features", "silvan/hot-reload")
        if not check_only:
            print(cargo(app, "run", "--bin", "contracts"))

    with project(target, "native-client", {"hosted": "hosted.rs", "recovery": "recovery.rs"},
                 ["default", "hot-reload"]) as app:
        for path in ["hosted.rs", "recovery.rs"]:
            (app / path).write_bytes((HERE / path).read_bytes())
        case = "tests/counter/recovery.rs"
        (app / case).parent.mkdir(exist_ok=True, parents=True)
        (app / case).write_bytes((ROOT / case).read_bytes())
        cargo(app, "check", "--bins")
        if desktop and not check_only:
            print(cargo(app, "run", "--bin", "hosted"))
            if sys.platform == "win32":
                cargo(app, "build", "--bin", "recovery")
                windows_key(app, target / "debug/recovery.exe")
            else:
                print(cargo(app, "run", "--bin", "recovery"))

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
