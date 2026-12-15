"""Record and compare the public silvan facade with stable, locked Rustdoc."""
import argparse
import html
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SNAPSHOT = HERE / "api-0.4.1.json"
# Keep the original matrix and record the runtime-css spelling on 0.5.
PROFILES = (
    "minimal", "macros", "desktop", "canvas", "headless", "raster-text", "slug",
    "svg", "accessibility", "system-fonts", "runtime-html", "hot-reload", "devtools",
    "animations", "headless,canvas", "desktop,hot-reload", "macros,accessibility",
    "default", "default,hot-reload", "all",
)


if "runtime-css" in tomllib.loads((ROOT / "crates/silvan/Cargo.toml").read_text())["features"]:
    PROFILES += ("runtime-css",)


def options(profile):
    if profile == "all":
        return ["--all-features"]
    if profile == "default":
        return []
    flags = ["--no-default-features"]
    if profile != "minimal":
        flags.extend(["--features", profile])
    return flags


def plain(fragment):
    text = html.unescape(re.sub("<[^>]*>", "", fragment))
    return " ".join(re.sub(r"Show \d+ (variants|methods|fields)", "", text).split())


def declaration(path):
    page = path.read_text(encoding="utf-8")
    # A type alias may also show its target's declaration below the alias.
    signature = re.search(r'<pre class="rust item-decl"><code>(.*?)</code></pre>', page, re.S)
    if not signature:
        raise ValueError(f"missing Rustdoc declaration in {path}")
    item = {"signature": plain(signature[1])}
    # The declaration already includes the trait's methods and associated types.
    members = {}
    for name, code in re.findall(
        r'id="(?:method|associatedconstant)\.([^"]+)" class="[^"]+">.*?'
        r'<h4 class="code-header">(.*?)</h4>', page, re.S
    ):
        sig = plain(code)
        if sig.startswith("pub "):
            members[name] = sig
    if members:
        item["members"] = members
    if path.name.startswith("enum."):
        variants = re.findall(r'id="variant\.([^."]+)"', page)
        if variants:
            item["variants"] = variants
    return item


def inventory(folder):
    items = {}
    for module in ("", "canvas", "graphics", "prelude"):
        if module and module not in items:
            continue
        base = folder / module
        page = (base / "index.html").read_text(encoding="utf-8")
        for entry in re.findall(r"<dt[^>]*>(.*?)</dt>", page, re.S):
            title = plain(entry)
            name = title.removeprefix("pub use ").rstrip(";").split("::")[-1]
            key = f"{module}::{name}" if module else name
            if key in items:
                raise ValueError(f"ambiguous Rustdoc item {key}")
            if module == "prelude":
                if name not in items:
                    raise ValueError(f"unresolved prelude alias {title}")
                items[key] = {"alias": name}
            elif title.startswith("pub use ") or 'class="mod"' in entry:
                items[key] = {"signature": title}
            else:
                link = re.search(r'href="([^"]+\.html)"', entry)
                if not link:
                    raise ValueError(f"missing declaration for {key}")
                items[key] = declaration(base / link[1])
    if not {"App", "Document", "InputView", "CustomElement"} <= items.keys():
        raise ValueError("incomplete Rustdoc index")
    return items


def capture():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd=ROOT))
    folder = Path(metadata["target_directory"]) / "doc/silvan"
    shapes = {}
    for profile in PROFILES:
        subprocess.run(["cargo", "doc", "--quiet", "--locked", "--no-deps", "-p", "silvan",
                        *options(profile)], cwd=ROOT, check=True,
                       env={**os.environ, "RUSTDOCFLAGS": "-D warnings"})
        entries = inventory(folder)
        print(f"{profile}: {len(entries)} entries", flush=True)
        for name, entry in entries.items():
            grouped = shapes.setdefault(name, {})
            grouped.setdefault(json.dumps(entry, sort_keys=True), []).append(profile)

    # Deduplicate identical signatures and availability sets across the matrix.
    masks = sorted({tuple(mask) for group in shapes.values() for mask in group.values()})
    sets = {mask: f"set{i:02}" for i, mask in enumerate(masks)}
    entries = {name: {sets[tuple(mask)]: json.loads(shape) for shape, mask in group.items()}
               for name, group in shapes.items()}
    features = tomllib.loads((ROOT / "crates/silvan/Cargo.toml").read_text())["features"]
    return {"features": features, "availability": {v: list(k) for k, v in sets.items()},
            "paths": entries}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="write a candidate snapshot instead of comparing")
    parser.add_argument("--against", type=Path, default=SNAPSHOT, help="snapshot to verify")
    args = parser.parse_args()
    actual = capture()
    if args.output:
        args.output.write_text(json.dumps(actual, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return
    expected = json.loads(args.against.read_text(encoding="utf-8"))
    if expected != actual:
        def expand(snapshot, profile):
            return {name: shape for name, shapes in snapshot["paths"].items()
                    for group, shape in shapes.items() if profile in snapshot["availability"][group]}
        if expected["features"] != actual["features"]:
            print("Cargo features changed")
        for profile in PROFILES:
            old, new = expand(expected, profile), expand(actual, profile)
            changed = sorted(k for k in old.keys() | new.keys() if old.get(k) != new.get(k))
            if changed:
                print(profile, changed)
        raise SystemExit(f"API differs from {args.against.name}. Use --output to inspect a candidate separately.")
    print(f"Matched {len(actual['paths'])} public paths across {len(PROFILES)} profiles.")


if __name__ == "__main__":
    main()
