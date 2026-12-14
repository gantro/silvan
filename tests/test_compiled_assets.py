"""Exercise file tracking and diagnostics from a crate with one renamed dependency."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/downstream_assets"


def verify(target=None, pixels=False, present=False):
    build = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    build.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=build, prefix="compiled-assets-") as temporary:
        crate = Path(temporary)
        src = crate / "src"
        shutil.copytree(FIXTURE, src)
        shutil.copyfile(ROOT / "assets/fonts/InterVariable.ttf", src / "font.ttf")
        shutil.copyfile(ROOT / "Cargo.lock", crate / "Cargo.lock")
        (crate / "Cargo.toml").write_text(
            '[package]\nname = "silvan-asset-consumer"\nversion = "0.0.0"\nedition = "2024"\n'
            '[workspace]\n[features]\npixels = ["ui/headless"]\n[dependencies]\n'
            f'ui = {{ package = "silvan", path = "{(ROOT / "crates/silvan").as_posix()}" }}\n',
            encoding="utf-8")

        def cargo(*args, error=None):
            result = subprocess.run(["cargo", *args], cwd=crate, capture_output=True, text=True,
                                    env={**os.environ, "CARGO_TARGET_DIR": str(build)})
            if error:
                if result.returncode == 0 or not re.search(error, result.stderr):
                    raise AssertionError(f"expected {error!r} in Cargo diagnostic\n{result.stderr}")
            elif result.returncode:
                raise RuntimeError(result.stderr)
            return result.stdout.strip()

        def edit(name, old, new):
            path = src / name
            source = path.read_text(encoding="utf-8")
            assert old in source
            path.write_text(source.replace(old, new), encoding="utf-8")

        # Cargo prunes unused workspace packages on the first run. Lock all later builds.
        assert cargo("run") == "first 84 16"
        if pixels:
            cargo("run", "--locked", "--features", "pixels", "--", "--pixels")
        if present:
            cargo("run", "--locked", "--", "--present")
        if target:
            cargo("build", "--locked", "--target", target)
            graph = cargo("tree", "--locked", "--target", target, "-e", "normal,no-proc-macro",
                          "--prefix", "none", "--format", "{p}")
            names = {line.split()[0] for line in graph.splitlines()}
            assert "silvan-winit" in names and "silvan-compiler" not in names

        edit("view.html", 'id="first"', 'id="second"')
        assert cargo("run", "--locked") == "second 84 16"
        edit("style.css", "84px", "98px")
        assert cargo("run", "--locked") == "second 98 16"
        edit("icon.svg", "16 16", "24 16")
        assert cargo("run", "--locked") == "second 98 24"

        for name, old, bad, pattern in [
            ("shell.html", "{child:panel}", "{child:missing}",
             r"shell\.html:2:5: unknown template binding 'missing'"),
            ("shell.html", "{child:panel}", "{panel}", r"\{child:panel\}.*html_file!"),
            ("main.rs", "child { button }", "{component()}", r"child \{ panel\(\) \}.*html!"),
            ("main.rs", "child { button }", "{move || component()}", r"child \{ panel\(\) \}.*html!"),
            ("main.rs", "child { button }", 'child { "text" }', r"expected `View`"),
            ("main.rs", "panel = panel", 'panel = "text"', r"expected `View`"),
            ("main.rs", "child { button }", "child { button } child { button }", "use of moved value"),
            ("view.html", "</button>", "</aside>", r"view\.html:3:\d+:"),
            ("view.html", "{value}", "{unknown}", r"view\.html:2:\d+: unknown template binding"),
            ("view.html", "<span>", '<input type="text" TYPE="password"/><span>',
             r"view\.html:2:\d+: duplicate attribute `type`"),
            ("view.html", "<span>", '<input READONLY="{locked}" readonly=""/><span>',
             r"view\.html:2:\d+: duplicate attribute `readonly`"),
            ("view.html", "<span>", '<input read-only=""/><span>',
             r"view\.html:2:\d+: unsupported attribute `read-only`"),
            ("view.html", "<span>", '<input Type="check-box"/><span>',
             r"view\.html:2:\d+: unknown input type `check-box`"),
            ("icon.svg", "<path ", "<mask ", r"icon\.svg:2:\d+: unsupported SVG element mask"),
            ("icon.svg", 'fill-rule="evenodd"', 'filter="url(#blur)"', r"icon\.svg:2:\d+: unsupported path attribute"),
            ("style.css", "button { width: 98px; }", "\ninput::placeholder { width: 1px }", r"style\.css:2:\d+"),
            ("style.css", "width: 98px", "\norder: 2.0", r"style\.css:2:\d+"),
            ("style.css", "width: 98px", "\ngrid-template-columns: repeat(2e0,1fr)", r"style\.css:2:\d+"),
            ("style.css", "width: 98px", "\ngrid-template-columns: repeat(auto-fit,minmax(0px,1fr))",
             r"style\.css:2:\d+: unsupported automatic repeat for grid-template-columns"),
            ("style.css", "width: 98px", "\ngrid-template-rows: repeat(auto-fill,minmax(10px,1fr))",
             r"style\.css:2:\d+: unsupported automatic repeat for grid-template-rows"),
            ("style.css", "98px", "\ncalc(50% * 2px)", r"style\.css:2:\d+"),
            ("style.css", "width: 98px", "\nbox-shadow: inset 0 1px 10% red", r"style\.css:2:\d+"),
            ("style.css", "width: 98px", "\ntransition: width 1s", r"style\.css:2:\d+"),
            ("style.css", "width", "/* first line */\nunknown-width", r"style\.css:2:\d+"),
        ]:
            edit(name, old, bad)
            try:
                cargo("check", "--locked", error=pattern)
            except AssertionError as exc:
                raise AssertionError(f"{name} with {bad!r}: {exc}") from exc
            edit(name, bad, old)
        print("Verified child views, independent template instances, all three asset rebuilds and located diagnostics.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", help="also build and inspect the default dependency graph for this installed target")
    parser.add_argument("--pixels", action="store_true", help="verify offscreen icon pixels with a GPU adapter")
    parser.add_argument("--present", action="store_true", help="present the icons in a native window and exit")
    verify(**vars(parser.parse_args()))
