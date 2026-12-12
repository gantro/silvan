use super::{MAX_GRID_TRACKS, Unit, Value};

fn integer(v: &Value) -> Option<i16> {
    let n = v.number()?;
    (n.fract() == 0. && n != 0. && n.abs() <= MAX_GRID_TRACKS as f32).then_some(n as i16)
}
pub(super) fn is_line(v: &Value) -> bool {
    v.word() == Some("auto")
        || integer(v).is_some()
        || matches!(v,Value::List(xs) if matches!(xs.as_slice(),[s,n] if s.word()==Some("span") && integer(n).is_some_and(|n|n>0)))
}
pub(super) fn line(xs: &[Value]) -> Option<Value> {
    match xs {
        [v] if is_line(v) => Some(v.clone()),
        [a, b] => {
            let (s, n) = if a.word() == Some("span") {
                (a, b)
            } else {
                (b, a)
            };
            let v = Value::List(vec![s.clone(), n.clone()]);
            is_line(&v).then_some(v)
        }
        _ => None,
    }
}
fn breadth(v: &Value, flexible: bool) -> bool {
    v.length(false)
        || matches!(v.word(), Some("auto" | "min-content" | "max-content"))
        || (flexible && matches!(v,Value::Length(n,Unit::Fr) if *n>=0.))
}
fn track(v: &Value) -> bool {
    breadth(v, true)
        || matches!(v,Value::Function(f,xs) if f=="minmax" && matches!(xs.as_slice(),[min,Value::Comma,max] if breadth(min,false) && breadth(max,true)))
}

pub(super) fn is_auto_repeat(v: &Value) -> bool {
    matches!(v, Value::Function(f, args) if f == "repeat"
        && matches!(args.first().and_then(Value::word), Some("auto-fit" | "auto-fill")))
}

pub(super) fn valid_tracks(xs: &[Value], columns: bool) -> bool {
    if columns
        && let [v @ Value::Function(_, args)] = xs
        && is_auto_repeat(v)
    {
        let [_, Value::Comma, Value::Function(f, sizes)] = args.as_slice() else {
            return false;
        };
        return f == "minmax"
            && matches!(sizes.as_slice(),
            [Value::Length(min, unit), Value::Comma, Value::Length(flex, Unit::Fr)]
            if !matches!(unit, Unit::Fr | Unit::Percent)
                && *min > 0. && min.is_finite() && *flex > 0. && flex.is_finite());
    }
    !xs.is_empty() && xs.len() <= MAX_GRID_TRACKS && xs.iter().all(track)
}

pub(super) fn tracks(xs: &[Value]) -> Option<Vec<Value>> {
    // Keep the automatic pattern intact until the panel's width is known.
    if matches!(xs, [only] if is_auto_repeat(only)) {
        return Some(xs.to_vec());
    }
    let mut out = vec![];
    for v in xs {
        if let Value::Function(f, args) = v
            && f == "repeat"
        {
            let [n, Value::Comma, pattern @ ..] = args.as_slice() else {
                return None;
            };
            let n = usize::try_from(integer(n)?).ok()?;
            if n == 0
                || pattern.is_empty()
                || n * pattern.len() + out.len() > MAX_GRID_TRACKS
                || !pattern.iter().all(track)
            {
                return None;
            }
            for _ in 0..n {
                out.extend_from_slice(pattern);
            }
        } else if track(v) && out.len() < MAX_GRID_TRACKS {
            out.push(v.clone())
        } else {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}
