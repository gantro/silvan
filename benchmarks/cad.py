"""Replay or validate Silvan's frozen CAD assessment. See benchmarks/cad-v0.6.0.md."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/cad"))
from collect import collect
from freeze import BUDGET, ROOT
from validate import evaluate

BUDGETS = json.loads((ROOT / BUDGET).read_text())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--baseline", action="store_true", help="build an isolated git archive of 0.5.0")
    source.add_argument("--paired", action="store_true", help="alternate baseline and working builds, saving both")
    source.add_argument("--validate", type=Path, help="recompute the report from saved samples")
    parser.add_argument("--reference", action="store_true", help="enforce Windows reference timings")
    parser.add_argument("--runs", type=int, default=BUDGETS["reference_runs"])
    parser.add_argument("--backend", choices=("dx12", "vulkan", "metal", "gl"))
    parser.add_argument("--case", choices=list(BUDGETS["samples"]), action="append", help="repeat to select groups")
    parser.add_argument("--output", type=Path, default=ROOT / "target/cad.json")
    args = parser.parse_args()
    cases = args.case or list(BUDGETS["samples"])
    if args.validate:
        if args.case or args.backend or args.output.resolve() == args.validate.resolve():
            parser.error("validate a complete file without selecting cases or overwriting the input")
        raw = args.validate
        report = json.loads(raw.read_text(encoding="utf-8"))
    else:
        if args.runs < 1 or len(cases) != len(set(cases)):
            parser.error("use at least one run and distinct cases")
        if ("producer" in cases) != bool(args.backend):
            parser.error("select a --backend exactly when running the producer")
        if args.reference and (args.backend != "dx12" or args.runs < BUDGETS["reference_runs"] or args.case):
            parser.error("reference requires --backend dx12, all groups and at least five runs")
        reports = collect(cases, args.runs, args.backend, args.baseline, args.reference, args.paired)
        if args.paired:
            save(reports[0], args.output.with_suffix(".baseline.json"), args.reference)
        return save(reports[-1], args.output, args.reference)
    return save(report, args.output, args.reference, raw)


def save(report, output, reference, raw=None):
    if raw is None:
        raw = output.with_suffix(".samples.json")
        raw.parent.mkdir(parents=True, exist_ok=True)
        raw.write_text(json.dumps(report, allow_nan=False) + "\n", encoding="utf-8")
    result = evaluate(report, BUDGETS, reference)
    result["samples_file"] = raw.name
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(f"Saved {len(report['runs'])} runs in {raw} and comparison in {output}")
    for failure in result["failures"]:
        print(failure, file=sys.stderr)
    return int(bool(result["failures"]))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (AttributeError, KeyError, OSError, ValueError, TypeError, OverflowError, subprocess.SubprocessError) as error:
        print(f"Invalid CAD evidence: {error}", file=sys.stderr)
        sys.exit(2)
