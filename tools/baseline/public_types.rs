//! This client has no optional features and depends only on silvan.
use silvan::*;

pub fn metrics(registry: &mut FontRegistry, request: &FontRequest, spacing: NumericSpacing) -> f32 {
    registry.zero_advance(request, spacing)
}
pub fn editor<'a>(view: &'a InputView<'_>, id: NodeId) -> Option<&'a Editor> {
    view.editor(id)
}
pub fn inspect<'a>(view: &'a View, css: &'a Stylesheet) -> (&'a DomTemplate, &'a [Rule]) {
    (view.template(), &css.rules)
}
pub fn layers(icon: &Outline) -> (&[IconLayer], &BezPath) {
    (icon.layers(), icon.curves())
}
pub fn paint(style: EdgeStyle, rect: Rect) -> PaintCommand {
    PaintCommand::BoxEdges {
        rect,
        radii: [[0.; 2]; 4],
        widths: [1.; 4],
        colors: [Color([0; 4]); 4],
        styles: [style; 4],
    }
}
macro_rules! identity {
    ($($name:ident: $ty:ty),+) => {
        $(pub fn $name(value: $ty) -> $ty { value })+
    };
}
identity!(shadow: CssShadow, outer: OuterShadow, math: MathOp, stop: CssColorStop,
    image: BackgroundSource, id: ExternalTextureId, paint_group: CanvasGroup, clip: ClipShape,
    declarations: Vec<Declaration>, media: Media, selector: Selector, test: Test,
    template: TemplateNode, slot: TemplateSlot, attribute: TemplateAttribute, kind: TemplateKind,
    inline: InlineStyle, gradient: LinearGradient, layer: IconLayer, edge: EdgeStyle);

fn main() {}
