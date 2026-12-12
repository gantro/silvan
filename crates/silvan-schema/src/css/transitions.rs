use super::{Property, Value};
use std::time::Duration;
pub(super) fn accepts(property: &Property, v: &Value) -> bool {
    match property {
        Property::TransitionProperty => matches!(
            v.word(),
            Some(
                "none"
                    | "all"
                    | "opacity"
                    | "color"
                    | "background-color"
                    | "border-color"
                    | "transform"
            )
        ),
        Property::TransitionDuration => matches!(v, Value::Time(_)),
        Property::TransitionDelay => matches!(v, Value::Time(_) | Value::NegativeTime(_)),
        Property::TransitionTimingFunction => {
            matches!(
                v.word(),
                Some(
                    "linear"
                        | "ease"
                        | "ease-in"
                        | "ease-out"
                        | "ease-in-out"
                        | "step-start"
                        | "step-end"
                )
            ) || matches!(v,Value::Function(f,_) if f=="cubic-bezier")
        }
        _ => false,
    }
}
pub(super) fn shorthand(values: &[Value]) -> Option<Vec<Value>> {
    use Property::*;
    let mut lists: [Vec<Value>; 4] = Default::default();
    for group in values.split(|v| *v == Value::Comma) {
        if group.is_empty() {
            return None;
        }
        let mut parts: [Option<Value>; 4] = Default::default();
        for v in group {
            let idx = if accepts(&TransitionProperty, v) {
                0
            } else if accepts(&TransitionTimingFunction, v) {
                2
            } else if parts[1].is_none() && accepts(&TransitionDuration, v) {
                1
            } else if parts[1].is_some() && accepts(&TransitionDelay, v) {
                3
            } else {
                return None;
            };
            if parts[idx].replace(v.clone()).is_some() {
                return None;
            }
        }
        let defaults = [
            Value::Word("all".into()),
            Value::Time(Duration::ZERO),
            Value::Word("ease".into()),
            Value::Time(Duration::ZERO),
        ];
        for ((list, part), default) in lists.iter_mut().zip(parts).zip(defaults) {
            list.push(part.unwrap_or(default));
        }
    }
    Some(lists.into_iter().map(Value::List).collect())
}
