//! Differential replay. Keep both documents live across edits and compare
//! document-local identities, including survivors of a rejected child mount.
use super::*;
use std::collections::HashMap;

const SIZE: [u32; 2] = [360, 200];
struct Fixture {
    v: InputView<'static>,
    pan: Signal<u32>,
    clip: Signal<&'static str>,
    order: Signal<Vec<u64>>,
    inner: Signal<Vec<u64>>,
    title: Signal<u32>,
    canvas: NodeId,
    field: NodeId,
    opener: NodeId,
    popup: NodeId,
    scroll: NodeId,
    ids: HashMap<NodeId, usize>,
}

impl Fixture {
    fn new(full: bool) -> Self {
        let pan = signal(0);
        let clip = signal("overflow:hidden;width:168px;height:112px");
        let order = signal(vec![1]);
        let inner = signal(vec![4, 4]);
        let title = signal(0);
        let (style, outer, nested, text) =
            (clip.clone(), order.clone(), inner.clone(), title.clone());
        let mut v = app(SIZE[0]).size(SIZE[0],SIZE[1]).mount(|| html! {
            <main style="display:flex">
                <section style="width:180px">
                    <button id="open" style="height:26px">"Tools"</button>
                    <div style={style.get()}>
                        <canvas id="drawing" width="168" height="112"/>
                    </div>
                    <menu id="popup" popover="" style="width:156px;height:70px;background:white">
                        <button role="menuitem">"Raise"</button>
                    </menu>
                </section>
                <aside id="scroll" style="width:156px;height:120px;overflow:auto">
                    <div style="height:132px">{text.get()}</div>
                    <input aria-label="Width" value="12" id="field" style="width:128px"/>
                    for k in outer.get() {
                        let inside = nested.clone();
                        html! {<section id={k}>
                            for j in if k == 3 { inside.get() } else { vec![] } {
                                html! {<span>{j}</span>}
                            }
                        </section>}
                    }
                    <div style="height:150px"/>
                </aside>
            </main>
        }).unwrap();
        let [canvas, field, opener, popup, scroll] =
            ["drawing", "field", "open", "popup", "scroll"]
                .map(|s| v.document.find_id(v.root, s).unwrap());
        let x = pan.clone();
        v.document
            .bind_interactive_canvas(canvas, 0., move || {
                let mut c = Canvas::new();
                let offset = x.get() as f32;
                c.fill_rect_region(
                    42,
                    Rect::new(offset, 8., 60., 70.),
                    Color([12, 83, 161, 255]),
                );
                c
            })
            .unwrap();
        v.force_full_refresh(full);
        v.try_refresh().unwrap();
        Self {
            v,
            pan,
            clip,
            order,
            inner,
            title,
            canvas,
            field,
            opener,
            popup,
            scroll,
            ids: HashMap::new(),
        }
    }

    fn step(&mut self, action: u32, value: u32) {
        let v = &mut self.v;
        let point = [50., 60.];
        let clipped = concat!(
            "overflow:hidden;border-radius:12px;width:116px;height:98px;",
            "transform:translateX(5px);opacity:0.8"
        );
        self.pan.set(value % 100);
        match action {
            0 => (),
            1 => {
                v.handle(InputEvent::Resize([
                    320. + (value % 41) as f32,
                    180. + (value % 21) as f32,
                ]))
                .unwrap();
            }
            2 => {
                v.layout.scroll_to(self.scroll, [0., (value % 206) as f32]);
            }
            3 => {
                v.handle(InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase: PointerPhase::Move,
                    position: [40. + (value % 100) as f32, 60.],
                })
                .unwrap();
            }
            4 => {
                assert!(v.show_popup(self.opener, self.popup).unwrap());
            }
            5 => {
                assert!(v.close_popup().unwrap());
            }
            6 => {
                assert!(v.focus_node(self.field).unwrap());
            }
            7 => {
                v.handle(InputEvent::Preedit("かな".into(), Some((3, 3))))
                    .unwrap();
            }
            8 => {
                v.handle(InputEvent::CancelIme).unwrap();
            }
            9 => self.clip.set(clipped),
            10 => self.clip.set("overflow:hidden;width:168px;height:112px"),
            11 => {
                v.handle(InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase: PointerPhase::Down,
                    position: point,
                })
                .unwrap();
                assert_eq!(v.captured(), Some(self.canvas));
            }
            12 => {
                v.handle(InputEvent::WindowBlur).unwrap();
                assert_eq!(v.captured(), None);
            }
            13 => {
                self.inner.set(vec![4, 4]);
                self.order.set(vec![2, 3, 1]);
                let before = v.document.subtree(v.root);
                assert!(matches!(
                    v.try_refresh(),
                    Err(silvan::Error::KeyConflict(_))
                ));
                assert_eq!(before, v.document.subtree(v.root));
                return;
            }
            14 => {
                self.inner.set(vec![4, 5]);
            }
            15 => {
                self.order.set(vec![1]);
            }
            16 => self.title.set(value),
            _ => unreachable!(),
        }
        if matches!(action, 0 | 2 | 9 | 10 | 14 | 15 | 16) {
            v.try_refresh().unwrap();
        }
        if action == 4 {
            let panel = v.layout.bounds(self.popup).unwrap();
            assert!(
                !panel
                    .intersect(v.layout.bounds(self.canvas).unwrap())
                    .is_empty()
            );
        }
        if action == 14 {
            assert!(v.document.find_id(v.root, "3").is_some());
        }
    }

    fn identities(&mut self) -> Vec<usize> {
        self.v
            .document
            .subtree(self.v.root)
            .into_iter()
            .map(|id| {
                let next = self.ids.len();
                *self.ids.entry(id).or_insert(next)
            })
            .collect()
    }

    fn id(&self, id: Option<NodeId>) -> Option<usize> {
        id.map(|id| self.ids[&id])
    }

    fn compare(&mut self, other: &mut Self, index: usize) {
        assert_eq!(self.identities(), other.identities(), "IDs at {index}");
        let (a, b) = (&self.v, &other.v);
        assert_eq!(self.id(a.focused()), other.id(b.focused()));
        assert_eq!(self.id(a.captured()), other.id(b.captured()));
        assert_eq!(self.id(a.active_popup()), other.id(b.active_popup()));
        assert_eq!(a.ime_area(), b.ime_area());
        let (ea, eb) = (
            a.editor(self.field).unwrap(),
            b.editor(other.field).unwrap(),
        );
        assert_eq!(
            (ea.value(), ea.caret(), ea.selection(), ea.composing()),
            (eb.value(), eb.caret(), eb.selection(), eb.composing())
        );
        assert_eq!(
            a.layout.scroll_offset(self.scroll),
            b.layout.scroll_offset(other.scroll)
        );
        for p in [[50., 60.], [130., 60.], [250., 52.], [5., 12.]] {
            assert_eq!(
                self.id(a.layout.hit_test(p)),
                other.id(b.layout.hit_test(p)),
                "hit {index}"
            );
            assert_eq!(a.canvas_hit(self.canvas, p), b.canvas_hit(other.canvas, p));
            assert_eq!(a.cursor_at(p), b.cursor_at(p));
        }
    }
}

pub(super) fn run() {
    let (mut a, mut b) = (Fixture::new(false), Fixture::new(true));
    let mut gpu = OffscreenRenderer::new(&a.v.scene(WHITE)).unwrap();
    let mut reference = OffscreenRenderer::new(&b.v.scene(WHITE)).unwrap();
    assert_eq!(gpu.adapter_info().name, reference.adapter_info().name);
    assert_eq!(gpu.adapter_info().backend, reference.adapter_info().backend);
    let mut seed = 0x0600_u32;
    let mut compared = 0;
    let mut counts = [0; 17];
    // Each cycle interleaves pan bursts with ordered discontinuities.
    // The seed controls offsets, viewport sizes and scroll destinations.
    for i in 1..=10_000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let pos = i % 100;
        let action = if pos < 80 && pos % 5 == 1 {
            pos / 5 + 1
        } else {
            0
        };
        counts[action as usize] += 1;
        a.step(action, seed);
        b.step(action, seed);
        a.compare(&mut b, i as usize);
        let sa = a.v.scene(WHITE);
        let sb = b.v.scene(WHITE);
        if action != 0 || pos == 0 {
            let ta = a.v.accessibility_tree(1.5);
            let tb = b.v.accessibility_tree(1.5);
            assert_eq!(ta.focus, tb.focus);
            assert_eq!(ta.nodes, tb.nodes, "semantics at {i}");
            let got = pixels(&mut gpu, &sa, SIZE);
            let expected = pixels(&mut reference, &sb, SIZE);
            assert!(got == expected, "pixel mismatch at {i}, action {action}");
            compared += 1;
        }
    }
    println!("replay\t{counts:?}\t{compared}\t{seed}");
}
