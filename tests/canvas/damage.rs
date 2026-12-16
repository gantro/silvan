use silvan::{
    App, Color, CustomElement, Font, MeasureConstraints, PaintCommand, Rect, canvas::Canvas, html,
    signal,
};
use std::{cell::Cell, rc::Rc};

const WHITE: Color = Color([255; 4]);

fn app() -> App<'static> {
    App::new().size(400, 200).font(
        Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )
        .unwrap(),
    )
}

fn inks(commands: &[PaintCommand]) -> Vec<u8> {
    let mut result = vec![];
    for command in commands {
        match command {
            PaintCommand::Group(_, children) => result.extend(inks(children)),
            PaintCommand::PaintRect(_, silvan::canvas::Paint::Solid(Color([r, 13, 71, 255]))) => {
                result.push(*r)
            }
            _ => (),
        }
    }
    result
}

#[test]
fn nested_drawings_keep_independent_slots_and_immutable_prior_frames() -> silvan::Result<()> {
    let mut v = app().mount(|| html! {
        <main style="overflow:hidden;width:320px;height:180px">
            <section style="transform:translateX(5px);opacity:0.6;border-radius:6px;overflow:hidden">
                <canvas id="a" width="40" height="20"/>
                <canvas id="b" width="40" height="20"/>
            </section>
        </main>
    })?;
    let [a, b] = ["a", "b"].map(|s| v.document.find_id(v.root, s).unwrap());
    let mut layer = Canvas::new();
    layer.fill_rect(Rect::new(0., 0., 8., 8.), Color([1, 13, 71, 255]));
    let shared = layer.finish();
    let other = shared.clone();
    let ink = signal(1_u8);
    let read = ink.clone();
    v.document.bind_canvas(a, move || other.clone()).unwrap();
    v.document
        .bind_canvas(b, move || {
            if read.get() == 1 {
                return shared.clone();
            }
            let mut c = Canvas::new();
            c.fill_rect(Rect::new(0., 0., 8., 8.), Color([read.get(), 13, 71, 255]));
            c.finish()
        })
        .unwrap();
    v.try_refresh()?;
    let first = v.scene(WHITE);
    #[cfg(feature = "accessibility")]
    let _ = v.publish_accessibility(1.);
    ink.set(2);
    v.document.try_flush().unwrap();
    v.try_refresh()?;
    assert_eq!(inks(&v.scene(WHITE).commands), [1, 2]);
    assert_eq!(inks(&first.commands), [1, 1]);
    #[cfg(feature = "accessibility")]
    {
        assert!(!v.accessibility_dirty(1.));
        assert!(v.accessibility_dirty(1.5));
        let _ = v.accessibility_tree(1.5);
        assert!(v.accessibility_dirty(1.5));
    }
    // Fall back to a full update when this view missed the entire journal.
    for n in 3..80 {
        ink.set(n);
        v.document.try_flush().unwrap();
    }
    v.try_refresh()?;
    assert_eq!(inks(&v.scene(WHITE).commands), [1, 79]);
    assert!(v.document.unmount(b));
    ink.set(80);
    v.try_refresh()?;
    assert_eq!(inks(&v.scene(WHITE).commands), [1]);
    Ok(())
}

#[test]
fn same_batch_text_size_stacking_and_control_kind_invalidate_reuse() -> silvan::Result<()> {
    let state = signal(false);
    let [box_style, width, kind, words, draw] = std::array::from_fn(|_| state.clone());
    let mut v = app().mount(|| html! {
        <main>
            <div style={if box_style.get() {"transform:translateX(50px);position:relative;z-index:2"} else {"position:relative;z-index:0"}}>
                <canvas width={if width.get(){80}else{40}} height="30" id="drawing"/>
            </div>
            <input type={if kind.get(){"checkbox"}else{"text"}} id="edit" value="original"/>
            <span>{if words.get() {"new text"} else {"old"}}</span>
        </main>
    })?;
    let [canvas, field] = ["drawing", "edit"].map(|s| v.document.find_id(v.root, s).unwrap());
    v.document
        .bind_interactive_canvas(canvas, 0., move || {
            let mut c = Canvas::new();
            c.fill_rect_region(
                u64::from(draw.get()),
                Rect::new(0., 0., 80., 30.),
                Color([3, 13, 71, 255]),
            );
            c
        })
        .unwrap();
    v.try_refresh()?;
    let _ = v.scene(WHITE);
    assert!(v.editor(field).is_some());
    let initial = v.layout.bounds(canvas).unwrap();
    state.set(true);
    v.try_refresh()?;
    let changed = v.layout.bounds(canvas).unwrap();
    assert_eq!(changed.width, 80.);
    assert_eq!(changed.x, initial.x + 50.);
    assert!(v.editor(field).is_none());
    assert_eq!(
        v.canvas_hit(canvas, [changed.x + 5., changed.y + 5.]),
        Some(1)
    );
    state.set(false);
    v.try_refresh()?;
    assert_eq!(v.layout.bounds(canvas), Some(initial));
    assert_eq!(v.editor(field).unwrap().value(), "original");
    Ok(())
}

struct Meter(Rc<Cell<u32>>);
impl CustomElement for Meter {
    fn revision(&self) -> u64 {
        self.0.get().into()
    }
    fn measure(&self, _: MeasureConstraints) -> [f32; 2] {
        [self.0.get() as f32, 20.]
    }
    fn paint(&self, _: [f32; 2], _: &mut Vec<PaintCommand>) {}
}

#[test]
fn intrinsic_revision_moves_canvas_during_pan() -> silvan::Result<()> {
    let width = Rc::new(Cell::new(25));
    let child = html! {<span/>}.with_custom_element(Meter(width.clone()))?;
    let pan = signal(0.);
    let read = pan.clone();
    let mut v = app().mount(|| html! {
        <main style="display:flex">child {child}<canvas id="view" width="60" height="30"/></main>
    })?;
    let id = v.document.find_id(v.root, "view").unwrap();
    v.document
        .bind_canvas(id, move || {
            let mut c = Canvas::new();
            c.fill_rect(Rect::new(read.get(), 0., 5., 5.), WHITE);
            c.finish()
        })
        .unwrap();
    v.try_refresh()?;
    let x = v.layout.bounds(id).unwrap().x;
    width.set(65);
    pan.set(5.);
    v.try_refresh()?;
    assert_eq!(v.layout.bounds(id).unwrap().x, x + 40.);
    Ok(())
}

#[test]
fn a_live_transition_advances_while_recordings_change() -> silvan::Result<()> {
    use silvan::{Cascade, Document, Interaction, LayoutTree, css};
    let mut doc = Document::new();
    let active = signal(false);
    let class = active.clone();
    let root = doc.mount(html! {
        <main class={if class.get() {"on"} else {""}}>
            <canvas id="target" width="32" height="16"/>
        </main>
    });
    let id = doc.find_id(root, "target").unwrap();
    let ink = signal(1);
    let read = ink.clone();
    doc.bind_canvas(id, move || {
        let mut c = Canvas::new();
        c.fill_rect(Rect::new(0., 0., 4., 4.), Color([read.get(), 13, 71, 255]));
        c.finish()
    })?;
    let sheet =
        css!("canvas {transition:transform 100ms linear} .on canvas {transform:translateX(60px)}");
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut layout = LayoutTree::new(Cascade::new(&[], &[sheet]), font);
    let update = |tree: &mut LayoutTree<'_>, doc: &Document, ms| {
        tree.update_at(
            doc,
            root,
            [160., 100.],
            Interaction::default(),
            std::time::Duration::from_millis(ms),
        )
        .unwrap();
        tree.bounds(id).unwrap().x
    };
    let start = update(&mut layout, &doc, 0);
    active.set(true);
    doc.try_flush().unwrap();
    update(&mut layout, &doc, 10);
    assert!(layout.animations_active());
    ink.set(2);
    doc.try_flush().unwrap();
    assert!((update(&mut layout, &doc, 60) - start - 30.).abs() < 0.01);
    ink.set(3);
    doc.try_flush().unwrap();
    assert!((update(&mut layout, &doc, 110) - start - 60.).abs() < 0.01);
    assert!(!layout.animations_active());
    Ok(())
}

#[test]
fn editor_splices_shift_later_drawings_and_css_changes_force_layout() -> silvan::Result<()> {
    let value = signal("101");
    let read = value.clone();
    let change = signal(1);
    let ink = change.clone();
    let mut v = app()
        .stylesheet(silvan::css!(
            "input {width:120px} input[value='wide'] {width:164px}"
        ))
        .mount(|| {
            html! {
                <main style="display:flex">
                    <input id="field" value={read.get()}/>
                    <canvas id="view" width="50" height="50"/>
                </main>
            }
        })?;
    let [field, id] = ["field", "view"].map(|name| v.document.find_id(v.root, name).unwrap());
    v.document.bind_canvas(id, move || {
        let mut c = Canvas::new();
        c.fill_rect(Rect::new(0., 0., 10., 10.), Color([ink.get(), 13, 71, 255]));
        c.finish()
    })?;
    v.focus_node(field)?;
    let x = v.layout.bounds(id).unwrap().x;
    let _ = v.scene(WHITE);
    for (i, text) in [(2, ""), (3, "12345"), (4, "wide")] {
        value.set(text);
        change.set(i);
        v.try_refresh()?;
        assert_eq!(inks(&v.scene(WHITE).commands), [i]);
        assert_eq!(v.editor(field).unwrap().value(), text);
    }
    assert_eq!(v.layout.bounds(id).unwrap().x, x + 44.);
    Ok(())
}

#[cfg(feature = "accessibility")]
#[test]
fn option_wheel_republishes_semantics_after_a_clean_frame() -> silvan::Result<()> {
    use silvan::{InputEvent, Modifiers};
    let mut v = app().mount(|| {
        html! {
            <main><select id="list" style="width:110px;height:30px">
                <option>"First"</option><option>"Second"</option><option>"Third"</option>
            </select></main>
        }
    })?;
    let list = v.document.find_id(v.root, "list").unwrap();
    assert!(v.focus_node(list)?);
    v.handle(InputEvent::Key {
        key: "Enter".into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
        text: None,
    })?;
    let before = v.publish_accessibility(1.);
    assert!(!v.accessibility_dirty(1.));
    let r = v.layout.bounds(list).unwrap();
    assert!(v.handle(InputEvent::Scroll {
        position: [r.x + 5., r.y + r.height + 6.],
        delta: [0., 10.]
    })?);
    assert!(v.accessibility_dirty(1.));
    assert_ne!(v.publish_accessibility(1.).nodes, before.nodes);
    Ok(())
}
