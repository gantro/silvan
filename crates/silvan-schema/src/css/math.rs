//! Length/percentage math retains its percentage basis until used-value resolution.
use super::{CssError, MathOp, Unit, Value};
use cssparser::{Parser, Token};

pub(super) fn parse<'i>(name: &str, p: &mut Parser<'i, '_>) -> Result<Value, CssError<'i>> {
    fn atom<'i>(p: &mut Parser<'i, '_>) -> Result<Value, CssError<'i>> {
        let state = p.state();
        match p.next()?.clone() {
            Token::ParenthesisBlock => p.parse_nested_block(|p| parse("calc", p)),
            Token::Function(f)
                if matches!(
                    f.to_ascii_lowercase().as_str(),
                    "min" | "max" | "clamp" | "calc"
                ) =>
            {
                p.parse_nested_block(|p| parse(&f.to_ascii_lowercase(), p))
            }
            Token::Number { value, .. } if value.is_finite() => Ok(Value::Number(value)),
            Token::Percentage { unit_value, .. } if unit_value.is_finite() => {
                Ok(Value::Length(unit_value, Unit::Percent))
            }
            Token::Dimension { value, unit, .. } if value.is_finite() => Ok(Value::Length(
                value,
                match unit.to_ascii_lowercase().as_str() {
                    "px" => Unit::Px,
                    "em" => Unit::Em,
                    "rem" => Unit::Rem,
                    "vw" => Unit::Vw,
                    "vh" => Unit::Vh,
                    "lh" => Unit::Lh,
                    "ch" => Unit::Ch,
                    _ => return Err(p.new_custom_error("expected CSS length")),
                },
            )),
            _ => {
                p.reset(&state);
                Err(p.new_custom_error("expected length or percentage in CSS math"))
            }
        }
    }
    fn scalar<'i>(p: &Parser<'i, '_>, n: f32) -> Result<Value, CssError<'i>> {
        if n.is_finite() {
            Ok(Value::Number(n))
        } else {
            Err(p.new_custom_error("non-finite CSS math result"))
        }
    }
    // Multiplication and division bind more tightly than addition. A scalar
    // never acquires units until it multiplies a dimension.
    fn product<'i>(p: &mut Parser<'i, '_>) -> Result<Value, CssError<'i>> {
        let mut lhs = atom(p)?;
        loop {
            let mark = p.state();
            let divide = match p.next() {
                Ok(Token::Delim('*')) => false,
                Ok(Token::Delim('/')) => true,
                _ => {
                    p.reset(&mark);
                    break;
                }
            };
            let rhs = atom(p)?;
            let (dim, scale) = match (lhs, rhs) {
                (v, Value::Number(k)) => (v, if divide { 1. / k } else { k }),
                (Value::Number(k), v) if !divide => (v, k),
                _ => return Err(p.new_custom_error("expected a unitless multiplier or divisor")),
            };
            let factor = scalar(p, scale)?;
            lhs = match dim {
                Value::Number(n) => scalar(p, n * scale)?,
                v => Value::Math(MathOp::Scale, vec![v, factor]),
            };
        }
        Ok(lhs)
    }
    let args = p.parse_comma_separated(|p| {
        let mut lhs = product(p)?;
        while !p.is_exhausted() {
            p.expect_whitespace()?;
            let op = match p.next()? {
                Token::Delim('+') => MathOp::Add,
                Token::Delim('-') => MathOp::Subtract,
                _ => return Err(p.new_custom_error("expected + or -")),
            };
            p.expect_whitespace()?;
            let rhs = product(p)?;
            lhs = match (&lhs, &rhs) {
                (Value::Number(a), Value::Number(b)) => {
                    scalar(p, if op == MathOp::Add { a + b } else { a - b })?
                }
                (Value::Number(_), _) | (_, Value::Number(_)) => {
                    return Err(p.new_custom_error("incompatible CSS math types"));
                }
                (Value::Length(percent, Unit::Percent), Value::Length(px, Unit::Px)) => {
                    Value::Calc {
                        percent: *percent,
                        px: if op == MathOp::Add { *px } else { -px },
                    }
                }
                _ => Value::Math(op, vec![lhs, rhs]),
            };
        }
        Ok(lhs)
    })?;
    if args.iter().any(|v| matches!(v, Value::Number(_))) {
        let Some(numbers) = args.iter().map(Value::number).collect::<Option<Vec<_>>>() else {
            return Err(p.new_custom_error("incompatible CSS math types"));
        };
        return match (name, numbers.as_slice()) {
            ("calc", [v]) => scalar(p, *v),
            ("min", _) => scalar(p, numbers.into_iter().reduce(f32::min).unwrap()),
            ("max", _) => scalar(p, numbers.into_iter().reduce(f32::max).unwrap()),
            ("clamp", [a, b, c]) => scalar(p, a.max(b.min(*c))),
            _ => Err(p.new_custom_error("invalid CSS math arguments")),
        };
    }
    match name {
        "calc" if args.len() == 1 => {
            if matches!(args[0], Value::Length(n, _) if n < 0.) {
                Ok(Value::Math(MathOp::Add, args))
            } else {
                Ok(args.into_iter().next().unwrap())
            }
        }
        "min" => Ok(Value::Math(MathOp::Min, args)),
        "max" => Ok(Value::Math(MathOp::Max, args)),
        "clamp" if args.len() == 3 => Ok(Value::Math(MathOp::Clamp, args)),
        _ => Err(p.new_custom_error("invalid CSS math arguments")),
    }
}
