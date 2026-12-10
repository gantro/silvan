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

## Paint and composition

Linear gradients use local endpoints and ordered stops in the range 0–1. They follow the drawing's transform. Stops may coincide to make a hard edge. Colors extend beyond the outer stops and interpolate in premultiplied linear light. The Slug cache shares outlines across colors, gradients, transforms and device scales.

A layer clears to transparent, paints its contents in order and composites the result once with the supplied opacity. This preserves opaque overlaps inside a partially transparent group. Layers can contain other layers, text, paths and textures. Axis-aligned rectangular clips use a scissor. Other rectangular clips and path clips composite through the transformed shape. The renderer reuses one full-target attachment per simultaneously active layer or mask. Their combined working budget is 256 MiB per renderer. Opacity outside 0–1 and layer allocations over budget return rendering errors.

## External WGPU textures

Register a producer with `ExternalTextures::register(TextureAlpha::Straight, producer)` and record its returned ID with `Canvas::texture`. The producer receives the renderer's device and queue. Return a single-sampled 2D texture view compatible with float sampling and `TEXTURE_BINDING` usage. A producer that draws into the texture also needs `RENDER_ATTACHMENT`. Choose an sRGB view for sRGB-encoded color and declare `TextureAlpha::Premultiplied` when the decoded RGB already includes alpha.

Pass the registry to `OffscreenRenderer::with_textures`, `run_window_with_textures` or `run_input_window_with_textures`. Each new device invokes the producers and holds the resulting bindings. To supply live content, keep the texture and queue, submit new writes before the next draw and request a frame. The recorded ID continues to sample the updated view. The gallery's [texture producer](../examples/canvas_gallery/texture.rs) renders contour lines into a GPU texture in its own render pass.

## Transitions and redraws

`Transition::retarget` takes a target value, monotonic time, duration and easing. `value_at` samples the transition. Retargeting an active transition starts from its current value. Schedule frames while `active_at` is true and present the final value once. The gallery uses presentation callbacks for this and rests between interactions.

CSS `opacity` applies to an entire element and its descendants. With the `animations` feature, retained layouts accept `transition: opacity 200ms ease-in-out`. Supported durations use seconds or milliseconds. Timing functions include `linear`, `ease` (the default) and `ease-in-out`. `transition: none` applies the target immediately. Input windows drive the animation clock automatically. Offscreen callers can use `LayoutTree::update_at` and `advance_animations_at` with the same explicit timeline.

## Verification

```sh
cargo test --locked -p silvan --no-default-features --features canvas,macros,headless --test canvas
cargo run --locked -p silvan --example canvas_gallery -- --smoke
```

The pixel tests cover gradient stop interpolation, affine path sampling, clips, nested opacity, a CSS transition interrupted mid-flight, and external texture updates on separate devices. The smoke run activates the gallery button, presents the transition and exits after the final frame.
