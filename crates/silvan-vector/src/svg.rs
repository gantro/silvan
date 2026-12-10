use kurbo::{Affine, BezPath, Cap, Circle, Ellipse, Join, Point, Shape, Stroke};
use roxmltree::Node;
use silvan_schema::{
    Color, FillRule, IconLayer, Outline, Rect,
    canvas::{ColorStop, LinearGradient, Paint},
    css::parse_color,
};
use std::collections::HashMap;

/// Each drawable has its own fill rule and shares the asset's viewBox.
pub struct PreparedSvg {
    pub bounds: Rect,
    pub layers: Vec<(IconLayer, Vec<[f32; 4]>)>,
}

pub fn svg_icon(xml: &str) -> Result<Outline, String> {
    let (bounds, mut layers) = parse(xml)?;
    if layers.len() == 1 && layers[0].0.paint.is_none() {
        Ok(layers.pop().unwrap().0.outline)
    } else {
        Ok(Outline::from_layers(
            bounds,
            layers.into_iter().map(|l| l.0).collect(),
        ))
    }
}

pub fn prepare_svg(xml: &str) -> Result<PreparedSvg, String> {
    let (bounds, shapes) = parse(xml)?;
    let mut layers = Vec::with_capacity(shapes.len());
    for (layer, pos) in shapes {
        let bands = crate::encode_slug(&layer.outline).map_err(|e| format!("{pos}: {e}"))?;
        if !bands.iter().flatten().all(|n| n.is_finite()) {
            return Err(format!("{pos}: path exceeds the Slug coordinate range"));
        }
        layers.push((layer, bands));
    }
    Ok(PreparedSvg { bounds, layers })
}

type Layers = Vec<(IconLayer, roxmltree::TextPos)>;
type Element<'a> = Node<'a, 'a>;
fn pos(n: Element<'_>) -> roxmltree::TextPos {
    n.document().text_pos_at(n.range().start)
}
fn err(n: Element<'_>, s: impl std::fmt::Display) -> String {
    format!("{}: {s}", pos(n))
}
fn children(n: Element<'_>) -> impl Iterator<Item = Element<'_>> {
    n.children().filter(Node::is_element)
}
fn attrs(n: Element<'_>, allowed: &[&str], presentation: bool) -> Result<(), String> {
    const STYLE: &[&str] = &[
        "fill",
        "fill-rule",
        "stroke",
        "stroke-width",
        "stroke-linecap",
        "stroke-linejoin",
        "transform",
        "color",
    ];
    for a in n.attributes() {
        if !allowed.contains(&a.name()) && !(presentation && STYLE.contains(&a.name())) {
            return Err(format!(
                "{}: unsupported {} attribute {}",
                n.document().text_pos_at(a.range().start),
                n.tag_name().name(),
                a.name()
            ));
        }
    }
    Ok(())
}
fn number(s: &str) -> Result<f64, &'static str> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| (*n as f32).is_finite())
        .ok_or("expected finite number")
}
fn numbers(s: &str) -> Result<Vec<f64>, &'static str> {
    s.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(number)
        .collect()
}
fn transform(mut s: &str) -> Result<Affine, &'static str> {
    let mut matrix = Affine::IDENTITY;
    while !s.trim().is_empty() {
        let (name, args) = s
            .trim_start()
            .split_once('(')
            .ok_or("invalid SVG transform")?;
        let (args, rest) = args.split_once(')').ok_or("invalid SVG transform")?;
        let args = numbers(args)?;
        matrix *= match (name.trim(), args.as_slice()) {
            ("translate", [x]) => Affine::translate((*x, 0.)),
            ("translate", [x, y]) => Affine::translate((*x, *y)),
            ("scale", [v]) => Affine::scale(*v),
            ("scale", [x, y]) => Affine::scale_non_uniform(*x, *y),
            ("rotate", [a]) => Affine::rotate(a.to_radians()),
            ("rotate", [a, x, y]) => {
                Affine::translate((*x, *y))
                    * Affine::rotate(a.to_radians())
                    * Affine::translate((-x, -y))
            }
            ("matrix", [a, b, c, d, e, f]) => Affine::new([*a, *b, *c, *d, *e, *f]),
            _ => return Err("unsupported SVG transform"),
        };
        s = rest.trim_start().strip_prefix(',').unwrap_or(rest);
    }
    if !matrix.is_finite() {
        return Err("nonfinite SVG transform");
    }
    Ok(matrix)
}

struct Gradient {
    points: [f64; 4],
    stops: Vec<ColorStop>,
    user_space: bool,
}
impl Gradient {
    fn read(n: Element<'_>, view_box: Rect) -> Result<Self, String> {
        attrs(n, &["id", "x1", "y1", "x2", "y2", "gradientUnits"], false)?;
        let user_space = match n.attribute("gradientUnits").unwrap_or("objectBoundingBox") {
            "userSpaceOnUse" => true,
            "objectBoundingBox" => false,
            _ => return Err(err(n, "invalid gradientUnits")),
        };
        let coord = |key, default: &str, origin: f32, extent: f32| -> Result<f64, String> {
            let s = n.attribute(key).unwrap_or(default);
            if let Some(percent) = s.strip_suffix('%') {
                let fraction = number(percent).map_err(|e| err(n, e))? / 100.;
                Ok(if user_space {
                    f64::from(origin) + fraction * f64::from(extent)
                } else {
                    fraction
                })
            } else {
                number(s).map_err(|e| err(n, e))
            }
        };
        let points = [
            coord("x1", "0%", view_box.x, view_box.width)?,
            coord("y1", "0%", view_box.y, view_box.height)?,
            coord("x2", "100%", view_box.x, view_box.width)?,
            coord("y2", "0%", view_box.y, view_box.height)?,
        ];
        let mut stops = vec![];
        for stop in children(n) {
            if stop.tag_name().name() != "stop" || children(stop).next().is_some() {
                return Err(err(stop, "expected gradient stop"));
            }
            attrs(stop, &["offset", "stop-color", "stop-opacity"], false)?;
            let s = stop.attribute("offset").unwrap_or("0");
            let offset = if let Some(s) = s.strip_suffix('%') {
                number(s).map_err(|e| err(stop, e))? / 100.
            } else {
                number(s).map_err(|e| err(stop, e))?
            };
            let mut color = parse_color(stop.attribute("stop-color").unwrap_or("black"))
                .ok_or_else(|| err(stop, "invalid gradient stop color"))?;
            let alpha =
                number(stop.attribute("stop-opacity").unwrap_or("1")).map_err(|e| err(stop, e))?;
            color.0[3] = (f64::from(color.0[3]) * alpha.clamp(0., 1.)).round() as u8;
            stops.push(ColorStop {
                offset: offset as f32,
                color,
            });
        }
        LinearGradient::new(
            [points[0] as f32, points[1] as f32],
            [points[2] as f32, points[3] as f32],
            stops.clone(),
        )
        .map_err(|e| err(n, e))?;
        Ok(Self {
            points,
            stops,
            user_space,
        })
    }
    fn paint(&self, mut world: Affine, bounds: kurbo::Rect) -> Option<Paint> {
        if !self.user_space {
            world *= Affine::translate((bounds.x0, bounds.y0))
                * Affine::scale_non_uniform(bounds.width(), bounds.height());
        }
        if world.determinant() == 0. {
            return None;
        }
        let [x, y, x2, y2] = self.points;
        let (dx, dy) = (x2 - x, y2 - y);
        let [a, b, c, d, e, f] = world.inverse().as_coeffs();
        let len = dx * dx + dy * dy;
        let projection = [
            dx * a + dy * b,
            dx * c + dy * d,
            dx * (e - x) + dy * (f - y),
        ]
        .map(|n| (n / len) as f32);
        LinearGradient::from_projection(projection, self.stops.clone())
            .ok()
            .map(Paint::Linear)
    }
}

#[derive(Clone, Copy)]
struct Style<'a> {
    fill: &'a str,
    stroke: &'a str,
    color: &'a str,
    rule: FillRule,
    width: f64,
    cap: Cap,
    join: Join,
    matrix: Affine,
}
impl<'a> Style<'a> {
    fn inherit(mut self, n: Element<'a>) -> Result<Self, String> {
        self.fill = n.attribute("fill").unwrap_or(self.fill);
        self.stroke = n.attribute("stroke").unwrap_or(self.stroke);
        if let Some(c) = n.attribute("color").filter(|c| *c != "currentColor") {
            parse_color(c).ok_or_else(|| err(n, "invalid SVG color"))?;
            self.color = c;
        }
        if let Some(r) = n.attribute("fill-rule") {
            self.rule = match r {
                "evenodd" => FillRule::EvenOdd,
                "nonzero" => FillRule::NonZero,
                _ => return Err(err(n, "invalid SVG fill-rule")),
            };
        }
        if let Some(w) = n.attribute("stroke-width") {
            self.width = number(w).map_err(|e| err(n, e))?;
            if self.width < 0. {
                return Err(err(n, "negative stroke width"));
            }
        }
        if let Some(c) = n.attribute("stroke-linecap") {
            self.cap = match c {
                "butt" => Cap::Butt,
                "round" => Cap::Round,
                "square" => Cap::Square,
                _ => return Err(err(n, "invalid stroke-linecap")),
            };
        }
        if let Some(j) = n.attribute("stroke-linejoin") {
            self.join = match j {
                "miter" => Join::Miter,
                "round" => Join::Round,
                "bevel" => Join::Bevel,
                _ => return Err(err(n, "invalid stroke-linejoin")),
            };
        }
        self.matrix *= transform(n.attribute("transform").unwrap_or("")).map_err(|e| err(n, e))?;
        Ok(self)
    }
}

fn shape(n: Element<'_>) -> Result<BezPath, String> {
    let get = |key| number(n.attribute(key).unwrap_or("0")).map_err(|e| err(n, e));
    let size = |key| {
        let v = get(key)?;
        if v < 0. {
            Err(err(n, "negative SVG dimension"))
        } else {
            Ok(v)
        }
    };
    let path = match n.tag_name().name() {
        "path" => {
            attrs(n, &["d"], true)?;
            BezPath::from_svg(
                n.attribute("d")
                    .ok_or_else(|| err(n, "missing path data"))?,
            )
            .map_err(|e| err(n, e))?
        }
        "rect" => {
            attrs(n, &["x", "y", "width", "height", "rx", "ry"], true)?;
            let (x, y, w, h) = (get("x")?, get("y")?, size("width")?, size("height")?);
            let rx = size(if n.has_attribute("rx") { "rx" } else { "ry" })?.min(w * 0.5);
            let ry = size(if n.has_attribute("ry") { "ry" } else { "rx" })?.min(h * 0.5);
            if rx == 0. || ry == 0. {
                kurbo::Rect::new(x, y, x + w, y + h).to_path(0.01)
            } else {
                Affine::translate((x, y))
                    * Affine::scale_non_uniform(rx, ry)
                    * kurbo::RoundedRect::new(0., 0., w / rx, h / ry, 1.).to_path(0.01)
            }
        }
        "circle" => {
            attrs(n, &["cx", "cy", "r"], true)?;
            Circle::new((get("cx")?, get("cy")?), size("r")?).to_path(0.01)
        }
        "ellipse" => {
            attrs(n, &["cx", "cy", "rx", "ry"], true)?;
            Ellipse::new((get("cx")?, get("cy")?), (size("rx")?, size("ry")?), 0.).to_path(0.01)
        }
        "line" => {
            attrs(n, &["x1", "y1", "x2", "y2"], true)?;
            let mut p = BezPath::new();
            p.move_to((get("x1")?, get("y1")?));
            p.line_to((get("x2")?, get("y2")?));
            p
        }
        "polygon" => {
            attrs(n, &["points"], true)?;
            let points = numbers(n.attribute("points").unwrap_or("")).map_err(|e| err(n, e))?;
            if points.len() < 6 || !points.len().is_multiple_of(2) {
                return Err(err(n, "polygon requires at least three coordinate pairs"));
            }
            let mut p = BezPath::new();
            for (i, xy) in points.as_chunks::<2>().0.iter().enumerate() {
                let pt = Point::new(xy[0], xy[1]);
                if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
            }
            p.close_path();
            p
        }
        other => return Err(err(n, format!("unsupported SVG element {other}"))),
    };
    if !path.is_finite() {
        return Err(err(n, "nonfinite SVG shape"));
    }
    if let Some(child) = children(n).next() {
        return Err(err(child, "unexpected SVG child"));
    }
    Ok(path)
}

fn visit<'a>(
    n: Element<'a>,
    inherited: Style<'a>,
    defs: &HashMap<&str, Gradient>,
    bounds: Rect,
    out: &mut Layers,
) -> Result<(), String> {
    let style = inherited.inherit(n)?;
    if n.tag_name().name() == "g" {
        attrs(n, &[], true)?;
        for c in children(n) {
            visit(c, style, defs, bounds, out)?
        }
        return Ok(());
    }
    let path = shape(n)?;
    let bbox = path.bounding_box();
    let empty_shape = matches!(n.tag_name().name(), "rect" | "circle" | "ellipse")
        && (bbox.width() == 0. || bbox.height() == 0.);
    for (stroke, source) in [(false, style.fill), (true, style.stroke)] {
        if source == "none" {
            continue;
        }
        let source = if source == "currentColor" {
            style.color
        } else {
            source
        };
        let paint = if let Some(id) = source
            .strip_prefix("url(#")
            .and_then(|s| s.strip_suffix(')'))
        {
            let gradient = defs.get(id).ok_or_else(|| err(n, "unknown SVG gradient"))?;
            let Some(p) = gradient.paint(style.matrix, bbox) else {
                continue;
            };
            Some(p)
        } else if source == "currentColor" {
            None
        } else {
            Some(Paint::Solid(parse_color(source).ok_or_else(|| {
                err(n, format!("unsupported SVG paint {source}"))
            })?))
        };
        if empty_shape || style.matrix.determinant() == 0. {
            continue;
        }
        let (curves, rule) = if stroke {
            if style.width == 0. {
                continue;
            }
            let pen = Stroke::new(style.width)
                .with_caps(style.cap)
                .with_join(style.join);
            (
                kurbo::stroke(path.iter(), &pen, &Default::default(), 0.01),
                FillRule::NonZero,
            )
        } else {
            if n.tag_name().name() == "line" {
                continue;
            }
            (crate::path::closed_contours(&path), style.rule)
        };
        let outline = Outline::new(style.matrix * curves, bounds, rule).map_err(|e| err(n, e))?;
        out.push((IconLayer { outline, paint }, pos(n)));
    }
    Ok(())
}
fn parse(xml: &str) -> Result<(Rect, Layers), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("{}: {e}", e.pos()))?;
    let svg = doc.root_element();
    if svg.tag_name().name() != "svg" {
        return Err(err(svg, "expected an svg root"));
    }
    attrs(svg, &["viewBox", "width", "height"], true)?;
    let v = numbers(
        svg.attribute("viewBox")
            .ok_or_else(|| err(svg, "missing SVG viewBox"))?,
    )
    .map_err(|e| err(svg, e))?;
    let [x, y, w, h] = v[..] else {
        return Err(err(svg, "viewBox requires four numbers"));
    };
    let bounds = Rect::new(x as f32, y as f32, w as f32, h as f32);
    if bounds.is_empty() {
        return Err(err(svg, "expected a positive finite viewBox"));
    }
    let mut defs = HashMap::new();
    for d in children(svg).filter(|d| d.tag_name().name() == "defs") {
        attrs(d, &[], false)?;
        for g in children(d) {
            if g.tag_name().name() != "linearGradient" {
                return Err(err(g, "unsupported SVG definition"));
            }
            let id = g
                .attribute("id")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| err(g, "gradient requires an id"))?;
            if defs.insert(id, Gradient::read(g, bounds)?).is_some() {
                return Err(err(g, "duplicate gradient id"));
            }
        }
    }
    let style = Style {
        fill: "currentColor",
        stroke: "none",
        color: "currentColor",
        rule: FillRule::NonZero,
        width: 1.,
        cap: Cap::Butt,
        join: Join::Miter,
        matrix: Affine::IDENTITY,
    }
    .inherit(svg)?;
    let mut layers = vec![];
    for c in children(svg).filter(|c| c.tag_name().name() != "defs") {
        visit(c, style, &defs, bounds, &mut layers)?
    }
    if layers.is_empty() {
        layers.push((
            IconLayer {
                outline: Outline::new(BezPath::new(), bounds, FillRule::NonZero)
                    .map_err(|e| err(svg, e))?,
                paint: Some(Paint::Solid(Color([0; 4]))),
            },
            pos(svg),
        ));
    }
    Ok((bounds, layers))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gradient_projection_and_stroke_width_follow_nested_svg_transforms() {
        let svg = r##"<svg viewBox="-10 -5 80 60">
          <g transform="translate(8 5)"><g transform="scale(2 3)">
            <rect x="1" y="2" width="12" height="4" fill="url(#slope)"/>
            <line x1="1" y1="2" x2="13" y2="2" stroke="#ff8000" stroke-width="2"/>
          </g></g>
          <defs><linearGradient id="slope" x2="1" y2="1"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs>
        </svg>"##;
        let asset = prepare_svg(svg).unwrap();
        let [(rect, _), (line, _)] = asset.layers.as_slice() else {
            panic!("expected a fill and stroke")
        };
        let [a, b, c] = match &rect.paint {
            Some(Paint::Linear(g)) => g.projection(),
            _ => panic!("expected gradient"),
        };
        let t = |x, y| a * x + b * y + c;
        for (x, y, expected) in [
            (10., 11., 0.),
            (34., 11., 0.5),
            (10., 23., 0.5),
            (34., 23., 1.),
        ] {
            assert!((t(x, y) - expected).abs() < 1e-5);
        }
        assert_eq!(
            line.outline.curves().bounding_box(),
            kurbo::Rect::new(10., 8., 34., 14.)
        );
    }

    #[test]
    fn validates_the_icon_subset_and_closes_each_filled_subpath() {
        let icon =
            svg_icon(r#"<svg viewBox="-1,-2,8,8"><path d="M0 0L3 4L4 1 M1 1L2 3L3 2"/></svg>"#)
                .unwrap();
        assert_eq!(icon.bounds(), Rect::new(-1., -2., 8., 8.));
        assert_eq!(
            icon.curves()
                .iter()
                .filter(|el| matches!(el, kurbo::PathEl::ClosePath))
                .count(),
            2
        );
        for invalid in [
            r#"<svg viewBox="0 0 0 8"><path d="M0 0L1 1Z"/></svg>"#,
            r#"<svg viewBox="0 0 8 8"><path filter="url(#blur)" d="M0 0L1 1Z"/></svg>"#,
            r#"<svg viewBox="0 0 8 8"><image href="external.png"/></svg>"#,
        ] {
            assert!(svg_icon(invalid).is_err());
        }
    }
}
