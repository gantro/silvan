"""Recompute M9 evidence and exercise failure decisions without a GPU."""
import copy
import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/"benchmarks"))
import workbench as bench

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


if __name__ == "__main__":
    unittest.main()
