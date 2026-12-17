use crate::{Document, Node};
use silvan_schema::{Color, NodeId, css::*};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Interaction {
    pub hovered: Option<NodeId>,
    pub active: Option<NodeId>,
    pub focused: Option<NodeId>,
}

// User action pseudo-classes propagate up to and including a top-layer
// element. Ordinary DOM combinators continue to use the full ancestry.
fn action_path(
    doc: &Document,
    target: Option<NodeId>,
    top_layer: [Option<NodeId>; 2],
) -> impl Iterator<Item = NodeId> {
    std::iter::successors(target, move |&id| {
        if top_layer.contains(&Some(id)) || doc.node(id)?.attribute("popover").is_some() {
            return None;
        }
        doc.node(id)?.parent()
    })
}

pub(crate) fn labeled_target(
    doc: &Document,
    root: NodeId,
    target: Option<NodeId>,
    top_layer: [Option<NodeId>; 2],
) -> Option<NodeId> {
    let label = action_path(doc, target, top_layer)
        .find(|&id| doc.node(id).and_then(Node::tag) == Some("label"))?;
    doc.labeled_control(root, label)
}

fn parent(doc: &Document, id: NodeId) -> Option<NodeId> {
    let mut up = doc.node(id)?.parent()?;
    while doc.node(up)?.is_fragment() {
        up = doc.node(up)?.parent()?;
    }
    Some(up)
}
pub(crate) fn disabled_control(doc: &Document, id: NodeId) -> bool {
    let Some(n) = doc.node(id) else {
        return false;
    };
    match n.tag() {
        Some("option") => {
            return n.attribute("disabled").is_some()
                || parent(doc, id).and_then(|p| doc.node(p)).is_some_and(|g| {
                    g.tag() == Some("optgroup") && g.attribute("disabled").is_some()
                });
        }
        Some("optgroup") => return n.attribute("disabled").is_some(),
        Some("button" | "input" | "textarea" | "select" | "fieldset") => {}
        _ => return false,
    }
    if n.attribute("disabled").is_some() {
        return true;
    }
    let mut child = id;
    while let Some(p) = parent(doc, child) {
        let field = doc.node(p).unwrap();
        if field.tag() == Some("fieldset") && field.attribute("disabled").is_some() {
            // Only controls in the first legend child are exempt. Avoid
            // walking an entire disabled subtree for every descendant.
            if doc.node(child).and_then(Node::tag) != Some("legend") {
                return true;
            }
            let mut sibling = child;
            while let Some(prev) = previous_element(doc, sibling) {
                if doc.node(prev).and_then(Node::tag) == Some("legend") {
                    return true;
                }
                sibling = prev;
            }
        }
        child = p;
    }
    false
}
fn previous_element(doc: &Document, mut id: NodeId) -> Option<NodeId> {
    fn last(doc: &Document, id: NodeId) -> Option<NodeId> {
        let n = doc.node(id)?;
        if n.is_fragment() {
            n.children().iter().rev().find_map(|&c| last(doc, c))
        } else {
            n.tag().map(|_| id)
        }
    }
    loop {
        let parent = doc.node(id)?.parent()?;
        let node = doc.node(parent)?;
        let index = node.children().iter().position(|&c| c == id)?;
        if let Some(prev) = node.children()[..index]
            .iter()
            .rev()
            .find_map(|&c| last(doc, c))
        {
            return Some(prev);
        }
        if !node.is_fragment() {
            return None;
        }
        id = parent;
    }
}
fn matches(doc: &Document, id: NodeId, tests: &[Test], env: StyleEnv) -> bool {
    let state = env.interaction;
    let Some(node) = doc.node(id) else {
        return false;
    };
    if node.tag().is_none() {
        return false;
    }
    for (i, test) in tests.iter().enumerate() {
        let ok = match test {
            Test::Tag(s) => node.tag() == Some(s),
            Test::Id(s) => node.attribute("id") == Some(s),
            Test::Has(s) => node.attribute(s).is_some(),
            Test::Equals(n, s) if n == "type" && node.tag() == Some("input") => node
                .attribute(n)
                .is_some_and(|kind| kind.eq_ignore_ascii_case(s)),
            Test::Equals(n, s) => node.attribute(n) == Some(s),
            Test::Class(s) => node
                .attribute("class")
                .is_some_and(|v| v.split_ascii_whitespace().any(|c| c == s)),
            Test::State(s) => match s {
                State::Hover => {
                    env.hovered_control == Some(id)
                        || action_path(doc, state.hovered, env.top_layer).any(|n| n == id)
                }
                State::Active => {
                    env.active_control == Some(id)
                        || action_path(doc, state.active, env.top_layer).any(|n| n == id)
                }
                State::FocusVisible => {
                    state.focused == Some(id)
                        && (env.keyboard_focus || node.supports_keyboard_entry())
                }
                State::Focus => state.focused == Some(id),
                State::Root => parent(doc, id).is_none(),
                State::FocusWithin => {
                    action_path(doc, state.focused, env.top_layer).any(|n| n == id)
                }
                State::Disabled => disabled_control(doc, id),
                State::Checked => match node.tag() {
                    Some("input") => doc.is_checked(id),
                    Some("option") => env
                        .selected
                        .map_or_else(|| doc.is_selected(id), |o| o == id),
                    _ => false,
                },
            },
            Test::Adjacent => {
                return previous_element(doc, id)
                    .is_some_and(|p| matches(doc, p, &tests[i + 1..], env));
            }
            Test::Child => {
                return parent(doc, id).is_some_and(|p| matches(doc, p, &tests[i + 1..], env));
            }
            Test::Descendant => {
                let mut up = parent(doc, id);
                while let Some(p) = up {
                    if matches(doc, p, &tests[i + 1..], env) {
                        return true;
                    }
                    up = parent(doc, p);
                }
                return false;
            }
        };
        if !ok {
            return false;
        }
    }
    true
}

type Vars = HashMap<String, Vec<Value>>;
fn substitute(
    values: &[Value],
    lookup: &mut impl FnMut(&str) -> Option<Vec<Value>>,
) -> Option<Vec<Value>> {
    let mut out = Vec::new();
    for v in values {
        if let Value::Var(name, fallback) = v {
            let replacement = lookup(name).or_else(|| substitute(fallback.as_ref()?, lookup))?;
            if replacement.len() + out.len() > 16384 {
                return None;
            }
            out.extend(replacement);
        } else {
            out.push(v.clone());
        }
    }
    Some(out)
}
// References inside fallbacks are edges too. Detect cycles before choosing a fallback.
fn variable_cycles(raw: &Vars) -> HashSet<String> {
    fn visit(
        name: &str,
        raw: &Vars,
        stack: &mut Vec<String>,
        done: &mut HashSet<String>,
        cycles: &mut HashSet<String>,
    ) {
        if let Some(i) = stack.iter().position(|n| n == name) {
            cycles.extend(stack[i..].iter().cloned());
            return;
        }
        if done.contains(name) {
            return;
        }
        if let Some(values) = raw.get(name) {
            stack.push(name.into());
            let mut pending: Vec<_> = values.iter().collect();
            while let Some(v) = pending.pop() {
                if let Value::Var(n, f) = v {
                    visit(n, raw, stack, done, cycles);
                    if let Some(xs) = f {
                        pending.extend(xs);
                    }
                }
            }
            stack.pop();
        }
        done.insert(name.into());
    }
    let (mut stack, mut done, mut cycles) = (Vec::new(), HashSet::new(), HashSet::new());
    for name in raw.keys() {
        visit(name, raw, &mut stack, &mut done, &mut cycles);
    }
    cycles
}
fn variables(raw: &Vars) -> Vars {
    fn resolve(
        name: &str,
        raw: &Vars,
        memo: &mut Vars,
        bad: &mut HashSet<String>,
    ) -> Option<Vec<Value>> {
        if let Some(v) = memo.get(name) {
            return Some(v.clone());
        }
        if bad.contains(name) {
            return None;
        }
        let result = substitute(raw.get(name)?, &mut |key| resolve(key, raw, memo, bad));
        if let Some(v) = &result {
            memo.insert(name.into(), v.clone());
        } else {
            bad.insert(name.into());
        }
        result
    }
    let mut bad = variable_cycles(raw);
    let mut memo = Vars::new();
    for key in raw.keys() {
        resolve(key, raw, &mut memo, &mut bad);
    }
    memo
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SelectionMode {
    #[default]
    Text,
    None,
    All,
}
// Computed declarations have a bounded key space. The cascade removes
// Custom(String) before expansion and stores author-defined names in Vars
// with the standard randomized hasher. Mix the built-in discriminants once
// so both the bucket and the high fingerprint bits vary on short CSS lists.
#[derive(Default)]
pub(crate) struct PropertyHasher(u64);

impl std::hash::Hasher for PropertyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write_isize(&mut self, tag: isize) {
        self.0 = (tag as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

pub(crate) type ComputedValues =
    HashMap<Property, Value, std::hash::BuildHasherDefault<PropertyHasher>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedStyle {
    pub(crate) user_select: SelectionMode,
    pub(crate) decorated: bool,
    pub(crate) has_layout_math: bool,
    pub(crate) depends_on_font_metrics: bool,
    pub(crate) intrinsic_limits: bool,
    #[cfg(any(feature = "animations", feature = "canvas"))]
    pub(crate) inherits_color: bool,
    pub(crate) scheme: ColorScheme,
    pub(crate) placeholder: Option<Color>,
    pub(crate) selection_ink: Option<Color>,
    pub(crate) selection_fill: Option<Color>,
    pub(crate) values: ComputedValues,
    custom: Option<Arc<Vars>>,
}
// CSS Text Decoration propagates through in-flow boxes except atomic inline boxes.
fn receives_decoration(values: &ComputedValues) -> bool {
    !matches!(
        values.get(&Property::Position).and_then(Value::word),
        Some("absolute" | "fixed")
    ) && !matches!(
        values.get(&Property::Display).and_then(Value::word),
        Some("inline-block" | "inline-flex")
    )
}
impl ComputedStyle {
    pub(crate) fn receives_decoration(&self) -> bool {
        receives_decoration(&self.values)
    }
    pub fn opacity(&self) -> f32 {
        match self.get(&Property::Opacity) {
            Some(Value::Length(n, Unit::Percent) | Value::Number(n)) => n.clamp(0., 1.),
            _ => 1.,
        }
    }
    pub fn get(&self, property: &Property) -> Option<&Value> {
        use Property::*;
        let values = &self.values;
        match property {
            BorderWidth | BorderColor | BorderStyle | BorderRadius => {
                let sides = property.longhands();
                let first = values.get(&sides[0])?;
                if !sides[1..].iter().all(|p| values.get(p) == Some(first)) {
                    return None;
                }
                if *property == BorderRadius
                    && let Value::List(pair) = first
                    && pair[0] == pair[1]
                {
                    return Some(&pair[0]);
                }
                Some(first)
            }
            MarginInlineStart | MarginInlineEnd | MarginBlockStart | MarginBlockEnd
            | PaddingInlineStart | PaddingInlineEnd | PaddingBlockStart | PaddingBlockEnd
            | InsetInlineStart | InsetInlineEnd | InsetBlockStart | InsetBlockEnd | InlineSize
            | BlockSize | MinInlineSize | MinBlockSize | MaxInlineSize | MaxBlockSize => values
                .get(
                    &property.physical(values.get(&Direction).and_then(Value::word) == Some("rtl")),
                ),
            _ => values.get(property),
        }
    }
    pub fn font_size(&self) -> f32 {
        self.get(&Property::FontSize).and_then(px).unwrap_or(16.)
    }
    pub fn color(&self) -> Color {
        self.get(&Property::Color)
            .and_then(Value::color)
            .unwrap_or(match self.scheme {
                ColorScheme::Dark => Color([231, 236, 239, 255]),
                ColorScheme::Light => Color([0, 0, 0, 255]),
            })
    }
    pub(crate) fn word(&self, p: Property) -> Option<&str> {
        self.get(&p).and_then(Value::word)
    }
}
fn px(v: &Value) -> Option<f32> {
    match v {
        Value::Length(n, Unit::Px) | Value::Number(n) => Some(*n),
        _ => None,
    }
}
fn uses_ch(v: &Value) -> bool {
    match v {
        Value::Length(_, Unit::Ch) => true,
        Value::Translate(pair) => pair.iter().any(uses_ch),
        Value::Layers(xs) | Value::List(xs) | Value::Function(_, xs) | Value::Math(_, xs) => {
            xs.iter().any(uses_ch)
        }
        _ => false,
    }
}
// Cascade values are already owned. Resolve relative units in place so strings,
// gradients, transform lists and nested expressions keep their allocations.
fn absolute(v: &mut Value, em: f32, rem: f32, viewport: [f32; 2], ch: f32, lh: f32) {
    match v {
        Value::Length(n, u) => {
            *n = match u {
                Unit::Ch => *n * ch,
                Unit::Lh => *n * lh,
                Unit::Em => *n * em,
                Unit::Rem => *n * rem,
                Unit::Vw => *n * viewport[0] / 100.,
                Unit::Vh => *n * viewport[1] / 100.,
                _ => return,
            };
            *u = Unit::Px;
        }
        Value::Translate(pair) => {
            for item in pair.iter_mut() {
                absolute(item, em, rem, viewport, ch, lh);
            }
        }
        Value::Layers(xs) | Value::Function(_, xs) | Value::List(xs) | Value::Math(_, xs) => {
            for item in xs {
                absolute(item, em, rem, viewport, ch, lh);
            }
            // Constant math also works on axes with an indefinite percentage basis.
            if matches!(v, Value::Math(..))
                && !v.has_percentage()
                && let length = v.resolve_length(0.)
                && length >= 0.
            {
                *v = Value::Length(length, Unit::Px);
            }
        }
        _ => {}
    }
}
fn inherited(p: &Property) -> bool {
    matches!(
        p,
        Property::Color
            | Property::FontSize
            | Property::FontStyle
            | Property::FontFamily
            | Property::FontWeight
            | Property::LineHeight
            | Property::CaretColor
            | Property::AccentColor
            | Property::ColorScheme
            | Property::TabSize
            | Property::FontVariantNumeric
            | Property::TextShadow
            | Property::TextAlign
            | Property::Visibility
            | Property::PointerEvents
            | Property::Cursor
            | Property::Direction
            | Property::OverflowWrap
            | Property::LetterSpacing
            | Property::WordSpacing
            | Property::WhiteSpace
    )
}
#[derive(Clone, Copy)]
struct Entry {
    sheet: usize,
    rule: usize,
    selector: usize,
    author: bool,
}
enum Sheet<'a> {
    Static(&'a Stylesheet),
    Live(Arc<Stylesheet>),
}
impl Sheet<'_> {
    fn rules(&self) -> &[Rule] {
        match self {
            Self::Static(s) => &s.rules,
            Self::Live(s) => &s.rules,
        }
    }
}
#[derive(Default)]
pub struct Cascade<'a> {
    sheets: Vec<Sheet<'a>>,
    defaults: usize,
    entries: Vec<Entry>,
    generic: Vec<usize>,
    ids: HashMap<String, Vec<usize>>,
    classes: HashMap<String, Vec<usize>>,
    tags: HashMap<String, Vec<usize>>,
    pub(crate) adjacent: bool,
    // Selector compounds containing input-dependent pseudo-classes. Include
    // compounds left of combinators, e.g. the button in button:hover > span.
    interactive: Vec<(usize, std::ops::Range<usize>)>,
}
impl<'a> Cascade<'a> {
    pub fn new(defaults: &[&'a Stylesheet], authors: &[&'a Stylesheet]) -> Self {
        let mut c = Self {
            defaults: defaults.len(),
            sheets: defaults
                .iter()
                .chain(authors)
                .map(|s| Sheet::Static(s))
                .collect(),
            ..Default::default()
        };
        c.index();
        c
    }
    /// Replace the final author sheet. Static rules retain their original cascade order.
    pub fn set_live_stylesheet(&mut self, sheet: Arc<Stylesheet>) {
        if matches!(self.sheets.last(), Some(Sheet::Live(_))) {
            self.sheets.pop();
        }
        self.sheets.push(Sheet::Live(sheet));
        self.index();
    }
    fn index(&mut self) {
        self.entries.clear();
        self.generic.clear();
        self.ids.clear();
        self.classes.clear();
        self.tags.clear();
        self.adjacent = false;
        self.interactive.clear();
        for (sheet, s) in self.sheets.iter().enumerate() {
            for (rule, r) in s.rules().iter().enumerate() {
                for (selector, sel) in r.selectors.iter().enumerate() {
                    let i = self.entries.len();
                    self.entries.push(Entry {
                        sheet,
                        rule,
                        selector,
                        author: sheet >= self.defaults,
                    });
                    self.adjacent |= sel.parts.contains(&Test::Adjacent);
                    let mut start = 0;
                    for part in sel.parts.split(|test| {
                        matches!(test, Test::Child | Test::Descendant | Test::Adjacent)
                    }) {
                        if part.iter().any(|test| {
                            matches!(
                                test,
                                Test::State(
                                    State::Hover
                                        | State::Active
                                        | State::Focus
                                        | State::FocusVisible
                                        | State::FocusWithin
                                )
                            )
                        }) {
                            self.interactive.push((i, start..start + part.len()));
                        }
                        start += part.len() + 1;
                    }
                    let mut bucket = None;
                    for part in &sel.parts {
                        let (map, key) = match part {
                            Test::Id(s) => (&mut self.ids, s),
                            Test::Tag(s) => (&mut self.tags, s),
                            Test::Class(s) => (&mut self.classes, s),
                            Test::Child | Test::Descendant | Test::Adjacent => break,
                            _ => continue,
                        };
                        bucket = Some(map.entry(key.clone()).or_default());
                        break;
                    }
                    bucket.unwrap_or(&mut self.generic).push(i);
                }
            }
        }
    }
    pub(crate) fn interaction_changed(
        &self,
        doc: &Document,
        id: NodeId,
        old: StyleEnv,
        new: StyleEnv,
    ) -> bool {
        self.interactive.iter().any(|(index, range)| {
            let entry = self.entries[*index];
            let sel = &self.sheets[entry.sheet].rules()[entry.rule].selectors[entry.selector];
            let compound = &sel.parts[range.clone()];
            matches(doc, id, compound, old) != matches(doc, id, compound, new)
        })
    }
    fn candidates(&self, node: &Node) -> Vec<usize> {
        let mut ids = self.generic.clone();
        if let Some(v) = node.tag().and_then(|s| self.tags.get(s)) {
            ids.extend(v);
        }
        if let Some(v) = node.attribute("id").and_then(|s| self.ids.get(s)) {
            ids.extend(v);
        }
        for c in node
            .attribute("class")
            .unwrap_or("")
            .split_ascii_whitespace()
        {
            if let Some(v) = self.classes.get(c) {
                ids.extend(v);
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    pub(crate) fn compute(
        &self,
        doc: &Document,
        id: NodeId,
        parent: &ComputedStyle,
        env: StyleEnv,
        inline: &[Declaration],
        fonts: &mut silvan_text::FontRegistry,
    ) -> ComputedStyle {
        let StyleEnv {
            viewport,
            rem,
            scheme,
            ..
        } = env;
        let node = doc.node(id).unwrap();
        let mut matched = Vec::new();
        let mut pseudo_rules = Vec::new();
        let mut palette = Vec::new();
        if node.tag().is_some() {
            for index in self.candidates(node) {
                let entry = self.entries[index];
                let author = entry.author;
                let rule = &self.sheets[entry.sheet].rules()[entry.rule];
                let sel = &rule.selectors[entry.selector];
                if rule.media.iter().all(|m| match *m {
                    Media::PrefersReducedMotion(r) => env.reduced_motion == r,
                    Media::PrefersColorScheme(s) => !author || scheme == s,
                    Media::MinWidth(n) => viewport[0] >= n,
                    Media::MaxWidth(n) => viewport[0] <= n,
                    Media::MinHeight(n) => viewport[1] >= n,
                    Media::MaxHeight(n) => viewport[1] <= n,
                }) && matches(doc, id, &sel.parts, env)
                {
                    // Default-origin control palettes follow the used scheme.
                    // Author media queries always see the host preference.
                    let condition = (!author)
                        .then(|| {
                            rule.media.iter().find_map(|m| {
                                if let Media::PrefersColorScheme(w) = m {
                                    Some(*w)
                                } else {
                                    None
                                }
                            })
                        })
                        .flatten();
                    for d in &rule.declarations {
                        let priority = (
                            d.important,
                            author ^ d.important,
                            false,
                            sel.specificity,
                            index,
                        );
                        if let Some(target) = sel.pseudo {
                            pseudo_rules.push((priority, target, d));
                        } else if let Some(w) = condition {
                            palette.push((w, priority, d));
                        } else {
                            matched.push((priority, d));
                        }
                    }
                }
            }
        }
        for d in inline {
            matched.push(((d.important, !d.important, true, 0, 0), d));
        }
        matched.sort_by_key(|(priority, _)| *priority);
        let mut raw = None;
        for (_, d) in &matched {
            if let Property::Custom(name) = &d.property {
                let raw = raw
                    .get_or_insert_with(|| parent.custom.as_deref().cloned().unwrap_or_default());
                match d.value.as_slice() {
                    [v] if v.word() == Some("initial") => {
                        raw.remove(name);
                    }
                    [v] if matches!(v.word(), Some("inherit" | "unset")) => {
                        raw.remove(name);
                        if let Some(inherited) =
                            parent.custom.as_ref().and_then(|vars| vars.get(name))
                        {
                            raw.insert(name.clone(), inherited.clone());
                        }
                    }
                    v => {
                        raw.insert(name.clone(), v.to_vec());
                    }
                }
            }
        }
        let custom = raw.map_or_else(
            || parent.custom.clone(),
            |vars| Some(Arc::new(variables(&vars))),
        );
        let expand = |d: &Declaration| {
            if !d.value.iter().any(|v| matches!(v, Value::Var(..))) {
                return d.property.expand(&d.value);
            }
            substitute(&d.value, &mut |k| custom.as_ref()?.get(k).cloned())
                .and_then(|v| d.property.expand(&v))
        };
        let chosen = matched
            .iter()
            .rev()
            .find(|(_, d)| d.property == Property::ColorScheme)
            .and_then(|(_, d)| expand(d))
            .and_then(|v| v.into_iter().next().map(|(_, v)| v));
        let choice = match chosen.as_ref() {
            Some(v) if v.word() == Some("initial") => None,
            Some(v) if !matches!(v.word(), Some("inherit" | "unset")) => Some(v),
            _ => parent.get(&Property::ColorScheme),
        };
        let scheme = match choice {
            Some(Value::List(xs)) => {
                let has = |name| xs.iter().any(|v| v.word() == Some(name));
                match (has("light"), has("dark")) {
                    (true, false) => ColorScheme::Light,
                    (false, true) => ColorScheme::Dark,
                    _ => scheme,
                }
            }
            _ => scheme,
        };
        if !palette.is_empty() {
            matched.extend(
                palette
                    .into_iter()
                    .filter(|(s, _, _)| *s == scheme)
                    .map(|(_, key, d)| (key, d)),
            );
            matched.sort_by_key(|(priority, _)| *priority);
        }
        let mut values: ComputedValues = parent
            .values
            .iter()
            .filter(|(p, _)| inherited(p))
            .map(|(p, v)| (p.clone(), v.clone()))
            .collect();
        #[cfg(any(feature = "animations", feature = "canvas"))]
        let mut inherits_color = true;
        let mut rtl = parent.word(Property::Direction) == Some("rtl");
        for (_, d) in matched
            .iter()
            .filter(|(_, d)| d.property == Property::Direction)
        {
            let v = expand(d).and_then(|v| v.into_iter().next());
            rtl = match v.as_ref().and_then(|(_, v)| v.word()) {
                Some("rtl") => true,
                Some("ltr" | "initial") => false,
                _ => parent.word(Property::Direction) == Some("rtl"),
            };
        }
        for (_, d) in matched {
            if matches!(d.property, Property::Custom(_)) {
                continue;
            }
            let expanded = expand(d).unwrap_or_else(|| {
                d.property
                    .longhands()
                    .into_iter()
                    .map(|p| (p, Value::Word("unset".into())))
                    .collect()
            });
            for (k, v) in expanded {
                let k = k.physical(rtl);
                let v = if k == Property::Color && v.word() == Some("currentcolor") {
                    Value::Word("inherit".into())
                } else {
                    v
                };
                #[cfg(any(feature = "animations", feature = "canvas"))]
                if k == Property::Color {
                    inherits_color = matches!(v.word(), Some("inherit" | "unset"));
                }
                match v.word() {
                    Some("inherit") | Some("unset")
                        if v.word() == Some("inherit") || inherited(&k) =>
                    {
                        values.remove(&k);
                        if let Some(p) = parent.get(&k) {
                            values.insert(k, p.clone());
                        }
                    }
                    Some("initial" | "unset") if k == Property::Display => {
                        // An explicit CSS reset overrides the implicit per-tag default.
                        values.insert(k, Value::Word("inline".into()));
                    }
                    Some("initial" | "unset") => {
                        values.remove(&k);
                    }
                    _ => {
                        values.insert(k, v);
                    }
                }
            }
        }
        // CSS Overflow 3 computes each axis against the specified value of the other.
        let overflow = [Property::OverflowX, Property::OverflowY]
            .map(|p| values.get(&p).and_then(Value::word).unwrap_or("visible"));
        let scrollable = overflow.map(|v| !matches!(v, "visible" | "clip"));
        let computed = overflow.map(|v| match v {
            "visible" => Some("auto"),
            "clip" => Some("hidden"),
            _ => None,
        });
        for (i, p) in [Property::OverflowX, Property::OverflowY]
            .into_iter()
            .enumerate()
        {
            if scrollable[1 - i]
                && let Some(word) = computed[i]
            {
                values.insert(p, Value::Word(word.into()));
            }
        }
        use crate::paragraph::{font_request, line_height, numeric};
        let inherited_lh = line_height(parent.get(&Property::LineHeight), parent.font_size());
        let mut font_size = 16.;
        let depends_on_font_metrics = values.values().any(uses_ch);
        if let Some(v) = values.get_mut(&Property::FontSize) {
            let ch = if uses_ch(v) {
                fonts.zero_advance(
                    &font_request(&parent.values),
                    numeric(parent.get(&Property::FontVariantNumeric)),
                ) * parent.font_size()
            } else {
                0.
            };
            absolute(v, parent.font_size(), rem, viewport, ch, inherited_lh);
            font_size = match &*v {
                Value::Length(n, Unit::Percent) => n * parent.font_size(),
                Value::Math(..) | Value::Calc { .. } => {
                    v.resolve_length(parent.font_size()).max(0.)
                }
                Value::Word(w) => match w.as_str() {
                    "xx-small" => 9.,
                    "x-small" => 10.,
                    "small" => 13.,
                    "large" => 18.,
                    "x-large" => 24.,
                    "xx-large" => 32.,
                    "xxx-large" => 48.,
                    "smaller" => parent.font_size() / 1.2,
                    "larger" => parent.font_size() * 1.2,
                    _ => 16.,
                },
                _ => px(v).unwrap_or(16.),
            };
            *v = Value::Length(font_size, Unit::Px);
        }
        if let Some(v) = values.get_mut(&Property::FontWeight)
            && matches!(v.word(), Some("bolder" | "lighter"))
        {
            let w = parent.get(&Property::FontWeight).map_or(400., |v| {
                v.number()
                    .unwrap_or(if v.word() == Some("bold") { 700. } else { 400. })
            });
            *v = Value::Number(if v.word() == Some("bolder") {
                if w < 350. {
                    400.
                } else if w < 550. {
                    700.
                } else {
                    w.max(900.)
                }
            } else if w < 550. {
                w.min(100.)
            } else if w < 750. {
                400.
            } else {
                700.
            });
        }
        let root_rem = if env.root { font_size } else { rem };
        let ch = if depends_on_font_metrics && values.values().any(uses_ch) {
            fonts.zero_advance(
                &font_request(&values),
                numeric(values.get(&Property::FontVariantNumeric)),
            ) * font_size
        } else {
            0.
        };
        // Compute line-height before resolving lh on other properties. On
        // line-height itself, lh uses the parent's computed line height.
        if let Some(v) = values.get_mut(&Property::LineHeight) {
            absolute(v, font_size, root_rem, viewport, ch, inherited_lh);
            if matches!(
                v,
                Value::Calc { .. } | Value::Math(..) | Value::Length(_, Unit::Percent)
            ) {
                *v = Value::Length(v.resolve_length(font_size).max(0.), Unit::Px);
            }
        }
        let lh = line_height(values.get(&Property::LineHeight), font_size);
        for (p, v) in &mut values {
            if *p == Property::LineHeight {
                continue;
            }
            absolute(v, font_size, root_rem, viewport, ch, lh);
            if matches!(p, Property::LetterSpacing | Property::WordSpacing)
                && matches!(v, Value::Calc { .. } | Value::Math(..))
            {
                *v = Value::Length(v.resolve_length(font_size), Unit::Px);
            }
        }
        fn math(v: &Value) -> bool {
            match v {
                Value::Calc { .. } | Value::Math(..) => true,
                Value::List(xs) | Value::Function(_, xs) => xs.iter().any(math),
                _ => false,
            }
        }
        let intrinsic_limits = values.iter().any(|(p, v)| {
            matches!(
                p,
                Property::MinWidth | Property::MaxWidth | Property::MinHeight | Property::MaxHeight
            ) && matches!(
                v.word(),
                Some("min-content" | "max-content" | "fit-content")
            )
        });
        let has_layout_math = intrinsic_limits || values.values().any(math);
        let decorated = matches!(
            values.get(&Property::TextDecorationLine),
            Some(Value::List(_))
        ) || (parent.decorated && receives_decoration(&values));
        let user_select = match values.get(&Property::UserSelect).and_then(Value::word) {
            Some("all") => SelectionMode::All,
            Some("none") => SelectionMode::None,
            Some("text") => SelectionMode::Text,
            _ => parent.user_select,
        };
        let mut result = ComputedStyle {
            placeholder: None,
            selection_fill: parent.selection_fill,
            selection_ink: parent.selection_ink,
            user_select,
            has_layout_math,
            depends_on_font_metrics,
            intrinsic_limits,
            decorated,
            #[cfg(any(feature = "animations", feature = "canvas"))]
            inherits_color,
            values,
            custom: None,
            scheme,
        };
        pseudo_rules.sort_by_key(|(key, _, _)| *key);
        for (_, target, d) in pseudo_rules {
            let value = expand(d).and_then(|v| v.into_iter().next().map(|(_, v)| v));
            let color = result.color();
            let (slot, inherited) = match (target, &d.property) {
                (PseudoElement::Placeholder, _) => (&mut result.placeholder, Some(color)),
                (PseudoElement::Selection, Property::Color) => {
                    (&mut result.selection_ink, parent.selection_ink)
                }
                _ => (&mut result.selection_fill, parent.selection_fill),
            };
            *slot = match value {
                Some(v) if v.word() == Some("initial") => None,
                Some(v) if !matches!(v.word(), Some("inherit" | "unset")) => v.used_color(color),
                _ => inherited,
            };
        }
        result.custom = custom;
        result
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct StyleEnv {
    pub root: bool,
    pub selected: Option<NodeId>,
    pub reduced_motion: bool,
    pub fixed_host: Option<NodeId>,
    pub rendered: bool,
    pub viewport: [f32; 2],
    pub rem: f32,
    pub interaction: Interaction,
    pub top_layer: [Option<NodeId>; 2],
    pub hovered_control: Option<NodeId>,
    pub active_control: Option<NodeId>,
    pub keyboard_focus: bool,
    pub scheme: ColorScheme,
}
