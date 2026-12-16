//! Placement and command reuse for retained drawings inside a larger document.
use super::*;

#[derive(Default)]
pub(super) struct Recording {
    inputs: Option<StyleInputs>,
    revision: u64,
    // Only InputView::scene has a fixed control painter. LayoutTree::display_list
    // must never reuse commands containing a caret or other control state.
    scene: RefCell<Option<(Vec<PaintCommand>, Paths)>>,
}

impl Recording {
    pub(super) fn enabled(&self) -> bool {
        self.inputs.is_some()
    }
    pub(super) fn clear(&mut self) {
        self.inputs = None;
        *self.scene.get_mut() = None;
    }

    pub(super) fn reset(&mut self, doc: &Document, inputs: &StyleInputs) {
        self.clear();
        // A custom painter can change independently of its intrinsic revision.
        if !doc.canvases.is_empty() && doc.custom.is_empty() {
            self.inputs = Some(*inputs);
            self.revision = doc.canvas_revision;
        }
    }

    pub(super) fn scene(&self, clear: Color) -> Option<DisplayList> {
        let cached = self.scene.borrow();
        let (commands, _) = cached.as_ref()?;
        Some(DisplayList {
            clear,
            commands: commands.clone(),
        })
    }

    pub(super) fn store(&self, commands: &[PaintCommand], paths: Paths) {
        if self.inputs.is_some() {
            *self.scene.borrow_mut() = Some((commands.to_vec(), paths));
        }
    }
}

// Paths are recorded as the painter closes groups, inner index first.
// No pointer identity assumption: two canvases may share one command Arc.
#[derive(Default)]
pub(super) struct Paths {
    drawings: HashMap<NodeId, Vec<Vec<usize>>>,
    pub(super) controls: HashMap<NodeId, std::ops::Range<usize>>,
}

impl Paths {
    pub(super) fn record(&mut self, id: NodeId, offset: usize) {
        self.drawings.entry(id).or_default().push(vec![offset]);
    }

    pub(super) fn wrap(&mut self, start: usize, group: &CanvasGroup) {
        // Flat control spans can be replaced without rebuilding any other
        // node. Nested layers conservatively use normal control painting.
        self.controls.retain(|_, range| {
            if range.start < start {
                return true;
            }
            if matches!(group, CanvasGroup::Clip(ClipShape::Rect(_))) {
                range.start += 1;
                range.end += 1;
                return true;
            }
            false
        });
        for path in self.drawings.values_mut().flatten() {
            let offset = path.last_mut().unwrap();
            if *offset < start {
                continue;
            }
            if matches!(group, CanvasGroup::Clip(ClipShape::Rect(_))) {
                *offset += 1;
            } else {
                *offset -= start;
                path.push(start);
            }
        }
    }

    fn patch(&self, commands: &mut [PaintCommand], id: NodeId, drawing: &Arc<[PaintCommand]>) {
        for path in self.drawings.get(&id).into_iter().flatten() {
            let mut slice = &mut *commands;
            let (&leaf, ancestors) = path.split_first().unwrap();
            for &index in ancestors.iter().rev() {
                let PaintCommand::Group(_, children) = &mut slice[index] else {
                    unreachable!("retained group");
                };
                slice = Arc::make_mut(children);
            }
            let PaintCommand::Group(_, children) = &mut slice[leaf] else {
                unreachable!("retained canvas");
            };
            *children = drawing.clone();
            Counter::CanvasPatches.at(id, 1);
        }
    }
}

impl LayoutTree<'_> {
    // A native input's value is painted by the control, not the paragraph
    // projection. Still resolve selectors such as input[value="..."] before
    // allowing an isolated edit in the same batch as a camera move.
    pub(crate) fn refresh_field(
        &mut self,
        doc: &Document,
        id: NodeId,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
    ) -> Result<bool, String> {
        let Some(mut inputs) = self.recording.inputs else {
            return Ok(false);
        };
        if inputs.revision.wrapping_add(1) != doc.style_revision
            || !self.stable_environment(doc, root, viewport, interaction)
            || self.cascade.adjacent
            || !self.fixed_keys.is_empty()
            || !self
                .recording
                .scene
                .get_mut()
                .as_ref()
                .is_some_and(|(_, paths)| paths.controls.contains_key(&id))
            || self.placements(id).count() != 1
            || !self.nodes[&id].children.is_empty()
        {
            return Ok(false);
        }
        inputs.revision = doc.style_revision;
        let old = self.nodes[&id].style.clone();
        self.timeline.begin_update(self.timeline.epoch.elapsed());
        let cacheable = self.update_styles(doc, &inputs)?;
        self.projection = None;
        if !cacheable
            || self.nodes[&id].style != old
            || self.timeline.active()
            || self.tree.dirty(self.canvas).unwrap()
        {
            return Ok(false);
        }
        self.style_inputs = Some(inputs);
        self.recording.inputs = Some(inputs);
        Ok(true)
    }

    pub(crate) fn patch_field(&mut self, id: NodeId, replacement: &[PaintCommand]) {
        let Some((commands, paths)) = self.recording.scene.get_mut() else {
            return;
        };
        let range = paths.controls[&id].clone();
        commands.splice(range.clone(), replacement.iter().cloned());
        let end = range.start + replacement.len();
        for path in paths.drawings.values_mut().flatten() {
            let index = path.last_mut().unwrap();
            if *index >= range.end {
                *index = *index - range.end + end;
            }
        }
        for span in paths.controls.values_mut() {
            if span.start >= range.end {
                *span = span.start - range.end + end..span.end - range.end + end;
            }
        }
        paths.controls.get_mut(&id).unwrap().end = end;
        Counter::PaintedNodes.at(id, 1);
    }

    pub(crate) fn invalidate_controls(&mut self) {
        *self.recording.scene.get_mut() = None;
    }

    fn stable_environment(
        &self,
        doc: &Document,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
    ) -> bool {
        let Some(old) = self.recording.inputs else {
            return false;
        };
        if self.recording.revision == doc.canvas_revision
            || self.style_inputs.is_none()
            || self.text_revision != doc.text_revision
            || old.root != root
            || doc.node(root).is_none()
            || old.structure_revision != doc.structure_revision
            || old.env.viewport != viewport
            || old.env.interaction != interaction
            || old.env.keyboard_focus != self.keyboard_focus
            || old.env.reduced_motion != self.reduced_motion
            || old.env.scheme != self.theme()
            || old.modal != self.modal
            || old.popup != self.popups.last().copied()
            || old.scrollbar_width != self.scrollbar_width
            || old.overlay_bars != self.overlay_bars
            || self.timeline.active()
            || !doc.custom.is_empty()
        {
            return false;
        }
        doc.drawings_since(self.recording.revision).is_some()
    }

    pub(crate) fn refresh_drawings(
        &mut self,
        doc: &Document,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
    ) -> bool {
        if !self.stable_environment(doc, root, viewport, interaction)
            || self.recording.inputs.unwrap().revision != doc.style_revision
        {
            return false;
        }
        let Some(edits) = doc.drawings_since(self.recording.revision) else {
            return false;
        };
        for id in edits {
            let Some(binding) = doc.canvases.get(&id) else {
                continue;
            };
            if !self.nodes.contains_key(&id) {
                continue;
            }
            if self.drawings.insert(id, binding.drawing.clone()).is_none() {
                // First binding adds a command at a previously empty position.
                self.invalidate_controls();
            }
            if let Some((commands, paths)) = self.recording.scene.get_mut() {
                paths.patch(commands, id, &binding.drawing);
            }
        }
        self.recording.revision = doc.canvas_revision;
        true
    }
}
