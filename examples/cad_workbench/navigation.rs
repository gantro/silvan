//! Application camera policy. No device driver or model history in navigation.
use super::*;
use silvan::{
    Affine, Command, CommandId, CommandScope, Commands, EventData, PointerPhase, PointerSampling,
    Rect,
    canvas::Canvas,
    devices::{DeviceEvent, DeviceInput, ExtraButton},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub pan: [f32; 2],
    pub rotation: [f32; 3],
    pub log_zoom: f32,
}

type DragStart = (Pose, [f32; 2]);
#[derive(Clone)]
pub struct Navigation {
    pub pose: Signal<Pose>,
    origin: Rc<Cell<Option<DragStart>>>,
    pub samples: Rc<Cell<usize>>,
    pub buttons: Rc<Cell<usize>>,
    pub trace: bool,
}
impl Navigation {
    pub fn new() -> Self {
        Self {
            pose: signal(Pose::default()),
            origin: Default::default(),
            samples: Default::default(),
            buttons: Default::default(),
            trace: std::env::args().any(|s| s == "--trace-input"),
        }
    }
    pub fn active(&self) -> bool {
        self.origin.get().is_some()
    }
    /// Project camera displacement to logical pixels for input replay checks.
    pub fn window_pan(&self, v: &InputView<'_>, canvas: NodeId) -> [f32; 2] {
        let [a, b, c, d, _, _] = v.layout.canvas_to_window(canvas).unwrap().as_coeffs();
        let [x, y] = self.pose.get().pan.map(f64::from);
        [(a * x + c * y) as f32, (b * x + d * y) as f32]
    }
    pub(super) fn begin_pan(&self, event: &mut silvan::DomEvent) {
        if let Some(point) = event.canvas_position() {
            event.claim_pointer(PointerSampling::LatestPerFrame);
            self.start(point);
        }
    }
    pub(super) fn move_pan(&self, event: &silvan::DomEvent, finish: bool) {
        if let Some(point) = event.canvas_position() {
            self.drag(point, finish);
        } else {
            self.cancel();
        }
    }
    fn start(&self, at: [f32; 2]) {
        self.origin.set(Some((self.pose.get(), at)));
    }
    fn drag(&self, p: [f32; 2], finish: bool) {
        if let Some((mut initial, at)) = self.origin.get() {
            for i in 0..2 {
                initial.pan[i] += p[i] - at[i];
            }
            self.pose.set(initial);
            if finish {
                self.origin.set(None);
            }
        }
    }
    pub(super) fn cancel(&self) {
        if let Some((initial, _)) = self.origin.take() {
            self.pose.set(initial);
        }
    }
    fn delta(&self, pan: [f32; 2], log_zoom: f32, angles: [f32; 3]) {
        self.pose.update(|p| {
            for (n, d) in p.pan.iter_mut().zip(pan) {
                *n = (*n + d).clamp(-2000., 2000.);
            }
            p.log_zoom = (p.log_zoom + log_zoom).clamp(-2., 2.);
            for (n, d) in p.rotation.iter_mut().zip(angles) {
                *n += d;
            }
        });
    }
    pub fn action(&self, key: &str) -> bool {
        if self.active() {
            return false;
        }
        match key {
            "Home" => self.pose.set(Pose::default()),
            "ArrowRight" => self.delta([8., 0.], 0., [0.; 3]),
            "ArrowLeft" => self.delta([-8., 0.], 0., [0.; 3]),
            "ArrowDown" => self.delta([0., 8.], 0., [0.; 3]),
            "ArrowUp" => self.delta([0., -8.], 0., [0.; 3]),
            "+" | "=" => self.delta([0.; 2], 0.15, [0.; 3]),
            "-" => self.delta([0.; 2], -0.15, [0.; 3]),
            "[" => self.delta([0.; 2], 0., [0., 0., -0.15]),
            "]" => self.delta([0.; 2], 0., [0., 0., 0.15]),
            _ => return false,
        }
        true
    }
    fn device(&self, event: &silvan::DomEvent) {
        let EventData::Device(evt) = event.data else {
            return;
        };
        use PointerPhase::*;
        if self.trace {
            println!("device {evt:?}");
        }
        self.samples.set(self.samples.get() + 1);
        match evt {
            DeviceEvent::Cancel => self.cancel(),
            DeviceEvent::Motion([x, y, z, rx, ry, rz]) => {
                if [x, y, z, rx, ry, rz] == [0.; 6] {
                    self.origin.set(None);
                    return;
                }
                if !self.active() {
                    self.start([0.; 2]);
                }
                self.delta(
                    [8. * x, 8. * y],
                    z * 0.12,
                    [rx * 0.12, ry * 0.12, rz * 0.12],
                );
            }
            DeviceEvent::Sample(DeviceInput::Button {
                button, pressed, ..
            }) => {
                if !pressed {
                    self.buttons.set(self.buttons.get() + 1);
                    self.action(match button {
                        ExtraButton::Back => "-",
                        ExtraButton::Forward => "+",
                        _ => "Home",
                    });
                }
            }
            DeviceEvent::Sample(DeviceInput::Trackpad { phase, zoom, .. })
            | DeviceEvent::Transform { phase, zoom, .. } => {
                let Some(pan) = event.canvas_pan() else {
                    return self.cancel();
                };
                if phase == Down {
                    self.start([0.; 2]);
                }
                self.delta(pan, zoom.ln(), [0.; 3]);
                if phase == Up {
                    self.origin.set(None);
                }
            }
            DeviceEvent::Sample(sample) => {
                let phase = match sample {
                    DeviceInput::Touch { phase, .. } => phase,
                    DeviceInput::Pen(p) => p.phase,
                    _ => unreachable!(),
                };
                let Some(point) = event.canvas_position() else {
                    return self.cancel();
                };
                match phase {
                    Down => self.start(point),
                    Move | Up => self.drag(point, phase == Up),
                    Cancel => self.cancel(),
                }
            }
        }
    }
    pub fn view(&self) -> View {
        let [
            press,
            motion,
            release,
            cancel,
            device,
            keys,
            wheel,
            pan,
            zoom,
            orbit,
            fit,
        ] = std::array::from_fn(|_| self.clone());
        html! {
            <div>
                <canvas class="plan" width="260" height="128" style="width:100%;height:128px"
                    tabindex="0" aria-label="Assembly view"
                    on:device={move |e|device.device(e)}
                    on:pointerdown={move |e|press.begin_pan(e)}
                    on:pointermove={move |e|motion.move_pan(e,false)}
                    on:pointerup={move |e|{release.move_pan(e,true);e.prevent_default();}}
                    on:pointercancel={move |_|cancel.cancel()}
                    on:wheel={move |e|if let Some([_,dy])=e.wheel_delta(){wheel.action(if dy<0.{"+"}else{"-"});e.prevent_default();}}
                    on:keydown={move |e|if let EventData::Key{key,modifiers,..}=&e.data && !modifiers.shortcut && !modifiers.alt && keys.action(key){e.prevent_default();}}/>
                <div class="camera-tools">
                    <button aria-label="Pan right" on:click={move |_|{pan.action("ArrowRight");}}>"Pan"</button>
                    <button aria-label="Zoom in" on:click={move |_|{zoom.action("+");}}>"Zoom"</button>
                    <button aria-label="Orbit" on:click={move |_|{orbit.action("]");}}>"Orbit"</button>
                    <button aria-label="Fit view" on:click={move |_|{fit.action("Home");}}>"Fit"</button>
                </div>
            </div>
        }
    }
}

pub fn setup(
    v: &mut InputView<'_>,
    a: &Sheet,
    b: &Sheet,
    commands: Commands,
) -> silvan::Result<()> {
    v.set_commands(commands)?;
    v.set_dead_zones([0.1; 6])?;
    for (panel, s) in [("1", a), ("2", b)] {
        let root = v
            .document
            .subtree(v.root)
            .into_iter()
            .find(|&id| v.document.node(id).unwrap().attribute("data-dock-panel") == Some(panel))
            .unwrap();
        let canvas = v
            .document
            .subtree(root)
            .into_iter()
            .find(|&id| v.document.node(id).unwrap().attribute("class") == Some("plan"))
            .unwrap();
        let pose = s.nav.pose.clone();
        let parts = s.parts.clone();
        let grid = s.grid.clone();
        v.document.bind_canvas(canvas, move || {
            let mut scene = Canvas::new();
            scene.fill_rect(Rect::new(0., 0., 260., 128.), Color([6, 25, 36, 255]));
            let mut layer = Canvas::new();
            for (i, key) in grid.selected().into_iter().take(3).enumerate() {
                if parts.row(key).is_some_and(|r| r.hidden) {
                    continue;
                }
                if let Some(width) = grid.value(key, WIDTH) {
                    let w = (width * 10.).clamp(12., 210.) as f32;
                    let y = i as f32 * 30. - 40.;
                    layer.fill_rect(Rect::new(-w / 2., y, w, 21.), Color([89, 213, 207, 255]));
                    layer.fill_rect(
                        Rect::new(3. - w / 2., y + 6., 6., 9.),
                        Color([6, 25, 36, 255]),
                    );
                }
            }
            let p = pose.get();
            let [rx, ry, rz] = p.rotation.map(f64::from);
            let m = Affine::translate((130. + p.pan[0] as f64, 64. + p.pan[1] as f64))
                * Affine::rotate(rz)
                * Affine::scale((p.log_zoom as f64).exp())
                * Affine::scale_non_uniform(ry.cos(), rx.cos());
            scene.draw_layer(m, &layer.retain());
            scene.finish()
        })?;
    }
    v.refresh()?;
    Ok(())
}

pub fn commands(a: &Sheet, b: &Sheet, dock: &Dock) -> Commands {
    let cmds = Commands::new();
    let [first, second] = [a.nav.clone(), b.nav.clone()];
    let d = dock.clone();
    cmds.register(
        Command::new(CommandId(71), "Fit view", CommandScope::Document),
        move |v| {
            v.cancel_input().unwrap();
            let nav = if d.placement(PanelId(1)).is_some_and(|p| p.content.is_some()) {
                &first
            } else {
                &second
            };
            nav.action("Home");
        },
    )
    .unwrap();
    let [first, second] = [a.status.clone(), b.status.clone()];
    let d = dock.clone();
    cmds.register(Command::new(CommandId(72),"Inspect input",CommandScope::Application),move |v|{
        let c=v.device_capabilities();
        let status=if d.placement(PanelId(1)).is_some_and(|p|p.content.is_some()){&first}else{&second};
        let seen=|yes|if yes{"seen"}else{"—"};
        status.set(format!("Observed · pen {} · pressure {} · tilt X {} Y {} · extra buttons {} · pan {} · zoom {} · two contacts {} · controller {}",
            seen(c.pen),seen(c.pressure),seen(c.tilt[0]),seen(c.tilt[1]),seen(c.extra_buttons),seen(c.trackpad_pan),seen(c.trackpad_zoom),seen(c.two_contacts),
            if c.controller_connected{"connected"}else{"absent, use keys"}));
    }).unwrap();
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;
    use silvan::{CanvasGroup, Paint, PaintCommand, Pointer, PointerPhase::*, canvas::Point};

    // Follow the center of the first plate in the actual retained drawing.
    fn plate(commands: &[PaintCommand]) -> Option<Point> {
        commands.iter().find_map(|cmd| {
            let PaintCommand::Group(group, children) = cmd else {
                return None;
            };
            if let CanvasGroup::Instance { transform, .. } = group
                && let Some(PaintCommand::PaintRect(r, Paint::Solid(Color([89, 213, 207, 255])))) =
                    children.first()
            {
                return Some(
                    *transform
                        * Point::new((r.x + r.width / 2.) as f64, (r.y + r.height / 2.) as f64),
                );
            }
            plate(children)
        })
    }

    fn center(v: &InputView<'_>, canvas: NodeId) -> [f32; 2] {
        let scene = v.scene(Color([255; 4]));
        let p = v.layout.canvas_to_window(canvas).unwrap() * plate(&scene.commands).unwrap();
        [p.x as f32, p.y as f32]
    }

    #[test]
    fn painted_plate_tracks_drag_through_canvas_scaling_and_zoom() -> silvan::Result<()> {
        let (a, b) = (Sheet::new(false, &THREE), Sheet::new(false, &[1000]));
        let (ui, _, commands) = root(&a, &b);
        let mut v = app()?.mount(|| ui)?;
        setup(&mut v, &a, &b, commands)?;
        let id = find(&v, "class", "plan");
        let pointer = |phase, position| InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase,
            position,
        };
        let mut widths = vec![];
        for width in [860., 1080., 1720.] {
            v.handle(InputEvent::Resize([width, 720.]))?;
            widths.push(v.layout.bounds(id).unwrap().width);
            a.nav.action("Home");
            a.nav.action("+");
            a.nav.action("]");
            v.refresh()?;
            let [x, y] = center(&v, id);
            v.handle(pointer(Down, [x, y]))?;
            assert_eq!(v.captured(), Some(id));
            for (phase, dx, dy) in [(Move, 35., 14.), (Move, -17., 6.), (Up, 11., 9.)] {
                let expected = [x + dx, y + dy];
                v.handle(pointer(phase, expected))?;
                let actual = center(&v, id);
                assert!(
                    (actual[0] - expected[0]).abs() < 0.001
                        && (actual[1] - expected[1]).abs() < 0.001,
                    "width {width}: expected {expected:?}, got {actual:?}"
                );
            }
            assert!(!a.nav.active() && v.captured().is_none());
        }
        assert!(widths[2] > widths[0] * 1.5, "{widths:?}");
        Ok(())
    }
}
