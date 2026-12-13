"""Check Silvan's host, target and windowing boundaries using Cargo's resolver."""

from pathlib import Path
import subprocess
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
        for feature in ("runtime-html", "hot-reload"):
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
