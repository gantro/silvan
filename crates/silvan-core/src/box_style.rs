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
fn track(v: &Value) -> TrackSizingFunction {
    match v {
        Value::Length(n, Unit::Fr) => fr(*n),
        Value::Word(w) if w == "min-content" => min_content(),
        Value::Word(w) if w == "max-content" => max_content(),
        Value::Word(_) => auto(),
        Value::Function(_, xs) => minmax(track(&xs[0]).min, track(&xs[2]).max),
        _ => minmax(lp(v).into(), lp(v).into()),
    }
}
fn implicit_tracks(v: Option<&Value>) -> Vec<TrackSizingFunction> {
    match v {
        Some(Value::List(xs)) => xs.iter().map(track).collect(),
        _ => vec![],
    }
}
fn tracks(v: Option<&Value>) -> Vec<GridTemplateComponent<String>> {
    match v {
        Some(Value::List(xs)) => xs
            .iter()
            .map(|v| match v {
                Value::Function(f, args) if f == "repeat" => {
                    // Fixed counts are already expanded by the schema.
                    taffy::style_helpers::repeat(args[0].word().unwrap(), vec![track(&args[2])])
                }
                _ => GridTemplateComponent::Single(track(v)),
            })
            .collect(),
        _ => vec![],
    }
}
fn grid_line(v: Option<&Value>) -> GridPlacement<String> {
    match v {
        Some(Value::Number(n)) => line(*n as i16),
        Some(Value::List(xs)) => span(xs[1].number().unwrap() as u16),
        _ => auto(),
    }
}
fn align(v: Option<&str>) -> AlignItems {
    match v {
        Some("start") => AlignItems::START,
        Some("end") => AlignItems::END,
        Some("flex-start") => AlignItems::FLEX_START,
        Some("flex-end") => AlignItems::FLEX_END,
        Some("self-start") => AlignItems::SELF_START,
        Some("self-end") => AlignItems::SELF_END,
        Some("center") => AlignItems::CENTER,
        Some("stretch") => AlignItems::STRETCH,
        Some("baseline") => AlignItems::BASELINE,
        _ => AlignItems::NORMAL,
    }
}
fn overflow(v: Option<&str>) -> Overflow {
    match v {
        Some("clip") => Overflow::Clip,
        Some("hidden" | "auto") => Overflow::Hidden,
        Some("scroll") => Overflow::Scroll,
        _ => Overflow::Visible,
    }
}
pub(crate) fn edge_width(value: Option<&Value>) -> f32 {
    match value {
        Some(v @ (Value::Math(..) | Value::Calc { .. })) => v.resolve_length(0.).max(0.),
        Some(Value::Length(n, Unit::Px)) => *n,
        Some(Value::Number(0.)) => 0.,
        Some(v) if v.word() == Some("thin") => 1.,
        Some(v) if v.word() == Some("thick") => 5.,
        _ => 3.,
    }
}

pub(crate) fn box_style(s: &ComputedStyle) -> Style {
    let len = |p| s.get(&p).map(lp).unwrap_or_else(zero);
    let optional = |p| lpa(s.get(&p), auto());
    let dimension = |p: P| match s.word(p.clone()) {
        Some("content") => Dimension::content(),
        Some("min-content") => Dimension::min_content(),
        Some("max-content") => Dimension::max_content(),
        Some("fit-content") => Dimension::fit_content(),
        _ => optional(p).into(),
    };
    let margin = |p| lpa(s.get(&p), zero());
    let border = |kind, width| {
        if matches!(s.word(kind), Some("solid" | "dashed" | "dotted")) {
            length(edge_width(s.get(&width)))
        } else {
            zero()
        }
    };
    let mut style = Style {
        display: match s.word(P::Display) {
            Some("flex" | "inline-flex") => Display::Flex,
            Some("inline-block") => Display::FlowRoot,
            Some("grid") => Display::Grid,
            Some("none") => Display::None,
            _ => Display::Block,
        },
        direction: if s.word(P::Direction) == Some("rtl") {
            taffy::style::Direction::Rtl
        } else {
            taffy::style::Direction::Ltr
        },
        aspect_ratio: match s.get(&P::AspectRatio) {
            Some(Value::List(xs)) => xs[0].number(),
            _ => None,
        },
        align_content: match s.word(P::AlignContent) {
            Some("center") => AlignContent::CENTER,
            Some("end") => AlignContent::END,
            Some("start") => AlignContent::START,
            Some("flex-start") => AlignContent::FLEX_START,
            Some("flex-end") => AlignContent::FLEX_END,
            Some("space-around") => AlignContent::SPACE_AROUND,
            Some("space-between") => AlignContent::SPACE_BETWEEN,
            Some("space-evenly") => AlignContent::SPACE_EVENLY,
            Some("stretch") => AlignContent::STRETCH,
            Some("baseline") => AlignContent::START,
            _ => AlignContent::NORMAL,
        },
        box_sizing: if s.word(P::BoxSizing) == Some("border-box") {
            BoxSizing::BorderBox
        } else {
            BoxSizing::ContentBox
        },
        position: match s.word(P::Position) {
            Some("absolute" | "fixed") => Position::Absolute,
            Some("relative" | "sticky") => Position::Relative,
            _ => Position::Static,
        },
        size: Size {
            width: dimension(P::Width),
            height: dimension(P::Height),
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
            top: border(P::BorderTopStyle, P::BorderTopWidth),
            right: border(P::BorderRightStyle, P::BorderRightWidth),
            bottom: border(P::BorderBottomStyle, P::BorderBottomWidth),
            left: border(P::BorderLeftStyle, P::BorderLeftWidth),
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
        flex_basis: dimension(P::FlexBasis),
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
            Some("stretch") if s.word(P::Display) == Some("grid") => JustifyContent::STRETCH,
            Some("stretch") => JustifyContent::FLEX_START,
            _ => JustifyContent::NORMAL,
        },
        grid_row: Line {
            start: grid_line(s.get(&P::GridRowStart)),
            end: grid_line(s.get(&P::GridRowEnd)),
        },
        grid_column: Line {
            start: grid_line(s.get(&P::GridColumnStart)),
            end: grid_line(s.get(&P::GridColumnEnd)),
        },
        justify_items: align(s.word(P::JustifyItems)),
        justify_self: s
            .word(P::JustifySelf)
            .filter(|s| *s != "auto")
            .map(|s| align(Some(s))),
        grid_auto_flow: if s.word(P::GridAutoFlow) == Some("column") {
            GridAutoFlow::Column
        } else {
            GridAutoFlow::Row
        },
        grid_auto_columns: implicit_tracks(s.get(&P::GridAutoColumns)),
        grid_auto_rows: implicit_tracks(s.get(&P::GridAutoRows)),
        grid_template_columns: tracks(s.get(&P::GridTemplateColumns)),
        grid_template_rows: tracks(s.get(&P::GridTemplateRows)),
        ..Default::default()
    };
    if s.word(P::Position) == Some("sticky") {
        style.inset = Rect {
            left: auto(),
            right: auto(),
            top: auto(),
            bottom: auto(),
        };
    }
    style.overflow.x = overflow(s.word(P::OverflowX));
    style.overflow.y = overflow(s.word(P::OverflowY));
    style
}
