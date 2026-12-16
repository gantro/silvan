//! An imperative recorder. Nested closures scope transforms, clips and opacity.
pub use silvan_schema::canvas::{
    Affine, CanvasGroup, ClipShape, ColorStop, ExternalTextureId, LinearGradient, Paint,
    RadialGradient,
};
use silvan_schema::{
    Color, DisplayList, GlyphRun, Image, Outline, PaintCommand, Rect, TextRenderMode,
};
use std::sync::Arc;
mod camera;
mod hits;
mod recording;
pub use camera::{Camera, TwoContact};
pub(crate) use camera::{project, project_f64};
pub use hits::{HitRegions, Marquee};
pub use recording::CanvasLayer;

#[derive(Default)]
pub struct Canvas {
    commands: Vec<PaintCommand>,
    hits: HitRegions,
}
impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn fill_rect(&mut self, rect: Rect, paint: impl Into<Paint>) {
        self.commands
            .push(PaintCommand::PaintRect(rect, paint.into()));
    }
    /// Record an interactive rectangle. Unkeyed paint is always decorative.
    pub fn fill_rect_region(&mut self, key: u64, rect: Rect, paint: impl Into<Paint>) {
        let paint = paint.into();
        self.hits.record(key, ClipShape::Rect(rect), &paint);
        self.fill_rect(rect, paint);
    }
    /// Record an interactive fill or expanded stroke using the very same outline.
    pub fn fill_region(&mut self, key: u64, path: &Outline, paint: impl Into<Paint>) {
        let paint = paint.into();
        self.hits.record(key, ClipShape::Path(path.clone()), &paint);
        self.fill(path, paint);
    }
    pub fn fill(&mut self, path: &Outline, paint: impl Into<Paint>) {
        self.commands
            .push(PaintCommand::PaintPath(path.clone(), paint.into()));
    }
    /// Instance a compiled icon in a destination rectangle. Its currentColor follows the tint.
    pub fn icon(&mut self, rect: Rect, icon: &Outline, color: Color) {
        self.commands
            .push(PaintCommand::FillPath(rect, icon.clone(), color));
    }
    /// Crop a source rectangle in texels and draw it into a local destination.
    /// The same image allocation and GPU binding can serve multiple crops.
    pub fn image_region(
        &mut self,
        dest: Rect,
        image: Arc<Image>,
        source: Rect,
    ) -> Result<(), crate::ValidationError> {
        let [w, h] = image.size().map(|n| n as f32);
        if dest.is_empty()
            || source.is_empty()
            || source.x < 0.
            || source.y < 0.
            || source.x + source.width > w
            || source.y + source.height > h
        {
            return Err(crate::ValidationError::Value(
                "image crop needs a positive destination and an in-bounds source".into(),
            ));
        }
        let sx = dest.width / source.width;
        let sy = dest.height / source.height;
        let full = Rect::new(
            dest.x - source.x * sx,
            dest.y - source.y * sy,
            w * sx,
            h * sy,
        );
        if full.is_empty() {
            return Err(crate::ValidationError::Value(
                "image crop transform exceeds the drawing range".into(),
            ));
        }
        self.clipped(ClipShape::Rect(dest), |c| c.image(full, image));
        Ok(())
    }
    /// Tile an image from the tile origin in both directions across the area.
    pub fn image_pattern(&mut self, area: Rect, tile: Rect, image: Arc<Image>) {
        self.commands.push(PaintCommand::Background {
            area,
            tile,
            period: [tile.width, tile.height],
            source: silvan_schema::BackgroundSource::Image(image),
        });
    }
    /// Record a straight, one-physical-pixel line. Axis-aligned lines snap to pixel centers.
    pub fn hairline(&mut self, from: [f32; 2], to: [f32; 2], color: Color) {
        self.commands
            .push(PaintCommand::Hairline { from, to, color });
    }
    /// Draw in logical screen units around a model point, retaining ancestor clips.
    pub fn screen_space(&mut self, anchor: [f32; 2], record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Screen(anchor), record);
    }
    pub fn image(&mut self, rect: Rect, image: Arc<Image>) {
        self.commands.push(PaintCommand::DrawImage(rect, image));
    }
    pub fn texture(&mut self, rect: Rect, id: ExternalTextureId) {
        self.commands.push(PaintCommand::DrawTexture(rect, id));
    }
    /// Use the advance and metrics of the same shaped run for measurement and painting.
    pub fn text(
        &mut self,
        run: Arc<GlyphRun>,
        baseline: [f32; 2],
        color: Color,
        mode: TextRenderMode,
    ) {
        self.commands.push(PaintCommand::DrawGlyphRun {
            run,
            baseline,
            color,
            mode,
        });
    }
    fn group(&mut self, group: CanvasGroup, record: impl FnOnce(&mut Self)) {
        let mut child = Self::new();
        record(&mut child);
        let (commands, regions) = child.finish_with_hits();
        if !regions.is_empty() {
            self.hits.group(&group, Arc::new(regions));
        }
        self.commands.push(PaintCommand::Group(group, commands));
    }
    pub fn transformed(&mut self, transform: Affine, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Transform(transform), record);
    }
    pub fn clipped(&mut self, clip: ClipShape, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Clip(clip), record);
    }
    pub fn layer(&mut self, opacity: f32, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Layer { opacity }, record);
    }
    /// Instance an already recorded subtree without copying its commands.
    pub fn draw(&mut self, transform: Affine, commands: Arc<[PaintCommand]>) {
        self.commands.push(PaintCommand::Group(
            CanvasGroup::Transform(transform),
            commands,
        ));
    }
    /// Keep the hit map for independent picking or use Document::bind_interactive_canvas.
    pub fn finish_with_hits(self) -> (Arc<[PaintCommand]>, HitRegions) {
        (self.commands.into(), self.hits)
    }
    /// Finish a paint-only recording, discarding any hit regions.
    pub fn finish(self) -> Arc<[PaintCommand]> {
        self.commands.into()
    }
    pub fn display_list(self, clear: Color) -> DisplayList {
        DisplayList {
            clear,
            commands: self.commands,
        }
    }
}
