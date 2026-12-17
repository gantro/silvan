#[path = "../examples/counter/component.rs"]
mod component;
#[path = "counter/recovery.rs"]
mod recovery;

use component::counter;
use silvan::{ClickEvent, Document, NodeId, html, signal};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn flush_reports_one_change_per_node_across_small_and_large_batches() {
    for count in [1, 7, 8, 9, 48] {
        let mut doc = Document::new();
        let source = signal(0);
        let ids: Vec<_> = (0..count)
            .map(|_| {
                let (a, b) = (source.clone(), source.clone());
                doc.mount(html! {
                    <div title={move || a.get().to_string()} class={move || b.get().to_string()}/>
                })
            })
            .collect();
        for value in [1, 2] {
            source.set(value);
            assert_eq!(doc.flush(), ids);
            assert!(doc.flush().is_empty());
        }
    }
}

#[test]
fn recycled_subscriptions_preserve_fifo_and_ignore_retired_queued_effects() {
    let mut doc = Document::new();
    let source = signal(0);
    let branch = signal(true);
    let calls = Rc::new(RefCell::new(vec![]));
    let mount = |doc: &mut Document, id: usize| {
        let (s, enabled, output) = (source.clone(), branch.clone(), calls.clone());
        doc.mount(html! {<span>{move || {
            output.borrow_mut().push(id);
            if id == 1 && !enabled.get() { 0 } else { s.get() + s.get() }
        }}</span>})
    };
    let ids = [0, 1, 2].map(|i| mount(&mut doc, i));
    branch.set(false);
    doc.flush();
    branch.set(true);
    doc.flush();
    calls.borrow_mut().clear();
    source.set(1);
    source.set(2);
    doc.flush();
    assert_eq!(*calls.borrow(), [0, 2, 1]);
    source.set(3);
    assert!(doc.unmount(ids[2]));
    let _new = mount(&mut doc, 3);
    calls.borrow_mut().clear();
    doc.flush();
    assert_eq!(*calls.borrow(), [0, 1]);
    calls.borrow_mut().clear();
    source.set(4);
    doc.flush();
    assert_eq!(*calls.borrow(), [3, 0, 1]);
}

fn subtree(doc: &Document, root: NodeId) -> Vec<NodeId> {
    let mut result = vec![root];
    for &child in doc.node(root).unwrap().children() {
        result.extend(subtree(doc, child));
    }
    result
}

#[test]
fn owned_children_mount_once_bubble_and_release_their_bindings_with_the_parent() {
    let count = signal(0);
    let read = count.clone();
    let write = count.clone();
    let lifetime = Rc::new(());
    let handler = lifetime.clone();
    let effect = lifetime.clone();
    let panel = html! {
        <button id="inner" on:click={move |_| {
            let _keep = &handler;
            write.update(|n| *n += 1);
        }}>{move || { let _keep = &effect; read.get() }}</button>
    };
    let mode = signal("compact");
    let read_mode = mode.clone();
    let section = silvan::html_file!(
        "counter/panel.html",
        mode = read_mode.get(),
        child = "Count",
        panel = panel,
    );
    let builds = Cell::new(0);
    let divider = || {
        builds.set(builds.get() + 1);
        html! { <hr/> }
    };
    let click = Rc::new(Cell::new(None));
    let seen = click.clone();
    let view = html! {
        <main on:click={move |e: ClickEvent| seen.set(Some((e.target, e.current_target)))}>
            "before" child { section } child { divider() } "after"
        </main>
    };
    assert_eq!(builds.get(), 1);
    let mut doc = Document::new();
    let root = doc.mount(view);
    let &[before, slot, rule, after] = doc.node(root).unwrap().children() else {
        panic!()
    };
    assert_eq!(doc.node(before).unwrap().text(), Some("before"));
    assert!(doc.node(slot).unwrap().is_fragment());
    let section = doc.node(slot).unwrap().children()[0];
    let &[header, nested, footer] = doc.node(section).unwrap().children() else {
        panic!()
    };
    let heading = doc.node(header).unwrap().children()[0];
    assert_eq!(doc.node(heading).unwrap().text(), Some("Count"));
    assert_eq!(doc.node(footer).unwrap().tag(), Some("footer"));
    assert!(doc.node(nested).unwrap().is_fragment());
    let button = doc.find_id(root, "inner").unwrap();
    assert_eq!(doc.node(nested).unwrap().children(), [button]);
    let text = doc.node(button).unwrap().children()[0];
    let hr = doc.node(rule).unwrap().children()[0];
    assert_eq!(doc.node(hr).unwrap().tag(), Some("hr"));
    assert_eq!(doc.node(after).unwrap().text(), Some("after"));

    let ids = subtree(&doc, root);
    assert_eq!(doc.click(button), [text]);
    assert_eq!(click.get(), Some((button, root)));
    assert_eq!(doc.node(text).unwrap().text(), Some("1"));
    mode.set("wide");
    assert_eq!(doc.flush(), [section]);
    assert_eq!(doc.node(section).unwrap().attribute("class"), Some("wide"));
    assert_eq!(subtree(&doc, root), ids);
    assert_eq!(builds.get(), 1);
    count.set(2);
    assert_eq!(Rc::strong_count(&lifetime), 3);
    assert!(doc.unmount(root));
    assert!(ids.iter().all(|&id| doc.node(id).is_none()));
    assert_eq!(Rc::strong_count(&lifetime), 1);
    assert!(doc.flush().is_empty());
    assert!(doc.click(button).is_empty());
    assert_eq!(count.get(), 2);
}

#[test]
fn keyed_children_keep_their_inner_nodes_until_eviction() {
    let order = signal(vec![1, 2]);
    let keys = order.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <ul>
            for key in keys.get() {
                let panel = html! { <button id={key}/> };
                html! { <li>child { panel }</li> }
            }
        </ul>
    });
    let list = doc.node(root).unwrap().children()[0];
    let rows = doc.node(list).unwrap().children().to_vec();
    let first = doc.find_id(root, "1").unwrap();
    let second = doc.find_id(root, "2").unwrap();
    order.set(vec![2, 1]);
    assert_eq!(doc.flush(), [list]);
    assert_eq!(doc.node(list).unwrap().children(), [rows[1], rows[0]]);
    assert_eq!(doc.find_id(rows[0], "1"), Some(first));
    assert_eq!(doc.find_id(rows[1], "2"), Some(second));
    order.set(vec![2]);
    doc.flush();
    assert!(doc.node(first).is_none());
    assert_eq!(doc.find_id(root, "2"), Some(second));
}

#[test]
fn file_backed_inspector_rebinds_its_hide_button_on_remount() {
    fn panel(visible: silvan::Signal<bool>) -> silvan::View {
        silvan::html_file!("counter/inspector.html", hide = move |_| visible.set(false))
    }

    let visible = signal(true);
    let is_visible = visible.clone();
    let hide = visible.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main>if is_visible.get() {
            html! { <section>child { panel(hide.clone()) }</section> }
        }</main>
    });
    let first = doc.find_id(root, "hide").unwrap();
    doc.click(first);
    assert!(doc.find_id(root, "inspector").is_none());
    visible.set(true);
    doc.flush();
    let second = doc.find_id(root, "hide").unwrap();
    assert_ne!(first, second);
    doc.click(first);
    assert!(visible.get());
    doc.click(second);
    assert!(!visible.get());
}

#[test]
fn clicking_the_example_updates_only_the_bound_text_in_the_original_mount() {
    let view = counter();
    let another = counter();
    assert!(std::ptr::eq(view.template(), another.template()));
    let mut doc = Document::new();
    let root = doc.mount(view);
    let other_root = doc.mount(another);
    let original = subtree(&doc, root);
    let heading = original
        .iter()
        .copied()
        .find(|&id| doc.node(id).unwrap().tag() == Some("h1"))
        .unwrap();
    let span = doc.find_id(root, "value").unwrap();
    let button = doc.find_id(root, "increment").unwrap();
    let first_child = |id| doc.node(id).unwrap().children()[0];
    let (title, value, label) = (first_child(heading), first_child(span), first_child(button));
    let other_value = first_child(doc.find_id(other_root, "value").unwrap());
    assert_eq!(doc.node(root).unwrap().attribute("class"), Some("counter"));
    assert_eq!(doc.node(heading).unwrap().tag(), Some("h1"));
    assert_eq!(doc.node(value).unwrap().parent(), Some(span));
    assert_eq!(doc.node(value).unwrap().text(), Some("0"));

    for (target, expected) in [(button, "1"), (label, "2"), (button, "3")] {
        assert_eq!(doc.click(target), [value]);
        assert_eq!(doc.node(value).unwrap().text(), Some(expected));
        assert_eq!(subtree(&doc, root), original);
        assert_eq!(doc.node(title).unwrap().text(), Some("Counter"));
        assert_eq!(doc.node(label).unwrap().text(), Some("Increment"));
        assert_eq!(doc.node(other_value).unwrap().text(), Some("0"));
        assert!(doc.flush().is_empty());
    }
}

#[test]
fn value_slots_batch_writes_track_current_reads_and_skip_unchanged_values() {
    let left = signal(1);
    let right = signal(2);
    let use_left = signal(true);
    let calls = Rc::new(Cell::new(0));
    let unrelated = Rc::new(Cell::new(0));
    let mut doc = Document::new();
    let root = {
        let (left, right, use_left) = (left.clone(), right.clone(), use_left.clone());
        let (calls, unrelated) = (calls.clone(), unrelated.clone());
        let parity = right.clone();
        let name = String::from("sample");
        doc.mount(html! {
            <div title={name} class={if parity.get() % 2 == 0 { "even" } else { "odd" }} data-value={
                calls.set(calls.get() + 1);
                if use_left.get() { left.get() } else { right.get() }
            }>
                {move || { unrelated.set(unrelated.get() + 1); "independent" }}
            </div>
        })
    };
    assert_eq!(doc.node(root).unwrap().attribute("data-value"), Some("1"));
    left.set(3);
    left.update(|n| *n += 1);
    right.set(6);
    assert_eq!(calls.get(), 1);
    assert_eq!(doc.flush(), [root]);
    assert_eq!(doc.node(root).unwrap().attribute("data-value"), Some("4"));
    assert_eq!(calls.get(), 2);
    use_left.set(false);
    assert_eq!(doc.flush(), [root]);
    assert_eq!(doc.node(root).unwrap().attribute("data-value"), Some("6"));
    left.set(7);
    assert!(doc.flush().is_empty());
    assert_eq!(calls.get(), 3, "old dependency should be detached");
    right.set(6);
    assert!(doc.flush().is_empty());
    assert_eq!(calls.get(), 4);
    right.set(9);
    assert_eq!(
        doc.flush(),
        [root],
        "class and data-value changed on the same node"
    );
    assert_eq!(doc.node(root).unwrap().attribute("class"), Some("odd"));
    assert_eq!(doc.node(root).unwrap().attribute("data-value"), Some("9"));
    assert_eq!(doc.node(root).unwrap().attribute("title"), Some("sample"));
    assert_eq!(unrelated.get(), 1);
}

#[test]
fn bubbling_batches_handlers_before_evaluating_text() {
    let value = signal(0);
    let inner = value.clone();
    let outer = value.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let inner_log = log.clone();
    let outer_log = log.clone();
    let reads = Rc::new(Cell::new(0));
    let tracked = reads.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <div on:click={move |e: ClickEvent| {
            outer_log.borrow_mut().push((e.target, e.current_target));
            outer.update(|n| *n += 1);
        }}>
            <button on:click={move |e: ClickEvent| {
                inner_log.borrow_mut().push((e.target, e.current_target));
                inner.update(|n| *n += 1);
            }}>
                {move || { tracked.set(tracked.get() + 1); value.get() }}
            </button>
        </div>
    });
    let button = doc.node(root).unwrap().children()[0];
    let text = doc.node(button).unwrap().children()[0];
    assert_eq!(doc.click(text), [text]);
    assert_eq!(doc.node(text).unwrap().text(), Some("2"));
    assert_eq!(reads.get(), 2);
    assert_eq!(*log.borrow(), [(text, button), (text, root)]);
}

#[test]
fn unmount_drops_handlers_and_pending_effects_and_invalidates_reused_keys() {
    let state = signal(0);
    let read = state.clone();
    let token = Rc::new(());
    let held_by_handler = token.clone();
    let held_by_effect = token.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <div><button on:click={move |_| { let _keep_alive = &held_by_handler; }}>
            {move || { let _keep_alive = &held_by_effect; read.get() }}
        </button></div>
    });
    let old_button = doc.node(root).unwrap().children()[0];
    let old_text = doc.node(old_button).unwrap().children()[0];
    state.set(7);
    assert_eq!(Rc::strong_count(&token), 3);
    assert!(doc.unmount(old_button));
    assert!(doc.node(root).unwrap().children().is_empty());
    assert!(!doc.unmount(old_button));
    assert_eq!(Rc::strong_count(&token), 1);
    let new_root = doc.mount(counter());
    let new_ids = subtree(&doc, new_root);
    assert!(!new_ids.contains(&old_text) && !new_ids.contains(&old_button));
    assert!(doc.node(old_text).is_none());
    assert!(doc.flush().is_empty());
    assert!(doc.click(old_button).is_empty());
    let value = doc
        .node(doc.find_id(new_root, "value").unwrap())
        .unwrap()
        .children()[0];
    assert_eq!(doc.node(value).unwrap().text(), Some("0"));
    assert_eq!(
        doc.click(doc.find_id(new_root, "increment").unwrap()),
        [value]
    );
}

#[test]
fn node_ids_belong_to_one_document() {
    let (mut a, mut b) = (Document::new(), Document::new());
    let ra = a.mount(counter());
    let rb = b.mount(counter());
    assert_ne!(ra, rb);
    assert!(b.node(ra).is_none());
    assert!(b.click(a.find_id(ra, "increment").unwrap()).is_empty());
    assert!(!b.unmount(ra));
    let value = b.node(b.find_id(rb, "value").unwrap()).unwrap().children()[0];
    assert_eq!(b.node(value).unwrap().text(), Some("0"));
}

#[test]
fn conditional_and_keyed_slots_reconcile_their_own_children() {
    let show = signal(false);
    let keys = signal(vec![1, 2]);
    let mounts = Rc::new(Cell::new(0));
    let mut doc = Document::new();
    let root = {
        let (show, keys, mounts) = (show.clone(), keys.clone(), mounts.clone());
        doc.mount(html! {
            <main>
                if show.get() { counter() }
                <hr/>
                for key in keys.get() {
                    mounts.set(mounts.get() + 1);
                    let clicks = signal(0);
                    let label = clicks.clone();
                    html! {
                        <button data-key={key} on:click={move |_| clicks.update(|n| *n += 1)}>
                            {move || label.get()}
                        </button>
                    }
                }
            </main>
        })
    };
    let &[conditional, rule, list] = doc.node(root).unwrap().children() else {
        panic!("expected three slots/elements")
    };
    assert!(doc.node(list).unwrap().is_fragment());
    assert!(doc.node(conditional).unwrap().children().is_empty());
    let &[first, second] = doc.node(list).unwrap().children() else {
        panic!("expected two rows")
    };
    let clicked_text = doc.node(second).unwrap().children()[0];
    assert_eq!(doc.click(second), [clicked_text]);
    show.set(true);
    keys.set(vec![2, 3, 1]);
    assert_eq!(doc.flush(), [conditional, list]);
    let visible = doc.node(conditional).unwrap().children()[0];
    let rows = doc.node(list).unwrap().children();
    let third = rows[1];
    assert_eq!(rows, [second, third, first]);
    assert_eq!(doc.node(third).unwrap().attribute("data-key"), Some("3"));
    assert_eq!(doc.node(clicked_text).unwrap().text(), Some("1"));
    assert_eq!(mounts.get(), 3);
    keys.set(vec![2, 3, 1]);
    show.set(true);
    assert!(doc.flush().is_empty());
    assert_eq!(doc.node(conditional).unwrap().children(), [visible]);
    assert_eq!(mounts.get(), 3);
    keys.set(vec![3, 2]);
    show.set(false);
    assert_eq!(doc.flush(), [list, conditional]);
    assert!(doc.node(first).is_none());
    assert!(doc.node(visible).is_none());
    assert_eq!(doc.node(list).unwrap().children(), [third, second]);
    assert_eq!(
        doc.node(root).unwrap().children(),
        [conditional, rule, list]
    );
    keys.set(vec![1, 2]);
    assert_eq!(doc.flush(), [list]);
    let new_first = doc.node(list).unwrap().children()[0];
    assert_ne!(new_first, first);
    assert_eq!(mounts.get(), 4);
}

#[test]
fn invalid_initial_keys_do_not_publish_any_partial_children() {
    let mut doc = Document::new();
    let calls = Rc::new(Cell::new(0));
    let builds = calls.clone();
    let retained = Rc::new(());
    let handler = retained.clone();
    let error = doc
        .try_mount(html! {
            <ol><button on:click={move |_| { let _ = &handler; }}/>
                for key in [2, 1, 2] {
                    builds.set(builds.get() + 1);
                    html! { <li>{key}</li> }
                }
            </ol>
        })
        .unwrap_err();
    assert_eq!((error.first_index, error.duplicate_index), (0, 2));
    assert_eq!(error.slot, 1);
    assert!(error.location.file().ends_with("counter.rs"));
    assert!(doc.node(error.fragment).is_none());
    assert_eq!(calls.get(), 0);
    assert_eq!(Rc::strong_count(&retained), 1);
    assert!(doc.try_flush().unwrap().is_empty());
}

#[test]
fn a_duplicate_key_is_rejected_before_changing_any_child() {
    let keys = signal(vec![1, 2]);
    let source = keys.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <ol>for key in source.get() { html! { <li>{key}</li> } }</ol>
    });
    let fragment = doc.node(root).unwrap().children()[0];
    let original = subtree(&doc, root);
    keys.set(vec![2, 1, 2]);
    let err = doc.try_flush().unwrap_err();
    assert_eq!((err.first_index, err.duplicate_index), (0, 2));
    assert_eq!(err.fragment, fragment);
    assert_eq!(subtree(&doc, root), original);
    keys.set(vec![2, 1]);
    assert_eq!(doc.flush(), [fragment]);
}

#[test]
fn the_window_hit_region_updates_only_the_number_glyph_run() {
    use silvan::PaintCommand;
    use silvan::{InputEvent, Pointer, PointerPhase::*};
    use std::sync::Arc;
    let mut view = component::app().unwrap().mount(counter).unwrap();
    let button = view.document.find_id(view.root, "increment").unwrap();
    let value = view.document.find_id(view.root, "value").unwrap();
    let text = view.document.node(value).unwrap().children()[0];
    let rect = view.layout.bounds(button).unwrap();
    let inside = [rect.x + rect.width / 2., rect.y + rect.height / 2.];
    let outside = [-1., -1.];
    let pointer = |phase, position| InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position,
    };
    for (phase, point) in [
        (Up, inside),
        (Down, outside),
        (Up, inside),
        (Down, inside),
        (Up, outside),
        (Down, inside),
        (Cancel, inside),
        (Up, inside),
    ] {
        view.handle(pointer(phase, point)).unwrap();
    }
    assert_eq!(view.document.node(text).unwrap().text(), Some("0"));
    let before = view.scene(component::PAPER);
    view.handle(pointer(Down, inside)).unwrap();
    view.handle(pointer(Up, inside)).unwrap();
    assert_eq!(view.document.node(text).unwrap().text(), Some("1"));
    let after = view.scene(component::PAPER);
    let mut changed = 0;
    let mut reused = 0;
    for (a, b) in before.commands.iter().zip(&after.commands) {
        if let (
            PaintCommand::DrawGlyphRun { run: old, .. },
            PaintCommand::DrawGlyphRun { run: new, .. },
        ) = (a, b)
        {
            if Arc::ptr_eq(old, new) {
                reused += 1;
            } else {
                changed += 1;
            }
        }
    }
    assert_eq!((changed, reused), (1, 2));
}

#[test]
fn nested_rejection_drops_staged_siblings_and_retries_on_inner_repair() {
    let mut doc = Document::new();
    let order = signal(vec![1]);
    let items = order.clone();
    let inner = signal(vec![4, 4]);
    let nested = inner.clone();
    let lifetime = Rc::new(());
    let keep = lifetime.clone();
    let progress = signal(0);
    let status = progress.clone();
    let root = doc
        .try_mount(html! {
            <main>
                for k in items.get() {
                    let token = keep.clone();
                    let read = nested.clone();
                    html! {<section id={k} on:click={move |_| { let _ = &token; }}>
                        for index in if k == 3 {read.get()} else {vec![]} {
                            html! {<span>{index}</span>}
                        }
                    </section>}
                }
                <p id="progress">{status.get()}</p>
            </main>
        })
        .unwrap();
    let before = doc.subtree(root);
    let first = doc.find_id(root, "1").unwrap();
    let refs = Rc::strong_count(&lifetime);
    order.set(vec![2, 3, 1]);
    progress.set(7);
    let error = doc.try_flush().unwrap_err();
    assert_eq!((error.first_index, error.duplicate_index), (0, 1));
    assert_eq!(doc.subtree(root), before);
    assert_eq!(Rc::strong_count(&lifetime), refs);
    let label = doc.find_id(root, "progress").unwrap();
    assert_eq!(
        doc.node(doc.node(label).unwrap().children()[0])
            .unwrap()
            .text(),
        Some("7")
    );
    inner.set(vec![4, 5]);
    doc.try_flush().unwrap();
    assert_eq!(doc.find_id(root, "1"), Some(first));
    assert!(doc.find_id(root, "2").is_some());
    assert!(doc.find_id(root, "3").is_some());
    assert_eq!(Rc::strong_count(&lifetime), refs + 2);
    doc.unmount(root);
    assert_eq!(Rc::strong_count(&lifetime), 1);
}
