"""Check the source kit, crate contents and release validation rules."""
import importlib.util
import json
from pathlib import Path
import re
import shutil
import sys
import tempfile
import tomllib
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from verify_assets import SOURCE_FIXTURES, verify
from verify_dependencies import advisories, compare_licenses, licenses
from package_release import source_kit, verify_crate_files, verify_document_links, verify_manifest, verify_versions
from verify_candidate import check_source, inspect

spec = importlib.util.spec_from_file_location("benchmarks_run", ROOT / "benchmarks/run.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class ReleaseChecks(unittest.TestCase):
    def test_060_facade_preserves_050_availability_and_callable_types(self):
        def snapshot(version):
            return json.loads((ROOT / f"tools/baseline/api-{version}.json").read_bytes())

        def expand(api, profile):
            return {name: item for name, shapes in api["paths"].items()
                    for mask, item in shapes.items() if profile in api["availability"][mask]}

        old, new = snapshot("0.5.0"), snapshot("0.6.0")
        profiles = set().union(*old["availability"].values())
        self.assertEqual(len(profiles), 21)
        self.assertEqual(profiles, set().union(*new["availability"].values()))
        self.assertEqual(old["features"], new["features"])
        changed = set()
        for profile in profiles:
            previous, current = expand(old, profile), expand(new, profile)
            self.assertFalse(previous.keys() - current.keys(), profile)
            for name, item in previous.items():
                replacement = current[name]
                if item.get("signature") != replacement.get("signature"):
                    changed.add(name)
                self.assertEqual(item.get("alias"), replacement.get("alias"))
                self.assertTrue(set(item.get("variants", ())) <= set(replacement.get("variants", ())))
                for key, signature in item.get("members", {}).items():
                    actual = replacement["members"][key]
                    if name == "canvas::Camera" and key in ("pan", "zoom_at"):
                        actual = re.sub(r"(?:anchor|delta): ", "_: ", actual)
                    self.assertEqual(signature, actual, (profile, name, key))
        self.assertEqual(changed, {"Counter", "Presentation", "InputEvent", "EventData",
                                   "InputWindowEvent", "SceneEvent"})

    def test_public_source_kit_and_readme_examples(self):
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            archive = Path(tmp) / "kit.zip"
            source_kit(archive, kit.name)
            with zipfile.ZipFile(archive) as z:
                check_source(z, kit.name)
                z.extractall(tmp)
            verify_document_links(kit)
            names = {p.relative_to(kit).as_posix() for p in kit.rglob("*") if p.is_file()}
            version = tomllib.loads((kit / "Cargo.toml").read_text())["workspace"]["package"]["version"]
            self.assertIn(f"docs/v{version}.md", names)
            self.assertIn(f"benchmarks/results/v{version}-windows-dx12.json", names)
            self.assertIn(f"docs/release-{version}.md", names)
            self.assertIn("docs/getting-started.md", names)
            self.assertIn("examples/dashboard/main.rs", names)
            self.assertIn("docs/workbench.md", names)
            workbench = "examples/cad_workbench"
            files = {p.relative_to(ROOT).as_posix() for p in (ROOT / workbench).rglob("*")
                     if p.suffix in (".rs", ".wgsl")}
            self.assertIn(workbench + "/studio/boxes.wgsl", files)
            self.assertIn(workbench + "/studio/scenario.rs", files)
            self.assertEqual(files, {name for name in names if name.startswith(workbench + "/")})
            for file in ("main.rs", "planner.rs", "planner.css", "bar.rs", "schedule.rs"):
                self.assertIn(f"examples/gantt/{file}", names)
            self.assertIn("tests/gantt.rs", names)
            for asset in ("InterVariable.ttf", "Inter-LICENSE"):
                path = Path("assets/fonts") / asset
                self.assertEqual((kit / path).read_bytes(), (ROOT / path).read_bytes())
            self.assertNotIn("AGENTS.md", names)
            self.assertFalse([n for n in names if "roadmap" in n or n.endswith((".docx", ".ps1"))
                              or n.startswith(("docs/internal/", "tools/", ".github/"))])

            def programs(page):
                return re.findall(r"```rust\n(.*?)```", page.read_text(encoding="utf-8"), re.S)

            self.assertCountEqual(programs(kit / "README.md"), programs(kit / "crates/silvan/README.md"))

    def test_source_inventory_rejects_missing_shader_plans_and_changed_code(self):
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "kit.zip"
            source_kit(archive, "kit")
            with zipfile.ZipFile(archive) as z:
                members = {name: z.read(name) for name in z.namelist()}
            for name, data in [("kit/examples/cad_workbench/studio/boxes.wgsl", None),
                               ("kit/docs/roadmap-v0.6.0.md", b"plan"),
                               ("kit/examples/cad_workbench/main.rs", b"fn main() {}")]:
                with self.subTest(name=name):
                    with zipfile.ZipFile(archive, "w") as z:
                        for path, blob in members.items():
                            if path != name:
                                z.writestr(path, blob)
                        if data is not None:
                            z.writestr(name, data)
                    with zipfile.ZipFile(archive) as z, self.assertRaisesRegex(ValueError, "mismatch"):
                        check_source(z, "kit")

    def test_candidate_rejects_missing_and_incorrect_hashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sums = root / "SHA256SUMS"
            sums.write_text("")
            with self.assertRaisesRegex(ValueError, "missing checksums"):
                inspect(root, "HEAD", {"silvan": "0.6.0"})
            sums.write_text("0" * 64 + "  silvan-0.6.0-source.zip\n")
            (root / "silvan-0.6.0-source.zip").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                inspect(root, "HEAD", {"silvan": "0.6.0"})

    def test_installation_guides_match_the_kit_and_each_archive(self):
        workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
        version = workspace["package"]["version"]
        kit = f"silvan-{version}"
        guide = (ROOT / "docs/getting-started.md").read_text(encoding="utf-8")
        self.assertIn(f"{kit}-source.zip", guide)
        self.assertIn(f'include_bytes!("../../{kit}/assets/fonts/InterVariable.ttf")', guide)
        dependency, = re.findall(r"```toml\n(.*?)```", guide, re.S)
        self.assertEqual(tomllib.loads(dependency)["silvan"],
                         {"path": f"../{kit}/crates/silvan", "version": f"={version}"})

        guide = (ROOT / "docs/installation.md").read_text(encoding="utf-8")
        checkout, archives = [tomllib.loads(block) for block in re.findall(r"```toml\n(.*?)```", guide, re.S)]
        self.assertEqual(checkout["silvan"]["version"], f"={version}")
        self.assertEqual(archives["dependencies"]["silvan"], f"={version}")
        versions = {Path(m).name: workspace["dependencies"][Path(m).name]["version"]
                    for m in workspace["members"] if Path(m).name != "silvan"}
        versions["silvan"] = version
        self.assertEqual(archives["patch"]["crates-io"],
                         {name: {"path": f"../vendor/{name}-{v}"} for name, v in versions.items()})

    def test_missing_guide_section_is_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "README.md").write_text("[Guide](guide.md#installation)", encoding="utf-8")
            (root / "guide.md").write_text("# Quick start", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "guide.md#installation"):
                verify_document_links(root)

    def test_package_rejects_private_files_and_missing_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            package = Path(tmp) / "silvan"
            destination = package / "src"
            destination.mkdir(parents=True)
            for name in ["README.md", "LICENSE", "Cargo.toml", "src/lib.rs", "src/controls.css"]:
                shutil.copyfile(ROOT / "crates/silvan" / name, package / name)
            verify_crate_files(package, "silvan")
            (destination / "notes.md").write_text("Internal")
            with self.assertRaisesRegex(ValueError, "notes.md"):
                verify_crate_files(package, "silvan")
            (destination / "notes.md").unlink()
            (destination / "controls.css").unlink()
            with self.assertRaisesRegex(ValueError, "controls.css"):
                verify_crate_files(package, "silvan")

    def test_version_mismatch_fails_before_distribution(self):
        sibling = {"name": "silvan-core", "version": "1.0.0-rc.2"}
        config = {"package": sibling, "members": ["crates/silvan-core"],
                  "dependencies": {"silvan-core": {"version": sibling["version"]}}}
        with self.assertRaisesRegex(ValueError, "Cargo.lock"):
            verify_versions(config, {"packages": [sibling]}, {"package": []})
        manifest = {"package": sibling, "dependencies": {"silvan-text": {"version": "0.1"}}}
        with self.assertRaisesRegex(ValueError, "silvan-text"):
            verify_manifest(manifest, Path("silvan-core-1.0.0-rc.2.crate"),
                            {"silvan-core": sibling["version"], "silvan-text": "1.0.0"})

    def test_patch_reuses_an_unchanged_sibling_at_its_declared_version(self):
        app = {"name": "silvan", "version": "0.4.1"}
        schema = {"name": "silvan-schema", "version": "0.4.0"}
        config = {"package": app, "members": ["crates/silvan", "crates/silvan-schema"],
                  "dependencies": {"silvan-schema": {"version": "0.4.0"}}}
        versions = verify_versions(config, {"packages": [app, schema]}, {"package": [app, schema]})
        manifest = {"package": app, "dependencies": {"silvan-schema": {"version": "0.4.0"}}}
        archive = Path("silvan-0.4.1.crate")
        verify_manifest(manifest, archive, versions)
        manifest["dependencies"]["silvan-schema"]["version"] = "0.4.1"
        with self.assertRaisesRegex(ValueError, "silvan-schema"):
            verify_manifest(manifest, archive, versions)

    def test_dependency_failures_identify_package_and_remedy(self):
        package = {"name": "sample", "version": "1.2.3", "license": "MIT", "source": "registry"}
        changed = licenses([package | {"license": "GPL-3.0-only"}])
        error, = compare_licenses(licenses([package]), changed)
        self.assertIn("sample 1.2.3: MIT -> GPL-3.0-only", error)
        self.assertIn("Review", error)
        entry = {"package": package, "advisory": {"id": "TEST-1", "title": "fixture"},
                 "versions": {"patched": [">=1.2.4"]}}
        findings = advisories({"vulnerabilities": {"list": [entry]}, "warnings": {"yanked": [{"package": package}]}})
        self.assertEqual(list(findings), [
            ("vulnerability", "sample 1.2.3: vulnerability TEST-1 fixture. Upgrade to >=1.2.4."),
            ("yanked", "sample 1.2.3: yanked. Update the parent dependency or replace the crate."),
        ])

    def test_asset_inventory_requires_notices_and_rejects_drift(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            shutil.copytree(ROOT / "assets", root / "assets")
            for name in SOURCE_FIXTURES:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / name, root / name)
            shutil.copyfile(ROOT / "LICENSE", root / "LICENSE")
            verify(root)
            extra = root / "assets/unreviewed.svg"
            extra.write_text("<svg/>")
            with self.assertRaisesRegex(ValueError, "unreviewed"):
                verify(root)
            extra.unlink()
            (root / "assets/fonts/Inter-LICENSE").write_text("changed")
            with self.assertRaisesRegex(ValueError, "checksum"):
                verify(root)

    def test_budget_gate_requires_metrics_and_detects_regressions(self):
        budgets = {"portable_ceilings": {"list.max_live_nodes": 52}, "exact": {}, "ceilings": {}}
        errors = runner.evaluate({"list.max_live_nodes": 53}, budgets, False, False)
        self.assertTrue(any("list.max_live_nodes" in msg for msg in errors))
        self.assertTrue(any("missing slug 8x" in msg for msg in errors))

    def test_dashboard_gate_checks_replay_and_cache_reuse_on_all_machines(self):
        budgets = json.loads((ROOT / "benchmarks/budgets.json").read_text())
        metrics = {
            "dashboard.warm_frames": 64,
            "dashboard.warm_surface_passes": 96,
            "dashboard.warm_instance_allocations": 0,
            "dashboard.warm_restyles": 0,
            "dashboard.warm_instance_bytes": 236456,
            "dashboard.instance_written_bytes": 236456,
            "dashboard.instance_payload_bytes": 2808872,
            "dashboard.instance_write_calls": 64,
            "dashboard.instance_changed_ranges": 543,
            "dashboard.warm_glyph_and_path_bytes": 0,
            "dashboard.readback_frame_p95_ms": 20,
        }
        for stage in ("instance_upload", "finish", "submit", "map_request", "wait",
                      "map_finish", "pixel_copy", "unmap"):
            metrics[f"dashboard.{stage}_p95_ms"] = 0.01

        def dashboard_errors(sample, timed=False):
            return [e for e in runner.evaluate(sample, budgets, timed, False) if "dashboard." in e]

        self.assertFalse(dashboard_errors(metrics))
        self.assertTrue(dashboard_errors(metrics | {"dashboard.instance_write_calls": 500}))
        self.assertTrue(dashboard_errors(metrics | {"dashboard.instance_written_bytes": 2808872,
                                                    "dashboard.warm_instance_bytes": 2808872}))
        self.assertTrue(dashboard_errors({k: v for k, v in metrics.items() if k != "dashboard.wait_p95_ms"}))
        self.assertTrue(any("readback_frame_p95_ms" in e for e in dashboard_errors(metrics, True)))
        for key in metrics:
            if key.startswith("dashboard.warm_"):
                with self.subTest(metric=key):
                    self.assertTrue(dashboard_errors(metrics | {key: metrics[key] + 1}))
                    self.assertTrue(dashboard_errors({k: v for k, v in metrics.items() if k != key}))

    def test_long_notes_gate_checks_each_reflow_and_the_median_p95(self):
        budgets = json.loads((ROOT / "benchmarks/budgets.json").read_text())
        sample = {f"{size}.{key}": value for size in (1, 100, 1000)
                  for key, value in (("max_shapes", 0), ("max_reflows", 0), ("p95_us", 500))}
        trials = {op: [sample.copy() for _ in range(3)] for op in ("edit", "caret")}
        trials["edit"][0]["1000.p95_us"] = 9000
        self.assertFalse(runner.check_long_notes(trials, budgets, True)[1])
        trials["edit"][1]["1000.p95_us"] = 9000
        self.assertTrue(runner.check_long_notes(trials, budgets, True)[1])
        self.assertFalse(runner.check_long_notes(trials, budgets, False)[1])
        trials["caret"][0]["100.max_reflows"] = 1
        trials["edit"][2]["1.max_shapes"] = 2
        self.assertEqual(len(runner.check_long_notes(trials, budgets, False)[1]), 2)

    def test_editor_gate_detects_missing_work_and_cross_window_frames(self):
        sample = dict.fromkeys(runner.EDIT_COUNTS, 0)
        sample.update(editor_frames=1, present_ms=5, nodes_visited=2, nodes_restyled=2)
        self.assertFalse(runner.check_edit("color", "warm", sample))
        for op, change in [("color", {"paragraphs_shaped": 1}), ("color", {"layout_passes": 1}),
                           ("color", {"nodes_visited": 1000, "nodes_restyled": 999}),
                           ("resize", {"stylesheets_compiled": 1, "layout_passes": 1}),
                           ("grapheme", {"paragraphs_shaped": 0}), ("stylesheet", {"stylesheets_compiled": 0}),
                           ("color", {"preview_frames": 1})]:
            with self.subTest(op=op, change=change):
                self.assertTrue(runner.check_edit(op, "cold", sample | change))
        del sample["instance_bytes"]
        self.assertTrue(runner.check_edit("color", "warm", sample))


if __name__ == "__main__":
    unittest.main()
