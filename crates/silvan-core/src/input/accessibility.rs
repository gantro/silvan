use super::*;
use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId as Aid, Role, TextPosition, TextSelection,
    Toggled, TreeId, TreeInfo, TreeUpdate,
};
use silvan_text::editor::stops;

fn bounds(r: Rect, s: f64) -> accesskit::Rect {
    accesskit::Rect::new(
        f64::from(r.x) * s,
        f64::from(r.y) * s,
        f64::from(r.x + r.width) * s,
        f64::from(r.y + r.height) * s,
    )
}
/// AccessKit nodes and synthetic text runs share a per-window ID namespace.
#[derive(Default)]
pub(super) struct SemanticIds {
    scale: std::cell::Cell<Option<f64>>,
    published_scale: std::cell::Cell<Option<f64>>,
    membership: Option<(NodeId, u64)>,
    dirty: std::cell::Cell<bool>,
    next: u64,
    nodes: HashMap<NodeId, (Aid, Vec<Aid>)>,
}
impl SemanticIds {
    #[cfg(feature = "devtools")]
    pub(super) fn reset_membership(&mut self) {
        self.membership = None;
    }
    pub(super) fn sync(
        &mut self,
        document: &Document,
        root: NodeId,
        controls: &[NodeId],
        editors: &HashMap<NodeId, Editor>,
        visuals: &HashMap<NodeId, Visual>,
    ) {
        self.dirty.set(true);
        let stamp = (root, document.structure_revision);
        let all = (self.membership != Some(stamp)).then(|| {
            self.nodes.retain(|id, _| document.node(*id).is_some());
            self.membership = Some(stamp);
            document.subtree(root)
        });
        let mut allocate = || {
            self.next = self
                .next
                .checked_add(1)
                .expect("accessibility IDs exhausted");
            Aid(self.next)
        };
        for &id in all.as_deref().unwrap_or(controls) {
            Counter::SemanticVisits.at(id, 1);
            let (_, runs) = self.nodes.entry(id).or_insert_with(|| (allocate(), vec![]));
            let count = editors.get(&id).map_or(0, |e| {
                if !e.composing()
                    && let Some(v) = visuals.get(&id)
                {
                    v.segments().len()
                } else {
                    e.value().split('\n').count()
                }
            });
            runs.resize_with(count, &mut allocate);
        }
    }
}
fn lines(value: &str) -> Vec<(usize, &str)> {
    let mut offset = 0;
    let mut lines = vec![];
    for line in value.split_inclusive('\n') {
        lines.push((offset, line));
        offset += line.len();
    }
    if value.is_empty() || value.ends_with('\n') {
        lines.push((offset, ""));
    }
    lines
}
fn text_offsets(s: &str) -> Vec<usize> {
    let mut out = vec![0];
    for end in stops(s).skip(1) {
        let start = *out.last().unwrap();
        if end - start > 255 {
            out.extend(s[start..end].char_indices().skip(1).map(|(i, _)| start + i));
        }
        out.push(end);
    }
    out
}
impl InputView<'_> {
    fn dock_divider(&self, id: NodeId) -> Option<(&crate::dock::Dock, usize)> {
        let node = self.attr(id, "data-dock-divider")?.parse().ok()?;
        let dock = std::iter::successors(Some(id), |&n| self.document.node(n)?.parent())
            .find_map(|root| self.document.docks.get(&root))?;
        Some((dock, node))
    }
    fn text_segments<'a>(&self, id: NodeId, displayed: &'a str) -> Vec<(usize, &'a str)> {
        let e = &self.editors[&id];
        if !e.composing()
            && let Some(v) = self.visuals.get(&id)
        {
            v.segments()
                .iter()
                .map(|s| {
                    let start = s.points.first().unwrap().0;
                    let end = s.points.last().unwrap().0;
                    (start, &displayed[start..end])
                })
                .collect()
        } else {
            lines(displayed)
        }
    }
    fn aid(&self, id: NodeId) -> Aid {
        self.semantics.nodes[&id].0
    }
    fn label(&self, id: NodeId, labels: &HashMap<&str, NodeId>) -> String {
        if let Some(label) = self.attr(id, "aria-label") {
            return label.into();
        }
        if let Some(name) = self.attr(id, "id")
            && let Some(&label) = labels.get(name)
        {
            return self.text_content(label);
        }
        if let Some(parent) =
            std::iter::successors(self.document.node(id).and_then(crate::Node::parent), |&n| {
                self.document.node(n)?.parent()
            })
            .find(|&n| self.tag(n) == Some("label") && self.attr(n, "for").is_none())
        {
            return self.text_content(parent);
        }
        if self.widget(id) == Widget::Button {
            return self
                .attr(id, "value")
                .map(str::to_owned)
                .unwrap_or_else(|| self.text_content(id));
        }
        self.attr(id, "title").unwrap_or_default().into()
    }
    /// Publish changes independently of explicit snapshot requests. A native
    /// adapter must request a complete tree when activated or reactivated.
    #[doc(hidden)]
    pub fn accessibility_dirty(&self, scale: f64) -> bool {
        self.semantics.dirty.get() || self.semantics.published_scale.get() != Some(scale)
    }

    #[doc(hidden)]
    pub fn publish_accessibility(&self, scale: f64) -> TreeUpdate {
        let tree = self.accessibility_tree(scale);
        self.semantics.published_scale.set(Some(scale));
        self.semantics.dirty.set(false);
        tree
    }

    /// A complete AccessKit update in physical window coordinates.
    pub fn accessibility_tree(&self, scale: f64) -> TreeUpdate {
        self.semantics.scale.set(Some(scale));
        let root = Aid(0);
        let mut nodes = vec![];
        let child = self.modal().unwrap_or(self.root);
        // Keep the first label in document order, even for a modal subtree.
        let mut labels = HashMap::new();
        for id in self.document.subtree(self.root) {
            if self.tag(id) == Some("label")
                && let Some(name) = self.attr(id, "for")
            {
                labels.entry(name).or_insert(id);
            }
        }
        let children = self.access_nodes(child, scale, &mut nodes, &labels);
        let mut window = Node::new(Role::Window);
        window.set_children(children);
        window.set_bounds(bounds(
            Rect::new(0., 0., self.viewport[0], self.viewport[1]),
            scale,
        ));
        nodes.push((root, window));
        let focus = self
            .focused()
            .map(|id| self.aid(id))
            .filter(|a| nodes.iter().any(|(id, _)| id == a))
            .unwrap_or(root);
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(root)),
            tree_id: TreeId::ROOT,
            focus,
        }
    }
    fn document_children(&self, id: NodeId, children: &mut Vec<NodeId>) {
        for &c in self.document.node(id).unwrap().children() {
            if self.document.node(c).unwrap().is_fragment() {
                self.document_children(c, children)
            } else {
                children.push(c)
            }
        }
    }
    fn access_nodes(
        &self,
        id: NodeId,
        scale: f64,
        out: &mut Vec<(Aid, Node)>,
        labels: &HashMap<&str, NodeId>,
    ) -> Vec<Aid> {
        let Some(dom) = self.document.node(id) else {
            return vec![];
        };
        if dom.attribute("aria-hidden") == Some("true") {
            return vec![];
        }
        if dom.is_fragment() || !self.layout.visible(id) {
            return dom
                .children()
                .iter()
                .flat_map(|&c| self.access_nodes(c, scale, out, labels))
                .collect();
        }
        let option = self.options.iter().find(|(o, _, _)| *o == id);
        let Some(rect) = option
            .map(|o| o.1)
            .or_else(|| self.layout.visible_bounds(id))
        else {
            return vec![];
        };
        let key = self.aid(id);
        let kind = self.widget(id);
        let validation = self.document.validation.get(&id);
        let tree_item = self.tree_item(id);
        let explorer = self.explorer_item(id);
        if let Some((root, key)) = tree_item
            && !self.document.trees[&root].is_visible(key)
        {
            return vec![];
        }
        let role = match kind {
            _ if self.document.trees.contains_key(&id)
                || self.document.explorers.contains_key(&id) =>
            {
                Role::Tree
            }
            Widget::Button if explorer.is_some() => Role::TreeItem,
            _ if tree_item.is_some() => Role::TreeItem,
            Widget::Text if let Some(field) = validation => {
                if field.numeric().is_some() {
                    Role::SpinButton
                } else if field.is_custom() {
                    Role::TextInput
                } else {
                    Role::DateInput
                }
            }
            Widget::Text => Role::TextInput,
            Widget::Password => Role::PasswordInput,
            Widget::Multiline => Role::MultilineTextInput,
            Widget::Check => Role::CheckBox,
            Widget::Radio => Role::RadioButton,
            Widget::Range => Role::Slider,
            Widget::Button if self.attr(id, "role") == Some("menuitemcheckbox") => {
                Role::MenuItemCheckBox
            }
            Widget::Button if self.attr(id, "role") == Some("menuitem") => Role::MenuItem,
            Widget::Button if self.attr(id, "role") == Some("tab") => Role::Tab,
            Widget::Button if self.attr(id, "role") == Some("separator") => Role::Splitter,
            Widget::Button => Role::Button,
            Widget::Select => Role::ComboBox,
            Widget::Other => match dom.tag() {
                _ if self.attr(id, "role") == Some("grid") => Role::Grid,
                _ if self.attr(id, "role") == Some("row") => Role::Row,
                _ if self.attr(id, "role") == Some("gridcell") => Role::GridCell,
                _ if self.attr(id, "role") == Some("rowheader") => Role::RowHeader,
                Some("table") if self.document.tables.contains_key(&id) => Role::Grid,
                Some("table") => Role::Table,
                Some("thead" | "tbody" | "tfoot") => Role::RowGroup,
                Some("tr") => Role::Row,
                Some("th") if dom.attribute("scope") == Some("row") => Role::RowHeader,
                Some("th") => Role::ColumnHeader,
                Some("td") if self.is_cell(id) => Role::GridCell,
                Some("td") => Role::Cell,
                _ if self.custom_action(id) => Role::Button,
                Some("canvas") => Role::Canvas,
                Some("dialog") => Role::Dialog,
                Some("menu") => Role::Menu,
                _ if self.attr(id, "role") == Some("toolbar") => Role::Toolbar,
                _ if self.attr(id, "role") == Some("tooltip") => Role::Tooltip,
                _ if self.attr(id, "role") == Some("status") => Role::Status,
                _ if dom.attribute("popover").is_some() => Role::Dialog,
                Some("option") => Role::ListBoxOption,
                Some("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => Role::Heading,
                Some("p") => Role::Paragraph,
                Some("main") => Role::Main,
                None => Role::Label,
                _ => Role::GenericContainer,
            },
        };
        let mut n = Node::new(role);
        if role == Role::Tab {
            n.set_selected(self.attr(id, "aria-selected") == Some("true"));
        }
        if role == Role::Splitter
            && let Some(value) = self
                .attr(id, "aria-valuenow")
                .and_then(|s| s.parse::<f64>().ok())
        {
            n.set_numeric_value(value);
            if let Some((dock, index)) = self.dock_divider(id)
                && let Some(d) = dock.divider(index)
            {
                n.set_min_numeric_value(d.min.into());
                n.set_max_numeric_value(d.max.into());
                n.set_numeric_value_step(1.);
                if !self.disabled(id) && d.max > d.min {
                    for action in [Action::SetValue, Action::Increment, Action::Decrement] {
                        n.add_action(action);
                    }
                }
            }
        }
        if let Some((root, key)) = explorer {
            let model = &self.document.explorers[&root];
            let Some(row) = model.row(key) else {
                return vec![];
            };
            n.set_level(row.level - 1);
            n.set_position_in_set(row.position);
            n.set_size_of_set(row.siblings);
            n.set_selected(model.is_selected(key));
            if role == Role::TreeItem {
                if row.branch {
                    n.set_expanded(row.expanded);
                    n.add_action(if row.expanded {
                        Action::Collapse
                    } else {
                        Action::Expand
                    });
                }
                let status = match row.children {
                    crate::ChildState::Loading(_) => "Loading".to_string(),
                    crate::ChildState::Failed(e) => format!("Failed: {e}"),
                    _ => if row.hidden { "Hidden" } else { "Visible" }.into(),
                };
                n.set_description(status);
            }
        }
        // AccessKit uses zero-based levels for both tree items and headings.
        if let Some((root, key)) = tree_item {
            let tree = &self.document.trees[&root];
            if let Some(level) = tree.level(key) {
                n.set_level(level - 1);
            }
            n.set_selected(tree.selected() == Some(key));
            if tree.is_branch(key) {
                let expanded = tree.is_expanded(key);
                n.set_expanded(expanded);
                if !self.disabled(id) {
                    n.add_action(if expanded {
                        Action::Collapse
                    } else {
                        Action::Expand
                    });
                }
            }
        }
        if role == Role::Heading
            && let Some(level) = dom.tag().and_then(|tag| tag[1..].parse::<usize>().ok())
        {
            n.set_level(level - 1);
        }
        n.set_bounds(bounds(rect, scale));
        if let Some(model) = self.document.tables.get(&id) {
            n.set_row_count(model.row_count() + 1);
            n.set_column_count(model.column_count());
            if let Some(active) = self.active_cell(id, model.active()).filter(|&id| {
                self.layout
                    .visible_bounds(id)
                    .is_some_and(|r| !r.is_empty())
            }) {
                n.set_active_descendant(self.aid(active));
            }
        } else if role == Role::Row
            && let Some(model) = self.table_for_row(id)
        {
            let key = dom.attribute("data-record").and_then(|s| s.parse().ok());
            n.set_row_index(key.and_then(|k| model.row_index(k)).map_or(0, |i| i + 1));
            if let Some(key) = key {
                n.set_selected(model.selected() == Some(key));
            }
        } else if matches!(role, Role::GridCell | Role::ColumnHeader)
            && let Some((root, pos)) = self.table_cell(id)
        {
            let model = &self.document.tables[&root];
            n.set_row_index(
                pos.record
                    .and_then(|k| model.row_index(k))
                    .map_or(0, |i| i + 1),
            );
            n.set_column_index(pos.column);
            if pos.record.is_none()
                && let Some((col, direction)) = model.sort()
                && col == pos.column
            {
                n.set_sort_direction(if direction == crate::SortDirection::Ascending {
                    accesskit::SortDirection::Ascending
                } else {
                    accesskit::SortDirection::Descending
                });
            }
        }
        if !self.disabled(id) && (self.is_cell(id) || self.custom_action(id)) {
            n.add_action(Action::Click);
        }
        let mut label = self.label(id, labels);
        if label.is_empty()
            && matches!(
                role,
                Role::ColumnHeader
                    | Role::RowHeader
                    | Role::GridCell
                    | Role::Cell
                    | Role::Tooltip
                    | Role::Status
            )
        {
            label = self.text_content(id);
        }
        if !label.is_empty() {
            n.set_label(label);
        }
        if role == Role::Status {
            n.set_live(accesskit::Live::Polite);
        }
        if let Some(text) = dom.text() {
            n.set_value(text);
        }
        if let Some(key) = self.attr(id, "aria-keyshortcuts").filter(|s| !s.is_empty()) {
            n.set_keyboard_shortcut(key);
        }
        if let Some(tip) = self.attr(id, "title").filter(|s| !s.is_empty()) {
            n.set_tooltip(tip);
        }
        if let Some(value) = self
            .attr(id, "aria-checked")
            .or_else(|| self.attr(id, "aria-pressed"))
            .filter(|s| matches!(*s, "true" | "false"))
        {
            n.set_toggled(if value == "true" {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        let enabled = !self.disabled(id);
        if !enabled {
            n.set_disabled();
        }
        if dom.attribute("required").is_some() {
            n.set_required();
        }
        if self.focusable(id) {
            n.add_action(Action::Focus);
            n.add_action(Action::ScrollIntoView);
        }
        if let (Some(limit), Some(offset)) =
            (self.layout.scroll_limit(id), self.layout.scroll_offset(id))
        {
            if limit[0] > 0. {
                n.set_scroll_x_min(0.);
                n.set_scroll_x_max(f64::from(limit[0]) * scale);
                n.set_scroll_x(f64::from(offset[0]) * scale);
            }
            if limit[1] > 0. {
                n.set_scroll_y_min(0.);
                n.set_scroll_y_max(f64::from(limit[1]) * scale);
                n.set_scroll_y(f64::from(offset[1]) * scale);
            }
            if limit.iter().any(|&n| n > 0.) {
                n.add_action(Action::SetScrollOffset);
            }
        }
        if self.modal() == Some(id) {
            n.set_modal();
        }
        let mut children = vec![];
        match kind {
            Widget::Text | Widget::Password | Widget::Multiline => {
                n.set_clips_children();
                let e = &self.editors[&id];
                // The parent, all descendant runs and their byte lengths must
                // describe the same masked string, including during composition.
                let displayed = e.display_value();
                n.set_value(displayed.as_ref());
                if let Some(field) = validation {
                    if let Some(message) = field.error() {
                        n.set_invalid(accesskit::Invalid::True);
                        n.set_description(message);
                    }
                    if field.has_step() && enabled && dom.attribute("readonly").is_none() {
                        n.add_action(Action::Increment);
                        n.add_action(Action::Decrement);
                    }
                    if let Some(number) = field.numeric() {
                        if let Some(value) = field.number_value() {
                            n.set_numeric_value(value);
                        }
                        if let Some(min) = number.min {
                            n.set_min_numeric_value(min);
                        }
                        if let Some(max) = number.max {
                            n.set_max_numeric_value(max);
                        }
                        n.set_numeric_value_step(number.step);
                        if enabled && dom.attribute("readonly").is_none() {
                            n.add_action(Action::Increment);
                            n.add_action(Action::Decrement);
                        }
                    }
                }
                if let Some(p) = dom.attribute("placeholder") {
                    n.set_placeholder(p);
                }
                if dom.attribute("readonly").is_some() {
                    n.set_read_only();
                } else if enabled {
                    n.add_action(Action::SetValue);
                    n.add_action(Action::ReplaceSelectedText);
                }
                if enabled {
                    n.add_action(Action::SetTextSelection);
                }
                let lines = self.text_segments(id, &displayed);
                let run_ids = &self.semantics.nodes[&id].1;
                let pos = |source| {
                    let byte = e.display_offset(source);
                    let mut row = lines.partition_point(|(start, _)| *start <= byte) - 1;
                    if !e.composing()
                        && let Some(v) = self.visuals.get(&id)
                    {
                        let i = v.caret_index(
                            byte,
                            self.caret_hint
                                .filter(|hint| hint.0 == id && source == e.caret()),
                        );
                        if let Some(point) = v.stops().get(i)
                            && let Some(visual_row) =
                                v.segments().iter().position(|s| s.points.contains(point))
                        {
                            row = visual_row;
                        }
                    }
                    let (start, line) = lines[row];
                    let offsets = text_offsets(line);
                    TextPosition {
                        node: run_ids[row],
                        character_index: offsets.partition_point(|&i| i < byte - start),
                    }
                };
                n.set_text_selection(TextSelection {
                    anchor: pos(e.anchor()),
                    focus: pos(e.caret()),
                });
                for (row, ((start, line), &run)) in lines.into_iter().zip(run_ids).enumerate() {
                    let offsets = text_offsets(line);
                    let mut text = Node::new(Role::TextRun);
                    text.set_value(line);
                    text.set_bounds(bounds(rect, scale));
                    text.set_character_lengths(
                        offsets
                            .windows(2)
                            .map(|p| (p[1] - p[0]) as u8)
                            .collect::<Vec<_>>(),
                    );
                    if !e.composing()
                        && let Some(v) = self.visuals.get(&id)
                    {
                        let segment = &v.segments()[row];
                        let same_line = |other: &super::text_layout::Segment| {
                            other.points[0].1.y == segment.points[0].1.y
                        };
                        if row > 0 && same_line(&v.segments()[row - 1]) {
                            text.set_previous_on_line(run_ids[row - 1]);
                        }
                        if let Some(next) = v.segments().get(row + 1)
                            && same_line(next)
                        {
                            text.set_next_on_line(run_ids[row + 1]);
                        }
                        let points: HashMap<_, _> = segment
                            .points
                            .iter()
                            .map(|&(byte, r)| (byte, v.scrolled(r)))
                            .collect();
                        let positions: Option<Vec<_>> = offsets
                            .iter()
                            .map(|i| points.get(&(start + i)).copied())
                            .collect();
                        if let Some(p) = positions
                            && let Some(first) = p.first()
                        {
                            let min = p.iter().map(|r| r.x).fold(first.x, f32::min);
                            let max = p.iter().map(|r| r.x).fold(first.x, f32::max);
                            let rtl = segment.rtl;
                            text.set_text_direction(if rtl {
                                accesskit::TextDirection::RightToLeft
                            } else {
                                accesskit::TextDirection::LeftToRight
                            });
                            let local = Rect::new(min, first.y, (max - min).max(1.), first.height)
                                .intersect(v.text_clip);
                            let (world, clipped) = self.layout.text_frame(id, local).unwrap();
                            let [a, b, c, d, e, f] = world.as_coeffs();
                            text.set_bounds(bounds(clipped, scale));
                            if world != kurbo::Affine::IDENTITY {
                                text.set_transform(accesskit::Affine::new([
                                    a,
                                    b,
                                    c,
                                    d,
                                    e * scale,
                                    f * scale,
                                ]));
                            }
                            text.set_character_positions(
                                p[..p.len() - 1]
                                    .iter()
                                    .map(|r| {
                                        if rtl {
                                            clipped.x + clipped.width - r.x
                                        } else {
                                            r.x - clipped.x
                                        }
                                    })
                                    .map(|x| x * scale as f32)
                                    .collect::<Vec<_>>(),
                            );
                            text.set_character_widths(
                                p.windows(2)
                                    .map(|pair| (pair[1].x - pair[0].x).abs() * scale as f32)
                                    .collect::<Vec<_>>(),
                            );
                        }
                    }
                    out.push((run, text));
                    children.push(run);
                }
            }
            Widget::Button => {
                if self.attr(id, "data-property-category").is_some() {
                    let open = self.attr(id, "aria-expanded") == Some("true");
                    n.set_expanded(open);
                    if enabled {
                        n.add_action(if open {
                            Action::Collapse
                        } else {
                            Action::Expand
                        });
                    }
                }
                if let Some(panel) = self.popup_target(id) {
                    let open = self
                        .layout
                        .popups
                        .iter()
                        .any(|p| p.anchor == id && p.panel == panel);
                    n.set_expanded(open);
                    n.set_has_popup(if self.tag(panel) == Some("menu") {
                        accesskit::HasPopup::Menu
                    } else {
                        accesskit::HasPopup::Dialog
                    });
                    if open {
                        n.push_controlled(self.aid(panel));
                    }
                    if enabled {
                        n.add_action(if open {
                            Action::Collapse
                        } else {
                            Action::Expand
                        });
                    }
                }
                if enabled && role != Role::Splitter {
                    n.add_action(Action::Click);
                }
            }
            Widget::Check | Widget::Radio => {
                n.set_toggled(if self.document.is_checked(id) {
                    Toggled::True
                } else {
                    Toggled::False
                });
                if enabled {
                    n.add_action(Action::Click);
                }
            }
            Widget::Range => {
                let (min, max, step, v) = self.range(id);
                n.set_numeric_value(v);
                n.set_min_numeric_value(min);
                n.set_max_numeric_value(max);
                n.set_numeric_value_step(step);
                if enabled {
                    for a in [Action::SetValue, Action::Increment, Action::Decrement] {
                        n.add_action(a);
                    }
                }
            }
            Widget::Select => {
                n.set_expanded(self.popup == Some(id));
                if self.popup == Some(id)
                    && let Some(o) = self
                        .highlighted(id)
                        .filter(|id| self.options.iter().any(|(o, _, _)| o == id))
                {
                    n.set_active_descendant(self.aid(o));
                }
                if let Some(o) = self.selected(id) {
                    n.set_value(self.text_content(o));
                }
                if enabled {
                    n.add_action(Action::Click);
                    n.add_action(if self.popup == Some(id) {
                        Action::Collapse
                    } else {
                        Action::Expand
                    });
                }
                if self.popup == Some(id) {
                    for o in self.options_for(id) {
                        children.extend(self.access_nodes(o, scale, out, labels));
                    }
                }
            }
            Widget::Other if option.is_some() => {
                n.set_label(self.text_content(id));
                n.set_selected(self.popup.and_then(|p| self.selected(p)) == Some(id));
                if enabled {
                    n.add_action(Action::Click);
                }
            }
            Widget::Other if self.document.explorers.contains_key(&id) => {
                n.set_multiselectable();
                let mut rows = vec![];
                self.document_children(id, &mut rows);
                let mut indices: HashMap<u64, usize> = HashMap::new();
                for row in rows {
                    let Some((_, k)) = self.explorer_item(row) else {
                        continue;
                    };
                    let Some(&aid) = self.access_nodes(row, scale, out, labels).first() else {
                        continue;
                    };
                    let parent = self.document.explorers[&id].row(k).and_then(|r| r.parent);
                    if let Some(index) = parent.and_then(|p| indices.get(&p)) {
                        out[*index].1.push_child(aid);
                    } else {
                        children.push(aid);
                    }
                    indices.insert(k, out.len() - 1);
                }
            }
            Widget::Other if role == Role::Tree => {
                // Layout uses flat keyed rows, while assistive navigation
                // follows the nested outline. Positions are zero-based in AccessKit.
                let tree = &self.document.trees[&id];
                let mut rows = vec![];
                self.document_children(id, &mut rows);
                let mut indices: HashMap<u64, usize> = HashMap::new();
                for row in rows {
                    let Some((_, key)) = self.tree_item(row) else {
                        continue;
                    };
                    if !tree.is_visible(key) {
                        continue;
                    }
                    let ids = self.access_nodes(row, scale, out, labels);
                    let Some(&aid) = ids.first() else {
                        continue;
                    };
                    let index = out.len() - 1;
                    let position =
                        if let Some(parent) = tree.parent(key).and_then(|k| indices.get(&k)) {
                            let node = &mut out[*parent].1;
                            let pos = node.children().len();
                            node.push_child(aid);
                            node.set_size_of_set(pos + 1);
                            pos
                        } else {
                            children.push(aid);
                            children.len() - 1
                        };
                    out[index].1.set_position_in_set(position);
                    indices.insert(key, index);
                }
                n.set_size_of_set(children.len());
            }
            Widget::Other => {
                let mut descendants = vec![];
                self.document_children(id, &mut descendants);
                descendants.sort_by_key(|&c| self.layout.paint_rank(c));
                for c in descendants {
                    children.extend(self.access_nodes(c, scale, out, labels));
                }
            }
        }
        if !children.is_empty() {
            n.set_children(children);
        }
        out.push((key, n));
        vec![key]
    }
    pub fn accessibility_action(&mut self, request: &ActionRequest) -> Result<bool, String> {
        if request.target_tree != TreeId::ROOT {
            return Ok(false);
        }
        let Some(id) = self
            .document
            .subtree(self.modal().unwrap_or(self.root))
            .into_iter()
            .find(|&id| self.aid(id) == request.target_node)
        else {
            return Ok(false);
        };
        if self.disabled(id) {
            return Ok(false);
        }
        if let Some(select) = self.popup
            && self.options.iter().any(|(option, _, _)| *option == id)
            && request.action == Action::Click
        {
            self.select(select, id);
            self.refresh_input(false)?;
            return Ok(true);
        }
        if let (Action::SetScrollOffset, Some(ActionData::SetScrollOffset(point))) =
            (request.action, &request.data)
        {
            let scale = self.semantics.scale.get().unwrap_or(1.);
            let changed = self
                .layout
                .scroll_to(id, [(point.x / scale) as f32, (point.y / scale) as f32]);
            if changed {
                self.refresh_input(false)?;
            }
            return Ok(changed);
        }
        if !self.focusable(id) {
            return Ok(false);
        }
        let kind = self.widget(id);
        let validation = self.document.validation.get(&id);
        let number = validation.is_some_and(|v| v.numeric().is_some() || v.has_step());
        if validation.is_some()
            && self.editors[&id].composing()
            && matches!(
                request.action,
                Action::SetValue
                    | Action::ReplaceSelectedText
                    | Action::Increment
                    | Action::Decrement
            )
        {
            return Ok(false);
        }
        match (request.action, &request.data) {
            (Action::Expand | Action::Collapse, _)
                if let Some((root, key)) = self.explorer_item(id) =>
            {
                if !self.document.explorers[&root]
                    .set_expanded(key, request.action == Action::Expand)
                {
                    return Ok(false);
                }
            }
            (Action::Expand | Action::Collapse, _)
                if let Some((root, key)) = self.tree_item(id) =>
            {
                let tree = &self.document.trees[&root];
                if !tree.is_visible(key)
                    || !tree.set_expanded(key, request.action == Action::Expand)
                {
                    return Ok(false);
                }
            }
            (Action::Expand | Action::Collapse, _)
                if self.attr(id, "data-property-category").is_some() =>
            {
                if (self.attr(id, "aria-expanded") == Some("true"))
                    == (request.action == Action::Expand)
                {
                    return Ok(false);
                }
                self.activate(id)?;
            }
            (Action::Expand | Action::Collapse, _) if let Some(panel) = self.popup_target(id) => {
                if request.action == Action::Expand {
                    return self.show_popup(id, panel);
                }
                return if self
                    .layout
                    .popups
                    .iter()
                    .any(|p| p.anchor == id && p.panel == panel)
                {
                    while self.layout.popup_open(panel) {
                        self.pop_panel();
                    }
                    self.refresh()?;
                    Ok(true)
                } else {
                    Ok(false)
                };
            }
            (Action::Focus, _) => self.focus(Some(id)),
            (Action::ScrollIntoView, _) => self.layout.reveal(id),
            (Action::Click, _)
                if self.is_cell(id)
                    || self.custom_action(id)
                    || matches!(
                        kind,
                        Widget::Button | Widget::Radio | Widget::Check | Widget::Select
                    ) =>
            {
                if self
                    .popup_target(id)
                    .is_some_and(|p| self.layout.popup_open(p))
                {
                    return self.close_popup();
                }
                self.focus(Some(id));
                self.activate(id)?;
            }
            (Action::Expand | Action::Collapse, _) if kind == Widget::Select => {
                self.focus(Some(id));
                if request.action == Action::Expand {
                    self.open_select(id);
                } else {
                    self.popup = None;
                }
            }
            (Action::SetValue, Some(ActionData::NumericValue(v)))
                if number && v.is_finite() && self.attr(id, "readonly").is_none() =>
            {
                self.focus(Some(id));
                if self.edit(id, Edit::SetValue(&v.to_string())) {
                    self.commit_field(id);
                }
            }
            (Action::Increment | Action::Decrement, _)
                if number && self.attr(id, "readonly").is_none() =>
            {
                self.focus(Some(id));
                self.step_field(id, request.action == Action::Increment);
            }
            (action @ (Action::SetValue | Action::Increment | Action::Decrement), data)
                if self.attr(id, "role") == Some("separator")
                    && let Some((dock, node)) = self.dock_divider(id) =>
            {
                let delta = match (action, data) {
                    (Action::Increment, _) => 1.,
                    (Action::Decrement, _) => -1.,
                    (_, Some(ActionData::NumericValue(v))) if v.is_finite() => {
                        let Some(current) = self
                            .attr(id, "aria-valuenow")
                            .and_then(|s| s.parse::<f32>().ok())
                        else {
                            return Ok(false);
                        };
                        *v as f32 - current
                    }
                    _ => return Ok(false),
                };
                if !dock.resize(node, delta) {
                    return Ok(false);
                }
                self.focus(Some(id));
            }
            (Action::SetValue, Some(ActionData::NumericValue(v)))
                if kind == Widget::Range && v.is_finite() =>
            {
                self.set_range(id, *v, true)
            }
            (Action::Increment | Action::Decrement, _) if kind == Widget::Range => {
                let (_, _, step, v) = self.range(id);
                self.set_range(
                    id,
                    v + if request.action == Action::Increment {
                        step
                    } else {
                        -step
                    },
                    true,
                );
            }
            (Action::SetValue | Action::ReplaceSelectedText, Some(ActionData::Value(v)))
                if self.editors.contains_key(&id) && self.attr(id, "readonly").is_none() =>
            {
                self.focus(Some(id));
                let value = self.field_text(id, v);
                if self.edit(
                    id,
                    if request.action == Action::SetValue {
                        Edit::SetValue(&value)
                    } else {
                        Edit::Replace(&value)
                    },
                ) && request.action == Action::SetValue
                    && self.document.validation.contains_key(&id)
                {
                    self.commit_field(id);
                }
            }
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(s)))
                if self.editors.contains_key(&id) =>
            {
                let displayed = self.editors[&id].display_value();
                let lines = self.text_segments(id, &displayed);
                let offset = |p: TextPosition| {
                    let row = self.semantics.nodes[&id]
                        .1
                        .iter()
                        .position(|&run| run == p.node)?;
                    let (start, line) = lines[row];
                    Some(start + text_offsets(line).get(p.character_index)?)
                };
                let (Some(a), Some(c)) = (offset(s.anchor), offset(s.focus)) else {
                    return Ok(false);
                };
                let e = &self.editors[&id];
                let selection = (e.source_offset(a), e.source_offset(c));
                self.focus(Some(id));
                self.editors
                    .get_mut(&id)
                    .unwrap()
                    .select(selection.0, selection.1);
                self.caret_hint = self.semantics.nodes[&id]
                    .1
                    .iter()
                    .position(|run| *run == s.focus.node)
                    .and_then(|row| {
                        let v = self.visuals.get(&id)?;
                        let point = v
                            .segments()
                            .get(row)?
                            .points
                            .iter()
                            .find(|(byte, _)| *byte == c)?;
                        let i = v.stops().iter().position(|p| p == point)?;
                        Some((id, c, i))
                    });
            }
            _ => return Ok(false),
        }
        self.refresh_input(false)?;
        Ok(true)
    }
}
