//! Shared by the synthetic input test and the standalone desktop consumer.
use silvan::{EventData, InputEvent, InputView, KeyConflict, Modifiers, NodeId, prelude::*};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub struct Rows {
    pub keys: Signal<Vec<u32>>,
    calls: Rc<RefCell<Vec<u32>>>,
}

pub fn key(name: &str) -> InputEvent {
    InputEvent::Key {
        key: name.into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shortcut: name == "a",
            ..Default::default()
        },
        text: None,
    }
}

impl Rows {
    pub fn new() -> Self {
        Self {
            keys: signal(vec![1, 2]),
            calls: Rc::default(),
        }
    }

    pub fn view(self) -> View {
        let propose = self.keys.clone();
        let read = self.keys;
        let calls = self.calls;
        html! {
            <main style="width:300px;height:130px;overflow-y:scroll" on:keydown={move |event| {
                if matches!(&event.data, EventData::Key { key, .. } if key == "F6") {
                    event.prevent_default();
                    propose.set(vec![2, 1, 2]);
                }
            }}>
                <div style="height:36px"/>
                for k in read.get() {
                    let log = calls.clone();
                    html! {
                        <div id={format!("row-{k}")} style="height:40px">
                            <input id={format!("edit-{k}")} style="width:130px;height:26px"/>
                            <button id={format!("action-{k}")} on:click={move |_| log.borrow_mut().push(k)}>"Run"</button>
                        </div>
                    }
                }
                <div style="height:220px"/>
            </main>
        }
    }

    pub fn verify_retry(&self, v: &mut InputView<'_>, before: &Before) -> silvan::Result<()> {
        let ids = v.document.node(before.fragment).unwrap().children();
        assert_eq!(ids.len(), 3);
        assert_eq!(ids, [before.second, before.first, find(v, "row-3")]);
        before.check_editor(v);
        for k in [2, 1, 3] {
            let button = find(v, &format!("action-{k}"));
            v.document.try_click(button)?;
        }
        assert_eq!(*self.calls.borrow(), [2, 1, 3]);
        Ok(())
    }
}

fn find(v: &InputView<'_>, name: &str) -> NodeId {
    v.document.find_id(v.root, name).unwrap()
}

pub struct Before {
    fragment: NodeId,
    first: NodeId,
    second: NodeId,
    field: NodeId,
    subtree: Vec<NodeId>,
}

impl Before {
    pub fn edit(v: &mut InputView<'_>) -> silvan::Result<Self> {
        let field = find(v, "edit-1");
        assert!(v.focus_node(field)?);
        v.handle(InputEvent::Commit("unsaved".into()))?;
        v.handle(key("a"))?;
        assert!(v.layout.scroll_to(v.root, [0., 23.]));
        v.try_refresh()?;
        let first = find(v, "row-1");
        let before = Self {
            fragment: v.document.node(first).unwrap().parent().unwrap(),
            first,
            second: find(v, "row-2"),
            field,
            subtree: v.document.subtree(v.root),
        };
        before.check_editor(v);
        Ok(before)
    }

    fn check_editor(&self, v: &InputView<'_>) {
        assert_eq!(find(v, "edit-1"), self.field);
        assert_eq!(v.focused(), Some(self.field));
        let editor = v.editor(self.field).unwrap();
        assert_eq!(editor.value(), "unsaved");
        assert_eq!(editor.selection(), 0..7);
        assert_eq!(v.layout.scroll_offset(v.root), Some([0., 23.]));
    }

    pub fn verify_rejection(&self, v: &InputView<'_>, error: KeyConflict) {
        assert_eq!((error.first_index, error.duplicate_index), (0, 2));
        assert_eq!(error.fragment, self.fragment);
        assert_eq!(v.document.subtree(v.root), self.subtree);
        self.check_editor(v);
    }
}

#[test]
fn checked_input_preserves_a_live_edit_and_recovers() -> silvan::Result<()> {
    let rows = Rows::new();
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut v = App::new()
        .size(340, 170)
        .font(font)
        .mount(|| rows.clone().view())?;
    let before = Before::edit(&mut v)?;
    let Err(silvan::Error::KeyConflict(error)) = v.handle_outcome(key("F6")) else {
        panic!("missing rejection")
    };
    before.verify_rejection(&v, error);
    rows.keys.set(vec![2, 1, 3]);
    v.try_refresh()?;
    rows.verify_retry(&mut v, &before)
}
