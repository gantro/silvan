# Canvas and effects

Run the gallery and activate **Open rosette**. The same sixteen path instances turn and separate, the contour print fades, and the overprint changes opacity. Press **Fold rosette** during the transition to reverse it from its current position.

```sh
cargo run --locked -p silvan --example canvas_gallery
```

## Recording a drawing

The `canvas` feature exposes the recorder, vector path helpers, Slug rendering and transitions. A `Canvas` records in logical pixels with the origin at the top left. Every draw retains its geometry and paint. `transformed`, `clipped` and `layer` scope their state to a closure. Sibling commands keep their original coordinate system and paint order.

```rust
use silvan::{Color, FillRule, Rect, canvas::*};

let mut contour = BezPath::new();
contour.move_to((0., 0.));
contour.quad_to((30., -18.), (60., 0.));
contour.line_to((30., 22.));
let leaf = fill_path(&contour, FillRule::NonZero)?;
let ink = LinearGradient::new([0., 0.], [60., 0.], vec![
    ColorStop { offset: 0., color: Color([76, 55, 108, 255]) },
    ColorStop { offset: 1., color: Color([241, 151, 104, 255]) },
])?;

let mut canvas = Canvas::new();
canvas.clipped(ClipShape::Rect(Rect::new(0., 0., 200., 120.)), |c| {
    c.layer(0.8, |c| {
        for x in [12., 54., 96.] {
            c.transformed(Affine::translate((x, 44.)), |c| c.fill(&leaf, ink.clone()));
        }
    });
});
let drawing = canvas.finish();
```

Build reusable outlines from lines, quadratics, cubics or Kurbo shapes. `fill_path` closes open contours and honors nonzero or even-odd winding. `stroke_path` expands a centerline with its width, joins, caps, dashes and approximation tolerance. Expand it once and pass the resulting outline to `Canvas::fill`. `hit_test(&outline, transform, point)` uses the same local geometry and fill rule. Shaped text runs supply both the advance for measurement and the outlines for `Canvas::text`.

Use `Canvas::draw` to place a finished drawing repeatedly or `display_list(clear)` to produce a standalone scene. To embed a drawing in an `html!` template, mount a `<canvas>` and call `layout.set_canvas(&document, node_id, drawing)`. Its `width` and `height` attributes define the logical drawing size, defaulting to 300 × 150. CSS sizes the content box. Layout maps the drawing into that box and clips it there. Replacing its recorded commands requires a repaint.

## Interactive canvases

Use `Document::bind_canvas` to make a recording depend on signals. The callback runs immediately. Signal writes are batched until the document flushes. An `InputView` flushes and updates layout after input. With a standalone document, call `doc.flush()`, update the layout, then build the display list. The drawing itself does not change the canvas's intrinsic size. Rebinding replaces the old effect and unmounting disconnects it. For a bound node use `bind_canvas` again to change the recording. Use `LayoutTree::set_canvas` for manual recordings on unbound nodes.

```rust
use silvan::{Color, Document, Rect, canvas::Canvas, html, signal};

let mut doc = Document::new();
let id = doc.mount(html! {
    <canvas width="400" height="120" tabindex="0" aria-label="Sample position"/>
});
let x = signal(200.0_f32);
let write = x.clone();
doc.listen(id, "pointerdown", false, move |event| {
    if let Some([px, _]) = event.canvas_position() {
        write.set(px.clamp(0., 400.));
    }
});
doc.bind_canvas(id, move || {
    let mut c = Canvas::new();
    c.fill_rect(Rect::new(x.get() - 1., 0., 2., 120.), Color([0, 128, 110, 255]));
    c.finish()
})?;
```

`DomEvent::position()` reports logical window pixels for pointer and wheel events. `EventData::Pointer.position` keeps the same units. During dispatch by `InputView`, `DomEvent::canvas_position()` reports coordinates in the **target** canvas's drawing, including during capture and bubbling. It uses the same transform as paint, accounting for scrolling, CSS transforms, border, padding, `object-fit` and `object-position`. A non-canvas target, missing layout box, singular transform or manual `Document::dispatch` has no canvas position.

For picking, use `layout.hit_test(point)` to respect clipping and stacking. Then use `layout.canvas_point(id, point)` to convert the point. Conversion alone does not test visibility or clamp coordinates. Points on padding, letterboxing or captured drags can lie outside the drawing. Apply any further transforms inside the recording when calling `canvas::hit_test`.

Give an interactive canvas a descriptive `aria-label` and `tabindex="0"`. Handle `keydown` for keyboard equivalents. Let the default pointer-down action focus and capture the canvas. Track dragging through `pointermove` and clear it on both `pointerup` and `pointercancel`. Use `prevent_default()` on consumed moves to keep touch drags from panning the parent. [Dashboard input example](../examples/dashboard/model.rs)

### Wheel zoom

Try the [part inspector](../examples/README.md#part-inspector). Its [camera and picking code](../examples/viewport/view.rs) uses the same transform to paint both parts and map input back to the model.

Bind `on:wheel={handler}` in `html!`, `on-wheel="{zoom}"` in an HTML file or use `doc.listen(id, "wheel", false, handler)`. Wheel events carry `EventData::None`. Read the following values from `DomEvent` throughout capture, target and bubble.

| Accessor | Value during wheel dispatch |
|---|---|
| `position()` | Cursor position in logical window pixels from the top left |
| `canvas_position()` | Cursor in the target drawing, before the application's own camera transform |
| `wheel_delta()` | Requested movement in logical window pixels, positive right and down. CSS scaling and zoom leave this value unchanged. |
| `modifiers()` | Shift, Alt and the keyboard shortcut modifier. The shortcut is Command on macOS and Control without Alt on Windows and Linux. |

The desktop host reverses Winit's wheel sign on both axes. One line is 36 logical pixels. Pixel deltas and the cursor are divided by the window scale. Synthetic hosts pass these logical values directly to `view.handle(InputEvent::Scroll { position, delta })` for empty modifiers or `view.handle_with_modifiers(event, modifiers)` for a specific gesture. Key events keep their own modifiers.

Call `prevent_default()` when consuming a gesture. For cursor-centered zoom, map the cursor back to the model with the old camera, then choose the new translation so that model point stays under the cursor. Signal writes flush even at a scroll limit. An unchanged view needs no redraw. Leave the event uncanceled to scroll the hit container and pass unused movement to its ancestors, subject to overscroll and modal boundaries. `stop_propagation()` alone allows scrolling. Vertical wheel input over open select options moves the highlight first and never reaches the drawing underneath.

### Middle and secondary buttons

Register `on:auxdown` on the canvas or an ancestor to opt in. An auxiliary press captures the hit target for `auxmove`, `auxup` and `auxcancel`. Middle and secondary buttons can be held together. Releasing the last one ends capture even outside the drawing. Clear any drag state on cancellation, including loss of window focus. A primary or touch drag already in progress keeps its capture.

These events carry `EventData::Pointer` with `Pointer::Mouse` and share the position and modifier accessors above. They have no built-in focus, click or menu action. Use `event.button()` to identify a press or release and `event.button_held(MouseButton::Middle)` to track an orbit during movement. Held state reflects the change just delivered. On a secondary release, the application can request a menu and call `view.show_popup(anchor, panel)` from its window handler. See the [orbit and menu tests](../tests/input/mouse.rs).

Synthetic hosts send button changes through `view.handle_mouse_button(button, pressed, position, modifiers)` and send mouse moves or cancellation through `handle_with_modifiers` with `InputEvent::Pointer`. `MouseButton::Primary` follows the existing pointer path. Only the primary button and touch use ordinary pointer activation. The returned boolean requests a frame when the view changes.

## Paint and composition

Linear gradients use local endpoints and ordered stops in the range 0–1. They follow the drawing's transform. Stops may coincide to make a hard edge. Colors extend beyond the outer stops and interpolate in premultiplied linear light. The Slug cache shares outlines across colors, gradients, transforms and device scales.

A layer clears to transparent, paints its contents in order and composites the result once with the supplied opacity. This preserves opaque overlaps inside a partially transparent group. Layers can contain other layers, text, paths and textures. Axis-aligned rectangular clips use a scissor. Other rectangular clips and path clips composite through the transformed shape. The renderer reuses one full-target attachment per simultaneously active layer or mask. Their combined working budget is 256 MiB per renderer. Opacity outside 0–1 and layer allocations over budget return rendering errors.

## External WGPU textures

Register a producer with `ExternalTextures::register(TextureAlpha::Straight, producer)` and record its returned ID with `Canvas::texture`. The producer receives the renderer's device and queue. Return a single-sampled 2D texture view compatible with float sampling and `TEXTURE_BINDING` usage. A producer that draws into the texture also needs `RENDER_ATTACHMENT`. Choose an sRGB view for sRGB-encoded color and declare `TextureAlpha::Premultiplied` when the decoded RGB already includes alpha.

Pass the registry to `OffscreenRenderer::with_textures`, `run_window_with_textures` or `run_input_window_with_textures`. Each new device invokes the producers and holds the resulting bindings. To supply live content, keep the texture and queue, submit new writes before the next draw and request a frame. The recorded ID continues to sample the updated view. The gallery's [texture producer](../examples/canvas_gallery/texture.rs) renders contour lines into a GPU texture in its own render pass.

## Embedded WGPU surfaces

Record a `GpuSurface::id()` with `Canvas::texture` at a logical rectangle. Silvan composites a single-sampled RGBA8 sRGB target using the window's device, canvas clips, opacity and painter order. Choose how the target gets its physical size.

| Registration | Sizing | Draw callback arguments |
| --- | --- | --- |
| `textures.register_resizable_surface(alpha, make)` | Follows the painted rectangle, including CSS sizing, canvas transforms and display scale | Queue, mutable command encoder, target view, `[width, height]` in physical pixels |
| `textures.register_surface([width, height], alpha, make)` | Keeps the requested physical resolution across layout and display-scale changes | Queue, mutable command encoder, target view |

For a CAD panel, use automatic sizing and draw the texture across the canvas's logical drawing area. For example, a 100 × 40 drawing displayed at 56 × 32 CSS pixels gets a 112 × 64 target at 2×. Its center still maps to `[50., 20.]` through `event.canvas_position()`. Use the callback's physical extent for pixel-sized details, depth buffers and projection updates. See the [splitter and picking test](../tests/canvas/surfaces.rs) and [dashboard passes](../examples/dashboard/surfaces.rs).

Both registrations support `surface.resize([width, height])?` to request a fixed physical size and `surface.fit_to_canvas()` to resume automatic sizing. Each returns whether the request changed. Clones share requests. The ID and previously recorded drawings stay valid. Zero dimensions return an error immediately from `resize`. A size beyond the device limit returns an error when binding or rendering. Submit a smaller size before retrying.

Automatic sizing rounds each transformed axis length to the nearest physical pixel, with a minimum of one. Multiple instances in a scene share the largest width and height across surviving instances. A partial clip preserves the full rectangle's resolution. A fully clipped surface with no surviving instances stays pending. Separate windows on the same device share the target, so alternating scenes with different sizes can resize it repeatedly. Use separate registrations for independent viewports.

The factory receives the device and target format. Build pipelines and bindings there. Return a `Send + Sync` callback that records the pass into the supplied encoder. Initialize the entire view on first use and on resize. Silvan keeps the producer across resizes and reruns the factory on device recreation. Each device redraws only on first use, a change in physical extent or `surface.invalidate()`. Repeated requests coalesce before the next draw. For background changes, also request a window frame.

`OffscreenRenderer::profiled_with_textures` accepts the same registry. The reported encode time includes the producer callbacks. GPU pass timestamps and draw counts cover Silvan's composition only. The [dashboard replay](../benchmarks/README.md#dashboard-replay) measures the full cost through synchronous readback.

## Measuring transfers and readback

With the `headless` feature, use `OffscreenRenderer::profiled` or `profiled_with_textures` to measure a draw. Inspect these results after `render` succeeds.

```rust
let mut gpu = silvan::OffscreenRenderer::profiled(&scene)?;
let pixels = gpu.render(1160, 764, 1.)?;
let transfer = gpu.last_instance_upload();
let readback = gpu.last_readback().unwrap();
println!("{} of {} instance bytes uploaded", transfer.written_bytes, transfer.payload_bytes);
println!("Device wait {:?}, CPU pixel copy {:?}", readback.wait, readback.pixel_copy);
```

`last_instance_upload()` reports how many bytes the renderer compared and sent, how many separate ranges changed, and how many queue writes or staging allocations carried them. Its optional CPU time falls within `last_frame.encode_time`. A second draw without scene preparation reports zero new work. An identical replacement can compare a full payload and send zero bytes. Changes to image bindings or embedded surfaces still appear even when vertex bytes are identical.

`last_readback()` returns an optional `ReadbackProfile`. Its CPU intervals cover finishing the command buffer, queue submission, requesting the map, polling for completion, obtaining the mapped view, allocating and packing the RGBA rows, and unmapping. The blocking poll can include map callbacks. GPU composition and the texture-to-buffer copy overlap CPU activity. Avoid adding the GPU intervals to the CPU totals. GPU intervals are optional and depend on adapter timestamp support. Ordinary renderers retain byte counts with the extra timing disabled.

## Transitions and redraws

`Transition::retarget` takes a target value, monotonic time, duration and easing. `value_at` samples the transition. Retargeting an active transition starts from its current value. Schedule frames while `active_at` is true and present the final value once. The gallery uses presentation callbacks for this and rests between interactions.

CSS `opacity` applies to an entire element and its descendants. With the `animations` feature, retained layouts accept `transition: opacity 200ms ease-in-out`. Supported durations use seconds or milliseconds. Timing functions include `linear`, `ease` (the default) and `ease-in-out`. `transition: none` applies the target immediately. Input windows drive the animation clock automatically. Offscreen callers can use `LayoutTree::update_at` and `advance_animations_at` with the same explicit timeline.

## Try a complete application

The [wind farm dashboard](../examples/README.md#wind-farm-dashboard) combines a retained canvas, keyboard and pointer interaction, and two WGPU passes. Compare [the chart and marker drawing](../examples/dashboard/chart.rs) with [the surface producers](../examples/dashboard/surfaces.rs) to see which resources change on each interaction.
