"""Negative checks for the release gates."""
import importlib.util
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from verify_assets import SOURCE_FIXTURES, verify

spec = importlib.util.spec_from_file_location("benchmarks_run", ROOT / "benchmarks/run.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class ReleaseChecks(unittest.TestCase):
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
