"""Verify the original clients, including the known 0.4.1 failure modes."""
import argparse
from consumer import HERE, cargo, project, target_dir


def verify(pixels=False):
    target = target_dir()
    clients = {"old-counter": "examples/counter/main.rs", "old-gantt": "examples/gantt/main.rs",
               "old-handler": "tests/downstream_windows/legacy.rs", "contracts": "contracts.rs"}
    with project(target, "desktop-client", clients, ["default"]) as app:
        (app / "contracts.rs").write_bytes((HERE / "contracts.rs").read_bytes())
        cargo(app, "check", "--bins")
        print(cargo(app, "run", "--locked", "--bin", "contracts"))
        cargo(app, "check", "--bin", "old-handler", "--features", "silvan/hot-reload",
              failure=("E0004", "StylesheetReloaded", "StylesheetError"))
        negative = app / "contracts.rs"
        missing = ["Editor", "NumericSpacing", "DomTemplate", "Rule", "CssShadow",
                   "OuterShadow", "IconLayer", "EdgeStyle"]
        negative.write_text("use silvan::{" + ", ".join(missing) + "};\nfn main() {}\n",
                            encoding="utf-8")
        cargo(app, "check", "--bin", "contracts", "--features",
              "silvan/devtools,silvan/headless,silvan/system-fonts,silvan/hot-reload",
              failure=("E0432", *missing))
        negative.write_text("""
            fn prepare() -> silvan::Result<()> { Ok(()) }
            fn demo(app: silvan::App) -> silvan::Result<()> {
                app.run_with(|| silvan::html! { <main/> }, |_| {
                    prepare()?;
                    Ok(silvan::WindowAction::Keep)
                })
            }
            fn main() {}
        """, encoding="utf-8")
        cargo(app, "check", "--bin", "contracts", failure=("E0277", "String"))

    with project(target, "alias-client", {"old-assets": "tests/downstream_assets/main.rs"},
                 ["default"], alias="ui") as app:
        if cargo(app, "run") != "first 84 16":
            raise AssertionError("renamed dependency or file-backed template changed")

    with project(target, "pixel-client", {"old-export": "examples/gpu_foundation/offscreen.rs",
                                          "typed": "typed.rs"}, ["headless"], png=True) as app:
        typed = app / "typed.rs"
        cargo(app, "check", "--bin", "old-export")
        if pixels:
            cargo(app, "run", "--locked", "--bin", "old-export", "--", "scene.png")
            header = (app / "scene.png").read_bytes()[:24]
            if header[:8] != b"\x89PNG\r\n\x1a\n" or header[16:24] != bytes.fromhex("00000280000001b8"):
                raise AssertionError("expected 640 by 440 PNG")
        typed.write_text("use silvan::ExternalTextures; fn main() {}", encoding="utf-8")
        cargo(app, "check", "--bin", "typed", failure=("E0432", "ExternalTextures"))
        typed.write_text("pub fn install(_: &silvan::canvas::ExternalTextures) {} fn main() {}",
                         encoding="utf-8")
        cargo(app, "check", "--bin", "typed", failure=("E0433", "canvas"))
        cargo(app, "check", "--bin", "typed", "--features", "silvan/canvas")
    print("Verified frozen counter, Gantt, handler, file templates, renamed assets and headless client.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pixels", action="store_true", help="also render the original PNG on a GPU")
    verify(**vars(parser.parse_args()))
