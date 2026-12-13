"""Check the all-target Cargo license inventory and report RustSec advisories."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ROOT / "tools/dependency-licenses.json"


def licenses(packages):
    result = {}
    for pkg in packages:
        if pkg["source"] is None:
            continue
        key = f"{pkg['name']} {pkg['version']}"
        if not pkg["license"]:
            raise ValueError(f"{key}: missing license expression, review the crate's license file")
        result[key] = pkg["license"]
    return result


def compare_licenses(expected, actual):
    for package in sorted(expected.keys() | actual.keys()):
        if expected.get(package) != actual.get(package):
            yield (f"{package}: {expected.get(package, 'new')} -> {actual.get(package, 'removed')}. "
                   "Review licenses and notices before updating tools/dependency-licenses.json.")


def advisories(report):
    groups = {"vulnerability": report["vulnerabilities"]["list"], **report["warnings"]}
    for kind, entries in groups.items():
        for entry in entries:
            package = entry["package"]
            info = entry.get("advisory") or {}
            patches = (entry.get("versions") or {}).get("patched", [])
            remedy = ("Upgrade to " + " or ".join(patches) if patches else
                      "Update the parent dependency or replace the crate")
            issue = " ".join(filter(None, [kind, info.get("id"), info.get("title")]))
            yield kind, f"{package['name']} {package['version']}: {issue}. {remedy}."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--licenses-only", action="store_true", help="skip the networked cargo audit")
    parser.add_argument("--write-inventory", action="store_true", help="regenerate for review and exit")
    args = parser.parse_args()
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--format-version=1", "--locked", "--all-features"], cwd=ROOT)
    actual = licenses(json.loads(metadata)["packages"])
    if args.write_inventory:
        INVENTORY.write_text(json.dumps(actual, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return
    errors = list(compare_licenses(json.loads(INVENTORY.read_bytes()), actual))
    for error in errors:
        print(error)
    print(f"{len(actual)} dependency licenses, {len(errors)} inventory changes")
    failed = bool(errors)
    if not args.licenses_only:
        result = subprocess.run(["cargo", "audit", "--json"], cwd=ROOT, stdout=subprocess.PIPE)
        if not result.stdout:
            raise SystemExit("cargo audit produced no report. Check the installation and database access.")
        report = json.loads(result.stdout)
        print("RustSec database", report["database"]["last-commit"])
        for kind, message in advisories(report):
            print(message)
            failed |= kind in ("vulnerability", "unsound")
        failed |= result.returncode != 0
    raise SystemExit(int(failed))


if __name__ == "__main__":
    main()
