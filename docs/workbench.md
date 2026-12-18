# Building the CAD workbench

Run these commands from the repository or extracted source kit. Install Rust 1.95 or later, a working desktop graphics driver and the platform dependencies in [Installation](installation.md). The integrated modes require the default features plus `devtools,headless`. The ordinary inspector and M8 input example keep their existing entry points.

```sh
cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --studio assembly.svnmodel
```

Assembly A opens a 10,000-part model or loads the file named on the command line. Assembly B is a separate scratch document. Its edits are in memory only. Save A from the toolbar. Only committed values are written. The file stores a versioned generator, revision and sorted property overrides. Camera, selection and draft text belong to the editor. Restoring a file starts a new undo history. Keep a separate copy before experimenting with the sample.

If a replacement viewport fails, the workbench restores the depth view. If the depth producer itself fails, the document stays editable with a plain background. Use **Recreate device** to retry. Run `cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --recovery-smoke` to reject a producer with uncommitted text and unsaved edits in both windows. The check waits for a repaired presentation and sends new keyboard input to Assembly B.

## Walkthrough

In the integrated plan, hold the middle mouse button and drag to pan. The primary button selects parts or draws a marquee. In the compact workbench, use the primary button to pan. Press Escape during a drag to restore the previous view.

1. Leave B idle. In A open **Edit**, try **Pan**, **Zoom** and **Orbit**, then **Fit**. With the plan focused use arrow keys, plus, minus, brackets and Home. Hover over the upper edge of the first plate. Drag left through the first three plates for a crossing selection. Drag right for enclosure. Click the fifth plate to reveal 1004 in the explorer.
2. Filter for `Plate 100`. Select 1000 then shortcut-click 1002 and 1004. The status should report mixed widths. **Select three** restores these keys without spatial targeting. Enter `1 mm + 2 deg` in Width. Check the error and unchanged selection. Replace it with `1/2 in + 2 mm` and press Enter. The three widths become 14.7 mm. Undo to 10, 10.2 and 10.4. Redo. Drag the amber handle and press Escape to restore it.
3. Enter `17 mm` as an uncommitted draft. Use **Float inspector**, then **Split**. Move the inspector to another display and check its scale, selection, text and caret. Close the inspector to dock it again. Repeat with Tab and Enter. Use **Recreate device**. Check the draft before cancelling it. Save. Close A, edit B, then close B. Reopen A and compare the saved values. Repeat in reverse order. Log monitor resolution, real scale, adapter, driver and input devices. The automated missing-display test uses synthetic work areas.
4. Run the commands below. The scenario needs a new directory. It intentionally rejects a producer, cancels a pending validation, fails a write, retries with a newer edit and checks both close orders. Its second edit sets Height to 9 mm. The independent export renders a 48 × 18 logical crop at 2× with a four-pixel guard on two sides. Check the gaps and clipped edges in the PPM. No selection, handles or text should appear.

```sh
cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --scenario session-1
cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --export session-1/assembly.svnmodel plan.ppm
```

The export uses an offscreen device without opening a window. The example binary also contains desktop code. Use the facade's `headless` feature for an offscreen-only application.

## Platform coverage for 0.6.0

Windows DX12 is the physical hardware validation target. Linux and macOS are supported through automated checks. Their physical hardware configurations are experimental and currently unverified. For every push and pull request, hosted runners exercise 100 workbench cycles on macOS Metal and on Linux Vulkan and OpenGL under both X11 and Wayland. These runs check functional behavior. Use the physical Windows results for the reference timing and endurance budgets.

## Monitor walkthrough

For M9, use two displays at 150% and 100%. Start Assembly A on the 150% display. When prompted, move it by its title bar to the 100% display. Wait for two resizes there and the return prompt, then move it back to the original display. Release the title bar promptly on each display. During a native drag, Windows can replace a requested size. The guided test retries a pending request every 250 ms for up to ten seconds, measuring from the original request. Keep both windows still for the final ten seconds. The process closes after the idle check. Closing Assembly A early cancels the walk and the verifier rejects the incomplete report.

```sh
python benchmarks/workbench.py --only monitor-walk --backend dx12 --display "150%, 100%" --output target/monitors
python benchmarks/workbench.py --output target/monitors --validate
```

The log records the monitor ID, native scale, logical and physical dimensions, and elapsed time from each size request through the matching presentation callback. The replay checks a pixel-rounded pointer position against the first plate. Validation requires distinct monitors, a return to the original monitor and size, and zero idle submissions in both windows.

For the extended M10 check, add `--three-displays` to the first command and update `--display` to describe the setup. Start at 100% and follow the prompts through 150%, 200% and back to 100%. Use a separate output directory for each run. On a single monitor, `--only resize` checks the four sizes at the current desktop scale and provides no evidence of a monitor transition.

## Extension exercise

Start with a copy of [the example](../examples/cad_workbench/main.rs). In a separate package, use `silvan` as the only direct dependency. Preserve the relative paths for Inter, the desktop heap probe and the [box shader](../examples/cad_workbench/studio/boxes.wgsl). Enable the example's local feature names `accessibility`, `devtools` and `headless` as well as the matching dependency features.

Try this as a test at the end of the example's main module. It adds a property to a new grid, binds a document command to that property, and connects a custom GPU producer. The assertions check the edit, undo and actual pixels. Use `register_resizable_surface` instead of the fixed-size producer when the panel determines the target size. The [interactive example](../examples/cad_workbench/studio/boxes.rs) recreates its pipeline in the factory and its depth attachment on resize. Use `surface.invalidate()` after an application-owned camera update. Replace the canvas binding before unregistering a live surface.

```rust
#[test]
fn downstream_extension() -> silvan::Result<()> {
    use silvan::{Command, CommandId, CommandScope, Commands, OffscreenRenderer, Rect,
        canvas::{Canvas, ExternalTextures, TextureAlpha, wgpu}};
    let parts = Explorer::new(vec![TreeItem::new(1000, "Flange")])?;
    select(&parts, &[1000]);
    let mut specs = catalog(false);
    specs.push(PropertySpec::new(201, "Machining", "Allowance", "mm", 1.,
        Unit::Mm.format(false, 3)));
    let grid = PropertyGrid::new(&parts, specs, 8, |_, _| Some(1.), |_, _, _| Ok(()))?;
    grid.set_page(26);
    let editor = silvan::property_grid(&grid);
    let mut view = app()?.mount(|| editor)?;
    let commands = Commands::new();
    let edited = grid.clone();
    commands.register(Command::new(CommandId(201), "Set allowance", CommandScope::Document),
        move |_| { edited.apply(201, 2.).unwrap(); }).unwrap();
    view.set_commands(commands)?;
    view.invoke_command(CommandId(201));
    view.refresh()?;
    assert_eq!(grid.overrides(), [(1000, 201, 2.)]);
    assert!(grid.undo() && grid.overrides().is_empty());

    let mut registry = ExternalTextures::new();
    let surface = registry.register_surface([32, 32], TextureAlpha::Premultiplied,
        |_, _| Ok(|_: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView| {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::RED),
                                            store: wgpu::StoreOp::Store },
                })], ..Default::default()
            });
        }));
    let mut canvas = Canvas::new();
    canvas.texture(Rect::new(0., 0., 32., 32.), surface.id());
    let scene = canvas.display_list(Color([0, 0, 0, 255]));
    let mut renderer = OffscreenRenderer::with_textures(&scene, &registry)?;
    assert_eq!(&renderer.render(32, 32, 1.)?[..4], &[255, 0, 0, 255]);
    Ok(())
}
```

For an independent review, record the build command, kit hash, platform, what you changed, the resulting pixel and property values, and any step that required an undocumented hook. Submit those observations with the qualification record. The M9 qualification record covers both the automated guide test and the independent subagent review.
