use crate::cascade::ComputedStyle;
use silvan_schema::css::{Property as P, Unit, Value};
use taffy::{prelude::*, style::Overflow};

fn lp(v: &Value) -> LengthPercentage {
    match v {
        Value::Length(n, Unit::Percent) => percent(*n),
        Value::Length(n, Unit::Px) => length(*n),
        _ => length(0.),
    }
}
fn lpa(v: Option<&Value>, default: LengthPercentageAuto) -> LengthPercentageAuto {
    match v {
        None => default,
        Some(Value::Word(_)) => auto(),
        Some(v) => lp(v).into(),
    }
}
fn tracks(v: Option<&Value>) -> Vec<GridTemplateComponent<String>> {
    match v {
        Some(Value::List(xs)) => xs
            .iter()
            .map(|v| match v {
                Value::Length(n, Unit::Fr) => fr(*n),
                Value::Length(n, Unit::Percent) => percent(*n),
                Value::Length(n, Unit::Px) => length(*n),
                Value::Word(_) => auto(),
                _ => length(0.),
            })
            .collect(),
        _ => vec![],
    }
}
fn align(v: Option<&str>) -> AlignItems {
    match v {
        Some("start") => AlignItems::START,
        Some("end") => AlignItems::END,
        Some("flex-start") => AlignItems::FLEX_START,
        Some("flex-end") => AlignItems::FLEX_END,
        Some("center") => AlignItems::CENTER,
        Some("stretch") => AlignItems::STRETCH,
        Some("baseline") => AlignItems::BASELINE,
        _ => AlignItems::NORMAL,
    }
}
fn overflow(v: Option<&str>) -> Overflow {
    match v {
        Some("hidden") => Overflow::Hidden,
        Some("auto" | "scroll") => Overflow::Scroll,
        _ => Overflow::Visible,
    }
}
pub(crate) fn box_style(s: &ComputedStyle) -> Style {
    let len = |p| s.get(&p).map(lp).unwrap_or_else(zero);
    let optional = |p| lpa(s.get(&p), auto());
    let margin = |p| lpa(s.get(&p), zero());
    let border = if s.word(P::BorderStyle) == Some("solid") {
        s.get(&P::BorderWidth).map(lp).unwrap_or_else(|| length(3.))
    } else {
        zero()
    };
    let mut style = Style {
        display: match s.word(P::Display) {
            Some("flex") => Display::Flex,
            Some("grid") => Display::Grid,
            Some("none") => Display::None,
            _ => Display::Block,
        },
        box_sizing: if s.word(P::BoxSizing) == Some("border-box") {
            BoxSizing::BorderBox
        } else {
            BoxSizing::ContentBox
        },
        position: match s.word(P::Position) {
            Some("absolute") => Position::Absolute,
            Some("relative") => Position::Relative,
            _ => Position::Static,
        },
        size: Size {
            width: optional(P::Width).into(),
            height: optional(P::Height).into(),
        },
        min_size: Size {
            width: optional(P::MinWidth),
            height: optional(P::MinHeight),
        },
        max_size: Size {
            width: optional(P::MaxWidth),
            height: optional(P::MaxHeight),
        },
        inset: Rect {
            top: optional(P::Top),
            right: optional(P::Right),
            bottom: optional(P::Bottom),
            left: optional(P::Left),
        },
        padding: Rect {
            top: len(P::PaddingTop),
            right: len(P::PaddingRight),
            bottom: len(P::PaddingBottom),
            left: len(P::PaddingLeft),
        },
        border: Rect {
            top: border,
            right: border,
            bottom: border,
            left: border,
        },
        margin: Rect {
            top: margin(P::MarginTop),
            right: margin(P::MarginRight),
            bottom: margin(P::MarginBottom),
            left: margin(P::MarginLeft),
        },
        gap: Size {
            width: len(P::ColumnGap),
            height: len(P::RowGap),
        },
        flex_direction: match s.word(P::FlexDirection) {
            Some("column") => FlexDirection::Column,
            Some("column-reverse") => FlexDirection::ColumnReverse,
            Some("row-reverse") => FlexDirection::RowReverse,
            _ => FlexDirection::Row,
        },
        flex_wrap: match s.word(P::FlexWrap) {
            Some("wrap") => FlexWrap::Wrap,
            Some("wrap-reverse") => FlexWrap::WrapReverse,
            _ => FlexWrap::NoWrap,
        },
        flex_basis: optional(P::FlexBasis).into(),
        flex_grow: s.get(&P::FlexGrow).and_then(Value::number).unwrap_or(0.),
        flex_shrink: s.get(&P::FlexShrink).and_then(Value::number).unwrap_or(1.),
        align_items: align(s.word(P::AlignItems)),
        align_self: s
            .word(P::AlignSelf)
            .filter(|v| *v != "auto")
            .map(|v| align(Some(v))),
        justify_content: match s.word(P::JustifyContent) {
            Some("center") => JustifyContent::CENTER,
            Some("start") => JustifyContent::START,
            Some("end") => JustifyContent::END,
            Some("flex-start") => JustifyContent::FLEX_START,
            Some("flex-end") => JustifyContent::FLEX_END,
            Some("space-between") => JustifyContent::SPACE_BETWEEN,
            Some("space-around") => JustifyContent::SPACE_AROUND,
            Some("space-evenly") => JustifyContent::SPACE_EVENLY,
            _ => JustifyContent::NORMAL,
        },
        grid_template_columns: tracks(s.get(&P::GridTemplateColumns)),
        grid_template_rows: tracks(s.get(&P::GridTemplateRows)),
        ..Default::default()
    };
    style.overflow.x = overflow(s.word(P::OverflowX));
    style.overflow.y = overflow(s.word(P::OverflowY));
    // CSS computes visible to auto when the other axis establishes a scroll container.
    if style.overflow.x == Overflow::Visible && style.overflow.y != Overflow::Visible {
        style.overflow.x = Overflow::Scroll;
    }
    if style.overflow.y == Overflow::Visible && style.overflow.x != Overflow::Visible {
        style.overflow.y = Overflow::Scroll;
    }
    style
}
