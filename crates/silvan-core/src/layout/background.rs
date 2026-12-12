use super::*;
use silvan_schema::BackgroundSource;

fn pair(v: Option<&Value>) -> [Option<&Value>; 2] {
    match v {
        Some(Value::List(v)) if v.len() == 2 => [Some(&v[0]), Some(&v[1])],
        _ => [None, None],
    }
}
fn size(size: Option<&Value>, area: [f32; 2], natural: Option<[f32; 2]>) -> [f32; 2] {
    let [w, h] = natural.unwrap_or(area);
    if let Some(keyword @ ("cover" | "contain")) = size.and_then(Value::word) {
        if natural.is_none() {
            return area;
        }
        let (sx, sy) = (area[0] / w, area[1] / h);
        let scale = if keyword == "cover" {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        return [w * scale, h * scale];
    }
    let dims = pair(size);
    let fixed = |i: usize| {
        dims[i]
            .filter(|v| v.word() != Some("auto"))
            .map(|v| geometry::length(v, area[i]))
    };
    match (fixed(0), fixed(1)) {
        (None, None) => [w, h],
        (Some(x), None) => [x, natural.map_or(h, |_| x * h / w)],
        (None, Some(y)) => [natural.map_or(w, |_| y * w / h), y],
        (Some(x), Some(y)) => [x, y],
    }
}
pub(super) fn position(value: Option<&Value>, free: f32) -> f32 {
    match value {
        Some(Value::List(offset)) => free - geometry::length(&offset[0], free),
        Some(v) => geometry::length(v, free),
        None => 0.,
    }
}

impl LayoutTree<'_> {
    fn background_box(&self, p: &Placed, property: P, index: usize) -> Region {
        let style = &self.nodes[&p.id].style;
        let keyword = style
            .get(&property)
            .map(|v| v.layer(index))
            .and_then(Value::word)
            .unwrap_or(if property == P::BackgroundOrigin {
                "padding-box"
            } else {
                "border-box"
            });
        if keyword == "border-box" {
            return p.region;
        }
        let b = p.insets.as_ref().map_or_else(
            || self.tree.layout(self.nodes[&p.id].key).unwrap().border,
            |i| i.border,
        );
        let rect = if keyword == "content-box" {
            p.insets
                .as_ref()
                .map_or_else(|| self.content_box(p.id, p.rect), |i| i.content(p.rect))
        } else {
            Rect::new(
                p.rect.x + b.left,
                p.rect.y + b.top,
                (p.rect.width - b.left - b.right).max(0.),
                (p.rect.height - b.top - b.bottom).max(0.),
            )
        };
        p.region.inset(rect)
    }
    pub(super) fn paint_background(&self, p: &Placed, out: &mut Vec<PaintCommand>) {
        let style = &self.nodes[&p.id].style;
        let ink = style
            .get(&P::BackgroundColor)
            .and_then(|v| v.color().or_else(|| v.used_color(self.paint_color(p.id))));
        #[cfg(any(feature = "animations", feature = "canvas"))]
        let ink = self.timeline.ink(p.id, P::BackgroundColor).or(ink);
        let image = style.get(&P::BackgroundImage);
        if ink.is_none() && image.is_none() {
            return;
        }
        let layers = image.map_or(&[][..], Value::layers);
        if let Some(ink) = ink
            && ink.0[3] != 0
        {
            let clip = self.background_box(p, P::BackgroundClip, layers.len().saturating_sub(1));
            let start = out.len();
            out.push(PaintCommand::FillRect(clip.rect, ink));
            if clip != p.region && clip.radius > 0. {
                wrap_group(start, CanvasGroup::Clip(clip.clip()), out);
            }
        }
        for (index, source) in layers.iter().enumerate().rev() {
            let clip = self.background_box(p, P::BackgroundClip, index);
            let start = out.len();
            if let Some(command) = self.background_layer(p, clip.rect, source, index) {
                out.push(command);
            }
            if clip != p.region && clip.radius > 0. {
                wrap_group(start, CanvasGroup::Clip(clip.clip()), out);
            }
        }
    }
    fn background_layer(
        &self,
        p: &Placed,
        clip: Rect,
        source: &Value,
        index: usize,
    ) -> Option<PaintCommand> {
        let bitmap = match source {
            Value::Image(key) => Some(self.images.get(key)?),
            Value::Function(..)
            | Value::Gradient { .. }
            | Value::GradientWithCurrentColor { .. } => None,
            _ => return None,
        };
        let style = &self.nodes[&p.id].style;
        let layer = |p| style.get(&p).map(|v| v.layer(index));
        let dims_value = layer(P::BackgroundSize);
        let origin = self.background_box(p, P::BackgroundOrigin, index).rect;
        let extent = [origin.width, origin.height];
        let natural = bitmap.map(|i| i.size().map(|n| n as f32));
        let mut tile = size(dims_value, extent, natural);
        if tile.into_iter().any(|n| n <= 0. || !n.is_finite()) {
            return None;
        }
        let repeat =
            pair(layer(P::BackgroundRepeat)).map(|v| v.and_then(Value::word).unwrap_or("repeat"));
        let dims = pair(dims_value);
        for i in 0..2 {
            if repeat[i] == "round" && extent[i] > 0. {
                tile[i] = extent[i] / (extent[i] / tile[i]).round().max(1.);
                let j = 1 - i;
                if repeat[j] != "round"
                    && dims_value.and_then(Value::word).is_none()
                    && dims[j].is_none_or(|v| v.word() == Some("auto"))
                    && let Some(n) = natural
                {
                    tile[j] = tile[i] * n[j] / n[i];
                }
            }
        }
        let pos = pair(layer(P::BackgroundPosition));
        let mut offsets = [origin.x, origin.y];
        let mut period = tile;
        let mut edges = [
            (clip.x, clip.x + clip.width),
            (clip.y, clip.y + clip.height),
        ];
        for i in 0..2 {
            let count = (extent[i] / tile[i]).floor();
            if repeat[i] == "space" && count >= 2. {
                period[i] = (extent[i] - tile[i]) / (count - 1.);
            } else {
                offsets[i] += position(pos[i], extent[i] - tile[i]);
                if matches!(repeat[i], "no-repeat" | "space") {
                    edges[i].0 = edges[i].0.max(offsets[i]);
                    edges[i].1 = edges[i].1.min(offsets[i] + tile[i]);
                }
            }
        }
        let area = Rect::new(
            edges[0].0,
            edges[1].0,
            edges[0].1 - edges[0].0,
            edges[1].1 - edges[1].0,
        );
        let tile = Rect::new(offsets[0], offsets[1], tile[0], tile[1]);
        if area.is_empty() || tile.is_empty() {
            return None;
        }
        let source = match bitmap {
            Some(image) => BackgroundSource::Image(image.clone()),
            None => BackgroundSource::Gradient(geometry::gradient(
                source,
                Rect::new(0., 0., tile.width, tile.height),
                self.paint_color(p.id),
            )?),
        };
        Some(PaintCommand::Background {
            area,
            tile,
            period,
            source,
        })
    }
}
