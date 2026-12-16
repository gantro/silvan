"""Verify the frozen CPU and producer traces without requiring a local adapter."""
import json
import math
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "benchmarks"))
from cad import BUDGETS
from collect import parse
from validate import evaluate, exceeds, percentiles
import update
import assembly
import geometry
import live_views
import commands
import docking
import properties
import compare_inspector
import repeat_commands
import devices

RESULTS = ROOT / "benchmarks/results/v0.6.0/9c0c4f1/windows-dx12"


class DeviceChecks(unittest.TestCase):
    def report(self, name="devices"):
        path = RESULTS.parents[1] / f"m8/windows-dx12/{name}.json"
        return json.loads(path.read_text(encoding="utf-8"))

    def test_input_build_regression_reports(self):
        revision = self.report()["revision"]
        for runner in (commands, docking, properties):
            report = self.report(runner.__name__)
            self.assertEqual(report["revision"], revision)
            self.assertTrue(report["reference"])
            self.assertEqual(runner.evaluate(report), report["summary"])
            self.assertEqual(report["summary"]["failures"], [])
        pairs = self.report("paired")
        self.assertEqual(pairs["revision"], revision)
        self.assertEqual(pairs["candidate"], "m8")
        self.assertEqual(compare_inspector.audit(pairs), pairs["summary"])
        repeat = self.report("command-repeat")
        self.assertEqual(repeat["revision"], revision)
        self.assertEqual(repeat_commands.evaluate(repeat), repeat["summary"])
        for case in repeat["summary"].values():
            self.assertEqual(case["m8"]["passes"], 15)
        hashes = pairs["executables_sha256"]
        hashes["m8"]["commands"] = hashes["m7"]["commands"]
        with self.assertRaisesRegex(ValueError, "distinct builds"):
            compare_inspector.audit(pairs)

    def test_recorded_input(self):
        report = self.report()
        self.assertEqual(devices.audit(report), report["summary"])
        report["runs"][3]["point"] = report["runs"][3]["point"][1:]
        with self.assertRaisesRegex(ValueError, "trace mismatch"):
            devices.audit(report)

    def test_reject_reordered_stroke_with_consistent_digests(self):
        report = self.report()
        trace = report["traces"]["comma"]
        trace[32], trace[33] = trace[33], trace[32]
        for run in report["runs"]:
            run["comma"] = devices.digest(trace)
        with self.assertRaisesRegex(ValueError, "pen order"):
            devices.audit(report)


class PropertyChecks(unittest.TestCase):
    def report(self, name="properties"):
        path = RESULTS.parents[1] / f"m7/windows-dx12/{name}.json"
        return json.loads(path.read_text(encoding="utf-8"))

    def test_all_b6_reports(self):
        revision = self.report()["revision"]
        for runner in (properties, commands, docking):
            report = self.report(runner.__name__)
            self.assertTrue(report["reference"])
            self.assertEqual(report["revision"], revision)
            self.assertEqual(report["summary"], runner.evaluate(report))
            self.assertEqual(report["summary"]["failures"], [])

    def test_paired_b6_reports(self):
        report = self.report("paired")
        self.assertEqual(report["revision"], self.report()["revision"])
        self.assertEqual(report["summary"], compare_inspector.audit(report))
        for name in ("commands", "workspace"):
            hashes = report["executables_sha256"]
            self.assertNotEqual(hashes["m6"][name], hashes["m7"][name])
        for case in report["summary"].values():
            self.assertGreaterEqual(case["m7"]["passes"], 4)
        report["runs"][1]["order"].reverse()
        with self.assertRaisesRegex(ValueError, "launch order"):
            compare_inspector.audit(report)

    def test_reject_incomplete_or_incorrect_property_samples(self):
        for name, index, value in [("edit.point", 0, 0), ("apply.comma", 1, True),
                                   ("trace.comma", 0, [35, 0]), ("checks.point", 2, 575),
                                   ("worker.pan.10000", 0, 499999999),
                                   ("worker.pan_access.100000", 2, 1),
                                   ("worker.pan.0", 3, 34), ("worker.pan.1000", 4, 3)]:
            with self.subTest(name=name):
                report = self.report()
                report["runs"][0][name][index] = value
                with self.assertRaises(ValueError):
                    properties.evaluate(report)
        report = self.report()
        del report["runs"][0]["reject.comma"]
        with self.assertRaisesRegex(ValueError, "reject.comma"):
            properties.evaluate(report)

    def test_p95_and_p99_limits_are_independent(self):
        report = self.report()
        for run in report["runs"][:2]:
            run["edit.point"] = [4_000_001] * 256
            run["apply.comma"] = [16_000_001] * 256
            run["pan_access.10000"][-4:] = [8_000_001] * 4
        failures = properties.evaluate(report)["failures"]
        self.assertEqual(len(failures), 3)
        self.assertTrue(any("pan_access.10000 p99" in msg for msg in failures))


class DockChecks(unittest.TestCase):
    def report(self, name="docking"):
        path = RESULTS.parents[1] / f"m6/windows-dx12/{name}.json"
        return json.loads(path.read_text(encoding="utf-8"))

    def test_docking_evidence(self):
        for name, module in [("docking", docking), ("live_views", live_views), ("commands", commands)]:
            report = self.report(name)
            self.assertTrue(report["reference"])
            self.assertEqual(report["summary"], module.evaluate(report))
            self.assertEqual(report["summary"]["failures"], [])
        report = self.report("live_views")
        self.assertTrue(report["docking"])
        report["runs"][2]["docking"][1] = 1
        with self.assertRaisesRegex(ValueError, "orphan"):
            live_views.evaluate(report)

    def test_reject_incorrect_docking_replay(self):
        for key, value in [("scale_cycles", [11, 640, 460]), ("checks", 11), ("trace", [630, 630]),
                           ("native_checks", 99), ("release_ns", False), ("restore_ns", 0)]:
            with self.subTest(key=key):
                report = self.report()
                report["runs"][1][key][0] = value
                with self.assertRaises(ValueError):
                    docking.evaluate(report)
        report = self.report()
        report["runs"][2]["native_ns"].pop()
        with self.assertRaisesRegex(ValueError, "native_ns"):
            docking.evaluate(report)

    def test_docking_requires_four_passes_and_separates_native_creation(self):
        report = self.report()
        for run in report["runs"][:2]:
            for name, limit in docking.LIMITS.items():
                run[name] = [(limit or 500) * 1_000_000 + 1] * len(run[name])
        self.assertEqual(len(docking.evaluate(report)["failures"]), 3)


class CommandChecks(unittest.TestCase):
    def command_report(self):
        path = RESULTS.parents[1] / "m5/windows-dx12/commands.json"
        return json.loads(path.read_text(encoding="utf-8"))

    def test_command_evidence(self):
        report = self.command_report()
        self.assertTrue(report["reference"])
        self.assertEqual(report["summary"], commands.evaluate(report))
        self.assertEqual(report["summary"]["failures"], [])

    def test_commands_reject_incomplete_or_invalid_replays(self):
        for case, value in [("dispatch", 0), ("submenu", True), ("filter", math.nan)]:
            report = self.command_report()
            report["runs"][3][case][0] = value
            with self.assertRaisesRegex(ValueError, case):
                commands.evaluate(report)
        report = self.command_report()
        report["runs"][2]["checks"][1] += 1
        with self.assertRaisesRegex(ValueError, "action count"):
            commands.evaluate(report)
        report = self.command_report()
        report["runs"][0]["filter"].pop()
        with self.assertRaisesRegex(ValueError, "filter"):
            commands.evaluate(report)

    def test_commands_require_four_passing_runs_per_case(self):
        report = self.command_report()
        for name, limit in commands.LIMITS.items():
            for i in range(5):
                report["runs"][i][name] = [limit * 1_000_000 + int(i < 2)] * 256
        self.assertEqual(len(commands.evaluate(report)["failures"]), 3)
        report["runs"][0] = report["runs"][4]
        self.assertEqual(commands.evaluate(report)["failures"], [])


class CadBench(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads((RESULTS / "cad.samples.json").read_text(encoding="utf-8"))
        self.first = self.raw["runs"][0]

    def reject(self, fragment):
        with self.assertRaisesRegex(ValueError, fragment):
            evaluate(self.raw, BUDGETS)

    def test_recorded_baseline(self):
        result = evaluate(self.raw, BUDGETS)
        saved = json.loads((RESULTS / "cad.json").read_text(encoding="utf-8"))
        self.assertEqual(saved.pop("samples_file"), "cad.samples.json")
        self.assertEqual(result, saved)
        self.assertEqual(self.first["tree"]["mounts"]["tree.10000"]["nodes"], 40414)
        self.assertEqual(result["correctness"], "passed")
        self.assertTrue(any(x.startswith("pan.10000 p95") for x in result["failures"]))

    def test_recorded_miss_and_nearest_rank(self):
        self.assertEqual(percentiles(list(range(1, 17)))["p95"], 16 / 1e6)
        self.assertEqual(BUDGETS["assessment_p95_ms"]["pan.10000"], 52.04)
        self.assertEqual(BUDGETS["limits_ms"]["pan.10000"]["p95"], 4)
        self.assertTrue(exceeds([52.04] * 5, 4))
        self.assertFalse(exceeds([4, 4, 4, 4, 5], 4))
        self.assertTrue(exceeds([4, 4, 4, 5, 5], 4))
        for run in self.raw["runs"]:
            for row in run["panes"]["samples"]["pan.10000"]:
                row[2:5] = [10_000, 52_000_000, 30_000]
        result = evaluate(self.raw, BUDGETS)
        self.assertIn("pan.10000 p95 median 52.040000 ms, ceiling 4 ms, 0/5 runs passed",
                      result["failures"])

    def test_frozen_scene(self):
        scene = json.loads((ROOT / "tools/cad/workbench.json").read_text())
        self.assertEqual(scene["seed"], 0x0600)
        self.assertEqual(scene["samples_per_trace"], scene["samples_per_second"] * 60)
        self.assertEqual(scene["draw"], {"vertices": 36, "instances": 10000, "visible_instances": 10000})
        # The outermost corner's distance from either rotation axis stays
        # inside the orthographic volume at every yaw and zoom <= 1.
        self.assertLess(math.hypot(49.5 + 0.65/2, 0.35/2), 54)

    def test_wrong_fixture(self):
        self.raw["fixture_sha256"].pop("tools/cad/probe.rs")
        self.reject("fixture hashes")

    def test_wrong_viewport(self):
        self.raw["sizes"]["panes"] = [800, 720]
        self.reject("wrong viewport")

    def test_missing_group(self):
        del self.first["editor"]
        self.reject("missing or extra group")

    def test_missing_size(self):
        del self.first["panes"]["samples"]["pan.10000"]
        self.reject("missing case")

    def test_missing_measurement(self):
        self.first["tree"]["samples"]["select.1000"].pop()
        self.reject("sample count")

    def test_missing_run(self):
        self.raw["runs"].pop()
        self.reject("missing reference runs")

    def test_incorrect_pick(self):
        self.first["pick"]["samples"]["circle.3"][2][1] += 1
        self.reject("wrong input or result")

    def test_wrong_tree_size(self):
        self.first["tree"]["mounts"]["tree.10000"]["nodes"] -= 1
        self.reject("node count")

    def test_stale_edit(self):
        self.first["editor"]["edits"][2][2] = "12.5"
        self.reject("stale value")

    def test_stale_surface(self):
        self.first["producer"]["frames"][2][2] = 1
        self.reject("producer pixel or lifecycle")

    def test_invalid_measurements(self):
        for value in [-1, math.nan, math.inf, -math.inf, True]:
            with self.subTest(value=value):
                self.first["panes"]["samples"]["pan.10000"][0][3] = value
                self.reject("invalid counters or durations")

    def test_wrong_reference_host(self):
        self.raw["machine"]["cpu"] = "other"
        self.reject("wrong reference hardware")

    def test_wrong_adapter(self):
        self.first["producer"]["adapter"]["adapter"] = "software"
        self.reject("wrong reference adapter")

    def test_unavailable_gpu_time_is_distinct_from_zero(self):
        self.first["producer"]["frames"][0][-1] = None
        self.reject("missing reference GPU timestamp")
        self.raw["reference"] = False
        portable = evaluate(self.raw, BUDGETS)
        self.assertIn("gpu_composition_ns", portable["unavailable"])
        self.assertFalse(portable["timing_budgets_checked"])
        self.first["producer"]["frames"][0][-1] = 0
        self.assertNotIn("gpu_composition_ns", evaluate(self.raw, BUDGETS)["unavailable"])

    def test_duplicate_or_out_of_order_samples(self):
        sample = "sample\tpan.0\t0\t0\t0\t[100,200,300,0,0,0,0,0]"
        with self.assertRaisesRegex(ValueError, "out of order"):
            parse(sample + "\n" + sample)


class BoundedUpdates(unittest.TestCase):
    def setUp(self):
        evidence = RESULTS.parents[1] / "m1/windows-dx12/update.json"
        self.raw = json.loads(evidence.read_text(encoding="utf-8"))
        self.run = self.raw["runs"][0]

    def test_report(self):
        self.assertEqual(update.evaluate(self.raw), self.raw["summary"])

    def test_excess_scans(self):
        self.run["signals"]["10000.10000"]["work"][0] *= 2
        with self.assertRaisesRegex(ValueError, "superlinear"):
            update.evaluate(self.raw)

    def test_retired_callbacks(self):
        self.run["signals"]["1000.500"]["unmount"][3] += 1
        with self.assertRaisesRegex(ValueError, "unmounted"):
            update.evaluate(self.raw)

    def test_damage(self):
        for name in ("editors", "projected", "painted", "layouts", "semantic_visits",
                     "shaped", "raster_bytes", "slug_bytes"):
            with self.subTest(name=name):
                slot = update.PAN.index(name)
                self.run["pan"]["work"][slot] = 1
                with self.assertRaisesRegex(ValueError, "unrelated pan"):
                    update.evaluate(self.raw)
                self.run["pan"]["work"][slot] = 0

    def test_missing_reference(self):
        self.run["pan"]["forced"] = self.run["pan"]["work"]
        with self.assertRaisesRegex(ValueError, "full-refresh"):
            update.evaluate(self.raw)

    def test_mixed_damage(self):
        self.run["pan"]["simultaneous_tree_work"] += 1
        with self.assertRaisesRegex(ValueError, "simultaneous"):
            update.evaluate(self.raw)

    def test_missing_checkpoint(self):
        self.run["replay"]["comparisons"] -= 1
        with self.assertRaisesRegex(ValueError, "incomplete"):
            update.evaluate(self.raw)


class AssemblyChecks(unittest.TestCase):
    def setUp(self):
        evidence = RESULTS.parents[1] / "m2/windows-dx12/assembly.json"
        self.raw = json.loads(evidence.read_text(encoding="utf-8"))
        self.first = self.raw["runs"][0]

    def test_recompute_reference(self):
        self.assertTrue(self.raw["reference"])
        self.assertEqual(assembly.evaluate(self.raw), self.raw["summary"])

    def test_missing_accessibility_or_filter(self):
        for key in ("pan_access.100000", "expand_access.10000", "tenth.100000"):
            with self.subTest(key=key):
                times = self.first["series"].pop(key)
                with self.assertRaisesRegex(ValueError, "missing case"):
                    assembly.evaluate(self.raw)
                self.first["series"][key] = times

    def test_working_set(self):
        for counts in [[39, 100], [37, 513], [30, 34]]:
            self.first["peak"]["100000_access"] = counts
            with self.assertRaisesRegex(ValueError, "peak"):
                assembly.evaluate(self.raw)

    def test_missed_tail_and_slice(self):
        for run in self.raw["runs"][:2]:
            run["series"]["pan.10000"][-3:] = [9_000_000]*3
        self.first["series"]["search_ui.100000"][0] = 8_000_001
        failures = assembly.evaluate(self.raw)["failures"]
        self.assertIn("pan.10000 p99 exceeds 8 ms", failures)
        self.assertIn("search_ui.100000 max exceeds 8 ms", failures)

    def test_missing_cold_trial(self):
        self.raw["cold_100k"].pop()
        with self.assertRaisesRegex(ValueError, "missing trials"):
            assembly.evaluate(self.raw)

    def test_unusable_sample(self):
        self.first["series"]["jump.10000"][0] = math.nan
        with self.assertRaisesRegex(ValueError, "invalid sample"):
            assembly.evaluate(self.raw)

    def test_reference_hardware(self):
        self.raw["machine"]["cpu"] = "unqualified"
        with self.assertRaisesRegex(ValueError, "wrong reference"):
            assembly.evaluate(self.raw)


class GeometryChecks(unittest.TestCase):
    def setUp(self):
        evidence = RESULTS.parents[1] / "m3/windows-dx12/geometry.json"
        self.data = json.loads(evidence.read_text(encoding="utf-8"))
        self.first = self.data["runs"][0]

    def test_reference(self):
        self.assertTrue(self.data["reference"])
        self.assertEqual(geometry.evaluate(self.data), self.data["summary"])
        self.assertEqual(self.data["summary"]["failures"], [])

    def test_missing_series(self):
        for key in ("pick.10000.3.edge", "pick.100000.6.miss", "enclosed", "overlap.all"):
            with self.subTest(key=key):
                saved = self.first["series"].pop(key)
                with self.assertRaisesRegex(ValueError, "missing series"):
                    geometry.evaluate(self.data)
                self.first["series"][key] = saved

    def test_dropped_oracle_case(self):
        self.first["check"]["point"][0] -= 1
        with self.assertRaisesRegex(ValueError, "oracle coverage"):
            geometry.evaluate(self.data)

    def test_changed_area_hits(self):
        self.first["check"]["area"][1] += 1
        with self.assertRaisesRegex(ValueError, "result drift"):
            geometry.evaluate(self.data)

    def test_precision(self):
        values = self.first["check"]["precision"]
        for index, rejected in enumerate((62, 143, 0.01001, 0.25001, 2)):
            old, values[index] = values[index], rejected
            with self.assertRaisesRegex(ValueError, "precision"):
                geometry.evaluate(self.data)
            values[index] = old

    def test_missing_index_memory(self):
        self.first["build"]["100000"][1] = 0
        with self.assertRaisesRegex(ValueError, "memory"):
            geometry.evaluate(self.data)

    def test_invalid_timing(self):
        self.first["series"]["enclosed"][0] = math.inf
        with self.assertRaisesRegex(ValueError, "timing"):
            geometry.evaluate(self.data)

    def test_two_slow_runs_fail(self):
        for trial in self.data["runs"][:2]:
            trial["series"]["crossing"][-13:] = [4_000_001] * 13
        self.assertIn("crossing p95 exceeds 4 ms", geometry.evaluate(self.data)["failures"])


class LiveViewChecks(unittest.TestCase):
    def setUp(self):
        evidence = RESULTS.parents[1] / "m4/windows-dx12/live_views.json"
        self.data = json.loads(evidence.read_text(encoding="utf-8"))
        self.first = self.data["runs"][0]

    def test_reference(self):
        self.assertTrue(self.data["reference"])
        self.assertEqual(live_views.evaluate(self.data), self.data["summary"])
        self.assertEqual(self.data["summary"]["failures"], [])

    def test_missing_samples(self):
        for key in ("pipeline_ns", "ready_ns", "composition_ns"):
            last = self.first[key].pop()
            with self.assertRaisesRegex(ValueError, "invalid " + key):
                live_views.evaluate(self.data)
            self.first[key].append(last)

    def test_invalid_clock(self):
        self.first["ready_ns"][0] = math.inf
        with self.assertRaisesRegex(ValueError, "invalid ready_ns"):
            live_views.evaluate(self.data)

    def test_idle_submission(self):
        self.first["idle_frames"] = 1
        with self.assertRaisesRegex(ValueError, "unrelated submission"):
            live_views.evaluate(self.data)

    def test_stale_revision(self):
        self.first["trace"][-1][-1] = 479
        with self.assertRaisesRegex(ValueError, "incorrect lifecycle"):
            live_views.evaluate(self.data)

    def test_missing_device(self):
        self.first["checks"][-1] -= 1
        with self.assertRaisesRegex(ValueError, "incorrect lifecycle"):
            live_views.evaluate(self.data)

    def test_two_slow_runs_fail(self):
        for trial in self.data["runs"][:2]:
            trial["ready_ns"][-6:] = [100_000_001] * 6
        self.assertTrue(live_views.evaluate(self.data)["failures"])


if __name__ == "__main__":
    unittest.main()
