"""Profile command timing distributions using the exact binaries from a paired B6 run."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

from compare_inspector import ROOT, audit, commands, metadata, percentiles, require, sha, versions


def evaluate(report):
    old, new = versions(report["candidate"])
    require(len(report["runs"]) == 15 and report["warmup"] == 32 and report["samples"] == 256,
            "wrong repeat schedule")
    summary = {}
    for i, pair in enumerate(report["runs"]):
        require(pair["order"] == ([old, new] if i % 2 else [new, old]), "launch order")
        for tag in pair["order"]:
            require(pair[tag]["checks"] == [1000, 288], "incorrect command replay")
    for name, limit in commands.LIMITS.items():
        case = {}
        for tag in (old, new):
            times = [p[tag][name] for p in report["runs"]]
            require(all(len(row) == 256 and all(type(n) is int and n > 0 for n in row)
                        for row in times), "invalid duration")
            runs = [percentiles(row) for row in times]
            case[tag] = dict(runs_ms=runs, passes=sum(r["p95"] <= limit for r in runs),
                             median_ms={k: median(row[k] for row in runs) for k in runs[0]})
        case["higher_p95_count"] = sum(b["p95"] > a["p95"] for a, b in
                                       zip(case[old]["runs_ms"], case[new]["runs_ms"]))
        summary[name] = case
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paired", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    paired = json.loads(args.paired.read_text(encoding="utf-8"))
    require(audit(paired) == paired["summary"], "invalid original report")
    old, new = versions(paired["candidate"])
    bins = {tag: ROOT / "target" / ("inspector-" + tag) / "release/examples/commands.exe"
            for tag in (old, new)}
    for tag, binary in bins.items():
        require(hashlib.sha256(binary.read_bytes()).hexdigest() ==
                paired["executables_sha256"][tag]["commands"], "rebuild and repeat the paired run")
    result = metadata(["B6.commands"], "dx12", False, True)
    require(result["revision"] == paired["revision"] and result["machine"] == paired["machine"],
            "source or machine changed")
    result.update(candidate=new, display=paired["display"], paired_sha256=sha(args.paired),
                  driver_sha256=sha(Path(__file__)), warmup=32, samples=256, seed=0x0600,
                  cache="fresh processes, OS caches retained", sizes={"commands": [840, 650]},
                  columns={"durations": "CPU ns", "checks": ["registry", "actions"]})
    for i in range(15):
        order = [old, new] if i % 2 else [new, old]
        result["runs"].append({"order": order, **{tag: commands.launch(bins[tag]) for tag in order}})
    result["summary"] = evaluate(result)
    args.output.write_text(json.dumps(result, allow_nan=False) + "\n", encoding="utf-8")
    for k, case in result["summary"].items():
        print(k, case[old]["median_ms"], case[new]["median_ms"], case["higher_p95_count"])


if __name__ == "__main__":
    main()
