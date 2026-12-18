"""Recompute M9 and M10 evidence and exercise failure decisions without a GPU."""
import copy
import csv
import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/"benchmarks"))
import workbench as bench
import compare_inspector
import properties
import repeat_release

RESULTS = ROOT / "benchmarks/results/v0.6.0/m9/windows-dx12"


class WorkbenchChecks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.initial = json.loads((RESULTS/"initial/frames.json").read_text())
        name = cls.initial["trials"][0]["file"]
        cls.trace = gzip.decompress((RESULTS/"initial"/name).read_bytes()).decode()
        cls.session = (RESULTS/"endurance.txt").read_text()

    def test_recompute_reports(self):
        bench.audit(RESULTS/"initial")
        bench.audit(RESULTS)
        bench.audit(RESULTS/"recheck")
        def report(name):
            return json.loads((RESULTS/(name+".json")).read_text())
        measured = report("frames")
        self.assertTrue(measured["summary"]["full_sampling"])
        self.assertFalse(measured["summary"]["failures"])
        self.assertEqual(sum(t["intended"] for t in measured["trials"]), 1_440_000)
        self.assertEqual(len(report("resize")["samples"]), 4)
        self.assertEqual(report("monitor-walk")["displays"], 2)
        self.assertFalse(report("lifecycle")["endurance"]["failures"])
        self.assertTrue(report("lifecycle")["launch_ok"])
        self.assertEqual(len(report("substitute")["runs"]), 512)
        self.assertFalse(report("run")["failures"])

    def test_packaged_shader_matches_the_frozen_fixture(self):
        self.assertEqual((ROOT/"examples/cad_workbench/studio/boxes.wgsl").read_text(),
                         (ROOT/"tools/cad/boxes.wgsl").read_text())

    def test_release_regression_replays(self):
        initial = RESULTS/"release"
        followup = RESULTS/"performance"/"release"
        final = RESULTS/"performance"/"final"/"release"
        for folder in (initial, followup, final):
            comparison = repeat_release.comparison(folder)
            self.assertEqual(comparison, json.loads((folder/"comparison.json").read_text()))
            self.assertFalse(comparison["budget_failures"])
        old = repeat_release.probe_summary(initial)
        original = repeat_release.comparison(initial)["above_five_percent"]
        flagged = {k for k in original if k in old and old[k]["above_five_percent"]}
        self.assertEqual(flagged, {"updates.style_layout_p95_ms", "p1_list.pixel_copy_p95_ms",
                                   "p1_list.map_request_p95_ms", "p1_list.map_finish_p95_ms"})
        for folder in (followup, final):
            measured = repeat_release.probe_summary(folder)
            self.assertEqual(measured, json.loads((folder/"probe-summary.json").read_text()))
            self.assertTrue(flagged <= measured.keys())
            repeats = json.loads((folder/"companions.json").read_text())["runs"]
            self.assertEqual(len(repeats), 10)
            for i, row in enumerate(repeats):
                version = ("current", "base", "base", "current")[i % 4]
                self.assertEqual(row["version"], version)
                self.assertFalse(row["failures"])
                self.assertEqual(row["metrics"]["dashboard.warm_frames"], 64)
                self.assertEqual(len(row["editor_edits"]), 12)
        reverse = repeat_release.probe_summary(final, reverse=True)
        self.assertEqual(reverse.keys(), measured.keys())
        for k in flagged:
            self.assertFalse(measured[k]["above_five_percent"], k)
            self.assertFalse(reverse[k]["above_five_percent"], k)
        repeated = {k for k in comparison["above_five_percent"] if k in measured and
                    measured[k]["above_five_percent"] and reverse[k]["above_five_percent"]}
        self.assertEqual(repeated, {"list.wait_p95_ms", "canvas.prepare_p95_ms"})

    def test_list_wait_and_canvas_stage_profiles(self):
        folder = RESULTS/"performance"/"final"/"release"
        profile = json.loads((folder/"stages.json").read_text())
        self.assertEqual(len(profile["runs"]), 10)
        self.assertEqual(profile["warmup"], 32)
        self.assertEqual(len(set(profile["sha256"].values())), 2)
        for i, pair in enumerate(profile["runs"]):
            tag = ("current", "base", "base", "current")[i % 4]
            control = json.loads((folder/f"{tag}-1.json").read_text())
            self.assertEqual(pair["version"], tag)
            self.assertEqual(profile["revisions"][tag], control["revision"])
            self.assertEqual(profile["machine"], control["machine"])
            for name, count in (("list", 5), ("canvas", 4)):
                self.assertEqual(len(pair[name]), 32+256)
                for row in pair[name]:
                    self.assertEqual(len(row), count)
                    self.assertTrue(all(isinstance(v, int) and v >= 0 for v in row))
                    if name == "canvas":
                        self.assertEqual(sum(row[:-1]), row[-1])
                    else:
                        self.assertLessEqual(sum(row[:-1]), row[-1])

    def test_pre_optimization_heap_control(self):
        folder = RESULTS/"performance"
        before = json.loads((folder/"before-endurance.json").read_text())
        baseline = bench.endurance((folder/"before-endurance.txt").read_text(), 300)
        self.assertEqual(before["endurance"], baseline)
        self.assertFalse(baseline["failures"])
        self.assertFalse(baseline["full_duration"])
        final = json.loads((folder/"final"/"lifecycle.json").read_text())
        self.assertNotEqual(before["executable_sha256"], final["executable_sha256"])
        self.assertEqual(baseline["counts"], final["endurance"]["counts"])

    def test_probe_summary_rejects_unpaired_or_incomplete_data(self):
        original = RESULTS/"release"
        with tempfile.TemporaryDirectory() as temp:
            dest = Path(temp)
            for tag in ("base", "current"):
                name = f"{tag}-1.json"
                (dest/name).write_bytes((original/name).read_bytes())
            source = json.loads((original/"probes.json").read_text())
            for key in ("version", "machine", "metrics", "runs"):
                bad = copy.deepcopy(source)
                row = bad["runs"][0]
                if key == "version":
                    row["version"] = "base"
                elif key == "machine":
                    row["machine"].pop("driver")
                elif key == "metrics":
                    row["metrics"].pop("updates.style_layout_p95_ms")
                else:
                    bad["runs"].pop()
                (dest/"probes.json").write_text(json.dumps(bad))
                with self.assertRaises(ValueError):
                    repeat_release.probe_summary(dest)

    def test_paired_controls(self):
        folder = RESULTS/"performance"
        for directory in (folder, folder/"final"):
            report = json.loads((directory/"paired.json").read_text())
            self.assertEqual(compare_inspector.audit(report), report["summary"])
            release = json.loads((directory/"release/current-1.json").read_text())
            self.assertEqual(report["revision"], release["revision"])
        costs = json.loads((folder/"build-pairs.json").read_text())
        self.assertEqual(len(costs["runs"]), 5)
        for i, pair in enumerate(costs["runs"]):
            self.assertEqual(pair["order"], ["m9", "base"] if i % 2 else ["base", "m9"])
            self.assertEqual(pair["base"]["revision"], repeat_release.BASE)
            for tag in pair["order"]:
                self.assertEqual(pair[tag]["rebuilt"], ["build-probe"])
                self.assertEqual(len(pair[tag]["template_edits_ns"]), 5)
                self.assertGreater(min([pair[tag]["clean_ns"], *pair[tag]["template_edits_ns"]]), 0)

    def test_property_repeats_use_the_paired_workbench_binaries(self):
        folder = RESULTS/"performance"/"final"
        controls = json.loads((folder/"paired.json").read_text())
        repeat = json.loads((folder/"properties-repeat.json").read_text())
        self.assertEqual(repeat["revision"], controls["revision"])
        self.assertEqual(repeat["kit_sha256"], controls["kit_sha256"])
        self.assertEqual(len(repeat["runs"]), 10)
        for i, pair in enumerate(repeat["runs"]):
            self.assertEqual(pair["order"], ["m8", "m9"] if i % 2 else ["m9", "m8"])
        for tag in ("m8", "m9"):
            self.assertEqual(repeat["executables_sha256"][tag],
                             controls["executables_sha256"][tag]["cad_workbench"])
            for start in (0, 5):
                group = [r[tag] for r in repeat["runs"][start:start+5]]
                summary = properties.evaluate(dict(controls, sizes=properties.SIZES,
                                                   delay_ms=500, runs=group))
                self.assertFalse(summary["failures"])

    def test_integrated_rerun_uses_one_candidate(self):
        folder = RESULTS/"performance"/"final"
        bench.audit(folder)
        def report(name):
            return json.loads((folder/(name+".json")).read_text())
        revision = report("release/current-1")["revision"]
        for name in ("update", "assembly", "geometry", "live_views", "devices",
                     "paired", "build", "frames", "lifecycle"):
            self.assertEqual(report(name)["revision"], revision)
        self.assertEqual(report("frames")["executable_sha256"], report("lifecycle")["executable_sha256"])
        self.assertFalse(report("frames")["summary"]["full_sampling"])
        self.assertFalse(report("lifecycle")["endurance"]["full_duration"])

    def test_windows_review_replay(self):
        folder = RESULTS/"review"
        bench.audit(folder)
        bench.audit(folder/"repeat")

        def report(name):
            return json.loads((folder/(name+".json")).read_text(encoding="utf-8"))

        lifecycle = report("lifecycle")
        first = report("frames")
        repeat = report("repeat/frames")
        for run in (first, repeat, report("resize")):
            self.assertEqual(run["executable_sha256"], lifecycle["executable_sha256"])
            self.assertEqual(run["revision"], lifecycle["revision"])
        for series in (first, repeat):
            self.assertTrue(series["summary"]["full_sampling"])
            self.assertEqual(len(series["trials"]), 40)
        self.assertEqual(first["summary"]["failures"], ["pan.1.late"])
        self.assertEqual(repeat["summary"]["failures"], [])
        self.assertFalse(any(t["late_indices"] for t in repeat["trials"]))
        self.assertTrue(lifecycle["launch_ok"])
        self.assertEqual(lifecycle["scenario"]["failures"], [])
        self.assertEqual(lifecycle["endurance"]["failures"], [])
        self.assertEqual(lifecycle["endurance"]["cycles"], 1000)
        self.assertFalse(lifecycle["endurance"]["full_duration"])

        for name in ("update", "assembly", "geometry", "live_views", "commands", "docking",
                     "properties", "devices", "run", "build", "cad"):
            self.assertEqual(report(name)["revision"], lifecycle["revision"], name)
        self.assertEqual(report("run")["failures"], [])
        self.assertEqual(report("controls")["nonzero"], ["cad"])
        self.assertCountEqual([f.split()[0] for f in report("cad")["failures"]],
                              ["select.10000", "toggle.10000"])

    def test_frozen_windows_candidate(self):
        folder = RESULTS/"candidate"
        bench.audit(folder)

        def report(name):
            return json.loads((folder/(name+".json")).read_text(encoding="utf-8"))

        frames = report("frames")
        lifecycle = report("lifecycle")
        previous = json.loads((RESULTS/"b8-repaint/lifecycle.json").read_text())
        self.assertEqual(frames["revision"], "b0f535c0a811+b7b92fa91e10a35c")
        for name in ("resize", "lifecycle", "update", "assembly", "geometry", "live_views",
                     "commands", "docking", "properties", "devices", "run", "build", "legacy",
                     "cad", "release/current-1"):
            self.assertEqual(report(name)["revision"], frames["revision"], name)
        for run in (frames, report("resize"), lifecycle):
            self.assertEqual(run["executable_sha256"], previous["executable_sha256"])
            self.assertEqual(run["fixture_sha256"], previous["fixture_sha256"])
            self.assertTrue(run["reference"])
        self.assertTrue(frames["summary"]["full_sampling"])
        self.assertEqual(len(frames["trials"]), 40)
        self.assertFalse(any(t["failures"] for t in frames["trials"]))
        pans = [t for t in frames["trials"] if t["kind"] == "pan" and t["scale"] == 1]
        self.assertEqual([(len(t["late_indices"]), t["delivered"]-1) for t in pans],
                         [(4, 3594)] + [(0, 3600)]*4)
        self.assertEqual(len(report("resize")["samples"]), 4)
        self.assertTrue(lifecycle["launch_ok"])
        self.assertFalse(lifecycle["scenario"]["failures"])
        self.assertEqual(lifecycle["crop_sha256"], previous["crop_sha256"])
        session = lifecycle["endurance"]
        self.assertFalse(session["failures"])
        self.assertFalse(session["full_duration"])
        self.assertEqual(session["cycles"], 1000)
        self.assertEqual(session["counts"], previous["endurance"]["counts"])
        self.assertEqual(session["redraw"], previous["endurance"]["redraw"])
        self.assertEqual(session["windows"]["working_set"]["median_change"], 6_197_248)
        rows = (folder/"endurance.txt").read_text().splitlines()
        heap = {int(r[1]): int(r[3]) for r in csv.reader(rows, delimiter="\t") if r[0] == "checkpoint"}
        self.assertEqual(heap[1000]-heap[100], -40)
        self.assertEqual(heap[950]-heap[50], -3216)
        self.assertFalse(report("run")["failures"])
        self.assertEqual(report("controls")["nonzero"], ["cad"])
        self.assertCountEqual([f.split()[0] for f in report("cad")["failures"]],
                              ["select.10000", "toggle.10000"])

    def test_frozen_candidate_release_controls(self):
        folder = RESULTS/"candidate/release"
        comparison = repeat_release.comparison(folder)
        self.assertEqual(comparison, json.loads((folder/"comparison.json").read_text()))
        self.assertFalse(comparison["budget_failures"])
        probes = repeat_release.probe_summary(folder)
        self.assertEqual(probes, json.loads((folder/"probe-summary.json").read_text()))
        reverse = repeat_release.probe_summary(folder, reverse=True)
        self.assertEqual(probes.keys(), reverse.keys())
        changes = comparison["above_five_percent"].keys()
        repeated = {k for k in changes & probes.keys()
                    if probes[k]["above_five_percent"] and reverse[k]["above_five_percent"]}
        self.assertEqual(repeated, {"p1_list.submit_p95_ms", "p2_cards.wait_p95_ms",
                                    "canvas.instance_upload_p95_ms", "canvas.map_request_p95_ms",
                                    "canvas.pixel_copy_p95_ms"})
        companions = json.loads((folder/"companions.json").read_text())
        rows = companions["runs"]
        self.assertEqual(len(rows), 10)
        for i, row in enumerate(rows):
            tag = ("current", "base", "base", "current")[i % 4]
            self.assertEqual(row["version"], tag)
            self.assertEqual(row["revision"], json.loads((folder/f"{tag}-1.json").read_text())["revision"])
            self.assertFalse(row["failures"])
            self.assertEqual(len(row["editor_edits"]), 12)
            self.assertEqual(row["metrics"]["dashboard.warm_frames"], 64)
            self.assertFalse(changes - probes.keys() - repeat_release.metrics(row).keys())
        notes = json.loads((folder/"notes.json").read_text())
        self.assertEqual(len(notes["runs"]), 20)
        for i, row in enumerate(notes["runs"]):
            tag = ("base", "current", "current", "base")[i % 4]
            self.assertEqual(row["version"], tag)
            self.assertEqual(notes["sha256"][tag], companions["sha256"][tag]["editor_long_notes.exe"])
            self.assertFalse(row["failures"])
            trials = row["long_notes"]["trials"]["caret"]
            self.assertEqual(len(trials), 3)
            self.assertEqual(median(t["100.p95_us"] for t in trials),
                             row["long_notes"]["median_p95_us"]["caret"]["100"])

    def test_candidate_readback_profile(self):
        folder = RESULTS/"candidate/release"
        profile = json.loads((folder/"readback.json").read_text())
        self.assertEqual(len(profile["runs"]), 10)
        self.assertEqual(profile["warmup"], 32)
        self.assertEqual(len(set(profile["sha256"].values())), 2)
        for i, run in enumerate(profile["runs"]):
            tag = ("current", "base", "base", "current")[i % 4]
            control = json.loads((folder/f"{tag}-1.json").read_text())
            self.assertEqual(run["version"], tag)
            self.assertEqual(profile["revisions"][tag], control["revision"])
            self.assertEqual(profile["machine"], control["machine"])
            for case in ("list", "p1_list", "p2_cards", "canvas"):
                self.assertEqual(len(run[case]), 32+256)
                for row in run[case]:
                    self.assertEqual(len(row), len(profile["columns"]))
                    self.assertTrue(all(type(v) is int and v >= 0 for v in row))

    def test_b8_retirement_replay(self):
        folder = RESULTS/"b8-retirement"
        bench.audit(folder)
        report = json.loads((folder/"lifecycle.json").read_text())
        session = report["endurance"]
        self.assertTrue(report["launch_ok"])
        self.assertFalse(session["full_duration"])
        self.assertFalse(session["failures"])
        self.assertEqual(session["cycles"], 1000)
        self.assertEqual(session["device_recoveries"], 51)
        self.assertEqual(session["redraw"]["idle_intervals"], session["cycles"])
        self.assertEqual(sum(session["redraw"]["first_causes"].values()),
                         session["redraw"]["presentations"])
        raw = (folder/"endurance.txt").read_text()
        rows = [line.split("\t") for line in raw.splitlines()]
        points = [r for r in rows if r[0] == "checkpoint"]
        # Compare the ten post-recovery checkpoints separately from mid-cycle samples.
        for phase, change in ((0, -2352), (50, 11296)):
            subset = [p for p in points if int(p[1]) % 100 == phase]
            self.assertEqual(len(subset), 10)
            for key in ("mutex", "section", "mapped"):
                values = [json.loads(p[10])[key] for p in subset]
                self.assertEqual(len(set(values)), 1, key)
            self.assertEqual(int(subset[-1][3])-int(subset[0][3]), change)

    def test_b8_diagnostics_distinguish_native_queues_and_uia(self):
        evidence = json.loads((RESULTS/"b8-retirement/diagnostics.json").read_text())
        for kind, totals in evidence["d3d12"]["process_handles"].items():
            delta = 2 if kind == "direct_queue" else 0
            self.assertEqual(totals, [totals[0] + i*delta for i in range(6)], kind)
        runs = evidence["uia"]["runs"]
        def growth(name):
            samples = {row[0]: row[1] for row in runs[name]["checkpoints"]}
            return samples[40] - samples[20]
        self.assertGreater(growth("normal_dispatch"), growth("skip_focus_notifications"))
        self.assertGreater(growth("no_ole_drop_target"), 0)
        self.assertLessEqual(growth("multithreaded_apartment_no_ole_drop_target"), 0)
        recovery = evidence["recovery"]
        self.assertEqual(recovery["eager_120_cycles"].count("trace requested 2"), 1)
        self.assertEqual(recovery["eager_120_cycles"][-1], "trace reopened 2")
        wait, frame, begin, end = [row.split("\t") for row in recovery["after_idle_fix"][-4:]]
        self.assertEqual([r[2] for r in (wait, frame, begin, end)],
                         ["recovery-wait", "present", "idle-begin", "idle-end"])
        self.assertEqual(frame[7], "device-recovery")
        self.assertEqual([int(r[4]) for r in (wait, frame, begin, end)], [22, 23, 23, 23])

    def test_b8_repaint_replay(self):
        folder = RESULTS/"b8-repaint"
        bench.audit(folder)
        report = json.loads((folder/"lifecycle.json").read_text())
        previous = json.loads((RESULTS/"b8-retirement/lifecycle.json").read_text())
        self.assertTrue(report["launch_ok"])
        self.assertEqual(report["crop_sha256"], previous["crop_sha256"])
        session = report["endurance"]
        self.assertEqual(session["counts"], previous["endurance"]["counts"])
        self.assertEqual(session["cycles"], 1000)
        self.assertEqual(session["device_recoveries"], 51)
        self.assertEqual(session["redraw"]["idle_intervals"], session["cycles"])
        self.assertFalse(session["failures"])
        self.assertFalse(session["full_duration"])
        for key in ("mutex", "section", "mapped"):
            counters = session["windows"][key]
            self.assertEqual(counters["low"], counters["high"], key)

    def test_b8_eight_hour_windows_run(self):
        folder = RESULTS/"b8-eight-hour"
        bench.audit(folder)
        report = json.loads((folder/"lifecycle.json").read_text())
        candidate = json.loads((RESULTS/"candidate/lifecycle.json").read_text())
        for key in ("executable_sha256", "fixture_sha256", "crop_sha256", "recovered"):
            self.assertEqual(report[key], candidate[key], key)
        self.assertTrue(report["reference"] and report["launch_ok"])
        self.assertIn("--full", report["command"])
        self.assertFalse(report["scenario"]["failures"])
        session = report["endurance"]
        self.assertTrue(session["full_duration"])
        self.assertGreaterEqual(session["elapsed_ms"], 28_800_000)
        self.assertFalse(session["failures"])
        self.assertEqual(session["cycles"], 1000)
        self.assertEqual(session["device_recoveries"], 51)
        self.assertEqual(session["counts"], candidate["endurance"]["counts"])
        self.assertEqual(session["counts"]["access_adapters"], 1)
        self.assertEqual(session["redraw"]["idle_intervals"], 1000)
        self.assertEqual(session["redraw"]["first_causes"],
                         {"style": 1, "focus-lost": 1000, "device-recovery": 51})

        # The first and last five samples have opposite majorities of recovery cycles.
        # Verify the like-phase comparisons in the report against the original samples.
        with (folder/"endurance.txt").open(encoding="utf-8") as trace:
            points = [r for r in csv.reader(trace, delimiter="\t") if r[0] == "checkpoint"]
        for phase, heap_delta, ws_mib, commit_mib in ((50, 64, 1.35, 1.39), (0, 872, 3.18, 3.58)):
            samples = [p for p in points if int(p[1]) % 100 == phase]
            self.assertEqual(len(samples), 10)
            self.assertEqual(int(samples[-1][3])-int(samples[0][3]), heap_delta)
            for values, expected in (([int(p[9]) for p in samples], ws_mib),
                                     ([json.loads(p[10])["private_commit"] for p in samples], commit_mib)):
                delta = median(values[-5:])-median(values[:5])
                self.assertEqual(round(delta/2**20, 2), expected)

    def test_b8_functional_matrix(self):
        frozen = json.loads((RESULTS/"b8-eight-hour/lifecycle.json").read_text())
        hosted = RESULTS.parent/"hosted"
        cases = [(RESULTS/"functional-100", "dx12"), (hosted/"macos-metal", "metal")]
        cases.extend((hosted/f"{display}-{backend}", backend)
                     for display in ("x11", "wayland") for backend in ("vulkan", "gl"))
        for folder, backend in cases:
            with self.subTest(folder=folder):
                bench.audit(folder)
                report = json.loads((folder/"lifecycle.json").read_text(encoding="utf8"))
                self.assertEqual(report["backend"], backend)
                self.assertEqual(report["fixture_sha256"], frozen["fixture_sha256"])
                self.assertEqual(report["recovered"], frozen["recovered"])
                self.assertIs(report["reference"], backend == "dx12")
                if report["reference"]:
                    self.assertEqual(report["executable_sha256"], frozen["executable_sha256"])
                    self.assertIs(report["launch_ok"], True)
                else:
                    self.assertIsNone(report["launch_ok"])
                    self.assertEqual(report["display"], "GitHub hosted "+folder.name.split("-")[0])
                for name, cycles, recoveries in (("scenario", 2, 1), ("endurance", 100, 6)):
                    sample = report[name]
                    self.assertEqual(sample["cycles"], cycles)
                    self.assertEqual(sample["device_recoveries"], recoveries)
                    self.assertEqual(sample["redraw"]["idle_intervals"], cycles)
                    self.assertFalse(sample["failures"])
                    self.assertFalse(sample["full_duration"])
                    self.assertIn("heap", sample["growth"])
                    if backend in ("gl", "metal"):
                        self.assertEqual(sample["unavailable"], ["gpu"])
                        self.assertNotIn("gpu", sample["growth"])
                    else:
                        self.assertIn("gpu", sample["growth"])

    def test_pending_focus_paint_must_complete_before_idle(self):
        # The host lost focus while opening the documents. On a busy runner
        # that paint can still be queued when the GPU drain completes.
        lines = [
            "redraw 0 present 10 1 4 9 style open 1 3 - 0",
            "redraw 1 redraw-wait 20 1 4 9 focus-lost focus-lost 11 12 focus-gained 19",
            "redraw 1 present 25 2 21 24 focus-lost focus-lost 11 12 focus-gained 19",
            "redraw 1 idle-begin 30 2 21 24 - - 0 0 - 0",
            "redraw 1 idle-end 40 2 21 24 - - 0 0 - 0",
        ]
        rows = [line.split() for line in lines]
        result = bench.redraw_summary(rows, 1)
        self.assertEqual(result["first_causes"], {"style": 1, "focus-lost": 1})
        self.assertEqual(result["recovery_waits"], 0)
        with self.assertRaisesRegex(ValueError, "pending redraw"):
            bench.redraw_summary(rows[:2] + rows[3:], 1)
        rows[1][2] = "idle-begin"
        with self.assertRaisesRegex(ValueError, "pending redraw"):
            bench.redraw_summary(rows, 1)

    def test_redraw_trace_rejects_idle_frames_gaps_and_missing_boundaries(self):
        raw = (RESULTS/"b8-retirement/scenario.txt").read_text()
        rows = [line.split("\t") for line in raw.splitlines()]
        start = next(i for i, r in enumerate(rows) if r[:3] == ["redraw", "1", "idle-begin"])
        for col, value in [(1, "2"), (2, "idle-end"), (2, "idle-present"), (3, "0"),
                           (4, "999"), (5, "0")]:
            bad = copy.deepcopy(rows)
            bad[start][col] = value
            with self.subTest(col=col, value=value), self.assertRaises(ValueError):
                bench.redraw_summary(bad, 2)
        with self.assertRaises(ValueError):
            bench.redraw_summary(rows[:start]+rows[start+1:], 2)
        with self.assertRaisesRegex(ValueError, "incomplete Windows counters"):
            bench.endurance(raw.replace('"handles":', '"unknown":'), 2)

    def test_aborted_b8_sessions_cannot_qualify(self):
        review = json.loads((RESULTS/"review/lifecycle.json").read_text())
        for name, cycle, before, after in (("first", 913, 960, 961), ("repeat", 5, 2, 9)):
            folder = RESULTS/"b8-aborted"/name
            with self.assertRaisesRegex(ValueError, "incomplete lifecycle report"):
                bench.audit(folder)
            report = json.loads((folder/"lifecycle.json").read_text())
            self.assertEqual(report["executable_sha256"], review["executable_sha256"])
            raw = (folder/"endurance.txt").read_text()
            with self.assertRaisesRegex(ValueError, "incomplete session"):
                bench.endurance(raw, 1000)
            self.assertIn(f"failed: idle submission\n  left: {before}\n right: {after}", raw)
            records = [s.split("\t") for s in raw.splitlines()]
            runs = [r for r in records if r[0] == "cycle"]
            self.assertEqual(len(runs), cycle)
            for i, row in enumerate(runs, 1):
                size = 100_000 if i % 10 == 0 else 10_000
                self.assertEqual(row[1:7], [str(i), str(size), bench.model_hash(size),
                                            "4", "width", "[2,0]"])
                self.assertEqual(int(row[7]) > 0, i == 1 or i % 20 == 0)
                self.assertEqual(row[8], "AB" if i % 2 else "BA")
            points = [r for r in records if r[0] == "checkpoint"]
            self.assertEqual([int(r[1]) for r in points], list(range(50, cycle+1, 50)))
            for point in points:
                self.assertEqual(dict(zip(bench.COUNTS, json.loads(point[2]), strict=True)),
                                 review["endurance"]["counts"])

    def test_aborted_b8_memory_trends(self):
        folder = RESULTS/"b8-aborted/first"
        heap = {int(r[1]): int(r[3]) for r in
                (line.split("\t") for line in (folder/"endurance.txt").read_text().splitlines())
                if r[0] == "checkpoint"}
        self.assertEqual(heap[900]-heap[100], 1_519_264)
        self.assertEqual(heap[850]-heap[50], 1_526_360)
        self.assertTrue(all(heap[i] > heap[i-100] for i in range(150, 901, 50)))
        with (folder/"native.csv").open(newline="") as f:
            native = {int(r["cycle"]): r for r in csv.DictReader(f)}
        self.assertEqual(list(native), list(range(3, 914)))
        for key, growth in (("working_set", 46_157_824), ("private_ws", 39_862_272),
                            ("private_commit", 39_651_328), ("handles", 151)):
            early, late = [median(int(native[i][key]) for i in range(start, start+100))
                           for start in (51, 801)]
            self.assertEqual(late-early, growth)
        with (folder/"kinds.csv").open(newline="") as f:
            kinds = list(csv.DictReader(f))
        self.assertEqual([int(r["cycle"]) for r in kinds], list(range(270, 911, 10)))
        for previous, current in zip(kinds, kinds[1:]):
            change = tuple(int(current[k])-int(previous[k]) for k in ("mutex", "section", "mapped"))
            self.assertEqual(change, (2, 2, 90_112) if int(current["cycle"]) % 20 == 0 else (0, 0, 0))

    def test_incomplete_trace(self):
        lines = self.trace.splitlines()
        for broken in (lines[:-1], lines[:8]+lines[7:], lines[:1]+["idle\t[1,0,0]"]+lines[2:]):
            with self.assertRaises(ValueError):
                bench.frames("pan", 1, "\n".join(broken), 60, self.initial["columns"])

    def test_timing_failure_is_retained(self):
        failed = [r for r in self.initial["trials"] if r["scale"] == 2 and r["kind"] == "orbit"]
        self.assertIn("span.p95", failed[0]["failures"])

    def test_four_of_five_is_per_metric_and_trace(self):
        rows = [copy.deepcopy(r) for _ in range(5) for r in self.initial["trials"]]
        report = dict(trials=rows, repeats=5, seconds=60)
        orbit = [r for r in rows if r["scale"] == 2 and r["kind"] == "orbit"]
        for trial in orbit[:4]:
            trial["ms"]["span"]["p95"] = 10.0
        self.assertFalse(bench.summarize(report)["failures"])
        orbit[3]["ms"]["span"]["p95"] = 10.01
        self.assertEqual(bench.summarize(report)["failures"], ["orbit.2.span.p95"])
        rows.pop()
        with self.assertRaises(ValueError):
            bench.summarize(report)

    def test_clocks_and_capabilities(self):
        lines = self.trace.splitlines()
        for index, value in [(3, 10**15), (5, 0), (-1, 0), (13, 0), (0, -1)]:
            row = json.loads(lines[2].split("\t")[1])
            row[index] = value
            damaged = lines[:2]+["frame\t"+json.dumps(row)]+lines[3:]
            with self.assertRaises(ValueError):
                bench.frames("pan", 1, "\n".join(damaged), 60, self.initial["columns"])

    def test_native_resize_is_distinct_from_monitor_move(self):
        sizes = [(1100, 720), (1160, 760), (1140, 740), (1100, 720)]
        def replay(scales):
            return "".join(f"resize\t{[w,h]}\t{[int(w*s), int(h*s)]}\t{s}\t200\t1000\tSome({int(2*s)})\n"
                           for (w, h), s in zip(sizes, scales)) + "resize-idle\t[0, 0]\n"
        single = replay([1.5]*4)
        self.assertEqual(len(bench.resize(single, False)), 4)
        with self.assertRaises(ValueError):
            bench.resize(single, True)
        for three, scales in [(False, [1.5, 1, 1, 1.5]), (True, [1, 1.5, 2, 1])]:
            walk = replay(scales)
            self.assertEqual(len(bench.resize(walk, True, three)), 4)
            with self.assertRaises(ValueError):
                bench.resize(walk, True, not three)
            for error in [walk.replace("1000", "1001"), walk.replace("2280" if three else "1650", "1050"),
                          walk.replace("Some(3)", "Some(2)"), walk.replace("resize-idle", "missing"),
                          walk.replace("Some(", "None("), walk.replace(f"Some({int(2*scales[0])})", "Some(7)", 1)]:
                with self.assertRaises(ValueError):
                    bench.resize(error, True, three)

    def test_monitor_count_must_match_the_native_trace(self):
        with tempfile.TemporaryDirectory() as temp:
            dest = Path(temp)
            (dest/"monitor-walk.txt").write_bytes((RESULTS/"monitor-walk.txt").read_bytes())
            report = json.loads((RESULTS/"monitor-walk.json").read_text())
            for count in (1, 3, 4):
                report["displays"] = count
                (dest/"monitor-walk.json").write_text(json.dumps(report))
                with self.assertRaises(ValueError):
                    bench.audit(dest)

    def test_model_or_lifetime_failure(self):
        for original, corrupt in [(bench.model_hash(10000), "wrong"), ("width", "missing"),
                                  ("[2,0]", "[1,1]"), ("AB", "BA"), ("checkpoint", "skipped")]:
            with self.assertRaises(ValueError):
                bench.endurance(self.session.replace(original, corrupt), 1000)

    def test_native_diagnostics_do_not_corrupt_launch_samples(self):
        # Mesa may print DRI3 warnings before or after a successful Xvfb launch.
        probe = ("import sys; print('launch_ns\\t139210101', flush=True); "
                 "print('simulated driver diagnostic', file=sys.stderr)")
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)/"launch.txt"
            self.assertEqual(bench.capture(sys.executable, ["-c", probe], output, 10),
                             "launch_ns\t139210101\n")

    def test_hosted_lifecycle_allocator_capabilities(self):
        # Replay the first 100 real cycles with each backend's allocator capability.
        rows = []
        for line in (RESULTS/"candidate/endurance.txt").read_text().splitlines():
            row = line.split("\t")
            rows.append(row)
            if row[:3] == ["redraw", "100", "idle-end"]:
                rows.append(["completed", "100", str(int(row[3])//1000)])
                break
        checkpoints = [r for r in rows if r[0] == "checkpoint"]
        self.assertEqual(len(checkpoints), 2)

        def replay(backend, gpu, functional=True, heap=100):
            rows[0][3] = backend.capitalize()
            for point, value in zip(checkpoints, gpu, strict=True):
                point[3], point[6] = str(heap), str(value)
            log = "\n".join("\t".join(r) for r in rows)
            return bench.endurance(log, 100, backend=backend, functional=functional)

        for backend in ("metal", "gl"):
            result = replay(backend, [-1, -1])
            self.assertFalse(result["failures"])
            self.assertEqual(result["unavailable"], ["gpu"])
            self.assertNotIn("gpu", result["growth"])
            self.assertEqual(result["redraw"]["idle_intervals"], 100)
            self.assertEqual(result["device_recoveries"], 6)
            self.assertFalse(result["full_duration"])
            for samples in ([-1, 2], [2, -1], [-2, -2]):
                self.assertIn("gpu unavailable", replay(backend, samples)["failures"])
            self.assertIn("gpu unavailable", replay(backend, [-1, -1], functional=False)["failures"])
            self.assertIn("heap unavailable", replay(backend, [-1, -1], heap=-1)["failures"])
            self.assertIn("gpu", replay(backend, [1, 64*2**20])["failures"])
        for backend in ("vulkan", "dx12"):
            self.assertIn("gpu unavailable", replay(backend, [-1, -1])["failures"])
            self.assertFalse(replay(backend, [1, 1])["failures"])
        with self.assertRaisesRegex(ValueError, "unexpected workbench backend"):
            bench.endurance(self.session, 1000, backend="metal", functional=True)

    def test_reference_startup_budget_is_distinct_from_hosted_timings(self):
        slow = [3_000_000_000]*10
        for backend in ("metal", "gl", "vulkan"):
            report = dict(reference=False, command=["--only", "lifecycle", "--cycles", "100"], backend=backend)
            self.assertIsNone(bench.launch_status(report, slow))
            with self.assertRaisesRegex(ValueError, "invalid launch"):
                bench.launch_status(report, slow[:-1])
            report["command"].append("--full")
            self.assertFalse(bench.launch_status(report, slow))
        self.assertFalse(bench.launch_status(dict(reference=True, backend="dx12"), slow))

    def test_memory_and_duration(self):
        rows = [line.split("\t") for line in self.session.splitlines()]
        for col, name in [(3, "heap"), (6, "gpu")]:
            changed = copy.deepcopy(rows)
            for point in changed:
                if point[0] == "checkpoint" and int(point[1]) >= 800:
                    point[col] = str(int(point[col])+64*2**20)
            log = "\n".join("\t".join(row) for row in changed)
            self.assertIn(name, bench.endurance(log, 1000)["failures"])
        self.assertFalse(bench.endurance(self.session, 1000)["full_duration"])


class QualificationChecks(unittest.TestCase):
    """Audit the recorded 0.6.0 candidate without rebuilding it or opening a window."""

    evidence = ROOT / "benchmarks/results/v0.6.0/m10"
    windows = evidence / "windows-dx12"

    def report(self, name):
        return json.loads((self.evidence / (name + ".json")).read_bytes())

    def test_release_inputs_and_consumer_evidence(self):
        candidate = self.report("candidate")
        revision = candidate["revision"]
        self.assertEqual(len(revision), 40)
        for name in ("api-diff", "checks", "ci", "inputs", "reproduction"):
            self.assertEqual(self.report(name)["revision"], revision, name)
        profiles = self.report("api-diff")["profiles"]
        self.assertEqual(len(profiles), 21)
        self.assertEqual(profiles.keys(), self.report("inputs")["profiles"].keys())
        self.assertFalse(any(p["removed"] for p in profiles.values()))
        reproduction = self.report("reproduction")
        self.assertEqual(len(candidate["sha256"]), 10)
        self.assertEqual(candidate["sha256"], reproduction["windows_stable"])
        self.assertEqual(candidate["sha256"].keys(), reproduction["ubuntu_1_95"].keys())
        self.assertTrue(reproduction["local_kit_regeneration_matches"])
        self.assertTrue(reproduction["archive_lock_checksums_match_siblings"])
        self.assertFalse(reproduction["registry_drift"])
        checks = self.report("checks")
        self.assertEqual(len(checks["checks"]), 30)
        self.assertEqual(set(checks["consumers"]), {"1.95.0", "stable"})
        for row in [*checks["checks"], *checks["consumers"].values()]:
            self.assertEqual(row["exit"], 0, row["command"])
        ci = self.report("ci")
        self.assertTrue(ci["workflow"].endswith("/" + str(reproduction["workflow"])))
        self.assertEqual(len({job["id"] for job in ci["jobs"]}), 10)
        self.assertTrue(all(job["conclusion"] == "success" for job in ci["jobs"]))

    def test_windows_replay_and_packaged_export(self):
        bench.audit(self.windows)
        candidate = self.report("candidate")
        lifecycle = self.report("windows-dx12/lifecycle")
        frames = self.report("windows-dx12/frames")
        for data in (frames, self.report("windows-dx12/resize"), lifecycle):
            self.assertEqual(data["revision"], candidate["revision"][:12])
            self.assertEqual(data["executable_sha256"], lifecycle["executable_sha256"])
        self.assertTrue(frames["summary"]["full_sampling"])
        self.assertFalse(frames["summary"]["failures"])
        self.assertEqual(len(frames["trials"]), 40)
        self.assertEqual(sum(t["intended"] for t in frames["trials"]), 1_440_000)
        self.assertTrue(lifecycle["launch_ok"])
        self.assertEqual(candidate["workbench"]["crop_sha256"], lifecycle["crop_sha256"])
        self.assertEqual(candidate["workbench"]["model"], lifecycle["recovered"])
        self.assertEqual(candidate["workbench"]["close_orders"], ["AB", "BA"])
        self.assertFalse(lifecycle["scenario"]["failures"])
        session = lifecycle["endurance"]
        self.assertFalse(session["failures"])
        self.assertEqual(session["cycles"], 1000)
        self.assertEqual(session["redraw"]["idle_intervals"], 1000)
        self.assertFalse(session["full_duration"])

    def test_hosted_functional_matrix(self):
        for name in ("x11-vulkan", "x11-gl", "wayland-vulkan", "wayland-gl", "macos-metal"):
            with self.subTest(backend=name):
                bench.audit(self.evidence / "hosted" / name)
                report = self.report(f"hosted/{name}/lifecycle")
                self.assertEqual(report["revision"], self.report("candidate")["revision"][:12])
                self.assertEqual(report["backend"], name.split("-")[-1])
                self.assertEqual(report["scenario"]["cycles"], 2)
                self.assertFalse(report["scenario"]["failures"])
                self.assertIsNone(report["launch_ok"])
                session = report["endurance"]
                self.assertFalse(session["failures"])
                self.assertEqual(session["cycles"], 100)
                self.assertEqual(session["redraw"]["idle_intervals"], 100)
                self.assertEqual(session["device_recoveries"], 6)
                self.assertFalse(session["full_duration"])

    def test_reference_controls_and_independent_repeats(self):
        folder = self.windows / "release"
        controls = self.report("windows-dx12/controls/controls")
        self.assertEqual(controls["nonzero"], ["cad"])
        legacy = self.report("windows-dx12/controls/cad")
        self.assertEqual(legacy["correctness"], "passed")
        self.assertEqual([line.split()[0] for line in legacy["failures"]],
                         ["select.10000", "toggle.10000"])
        comparison = repeat_release.comparison(folder)
        self.assertEqual(comparison, self.report("windows-dx12/release/comparison"))
        self.assertFalse(comparison["budget_failures"])
        for i in range(1, 6):
            entry = self.report(f"windows-dx12/release/current-{i}")
            self.assertEqual(entry["revision"], self.report("candidate")["revision"][:12])
        first = repeat_release.probe_summary(folder)
        self.assertEqual(first, self.report("windows-dx12/release/probe-summary"))
        self.assertEqual(first.keys(), repeat_release.probe_summary(folder, reverse=True).keys())
        companions = self.report("windows-dx12/release/companions")["runs"]
        self.assertEqual(len(companions), 10)
        for i, row in enumerate(companions):
            self.assertEqual(row["version"], ("current", "base", "base", "current")[i % 4])
            self.assertFalse(row["failures"])
            self.assertEqual(len(row["editor_edits"]), 12)
            self.assertFalse(comparison["above_five_percent"].keys() - first.keys()
                             - repeat_release.metrics(row).keys())

    def test_extended_profiles(self):
        folder = self.windows / "build-pairs"
        revision = self.report("candidate")["revision"]
        profile = self.report("windows-dx12/release/readback")
        build = self.report("windows-dx12/build-pairs/template")
        self.assertEqual(profile["commits"]["current"], revision)
        self.assertEqual(build["revisions"], profile["revisions"])
        for version, tag in build["revisions"].items():
            for i in range(1, 6):
                record = json.loads((folder / f"{version}-{i}.json").read_bytes())
                self.assertEqual(record["revision"], tag)
                self.assertEqual(record["rebuilt"], ["build-probe"])
                self.assertEqual(len(record["template_edits_ns"]), 5)
        self.assertEqual(len(build["runs"]), 20)
        for row in build["runs"]:
            self.assertEqual(len(row["samples"]), 5)
            for sample in row["samples"]:
                self.assertEqual(sum(sample[:-1]), sample[-1])
        self.assertEqual(len(profile["runs"]), 10)
        for row in profile["runs"]:
            for key in ("list", "p1_list", "p2_cards", "canvas"):
                self.assertEqual(len(row[key]), 288)
                self.assertTrue(all(len(frame) == len(profile["columns"]) for frame in row[key]))
            for key in ("text.raster.05x", "text.raster.8x", "text.slug.05x", "text.slug.8x"):
                self.assertEqual([len(stage) for stage in row[key]], [40, 40, 40])

    def test_monitor_follow_up_has_separate_evidence(self):
        folder = self.evidence / "monitor-fix"
        bench.audit(folder)
        corrected = self.report("monitor-fix/candidate")
        self.assertNotEqual(corrected["revision"], self.report("candidate")["revision"])
        self.assertEqual(corrected["workbench"], self.report("candidate")["workbench"])
        walk = self.report("monitor-fix/monitor-walk")
        self.assertEqual(walk["revision"], corrected["revision"][:12])
        self.assertEqual(walk["displays"], 2)
        self.assertEqual(walk["executable_sha256"],
                         self.report("monitor-fix/resize")["executable_sha256"])
        self.assertNotEqual(walk["executable_sha256"],
                            self.report("windows-dx12/frames")["executable_sha256"])
        for i in (1, 2):
            with self.assertRaises(ValueError):
                bench.resize((folder / f"stalled-{i}.txt").read_text(), True)


if __name__ == "__main__":
    unittest.main()
