//! Immutable, host-compiled descriptions. All indices are local to one template.

use std::ops::Range;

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
