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

### Camera and coordinate order

`canvas::Camera` is optional. The default maps model points directly to drawing
points. Keep a camera per independent viewport, for example in a signal, and
apply `camera.transform()` to a group when recording. An application can start
with a rotated or sheared transform through `Camera::from_transform`.

| Step | Coordinate change |
| --- | --- |
| Model | Apply local part transforms, then map model points with `camera.model_to_drawing`. |
| Drawing | The canvas width and height attributes define intrinsic drawing units. `object-fit` and `object-position` place that drawing in the content box, inside border and padding. |
| Window | Apply the element and ancestor CSS transforms, including transform origins and each scroll container's translation in its local space. `layout.canvas_to_window(id)` gives the combined drawing-to-logical-window affine for the current layout. |
| Target | Multiply logical window coordinates by the device scale once for physical pixels. The desktop adapter divides incoming positions by that scale. |

For a model point `p`, the logical window point is
`layout.canvas_to_window(id)? * camera.transform() * p` using `canvas::Point`.
In the reverse direction call `layout.canvas_point(id, logical_position)` and
then `camera.drawing_to_model(drawing_position)`. These calls work between
events. They deliberately allow a captured point outside the box. Singular or
nonfinite conversions return `None`. To check containment and paint order, use
`view.canvas_hit(id, logical_position)` for a keyed drawing or `layout.hit_test`
for the element.

Use `zoom_at(anchor, factor)` with a drawing-space anchor, even when the camera
is rotated. `pan` adds a drawing-space displacement. `fit(model_bounds, size)`
centers the bounds in the intrinsic drawing with uniform scale and clears
rotation. `reset` restores identity. Invalid pan, fit and zoom requests return
`false` and leave the previous transform intact.

### Large model coordinates

Keep both the model and the origin in `f64`. Choose an origin near the
viewport, subtract it from model points before creating any single-precision
geometry, then use `camera.rebased_transform(origin)?` for both painting and
picking that local layer. For example, a model point at `1e9 + 0.001` and
an origin of `1e9` leave a local displacement close to `0.001`. Converting
the two absolute coordinates to `f32` first loses the displacement.

Use `model_to_drawing_f64` and `drawing_to_model_f64` with **absolute** model
coordinates. At the host boundary use `layout.canvas_point_f64(id, position)`.
The existing `f32` calls remain available. `set_transform`, `pan_f64` and
`zoom_at_f64` return false on failure and preserve the previous camera.
Nonfinite and noninvertible transforms are rejected. These checks cannot
restore precision lost in source data or guarantee stability for ill-conditioned
matrices. Rebase again when panning far from the current local origin.

### Keyed hit regions

Use the same recording for paint and input. Give interactive fills stable
application keys. Use ordinary unkeyed paints for decorative guides and
selection boxes. The following example uses a three-logical-pixel tolerance
around an expanded stroke. Run it with the `canvas` and `macros` features.

```rust
use silvan::{Color, Document, NodeId, canvas::*};

fn bind(doc: &mut Document, id: NodeId) -> silvan::Result<()> {
    let mut line = BezPath::new();
    line.move_to((8., 10.));
    line.line_to((120., 10.));
    let edge = stroke_path(&line, &Stroke::new(1.), 0.01)?;
    doc.bind_interactive_canvas(id, 3., move || {
        let mut c = Canvas::new();
        c.fill_region(42, &edge, Color([20, 80, 130, 255]));
        c
    })?;
    Ok(())
}

fn main() -> silvan::Result<()> {
    let mut doc = Document::new();
    let id = doc.try_mount(silvan::html! {
        <canvas width="200" height="50" aria-label="Drawing edge"/>
    })?;
    bind(&mut doc, id)
}
```

Read `event.canvas_hit()` inside pointer and wheel listeners. Picking visits
keyed regions in reverse paint order through the recorded transforms and clips.
A fill uses its own winding rule, including holes. A stroke uses the expanded
outline that was painted. Tolerance measures distance to outline edges after
transformation. Rectangular regions registered with `fill_rect_region` and clip
boundaries remain exact. Invisible groups and fully transparent paints add no
targets. An interactive binding replaces paint and hit regions together.

For a standalone drawing use `finish_with_hits()` to obtain paint commands and
a `HitRegions` map. Call `pick(drawing_to_window, logical_position, tolerance)`
with the same transform used to display it. The standalone map knows only its
recorded groups. The view also checks the host's masks, visibility, stacking and
modal state. `finish()` and `draw()` carry paint only. For a single path use
`hit_test` or `hit_test_with_tolerance`.

For dense scenes, retain the interactive layer across pans. The first point
or rectangle query builds a bounds index for recordings with at least 128
entries. To warm a retained layer explicitly, call `layer.hits().prepare_index()`.
The returned byte count covers the local block array. Each instance shares its
source layer’s index. Indexing consecutive paint ranges preserves order.
Keep spatial neighbors together when paint order permits. A block with mixed
groups falls back to traversal, and a stack of coincident objects can require
a linear scan.

### Cycling and directional selection

Use `view.canvas_hits(id, position)` for all hits in a hosted canvas with the
same pointer eligibility and tolerance as `canvas_hit`. Use the following
operations on `HitRegions` for a standalone layer. Pass the complete affine
from its local space to logical window pixels. See the [picking example](../examples/picking/main.rs).

| Operation | Result |
| --- | --- |
| `pick_candidates(m, p, tolerance)` | Conservative bounds candidates, including possible holes. Ancestor clips test the pointer exactly. |
| `pick_all(m, p, tolerance)` | Exact point hits with the same outline tolerance as `pick`. Its first result is the frontmost key. |
| `query_rect(m, rect, Marquee::Bounds)` | Conservative candidates. A transformed bounding box, clip or empty part of a curve can yield a false positive. |
| `query_rect(m, rect, Marquee::Enclosed)` | Nonempty visible fill entirely inside the window. Edges may coincide. |
| `query_rect(m, rect, Marquee::Crossing)` | Visible fill with positive area inside the window. A tangent or shared edge alone is insufficient. |

Normalize the drag rectangle and pass the original horizontal coordinates to
`Marquee::from_drag(start_x, end_x)`. Rightward drags enclose and leftward drags
cross. Empty rectangles yield no results. Marquee selection applies all
recorded clips to the painted contours, including holes and expanded strokes.
It has no point tolerance. The caller owns any host viewport cropping.

All lists run front to back, including one occurrence per matching instance.
For a single logical selection per object, keep the first occurrence of each key.
For distinct instance identities, assign distinct application keys when recording.
An enclosed instance qualifies independently of another copy outside the window.
Decorative paint and foreground occlusion do not suppress underlying hits.
The application owns cycling, snap ranking, depth and 3D ray queries.

### Pointer capture and sampling

Give the drawing an accessible label and `tabindex="0"`. Supply keyboard
commands for selection and editing. Use `view.handle_pointer(PointerInput {
pointer, position, modifiers, action })` for synthetic input. Use logical window
pixels and `PointerAction::Down(button)`, `Move`, `Up(button)`, `Wheel(delta)`
or `Cancel`. Touch contacts carry distinct `Pointer::Touch(id)` values and use
primary transitions. The view tracks held mouse buttons from accepted transitions.
Listeners can inspect `event.button()`, `event.button_held(button)` and
`event.modifiers()`.

For a drawing gesture call `event.claim_pointer(policy)` on `pointerdown` or
`auxdown`. The target keeps receiving movement outside its bounds. An explicit
claim suppresses automatic touch scrolling and click activation. The policy
controls only captured desktop mouse moves.

- `PointerSampling::EveryMove` keeps delivered points in order for ink.
- `PointerSampling::LatestPerFrame` permits consecutive positions to replace
  each other until redraw or an ordered event. Calculate the preview from the
  press snapshot and absolute position. Apply the release position before
  committing. Direct synthetic calls always deliver the supplied samples.

Save a snapshot at press. Commit once on release. Restore the snapshot from
`pointercancel` or `auxcancel` when Escape, window blur, modal takeover,
unmount or loss of capture interrupts a gesture. A host can explicitly report
loss with `PointerAction::Cancel`. To end a gesture early, handle the final
state yourself and call `event.release_pointer()` during motion. This ends
routing without generating a click or cancellation. Unclaimed controls retain
normal activation and touch scrolling.

For native replay, keep one `DesktopPointer` per window. `translate` accepts
a Winit event, scale and modifiers. It tracks the physical cursor for button
and wheel events. Forward `InputEvent::Leave` and `WindowBlur` for the window
lifecycle as well. See the [same trace through both paths](../tests/canvas/interaction.rs).

### Synthetic two-contact evaluation

`canvas::TwoContact` is an opt-in helper for synthetic touch IDs. Pass the ID,
phase, drawing position and mutable camera to `update`. A single contact
returns `false` so ordinary editing remains possible. When two IDs are tracked,
the midpoint pans and the distance ratio zooms around the previous midpoint.
A third ID is ignored. Canceling either tracked ID clears both contacts.
If switching from a single-contact edit, cancel its preview before applying
the pair. Native pinch routing remains deferred pending device tests for
capture loss and parent scrolling.

### Wheel zoom

Try the [part inspector](../examples/README.md#part-inspector). Its [camera and picking code](../examples/viewport/view.rs) uses the same transform to paint both parts and map input back to the model.

Bind `on:wheel={handler}` in `html!`, `on-wheel="{zoom}"` in an HTML file or use `doc.listen(id, "wheel", false, handler)`. Wheel events carry `EventData::None`. Read the following values from `DomEvent` throughout capture, target and bubble.

| Accessor | Value during wheel dispatch |
|---|---|
| `position()` | Cursor position in logical window pixels from the top left |
| `canvas_position()` | Cursor in the target drawing, before the application's own camera transform |
| `wheel_delta()` | Requested movement in logical window pixels, positive right and down. CSS scaling and zoom leave this value unchanged. |
| `modifiers()` | Shift, Alt and the keyboard shortcut modifier. The shortcut is Command on macOS and Control without Alt on Windows and Linux. |

The desktop host reverses Winit's wheel sign on both axes. One line is 36 logical pixels. Pixel deltas and the cursor are divided by the window scale. Synthetic hosts pass these logical values directly to `PointerAction::Wheel(delta)` with the cursor and modifiers on `PointerInput`. Key events keep their own modifiers.

Call `prevent_default()` when consuming a gesture. For cursor-centered zoom, map the cursor back to the model with the old camera, then choose the new translation so that model point stays under the cursor. Signal writes flush even at a scroll limit. An unchanged view needs no redraw. Leave the event uncanceled to scroll the hit container and pass unused movement to its ancestors, subject to overscroll and modal boundaries. `stop_propagation()` alone allows scrolling. Vertical wheel input over open select options moves the highlight first and never reaches the drawing underneath.

### Middle and secondary buttons

Register `on:auxdown` on the canvas or an ancestor to opt in. An auxiliary press captures the hit target for `auxmove`, `auxup` and `auxcancel`. Middle and secondary buttons can be held together. Releasing the last one ends capture even outside the drawing. Clear any drag state on cancellation, including loss of window focus. A primary or touch drag already in progress keeps its capture.

These events carry `EventData::Pointer` with `Pointer::Mouse` and share the position and modifier accessors above. They have no built-in focus, click or menu action. Use `event.button()` to identify a press or release and `event.button_held(MouseButton::Middle)` to track an orbit during movement. Held state reflects the change just delivered. On a secondary release, the application can request a menu and call `view.show_popup(anchor, panel)` from its window handler. See the [orbit and menu tests](../tests/input/mouse.rs).

Use `view.handle_pointer` for all button transitions, motion and cancellation. Existing `handle_mouse_button` and `handle_with_modifiers` calls remain supported. `MouseButton::Primary` follows the existing pointer path. Only the primary button and touch use ordinary pointer activation. The returned boolean requests a frame when the view changes.

## Retained drawings and overlays

Run the [slide plate](../examples/README.md#drafting-and-clipped-export) to
resize a drawing pane and move its carriage. The inspector reports the plate
width, guide and carriage positions as text. Its keyboard commands, range
control and placement button provide alternatives to pointer placement.

Call `Canvas::retain` once per independently changing piece. A `CanvasLayer`
shares immutable commands, paths, shaped runs and any hit regions across clones.
Use `draw_layer(transform, &layer)` to place it. Each instance keeps its
application keys. Record separate keys for independently selectable copies.
Moving or scaling an instance changes its placement. Editing its geometry
requires a new recording for that piece. Use `layer(opacity, ...)` for an
isolated group whose overlap must composite once.

The [drawing code](../examples/drafting/scene.rs) records the base plate,
dimension marks and dashed centerline once. It shapes the labels with
`Font::shape` and passes the shared runs to `Canvas::text`. A second retained
recording moves along the slot. For a camera pan, change the transform supplied
to each `draw_layer`. Paint the guide last. Repositioning it leaves both
recordings intact. A renderer can still rebuild instances and look up cached
glyphs or paths. Raster text may require fresh glyphs at a new effective scale.

The renderer rejects retained groups outside a known clip before looking up
paths or allocating layer targets. Use an explicit viewport clip on a standalone
drawing. Bounds are conservative. Screen-space content, shadows and glyph
overhang can make an extent unknown. Such groups follow normal traversal.
An enclosing clip can bound the whole subtree. Picking still checks the
actual clip shapes and visits the visible keys in reverse paint order.

- `screen_space([x, y], |c| ...)` transforms the anchor through the camera,
  object fit and CSS. Local offsets from that point use unrotated logical
  window pixels. A 10 × 10 handle therefore covers 15 × 15 physical pixels
  at 1.5×. Its registered hit region follows the same transform.
- `hairline(from, to, color)` draws a straight segment one physical pixel wide.
  Axis-aligned segments snap to pixel centers. A scale change updates the
  stroke even with the original display list. Use `stroke_path` with
  `Stroke::with_dashes` for construction lines in model units.
- `image_region(destination, image, source)?` takes a source in image texels
  and a local destination. It clips a transformed placement of the same image.
  Empty or out-of-range sources fail before recording. `image_pattern` repeats
  a tile from its local origin across the requested area.
- `RadialGradient::new(center, radius, stops)` produces a clamped circular
  gradient in local coordinates for shapes and paths. The renderer reuses the
  same stop textures as linear gradients. A nonuniform transform produces an
  ellipse. This API does not extend the CSS or SVG parsers.

### Clipped headless output

The [exporter](../examples/drafting/export.rs) omits editor overlays when
composing the shared drawing, then calls `retain().clipped_scene(crop, clear)?`.
The crop is in drawing units. Its upper left becomes the output origin.
The clip keeps the exterior clear even on a larger target. Pass the same
texture registry to `OffscreenRenderer::with_textures`. For the example's
360 × 200 crop, `render(720, 400, 2.)` produces a 720 × 400 image.

Readback is tightly packed top-to-bottom RGBA8 with `4 * width` bytes per row.
RGB is the sRGB encoding of premultiplied linear-light color. Alpha is linear.
The paper in the example is opaque, so the bytes can go straight to the PNG
encoder. For transparent output to a straight-alpha consumer, decode RGB to
linear light first, divide by nonzero alpha, then encode as sRGB again. Set RGB
to zero for transparent pixels. `Image::from_rgba8` expects straight alpha.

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

Both registrations support `surface.resize([width, height])?` to request a fixed physical size and `surface.fit_to_canvas()` to resume automatic sizing. Each returns whether the request changed. Clones share requests. The ID and previously recorded drawings stay valid. Zero dimensions return an error immediately from `resize`. A size beyond the device limit fails at draw time with `SurfaceSizeError` carrying the ID, requested size and limit. Offscreen, inspect the source of `Error::Render` and render again after a smaller `resize`. A hosted input window receives `InputWindowEvent::SurfaceRejected` and can resize the same handle in its callback. The corrected request wakes the window for a retry.

Automatic sizing rounds each transformed axis length to the nearest physical pixel, with a minimum of one. Multiple instances in a scene share the largest width and height across surviving instances. A partial clip preserves the full rectangle's resolution. A fully clipped surface with no surviving instances stays pending. Windows on the same device reuse the result for each matching extent. A window with a different extent gets a separate target. The renderer discards unused sizes as the remaining scenes draw. Register separate surfaces for independent cameras, depth buffers or explicit size requests.

The factory receives the device and target format. Build pipelines and bindings there. Return a `Send + Sync` callback that records the pass into the supplied encoder. Initialize the entire view on first use and on resize. Silvan keeps the producer across resizes and reruns the factory on device recreation. Each target redraws only on first use, a change in physical extent or `surface.invalidate()`. Repeated requests coalesce before the next draw.

### Adding a view after presentation

Pass a clone to `Windows::set_external_textures` before running the desktop loop. Keep the original on the UI thread. Register the new producer, record its ID and refresh the affected window. The host synchronizes new registrations before preparing a scene or attaching another window to a shared device. Registration alone submits no frame. The lower-level `SurfaceRenderer` and `OffscreenRenderer` expose the same boundary explicitly.

```rust
// The export device already exists and uses the same registry as the windows.
let mut export = OffscreenRenderer::with_textures(&initial, &textures)?;
let detail = textures.register_resizable_surface(TextureAlpha::Premultiplied, make_detail);
assert_eq!(export.texture_status(detail.id()), TextureStatus::Pending);
export.sync_textures(&textures)?;
let mut canvas = Canvas::new();
canvas.texture(Rect::new(0., 0., 320., 240.), detail.id());
export.set_scene(&canvas.display_list(Color([0; 4])))?;
let pixels = export.render(320, 240, 1.)?;
```

Call `sync_textures` with the original registry or a clone on the factory thread. The renderer remains movable between threads. Synchronization runs each new factory once per device in registration order. It does not allocate a surface target until a draw needs it. A factory can retire an ID during this step. Further additions from inside a factory wait for the next synchronization.

| `texture_status(id)` | Meaning and response |
| --- | --- |
| `Pending` | The device has not synchronized this ID yet. |
| `Ready` | The device binding is usable. Size validation still occurs at draw time. |
| `Rejected(reason)` | This device cached a factory error or WGPU validation failure. Correct the producer and register a fresh ID. Healthy siblings remain usable. |
| `Retired` | The ID was removed or belongs to another registry. Discard stale work. |

Preparing a visible failed ID leaves the last prepared scene intact. Offscreen, inspect the `TextureError` in `Error::Render`. Desktop input windows receive `InputWindowEvent::TextureRejected`, and raw scenes receive `SceneEvent::TextureRejected`. Replace the failed ID or remove the panel and refresh. A failed dynamic window open reports its local setup failure to the opener. Propagating a handler error still terminates the application. Factory code should return an error for recoverable problems. A panic or a lost GPU device is outside this local error contract.

The [live example](../examples/live_views/main.rs) keeps the scene and camera on the CPU. Its [producer](../examples/live_views/producer.rs) creates color and depth attachments for each camera, optionally resolves four color samples into Silvan’s single-sampled target, and draws a separate depth-tested `R32Uint` object-ID pass. It reads IDs only after submission. Use the current physical extent for picks. Rebuild device resources from the CPU scene on recovery. Applications own conversion from their native color format, tone mapping and the choice of straight or premultiplied alpha in **linear light**. Silvan samples an sRGB view. Keep integer IDs separate from color filtering and multisample resolve.

### Worker updates and retirement

A worker can clone a `GpuSurface` and call
`invalidate()` after publishing its data. Changes to the requested size also
wake the host. The event loop coalesces notifications and compares each
window's last observed changes against its prepared, visible surfaces. A
window without a matching surface stays idle. Equal-sized samples on a shared
device reuse the completed target. A separate device has its own target.
An offscreen caller controls when to call `render`.

Keep a UI-thread clone of `ExternalTextures` to remove a producer at runtime.
First remove its ID from affected drawings and request a view refresh. Then
call `unregister(id)`. The first removal returns `true`, releases the CPU
factory and retires that ID across registry clones. Existing recordings that
still sample it fail on preparation or draw. Registrations use fresh IDs.
`try_invalidate` and `resize` report `RequestError::Closed` after retirement.
`invalidate` becomes a no-op and `fit_to_canvas` returns `false`.

The desktop host drops retired device bindings when handling the notification.
Offscreen renderers collect on preparation or drawing. Call
`collect_retired_textures()` to reclaim them while a renderer sits idle.
Already submitted GPU work can finish. A fresh device runs the remaining
factories again using the same live IDs. Retain CPU data in the factory and
create pipelines and other device-specific objects inside it. See the
[surface checks](../tests/canvas/surfaces.rs) and
[worker replay](../examples/drafting/smoke.rs).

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
