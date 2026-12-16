//! Example length policy. Store millimetres and keep unit conversion at the editor boundary.
use silvan::ValueFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Mm,
    Cm,
    M,
    Inch,
    Foot,
}
impl Unit {
    pub const ALL: [Self; 5] = [Self::Mm, Self::Cm, Self::M, Self::Inch, Self::Foot];
    pub fn name(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::Inch => "in",
            Self::Foot => "ft",
        }
    }
    fn scale(self) -> f64 {
        match self {
            Self::Mm => 1.,
            Self::Cm => 10.,
            Self::M => 1000.,
            Self::Inch => 25.4,
            Self::Foot => 304.8,
        }
    }
    pub fn format(self, comma: bool, places: usize) -> ValueFormat {
        ValueFormat::new(
            move |text| parse(text, self, comma),
            move |mm, precision| {
                let s = format!("{:.*}", precision, mm / self.scale());
                if comma { s.replace('.', ",") } else { s }
            },
        )
        .precision(places)
        .with_step(move |mm, up| Ok(mm + if up { self.scale() } else { -self.scale() }))
        .validate(|mm| {
            if mm > 0. && mm <= 1e9 {
                Ok(())
            } else {
                Err("Length must be positive and at most 1,000,000,000 mm.".into())
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dimension {
    Scalar,
    Length,
    Angle,
}
use Dimension::*;
#[derive(Clone, Copy)]
struct Quantity(f64, Dimension);
impl Quantity {
    fn checked(self) -> Result<Self, String> {
        if self.0.is_finite() {
            Ok(self)
        } else {
            Err("Enter a finite value.".into())
        }
    }
}

struct Parser<'a> {
    rest: &'a str,
    decimal: char,
}
impl Parser<'_> {
    fn spaces(&mut self) {
        self.rest = self.rest.trim_start();
    }
    fn take(&mut self, c: char) -> bool {
        self.spaces();
        if let Some(t) = self.rest.strip_prefix(c) {
            self.rest = t;
            true
        } else {
            false
        }
    }
    fn digits(&mut self) -> &str {
        let start = self.rest;
        self.rest = start.trim_start_matches(|c: char| c.is_ascii_digit());
        &start[..start.len() - self.rest.len()]
    }
    fn number(&mut self) -> Result<f64, String> {
        self.spaces();
        let start = self.rest;
        let integer = !self.digits().is_empty();
        if self.rest.starts_with(self.decimal) {
            self.rest = &self.rest[1..];
            if self.digits().is_empty() && !integer {
                return Err("Expected a number.".into());
            }
        } else if !integer {
            return Err("Expected a number.".into());
        }
        if self.rest.starts_with(['e', 'E']) {
            self.rest = &self.rest[1..];
            if self.rest.starts_with(['+', '-']) {
                self.rest = &self.rest[1..];
            }
            if self.digits().is_empty() {
                return Err("Incomplete exponent.".into());
            }
        }
        let n = start[..start.len() - self.rest.len()]
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| "Invalid number.")?;
        Quantity(n, Scalar).checked().map(|v| v.0)
    }
    // A fraction directly before a unit binds as a literal, so 1/2 in is a
    // half inch. Ordinary division retains its usual precedence elsewhere.
    fn factor(&mut self, depth: u8) -> Result<Quantity, String> {
        self.spaces();
        let sign = if self.take('-') {
            -1.
        } else {
            self.take('+');
            1.
        };
        let mut v = if self.take('(') {
            if depth >= 32 {
                return Err("Too many parentheses.".into());
            }
            let q = self.sum(depth + 1)?;
            if !self.take(')') {
                return Err("Missing closing parenthesis.".into());
            }
            q
        } else {
            let whole = self.number()?;
            let after = self.rest;
            self.spaces();
            let mixed = self.rest.len() < after.len()
                && self.rest.starts_with(|c: char| c.is_ascii_digit());
            let numerator = if mixed { self.number()? } else { whole };
            let mut value = whole;
            if self.take('/')
                && self
                    .rest
                    .trim_start()
                    .starts_with(|c: char| c.is_ascii_digit())
            {
                let denominator = self.number()?;
                self.spaces();
                if denominator == 0. {
                    return Err("Division by zero.".into());
                }
                if self
                    .rest
                    .starts_with(|c: char| c.is_ascii_alphabetic() || c == '"' || c == '\'')
                {
                    value = if mixed {
                        whole + numerator / denominator
                    } else {
                        numerator / denominator
                    };
                } else {
                    self.rest = after;
                }
            } else {
                self.rest = after;
            }
            Quantity(value, Scalar)
        };
        self.spaces();
        let before = self.rest;
        let unit = if self.take('"') {
            "in"
        } else if self.take('\'') {
            "ft"
        } else {
            self.rest = self
                .rest
                .trim_start_matches(|c: char| c.is_ascii_alphabetic());
            &before[..before.len() - self.rest.len()]
        };
        if !unit.is_empty() {
            if v.1 != Scalar {
                return Err("Unexpected second unit.".into());
            }
            if unit == "deg" {
                v.1 = Angle;
            } else {
                let u = Unit::ALL
                    .into_iter()
                    .find(|u| u.name() == unit)
                    .ok_or("Unknown unit.")?;
                v = Quantity(v.0 * u.scale(), Length);
            }
        }
        Quantity(sign * v.0, v.1).checked()
    }
    fn product(&mut self, depth: u8) -> Result<Quantity, String> {
        let mut left = self.factor(depth)?;
        loop {
            let divide = if self.take('*') {
                false
            } else if self.take('/') {
                true
            } else {
                return Ok(left);
            };
            let right = self.factor(depth)?;
            if divide && right.0 == 0. {
                return Err("Division by zero.".into());
            }
            left = match (divide, left.1, right.1) {
                (true, _, Scalar) => Quantity(left.0 / right.0, left.1),
                (true, a, b) if a == b => Quantity(left.0 / right.0, Scalar),
                (false, Scalar, _) => Quantity(left.0 * right.0, right.1),
                (false, _, Scalar) => Quantity(left.0 * right.0, left.1),
                _ => return Err("Incompatible dimensions.".into()),
            }
            .checked()?;
        }
    }
    fn sum(&mut self, depth: u8) -> Result<Quantity, String> {
        let mut left = self.product(depth)?;
        loop {
            let sign = if self.take('+') {
                1.
            } else if self.take('-') {
                -1.
            } else {
                return Ok(left);
            };
            let right = self.product(depth)?;
            if left.1 != right.1 {
                return Err("Incompatible dimensions.".into());
            }
            left = Quantity(left.0 + sign * right.0, left.1).checked()?;
        }
    }
}
fn parse(text: &str, unit: Unit, comma: bool) -> Result<f64, String> {
    if text.len() > 4096 {
        return Err("Length expression is too long.".into());
    }
    let mut p = Parser {
        rest: text,
        decimal: if comma { ',' } else { '.' },
    };
    let q = p.sum(0)?;
    if !p.rest.trim().is_empty() {
        return Err("Unexpected text or decimal separator.".into());
    }
    match q.1 {
        Scalar => Ok(q.0 * unit.scale()),
        Length => Ok(q.0),
        Angle => Err("Expected a length, found an angle.".into()),
    }
}
