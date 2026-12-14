use std::collections::{HashMap, HashSet};

use silvan_schema::template::{
    SlotKind, TemplateAttribute, TemplateKind, TemplateNode, TemplateSlot,
};
use syn::{
    Block, Expr, ExprBlock, Ident, LitStr, Pat, Result, Stmt, Token,
    ext::IdentExt,
    parse::{Parse, ParseStream},
};

/// Owned host-side form of a static template, with one Rust expression per slot.
#[derive(Default)]
pub struct Html {
    pub strings: Vec<String>,
    pub nodes: Vec<TemplateNode>,
    pub attributes: Vec<TemplateAttribute>,
    pub inline_styles: Vec<(usize, Vec<silvan_schema::css::Declaration>)>,
    pub slots: Vec<TemplateSlot>,
    pub expressions: Vec<SlotExpression>,
}

pub enum SlotExpression {
    Value(Expr),
    Click(Expr),
    Event(Expr),
    Conditional { condition: Expr, body: Block },
    Keyed { key: Pat, keys: Expr, body: Block },
}

#[derive(Default)]
struct Builder {
    html: Html,
    strings: HashMap<String, usize>,
}

mod file;
pub use file::compile_html_file;

mod keyword {
    syn::custom_keyword!(child);
}

// Keep the same keys for literal attributes, dynamic slots (including the
// boolean macro path), duplicate detection and CSS attribute selectors.
pub(super) fn control_attribute(name: &str) -> &str {
    [
        "type",
        "disabled",
        "readonly",
        "checked",
        "selected",
        "maxlength",
    ]
    .into_iter()
    .find(|key| key.eq_ignore_ascii_case(name))
    .unwrap_or(name)
}

fn attribute_name<'a>(
    key: &'a str,
    seen: &mut HashSet<String>,
) -> std::result::Result<&'a str, String> {
    let name = control_attribute(key);
    if !seen.insert(name.to_owned()) {
        return Err(format!("duplicate attribute `{name}`"));
    }
    if key.eq_ignore_ascii_case("read-only") || key.eq_ignore_ascii_case("read_only") {
        return Err(format!("unsupported attribute `{key}`, use `readonly`"));
    }
    Ok(name)
}

fn supported_event(key: &str) -> bool {
    matches!(
        key,
        "on:click"
            | "on:input"
            | "on:beforeinput"
            | "on:change"
            | "on:focus"
            | "on:blur"
            | "on:keydown"
            | "on:keyup"
            | "on:pointerdown"
            | "on:pointerup"
            | "on:pointermove"
            | "on:pointercancel"
            | "on:wheel"
            | "on:auxdown"
            | "on:auxmove"
            | "on:auxup"
            | "on:auxcancel"
            | "on:cancel"
            | "on:close"
            | "on:compositionstart"
            | "on:compositionupdate"
            | "on:compositionend"
    )
}

impl Parse for Html {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut builder = Builder::default();
        builder.element(input, None)?;
        if !input.is_empty() {
            return Err(input.error("html! expects one root element"));
        }
        Ok(builder.html)
    }
}

fn name(input: ParseStream) -> Result<String> {
    let mut name = input.call(Ident::parse_any)?.to_string();
    while input.peek(Token![-]) {
        input.parse::<Token![-]>()?;
        name.push('-');
        name.push_str(&input.call(Ident::parse_any)?.to_string());
    }
    Ok(name)
}

fn expression(input: ParseStream) -> Result<Expr> {
    Ok(block_expression(input.parse()?))
}

fn block_expression(block: Block) -> Expr {
    if let [Stmt::Expr(expr, None)] = block.stmts.as_slice() {
        return expr.clone();
    }
    Expr::Block(ExprBlock {
        attrs: Vec::new(),
        label: None,
        block,
    })
}

fn child_expression(input: ParseStream) -> Result<Expr> {
    if !input.peek(syn::token::Brace) {
        return Err(input.error("expected `child { view }`"));
    }
    let block: Block = input.parse()?;
    match block.stmts.as_slice() {
        [] => Err(syn::Error::new_spanned(
            block,
            "expected a View in `child { view }`",
        )),
        // syn parses a bare html! { ... } as a statement. Emit it as the
        // argument itself so Rust 1.95 doesn't flag the slot's braces.
        [Stmt::Macro(m)] if m.semi_token.is_none() => Ok(Expr::Macro(syn::ExprMacro {
            attrs: m.attrs.clone(),
            mac: m.mac.clone(),
        })),
        _ => Ok(block_expression(block)),
    }
}

impl Builder {
    fn intern(&mut self, value: String) -> usize {
        *self.strings.entry(value.clone()).or_insert_with(|| {
            let id = self.html.strings.len();
            self.html.strings.push(value);
            id
        })
    }

    fn node(&mut self, kind: TemplateKind, parent: Option<usize>) -> usize {
        let index = self.html.nodes.len();
        self.html.nodes.push(TemplateNode {
            kind,
            parent,
            first_child: None,
            next_sibling: None,
            attributes: 0..0,
        });
        index
    }

    fn slot(&mut self, node: usize, kind: SlotKind, expr: SlotExpression) {
        self.html.slots.push(TemplateSlot { node, kind });
        self.html.expressions.push(expr);
    }

    fn event_slot(
        &mut self,
        node: usize,
        key: &str,
        expr: Expr,
    ) -> std::result::Result<(), String> {
        if !supported_event(key) {
            return Err(format!("unsupported event binding `{key}`"));
        }
        if key == "on:click" {
            self.slot(node, SlotKind::Click, SlotExpression::Click(expr));
        } else {
            let event = self.intern(key[3..].to_owned());
            self.slot(node, SlotKind::Event(event), SlotExpression::Event(expr));
        }
        Ok(())
    }

    fn literal_attribute(
        &mut self,
        node: usize,
        name: usize,
        value: String,
    ) -> std::result::Result<(), String> {
        if self.html.strings[name] == "type"
            && let TemplateKind::Element(tag) = self.html.nodes[node].kind
            && self.html.strings[tag] == "input"
            && silvan_schema::template::input_type_keyword(&value).is_none()
        {
            return Err(format!(
                "unknown input type `{value}`, check its spelling or use `text`"
            ));
        }
        if self.html.strings[name] == "style" {
            self.html
                .inline_styles
                .push((node, silvan_schema::css::inline_style(&value)?));
        }
        let value = self.intern(value);
        self.html.attributes.push(TemplateAttribute { name, value });
        Ok(())
    }

    fn text_slot(&mut self, parent: usize, expr: Expr) -> usize {
        let node = self.node(TemplateKind::BoundText, Some(parent));
        self.slot(node, SlotKind::Text, SlotExpression::Value(expr));
        node
    }

    fn child_slot(&mut self, parent: usize, expr: Expr) -> usize {
        // Share the zero-or-one child fragment with `if`. A value supplies
        // its single view directly, without a predicate or a remount factory.
        let node = self.node(TemplateKind::Fragment, Some(parent));
        self.slot(node, SlotKind::Conditional, SlotExpression::Value(expr));
        node
    }

    fn link_child(&mut self, parent: usize, previous: &mut Option<usize>, child: usize) {
        if let Some(prev) = previous.replace(child) {
            self.html.nodes[prev].next_sibling = Some(child);
        } else {
            self.html.nodes[parent].first_child = Some(child);
        }
    }

    fn children_slot(&mut self, input: ParseStream, parent: usize) -> Result<usize> {
        let node = self.node(TemplateKind::Fragment, Some(parent));
        if input.peek(Token![if]) {
            input.parse::<Token![if]>()?;
            let condition = input.call(Expr::parse_without_eager_brace)?;
            self.slot(
                node,
                SlotKind::Conditional,
                SlotExpression::Conditional {
                    condition,
                    body: input.parse()?,
                },
            );
        } else {
            input.parse::<Token![for]>()?;
            let key = input.call(Pat::parse_single)?;
            input.parse::<Token![in]>()?;
            let keys = input.call(Expr::parse_without_eager_brace)?;
            self.slot(
                node,
                SlotKind::Keyed,
                SlotExpression::Keyed {
                    key,
                    keys,
                    body: input.parse()?,
                },
            );
        }
        Ok(node)
    }

    fn element(&mut self, input: ParseStream, parent: Option<usize>) -> Result<usize> {
        input.parse::<Token![<]>()?;
        let opening = input.span();
        let tag = name(input)?;
        let tag_id = self.intern(tag.clone());
        let node = self.node(TemplateKind::Element(tag_id), parent);
        let start = self.html.attributes.len();
        let mut seen = HashSet::new();
        while !input.peek(Token![>]) && !input.peek(Token![/]) {
            let span = input.span();
            let mut key = name(input)?;
            let event = input.peek(Token![:]);
            if event {
                input.parse::<Token![:]>()?;
                key.push(':');
                key.push_str(&name(input)?);
            }
            let key = attribute_name(&key, &mut seen).map_err(|e| syn::Error::new(span, e))?;
            input.parse::<Token![=]>()?;
            if event {
                self.event_slot(node, key, expression(input)?)
                    .map_err(|e| syn::Error::new(span, e))?;
            } else {
                let name = self.intern(key.to_owned());
                if input.peek(LitStr) {
                    let literal = input.parse::<LitStr>()?;
                    self.literal_attribute(node, name, literal.value())
                        .map_err(|e| syn::Error::new(literal.span(), e))?;
                } else if input.peek(syn::token::Brace) {
                    self.slot(
                        node,
                        SlotKind::Attribute(name),
                        SlotExpression::Value(expression(input)?),
                    );
                } else {
                    return Err(
                        input.error("expected a quoted attribute or a braced Rust expression")
                    );
                }
            }
        }
        self.html.nodes[node].attributes = start..self.html.attributes.len();
        if input.peek(Token![/]) {
            input.parse::<Token![/]>()?;
            input.parse::<Token![>]>()?;
            return Ok(node);
        }
        input.parse::<Token![>]>()?;
        let mut previous: Option<usize> = None;
        while !(input.peek(Token![<]) && input.peek2(Token![/])) {
            let child = if input.is_empty() {
                return Err(syn::Error::new(
                    opening,
                    format!("missing closing tag </{tag}>"),
                ));
            } else if input.peek(Token![<]) {
                self.element(input, Some(node))?
            } else if input.peek(LitStr) {
                let text = self.intern(input.parse::<LitStr>()?.value());
                self.node(TemplateKind::Literal(text), Some(node))
            } else if input.peek(syn::token::Brace) {
                self.text_slot(node, expression(input)?)
            } else if input.peek(keyword::child) {
                input.parse::<keyword::child>()?;
                self.child_slot(node, child_expression(input)?)
            } else if input.peek(Token![if]) || input.peek(Token![for]) {
                self.children_slot(input, node)?
            } else {
                return Err(input.error(
                    "expected an element, quoted text, a braced text binding, child, if, or for",
                ));
            };
            self.link_child(node, &mut previous, child);
        }
        input.parse::<Token![<]>()?;
        input.parse::<Token![/]>()?;
        let closing = input.span();
        let end = name(input)?;
        if end != tag {
            return Err(syn::Error::new(
                closing,
                format!("expected </{tag}>, found </{end}>"),
            ));
        }
        input.parse::<Token![>]>()?;
        Ok(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_preorder_links_strings_attributes_and_typed_slots() {
        let html = syn::parse_str::<Html>(
            r#"<div class="counter">
                <span>{move || count.get()}</span>
                <button title={label} on:click={handler}>"Increment"</button>
                <span/>
            </div>"#,
        )
        .unwrap();
        assert_eq!(html.nodes.len(), 6);
        assert_eq!(html.nodes[0].first_child, Some(1));
        assert_eq!(html.nodes[1].next_sibling, Some(3));
        assert_eq!(html.nodes[3].next_sibling, Some(5));
        assert_eq!(html.nodes[2].parent, Some(1));
        assert_eq!(html.nodes[0].attributes, 0..1);
        assert_eq!(
            html.strings.iter().filter(|s| s.as_str() == "span").count(),
            1
        );
        assert_eq!(html.slots[0].kind, SlotKind::Text);
        assert!(matches!(html.slots[1].kind, SlotKind::Attribute(_)));
        assert_eq!(html.slots[2].kind, SlotKind::Click);
    }

    #[test]
    fn wheel_bindings_share_the_event_slot_and_locate_misspellings() {
        let bindings = [("handler".into(), syn::parse_quote!(handler))].into();
        for html in [
            syn::parse_str::<Html>("<canvas on:wheel={handler}/>").unwrap(),
            compile_html_file(r#"<canvas on-wheel="{handler}"/>"#, &bindings).unwrap(),
        ] {
            let SlotKind::Event(i) = html.slots[0].kind else {
                panic!()
            };
            assert_eq!(html.strings[i], "wheel");
        }
        let error = compile_html_file("<canvas\n  on-whell=\"{handler}\"/>", &bindings)
            .err()
            .unwrap();
        assert_eq!(error, "2:3: unsupported event binding `on:whell`");
    }

    #[test]
    fn child_views_share_a_fragment_slot_and_keep_text_separators() {
        let bindings = [
            ("panel".into(), syn::parse_quote!(panel())),
            ("child".into(), syn::parse_quote!(label)),
        ]
        .into();
        for html in [
            syn::parse_str::<Html>(r#"<main>" " child { panel() } " "<p>{label}</p></main>"#)
                .unwrap(),
            compile_html_file("<main> {child:panel} <p>{child}</p></main>", &bindings).unwrap(),
        ] {
            let [panel, text] = html.slots.as_slice() else {
                panic!("expected child and text")
            };
            assert_eq!(panel.node, 2);
            assert_eq!(panel.kind, SlotKind::Conditional);
            assert!(matches!(
                html.expressions[0],
                SlotExpression::Value(Expr::Call(_))
            ));
            assert!(matches!(html.nodes[2].kind, TemplateKind::Fragment));
            assert_eq!(html.nodes[2].parent, Some(0));
            let children =
                std::iter::successors(html.nodes[0].first_child, |&i| html.nodes[i].next_sibling);
            assert!(children.eq([1, 2, 3, 4]));
            for i in [1, 3] {
                assert!(
                    matches!(html.nodes[i].kind, TemplateKind::Literal(k) if html.strings[k] == " ")
                );
            }
            assert_eq!(text.kind, SlotKind::Text);
        }
    }

    #[test]
    fn child_slot_errors_locate_the_bad_or_missing_file_binding() {
        for (source, expected) in [
            ("<main>\n  {child:}</main>", "expected '{child:name}'"),
            ("<main>\n  {child:panel</main>", "expected '{child:name}'"),
            (
                "<main>\r\n  {child:panel}</main>",
                "unknown template binding 'panel'",
            ),
            (
                "<main\n  title=\"{child:panel}\"/>",
                "child slots belong between element tags",
            ),
        ] {
            let error = compile_html_file(source, &Default::default())
                .err()
                .unwrap();
            assert_eq!(error, format!("2:3: {expected}"));
        }
    }

    #[test]
    fn rejects_invalid_markup_at_compile_time() {
        for (source, message) in [
            ("<main>child panel()</main>", "expected `child { view }`"),
            ("<main>child {}</main>", "expected a View"),
            ("<div><b/></span>", "expected </div>"),
            ("<div>", "missing closing tag"),
            ("<p>hello</p>", "quoted text"),
            (r#"<x a="1" a="2"/>"#, "duplicate attribute"),
            (
                r#"<input type="text" TYPE={kind}/>"#,
                "duplicate attribute `type`",
            ),
            (
                r#"<input Checked={flag} checked=""/>"#,
                "duplicate attribute `checked`",
            ),
            (r#"<input read-only=""/>"#, "use `readonly`"),
            (r#"<input Type="pasword"/>"#, "unknown input type `pasword`"),
            (
                "<x on:whell={handler}/>",
                "unsupported event binding `on:whell`",
            ),
            ("<x/><y/>", "one root"),
        ] {
            assert!(
                syn::parse_str::<Html>(source)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains(message),
                "{source}"
            );
        }
    }

    #[test]
    fn file_separators_survive_compilation_at_their_original_positions() {
        let html = compile_html_file(
            include_str!("../tests/fixtures/inline_separators.html"),
            &[("word".into(), syn::parse_quote!(word))].into(),
        )
        .unwrap();
        let children = |id: usize| {
            std::iter::successors(html.nodes[id].first_child, |&i| html.nodes[i].next_sibling)
                .map(|i| match html.nodes[i].kind {
                    TemplateKind::Element(k) | TemplateKind::Literal(k) => html.strings[k].as_str(),
                    TemplateKind::BoundText => "{word}",
                    TemplateKind::Fragment => unreachable!(),
                })
                .collect::<Vec<_>>()
        };
        let paragraphs: Vec<_> = html
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                matches!(n.kind, TemplateKind::Element(k) if html.strings[k]=="p").then_some(i)
            })
            .collect();
        assert_eq!(children(paragraphs[0]), ["span", " ", "em"]);
        assert_eq!(
            children(paragraphs[1]),
            ["span", " ", "{word}", " ", "span"]
        );
        assert_eq!(children(paragraphs[2]), ["span", "span"]);
        assert_eq!(children(paragraphs[3]), ["span", "\u{a0}", "span"]);
    }
}
