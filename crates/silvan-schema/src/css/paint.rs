use super::{ColorStop, Unit, Value};

fn angle(v: &Value) -> Option<f32> {
    match v {
        Value::Angle(n) if n.is_finite() => Some(*n),
        Value::Number(0.) => Some(0.),
        _ => None,
    }
}
pub(super) fn function(name: &str, args: &[Value]) -> Option<Value> {
    let zero = Value::Number(0.);
    match (name, args) {
        ("linear-gradient", _) => gradient(args),
        ("rotate", [v]) => Some(Value::Rotate(angle(v)?)),
        ("scale", [v]) => Some(Value::Scale([v.number()?; 2])),
        ("scalex", [v]) => Some(Value::Scale([v.number()?, 1.])),
        ("scaley", [v]) => Some(Value::Scale([1., v.number()?])),
        ("scale", [x, Value::Comma, y]) => Some(Value::Scale([x.number()?, y.number()?])),
        _ => {
            let (x, y) = match (name, args) {
                ("translate" | "translatex", [x]) => (x, &zero),
                ("translatey", [y]) => (&zero, y),
                ("translate", [x, Value::Comma, y]) => (x, y),
                _ => return None,
            };
            (x.length(true) && y.length(true))
                .then(|| Value::Translate(Box::new([x.clone(), y.clone()])))
        }
    }
}
fn gradient(args: &[Value]) -> Option<Value> {
    let mut groups = args.split(|v| matches!(v, Value::Comma)).peekable();
    let direction = match *groups.peek()? {
        [v] => angle(v),
        [to, side] if to.word() == Some("to") => Some(
            match side.word()? {
                "top" => 0f32,
                "right" => 90.,
                "bottom" => 180.,
                "left" => 270.,
                _ => return None,
            }
            .to_radians(),
        ),
        _ => None,
    };
    if direction.is_some() {
        groups.next();
    }
    let mut stops = Vec::new();
    for g in groups {
        let (color, offset) = match g {
            [c] => (c.color()?, None),
            [c, Value::Length(v, Unit::Percent)] if (0.0..=1.0).contains(v) => {
                (c.color()?, Some(*v))
            }
            _ => return None,
        };
        stops.push((color, offset));
    }
    if stops.len() < 2 {
        return None;
    }
    stops[0].1.get_or_insert(0.);
    stops.last_mut()?.1.get_or_insert(1.);
    let mut prev = 0;
    for i in 1..stops.len() {
        if let Some(end) = stops[i].1 {
            let start = stops[prev].1?;
            let end = end.max(start);
            stops[i].1 = Some(end);
            for (k, stop) in stops[prev + 1..i].iter_mut().enumerate() {
                stop.1 = Some(start + (end - start) * (k + 1) as f32 / (i - prev) as f32);
            }
            prev = i;
        }
    }
    Some(Value::Gradient {
        radians: direction.unwrap_or(std::f32::consts::PI),
        stops: stops
            .into_iter()
            .map(|(color, offset)| ColorStop {
                offset: offset.unwrap(),
                color,
            })
            .collect(),
    })
}
