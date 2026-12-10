use kurbo::{BezPath, PathEl};
use silvan_schema::{FillRule, Outline, Rect};

/// Read a monochrome SVG with a viewBox and a single filled path.
/// The caller supplies its color. Path commands include curves and elliptical arcs.
pub fn svg_icon(xml: &str) -> Result<Outline, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let svg = doc.root_element();
    if svg.tag_name().name() != "svg" {
        return Err("expected an svg root".into());
    }
    let check_attributes =
        |node: roxmltree::Node<'_, '_>, allowed: &[&str]| -> Result<(), String> {
            for a in node.attributes() {
                if !allowed.contains(&a.name()) {
                    return Err(format!(
                        "unsupported {} attribute {}",
                        node.tag_name().name(),
                        a.name()
                    ));
                }
            }
            Ok(())
        };
    check_attributes(svg, &["viewBox", "width", "height"])?;
    let coords = svg
        .attribute("viewBox")
        .ok_or("missing SVG viewBox")?
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "invalid viewBox")?;
    let [x, y, w, h] = coords[..] else {
        return Err("viewBox requires four numbers".into());
    };
    let mut children = svg.children().filter(|n| n.is_element());
    let node = children.next().ok_or("missing SVG path")?;
    if children.next().is_some()
        || node.tag_name().name() != "path"
        || node.children().any(|n| n.is_element())
    {
        return Err("icon requires one SVG path".into());
    }
    check_attributes(node, &["d", "fill", "fill-rule"])?;
    if node.attribute("fill").is_some_and(|f| f != "currentColor") {
        return Err("icon supports currentColor fill".into());
    }
    let rule = match node.attribute("fill-rule").unwrap_or("nonzero") {
        "nonzero" => FillRule::NonZero,
        "evenodd" => FillRule::EvenOdd,
        _ => return Err("invalid SVG fill-rule".into()),
    };
    let source = BezPath::from_svg(node.attribute("d").ok_or("missing path data")?)
        .map_err(|e| e.to_string())?;
    // SVG implicitly closes open subpaths for fill operations.
    let mut closed = BezPath::new();
    let mut open = false;
    for el in source.iter() {
        if matches!(el, PathEl::MoveTo(_)) && open {
            closed.close_path();
        }
        open = !matches!(el, PathEl::ClosePath);
        closed.push(el);
    }
    if open {
        closed.close_path();
    }
    Outline::new(closed, Rect::new(x, y, w, h), rule).map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_the_icon_subset_and_closes_each_filled_subpath() {
        let icon =
            svg_icon(r#"<svg viewBox="-1,-2,8,8"><path d="M0 0L3 4L4 1 M1 1L2 3L3 2"/></svg>"#)
                .unwrap();
        assert_eq!(icon.bounds(), Rect::new(-1., -2., 8., 8.));
        assert_eq!(
            icon.curves()
                .iter()
                .filter(|el| matches!(el, PathEl::ClosePath))
                .count(),
            2
        );
        for invalid in [
            r#"<svg viewBox="0 0 0 8"><path d="M0 0L1 1Z"/></svg>"#,
            r#"<svg viewBox="0 0 8 8"><path stroke="red" d="M0 0L1 1Z"/></svg>"#,
            r#"<svg viewBox="0 0 8 8"><image href="external.png"/></svg>"#,
        ] {
            assert!(svg_icon(invalid).is_err());
        }
    }
}
