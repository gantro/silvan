# Your first window from the source kit

Build a desktop counter with a button, a signal and a label. This guide uses the [0.6.0 source kit](release-0.6.0.md), which includes all nine crates, example assets and font notices. To use the earlier published 0.5.0 crate without downloading the workspace, follow [installation from crates.io](installation.md#using-cratesio) and the [desktop counter](../README.md#build-a-small-app).

## 1. Check desktop requirements

Install Rust 1.95 or newer with Cargo and a native linker. Run in a graphical session with a working graphics driver. Allow time for dependencies to compile on the first run.

| Platform | Requirements |
| --- | --- |
| Windows | MSVC C++ build tools and the Windows SDK |
| macOS | Xcode Command Line Tools and Metal |
| Linux | A C toolchain, pkg-config, X11 or Wayland, xkbcommon and Vulkan or EGL drivers. File dialogs also need a desktop portal. |

## 2. Create the project

Use a 0.6.0 checkout named `silvan-0.6.0` or build the source kit from the release checkout with `python tools/package_release.py`. The packaging command produces `silvan-0.6.0-source.zip` and the accompanying `SHA256SUMS`. The named ZIP includes fonts and examples.

Verify `silvan-0.6.0-source.zip` against `SHA256SUMS` from the distribution with `sha256sum` on Linux, `shasum -a 256` on macOS or `Get-FileHash -Algorithm SHA256` in PowerShell. Extract the ZIP into an empty directory and open a terminal **in the parent** of `silvan-0.6.0`. Keep the kit in place while building. The example embeds its Inter font. Include `assets/fonts/Inter-LICENSE` from the kit when redistributing your app.

```sh
cargo new --bin first-window
cd first-window
```

Append this line under the existing `[dependencies]` in `Cargo.toml`. Leave default features enabled.

```toml
silvan = { path = "../silvan-0.6.0/crates/silvan", version = "=0.6.0" }
```

## 3. Bind a button to a signal

Replace `src/main.rs` with the following program.

```rust
use silvan::prelude::*;

fn main() -> silvan::Result<()> {
    let font = Font::from_bytes(
        include_bytes!("../../silvan-0.6.0/assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    App::new()
        .title("First window")
        .size(300, 160)
        .font(font)
        .stylesheet(css!("main { padding: 24px; } p { margin-bottom: 16px; }"))
        .run(|| {
            let count = signal(0_u32);
            let label = count.clone();
            html! {
                <main>
                    <p>{move || format!("Count {}", label.get())}</p>
                    <button on:click={move |_| count.update(|n| *n += 1)}>"Add one"</button>
                </main>
            }
        })
}
```

## 4. Run the counter

```sh
cargo run
```

Choose **Add one** or press Tab and Enter. The label changes from **Count 0** to **Count 1**. The closure creates one document. The button updates the signal and Silvan refreshes the bound label. Keep the new project's `Cargo.lock` for repeatable builds. If the font cannot be found, check that `first-window` and the extracted kit share a parent directory.

Next, try the [file-backed counter](../examples/README.md#counter) or choose a smaller build from the [feature matrix](features.md).
