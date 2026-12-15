use cssparser::{
    CowRcStr, Delimiter, ParseError, Parser, ParserInput, SourceLocation, ToCss, Token,
};
use selectors::{
    attr::{AttrSelectorOperator, ParsedCaseSensitivity},
    parser::{self, Component, ParseRelative, SelectorList, SelectorParseErrorKind},
};
use silvan_schema::css::{
    Media, Property, PseudoElement, Rule, Selector, State, Stylesheet, Test, parse_declarations,
};
use std::{
    fmt,
    hash::{DefaultHasher, Hash, Hasher},
};

// Servo parses selector syntax and computes specificity. Only the supported operations enter the IR.
#[derive(Clone, Debug, Default, Eq, PartialEq, Hash)]
struct Atom(String);
impl From<&str> for Atom {
    fn from(s: &str) -> Self {
        Self(s.into())
    }
}
impl ToCss for Atom {
    fn to_css<W: fmt::Write>(&self, out: &mut W) -> fmt::Result {
        cssparser::serialize_identifier(&self.0, out)
    }
}
impl precomputed_hash::PrecomputedHash for Atom {
    fn precomputed_hash(&self) -> u32 {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        h.finish() as u32
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Grammar;
impl parser::SelectorImpl for Grammar {
    type ExtraMatchingData<'a> = ();
    type AttrValue = Atom;
    type Identifier = Atom;
    type LocalName = Atom;
    type NamespaceUrl = Atom;
    type NamespacePrefix = Atom;
    type BorrowedLocalName = Atom;
    type BorrowedNamespaceUrl = Atom;
    type NonTSPseudoClass = Pseudo;
    type PseudoElement = Element;
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Element(PseudoElement);
impl ToCss for Element {
    fn to_css<W: fmt::Write>(&self, w: &mut W) -> fmt::Result {
        w.write_str(match self.0 {
            PseudoElement::Placeholder => "::placeholder",
            PseudoElement::Selection => "::selection",
        })
    }
}
impl parser::PseudoElement for Element {
    type Impl = Grammar;
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Pseudo(State);
impl ToCss for Pseudo {
    fn to_css<W: fmt::Write>(&self, w: &mut W) -> fmt::Result {
        if self.0 == State::FocusWithin {
            return w.write_str(":focus-within");
        }
        if self.0 == State::FocusVisible {
            return w.write_str(":focus-visible");
        }
        write!(w, ":{}", format!("{:?}", self.0).to_ascii_lowercase())
    }
}
impl parser::NonTSPseudoClass for Pseudo {
    type Impl = Grammar;
    fn is_active_or_hover(&self) -> bool {
        matches!(self.0, State::Active | State::Hover)
    }
    fn is_user_action_state(&self) -> bool {
        self.is_active_or_hover()
            || matches!(
                self.0,
                State::Focus | State::FocusVisible | State::FocusWithin
            )
    }
}
impl<'i> parser::Parser<'i> for Grammar {
    type Impl = Self;
    type Error = SelectorParseErrorKind<'i>;
    fn parse_pseudo_element(
        &self,
        loc: SourceLocation,
        name: CowRcStr<'i>,
    ) -> Result<Element, parser::SelectorParseError<'i>> {
        Ok(Element(match name.to_ascii_lowercase().as_str() {
            "placeholder" => PseudoElement::Placeholder,
            "selection" => PseudoElement::Selection,
            _ => {
                return Err(loc.new_custom_error(
                    SelectorParseErrorKind::UnsupportedPseudoClassOrElement(name),
                ));
            }
        }))
    }
    fn parse_non_ts_pseudo_class(
        &self,
        loc: SourceLocation,
        name: CowRcStr<'i>,
    ) -> Result<Pseudo, parser::SelectorParseError<'i>> {
        Ok(Pseudo(match name.to_ascii_lowercase().as_str() {
            "hover" => State::Hover,
            "focus" => State::Focus,
            "focus-within" => State::FocusWithin,
            "focus-visible" => State::FocusVisible,
            "active" => State::Active,
            "checked" => State::Checked,
            "disabled" => State::Disabled,
            _ => {
                return Err(loc.new_custom_error(
                    SelectorParseErrorKind::UnsupportedPseudoClassOrElement(name),
                ));
            }
        }))
    }
}
type Error<'i> = ParseError<'i, String>;
fn selectors<'i>(p: &mut Parser<'i, '_>) -> Result<Vec<Selector>, Error<'i>> {
    p.skip_whitespace();
    let loc = p.current_source_location();
    let list = SelectorList::parse(&Grammar, p, ParseRelative::No).map_err(|e| {
        e.location
            .new_custom_error(format!("invalid selector: {:?}", e.kind))
    })?;
    use ParsedCaseSensitivity::{AsciiCaseInsensitiveIfInHtmlElementInHtmlDocument, CaseSensitive};
    use selectors::attr::ParsedAttrSelectorOperation as Operation;
    let mut compiled = Vec::with_capacity(list.len());
    for selector in list.slice() {
        let unsupported =
            || loc.new_custom_error(format!("unsupported selector {}", selector.to_css_string()));
        let mut parts = Vec::new();
        let mut pseudo = None;
        for component in selector.iter_raw_match_order() {
            let part = match component {
                Component::ExplicitUniversalType => continue,
                Component::LocalName(name) => Test::Tag(name.name.0.clone()),
                Component::ID(id) => Test::Id(id.0.clone()),
                Component::Class(class) => Test::Class(class.0.clone()),
                Component::AttributeInNoNamespaceExists { local_name, .. } => {
                    Test::Has(crate::html::control_attribute(&local_name.0).to_owned())
                }
                Component::AttributeInNoNamespace {
                    local_name,
                    operator: AttrSelectorOperator::Equal,
                    value,
                    case_sensitivity:
                        CaseSensitive | AsciiCaseInsensitiveIfInHtmlElementInHtmlDocument,
                } => Test::Equals(
                    crate::html::control_attribute(&local_name.0).to_owned(),
                    value.0.clone(),
                ),
                Component::AttributeOther(attr) if attr.namespace.is_none() => {
                    match &attr.operation {
                        Operation::Exists => {
                            Test::Has(crate::html::control_attribute(&attr.local_name.0).to_owned())
                        }
                        Operation::WithValue {
                            operator: AttrSelectorOperator::Equal,
                            value,
                            case_sensitivity:
                                CaseSensitive | AsciiCaseInsensitiveIfInHtmlElementInHtmlDocument,
                        } => Test::Equals(
                            crate::html::control_attribute(&attr.local_name.0).to_owned(),
                            value.0.clone(),
                        ),
                        _ => return Err(unsupported()),
                    }
                }
                Component::PseudoElement(Element(target)) => {
                    pseudo = Some(*target);
                    continue;
                }
                Component::Combinator(parser::Combinator::PseudoElement) => continue,
                Component::Root => Test::State(State::Root),
                Component::NonTSPseudoClass(Pseudo(state)) => Test::State(*state),
                Component::Combinator(parser::Combinator::NextSibling) => Test::Adjacent,
                Component::Combinator(parser::Combinator::Child) => Test::Child,
                Component::Combinator(parser::Combinator::Descendant) => Test::Descendant,
                _ => return Err(unsupported()),
            };
            parts.push(part);
        }
        compiled.push(Selector {
            pseudo,
            parts,
            specificity: selector.specificity(),
        });
    }
    Ok(compiled)
}
fn media<'i>(p: &mut Parser<'i, '_>) -> Result<Media, Error<'i>> {
    p.expect_parenthesis_block()?;
    p.parse_nested_block(|p| {
        let name = p.expect_ident_cloned()?;
        if name.eq_ignore_ascii_case("prefers-reduced-motion") {
            if p.is_exhausted() {
                return Ok(Media::PrefersReducedMotion(true));
            }
            p.expect_colon()?;
            return match p.expect_ident_cloned()?.to_ascii_lowercase().as_str() {
                "reduce" => Ok(Media::PrefersReducedMotion(true)),
                "no-preference" => Ok(Media::PrefersReducedMotion(false)),
                _ => Err(p.new_custom_error("expected reduce or no-preference")),
            };
        }
        p.expect_colon()?;
        if name.eq_ignore_ascii_case("prefers-color-scheme") {
            use silvan_schema::css::ColorScheme;
            return Ok(Media::PrefersColorScheme(
                match p.expect_ident_cloned()?.to_ascii_lowercase().as_str() {
                    "light" => ColorScheme::Light,
                    "dark" => ColorScheme::Dark,
                    _ => return Err(p.new_custom_error("expected light or dark")),
                },
            ));
        }
        let n = match p.next()? {
            Token::Dimension { value, unit, .. }
                if unit.eq_ignore_ascii_case("px") && value.is_finite() && *value >= 0. =>
            {
                *value
            }
            Token::Number { value: 0., .. } => 0.,
            _ => return Err(p.new_custom_error("expected viewport length in px")),
        };
        Ok(match name.to_ascii_lowercase().as_str() {
            "min-width" => Media::MinWidth(n),
            "max-width" => Media::MaxWidth(n),
            "min-height" => Media::MinHeight(n),
            "max-height" => Media::MaxHeight(n),
            _ => return Err(p.new_custom_error(format!("unsupported media feature {name}"))),
        })
    })
}
fn rules<'i>(
    p: &mut Parser<'i, '_>,
    conditions: &[Media],
    out: &mut Vec<Rule>,
) -> Result<(), Error<'i>> {
    while !p.is_exhausted() {
        let at = p.try_parse(|p| match p.next()? {
            Token::AtKeyword(name) => Ok(name.clone()),
            _ => Err(p.new_basic_unexpected_token_error(Token::Delim('@'))),
        });
        if let Ok(name) = at {
            if !name.eq_ignore_ascii_case("media") {
                return Err(p.new_custom_error(format!("unsupported at-rule @{name}")));
            }
            let mut limits = conditions.to_vec();
            limits.push(media(p)?);
            while p.try_parse(|p| p.expect_ident_matching("and")).is_ok() {
                limits.push(media(p)?);
            }
            p.expect_curly_bracket_block()?;
            p.parse_nested_block(|p| rules(p, &limits, out))?;
        } else {
            let selectors = p.parse_until_before(Delimiter::CurlyBracketBlock, selectors)?;
            p.expect_curly_bracket_block()?;
            let declarations = p.parse_nested_block(|p| {
                let start = p.current_source_location();
                let mut declarations = parse_declarations(p)?;
                for d in &mut declarations {
                    if d.property == Property::Background
                        && selectors
                            .iter()
                            .all(|s| s.pseudo == Some(PseudoElement::Selection))
                    {
                        if !d
                            .value
                            .iter()
                            .any(|v| matches!(v, silvan_schema::css::Value::Var(..)))
                            && Property::BackgroundColor.expand(&d.value).is_none()
                        {
                            return Err(start.new_custom_error(
                                "selection requires a solid background".to_string(),
                            ));
                        }
                        d.property = Property::BackgroundColor;
                    }
                    for s in &selectors {
                        if let Some(target) = s.pseudo
                            && d.property != Property::Color
                            && !(target == PseudoElement::Selection
                                && d.property == Property::BackgroundColor)
                        {
                            return Err(start.new_custom_error(format!(
                                "unsupported {:?} on {:?}",
                                d.property, target
                            )));
                        }
                    }
                }
                Ok(declarations)
            })?;
            out.push(Rule {
                selectors,
                declarations,
                media: conditions.to_vec(),
            });
        }
    }
    Ok(())
}
pub fn compile_css(source: &str) -> Result<Stylesheet, silvan_schema::error::CssDiagnostic> {
    silvan_schema::profile::Counter::StylesheetsCompiled.add(1);
    let mut sheet = Stylesheet::default();
    rules(
        &mut Parser::new(&mut ParserInput::new(source)),
        &[],
        &mut sheet.rules,
    )
    .map_err(|error| silvan_schema::error::CssDiagnostic {
        line: error.location.line + 1,
        column: error.location.column,
        message: error.kind.to_string(),
    })?;
    Ok(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_diagnostics_identify_the_source_line() {
        for css in [
            "p ~ p {color:red}",
            "div:has(p) {color:red}",
            "[kind^=x] {color:red}",
            "p {float:left}",
            "p {display:table}",
            "p {width:calc(1px + 2)}",
            "p {width:calc(50%+ 2px)}",
            "p {width:calc(50% - 1s)}",
            "p {width:calc(50% * 2px)}",
            "p {height:clamp(20%, 2px)}",
            "p {padding:min(50%, auto)}",
            "p {box-shadow:inset 1px 2px inset red}",
            "p {box-shadow:0 0 -1px red}",
            "p {box-shadow:0 2px red, none}",
            "p {transition:width 1s}",
            "p {transition:transform 1s 1s 2s}",
            "p {transition:color 20ms,}",
            "@media print {p {color:blue}}",
            "@supports (display:grid) {}",
            "p {padding:-1px}",
            "p {grid-template-columns:1fr -2fr}",
        ] {
            let error = compile_css(&format!("/* heading */\n{css}")).unwrap_err();
            assert_eq!(error.line, 2, "{css}: {error}");
        }
    }
    #[test]
    fn groups_comments_and_attribute_strings_compile_to_typed_rules() {
        let sheet = compile_css(
            r#"* > .note, [kind="a;b"] {
                /* semantic color */ color: #1234;
                margin: 2px 1em !important;
            }"#,
        )
        .unwrap();
        let r = &sheet.rules[0];
        assert_eq!(r.selectors.len(), 2);
        assert_eq!(
            r.declarations[0].value[0].color(),
            Some(silvan_schema::Color([17, 34, 51, 68]))
        );
        assert!(r.declarations[1].important);
    }
}
