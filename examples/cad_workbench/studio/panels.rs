use super::*;
use silvan::{EditorTransfer, WindowOpener, property_grid};
use ui::INSPECTOR;

const CHILD: DockWindowId = DockWindowId(91);

#[derive(Default)]
pub struct Inspector {
    pub window: Option<WindowHandle<Message>>,
    pending: bool,
    transfer: Rc<RefCell<Option<(String, EditorTransfer)>>>,
}

fn area() -> WorkArea {
    WorkArea {
        monitor: 1,
        bounds: Rect::new(0., 0., 1920., 1080.),
        scale: 1.,
    }
}

pub fn width(v: &InputView<'_>) -> NodeId {
    find(v, "data-property-input", "1")
}

fn transfer(v: &mut InputView<'_>) -> Option<(String, EditorTransfer)> {
    let id = v
        .focused()
        .into_iter()
        .chain(v.document.subtree(v.root))
        .find(|&id| {
            v.document
                .node(id)
                .is_some_and(|node| node.attribute("data-property-input").is_some())
                && v.editor(id).is_some()
        })?;
    let property = v
        .document
        .node(id)?
        .attribute("data-property-input")?
        .to_owned();
    Some((property, v.editor_transfer(id)?))
}

fn restore(
    v: &mut InputView<'_>,
    (property, state): (String, EditorTransfer),
) -> silvan::Result<()> {
    let id = find(v, "data-property-input", &property);
    v.restore_editor(id, &state)?;
    v.focus_node(id)?;
    Ok(())
}

impl Inspector {
    pub fn detach(
        &mut self,
        opener: &WindowOpener<'static, Message>,
        s: &Studio,
        v: &mut InputView<'_>,
        owner: &WindowHandle<Message>,
        auto: bool,
    ) -> silvan::Result<()> {
        if self.pending {
            return Ok(());
        }
        if let Some(child) = &self.window {
            child.request_close()?;
            return Ok(());
        }
        let placement = owner.placement().ok_or("Missing workbench placement")?;
        let display = placement.monitor.unwrap_or_else(area);
        let dock = s.dock.clone();
        let panel = dock.placement(INSPECTOR).ok_or("Missing inspector panel")?;
        let bounds = placement.floating_bounds(panel.content.unwrap_or(panel.tab), [430., 620.]);
        let ticket = dock
            .prepare_detach(INSPECTOR, CHILD, display.monitor, bounds, &[display])
            .map_err(|e| e.to_string())?;
        let bounds = ticket.destination.bounds;
        let ticket = RefCell::new(Some(ticket));
        v.prepare_transfer();
        let stage = opener
            .clone()
            .with_floating_panel()
            .with_close_handler(|| Message::Return)
            .with_handoff(move |from, to| {
                if let Some(state) = transfer(from) {
                    restore(to, state)?;
                }
                dock.commit_detach(ticket.take().ok_or("Expired handoff")?)
                    .map_err(|e| e.to_string())?;
                Ok(())
            });
        let grid = s.sheet.grid.clone();
        let parent = owner.clone();
        let returning = self.transfer.clone();
        let model = grid.clone();
        let mut revision = grid.revision();
        let mut first = true;
        stage.request_open(
            owner,
            move |a| {
                a.size(bounds.width.round() as u32, bounds.height.round() as u32)
                    .position(bounds.x, bounds.y)
                    .title("Silvan   /   Floating inspector")
            },
            move || property_grid(&grid),
            move |e, v, _| {
                match e {
                    InputWindowEvent::Presented if first && auto => {
                        first = false;
                        // The first native paint can precede activation. Exercise
                        // the saved focus target without assigning one here.
                        v.handle(InputEvent::WindowFocus)?;
                        let id = width(v);
                        assert_eq!(v.editor(id).unwrap().value(), "17 mm");
                        assert_eq!(v.focused(), Some(id));
                        assert!(parent.send(Message::Split));
                    }
                    InputWindowEvent::Presented if model.revision() != revision => {
                        revision = model.revision();
                        parent.send(Message::Sync);
                    }
                    InputWindowEvent::Message(Message::Sync) => return Ok(WindowAction::Refresh),
                    InputWindowEvent::Message(Message::Return) => {
                        returning.replace(transfer(v));
                        parent.send(Message::Redock);
                        return Ok(WindowAction::Close);
                    }
                    _ => {}
                }
                Ok(WindowAction::Keep)
            },
            Message::Created,
        )?;
        self.pending = true;
        Ok(())
    }
    pub fn created(&mut self, result: silvan::OpenResult<Message>) -> silvan::Result<()> {
        self.pending = false;
        self.window = Some(result?.ok_or("Inspector cancelled")?);
        Ok(())
    }
    pub fn redock(&mut self, s: &Studio, v: &mut InputView<'_>, auto: bool) -> silvan::Result<()> {
        let retired = self.window.take().ok_or("Missing floating window")?;
        assert!(!retired.send(Message::Return));
        let dock = &s.dock;
        if auto {
            let other = WorkArea {
                monitor: 2,
                bounds: Rect::new(1920., 0., 1920., 1080.),
                scale: 2.,
            };
            let r = Rect::new(2000., 100., 430., 620.);
            dock.reposition(CHILD, 2, r, &[area(), other])
                .map_err(|e| e.to_string())?;
            let snapshot = dock.snapshot();
            assert_eq!(
                other.physical_size(dock.layout().floating[0].bounds),
                [860, 1240]
            );
            assert!(
                dock.restore(&snapshot, &[area()])
                    .map_err(|e| e.to_string())?
            );
            let f = dock.layout().floating[0];
            assert_eq!(f.monitor, 1);
            assert!(f.bounds.x + f.bounds.width <= 1920.);
        }
        dock.redock(CHILD).map_err(|e| e.to_string())?;
        v.refresh()?;
        if let Some(state) = self.transfer.take() {
            restore(v, state)?;
        }
        Ok(())
    }
}
