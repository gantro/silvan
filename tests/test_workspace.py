"""Check Silvan's host, target and windowing boundaries using Cargo's resolver."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


def packages(crate, *options, include_macros=False):
    # Excluding proc macros removes their host-only dependencies from the tree.
    edges = "normal" if include_macros else "normal,no-proc-macro"
    result = subprocess.run(
        ["cargo", "tree", "--locked", "-p", crate, "--edges", edges,
         "--prefix", "none", "--format", "{p}", *options],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    return {line.split()[0] for line in result.stdout.splitlines() if line.strip()}


class WorkspaceBoundaries(unittest.TestCase):
    def test_downstream_collection_import(self):
        self.run_guide("collections.md", "validate_keys(", [])

    def test_downstream_tree(self):
        self.run_guide("collections.md", "TreeItem::new(", ["macros"])

    def test_downstream_keyed_canvas(self):
        self.run_guide("canvas.md", "doc.bind_interactive_canvas(", ["canvas", "macros"])

    def test_downstream_checked_loop(self):
        self.run_guide("collections.md", "let conflict = doc.try_flush()", ["macros"])

    def test_downstream_validated_inputs(self):
        self.run_guide("input.md", "ValidatedInput::number(", ["macros"])

    def run_guide(self, filename, marker, features):
        # Run the example verbatim as a standalone consumer.
        guide = (ROOT / "docs" / filename).read_text(encoding="utf-8")
        example, = (code for code in re.findall(r"```rust\n(.*?)```", guide, re.S)
                    if marker in code)
        target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
        target.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=target, prefix="guide-consumer-") as tmp:
            app = Path(tmp)
            (app / "src").mkdir()
            (app / "src/main.rs").write_text(example, encoding="utf-8")
            silvan = (ROOT / "crates/silvan").as_posix()
            (app / "Cargo.toml").write_text(
                '[workspace]\n[package]\nname = "guide-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
                f'[dependencies]\nsilvan = {{ path = "{silvan}", default-features = false, features = {features} }}\n',
                encoding="utf-8")
            shutil.copyfile(ROOT / "Cargo.lock", app / "Cargo.lock")
            subprocess.run(["cargo", "run"], cwd=app, check=True,
                           env={**os.environ, "CARGO_TARGET_DIR": str(target)})

    def test_downstream_window_handlers(self):
        # The exact same handler must also compile when only a sibling enables reload.
        guide = (ROOT / "docs/features.md").read_text(encoding="utf-8")
        handler, = (code for code in re.findall(r"```rust\n(.*?)```", guide, re.S)
                    if "fn open_status(" in code)
        migration = (ROOT / "docs/v0.5.0.md").read_text(encoding="utf-8")
        runtime, = (code for code in re.findall(r"```rust\n(.*?)```", migration, re.S)
                    if "fn two_documents(" in code)
        target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
        target.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=target, prefix="window-consumer-") as tmp:
            app = Path(tmp)
            watcher = app / "watcher"
            watcher.mkdir()
            silvan = (ROOT / "crates/silvan").as_posix()
            (watcher / "Cargo.toml").write_text(
                '[package]\nname = "watcher"\nversion = "0.0.0"\nedition = "2024"\n'
                '[lib]\npath = "lib.rs"\n[dependencies]\n'
                f'silvan = {{ path = "{silvan}", features = ["hot-reload"] }}\n', encoding="utf-8")
            (watcher / "lib.rs").write_text(
                'pub use silvan::InputWindowEvent::{StylesheetReloaded, StylesheetError};\n',
                encoding="utf-8")
            (app / "Cargo.toml").write_text(
                '[workspace]\n[package]\nname = "window-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
                '[lib]\npath = "lib.rs"\n'
                '[[example]]\nname = "legacy"\n'
                f'path = "{(ROOT / "tests/downstream_windows/legacy.rs").as_posix()}"\n'
                '[dependencies]\nwatcher = { path = "watcher", optional = true }\n'
                f'silvan = {{ path = "{silvan}" }}\n', encoding="utf-8")
            (app / "lib.rs").write_text(handler + "\npub mod runtime {\n" + runtime + "\n}", encoding="utf-8")
            shutil.copyfile(ROOT / "Cargo.lock", app / "Cargo.lock")
            env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
            for flags in ([], ["--features", "silvan/hot-reload"], ["--features", "watcher"]):
                subprocess.run(["cargo", "check", "--lib", *flags], cwd=app, check=True, env=env)
                legacy = subprocess.run(["cargo", "check", "--example", "legacy", *flags],
                                        cwd=app, text=True, capture_output=True, env=env)
                self.assertNotEqual(legacy.returncode, 0)
                self.assertIn("E0004", legacy.stderr)
                self.assertIn("non-exhaustive", legacy.stderr)

    def test_default_compiler_is_host_only(self):
        host_and_target = packages("silvan", include_macros=True)
        self.assertIn("silvan-macros", host_and_target)
        self.assertIn("silvan-compiler", host_and_target)
        target = packages("silvan")
        self.assertIn("silvan-winit", target)
        self.assertNotIn("silvan-compiler", target)

    def test_core_and_compiler_are_portable(self):
        graphics = {"wgpu", "winit", "silvan-wgpu", "silvan-winit"}
        for crate in ("silvan-core", "silvan-compiler"):
            with self.subTest(crate=crate):
                self.assertEqual(packages(crate, "--all-features") & graphics, set())

    def test_minimal_build_excludes_optional_subsystems(self):
        optional = {"silvan-wgpu", "silvan-winit", "silvan-macros", "silvan-compiler"}
        minimal = packages("silvan", "--no-default-features", include_macros=True)
        self.assertEqual(minimal & optional, set())

    def test_headless_accessibility_does_not_enable_windows(self):
        target = packages("silvan", "--no-default-features", "--features", "headless,accessibility")
        self.assertIn("silvan-wgpu", target)
        self.assertTrue(target.isdisjoint({"winit", "silvan-winit"}))

    def test_system_fonts_are_opt_in_and_window_independent(self):
        self.assertNotIn("fontdb", packages("silvan", "--no-default-features"))
        target = packages("silvan", "--no-default-features", "--features", "system-fonts")
        self.assertIn("fontdb", target)
        self.assertTrue(target.isdisjoint({"winit", "silvan-winit", "silvan-wgpu"}))

    def test_dialogs_follow_desktop_and_devtools_preserves_headless(self):
        desktop = packages("silvan", "--no-default-features", "--features", "desktop")
        self.assertTrue({"silvan-winit", "rfd"} <= desktop)
        for features in ("headless", "devtools", "headless,devtools", "accessibility,devtools"):
            with self.subTest(features=features):
                target = packages("silvan", "--no-default-features", "--features", features)
                self.assertTrue(target.isdisjoint({"rfd", "winit", "silvan-winit", "silvan-compiler"}))

    def test_runtime_loading_opts_in_to_compiler_without_windows(self):
        for feature in ("runtime-css", "runtime-html", "hot-reload"):
            with self.subTest(feature=feature):
                target = packages("silvan", "--no-default-features", "--features", feature)
                self.assertIn("silvan-compiler", target)
                self.assertTrue(target.isdisjoint({"winit", "silvan-winit"}))

    def test_providers_and_weak_forwarding(self):
        for feature, required in (
            ("raster-text", {"silvan-wgpu", "png"}),
            ("slug", {"silvan-wgpu"}),
            ("svg", {"silvan-wgpu", "roxmltree"}),
            ("canvas", {"silvan-wgpu"}),
            ("accessibility", {"accesskit"}),
            ("animations", {"silvan-core"}),
        ):
            with self.subTest(feature=feature):
                target = packages("silvan", "--no-default-features", "--features", feature)
                self.assertTrue(required <= target, required - target)
                self.assertTrue(target.isdisjoint({"silvan-winit", "accesskit_winit", "silvan-compiler"}))
        desktop = packages("silvan", "--no-default-features", "--features", "desktop,accessibility")
        self.assertIn("accesskit_winit", desktop)


if __name__ == "__main__":
    unittest.main()
