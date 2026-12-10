use kurbo::BezPath;
#[cfg(test)]
use kurbo::PathEl;
use silvan_schema::{FillRule, Outline, Rect};

/// Read a monochrome SVG with a viewBox and a single filled path.
/// The caller supplies its color. Path commands include curves and elliptical arcs.
pub fn svg_icon(xml: &str) -> Result<Outline, String> {
    parse_icon(xml).map(|(outline, _)| outline)
}

/// Prepare the same icon for a compiled asset and locate encoding errors at its path.
pub fn prepare_svg(xml: &str) -> Result<(Outline, Vec<[f32; 4]>), String> {
    let (outline, pos) = parse_icon(xml)?;
    let bands = crate::encode_slug(&outline).map_err(|e| format!("{pos}: {e}"))?;
    if !bands.iter().flatten().all(|n| n.is_finite()) {
        return Err(format!("{pos}: path exceeds the Slug coordinate range"));
    }
    Ok((outline, bands))
}

fn parse_icon(xml: &str) -> Result<(Outline, roxmltree::TextPos), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("{}: {e}", e.pos()))?;
    let svg = doc.root_element();
    let at = |node: roxmltree::Node<'_, '_>, message: &str| {
        format!("{}: {message}", doc.text_pos_at(node.range().start))
    };
    let at_value = |node: roxmltree::Node<'_, '_>, name: &str| {
        doc.text_pos_at(
            node.attribute_node(name)
                .map_or_else(|| node.range().start, |a| a.range_value().start),
        )
    };
    if svg.tag_name().name() != "svg" {
        return Err(at(svg, "expected an svg root"));
    }
    let check_attributes =
        |node: roxmltree::Node<'_, '_>, allowed: &[&str]| -> Result<(), String> {
            for a in node.attributes() {
                if !allowed.contains(&a.name()) {
                    return Err(format!(
                        "{}: unsupported {} attribute {}",
                        doc.text_pos_at(a.range().start),
                        node.tag_name().name(),
                        a.name()
                    ));
                }
            }
            Ok(())
        };
    check_attributes(svg, &["viewBox", "width", "height"])?;
    let view_box = at_value(svg, "viewBox");
    let coords = svg
        .attribute("viewBox")
        .ok_or_else(|| at(svg, "missing SVG viewBox"))?
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| format!("{view_box}: invalid viewBox"))?;
    let [x, y, w, h] = coords[..] else {
        return Err(format!("{view_box}: viewBox requires four numbers"));
    };
    let mut children = svg.children().filter(|n| n.is_element());
    let node = children.next().ok_or_else(|| at(svg, "missing SVG path"))?;
    if let Some(extra) = children.next() {
        return Err(at(extra, "icon requires one SVG path"));
    }
    if node.tag_name().name() != "path" || node.children().any(|n| n.is_element()) {
        return Err(at(node, "icon requires one SVG path"));
    }
    check_attributes(node, &["d", "fill", "fill-rule"])?;
    if node.attribute("fill").is_some_and(|f| f != "currentColor") {
        return Err(format!(
            "{}: icon supports currentColor fill",
            at_value(node, "fill")
        ));
    }
    let rule = match node.attribute("fill-rule").unwrap_or("nonzero") {
        "nonzero" => FillRule::NonZero,
        "evenodd" => FillRule::EvenOdd,
        _ => {
            return Err(format!(
                "{}: invalid SVG fill-rule",
                at_value(node, "fill-rule")
            ));
        }
    };
    let pos = at_value(node, "d");
    let source = BezPath::from_svg(
        node.attribute("d")
            .ok_or_else(|| at(node, "missing path data"))?,
    )
    .map_err(|e| format!("{pos}: {e}"))?;
    let closed = crate::path::closed_contours(&source);
    let outline = Outline::new(closed, Rect::new(x, y, w, h), rule)
        .map_err(|e| format!("{view_box}: {e}"))?;
    Ok((outline, pos))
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
