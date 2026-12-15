//! Opt-in, single-line editors. Text navigation and history stay in the normal editor.
use crate::{Signal, signal};
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(crate) struct Number {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
}

impl Number {
    fn parse(self, text: &str) -> Result<(f64, f64), String> {
        let value = text
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or("Enter a finite number.")?;
        if let Some(min) = self.min
            && value < min
        {
            return Err(format!("Enter a value of at least {min}."));
        }
        if let Some(max) = self.max
            && value > max
        {
            return Err(format!("Enter a value of at most {max}."));
        }
        let base = self.min.unwrap_or(0.);
        let ticks = (value - base) / self.step;
        // Allow representation error in decimal steps such as 0.1. Cap the
        // tolerance in units of a step so large values cannot admit half steps.
        let scale = ticks.abs().max(base.abs() / self.step);
        let tolerance = (scale * 8. * f64::EPSILON).min(1e-6);
        if !ticks.is_finite() || (ticks - ticks.round()).abs() > tolerance {
            return Err(format!("Use steps of {} from {base}.", self.step));
        }
        Ok((value, ticks.round()))
    }

    fn stepped(self, text: &str, up: bool) -> Result<Option<String>, String> {
        let (value, ticks) = self.parse(text)?;
        let base = self.min.unwrap_or(0.);
        let next = (ticks + if up { 1. } else { -1. }).mul_add(self.step, base);
        // Use the precision of the grid, avoiding drafts like 0.30000000000000004.
        let decimals = |n: f64| n.to_string().split_once('.').map_or(0, |(_, s)| s.len());
        let places = decimals(base).max(decimals(self.step));
        let candidate = format!("{next:.places$}");
        Ok(self
            .parse(&candidate)
            .ok()
            .filter(|(n, _)| if up { *n > value } else { *n < value })
            .map(|(n, _)| n.to_string()))
    }
}

fn calendar_date(s: &str) -> Result<(), String> {
    const INVALID: &str = "Enter a real date in YYYY-MM-DD format.";
    if s.len() != 10
        || !s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
    {
        return Err(INVALID.into());
    }
    // The exact ASCII form above also makes lexical comparison chronological.
    let year = s[..4].parse::<u16>().unwrap();
    let month = s[5..7].parse::<u8>().unwrap();
    let day = s[8..].parse::<u8>().unwrap();
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    if year == 0 || !(1..=days).contains(&day) {
        return Err(INVALID.into());
    }
    Ok(())
}

enum Rules {
    Number(Number),
    Date {
        min: Option<String>,
        max: Option<String>,
    },
}

impl Rules {
    fn check(&self, text: &str) -> Result<(), String> {
        match self {
            Self::Number(number) => number.parse(text).map(|_| ()),
            Self::Date { min, max } => {
                calendar_date(text)?;
                if let Some(min) = min
                    && text < min.as_str()
                {
                    return Err(format!("Enter a date on or after {min}."));
                }
                if let Some(max) = max
                    && text > max.as_str()
                {
                    return Err(format!("Enter a date on or before {max}."));
                }
                Ok(())
            }
        }
    }
}

struct Field {
    rules: Rules,
    draft: Signal<String>,
    value: Signal<String>,
    error: Signal<Option<String>>,
}

/// Shared state for one explicitly validated numeric or calendar input.
///
/// Attach with [`crate::View::with_validation`]. Clones share a draft, committed
/// value and error. Read them inside a binding to subscribe to changes. Use a
/// separate controller for each field, keeping it across remounts if desired.
#[derive(Clone)]
pub struct ValidatedInput(Rc<Field>);

use crate::ValidationError;
impl ValidatedInput {
    /// A finite number on a positive step grid starting at `min`, or zero
    /// without a minimum. Both bounds are inclusive. The initial value must fit.
    pub fn number(
        value: f64,
        min: Option<f64>,
        max: Option<f64>,
        step: f64,
    ) -> Result<Self, ValidationError> {
        if min.is_some_and(|n| !n.is_finite())
            || max.is_some_and(|n| !n.is_finite())
            || min.zip(max).is_some_and(|(a, b)| a > b)
        {
            return Err(ValidationError::Configuration(
                "Numeric bounds must be finite and ordered.".into(),
            ));
        }
        if !step.is_finite() || step <= 0. {
            return Err(ValidationError::Configuration(
                "The step must be finite and positive.".into(),
            ));
        }
        Self::new(Rules::Number(Number { min, max, step }), value.to_string())
    }

    /// A Gregorian date in `YYYY-MM-DD` form, years 0001 through 9999.
    /// The initial date and any inclusive bounds must be real dates.
    pub fn date(
        value: &str,
        min: Option<&str>,
        max: Option<&str>,
    ) -> Result<Self, ValidationError> {
        for bound in min.into_iter().chain(max) {
            calendar_date(bound).map_err(ValidationError::Configuration)?;
        }
        if min.zip(max).is_some_and(|(a, b)| a > b) {
            return Err(ValidationError::Configuration(
                "The minimum date must precede or equal the maximum.".into(),
            ));
        }
        Self::new(
            Rules::Date {
                min: min.map(str::to_owned),
                max: max.map(str::to_owned),
            },
            value.into(),
        )
    }

    fn new(rules: Rules, value: String) -> Result<Self, ValidationError> {
        rules.check(&value).map_err(ValidationError::Value)?;
        Ok(Self(Rc::new(Field {
            rules,
            draft: signal(value.clone()),
            value: signal(value),
            error: signal(None),
        })))
    }

    /// Last successful commit, including the original spelling of a typed number.
    pub fn value(&self) -> String {
        self.0.value.get()
    }

    /// Last committed numeric value, or `None` for a date.
    pub fn number_value(&self) -> Option<f64> {
        self.numeric()?;
        self.value().parse().ok()
    }

    /// Current text, excluding transient IME preedit.
    pub fn draft(&self) -> String {
        self.0.draft.get()
    }

    /// Most recent validation message. The next edit clears it.
    pub fn error(&self) -> Option<String> {
        self.0.error.get()
    }

    /// Replace the draft and committed value together, without emitting input
    /// events. A rejected value leaves both and any visible error unchanged.
    pub fn set_value(&self, value: &str) -> Result<(), ValidationError> {
        self.0.rules.check(value).map_err(ValidationError::Value)?;
        self.0.value.set(value.to_owned());
        self.edit(value.to_owned());
        Ok(())
    }

    /// Validate the draft for an application action such as Apply. Enter and
    /// focus loss do this automatically. A failed commit keeps the draft
    /// editable and leaves the previous value untouched.
    pub fn commit(&self) -> Result<String, ValidationError> {
        let draft = self.draft();
        if let Err(message) = self.0.rules.check(&draft) {
            self.0.error.set(Some(message.clone()));
            return Err(ValidationError::Value(message));
        }
        self.0.error.set(None);
        if draft != self.value() {
            self.0.value.set(draft.clone());
        }
        Ok(draft)
    }

    pub(crate) fn edit(&self, draft: String) {
        self.0.draft.set(draft);
        self.0.error.set(None);
    }

    pub(crate) fn numeric(&self) -> Option<Number> {
        match self.0.rules {
            Rules::Number(n) => Some(n),
            Rules::Date { .. } => None,
        }
    }

    pub(crate) fn set_constraints(&self, doc: &mut crate::Document, id: crate::NodeId) {
        match &self.0.rules {
            Rules::Number(n) => {
                doc.set_attr(id, "type", Some("number".into()));
                doc.set_attr(id, "min", n.min.map(|v| v.to_string()));
                doc.set_attr(id, "max", n.max.map(|v| v.to_string()));
                doc.set_attr(id, "step", Some(n.step.to_string()));
            }
            Rules::Date { min, max } => {
                doc.set_attr(id, "type", Some("date".into()));
                doc.set_attr(id, "min", min.clone());
                doc.set_attr(id, "max", max.clone());
            }
        }
    }

    pub(crate) fn step(&self, up: bool) -> Option<String> {
        match self.numeric()?.stepped(&self.draft(), up) {
            Ok(next) => next,
            Err(message) => {
                self.0.error.set(Some(message));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_configuration_and_decimal_step_origin() {
        for step in [-1., 0., f64::NAN, f64::INFINITY] {
            assert!(ValidatedInput::number(0., None, None, step).is_err());
        }
        assert!(ValidatedInput::number(1., Some(f64::NEG_INFINITY), None, 1.).is_err());
        assert!(ValidatedInput::number(1., None, Some(f64::NAN), 1.).is_err());
        assert!(ValidatedInput::number(1., Some(2.), Some(1.), 1.).is_err());
        assert!(ValidatedInput::number(1., None, None, 0.3).is_err());
        let field = ValidatedInput::number(10.15, Some(10.05), Some(10.35), 0.1).unwrap();
        assert_eq!(field.step(true).as_deref(), Some("10.25"));
        assert_eq!(field.step(false).as_deref(), Some("10.05"));
        field.set_value("10.35").unwrap();
        assert!(field.step(true).is_none());
        for invalid in ["10.3", "10.3501", "9.95", "NaN", "inf", "1e999"] {
            assert!(field.set_value(invalid).is_err());
            assert_eq!(field.number_value(), Some(10.35));
            assert_eq!(field.draft(), "10.35");
        }
    }

    #[test]
    fn strict_gregorian_dates_and_optional_inclusive_bounds() {
        for valid in ["0001-01-01", "2000-02-29", "2024-02-29", "9999-12-31"] {
            assert!(ValidatedInput::date(valid, None, None).is_ok());
        }
        for invalid in [
            "",
            "0000-01-01",
            "2024-2-01",
            "2024-01-1",
            "2024-01-00",
            "1900-02-29",
            "2100-02-29",
            "2023-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-01",
            "2026-02-+1",
            "é024-01-1",
        ] {
            assert!(
                ValidatedInput::date(invalid, None, None).is_err(),
                "{invalid}"
            );
        }
        let day = "2024-02-29";
        assert!(ValidatedInput::date(day, Some(day), Some(day)).is_ok());
        assert!(ValidatedInput::date(day, Some("2024-03-01"), None).is_err());
        assert!(ValidatedInput::date(day, None, Some("2024-02-28")).is_err());
        assert!(ValidatedInput::date(day, Some("2023-02-29"), None).is_err());
        assert!(ValidatedInput::date(day, Some("2024-03-01"), Some(day)).is_err());
    }
}
