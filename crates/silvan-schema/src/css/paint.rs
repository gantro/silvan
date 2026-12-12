use super::{CssColorStop, Unit, Value};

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
        ("rgb" | "rgba" | "hsl" | "hsla", _) => functional_color(name, args),
        ("linear-gradient", _) => gradient(args).or_else(|| extended_gradient(args)),
        ("cubic-bezier", [x1, Value::Comma, y1, Value::Comma, x2, Value::Comma, y2])
            if (0.0..=1.0).contains(&x1.number()?)
                && (0.0..=1.0).contains(&x2.number()?)
                && y1.number().is_some()
                && y2.number().is_some() =>
        {
            Some(Value::Function(
                name.into(),
                vec![x1.clone(), y1.clone(), x2.clone(), y2.clone()],
            ))
        }
        ("minmax" | "repeat", _) => Some(Value::Function(name.into(), args.to_vec())),
        (
            "matrix",
            [
                a,
                Value::Comma,
                b,
                Value::Comma,
                c,
                Value::Comma,
                d,
                Value::Comma,
                e,
                Value::Comma,
                f,
            ],
        ) => Some(Value::Matrix([
            a.number()?,
            b.number()?,
            c.number()?,
            d.number()?,
            e.number()?,
            f.number()?,
        ])),
        ("skew" | "skewx", [a]) => Some(Value::Skew([angle(a)?, 0.])),
        ("skewy", [a]) => Some(Value::Skew([0., angle(a)?])),
        ("skew", [x, Value::Comma, y]) => Some(Value::Skew([angle(x)?, angle(y)?])),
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
fn extended_gradient(args: &[Value]) -> Option<Value> {
    let mut groups = args.split(|v| *v == Value::Comma).peekable();
    let dir = *groups.peek()?;
    if dir.first().and_then(Value::word) == Some("to") {
        let mut x = false;
        let mut y = false;
        for v in &dir[1..] {
            match v.word()? {
                "left" | "right" if !x => x = true,
                "top" | "bottom" if !y => y = true,
                _ => return None,
            }
        }
        if !x && !y {
            return None;
        }
        groups.next();
    } else if matches!(dir,[v] if angle(v).is_some()) {
        groups.next();
    }
    let mut n = 0;
    for stop in groups {
        match stop {
            [c] if c.is_color() => {}
            [c, p] if c.is_color() && p.length(true) => {}
            _ => return None,
        };
        n += 1;
    }
    (n >= 2).then(|| Value::Function("linear-gradient".into(), args.to_vec()))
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
            [c] if c.is_color() => (c.color(), None),
            [c, Value::Length(v, Unit::Percent)] if c.is_color() && (0.0..=1.0).contains(v) => {
                (c.color(), Some(*v))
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
    let radians = direction.unwrap_or(std::f32::consts::PI);
    if stops.iter().all(|(c, _)| c.is_some()) {
        return Some(Value::Gradient {
            radians,
            stops: stops
                .into_iter()
                .map(|(c, t)| super::ColorStop {
                    color: c.unwrap(),
                    offset: t.unwrap(),
                })
                .collect(),
        });
    }
    Some(Value::GradientWithCurrentColor {
        radians,
        stops: stops
            .into_iter()
            .map(|(color, offset)| CssColorStop {
                offset: offset.unwrap(),
                color,
            })
            .collect(),
    })
}

fn functional_color(name: &str, args: &[Value]) -> Option<Value> {
    let legacy = args.contains(&Value::Comma);
    let (channels, alpha) = match args {
        [a, Value::Comma, b, Value::Comma, c] => ([a, b, c], None),
        [a, Value::Comma, b, Value::Comma, c, Value::Comma, alpha] => ([a, b, c], Some(alpha)),
        [a, b, c] => ([a, b, c], None),
        [a, b, c, Value::Slash, alpha] => ([a, b, c], Some(alpha)),
        _ => return None,
    };
    let fraction = |v: &Value, scale| match v {
        Value::Number(n) => Some(n / scale),
        Value::Length(n, Unit::Percent) => Some(*n),
        _ => None,
    };
    let alpha = match alpha {
        Some(v) => fraction(v, 1.)?,
        None => 1.,
    };
    let [a, b, c] = channels;
    let rgb = if name.starts_with("rgb") {
        if legacy
            && channels
                .iter()
                .any(|v| v.number().is_some() != a.number().is_some())
        {
            return None;
        }
        [fraction(a, 255.)?, fraction(b, 255.)?, fraction(c, 255.)?]
    } else {
        let hue = match a {
            Value::Number(n) => *n,
            Value::Angle(r) => r.to_degrees(),
            _ => return None,
        };
        if legacy
            && [b, c]
                .iter()
                .any(|v| !matches!(v, Value::Length(_, Unit::Percent)))
        {
            return None;
        }
        let s = fraction(b, 100.)?.max(0.);
        let l = fraction(c, 100.)?.clamp(0., 1.);
        let amplitude = s * l.min(1. - l);
        [0., 8., 4.].map(|n| {
            let k = (n + hue / 30.).rem_euclid(12.);
            l - amplitude * (k - 3.).min(9. - k).clamp(-1., 1.)
        })
    };
    Some(Value::Color(crate::Color(
        [rgb[0], rgb[1], rgb[2], alpha].map(|n| (n.clamp(0., 1.) * 255.).round() as u8),
    )))
}
