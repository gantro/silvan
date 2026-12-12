//! Portable stylesheet instructions shared by host compilation and the retained runtime.
use crate::Color;
pub use crate::canvas::ColorStop;
use cssparser::{Delimiter, ParseError, Parser, ParserInput, Token};
mod background;
mod paint;
mod variables;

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
#[derive(Clone, Debug)]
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
#[derive(Clone, Copy, Debug)]
pub enum Media {
    PrefersColorScheme(ColorScheme),
    MinWidth(f32),
    MaxWidth(f32),
    MinHeight(f32),
    MaxHeight(f32),
}
#[derive(Clone, Debug)]
pub struct Selector {
    pub specificity: u32,
    pub parts: Vec<Test>,
}
/// Instructions start at the subject. Combinators move the matcher toward the root.
#[derive(Clone, Debug)]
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
    Disabled,
    Checked,
}
#[derive(Clone, Debug)]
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
    Calc {
        percent: f32,
        px: f32,
    },
    Translate(Box<[Value; 2]>),
    Scale([f32; 2]),
    Rotate(f32),
    Angle(f32),
    Quoted(String),
    Comma,
    Slash,
    Tokens(String),
    Word(String),
    Number(f32),
    Time(std::time::Duration),
    Length(f32, Unit),
    Color(Color),
    Var(String, Option<Vec<Value>>),
    List(Vec<Value>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Px,
    Percent,
    Em,
    Rem,
    Vw,
    Vh,
    Fr,
}
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Property {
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
    Custom(String),
}
impl Property {
    pub fn named(name: &str) -> Option<Self> {
        if name.starts_with("--") && name.len() > 2 {
            return Some(Self::Custom(name.into()));
        }
        Some(match name.to_ascii_lowercase().as_str() {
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

fn valid_transition(parts: &[Value]) -> bool {
    let [property, Value::Time(_), rest @ ..] = parts else {
        return false;
    };
    let supported = matches!(
        property.word(),
        Some("opacity" | "color" | "background-color" | "border-color" | "transform")
    );
    supported
        && match rest {
            [] => true,
            [ease] => matches!(ease.word(), Some("linear" | "ease" | "ease-in-out")),
            _ => false,
        }
}
impl Value {
    pub fn outer_shadow(&self) -> Option<OuterShadow> {
        let Self::List(parts) = self else {
            return None;
        };
        let [x, y, tail @ ..] = parts.as_slice() else {
            return None;
        };
        let px = |v: &Value| match v {
            Value::Number(0.) => Some(0.),
            Value::Length(n, Unit::Px) => Some(*n),
            _ => None,
        };
        let (lengths, color) = match tail.split_last() {
            Some((ink, rest)) if ink.color().is_some() || ink.word() == Some("currentcolor") => {
                (rest, ink.color())
            }
            _ => (tail, None),
        };
        let blur = match lengths {
            [] => 0.,
            [blur] => px(blur).filter(|n| *n >= 0.)?,
            _ => return None,
        };
        Some(OuterShadow {
            offset: [px(x)?, px(y)?],
            blur,
            color,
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
    fn length(&self, negative: bool) -> bool {
        matches!(self,Self::Number(n) if *n==0.)
            || matches!(self,Self::Length(n,u) if *u!=Unit::Fr && (negative || *n>=0.))
    }
}

impl Property {
    pub fn longhands(&self) -> Vec<Self> {
        use Property::*;
        match self {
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
            Border => vec![BorderWidth, BorderStyle, BorderColor],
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
            Width | Height if matches!(v, Value::Calc { .. }) => true,
            Width | Height | MinWidth | MinHeight | FlexBasis => one_of("auto") || v.length(false),
            MaxWidth | MaxHeight => one_of("none") || v.length(false),
            MarginTop | MarginRight | MarginBottom | MarginLeft | Top | Right | Bottom | Left => {
                one_of("auto") || v.length(true)
            }
            PaddingTop | PaddingRight | PaddingBottom | PaddingLeft | RowGap | ColumnGap
            | FontSize => v.length(false),
            BackgroundOrigin | BackgroundClip => background::is_box(v),
            BackgroundSize | BackgroundPosition | BackgroundRepeat => {
                matches!(v, Value::List(_)) || (*self == BackgroundSize && one_of("cover contain"))
            }
            BackgroundImage => {
                one_of("none")
                    || matches!(
                        v,
                        Value::Image(_)
                            | Value::Gradient { .. }
                            | Value::GradientWithCurrentColor { .. }
                    )
            }
            Transform => {
                one_of("none")
                    || matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v| matches!(v,Value::Translate(_) | Value::Rotate(_) | Value::Scale(_))))
            }
            BorderRadius | BorderWidth => {
                v.length(false) && !matches!(v, Value::Length(_, Unit::Percent))
            }
            Display => one_of("block inline flex grid none"),
            Position => one_of("static relative absolute"),
            BoxSizing => one_of("content-box border-box"),
            FlexDirection => one_of("row column row-reverse column-reverse"),
            FlexWrap => one_of("wrap nowrap wrap-reverse"),
            FlexGrow | FlexShrink => v.number().is_some_and(|n| n >= 0.),
            AlignItems => one_of("start end center stretch baseline flex-start flex-end"),
            AlignSelf => one_of("auto start end center stretch baseline flex-start flex-end"),
            JustifyContent => one_of(
                "start end flex-start flex-end center space-between space-around space-evenly",
            ),
            OverflowX | OverflowY => one_of("visible hidden clip auto scroll"),
            Opacity => matches!(v, Value::Number(_) | Value::Length(_, Unit::Percent)),
            BoxShadow => one_of("none") || v.outer_shadow().is_some(),
            Transition => {
                one_of("none")
                    || matches!(v, Value::List(parts) if
                parts.split(|v| *v == Value::Comma).all(valid_transition))
            }
            Color | BackgroundColor | BorderColor => v.is_color(),
            BorderStyle => one_of("solid none"),
            TextAlign => one_of("left right center start end"),
            WhiteSpace => one_of("normal nowrap"),
            FontFamily => {
                matches!(v,Value::List(xs) if !xs.is_empty() && xs.iter().all(|v|v.word().is_some()))
            }
            FontStyle => one_of("normal italic oblique"),
            TextOverflow => one_of("clip ellipsis"),
            FontWeight => {
                one_of("normal bold") || v.number().is_some_and(|n| (1. ..=1000.).contains(&n))
            }
            LineHeight => {
                one_of("normal") || v.length(false) || v.number().is_some_and(|n| n >= 0.)
            }
            ZIndex => one_of("auto") || v.number().is_some_and(|n| n.fract() == 0.),
            GridTemplateColumns | GridTemplateRows => {
                matches!(v,Value::List(tracks) if tracks.iter().all(|v|v.length(false) || matches!(v,Value::Length(n,Unit::Fr) if *n>=0.) || v.word()==Some("auto")))
            }
            _ => false,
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
            let parsed = Parser::new(&mut input).parse_entirely(self::values).ok()?;
            return self.expand(&parsed);
        }
        let props = self.longhands();
        let wide = matches!(values,[v] if matches!(v.word(),Some("inherit"|"initial"|"unset")));
        let zero = Value::Number(0.);
        let parts = if wide {
            vec![values[0].clone(); props.len()]
        } else {
            match self {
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
                BackgroundPosition => vec![background::position(values)?],
                BackgroundRepeat => vec![background::repeat(values)?],
                Transform if !matches!(values,[v] if v.word()==Some("none")) => {
                    vec![Value::List(values.to_vec())]
                }
                BoxShadow | Transition if values.len() > 1 => vec![Value::List(values.to_vec())],
                Margin | Padding | Inset => match values {
                    [a] => vec![a, a, a, a],
                    [a, b] => vec![a, b, a, b],
                    [a, b, c] => vec![a, b, c, b],
                    [a, b, c, d] => vec![a, b, c, d],
                    _ => return None,
                }
                .into_iter()
                .cloned()
                .collect(),
                Overflow | Gap => match values {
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
                Border => {
                    let mut parts = [None, None, None];
                    for v in values {
                        let i = props.iter().position(|p| p.accepts(v))?;
                        if parts[i].replace(v.clone()).is_some() {
                            return None;
                        }
                    }
                    vec![
                        parts[0].take().unwrap_or(Value::Length(3., Unit::Px)),
                        parts[1].take().unwrap_or(Value::Word("none".into())),
                        parts[2]
                            .take()
                            .unwrap_or(Value::Word("currentcolor".into())),
                    ]
                }
                GridTemplateColumns | GridTemplateRows if !values.is_empty() => {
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
fn values<'i>(p: &mut Parser<'i, '_>) -> Result<Vec<Value>, CssError<'i>> {
    let mut result = Vec::new();
    while !p.is_exhausted() {
        let state = p.state();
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
            Token::Function(f) if f.eq_ignore_ascii_case("calc") => p.parse_nested_block(|p| {
                let percent = p.expect_percentage()?;
                p.expect_whitespace()?;
                let sign = match p.next()? {
                    Token::Delim('+') => 1.,
                    Token::Delim('-') => -1.,
                    _ => return Err(p.new_custom_error("expected + or - in calc()")),
                };
                p.expect_whitespace()?;
                match p.next()? {
                    Token::Dimension { value, unit, .. }
                        if percent.is_finite()
                            && value.is_finite()
                            && unit.eq_ignore_ascii_case("px") =>
                    {
                        Ok(Value::Calc {
                            percent,
                            px: sign * value,
                        })
                    }
                    _ => Err(p.new_custom_error("expected a pixel length in calc()")),
                }
            })?,
            Token::Function(f) if !f.eq_ignore_ascii_case("var") => p.parse_nested_block(|p| {
                let args = values(p)?;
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
                let time = std::time::Duration::try_from_secs_f64(f64::from(milliseconds) / 1000.)
                    .map_err(|_| p.new_custom_error("invalid transition duration".to_string()))?;
                Value::Time(time)
            }
            Token::Dimension { value, unit, .. } if value.is_finite() => Value::Length(
                value,
                match unit.to_ascii_lowercase().as_str() {
                    "px" => Unit::Px,
                    "em" => Unit::Em,
                    "rem" => Unit::Rem,
                    "vw" => Unit::Vw,
                    "vh" => Unit::Vh,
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
                match values(p) {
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
