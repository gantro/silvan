//! Immutable, host-compiled descriptions. All indices are local to one template.

use std::ops::Range;

/// Recognize native input keywords and the HTML types that use the text
/// fallback. Keep the declared spelling in the template and document.
pub fn input_type_keyword(value: &str) -> Option<&'static str> {
    if value.is_empty() {
        return Some("text");
    }
    [
        "text",
        "password",
        "checkbox",
        "radio",
        "range",
        "button",
        "hidden",
        "email",
        "search",
        "url",
        "tel",
        "number",
        "date",
        "datetime-local",
        "time",
        "month",
        "week",
        "color",
        "file",
        "image",
        "reset",
        "submit",
    ]
    .into_iter()
    .find(|kind| value.eq_ignore_ascii_case(kind))
}

#[derive(Debug)]
pub struct DomTemplate {
    pub strings: &'static [&'static str],
    pub nodes: &'static [TemplateNode],
    pub attributes: &'static [TemplateAttribute],
    pub inline_styles: &'static [InlineStyle],
    pub slots: &'static [TemplateSlot],
}

#[derive(Debug)]
pub struct InlineStyle {
    pub node: usize,
    pub declarations: fn() -> &'static [crate::css::Declaration],
}

#[derive(Debug)]
pub struct TemplateNode {
    pub kind: TemplateKind,
    pub parent: Option<usize>,
    pub first_child: Option<usize>,
    pub next_sibling: Option<usize>,
    pub attributes: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    Element(usize),
    Literal(usize),
    BoundText,
    Fragment,
}

#[derive(Debug)]
pub struct TemplateAttribute {
    pub name: usize,
    pub value: usize,
}

#[derive(Debug)]
pub struct TemplateSlot {
    pub node: usize,
    pub kind: SlotKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Text,
    Attribute(usize),
    Click,
    Event(usize),
    Conditional,
    Keyed,
}
