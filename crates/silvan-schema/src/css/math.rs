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
                    _ => return Err(p.new_custom_error("expected CSS length")),
                },
            )),
            _ => {
                p.reset(&state);
                Err(p.new_custom_error("expected length or percentage in CSS math"))
            }
        }
    }
    let args = p.parse_comma_separated(|p| {
        let mut lhs = atom(p)?;
        while !p.is_exhausted() {
            p.expect_whitespace()?;
            let op = match p.next()? {
                Token::Delim('+') => MathOp::Add,
                Token::Delim('-') => MathOp::Subtract,
                _ => return Err(p.new_custom_error("expected + or -")),
            };
            p.expect_whitespace()?;
            let rhs = atom(p)?;
            lhs = match (&lhs, &rhs) {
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
