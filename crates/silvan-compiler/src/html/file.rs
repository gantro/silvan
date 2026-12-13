use super::{Builder, Html, SlotExpression, SlotKind, TemplateKind};
use std::collections::BTreeMap;
use syn::Expr;

/// Compile a well-formed, single-root HTML asset. Named slots carry Rust
/// expressions parsed at the invocation, preserving their spans and hygiene.
pub fn compile_html_file(source: &str, bindings: &BTreeMap<String, Expr>) -> Result<Html, String> {
    let doc = roxmltree::Document::parse(source).map_err(|e| format!("{}: {e}", e.pos()))?;
    let mut compiler = FileTemplate {
        builder: Builder::default(),
        bindings,
        used: Default::default(),
    };
    let root = doc.root_element();
    compiler.element(root, None)?;
    if let Some(unused) = bindings.keys().find(|name| !compiler.used.contains(*name)) {
        return Err(format!(
            "{}: unused template binding '{unused}'",
            doc.text_pos_at(root.range().start)
        ));
    }
    Ok(compiler.builder.html)
}

struct FileTemplate<'a> {
    builder: Builder,
    bindings: &'a BTreeMap<String, Expr>,
    used: std::collections::HashSet<String>,
}

impl FileTemplate<'_> {
    fn literal(&mut self, parent: usize, previous: &mut Option<usize>, text: &str) {
        if !text.is_empty() {
            let key = self.builder.intern(text.to_owned());
            let node = self.builder.node(TemplateKind::Literal(key), Some(parent));
            self.builder.link_child(parent, previous, node);
        }
    }
    fn binding(&mut self, value: &str, pos: roxmltree::TextPos) -> Result<Option<Expr>, String> {
        let value = value.trim();
        let Some(name) = value.strip_prefix('{') else {
            return Ok(None);
        };
        let name = name
            .strip_suffix('}')
            .ok_or_else(|| format!("{pos}: expected '{{name}}'"))?
            .trim();
        let expr = self
            .bindings
            .get(name)
            .ok_or_else(|| format!("{pos}: unknown template binding '{name}'"))?;
        self.used.insert(name.to_owned());
        Ok(Some(expr.clone()))
    }

    fn element(
        &mut self,
        element: roxmltree::Node<'_, '_>,
        parent: Option<usize>,
    ) -> Result<usize, String> {
        let tag = self.builder.intern(element.tag_name().name().to_owned());
        let index = self.builder.node(TemplateKind::Element(tag), parent);
        let start = self.builder.html.attributes.len();
        let mut seen = Default::default();
        for attr in element.attributes() {
            let pos = element.document().text_pos_at(attr.range().start);
            let name = attr.name();
            let value = attr.value();
            if attr.namespace().is_some() {
                return Err(format!("{pos}: unsupported namespaced attribute '{name}'"));
            }
            let name = super::attribute_name(name, &mut seen).map_err(|e| format!("{pos}: {e}"))?;
            let binding = self.binding(value, pos)?;
            if let Some(event) = name.strip_prefix("on-") {
                let expr = binding
                    .ok_or_else(|| format!("{pos}: expected an event binding '{{name}}'"))?;
                self.builder
                    .event_slot(index, &format!("on:{event}"), expr)
                    .map_err(|e| format!("{pos}: {e}"))?;
            } else {
                let key = self.builder.intern(name.to_owned());
                if let Some(expr) = binding {
                    self.builder
                        .slot(index, SlotKind::Attribute(key), SlotExpression::Value(expr));
                } else {
                    self.builder
                        .literal_attribute(index, key, value.to_owned())
                        .map_err(|e| format!("{pos}: {e}"))?;
                }
            }
        }
        self.builder.html.nodes[index].attributes = start..self.builder.html.attributes.len();
        let mut previous: Option<usize> = None;
        for child in element.children() {
            if child.is_element() {
                let node = self.element(child, Some(index))?;
                self.builder.link_child(index, &mut previous, node);
            } else if let Some(text) = child.text().filter(|_| child.is_text()) {
                let pos = element.document().text_pos_at(child.range().start);
                if let Some(expr) = self.binding(text, pos)? {
                    let start = text.len() - text.trim_start().len();
                    self.literal(index, &mut previous, &text[..start]);
                    let node = self.builder.text_slot(index, expr);
                    self.builder.link_child(index, &mut previous, node);
                    self.literal(index, &mut previous, &text[text.trim_end().len()..]);
                } else {
                    self.literal(index, &mut previous, text);
                }
            }
        }
        Ok(index)
    }
}
