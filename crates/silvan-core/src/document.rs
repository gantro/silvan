use crate::events::{DomEvent, EventContext, EventData, Listener, Phase};
use crate::reactive::{Effect, Queue, Update, untracked};
use crate::{DispatchOutcome, EventName, KeyConflict, ListenerId, ListenerPhase};
use silvan_schema::{
    NodeId,
    template::{DomTemplate, SlotKind, TemplateKind},
};
use slotmap::{DefaultKey, SlotMap};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    hash::Hash,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

mod controls;

#[derive(Clone, Copy, Debug)]
pub struct ClickEvent {
    pub target: NodeId,
    pub current_target: NodeId,
}

type Children = Box<dyn FnMut(&mut Document, NodeId, usize) -> Result<bool, KeyConflict>>;
type Handler = Box<dyn FnMut(ClickEvent)>;

/// Per-instance Rust bindings in the same order as the compiled slot table.
#[doc(hidden)]
pub enum Binding {
    Value(Box<dyn Fn() -> String>),
    Attribute(Box<dyn Fn() -> Option<String>>),
    Click(Handler),
    Event(Box<dyn FnMut(&mut DomEvent)>),
    Child(Box<View>),
    Children(Children),
}

impl Binding {
    pub fn value<V: ToString>(read: impl Fn() -> V + 'static) -> Self {
        Self::Value(Box::new(move || read().to_string()))
    }

    pub fn click(handler: impl FnMut(ClickEvent) + 'static) -> Self {
        Self::Click(Box::new(handler))
    }

    pub fn event(handler: impl FnMut(&mut DomEvent) + 'static) -> Self {
        Self::Event(Box::new(handler))
    }

    pub fn child(view: View) -> Self {
        Self::Child(Box::new(view))
    }

    pub fn conditional(
        condition: impl Fn() -> bool + 'static,
        child: impl Fn() -> View + 'static,
    ) -> Self {
        Self::keyed(move || condition().then_some(()), move |()| child())
    }

    #[track_caller]
    pub fn keyed<K, I>(keys: impl Fn() -> I + 'static, child: impl Fn(K) -> View + 'static) -> Self
    where
        K: Eq + Hash + Clone + 'static,
        I: IntoIterator<Item = K>,
    {
        let mut mounted = HashMap::<K, NodeId>::new();
        let location = std::panic::Location::caller();
        Self::Children(Box::new(move |doc, fragment, slot| {
            let keys: Vec<K> = keys().into_iter().collect();
            // Validate the entire order before running even the first new factory.
            let mut wanted = HashMap::with_capacity(keys.len());
            for (duplicate_index, key) in keys.iter().enumerate() {
                if let Some(first_index) = wanted.insert(key, duplicate_index) {
                    return Err(KeyConflict {
                        fragment,
                        slot,
                        location,
                        first_index,
                        duplicate_index,
                    });
                }
            }
            // Explorer rows are flat, infallible facade templates. Retire
            // departures first so a jump never mounts two windows at once.
            if doc
                .node(fragment)
                .and_then(Node::parent)
                .is_some_and(|p| doc.explorers.contains_key(&p))
            {
                mounted.retain(|key, id| {
                    if wanted.contains_key(key) {
                        return true;
                    }
                    if doc.node(*id).is_some() {
                        doc.remove_subtree(*id);
                    }
                    false
                });
            }
            // A new child's own template can fail. Stage its root detached so
            // the old order, effects and live controls survive a nested rejection.
            let mut order = Vec::with_capacity(keys.len());
            let mut staged = StagedChildren {
                doc,
                roots: Vec::new(),
            };
            for key in &keys {
                let id = if let Some(&id) = mounted
                    .get(key)
                    .filter(|&&id| staged.doc.node(id).is_some())
                {
                    id
                } else {
                    let view = untracked(|| child(key.clone()));
                    let id = staged.doc.mount_view(view)?;
                    staged.roots.push((key, id));
                    id
                };
                order.push(id);
            }
            for (key, id) in staged.roots.drain(..) {
                staged.doc.node_mut(id).unwrap().parent = Some(fragment);
                mounted.insert(key.clone(), id);
            }
            drop(staged);
            mounted.retain(|key, id| {
                if wanted.contains_key(key) {
                    return true;
                }
                if doc.node(*id).is_some() {
                    doc.remove_subtree(*id);
                }
                false
            });
            if doc.node(fragment).unwrap().children == order {
                return Ok(false);
            }
            doc.node_mut(fragment).unwrap().children = order;
            Ok(true)
        }))
    }
}

/// A compiled template paired with the bindings for one mount.
pub struct View {
    template: &'static DomTemplate,
    bindings: Vec<Binding>,
    custom: Option<Rc<dyn crate::CustomElement>>,
    table: Option<crate::VirtualTable>,
    tree: Option<crate::Tree>,
    dock: Option<crate::dock::Dock>,
    explorer: Option<crate::Explorer>,
    validation: Option<crate::ValidatedInput>,
}

impl View {
    #[doc(hidden)]
    pub fn from_template(template: &'static DomTemplate, bindings: Vec<Binding>) -> Self {
        assert_eq!(
            template.slots.len(),
            bindings.len(),
            "template and binding counts differ"
        );
        Self {
            template,
            bindings,
            custom: None,
            table: None,
            tree: None,
            dock: None,
            explorer: None,
            validation: None,
        }
    }

    /// Attach a measured Rust element to the empty root element of this view.
    pub fn with_custom_element(
        mut self,
        element: impl crate::CustomElement,
    ) -> Result<Self, crate::ValidationError> {
        let template = self.template;
        if self.custom.is_some()
            || self.validation.is_some()
            || self.table.is_some()
            || self.tree.is_some()
            || self.dock.is_some()
            || self.explorer.is_some()
            || template.nodes.len() != 1
            || !matches!(template.nodes[0].kind, TemplateKind::Element(i)
                if !matches!(template.strings[i], "input" | "select" | "textarea" | "option" | "img" | "canvas"))
        {
            return Err(crate::ValidationError::Attachment(
                "a custom leaf requires one empty element without a control, image or drawing binding",
            ));
        }
        self.custom = Some(Rc::new(element));
        Ok(self)
    }
    #[doc(hidden)]
    pub fn with_virtual_table(mut self, table: crate::VirtualTable) -> Self {
        self.table = Some(table);
        self
    }

    #[doc(hidden)]
    pub fn with_tree(mut self, tree: crate::Tree) -> Self {
        self.tree = Some(tree);
        self
    }
    #[doc(hidden)]
    pub fn with_dock(mut self, dock: crate::dock::Dock) -> Self {
        self.dock = Some(dock);
        self
    }
    #[doc(hidden)]
    pub fn with_explorer(mut self, explorer: crate::Explorer) -> Self {
        self.explorer = Some(explorer);
        self
    }
    pub fn template(&self) -> &'static DomTemplate {
        self.template
    }

    /// Opt a single input into checked commits. The controller supplies its
    /// type, value, constraints and invalid state. Use the template for labels,
    /// styles, event handlers and attributes such as `readonly`.
    pub fn with_validation(
        mut self,
        field: &crate::ValidatedInput,
    ) -> Result<Self, crate::ValidationError> {
        let template = self.template;
        if self.validation.is_some()
            || self.custom.is_some()
            || self.table.is_some()
            || self.tree.is_some()
            || self.explorer.is_some()
            || template.nodes.len() != 1
            || !matches!(template.nodes[0].kind, TemplateKind::Element(i) if template.strings[i] == "input")
        {
            return Err(crate::ValidationError::Attachment(
                "validation requires one unbound input root",
            ));
        }
        let reserved = |i: usize| {
            matches!(
                template.strings[i],
                "type" | "value" | "min" | "max" | "step" | "aria-invalid" | "data-silvan-invalid"
            )
        };
        if template.attributes.iter().any(|attr| reserved(attr.name))
            || template
                .slots
                .iter()
                .any(|slot| matches!(slot.kind, SlotKind::Attribute(i) if reserved(i)))
        {
            return Err(crate::ValidationError::Attachment(
                "the validated input supplies type, value, min, max, step and invalid state",
            ));
        }
        self.validation = Some(field.clone());
        Ok(self)
    }
}

enum Content {
    Element(&'static str),
    Text(Cow<'static, str>),
    Fragment,
}

pub struct Node {
    pub(crate) inline_style: Option<&'static [silvan_schema::css::Declaration]>,
    content: Content,
    attributes: BTreeMap<&'static str, Cow<'static, str>>,
    checked: bool,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

impl Node {
    pub fn tag(&self) -> Option<&'static str> {
        match self.content {
            Content::Element(tag) => Some(tag),
            _ => None,
        }
    }
    pub fn text(&self) -> Option<&str> {
        match &self.content {
            Content::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(AsRef::as_ref)
    }
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }
    /// A structural slot owns ordered children and has no visual box of its own.
    pub fn is_fragment(&self) -> bool {
        matches!(self.content, Content::Fragment)
    }
}

/// A UI-thread arena of mounted nodes with its own queue of invalidated bindings.
pub struct Document {
    id: u64,
    // Selectors can observe attributes, structure and sibling order. Text
    // content is handled separately by paragraph projection and native selects.
    pub(crate) style_revision: u64,
    pub(crate) structure_revision: u64,
    pub(crate) text_revision: u64,
    #[cfg(feature = "canvas")]
    pub(crate) canvas_revision: u64,
    #[cfg(feature = "canvas")]
    pub(crate) last_value_edit: Option<NodeId>,
    #[cfg(feature = "canvas")]
    canvas_edits: VecDeque<NodeId>,
    // A bounded suffix of attribute, child list and live state edits. Each layout has its own
    // cursor, so updating one view never consumes another view's changes.
    style_edits: VecDeque<NodeId>,
    nodes: SlotMap<DefaultKey, Node>,
    // A keyed child joins its radio group only after its fragment is attached.
    pending_radios: HashSet<NodeId>,
    selections: HashMap<NodeId, NodeId>,
    effects: HashMap<NodeId, Vec<Rc<Effect>>>,
    #[cfg(feature = "canvas")]
    pub(crate) canvases: HashMap<NodeId, CanvasBinding>,
    handlers: HashMap<NodeId, Handler>,
    listeners: HashMap<NodeId, Vec<Listener>>,
    next_listener: u64,
    pub(crate) gesture: Option<crate::events::Gesture>,
    pub(crate) device: Option<crate::devices::Session>,
    pub(crate) custom: HashMap<NodeId, Rc<dyn crate::CustomElement>>,
    pub(crate) trees: HashMap<NodeId, crate::Tree>,
    pub(crate) docks: HashMap<NodeId, crate::dock::Dock>,
    pub(crate) explorers: HashMap<NodeId, crate::explorer::Mount>,
    pub(crate) tables: HashMap<NodeId, crate::VirtualTable>,
    pub(crate) validation: HashMap<NodeId, crate::ValidatedInput>,
    pending: Rc<Queue>,
    // At most one outstanding rejection per live enclosing effect.
    conflicts: VecDeque<(NodeId, KeyConflict)>,
}

#[cfg(feature = "canvas")]
pub(crate) struct CanvasBinding {
    pub hits: crate::canvas::HitRegions,
    pub tolerance: f32,
    _effect: Rc<Effect>,
    pub drawing: std::sync::Arc<[silvan_schema::PaintCommand]>,
}

impl Default for Document {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("document IDs exhausted");
        Self {
            id,
            style_revision: 0,
            structure_revision: 0,
            text_revision: 0,
            #[cfg(feature = "canvas")]
            canvas_revision: 0,
            #[cfg(feature = "canvas")]
            last_value_edit: None,
            #[cfg(feature = "canvas")]
            canvas_edits: VecDeque::new(),
            style_edits: VecDeque::new(),
            nodes: SlotMap::new(),
            pending_radios: HashSet::new(),
            selections: HashMap::new(),
            effects: HashMap::new(),
            #[cfg(feature = "canvas")]
            canvases: HashMap::new(),
            handlers: HashMap::new(),
            listeners: HashMap::new(),
            next_listener: 0,
            gesture: None,
            device: None,
            custom: HashMap::new(),
            tables: HashMap::new(),
            trees: HashMap::new(),
            docks: HashMap::new(),
            explorers: HashMap::new(),
            validation: HashMap::new(),
            pending: Rc::default(),
            conflicts: VecDeque::new(),
        }
    }
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }
    /// Total signal subscriptions held by mounted effects.
    #[cfg(feature = "devtools")]
    pub fn subscription_count(&self) -> usize {
        self.effects
            .values()
            .flatten()
            .map(|e| e.subscriptions())
            .sum()
    }
    /// Mounted reactive effects and input handlers, including event listeners.
    #[cfg(feature = "devtools")]
    pub fn binding_counts(&self) -> (usize, usize) {
        (
            self.effects.values().map(Vec::len).sum(),
            self.handlers.len() + self.listeners.values().map(Vec::len).sum::<usize>(),
        )
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.key_for(self.id)?)
    }

    fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.structure_revision = self.structure_revision.wrapping_add(1);
        self.invalidate_state(id);
        self.nodes.get_mut(id.key_for(self.id)?)
    }

    pub(crate) fn edits_since(&self, revision: u64) -> Option<impl Iterator<Item = NodeId> + '_> {
        let delta = usize::try_from(self.style_revision.wrapping_sub(revision)).ok()?;
        let start = self.style_edits.len().checked_sub(delta)?;
        Some(self.style_edits.range(start..).copied())
    }

    /// Instantiate the compiled preorder table once; subsequent updates address its live IDs.
    ///
    /// # Panics
    /// Panics for duplicate initial keys. Use [Self::try_mount] for fallible data.
    pub fn mount(&mut self, view: View) -> NodeId {
        self.try_mount(view)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// Instantiate a view or drop the entire attempted mount on a key conflict.
    pub fn try_mount(&mut self, view: View) -> Result<NodeId, KeyConflict> {
        let root = self.mount_view(view)?;
        self.resolve_radios();
        Ok(root)
    }

    fn mount_view(&mut self, view: View) -> Result<NodeId, KeyConflict> {
        let template = view.template;
        let strings = template.strings;
        let mut ids = Vec::with_capacity(template.nodes.len());
        for spec in template.nodes {
            let content = match spec.kind {
                TemplateKind::Element(i) => Content::Element(strings[i]),
                TemplateKind::Literal(i) => Content::Text(Cow::Borrowed(strings[i])),
                TemplateKind::BoundText => Content::Text(Cow::Borrowed("")),
                TemplateKind::Fragment => Content::Fragment,
            };
            let parent = spec.parent.map(|i| ids[i]);
            let attributes = template.attributes[spec.attributes.clone()]
                .iter()
                .map(|attr| (strings[attr.name], Cow::Borrowed(strings[attr.value])))
                .collect();
            let key = self.nodes.insert(Node {
                inline_style: None,
                content,
                attributes,
                checked: false,
                parent,
                children: Vec::new(),
            });
            let id = NodeId::from_key(self.id, key);
            ids.push(id);
            if let Some(parent) = parent {
                self.node_mut(parent).unwrap().children.push(id);
            }
        }
        let mut mount = PendingMount {
            doc: self,
            root: Some(ids[0]),
        };
        for style in template.inline_styles {
            mount.doc.node_mut(ids[style.node]).unwrap().inline_style =
                Some((style.declarations)());
        }
        for (index, (slot, binding)) in template.slots.iter().zip(view.bindings).enumerate() {
            let id = ids[slot.node];
            let update: Update = match (slot.kind, binding) {
                (SlotKind::Click, Binding::Click(handler)) => {
                    mount.doc.handlers.insert(id, handler);
                    continue;
                }
                (SlotKind::Event(i), Binding::Event(handler)) => {
                    mount.doc.listen(id, strings[i], false, handler);
                    continue;
                }
                (SlotKind::Text, Binding::Value(read)) => Box::new(move |doc, id| {
                    // A bound text edit alone cannot change selector matching.
                    let node = &mut doc.nodes[id.key_for(doc.id).unwrap()];
                    let value = read();
                    if node.text() == Some(&value) {
                        return Ok(false);
                    }
                    node.content = Content::Text(Cow::Owned(value));
                    doc.text_revision = doc.text_revision.wrapping_add(1);
                    Ok(true)
                }),
                (SlotKind::Attribute(i), Binding::Value(read)) => {
                    controls::attribute(strings[i], move || Some(read()))
                }
                (SlotKind::Attribute(i), Binding::Attribute(read)) => {
                    controls::attribute(strings[i], read)
                }
                (SlotKind::Conditional, Binding::Child(child)) => {
                    let child = mount.doc.mount_view(*child)?;
                    mount.doc.node_mut(child).unwrap().parent = Some(id);
                    mount.doc.node_mut(id).unwrap().children.push(child);
                    continue;
                }
                (SlotKind::Conditional | SlotKind::Keyed, Binding::Children(mut update)) => {
                    Box::new(move |doc, id| update(doc, id, index))
                }
                _ => panic!("binding does not match the compiled slot kind"),
            };
            let effect = Effect::new(id, update, &mount.doc.pending);
            effect.evaluate(mount.doc)?;
            mount.doc.effects.entry(id).or_default().push(effect);
        }
        // Resolve defaults only after all slots (including type and name) are bound.
        for id in ids {
            let node = mount.doc.node(id).unwrap();
            if node.tag() == Some("input") && node.attribute("checked").is_some() {
                mount.doc.update_checked(id, true);
            }
        }
        let root = mount.root.take().unwrap();
        if let Some(element) = view.custom {
            mount.doc.custom.insert(root, element);
        }
        if let Some(tree) = view.tree {
            mount.doc.trees.insert(root, tree);
        }
        if let Some(dock) = view.dock {
            mount.doc.docks.insert(root, dock);
        }
        if let Some(model) = view.explorer {
            mount
                .doc
                .explorers
                .insert(root, crate::explorer::Mount(model));
        }
        if let Some(table) = view.table {
            mount.doc.tables.insert(root, table);
        }
        if let Some(field) = view.validation {
            field.set_constraints(mount.doc, root);
            mount.doc.validation.insert(root, field.clone());
            let update = Box::new(move |doc: &mut Document, id| {
                let mut changed = doc.set_attr(id, "value", Some(field.draft()));
                let invalid = field.error().is_some();
                changed |= doc.set_attr(id, "aria-invalid", invalid.then(|| "true".into()));
                changed |= doc.set_attr(id, "data-silvan-invalid", invalid.then(String::new));
                Ok(changed)
            });
            let effect = Effect::new(root, update, &mount.doc.pending);
            effect.evaluate(mount.doc)?;
            mount.doc.effects.entry(root).or_default().push(effect);
        }
        Ok(root)
    }

    // Independent cursors also cover bindings flushed before InputView::refresh.
    #[cfg(feature = "canvas")]
    pub(crate) fn drawings_since(
        &self,
        revision: u64,
    ) -> Option<impl Iterator<Item = NodeId> + '_> {
        let count = usize::try_from(self.canvas_revision.wrapping_sub(revision)).ok()?;
        Some(
            self.canvas_edits
                .range(self.canvas_edits.len().checked_sub(count)?..)
                .copied(),
        )
    }

    /// Record a mounted canvas now and again when signals read by the callback change.
    /// Rebinding or unmounting drops the previous callback and its subscriptions.
    /// The next layout update picks up the recording without changing intrinsic size.
    #[cfg(feature = "canvas")]
    pub fn bind_canvas(
        &mut self,
        id: NodeId,
        mut record: impl FnMut() -> std::sync::Arc<[silvan_schema::PaintCommand]> + 'static,
    ) -> Result<(), &'static str> {
        self.bind_recording(id, 0., move || (record(), Default::default()))
    }

    /// Atomically replace paint and hit geometry after a reactive redraw.
    /// Outline tolerance is measured in logical window pixels.
    #[cfg(feature = "canvas")]
    pub fn bind_interactive_canvas(
        &mut self,
        id: NodeId,
        tolerance: f32,
        mut record: impl FnMut() -> crate::canvas::Canvas + 'static,
    ) -> Result<(), &'static str> {
        if !tolerance.is_finite() || tolerance < 0. {
            return Err("hit tolerance must be finite and nonnegative");
        }
        self.bind_recording(id, tolerance, move || record().finish_with_hits())
    }

    #[cfg(feature = "canvas")]
    fn bind_recording(
        &mut self,
        id: NodeId,
        tolerance: f32,
        mut record: impl FnMut() -> (
            std::sync::Arc<[silvan_schema::PaintCommand]>,
            crate::canvas::HitRegions,
        ) + 'static,
    ) -> Result<(), &'static str> {
        if self.node(id).and_then(Node::tag) != Some("canvas") || self.custom.contains_key(&id) {
            return Err("drawing target must be a mounted canvas");
        }
        let update: Update = Box::new(move |doc, id| {
            let binding = doc.canvases.get_mut(&id).unwrap();
            (binding.drawing, binding.hits) = record();
            doc.canvas_revision = doc.canvas_revision.wrapping_add(1);
            if doc.canvas_edits.len() == 64 {
                doc.canvas_edits.pop_front();
            }
            doc.canvas_edits.push_back(id);
            // The same commands may now reference invalidated GPU surfaces.
            Ok(true)
        });
        let effect = Effect::new(id, update, &self.pending);
        self.canvases.insert(
            id,
            CanvasBinding {
                _effect: effect.clone(),
                drawing: Default::default(),
                hits: Default::default(),
                tolerance,
            },
        );
        effect
            .evaluate(self)
            .expect("canvas updates have no keyed children");
        Ok(())
    }

    /// Drain invalidated slots, returning each changed node once for layout or painting.
    /// Rejected loops keep their old children. Inspect [Self::take_key_conflict]
    /// or use [Self::try_flush] to receive a rejection directly.
    pub fn flush(&mut self) -> Vec<NodeId> {
        let mut changed = Vec::new();
        let mut seen = None;
        self.flush_into(|id| {
            // Most batches update one or two nodes. Index only larger
            // batches, preserving first-change order and linear total work.
            let fresh = if changed.len() < 8 {
                !changed.contains(&id)
            } else {
                seen.get_or_insert_with(|| changed.iter().copied().collect::<HashSet<_>>())
                    .insert(id)
            };
            if fresh {
                changed.push(id);
            }
        });
        changed.retain(|&id| self.node(id).is_some());
        changed
    }

    // InputView tracks invalidations by revision. Let it drain the same queue
    // without allocating a deduplicated list that it immediately discards.
    pub(crate) fn flush_into(&mut self, mut changed: impl FnMut(NodeId)) {
        loop {
            let next = self.pending.borrow_mut().pop_front();
            let Some(next) = next else { break };
            let Some(effect) = next.upgrade() else {
                continue;
            };
            // Finish unrelated work even if one branch rejects its proposed order.
            if !self.conflicts.is_empty() {
                self.conflicts.retain(|(node, _)| *node != effect.node);
            }
            match effect.evaluate(self) {
                Ok(true) => changed(effect.node),
                Ok(false) => {}
                Err(error) => self.conflicts.push_back((effect.node, error)),
            }
        }
        self.resolve_radios();
    }

    /// Drain the batch and return the first unreported conflict, if any.
    /// Other bindings still run. The rejected loop stays subscribed to its source.
    pub fn try_flush(&mut self) -> Result<Vec<NodeId>, KeyConflict> {
        let changed = self.flush();
        self.take_key_conflict().map_or(Ok(changed), Err)
    }

    /// Consume the oldest rejection from an automatic or explicit flush.
    pub fn take_key_conflict(&mut self) -> Option<KeyConflict> {
        self.conflicts.pop_front().map(|(_, error)| error)
    }

    /// Take all unreported rejections. A retry during iteration belongs to the next batch.
    pub fn take_key_conflicts(&mut self) -> impl Iterator<Item = KeyConflict> + use<> {
        std::mem::take(&mut self.conflicts)
            .into_iter()
            .map(|(_, error)| error)
    }

    /// Dispatch a click and check the resulting batch for rejected loops.
    pub fn try_click(&mut self, target: NodeId) -> Result<Vec<NodeId>, KeyConflict> {
        self.dispatch(target, "click", EventData::None);
        self.try_flush()
    }

    /// Dispatch from the target up through its ancestors, then apply the batch of signal writes.
    pub fn click(&mut self, target: NodeId) -> Vec<NodeId> {
        self.dispatch(target, "click", EventData::None);
        self.flush()
    }

    /// Register a built-in or custom event. Unknown names and stale targets return false.
    /// Use [Self::add_listener] when you need to remove the handler before unmount.
    pub fn listen(
        &mut self,
        target: NodeId,
        kind: impl Into<&'static str>,
        capture: bool,
        handler: impl FnMut(&mut DomEvent) + 'static,
    ) -> bool {
        self.register(target, kind.into(), capture, handler)
            .is_some()
    }

    /// Register on the capture or bubble path. Both phases run on the target.
    pub fn add_listener(
        &mut self,
        target: NodeId,
        kind: EventName,
        phase: ListenerPhase,
        handler: impl FnMut(&mut DomEvent) + 'static,
    ) -> Option<ListenerId> {
        self.register(
            target,
            kind.as_str(),
            phase == ListenerPhase::Capture,
            handler,
        )
    }

    fn register(
        &mut self,
        target: NodeId,
        kind: &'static str,
        capture: bool,
        handler: impl FnMut(&mut DomEvent) + 'static,
    ) -> Option<ListenerId> {
        self.node(target)?;
        if !EventName::is_supported(kind) {
            return None;
        }
        let id = ListenerId(target, self.next_listener);
        self.next_listener = self.next_listener.checked_add(1)?;
        self.listeners.entry(target).or_default().push(Listener {
            id,
            kind,
            capture,
            handler: Box::new(handler),
        });
        Some(id)
    }

    /// Drop exactly one handler. An unmounted or already removed registration is absent.
    pub fn remove_listener(&mut self, id: ListenerId) -> bool {
        let Some(listeners) = self.listeners.get_mut(&id.0) else {
            return false;
        };
        let Some(index) = listeners.iter().position(|l| l.id == id) else {
            return false;
        };
        listeners.remove(index);
        if listeners.is_empty() {
            self.listeners.remove(&id.0);
        }
        true
    }
    pub(crate) fn listens_on_path(&self, target: NodeId, kind: &str) -> bool {
        self.listener_on_path(target, kind).is_some()
    }
    pub(crate) fn listener_on_path(&self, target: NodeId, kind: &str) -> Option<NodeId> {
        std::iter::successors(Some(target), |&id| self.node(id)?.parent()).find(|id| {
            self.listeners
                .get(id)
                .is_some_and(|listeners| listeners.iter().any(|l| l.kind == kind))
        })
    }
    /// Deliver an event synchronously. Returns whether the target's default action may run.
    pub fn dispatch(
        &mut self,
        target: NodeId,
        kind: impl Into<&'static str>,
        data: EventData,
    ) -> bool {
        let kind = kind.into();
        EventName::is_supported(kind)
            && self.dispatch_at(target, kind, data, EventContext::default())
    }

    /// A missing or retired target returns None.
    pub fn dispatch_outcome(
        &mut self,
        target: NodeId,
        kind: EventName,
        data: EventData,
    ) -> Option<DispatchOutcome> {
        self.deliver(target, kind.as_str(), data, EventContext::default(), None)
            .map(|(outcome, _)| outcome)
    }
    pub(crate) fn dispatch_at(
        &mut self,
        target: NodeId,
        kind: &'static str,
        data: EventData,
        context: EventContext,
    ) -> bool {
        self.deliver(target, kind, data, context, None)
            .is_some_and(|(o, _)| !o.default_prevented)
    }

    pub(crate) fn deliver(
        &mut self,
        target: NodeId,
        kind: &'static str,
        data: EventData,
        context: EventContext,
        keyboard: Option<&crate::KeyInput>,
    ) -> Option<(DispatchOutcome, Option<crate::events::CaptureRequest>)> {
        self.node(target)?;
        if self.listeners.is_empty() && (kind != "click" || self.handlers.is_empty()) {
            return Some((DispatchOutcome::default(), None));
        }
        let path: Vec<_> =
            std::iter::successors(Some(target), |&id| self.node(id)?.parent()).collect();
        let mut event = DomEvent {
            kind,
            target,
            current_target: target,
            phase: Phase::Target,
            data,
            context,
            physical: keyboard.and_then(|k| k.physical.clone()),
            key_modifiers: keyboard.map(|k| k.modifiers),
            prevented: false,
            stopped: false,
        };
        for (&id, capture) in path
            .iter()
            .rev()
            .map(|id| (id, true))
            .chain(path.iter().map(|id| (id, false)))
        {
            if event.stopped && event.current_target != id {
                break;
            }
            event.current_target = id;
            event.phase = if id == target {
                Phase::Target
            } else if capture {
                Phase::Capture
            } else {
                Phase::Bubble
            };
            if let Some(listeners) = self.listeners.get_mut(&id) {
                for listener in listeners
                    .iter_mut()
                    .filter(|l| l.kind == kind && l.capture == capture)
                {
                    (listener.handler)(&mut event);
                }
            }
            if !capture
                && kind == "click"
                && let Some(handler) = self.handlers.get_mut(&id)
            {
                handler(ClickEvent {
                    target,
                    current_target: id,
                });
            }
        }
        Some((
            DispatchOutcome {
                default_prevented: event.prevented,
                propagation_stopped: event.stopped,
            },
            event.context.request,
        ))
    }
    pub(crate) fn set_attr(
        &mut self,
        id: NodeId,
        name: &'static str,
        value: Option<String>,
    ) -> bool {
        let Some(node) = id.key_for(self.id).and_then(|k| self.nodes.get_mut(k)) else {
            return false;
        };
        if node.attribute(name) == value.as_deref() {
            return false;
        }
        if let Some(value) = value {
            node.attributes.insert(name, Cow::Owned(value));
        } else {
            node.attributes.remove(name);
        }
        self.invalidate_state(id);
        #[cfg(feature = "canvas")]
        if name == "value" {
            self.last_value_edit = Some(id);
        }
        true
    }
    fn invalidate_state(&mut self, id: NodeId) {
        #[cfg(feature = "canvas")]
        {
            self.last_value_edit = None;
        }
        self.style_revision = self.style_revision.wrapping_add(1);
        if self.style_edits.len() == 64 {
            self.style_edits.pop_front();
        }
        self.style_edits.push_back(id);
    }
    pub fn subtree(&self, root: NodeId) -> Vec<NodeId> {
        let mut result = vec![];
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if let Some(n) = self.node(id) {
                result.push(id);
                stack.extend(n.children.iter().rev().copied());
            }
        }
        result
    }
    pub fn find_id(&self, root: NodeId, name: &str) -> Option<NodeId> {
        self.subtree(root)
            .into_iter()
            .find(|&id| self.node(id).unwrap().attribute("id") == Some(name))
    }
    /// Remove a subtree, dropping its subscriptions and handlers and invalidating every ID.
    pub fn unmount(&mut self, root: NodeId) -> bool {
        let Some(node) = self.node(root) else {
            return false;
        };
        if let Some(parent) = node.parent {
            self.node_mut(parent)
                .unwrap()
                .children
                .retain(|id| *id != root);
        }
        self.remove_subtree(root);
        true
    }

    fn remove_subtree(&mut self, root: NodeId) {
        // Dispatch before retiring the listeners, including for a keyed eviction.
        if let Some(session) = &self.device
            && std::iter::successors(Some(session.target), |&id| self.node(id)?.parent())
                .any(|id| id == root)
        {
            untracked(|| self.cancel_device());
        }
        if let Some(gesture) = self.gesture
            && std::iter::successors(Some(gesture.target), |&id| self.node(id)?.parent())
                .any(|id| id == root)
        {
            self.gesture = None;
            let kind = if gesture.auxiliary {
                "auxcancel"
            } else {
                "pointercancel"
            };
            untracked(|| {
                self.dispatch_at(
                    gesture.target,
                    kind,
                    EventData::Pointer {
                        pointer: gesture.pointer,
                        position: gesture.position,
                    },
                    EventContext {
                        button: None,
                        buttons: [false; 3],
                        ..gesture.context
                    },
                )
            });
        }
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            self.handlers.remove(&id);
            self.listeners.remove(&id);
            self.custom.remove(&id);
            self.tables.remove(&id);
            self.trees.remove(&id);
            self.docks.remove(&id);
            self.explorers.remove(&id);
            self.validation.remove(&id);
            self.selections.remove(&id);
            self.pending_radios.remove(&id);
            if !self.conflicts.is_empty() {
                self.conflicts.retain(|(node, _)| *node != id);
            }
            self.effects.remove(&id);
            #[cfg(feature = "canvas")]
            self.canvases.remove(&id);
            let node = self.nodes.remove(id.key_for(self.id).unwrap()).unwrap();
            stack.extend(node.children);
        }
    }
}

// Detached siblings are not yet owned by the parent's PendingMount. Roll
// them back together if a later factory fails before the order is committed.
struct StagedChildren<'a, 'k, K> {
    doc: &'a mut Document,
    roots: Vec<(&'k K, NodeId)>,
}
impl<K> Drop for StagedChildren<'_, '_, K> {
    fn drop(&mut self) {
        for (_, root) in self.roots.drain(..) {
            self.doc.remove_subtree(root);
        }
    }
}

// A binding or child factory can panic while mounting. Drop all nodes allocated for this mount.
struct PendingMount<'a> {
    doc: &'a mut Document,
    root: Option<NodeId>,
}
impl Drop for PendingMount<'_> {
    fn drop(&mut self) {
        if let Some(root) = self.root {
            self.doc.remove_subtree(root);
        }
    }
}
