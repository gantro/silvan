# Candidate verification for 0.4.0-rc.2

[Candidate commit `5744e540cfb0`](https://github.com/gantro/silvan/commit/5744e540cfb03c0419ca386b79b5e021e7b4a7ec) · [CI run 49061932367](https://github.com/gantro/silvan/actions/runs/49061932367) · [Milestone 7](roadmap-v0.4.0.md#7-v040-rc2)

The clean Windows distribution was built from this commit. The local development tree had [source identifier](../benchmarks/run.py) `a148d9528597+4cfd945bc92f138f` before the CI snapshot. This record and the roadmap closeout postdate the build. Run commands from the source root unless stated otherwise.

## Platforms

Windows 11 Home, build 26300, Win32, DX12, GeForce RTX 4060, driver 32.0.16.1088, 150% scale. The two-surface probe used one device and recorded zero idle submissions. The gallery and dashboard smoke runs passed. UI Automation checked protected password values before and after edits and the separation of the two window trees. Both native editor shutdown orders passed. The input smoke test exercised injected composition. The input suite checked cancellation, commit, caret position, masked pixels at 1× and 2× and scaled accessibility bounds. Picker error paths use deterministic editor tests.

```powershell
$env:WGPU_BACKEND='dx12'
cargo build --locked -p silvan --example input_gallery --example editor_preview --features hot-reload
powershell -NoProfile -File tests/input_uia.ps1
powershell -NoProfile -File tests/window_uia.ps1
powershell -NoProfile -File tests/keyboard_uia.ps1
powershell -NoProfile -File tests/editor_files_uia.ps1
./target/debug/examples/input_gallery.exe --smoke
./target/debug/examples/editor_preview.exe --smoke editor-first
./target/debug/examples/editor_preview.exe --smoke preview-first
cargo test --locked -p silvan --example editor_preview
cargo test --locked -p silvan --no-default-features --features macros,accessibility,headless,raster-text --test input
```

The [desktop workflow](../.github/workflows/ci.yml) passed on Linux, macOS and Windows. All three jobs ran the workspace input and editor tests, rendered offscreen pixels, presented two windows on one device with zero idle submissions, exercised both editor close orders and verified per-window editor updates.

| Hosted job | Environment | Result |
| --- | --- | --- |
| [Windows](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308679) | Windows Server 2025, DX12 on Microsoft Basic Render Driver, 1× | Passed UI Automation, three native picker round trips and the second architecture build. |
| [Linux](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308409) | Ubuntu 26.04, Xvfb, Mesa llvmpipe with LLVM 22.1.2, 1× | Passed Vulkan and OpenGL, the input gallery and the responsive CSS gallery. |
| [macOS](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308704) | macOS 26 arm64, Metal on the Apple Paravirtual device, 1× | Passed native surfaces, pixels and editor shutdown and redraw tests. |

**Deferred hardware checks.** Physical IME and candidate-window placement across display scales, live screen-reader speech and multi-display hardware are outside rc.2 scope on all three desktops. No IME or screen reader was used for the automated checks. Follow the [manual procedure](input.md#native-input-and-accessibility-checks) when equipment is available.

## Keyboard walkthrough

Run [keyboard_uia.ps1](../tests/keyboard_uia.ps1) on an interactive desktop and leave the test window in front. It sends keyboard shortcuts and checks focus through UI Automation. No pointer input is required. The Windows walkthrough passed. The [input tests](../tests/input.rs) also verify that keyboard focus draws an outline without moving the target.

1. Tab to Site name, type a letter and use Ctrl+Z, Ctrl+Y, Ctrl+Z and Ctrl+Shift+Z. Tab to Demo password and Shift+Tab back. Continue through Field notes to Habitat.
2. Open with Enter, move Down and Escape. Repeat with Enter to commit Wetland. Reopen to verify the choice. Escape and Tab to Confidence, then First visit. Right selects Return visit. Tab leaves the group for Flag for follow-up.
3. Tab to Preview observation. Enter opens the modal. Shift+Tab stays on Back to notebook. Escape restores Preview observation.
4. In Field notes, Tab to File and press Enter. Down visits Save and Save As. Home selects Open and Escape returns to File. Tab to Draft, type, then Tab and Enter to send a revision. Open About and Escape back. Shift+Tab twice returns to Draft.
5. Alt+F4 focuses Save. Shift+Tab wraps to Cancel. Enter restores Draft. Repeat Alt+F4, Tab and Enter for Discard. Reading copy stays open. The [picker test](../tests/editor_files_uia.ps1) separately covers canceled and successful Save before close, UTF-8 round trips, late results and preview-first shutdown.

## Distribution and documentation

All nine normalized manifests, lockfile versions and sibling requirements passed. Rust 1.95.0 ran 19 tests across the nine library and nine documentation suites from extracted archives. A separate archive consumer ran on x86_64-pc-windows-msvc and built for i686-pc-windows-msvc. The clean ZIP passed all-target checks, the counter build, relative links, asset and notice checks. All ten SHA-256 entries and the six media files verified. Each `.cargo_vcs_info.json` identified the clean candidate commit.

For each distribution, two fresh projects used the documented manifests and programs without copying a lockfile. The archive-only guide ran on x64 and built for i686. The first-window guide opened the desktop app and verified its updated label through UI Automation. Each project ran outside the repository using a populated Cargo cache.

| Windows build | SHA-256 |
| --- | --- |
| `silvan-0.4.0-rc.2-source.zip` | `bbe8906f9cb2150bd9303a62ec92eca8537463421bf400490f9d6e649ae2bdfc` |
| `SHA256SUMS` | `245df4cced76a48dd344da1b8de33715806ee9e3c40867828c3900f756e06cd8` |

The facade reference built with warnings denied under minimal and all features. The minimal doctest passed. All four public examples passed with only macros and with all features. The workspace suite passed 161 tests. Its two opt-in grid profiles passed separately in release mode. The expanded input suite passed 58 tests and the all-feature GPU, text, canvas, multilingual and vector suites passed 55. Formatting, all-target Clippy, eight resolver tests, seven release tests, downstream compiled assets and the independent table consumer passed. All-feature cross-checks for Linux x64 and macOS arm64 passed separately from hosted execution.

The [Rust 1.95 packaging job](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308697) passed. Download the [candidate files](https://github.com/gantro/silvan/actions/runs/49061932367/artifacts/16654173642) while GitHub retains the artifact. A repository login may be required. Use the checksums from the same distribution as the files. Windows and Linux archives have different byte-level hashes. Both sets passed all ten checksums and matched the same external pins. All 25 sibling checksums per set matched the archives in that set. All 274 source kit members matched byte for byte after extraction.

| Hosted build | SHA-256 |
| --- | --- |
| `silvan-0.4.0-rc.2-source.zip` | `bf65861edb5dcb75006cbac0766f1282b4ca6048063e0fb24b1d1a6ba9eb67dc` |
| `SHA256SUMS` | `aee21130fdcaeabb4941bae5325d662c59804ba1b0a8ff16e7686bbf83c8ccf3` |

Follow the [release procedure](release.md) using Rust 1.95.0. The [first-window test](../tests/test_quickstart.py) extracts the actual Markdown snippets to a fresh project outside the repository and the [Windows check](../tests/quickstart_uia.ps1) verifies that Add one updates Count 0 to Count 1. The [feature matrix](features.md) lists the public documentation commands and the [example gallery](../examples/README.md) links screenshots and short demonstrations.

```powershell
$env:RUSTUP_TOOLCHAIN='1.95.0'
rustup target add i686-pc-windows-msvc
python tools/package_release.py --consumer-target i686-pc-windows-msvc
python tests/test_quickstart.py target/dist/silvan-0.4.0-rc.2/silvan-0.4.0-rc.2-source.zip --windows
```

## Dependency review

The [CI check](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308743) passed. The local [audit](../tools/verify_dependencies.py) checked 373 external packages with cargo-audit 0.23.0 and RustSec database `9af89d8dc6de`. Updating `lru` to 0.18.5 resolved the unsoundness warning. Updating `owned_ttf_parser` to 0.25.3 fixed fresh offline resolution with a populated cache. The [first Linux run](https://github.com/gantro/silvan/actions/runs/49061550771/job/150914091953) exposed a version mismatch in the Wayland decoration stack. Pairing the parser with `ab_glyph` 0.2.33 fixed the Linux compile error. No vulnerability, unsoundness or yanked-package findings remained. [Failure fixtures](../tests/test_release.py) exercise version, license and advisory diagnostics.

Four unmaintained transitive dependencies remain. Track the Winit Wayland decoration stack for `ttf-parser` 0.25.1, and Linux D-Bus updates for `zbus_names` 4.3.5, `zvariant` 5.15.1 and `zvariant_derive` 5.15.1. Retest decorations, accessibility and dialogs when updating their parent crates.
