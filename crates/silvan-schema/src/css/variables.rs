use super::{CssError, Parser, Token, Value};

pub(super) fn custom<'i>(p: &mut Parser<'i, '_>) -> Result<Vec<Value>, CssError<'i>> {
    let state = p.state();
    if let Ok(name) = p.expect_ident_cloned() {
        let word = name.to_ascii_lowercase();
        if matches!(word.as_str(), "initial" | "inherit" | "unset")
            && (p.is_exhausted() || p.try_parse(|p| p.expect_delim('!')).is_ok())
        {
            p.reset(&state);
            p.expect_ident()?;
            return Ok(vec![Value::Word(word)]);
        }
    }
    p.reset(&state);
    segments(p, true)
}

// Keep the source between substitutions intact, including whitespace required by calc().
// Each var() becomes a splice between tokens, never a textual concatenation into a token.
pub(super) fn segments<'i>(p: &mut Parser<'i, '_>, top: bool) -> Result<Vec<Value>, CssError<'i>> {
    let mut result = Vec::new();
    let mut raw = String::new();
    loop {
        let state = p.state();
        let Ok(token) = p.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        if top && token == Token::Delim('!') {
            p.reset(&state);
            break;
        }
        if token.is_parse_error() {
            return Err(p.new_custom_error("invalid CSS token"));
        }
        if matches!(&token, Token::Function(f) if f.eq_ignore_ascii_case("var")) {
            if !raw.is_empty() {
                result.push(Value::Tokens(std::mem::take(&mut raw)));
            }
            result.push(p.parse_nested_block(|p| {
                let name = p.expect_ident_cloned()?;
                if !name.starts_with("--") || name.len() == 2 {
                    return Err(p.new_custom_error("expected custom property name"));
                }
                let fallback = if p.try_parse(|p| p.expect_comma()).is_ok() {
                    Some(segments(p, false)?)
                } else {
                    None
                };
                Ok(Value::Var(name.to_string(), fallback))
            })?);
        } else {
            raw.push_str(p.slice_from(state.position()));
            let closing = match token {
                Token::Function(_) | Token::ParenthesisBlock => ')',
                Token::SquareBracketBlock => ']',
                Token::CurlyBracketBlock => '}',
                _ => continue,
            };
            let nested = p.parse_nested_block(|p| segments(p, false))?;
            for v in nested {
                if let Value::Tokens(text) = v {
                    raw.push_str(&text);
                } else {
                    if !raw.is_empty() {
                        result.push(Value::Tokens(std::mem::take(&mut raw)));
                    }
                    result.push(v);
                }
            }
            raw.push(closing);
        }
    }
    if !raw.is_empty() {
        result.push(Value::Tokens(raw));
    }
    Ok(result)
}
