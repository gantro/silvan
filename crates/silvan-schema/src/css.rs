//! Portable stylesheet instructions shared by host compilation and the retained runtime.
use crate::Color;
pub use crate::canvas::ColorStop;
use cssparser::{Delimiter, ParseError, Parser, ParserInput, Token};
mod background;
mod grid;
mod math;
mod paint;
mod transitions;
mod variables;

/// Bound on explicit track lists, implicit sizing patterns and numeric grid lines.
pub const MAX_GRID_TRACKS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CssColorStop {
    pub offset: f32,
    /// None resolves to the element's used text color at paint time.
    pub color: Option<Color>,
}

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    pub media: Vec<Media>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    PrefersColorScheme(ColorScheme),
    PrefersReducedMotion(bool),
    MinWidth(f32),
    MaxWidth(f32),
    MinHeight(f32),
    MaxHeight(f32),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub pseudo: Option<PseudoElement>,
    pub specificity: u32,
    pub parts: Vec<Test>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PseudoElement {
    Placeholder,
    Selection,
}
/// Instructions start at the subject. Combinators move the matcher toward the root.
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Tag(String),
    Class(String),
    Id(String),
    Has(String),
    Equals(String, String),
    State(State),
    Child,
    Descendant,
    Adjacent,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum State {
    Hover,
    Active,
    Focus,
    FocusVisible,
    FocusWithin,
    Root,
    Disabled,
    Checked,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub property: Property,
    pub value: Vec<Value>,
    pub important: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Image(String),
    Gradient {
        radians: f32,
        stops: Vec<ColorStop>,
    },
    GradientWithCurrentColor {
        radians: f32,
        stops: Vec<CssColorStop>,
    },
    Layers(Vec<Value>),
    Function(String, Vec<Value>),
    Math(MathOp, Vec<Value>),
    Calc {
        percent: f32,
        px: f32,
    },
    Translate(Box<[Value; 2]>),
    Scale([f32; 2]),
    Rotate(f32),
    Skew([f32; 2]),
    Matrix([f32; 6]),
    Angle(f32),
    Quoted(String),
    Comma,
    Slash,
    Tokens(String),
    Word(String),
    Number(f32),
    Time(std::time::Duration),
    NegativeTime(std::time::Duration),
    Length(f32, Unit),
    Color(Color),
    Var(String, Option<Vec<Value>>),
    List(Vec<Value>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathOp {
    Add,
    Subtract,
    Scale,
    Min,
    Max,
    Clamp,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Px,
    Percent,
    Em,
    Ch,
    Lh,
    Rem,
    Vw,
    Vh,
    Fr,
}
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Property {
    ScrollbarGutter,
    OverscrollBehavior,
    OverscrollBehaviorX,
    OverscrollBehaviorY,
    PlaceItems,
    PlaceSelf,
    PlaceContent,
    GridArea,
    BorderInline,
    BorderInlineWidth,
    BorderInlineStyle,
    BorderInlineColor,
    BorderInlineStart,
    BorderInlineStartWidth,
    BorderInlineStartStyle,
    BorderInlineStartColor,
    BorderInlineEnd,
    BorderInlineEndWidth,
    BorderInlineEndStyle,
    BorderInlineEndColor,
    BorderBlock,
    BorderBlockWidth,
    BorderBlockStyle,
    BorderBlockColor,
    BorderBlockStart,
    BorderBlockStartWidth,
    BorderBlockStartStyle,
    BorderBlockStartColor,
    BorderBlockEnd,
    BorderBlockEndWidth,
    BorderBlockEndStyle,
    BorderBlockEndColor,
    BorderStartStartRadius,
    BorderStartEndRadius,
    BorderEndStartRadius,
    BorderEndEndRadius,
    GridAutoRows,
    GridAutoColumns,
    GridAutoFlow,
    AccentColor,
    ColorScheme,
    FontVariantNumeric,
    TabSize,
    Display,
    Position,
    Width,
    Height,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    Margin,
    MarginTop,
    MarginRight,
    MarginBottom,
    MarginLeft,
    Padding,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    PaddingLeft,
    ScrollPadding,
    ScrollPaddingTop,
    ScrollPaddingRight,
    ScrollPaddingBottom,
    ScrollPaddingLeft,
    ScrollPaddingInline,
    ScrollPaddingInlineStart,
    ScrollPaddingInlineEnd,
    ScrollPaddingBlock,
    ScrollPaddingBlockStart,
    ScrollPaddingBlockEnd,
    ScrollMargin,
    ScrollMarginTop,
    ScrollMarginRight,
    ScrollMarginBottom,
    ScrollMarginLeft,
    ScrollMarginInline,
    ScrollMarginInlineStart,
    ScrollMarginInlineEnd,
    ScrollMarginBlock,
    ScrollMarginBlockStart,
    ScrollMarginBlockEnd,
    Inset,
    Top,
    Right,
    Bottom,
    Left,
    BoxSizing,
    Gap,
    RowGap,
    ColumnGap,
    Flex,
    FlexDirection,
    FlexWrap,
    FlexGrow,
    FlexShrink,
    FlexBasis,
    JustifyContent,
    AlignItems,
    AlignSelf,
    GridTemplateColumns,
    GridTemplateRows,
    Overflow,
    OverflowX,
    OverflowY,
    Color,
    Background,
    BackgroundColor,
    BackgroundImage,
    BackgroundSize,
    BackgroundPosition,
    BackgroundRepeat,
    BackgroundOrigin,
    BackgroundClip,
    Transform,
    BorderRadius,
    BoxShadow,
    Opacity,
    Transition,
    FontSize,
    FontWeight,
    FontFamily,
    FontStyle,
    TextOverflow,
    LineHeight,
    TextAlign,
    WhiteSpace,
    Border,
    BorderWidth,
    BorderColor,
    BorderStyle,
    ZIndex,
    Outline,
    OutlineWidth,
    OutlineStyle,
    OutlineColor,
    OutlineOffset,
    BorderTop,
    BorderRight,
    BorderBottom,
    BorderLeft,
    BorderTopWidth,
    BorderRightWidth,
    BorderBottomWidth,
    BorderLeftWidth,
    BorderTopStyle,
    BorderRightStyle,
    BorderBottomStyle,
    BorderLeftStyle,
    BorderTopColor,
    BorderRightColor,
    BorderBottomColor,
    BorderLeftColor,
    BorderTopLeftRadius,
    BorderTopRightRadius,
    BorderBottomRightRadius,
    BorderBottomLeftRadius,
    Visibility,
    PointerEvents,
    Cursor,
    Font,
    OverflowWrap,
    LetterSpacing,
    WordSpacing,
    TextDecoration,
    TextDecorationLine,
    TextDecorationColor,
    TextDecorationStyle,
    TextDecorationThickness,
    AspectRatio,
    FlexFlow,
    Order,
    AlignContent,
    Direction,
    MarginInline,
    MarginInlineStart,
    MarginInlineEnd,
    MarginBlock,
    MarginBlockStart,
    MarginBlockEnd,
    PaddingInline,
    PaddingInlineStart,
    PaddingInlineEnd,
    PaddingBlock,
    PaddingBlockStart,
    PaddingBlockEnd,
    InsetInline,
    InsetInlineStart,
    InsetInlineEnd,
    InsetBlock,
    InsetBlockStart,
    InsetBlockEnd,
    InlineSize,
    BlockSize,
    MinInlineSize,
    MinBlockSize,
    MaxInlineSize,
    MaxBlockSize,
    ObjectFit,
    ObjectPosition,
    TransformOrigin,
    GridRow,
    GridColumn,
    GridRowStart,
    GridRowEnd,
    GridColumnStart,
    GridColumnEnd,
    JustifyItems,
    JustifySelf,
    TextShadow,
    TransitionProperty,
    TransitionDuration,
    TransitionDelay,
    TransitionTimingFunction,
    CaretColor,
    UserSelect,
    Custom(String),
}
impl Property {
    pub fn named(name: &str) -> Option<Self> {
        if name.starts_with("--") && name.len() > 2 {
            return Some(Self::Custom(name.into()));
        }
        Some(match name.to_ascii_lowercase().as_str() {
            "scrollbar-gutter" => Self::ScrollbarGutter,
            "overscroll-behavior" => Self::OverscrollBehavior,
            "overscroll-behavior-x" => Self::OverscrollBehaviorX,
            "overscroll-behavior-y" => Self::OverscrollBehaviorY,
            "place-items" => Self::PlaceItems,
            "place-self" => Self::PlaceSelf,
            "place-content" => Self::PlaceContent,
            "grid-area" => Self::GridArea,
            "border-inline" => Self::BorderInline,
            "border-inline-width" => Self::BorderInlineWidth,
            "border-inline-style" => Self::BorderInlineStyle,
            "border-inline-color" => Self::BorderInlineColor,
            "border-inline-start" => Self::BorderInlineStart,
            "border-inline-start-width" => Self::BorderInlineStartWidth,
            "border-inline-start-style" => Self::BorderInlineStartStyle,
            "border-inline-start-color" => Self::BorderInlineStartColor,
            "border-inline-end" => Self::BorderInlineEnd,
            "border-inline-end-width" => Self::BorderInlineEndWidth,
            "border-inline-end-style" => Self::BorderInlineEndStyle,
            "border-inline-end-color" => Self::BorderInlineEndColor,
            "border-block" => Self::BorderBlock,
            "border-block-width" => Self::BorderBlockWidth,
            "border-block-style" => Self::BorderBlockStyle,
            "border-block-color" => Self::BorderBlockColor,
            "border-block-start" => Self::BorderBlockStart,
            "border-block-start-width" => Self::BorderBlockStartWidth,
            "border-block-start-style" => Self::BorderBlockStartStyle,
            "border-block-start-color" => Self::BorderBlockStartColor,
            "border-block-end" => Self::BorderBlockEnd,
            "border-block-end-width" => Self::BorderBlockEndWidth,
            "border-block-end-style" => Self::BorderBlockEndStyle,
            "border-block-end-color" => Self::BorderBlockEndColor,
            "border-start-start-radius" => Self::BorderStartStartRadius,
            "border-start-end-radius" => Self::BorderStartEndRadius,
            "border-end-start-radius" => Self::BorderEndStartRadius,
            "border-end-end-radius" => Self::BorderEndEndRadius,
            "grid-auto-rows" => Self::GridAutoRows,
            "grid-auto-columns" => Self::GridAutoColumns,
            "grid-auto-flow" => Self::GridAutoFlow,
            "accent-color" => Self::AccentColor,
            "color-scheme" => Self::ColorScheme,
            "font-variant-numeric" => Self::FontVariantNumeric,
            "tab-size" => Self::TabSize,
            "display" => Self::Display,
            "position" => Self::Position,
            "width" => Self::Width,
            "height" => Self::Height,
            "min-width" => Self::MinWidth,
            "min-height" => Self::MinHeight,
            "max-width" => Self::MaxWidth,
            "max-height" => Self::MaxHeight,
            "margin" => Self::Margin,
            "margin-top" => Self::MarginTop,
            "margin-right" => Self::MarginRight,
            "margin-bottom" => Self::MarginBottom,
            "margin-left" => Self::MarginLeft,
            "padding" => Self::Padding,
            "padding-top" => Self::PaddingTop,
            "padding-right" => Self::PaddingRight,
            "padding-bottom" => Self::PaddingBottom,
            "padding-left" => Self::PaddingLeft,
            "scroll-padding" => Self::ScrollPadding,
            "scroll-padding-top" => Self::ScrollPaddingTop,
            "scroll-padding-right" => Self::ScrollPaddingRight,
            "scroll-padding-bottom" => Self::ScrollPaddingBottom,
            "scroll-padding-left" => Self::ScrollPaddingLeft,
            "scroll-padding-inline" => Self::ScrollPaddingInline,
            "scroll-padding-inline-start" => Self::ScrollPaddingInlineStart,
            "scroll-padding-inline-end" => Self::ScrollPaddingInlineEnd,
            "scroll-padding-block" => Self::ScrollPaddingBlock,
            "scroll-padding-block-start" => Self::ScrollPaddingBlockStart,
            "scroll-padding-block-end" => Self::ScrollPaddingBlockEnd,
            "scroll-margin" => Self::ScrollMargin,
            "scroll-margin-top" => Self::ScrollMarginTop,
            "scroll-margin-right" => Self::ScrollMarginRight,
            "scroll-margin-bottom" => Self::ScrollMarginBottom,
            "scroll-margin-left" => Self::ScrollMarginLeft,
            "scroll-margin-inline" => Self::ScrollMarginInline,
            "scroll-margin-inline-start" => Self::ScrollMarginInlineStart,
            "scroll-margin-inline-end" => Self::ScrollMarginInlineEnd,
            "scroll-margin-block" => Self::ScrollMarginBlock,
            "scroll-margin-block-start" => Self::ScrollMarginBlockStart,
            "scroll-margin-block-end" => Self::ScrollMarginBlockEnd,
            "inset" => Self::Inset,
            "top" => Self::Top,
            "right" => Self::Right,
            "bottom" => Self::Bottom,
            "left" => Self::Left,
            "box-sizing" => Self::BoxSizing,
            "gap" => Self::Gap,
            "row-gap" => Self::RowGap,
            "column-gap" => Self::ColumnGap,
            "flex" => Self::Flex,
            "flex-direction" => Self::FlexDirection,
            "flex-wrap" => Self::FlexWrap,
            "flex-grow" => Self::FlexGrow,
            "flex-shrink" => Self::FlexShrink,
            "flex-basis" => Self::FlexBasis,
            "justify-content" => Self::JustifyContent,
            "align-items" => Self::AlignItems,
            "align-self" => Self::AlignSelf,
            "grid-template-columns" => Self::GridTemplateColumns,
            "grid-template-rows" => Self::GridTemplateRows,
            "overflow" => Self::Overflow,
            "overflow-x" => Self::OverflowX,
            "overflow-y" => Self::OverflowY,
            "color" => Self::Color,
            "opacity" => Self::Opacity,
            "transition" => Self::Transition,
            "background-size" => Self::BackgroundSize,
            "background-position" => Self::BackgroundPosition,
            "background-repeat" => Self::BackgroundRepeat,
            "background-origin" => Self::BackgroundOrigin,
            "background-clip" => Self::BackgroundClip,
            "background-image" => Self::BackgroundImage,
            "border-radius" => Self::BorderRadius,
            "box-shadow" => Self::BoxShadow,
            "transform" => Self::Transform,
            "background" => Self::Background,
            "background-color" => Self::BackgroundColor,
            "font-size" => Self::FontSize,
            "font-family" => Self::FontFamily,
            "font-style" => Self::FontStyle,
            "text-overflow" => Self::TextOverflow,
            "font-weight" => Self::FontWeight,
            "line-height" => Self::LineHeight,
            "text-align" => Self::TextAlign,
            "white-space" => Self::WhiteSpace,
            "border" => Self::Border,
            "border-width" => Self::BorderWidth,
            "border-color" => Self::BorderColor,
            "border-style" => Self::BorderStyle,
            "outline" => Self::Outline,
            "outline-width" => Self::OutlineWidth,
            "outline-style" => Self::OutlineStyle,
            "outline-color" => Self::OutlineColor,
            "outline-offset" => Self::OutlineOffset,
            "border-top" => Self::BorderTop,
            "border-right" => Self::BorderRight,
            "border-bottom" => Self::BorderBottom,
            "border-left" => Self::BorderLeft,
            "border-top-width" => Self::BorderTopWidth,
            "border-right-width" => Self::BorderRightWidth,
            "border-bottom-width" => Self::BorderBottomWidth,
            "border-left-width" => Self::BorderLeftWidth,
            "border-top-style" => Self::BorderTopStyle,
            "border-right-style" => Self::BorderRightStyle,
            "border-bottom-style" => Self::BorderBottomStyle,
            "border-left-style" => Self::BorderLeftStyle,
            "border-top-color" => Self::BorderTopColor,
            "border-right-color" => Self::BorderRightColor,
            "border-bottom-color" => Self::BorderBottomColor,
            "border-left-color" => Self::BorderLeftColor,
            "border-top-left-radius" => Self::BorderTopLeftRadius,
            "border-top-right-radius" => Self::BorderTopRightRadius,
            "border-bottom-right-radius" => Self::BorderBottomRightRadius,
            "border-bottom-left-radius" => Self::BorderBottomLeftRadius,
            "visibility" => Self::Visibility,
            "pointer-events" => Self::PointerEvents,
            "cursor" => Self::Cursor,
            "font" => Self::Font,
            "overflow-wrap" => Self::OverflowWrap,
            "letter-spacing" => Self::LetterSpacing,
            "word-spacing" => Self::WordSpacing,
            "text-decoration" => Self::TextDecoration,
            "text-decoration-line" => Self::TextDecorationLine,
            "text-decoration-color" => Self::TextDecorationColor,
            "text-decoration-style" => Self::TextDecorationStyle,
            "text-decoration-thickness" => Self::TextDecorationThickness,
            "aspect-ratio" => Self::AspectRatio,
            "flex-flow" => Self::FlexFlow,
            "order" => Self::Order,
            "align-content" => Self::AlignContent,
            "direction" => Self::Direction,
            "margin-inline" => Self::MarginInline,
            "margin-inline-start" => Self::MarginInlineStart,
            "margin-inline-end" => Self::MarginInlineEnd,
            "margin-block" => Self::MarginBlock,
            "margin-block-start" => Self::MarginBlockStart,
            "margin-block-end" => Self::MarginBlockEnd,
            "padding-inline" => Self::PaddingInline,
            "padding-inline-start" => Self::PaddingInlineStart,
            "padding-inline-end" => Self::PaddingInlineEnd,
            "padding-block" => Self::PaddingBlock,
            "padding-block-start" => Self::PaddingBlockStart,
            "padding-block-end" => Self::PaddingBlockEnd,
            "inset-inline" => Self::InsetInline,
            "inset-inline-start" => Self::InsetInlineStart,
            "inset-inline-end" => Self::InsetInlineEnd,
            "inset-block" => Self::InsetBlock,
            "inset-block-start" => Self::InsetBlockStart,
            "inset-block-end" => Self::InsetBlockEnd,
            "inline-size" => Self::InlineSize,
            "block-size" => Self::BlockSize,
            "min-inline-size" => Self::MinInlineSize,
            "min-block-size" => Self::MinBlockSize,
            "max-inline-size" => Self::MaxInlineSize,
            "max-block-size" => Self::MaxBlockSize,
            "object-fit" => Self::ObjectFit,
            "object-position" => Self::ObjectPosition,
            "transform-origin" => Self::TransformOrigin,
            "grid-row" => Self::GridRow,
            "grid-column" => Self::GridColumn,
            "grid-row-start" => Self::GridRowStart,
            "grid-row-end" => Self::GridRowEnd,
            "grid-column-start" => Self::GridColumnStart,
            "grid-column-end" => Self::GridColumnEnd,
            "justify-items" => Self::JustifyItems,
            "justify-self" => Self::JustifySelf,
            "text-shadow" => Self::TextShadow,
            "transition-property" => Self::TransitionProperty,
            "transition-duration" => Self::TransitionDuration,
            "transition-delay" => Self::TransitionDelay,
            "transition-timing-function" => Self::TransitionTimingFunction,
            "caret-color" => Self::CaretColor,
            "user-select" => Self::UserSelect,
            "z-index" => Self::ZIndex,
            _ => return None,
        })
    }
}
/// One outer shadow in logical pixels. An omitted color follows the sampled text color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OuterShadow {
    pub offset: [f32; 2],
    pub blur: f32,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Copy)]
pub struct CssShadow {
    pub offset: [f32; 2],
    pub blur: f32,
    pub spread: f32,
    pub inset: bool,
    pub color: Option<Color>,
}

impl Value {
    /// CSS list matching repeats a shorter list and ignores excess entries.
    pub fn layers(&self) -> &[Value] {
        match self {
            Self::Layers(xs) => xs,
            _ => std::slice::from_ref(self),
        }
    }
    /// Repeat nonempty lists. An explicitly empty layer list has no value.
    pub fn layer(&self, index: usize) -> Option<&Value> {
        let xs = self.layers();
        xs.get(index.checked_rem(xs.len())?)
    }
    pub fn shadow(&self, text: bool) -> Option<CssShadow> {
        let Self::List(parts) = self else { return None };
        let mut values = [0.; 4];
        let (mut count, mut done, mut inset, mut color) = (0, false, false, None);
        for v in parts {
            if v.is_color() && color.is_none() {
                color = Some(v);
                done |= count > 0;
            } else if v.word() == Some("inset") && !text && !inset {
                inset = true;
                done |= count > 0;
            } else if !done
                && count < if text { 3 } else { 4 }
                && v.length(count != 2)
                && !v.has_percentage()
            {
                values[count] = v.resolve_length(0.);
                count += 1;
            } else {
                return None;
            }
        }
        (count >= 2).then(|| CssShadow {
            offset: [values[0], values[1]],
            blur: values[2].max(0.),
            spread: values[3],
            inset,
            color: color.and_then(Value::color),
        })
    }
    pub fn outer_shadow(&self) -> Option<OuterShadow> {
        let s = self.shadow(false)?;
        (!s.inset && s.spread == 0.).then_some(OuterShadow {
            offset: s.offset,
            blur: s.blur,
            color: s.color,
        })
    }
    pub fn word(&self) -> Option<&str> {
        if let Self::Word(w) = self {
            Some(w)
        } else {
            None
        }
    }
    pub fn number(&self) -> Option<f32> {
        if let Self::Number(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn is_color(&self) -> bool {
        self.word() == Some("currentcolor") || self.color().is_some()
    }
    pub fn used_color(&self, current: Color) -> Option<Color> {
        if self.word() == Some("currentcolor") {
            Some(current)
        } else {
            self.color()
        }
    }
    pub fn color(&self) -> Option<Color> {
        if let Self::Color(c) = self {
            return Some(*c);
        }
        let word = self.word()?;
        if word == "transparent" {
            return Some(Color([0; 4]));
        }
        let (r, g, b) = cssparser::color::parse_named_color(word).ok()?;
        Some(Color([r, g, b, 255]))
    }
    pub fn resolve_length(&self, basis: f32) -> f32 {
        match self {
            Self::Length(n, Unit::Percent) => n * basis,
            Self::Length(n, Unit::Px) => *n,
            Self::Calc { percent, px } => percent.mul_add(basis, *px),
            Self::Math(op, args) => {
                let mut xs = args.iter().map(|v| v.resolve_length(basis));
                let a = xs.next().unwrap_or(0.);
                match op {
                    MathOp::Scale => a * args[1].number().unwrap_or(1.),
                    MathOp::Add => a + xs.sum::<f32>(),
                    MathOp::Subtract => a - xs.sum::<f32>(),
                    MathOp::Min => xs.fold(a, f32::min),
                    MathOp::Max => xs.fold(a, f32::max),
                    MathOp::Clamp => {
                        let b = xs.next().unwrap_or(a);
                        a.max(b.min(xs.next().unwrap_or(b)))
                    }
                }
            }
            _ => 0.,
        }
    }
    pub fn has_percentage(&self) -> bool {
        match self {
            Self::Length(_, Unit::Percent) | Self::Calc { .. } => true,
            Self::Math(_, xs) => xs.iter().any(Value::has_percentage),
            _ => false,
        }
    }
    fn length(&self, negative: bool) -> bool {
        matches!(self, Self::Math(..) | Self::Calc { .. })
            || matches!(self,Self::Number(n) if *n==0.)
            || matches!(self,Self::Length(n,u) if *u!=Unit::Fr && (negative || *n>=0.))
    }
}

impl Property {
    pub fn physical(&self, rtl: bool) -> Self {
        use Property::*;
        match self {
            ScrollMarginInlineStart => {
                if rtl {
                    ScrollMarginRight
                } else {
                    ScrollMarginLeft
                }
            }
            ScrollMarginInlineEnd => {
                if rtl {
                    ScrollMarginLeft
                } else {
                    ScrollMarginRight
                }
            }
            ScrollMarginBlockStart => ScrollMarginTop,
            ScrollMarginBlockEnd => ScrollMarginBottom,
            ScrollPaddingInlineStart => {
                if rtl {
                    ScrollPaddingRight
                } else {
                    ScrollPaddingLeft
                }
            }
            ScrollPaddingInlineEnd => {
                if rtl {
                    ScrollPaddingLeft
                } else {
                    ScrollPaddingRight
                }
            }
            ScrollPaddingBlockStart => ScrollPaddingTop,
            ScrollPaddingBlockEnd => ScrollPaddingBottom,
            BorderInlineStartWidth => {
                if rtl {
                    BorderRightWidth
                } else {
                    BorderLeftWidth
                }
            }
            BorderInlineStartStyle => {
                if rtl {
                    BorderRightStyle
                } else {
                    BorderLeftStyle
                }
            }
            BorderInlineStartColor => {
                if rtl {
                    BorderRightColor
                } else {
                    BorderLeftColor
                }
            }
            BorderInlineEndWidth => {
                if rtl {
                    BorderLeftWidth
                } else {
                    BorderRightWidth
                }
            }
            BorderInlineEndStyle => {
                if rtl {
                    BorderLeftStyle
                } else {
                    BorderRightStyle
                }
            }
            BorderInlineEndColor => {
                if rtl {
                    BorderLeftColor
                } else {
                    BorderRightColor
                }
            }
            BorderBlockStartWidth => BorderTopWidth,
            BorderBlockStartStyle => BorderTopStyle,
            BorderBlockStartColor => BorderTopColor,
            BorderBlockEndWidth => BorderBottomWidth,
            BorderBlockEndStyle => BorderBottomStyle,
            BorderBlockEndColor => BorderBottomColor,
            BorderStartStartRadius => {
                if rtl {
                    BorderTopRightRadius
                } else {
                    BorderTopLeftRadius
                }
            }
            BorderStartEndRadius => {
                if rtl {
                    BorderTopLeftRadius
                } else {
                    BorderTopRightRadius
                }
            }
            BorderEndStartRadius => {
                if rtl {
                    BorderBottomRightRadius
                } else {
                    BorderBottomLeftRadius
                }
            }
            BorderEndEndRadius => {
                if rtl {
                    BorderBottomLeftRadius
                } else {
                    BorderBottomRightRadius
                }
            }
            MarginInlineStart => {
                if rtl {
                    MarginRight
                } else {
                    MarginLeft
                }
            }
            MarginInlineEnd => {
                if rtl {
                    MarginLeft
                } else {
                    MarginRight
                }
            }
            MarginBlockStart => MarginTop,
            MarginBlockEnd => MarginBottom,
            PaddingInlineStart => {
                if rtl {
                    PaddingRight
                } else {
                    PaddingLeft
                }
            }
            PaddingInlineEnd => {
                if rtl {
                    PaddingLeft
                } else {
                    PaddingRight
                }
            }
            PaddingBlockStart => PaddingTop,
            PaddingBlockEnd => PaddingBottom,
            InsetInlineStart => {
                if rtl {
                    Right
                } else {
                    Left
                }
            }
            InsetInlineEnd => {
                if rtl {
                    Left
                } else {
                    Right
                }
            }
            InsetBlockStart => Top,
            InsetBlockEnd => Bottom,
            InlineSize => Width,
            BlockSize => Height,
            MinInlineSize => MinWidth,
            MinBlockSize => MinHeight,
            MaxInlineSize => MaxWidth,
            MaxBlockSize => MaxHeight,
            _ => self.clone(),
        }
    }
    pub fn longhands(&self) -> Vec<Self> {
        use Property::*;
        match self {
            ScrollMargin => vec![
                ScrollMarginTop,
                ScrollMarginRight,
                ScrollMarginBottom,
                ScrollMarginLeft,
            ],
            ScrollMarginInline => vec![ScrollMarginInlineStart, ScrollMarginInlineEnd],
            ScrollMarginBlock => vec![ScrollMarginBlockStart, ScrollMarginBlockEnd],
            ScrollPadding => vec![
                ScrollPaddingTop,
                ScrollPaddingRight,
                ScrollPaddingBottom,
                ScrollPaddingLeft,
            ],
            ScrollPaddingInline => vec![ScrollPaddingInlineStart, ScrollPaddingInlineEnd],
            ScrollPaddingBlock => vec![ScrollPaddingBlockStart, ScrollPaddingBlockEnd],
            OverscrollBehavior => vec![OverscrollBehaviorX, OverscrollBehaviorY],
            PlaceItems => vec![AlignItems, JustifyItems],
            PlaceSelf => vec![AlignSelf, JustifySelf],
            PlaceContent => vec![AlignContent, JustifyContent],
            GridArea => vec![GridRowStart, GridColumnStart, GridRowEnd, GridColumnEnd],
            BorderInline => vec![
                BorderInlineStartWidth,
                BorderInlineEndWidth,
                BorderInlineStartStyle,
                BorderInlineEndStyle,
                BorderInlineStartColor,
                BorderInlineEndColor,
            ],
            BorderInlineWidth => vec![BorderInlineStartWidth, BorderInlineEndWidth],
            BorderInlineStyle => vec![BorderInlineStartStyle, BorderInlineEndStyle],
            BorderInlineColor => vec![BorderInlineStartColor, BorderInlineEndColor],
            BorderInlineStart => vec![
                BorderInlineStartWidth,
                BorderInlineStartStyle,
                BorderInlineStartColor,
            ],
            BorderInlineEnd => vec![
                BorderInlineEndWidth,
                BorderInlineEndStyle,
                BorderInlineEndColor,
            ],
            BorderBlock => vec![
                BorderBlockStartWidth,
                BorderBlockEndWidth,
                BorderBlockStartStyle,
                BorderBlockEndStyle,
                BorderBlockStartColor,
                BorderBlockEndColor,
            ],
            BorderBlockWidth => vec![BorderBlockStartWidth, BorderBlockEndWidth],
            BorderBlockStyle => vec![BorderBlockStartStyle, BorderBlockEndStyle],
            BorderBlockColor => vec![BorderBlockStartColor, BorderBlockEndColor],
            BorderBlockStart => vec![
                BorderBlockStartWidth,
                BorderBlockStartStyle,
                BorderBlockStartColor,
            ],
            BorderBlockEnd => vec![
                BorderBlockEndWidth,
                BorderBlockEndStyle,
                BorderBlockEndColor,
            ],

            MarginInline => vec![MarginInlineStart, MarginInlineEnd],
            MarginBlock => vec![MarginBlockStart, MarginBlockEnd],
            PaddingInline => vec![PaddingInlineStart, PaddingInlineEnd],
            PaddingBlock => vec![PaddingBlockStart, PaddingBlockEnd],
            InsetInline => vec![InsetInlineStart, InsetInlineEnd],
            InsetBlock => vec![InsetBlockStart, InsetBlockEnd],
            GridRow => vec![GridRowStart, GridRowEnd],
            GridColumn => vec![GridColumnStart, GridColumnEnd],
            Transition => vec![
                TransitionProperty,
                TransitionDuration,
                TransitionTimingFunction,
                TransitionDelay,
            ],
            FlexFlow => vec![FlexDirection, FlexWrap],
            Font => vec![
                FontStyle,
                FontWeight,
                FontSize,
                LineHeight,
                FontFamily,
                FontVariantNumeric,
            ],
            TextDecoration => vec![
                TextDecorationLine,
                TextDecorationStyle,
                TextDecorationColor,
                TextDecorationThickness,
            ],
            Margin => vec![MarginTop, MarginRight, MarginBottom, MarginLeft],
            Padding => vec![PaddingTop, PaddingRight, PaddingBottom, PaddingLeft],
            Inset => vec![Top, Right, Bottom, Left],
            Gap => vec![RowGap, ColumnGap],
            Overflow => vec![OverflowX, OverflowY],
            Flex => vec![FlexGrow, FlexShrink, FlexBasis],
            Background => vec![
                BackgroundColor,
                BackgroundImage,
                BackgroundSize,
                BackgroundPosition,
                BackgroundRepeat,
                BackgroundOrigin,
                BackgroundClip,
            ],
            Outline => vec![OutlineWidth, OutlineStyle, OutlineColor],
            Border => [BorderWidth, BorderStyle, BorderColor]
                .iter()
                .flat_map(Property::longhands)
                .collect(),
            BorderWidth => vec![
                BorderTopWidth,
                BorderRightWidth,
                BorderBottomWidth,
                BorderLeftWidth,
            ],
            BorderStyle => vec![
                BorderTopStyle,
                BorderRightStyle,
                BorderBottomStyle,
                BorderLeftStyle,
            ],
            BorderColor => vec![
                BorderTopColor,
                BorderRightColor,
                BorderBottomColor,
                BorderLeftColor,
            ],
            BorderTop => vec![BorderTopWidth, BorderTopStyle, BorderTopColor],
            BorderRight => vec![BorderRightWidth, BorderRightStyle, BorderRightColor],
            BorderBottom => vec![BorderBottomWidth, BorderBottomStyle, BorderBottomColor],
            BorderLeft => vec![BorderLeftWidth, BorderLeftStyle, BorderLeftColor],
            BorderRadius => vec![
                BorderTopLeftRadius,
                BorderTopRightRadius,
                BorderBottomRightRadius,
                BorderBottomLeftRadius,
            ],
            other => vec![other.clone()],
        }
    }
    fn accepts(&self, v: &Value) -> bool {
        use Property::*;
        let one_of = |words: &str| {
            v.word()
                .is_some_and(|w| words.split_whitespace().any(|a| a == w))
        };
        match self {
            OverscrollBehaviorX | OverscrollBehaviorY => one_of("auto contain none"),
            ScrollbarGutter => one_of("auto stable stable-both-edges"),
            GridAutoFlow => one_of("row column"),
            AccentColor => one_of("auto") || v.is_color(),
            ColorScheme => {
                one_of("normal")
                    || matches!(v,Value::List(xs) if !xs.is_empty()
                && xs.iter().any(|v|matches!(v.word(),Some("light"|"dark")))
                && xs.iter().enumerate().all(|(i,v)|!xs[..i].contains(v) && match v.word(){
                    Some("only")=>i==0||i+1==xs.len(),
                    Some("light"|"dark")=>true,_=>false}))
            }
            FontVariantNumeric => one_of("normal tabular-nums proportional-nums"),
            TabSize => {
                matches!(v,Value::Number(n) if *n>=0.) || (v.length(false) && !v.has_percentage())
            }
            Direction => one_of("ltr rtl"),
            Order => v.number().is_some_and(|n| n.fract() == 0.),
            AspectRatio => {
                one_of("auto")
                    || matches!(v,Value::List(xs) if xs.iter().any(|v|v.number().is_some_and(|n|n>0.)))
            }
            AlignContent => one_of(
                "baseline normal start end flex-start flex-end center stretch space-between space-around space-evenly",
            ),
            FlexBasis if one_of("content") => true,
            Width | Height | MinWidth | MinHeight | MaxWidth | MaxHeight | FlexBasis
                if one_of("min-content max-content fit-content") =>
            {
                true
            }
            RowGap | ColumnGap if one_of("normal") => true,
            Width | Height if matches!(v, Value::Calc { .. }) => true,
            Width | Height | MinWidth | MinHeight | FlexBasis => one_of("auto") || v.length(false),
            MaxWidth | MaxHeight => one_of("none") || v.length(false),
            ScrollPaddingTop | ScrollPaddingRight | ScrollPaddingBottom | ScrollPaddingLeft => {
                one_of("auto") || v.length(false)
            }
            ScrollMarginTop | ScrollMarginRight | ScrollMarginBottom | ScrollMarginLeft => {
                v.length(true) && !v.has_percentage()
            }
            MarginTop | MarginRight | MarginBottom | MarginLeft | Top | Right | Bottom | Left => {
                one_of("auto") || v.length(true)
            }
            PaddingTop | PaddingRight | PaddingBottom | PaddingLeft | RowGap | ColumnGap => {
                v.length(false)
            }
            FontSize => {
                v.length(false)
                    || one_of(
                        "xx-small x-small small medium large x-large xx-large xxx-large smaller larger",
                    )
            }
            LetterSpacing | WordSpacing => {
                one_of("normal") || (v.length(true) && !v.has_percentage())
            }
            TextDecorationLine => {
                one_of("none")
                    || matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v| matches!(v.word(),Some("underline"|"line-through"))))
            }
            TextDecorationColor => v.is_color(),
            TextDecorationStyle => one_of("solid double dotted dashed wavy"),
            TextDecorationThickness => one_of("auto from-font") || v.length(false),
            OverflowWrap => one_of("normal anywhere break-word"),
            ObjectFit => one_of("fill contain cover none scale-down"),
            ObjectPosition | TransformOrigin => matches!(v,Value::List(xs) if xs.len()==2),
            BackgroundOrigin | BackgroundClip => background::is_box(v),
            BackgroundSize | BackgroundPosition | BackgroundRepeat => {
                matches!(v, Value::List(_)) || (*self == BackgroundSize && one_of("cover contain"))
            }
            BackgroundImage => {
                matches!(v, Value::Function(f,_) if f=="linear-gradient")
                    || one_of("none")
                    || matches!(
                        v,
                        Value::Image(_)
                            | Value::Gradient { .. }
                            | Value::GradientWithCurrentColor { .. }
                    )
            }
            Transform => {
                one_of("none")
                    || matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v| matches!(v,Value::Translate(_) | Value::Rotate(_) | Value::Scale(_) | Value::Skew(_) | Value::Matrix(_))))
            }
            OutlineWidth | BorderTopWidth | BorderRightWidth | BorderBottomWidth
            | BorderLeftWidth => {
                one_of("thin medium thick") || (v.length(false) && !v.has_percentage())
            }
            OutlineOffset => v.length(true) && !v.has_percentage(),
            BorderTopLeftRadius
            | BorderTopRightRadius
            | BorderBottomRightRadius
            | BorderBottomLeftRadius => {
                matches!(v, Value::List(xs) if xs.len()==2 && xs.iter().all(|x| x.length(false)))
            }
            Display => one_of("block inline inline-block inline-flex flex grid none"),
            Visibility => one_of("visible hidden"),
            PointerEvents => one_of("auto none"),
            Cursor => one_of(
                "auto none default context-menu help pointer progress wait cell crosshair text vertical-text alias copy move no-drop not-allowed grab grabbing e-resize n-resize ne-resize nw-resize s-resize se-resize sw-resize w-resize ew-resize ns-resize nesw-resize nwse-resize col-resize row-resize all-scroll zoom-in zoom-out",
            ),
            Position => one_of("static relative absolute sticky fixed"),
            BoxSizing => one_of("content-box border-box"),
            FlexDirection => one_of("row column row-reverse column-reverse"),
            FlexWrap => one_of("wrap nowrap wrap-reverse"),
            FlexGrow | FlexShrink => v.number().is_some_and(|n| n >= 0.),
            GridRowStart | GridRowEnd | GridColumnStart | GridColumnEnd => grid::is_line(v),
            JustifyItems | JustifySelf => {
                one_of(
                    "baseline normal stretch start end center self-start self-end flex-start flex-end",
                ) || (*self == JustifySelf && one_of("auto"))
            }
            AlignItems => one_of("normal start end center stretch baseline flex-start flex-end"),
            AlignSelf => {
                one_of("auto normal start end center stretch baseline flex-start flex-end")
            }
            JustifyContent => one_of(
                "normal stretch start end flex-start flex-end center space-between space-around space-evenly",
            ),
            OverflowX | OverflowY => one_of("visible hidden clip auto scroll"),
            Opacity => matches!(v, Value::Number(_) | Value::Length(_, Unit::Percent)),
            BoxShadow | TextShadow => one_of("none") || v.shadow(*self == TextShadow).is_some(),
            TransitionProperty
            | TransitionDuration
            | TransitionDelay
            | TransitionTimingFunction => {
                matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v|transitions::accepts(self,v)) && !(*self==TransitionProperty && xs.len()>1 && xs.iter().any(|v|v.word()==Some("none"))))
            }
            CaretColor => one_of("auto") || v.is_color(),
            UserSelect => one_of("auto text none all"),
            Color | BackgroundColor | OutlineColor | BorderTopColor | BorderRightColor
            | BorderBottomColor | BorderLeftColor => v.is_color(),
            OutlineStyle => one_of("auto solid dashed dotted none"),
            BorderTopStyle | BorderRightStyle | BorderBottomStyle | BorderLeftStyle => {
                one_of("solid dashed dotted none hidden")
            }
            TextAlign => one_of("left right center start end"),
            WhiteSpace => one_of("normal nowrap pre pre-wrap pre-line"),
            FontFamily => {
                matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v|v.word().is_some()))
            }
            FontStyle => one_of("normal italic oblique"),
            TextOverflow => one_of("clip ellipsis"),
            FontWeight => {
                one_of("normal bold bolder lighter")
                    || v.number().is_some_and(|n| (1. ..=1000.).contains(&n))
            }
            LineHeight => {
                one_of("normal") || v.length(false) || v.number().is_some_and(|n| n >= 0.)
            }
            ZIndex => one_of("auto") || v.number().is_some_and(|n| n.fract() == 0.),
            GridTemplateColumns | GridTemplateRows if one_of("none") => true,
            GridTemplateColumns | GridTemplateRows | GridAutoColumns | GridAutoRows => {
                matches!(v, Value::List(xs) if grid::valid_tracks(xs, *self == GridTemplateColumns))
            }
            _ => {
                let physical = self.physical(false);
                physical != *self && physical.accepts(v)
            }
        }
    }

    /// Expand only after variable substitution, so shorthands participate per longhand.
    pub fn expand(&self, values: &[Value]) -> Option<Vec<(Property, Value)>> {
        use Property::*;
        if values.iter().any(|v| matches!(v, Value::Tokens(_))) {
            let mut tokens = String::new();
            for v in values {
                let Value::Tokens(raw) = v else { return None };
                tokens.push_str("/**/");
                tokens.push_str(raw);
            }
            let mut input = ParserInput::new(&tokens);
            let parsed = Parser::new(&mut input)
                .parse_entirely(|p| self.values(p))
                .ok()?;
            return self.expand(&parsed);
        }
        if values.contains(&Value::Comma)
            && matches!(
                self,
                Background
                    | BackgroundImage
                    | BackgroundRepeat
                    | BackgroundClip
                    | BackgroundOrigin
                    | BackgroundPosition
                    | BackgroundSize
                    | BoxShadow
                    | TextShadow
            )
        {
            let mut columns: Vec<_> = self.longhands().into_iter().map(|p| (p, vec![])).collect();
            let mut layers = values.split(|v| *v == Value::Comma).peekable();
            while let Some(layer) = layers.next() {
                if layer.is_empty()
                    || layer
                        .iter()
                        .any(|v| matches!(v.word(), Some("initial" | "inherit" | "unset")))
                    || (*self == Background
                        && layers.peek().is_some()
                        && layer.iter().any(Value::is_color))
                    || (matches!(self, BoxShadow | TextShadow)
                        && layer.iter().any(|v| v.word() == Some("none")))
                {
                    return None;
                }
                for ((_, values), (_, value)) in columns.iter_mut().zip(self.expand(layer)?) {
                    values.push(value);
                }
            }
            return Some(
                columns
                    .into_iter()
                    .map(|(p, mut values)| {
                        let v = if p == BackgroundColor {
                            values.pop().unwrap()
                        } else {
                            Value::Layers(values)
                        };
                        (p, v)
                    })
                    .collect(),
            );
        }
        let props = self.longhands();
        let wide = matches!(values,[v] if matches!(v.word(),Some("inherit"|"initial"|"unset")));
        let zero = Value::Number(0.);
        let parts = if wide {
            vec![values[0].clone(); props.len()]
        } else {
            match self {
                TextDecorationLine if !matches!(values,[v] if v.word()==Some("none")) => {
                    if values
                        .iter()
                        .enumerate()
                        .any(|(i, v)| values[..i].contains(v))
                    {
                        return None;
                    }
                    vec![Value::List(values.to_vec())]
                }
                TextDecoration => {
                    let mut line = vec![];
                    let mut style = None;
                    let mut color = None;
                    let mut thickness = None;
                    for v in values {
                        if matches!(v.word(), Some("underline" | "line-through" | "none")) {
                            if line.contains(v) {
                                return None;
                            }
                            line.push(v.clone());
                        } else {
                            let slot = if TextDecorationStyle.accepts(v) {
                                &mut style
                            } else if v.is_color() {
                                &mut color
                            } else if TextDecorationThickness.accepts(v) {
                                &mut thickness
                            } else {
                                return None;
                            };
                            if slot.replace(v.clone()).is_some() {
                                return None;
                            }
                        }
                    }
                    if line.len() > 1 && line.iter().any(|v| v.word() == Some("none")) {
                        return None;
                    }
                    vec![
                        if line.is_empty() || line[0].word() == Some("none") {
                            Value::Word("none".into())
                        } else {
                            Value::List(line)
                        },
                        style.unwrap_or(Value::Word("solid".into())),
                        color.unwrap_or(Value::Word("currentcolor".into())),
                        thickness.unwrap_or(Value::Word("auto".into())),
                    ]
                }
                Font => {
                    let mut rest = values;
                    let mut weight = None;
                    let mut style = None;
                    while let [first, tail @ ..] = rest {
                        if FontSize.accepts(first) {
                            break;
                        }
                        if first.word() == Some("normal") {
                            rest = tail;
                            continue;
                        }
                        let slot = if FontStyle.accepts(first) {
                            &mut style
                        } else if FontWeight.accepts(first) {
                            &mut weight
                        } else {
                            return None;
                        };
                        if slot.replace(first.clone()).is_some() {
                            return None;
                        }
                        rest = tail;
                    }
                    // Style, variant, weight and stretch each admit one pre-size value.
                    if values.len() - rest.len() > 4 {
                        return None;
                    }
                    let (size, tail) = rest.split_first()?;
                    let (height, family) = match tail {
                        [Value::Slash, height, rest @ ..] => (height.clone(), rest),
                        _ => (Value::Word("normal".into()), tail),
                    };
                    let family = FontFamily.expand(family)?.pop()?.1;
                    vec![
                        style.unwrap_or(Value::Word("normal".into())),
                        weight.unwrap_or(Value::Word("normal".into())),
                        size.clone(),
                        height,
                        family,
                        Value::Word("normal".into()),
                    ]
                }
                FontFamily => {
                    let mut names = vec![];
                    for group in values.split(|v| matches!(v, Value::Comma)) {
                        let name = match group {
                            [Value::Quoted(s)] if !s.is_empty() => s.clone(),
                            [] => return None,
                            words => words
                                .iter()
                                .map(Value::word)
                                .collect::<Option<Vec<_>>>()?
                                .join(" "),
                        };
                        names.push(Value::Word(name));
                    }
                    vec![Value::List(names)]
                }
                Background => background::shorthand(values)?,
                BackgroundSize => vec![background::size(values)?],
                BackgroundPosition | ObjectPosition => vec![background::position(values)?],
                TransformOrigin => {
                    let pos = match values {
                        [a, b, Value::Number(0.) | Value::Length(0., Unit::Px)] => {
                            [a, b].map(|v| v.clone()).to_vec()
                        }
                        xs if xs.len() <= 2 => xs.to_vec(),
                        _ => return None,
                    };
                    vec![background::position(&pos)?]
                }
                BackgroundRepeat => vec![background::repeat(values)?],
                Transform if !matches!(values,[v] if v.word()==Some("none")) => {
                    vec![Value::List(values.to_vec())]
                }
                Transition => transitions::shorthand(values)?,
                TransitionProperty
                | TransitionDuration
                | TransitionDelay
                | TransitionTimingFunction => {
                    let xs = values
                        .split(|v| *v == Value::Comma)
                        .map(|vs| if let [v] = vs { Some(v.clone()) } else { None })
                        .collect::<Option<Vec<_>>>()?;
                    vec![Value::List(xs)]
                }
                BoxShadow | TextShadow if values.len() > 1 => vec![Value::List(values.to_vec())],
                ScrollPadding | ScrollMargin | Margin | Padding | Inset | BorderWidth
                | BorderStyle | BorderColor => four_sides(values)?.into_iter().cloned().collect(),
                AspectRatio if !matches!(values,[v] if v.word()==Some("auto")) => {
                    let (auto, rest) = match values {
                        [a, rest @ ..] if a.word() == Some("auto") => (true, rest),
                        [rest @ .., a] if a.word() == Some("auto") => (true, rest),
                        _ => (false, values),
                    };
                    let (width, height) = match rest {
                        [n] => (n.number()?, 1.),
                        [n, Value::Slash, d] => (n.number()?, d.number()?),
                        _ => return None,
                    };
                    if width < 0. || height < 0. {
                        return None;
                    }
                    // A degenerate preferred ratio behaves as auto.
                    if width == 0. || height == 0. {
                        return Some(vec![(AspectRatio, Value::Word("auto".into()))]);
                    }
                    let ratio = width / height;
                    if !ratio.is_finite() {
                        return None;
                    }
                    let mut v = vec![Value::Number(ratio)];
                    if auto {
                        v.push(Value::Word("auto".into()));
                    }
                    vec![Value::List(v)]
                }
                FlexFlow => {
                    let (mut dir, mut wrap) = (None, None);
                    for v in values {
                        let slot = if FlexDirection.accepts(v) {
                            &mut dir
                        } else if FlexWrap.accepts(v) {
                            &mut wrap
                        } else {
                            return None;
                        };
                        if slot.replace(v.clone()).is_some() {
                            return None;
                        }
                    }
                    vec![
                        dir.unwrap_or(Value::Word("row".into())),
                        wrap.unwrap_or(Value::Word("nowrap".into())),
                    ]
                }
                ScrollPaddingInline | ScrollPaddingBlock | ScrollMarginInline
                | ScrollMarginBlock | MarginInline | MarginBlock | PaddingInline | PaddingBlock
                | InsetInline | InsetBlock | BorderInlineWidth | BorderInlineStyle
                | BorderInlineColor | BorderBlockWidth | BorderBlockStyle | BorderBlockColor
                | OverscrollBehavior | Overflow | Gap => match values {
                    [a] => vec![a.clone(), a.clone()],
                    [a, b] => vec![a.clone(), b.clone()],
                    _ => return None,
                },
                Flex => match values {
                    [v] if v.word() == Some("none") => {
                        vec![zero.clone(), zero, Value::Word("auto".into())]
                    }
                    [v] if v.word() == Some("auto") => {
                        vec![Value::Number(1.), Value::Number(1.), v.clone()]
                    }
                    [g] if g.number().is_some() => vec![g.clone(), Value::Number(1.), zero],
                    [basis] => vec![Value::Number(1.), Value::Number(1.), basis.clone()],
                    [g, s] if g.number().is_some() && s.number().is_some() => {
                        vec![g.clone(), s.clone(), zero]
                    }
                    [g, b] if g.number().is_some() => vec![g.clone(), Value::Number(1.), b.clone()],
                    [b, g] => vec![g.clone(), Value::Number(1.), b.clone()],
                    [g, s, b] if g.number().is_some() => vec![g.clone(), s.clone(), b.clone()],
                    [b, g, s] => vec![g.clone(), s.clone(), b.clone()],
                    _ => return None,
                },
                BorderInline | BorderInlineStart | BorderInlineEnd | BorderBlock
                | BorderBlockStart | BorderBlockEnd | Border | BorderTop | BorderRight
                | BorderBottom | BorderLeft | Outline => {
                    let rules = if *self == Outline {
                        [OutlineWidth, OutlineStyle, OutlineColor]
                    } else {
                        [BorderTopWidth, BorderTopStyle, BorderTopColor]
                    };
                    let mut parts = [None, None, None];
                    for v in values {
                        let i = rules.iter().position(|p| p.accepts(v))?;
                        if parts[i].replace(v.clone()).is_some() {
                            return None;
                        }
                    }
                    let triple = [
                        parts[0].take().unwrap_or(Value::Word("medium".into())),
                        parts[1].take().unwrap_or(Value::Word("none".into())),
                        parts[2]
                            .take()
                            .unwrap_or(Value::Word("currentcolor".into())),
                    ];
                    if *self == Border {
                        triple.into_iter().flat_map(|v| vec![v; 4]).collect()
                    } else if matches!(self, BorderInline | BorderBlock) {
                        triple.into_iter().flat_map(|v| vec![v; 2]).collect()
                    } else {
                        triple.to_vec()
                    }
                }
                BorderRadius => {
                    let mut axes = values.split(|v| *v == Value::Slash);
                    let x = four_sides(axes.next()?)?;
                    let y = match axes.next() {
                        Some(xs) => four_sides(xs)?,
                        None => x,
                    };
                    if axes.next().is_some() {
                        return None;
                    }
                    x.into_iter()
                        .zip(y)
                        .map(|(x, y)| Value::List(vec![x.clone(), y.clone()]))
                        .collect()
                }
                BorderTopLeftRadius
                | BorderTopRightRadius
                | BorderBottomRightRadius
                | BorderBottomLeftRadius
                | BorderStartStartRadius
                | BorderStartEndRadius
                | BorderEndStartRadius
                | BorderEndEndRadius => {
                    let pair = match values {
                        [a] => vec![a.clone(); 2],
                        [a, b] => vec![a.clone(), b.clone()],
                        _ => return None,
                    };
                    vec![Value::List(pair)]
                }
                GridTemplateColumns | GridTemplateRows if matches!(values,[v] if v.word()==Some("none")) => {
                    values.to_vec()
                }
                GridTemplateColumns | GridTemplateRows => vec![Value::List(grid::tracks(values)?)],
                GridColumnStart | GridColumnEnd | GridRowStart | GridRowEnd => {
                    vec![grid::line(values)?]
                }
                GridRow | GridColumn => {
                    let mut parts = values.split(|v| *v == Value::Slash);
                    let start = grid::line(parts.next()?)?;
                    let end = match parts.next() {
                        None => Value::Word("auto".into()),
                        Some(v) => grid::line(v)?,
                    };
                    if parts.next().is_some() {
                        return None;
                    }
                    vec![start, end]
                }
                ScrollbarGutter => match values {
                    [a] if matches!(a.word(), Some("auto" | "stable")) => vec![a.clone()],
                    [a, b]
                        if matches!(
                            (a.word(), b.word()),
                            (Some("stable"), Some("both-edges"))
                                | (Some("both-edges"), Some("stable"))
                        ) =>
                    {
                        vec![Value::Word("stable-both-edges".into())]
                    }
                    _ => return None,
                },
                PlaceItems | PlaceSelf | PlaceContent => match values {
                    [v] if *self == PlaceContent && v.word() == Some("baseline") => {
                        vec![v.clone(), Value::Word("start".into())]
                    }
                    [v] => vec![v.clone(), v.clone()],
                    [a, b] => vec![a.clone(), b.clone()],
                    _ => return None,
                },
                GridArea => {
                    let mut lines = values
                        .split(|v| *v == Value::Slash)
                        .map(grid::line)
                        .collect::<Option<Vec<_>>>()?;
                    if lines.len() > 4 {
                        return None;
                    }
                    lines.resize(4, Value::Word("auto".into()));
                    lines
                }
                GridAutoColumns | GridAutoRows => vec![Value::List(values.to_vec())],
                ColorScheme if !matches!(values,[v] if v.word()==Some("normal")) => {
                    vec![Value::List(values.to_vec())]
                }
                _ if values.len() == 1 => values.to_vec(),
                _ => return None,
            }
        };
        let result: Vec<_> = props.into_iter().zip(parts).collect();
        (wide || result.iter().all(|(p, v)| p.accepts(v))).then_some(result)
    }
}

fn four_sides(xs: &[Value]) -> Option<[&Value; 4]> {
    Some(match xs {
        [a] => [a, a, a, a],
        [a, b] => [a, b, a, b],
        [a, b, c] => [a, b, c, b],
        [a, b, c, d] => [a, b, c, d],
        _ => return None,
    })
}

type CssError<'i> = ParseError<'i, String>;
/// Named, transparent or hexadecimal sRGB paint shared by CSS and SVG.
pub fn parse_color(s: &str) -> Option<Color> {
    match s.strip_prefix('#') {
        Some(s) => hex(s),
        None => Value::Word(s.to_ascii_lowercase()).color(),
    }
}
fn hex(s: &str) -> Option<Color> {
    let (r, g, b, a) = cssparser::color::parse_hash_color(s.as_bytes()).ok()?;
    Some(Color([r, g, b, (a * 255.).round() as u8]))
}
// Preserve the token kind until the receiving grammar is known. Both
// declarations and substituted token streams enter through this method.
impl Property {
    fn values<'i>(&self, p: &mut Parser<'i, '_>) -> Result<Vec<Value>, CssError<'i>> {
        use Property::*;
        let grammar = match self {
            Order | ZIndex | GridArea | GridRow | GridColumn | GridRowStart | GridRowEnd
            | GridColumnStart | GridColumnEnd => Numbers::Integer,
            _ => Numbers::General,
        };
        values(p, grammar)
    }
}
enum Numbers {
    General,
    Integer,
    Repeat,
}

fn values<'i>(p: &mut Parser<'i, '_>, grammar: Numbers) -> Result<Vec<Value>, CssError<'i>> {
    let mut result = Vec::new();
    while !p.is_exhausted() {
        let state = p.state();
        let integer = matches!(grammar, Numbers::Integer)
            || matches!(grammar, Numbers::Repeat) && result.is_empty();
        let t = p.next()?.clone();
        let v = match t {
            Token::Delim('!') => {
                p.reset(&state);
                break;
            }
            Token::UnquotedUrl(s) => Value::Image(s.to_string()),
            Token::Function(f) if f.eq_ignore_ascii_case("url") => {
                p.parse_nested_block(|p| Ok(Value::Image(p.expect_string_cloned()?.to_string())))?
            }
            Token::Function(f)
                if matches!(
                    f.to_ascii_lowercase().as_str(),
                    "calc" | "min" | "max" | "clamp"
                ) =>
            {
                let mut value =
                    p.parse_nested_block(|p| math::parse(&f.to_ascii_lowercase(), p))?;
                if integer && let Value::Number(n) = &mut value {
                    // CSS math converts to integer with ties toward +infinity.
                    *n = if n.fract() == -0.5 {
                        n.ceil()
                    } else {
                        n.round()
                    };
                }
                value
            }
            Token::Function(f) if !f.eq_ignore_ascii_case("var") => p.parse_nested_block(|p| {
                let args = values(
                    p,
                    if f.eq_ignore_ascii_case("repeat") {
                        Numbers::Repeat
                    } else {
                        Numbers::General
                    },
                )?;
                paint::function(&f.to_ascii_lowercase(), &args)
                    .ok_or_else(|| p.new_custom_error(format!("unsupported {f}() arguments")))
            })?,
            Token::Dimension { value, unit, .. }
                if value.is_finite()
                    && matches!(
                        unit.to_ascii_lowercase().as_str(),
                        "deg" | "turn" | "rad" | "grad"
                    ) =>
            {
                Value::Angle(match unit.to_ascii_lowercase().as_str() {
                    "deg" => value.to_radians(),
                    "grad" => value * std::f32::consts::PI / 200.,
                    "turn" => value * std::f32::consts::TAU,
                    _ => value,
                })
            }
            Token::QuotedString(s) => Value::Quoted(s.to_string()),
            Token::Comma => Value::Comma,
            Token::Delim('/') => Value::Slash,
            Token::Ident(w) => Value::Word(w.to_ascii_lowercase()),
            Token::Number {
                int_value: None, ..
            } if integer => return Err(p.new_custom_error("expected an integer token")),
            Token::Number { value, .. } if value.is_finite() => Value::Number(value),
            Token::Percentage { unit_value, .. } if unit_value.is_finite() => {
                Value::Length(unit_value, Unit::Percent)
            }
            Token::Dimension { value, unit, .. }
                if unit.eq_ignore_ascii_case("ms") || unit.eq_ignore_ascii_case("s") =>
            {
                let milliseconds = if unit.eq_ignore_ascii_case("s") {
                    value * 1000.
                } else {
                    value
                };
                let time = std::time::Duration::try_from_secs_f64(
                    f64::from(milliseconds.abs()) / 1000.,
                )
                .map_err(|_| p.new_custom_error("invalid transition duration".to_string()))?;
                if milliseconds < 0. {
                    Value::NegativeTime(time)
                } else {
                    Value::Time(time)
                }
            }
            Token::Dimension { value, unit, .. } if value.is_finite() => Value::Length(
                value,
                match unit.to_ascii_lowercase().as_str() {
                    "px" => Unit::Px,
                    "em" => Unit::Em,
                    "rem" => Unit::Rem,
                    "vw" => Unit::Vw,
                    "vh" => Unit::Vh,
                    "lh" => Unit::Lh,
                    "ch" => Unit::Ch,
                    "fr" => Unit::Fr,
                    _ => return Err(p.new_custom_error(format!("unsupported unit {unit}"))),
                },
            ),
            Token::Hash(s) | Token::IDHash(s) => Value::Color(
                hex(&s).ok_or_else(|| p.new_custom_error(format!("invalid color #{s}")))?,
            ),
            t => return Err(p.new_custom_error(format!("unsupported value {t:?}"))),
        };
        result.push(v);
    }
    Ok(result)
}
pub fn parse_declarations<'i>(p: &mut Parser<'i, '_>) -> Result<Vec<Declaration>, CssError<'i>> {
    let mut out = Vec::new();
    while !p.is_exhausted() {
        if p.try_parse(|p| p.expect_semicolon()).is_ok() {
            continue;
        }
        p.skip_whitespace();
        let loc = p.current_source_location();
        let name = p.expect_ident_cloned()?;
        let prop = Property::named(&name)
            .ok_or_else(|| loc.new_custom_error(format!("unsupported property {name}")))?;
        p.expect_colon()?;
        let decl = p.parse_until_before(Delimiter::Semicolon, |p| {
            let state = p.state();
            let custom = matches!(prop, Property::Custom(_));
            let value = if custom {
                variables::custom(p)?
            } else {
                match prop.values(p) {
                    Ok(value) => value,
                    Err(error) => {
                        p.reset(&state);
                        let pending = variables::segments(p, true)?;
                        if !pending.iter().any(|v| matches!(v, Value::Var(..))) {
                            return Err(error);
                        }
                        pending
                    }
                }
            };
            let important = p.try_parse(cssparser::parse_important).is_ok();
            if !matches!(prop, Property::Custom(_))
                && !value.iter().any(|v| matches!(v, Value::Var(..)))
                && prop.expand(&value).is_none()
            {
                if value.iter().any(grid::is_auto_repeat) {
                    return Err(loc.new_custom_error(format!(
                        "unsupported automatic repeat for {name}. Use a single grid-template-columns repeat with auto-fit or auto-fill and minmax(<positive length>, <positive fr>)"
                    )));
                }
                return Err(loc.new_custom_error(format!("unsupported value for {name}")));
            }
            Ok(Declaration {
                property: prop,
                value,
                important,
            })
        })?;
        out.push(decl);
    }
    Ok(out)
}
pub fn diagnostic(error: CssError<'_>) -> String {
    format!(
        "{}:{}: {}",
        error.location.line + 1,
        error.location.column,
        error.kind
    )
}
pub fn inline_style(source: &str) -> Result<Vec<Declaration>, String> {
    parse_declarations(&mut Parser::new(&mut ParserInput::new(source))).map_err(diagnostic)
}
