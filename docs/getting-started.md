# A window in five minutes

Download `silvan-0.4.0-source.zip` and `SHA256SUMS` from the [v0.4.0 GitHub Release](https://github.com/gantro/silvan/releases/tag/v0.4.0). Choose the named kit from the assets. This installation uses the local facade and all eight sibling crates. You need repository access to download the files. Silvan is distributed through GitHub while the crates.io name is pending. Allow extra time for a first dependency build.

## Prepare the desktop

Install Rust 1.95 or newer with Cargo, a native linker and a working graphics driver. Run in a graphical session. Windows needs the MSVC C++ build tools and Windows SDK. On Linux use a C toolchain, pkg-config, X11 or Wayland, xkbcommon and Vulkan or EGL drivers. File dialogs need a working desktop portal. On macOS install Xcode Command Line Tools and use Metal.

Verify `silvan-0.4.0-source.zip` against `SHA256SUMS` from the distribution with `sha256sum` on Linux, `shasum -a 256` on macOS or `Get-FileHash -Algorithm SHA256` in PowerShell. Extract the ZIP into an empty directory and open a terminal **in the parent** of `silvan-0.4.0`. Keep the kit in place while building. The example embeds its Inter font. Include `assets/fonts/Inter-LICENSE` from the kit when redistributing your app.

```sh
cargo new --bin first-window
cd first-window
```

Append this line under the existing `[dependencies]` in `Cargo.toml`. Leave default features enabled.

```toml
silvan = { path = "../silvan-0.4.0/crates/silvan", version = "=0.4.0" }
```

Replace `src/main.rs` with the following program.

```rust
use silvan::prelude::*;

fn main() -> silvan::Result<()> {
    let font = Font::from_bytes(
        include_bytes!("../../silvan-0.4.0/assets/fonts/InterVariable.ttf").to_vec(),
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

```sh
cargo run
```

Choose **Add one** or press Tab and Enter. The label changes from **Count 0** to **Count 1**. The closure creates one document. The button updates the signal and Silvan refreshes the bound label. Keep the new project's `Cargo.lock` for repeatable builds. If the font cannot be found, check that `first-window` and the extracted kit share a parent directory.

Next, try the [file-backed counter](../examples/README.md#counter) or choose a smaller build from the [feature matrix](features.md).
