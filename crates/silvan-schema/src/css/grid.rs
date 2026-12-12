use super::{Unit, Value};
fn integer(v: &Value) -> Option<i16> {
    let n = v.number()?;
    (n.fract() == 0. && n != 0. && n.abs() <= 1024.).then_some(n as i16)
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
pub(super) fn track(v: &Value) -> bool {
    breadth(v, true)
        || matches!(v,Value::Function(f,xs) if f=="minmax" && matches!(xs.as_slice(),[min,Value::Comma,max] if breadth(min,false) && breadth(max,true)))
}
pub(super) fn tracks(xs: &[Value]) -> Option<Vec<Value>> {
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
                || n * pattern.len() + out.len() > 1024
                || !pattern.iter().all(track)
            {
                return None;
            }
            for _ in 0..n {
                out.extend_from_slice(pattern);
            }
        } else if track(v) && out.len() < 1024 {
            out.push(v.clone())
        } else {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}
