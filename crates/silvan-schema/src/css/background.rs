use super::{Unit, Value};

fn word(s: &str) -> Value {
    Value::Word(s.to_owned())
}
pub(super) fn is_box(v: &Value) -> bool {
    matches!(v.word(), Some("border-box" | "padding-box" | "content-box"))
}
pub(super) fn size(parts: &[Value]) -> Option<Value> {
    if let [v] = parts
        && matches!(v.word(), Some("cover" | "contain"))
    {
        return Some(v.clone());
    }
    let (a, b) = match parts {
        [a] => (a.clone(), word("auto")),
        [a, b] => (a.clone(), b.clone()),
        _ => return None,
    };
    let valid = [&a, &b]
        .into_iter()
        .all(|v| v.word() == Some("auto") || v.length(false));
    valid.then(|| Value::List(vec![a, b]))
}
fn repeat_word(v: &Value) -> bool {
    matches!(v.word(), Some("repeat" | "no-repeat" | "space" | "round"))
}
pub(super) fn repeat(parts: &[Value]) -> Option<Value> {
    Some(Value::List(match parts {
        [v] if v.word() == Some("repeat-x") => vec![word("repeat"), word("no-repeat")],
        [v] if v.word() == Some("repeat-y") => vec![word("no-repeat"), word("repeat")],
        [v] if repeat_word(v) => vec![v.clone(), v.clone()],
        [a, b] if repeat_word(a) && repeat_word(b) => vec![a.clone(), b.clone()],
        _ => return None,
    }))
}

fn pos_token(v: &Value) -> bool {
    v.length(true)
        || matches!(
            v.word(),
            Some("top" | "bottom" | "left" | "right" | "center")
        )
}

// Each axis is a start-relative length, or an offset inward from its end edge.
pub(super) fn position(parts: &[Value]) -> Option<Value> {
    let center = Value::Length(0.5, Unit::Percent);
    let axis = |v: &Value, vertical| match v.word() {
        Some("center") => Some(center.clone()),
        Some("top") if vertical => Some(Value::Number(0.)),
        Some("bottom") if vertical => Some(Value::Length(1., Unit::Percent)),
        Some("left") if !vertical => Some(Value::Number(0.)),
        Some("right") if !vertical => Some(Value::Length(1., Unit::Percent)),
        _ if v.length(true) => Some(v.clone()),
        _ => None,
    };
    let xy = match parts {
        [v] if matches!(v.word(), Some("top" | "bottom")) => vec![center.clone(), axis(v, true)?],
        [v] => vec![axis(v, false)?, center.clone()],
        [x, y] => {
            if let (Some(x), Some(y)) = (axis(x, false), axis(y, true)) {
                vec![x, y]
            } else if x.word().is_some() && y.word().is_some() {
                vec![axis(y, false)?, axis(x, true)?]
            } else {
                return None;
            }
        }
        _ if (3..=4).contains(&parts.len()) => {
            let mut axes = [None, None];
            let mut centers = 0;
            let mut rest = parts;
            while let [edge, tail @ ..] = rest {
                rest = tail;
                if edge.word() == Some("center") {
                    centers += 1;
                    continue;
                }
                let index = match edge.word()? {
                    "left" | "right" => 0,
                    "top" | "bottom" => 1,
                    _ => return None,
                };
                let mut pos = axis(edge, index == 1)?;
                if let [offset, tail @ ..] = rest
                    && offset.length(true)
                {
                    pos = if matches!(edge.word(), Some("right" | "bottom")) {
                        Value::List(vec![offset.clone()])
                    } else {
                        offset.clone()
                    };
                    rest = tail;
                }
                if axes[index].replace(pos).is_some() {
                    return None;
                }
            }
            if axes.iter().filter(|v| v.is_none()).count() != centers {
                return None;
            }
            axes.into_iter()
                .map(|v| v.unwrap_or_else(|| center.clone()))
                .collect()
        }
        _ => return None,
    };
    Some(Value::List(xy))
}

pub(super) fn shorthand(mut parts: &[Value]) -> Option<Vec<Value>> {
    if parts.is_empty() {
        return None;
    }
    let (mut ink, mut image, mut dimensions, mut pos, mut repeats) = (None, None, None, None, None);
    let mut boxes = Vec::new();
    let mut scroll = false;
    while let [first, tail @ ..] = parts {
        if first.is_color() {
            if ink.replace(first.clone()).is_some() {
                return None;
            }
        } else if matches!(
            first,
            Value::Gradient { .. } | Value::GradientWithCurrentColor { .. } | Value::Image(_)
        ) || matches!(first,Value::Function(f,_) if f=="linear-gradient")
            || first.word() == Some("none")
        {
            if image.replace(first.clone()).is_some() {
                return None;
            }
        } else if first.word() == Some("scroll") && !scroll {
            scroll = true;
        } else if is_box(first) {
            if boxes.len() == 2 {
                return None;
            }
            boxes.push(first.clone());
        } else if repeat(std::slice::from_ref(first)).is_some() {
            let n = if repeat_word(first) && tail.first().is_some_and(repeat_word) {
                2
            } else {
                1
            };
            if repeats.replace(repeat(&parts[..n])?).is_some() {
                return None;
            }
            parts = &parts[n..];
            continue;
        } else if pos_token(first) {
            let n = parts.iter().take_while(|v| pos_token(v)).count();
            if pos.replace(position(&parts[..n])?).is_some() {
                return None;
            }
            parts = &parts[n..];
            if let [Value::Slash, after @ ..] = parts {
                let n = after
                    .iter()
                    .take(2)
                    .take_while(|v| {
                        v.length(false) || matches!(v.word(), Some("auto" | "cover" | "contain"))
                    })
                    .count();
                dimensions = Some(size(&after[..n])?);
                parts = &after[n..];
            }
            continue;
        } else {
            return None;
        }
        parts = tail;
    }
    Some(vec![
        ink.unwrap_or(Value::Color(crate::Color([0; 4]))),
        image.unwrap_or_else(|| word("none")),
        dimensions.unwrap_or_else(|| Value::List(vec![word("auto"); 2])),
        pos.unwrap_or_else(|| Value::List(vec![Value::Length(0., Unit::Percent); 2])),
        repeats.unwrap_or_else(|| Value::List(vec![word("repeat"); 2])),
        boxes
            .first()
            .cloned()
            .unwrap_or_else(|| word("padding-box")),
        boxes.last().cloned().unwrap_or_else(|| word("border-box")),
    ])
}
