use super::*;
use silvan::{Color, PaintCommand};

fn shortcut(v: &mut InputView<'_>, key: &str, paste: Option<&str>) {
    key_event(
        v,
        key,
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        paste,
    );
}

fn glyphs(v: &InputView<'_>) -> Vec<(u32, u32)> {
    let scene = v.scene(Color([255; 4]));
    let mut glyphs = vec![];
    for command in &scene.commands {
        if let PaintCommand::DrawGlyphRun { run, .. } = command {
            glyphs.extend(run.glyphs.iter().map(|g| (g.id, g.cluster)));
        }
    }
    glyphs
}

// These fixtures contain only the field. Inspect every glyph, name and value,
// including descendant runs and the fallback path during composition.
fn masked(v: &InputView<'_>, visible: usize, committed: usize) {
    let reference = view(html! {<input value={"•".repeat(visible)}/>});
    let expected = glyphs(&reference);
    assert_eq!(expected.len(), visible);
    assert_eq!(glyphs(v), expected);
    #[cfg(feature = "accessibility")]
    {
        use silvan::accesskit::Role;
        let tree = v.accessibility_tree(1.5);
        let mask = "•".repeat(committed);
        let (_, field) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::PasswordInput)
            .unwrap();
        assert_eq!(field.label(), Some("Passphrase"));
        assert_eq!(field.value(), Some(mask.as_str()));
        let mut runs = String::new();
        for (id, node) in &tree.nodes {
            assert!(matches!(node.label(), None | Some("Passphrase")));
            let value = node.value().unwrap_or_default();
            assert!(value.chars().all(|c| c == '•'));
            if node.role() == Role::TextRun {
                assert!(field.children().contains(id));
                assert_eq!(node.character_lengths(), vec![3; value.chars().count()]);
                runs.push_str(value);
            }
        }
        assert_eq!(runs, mask);
    }
    #[cfg(not(feature = "accessibility"))]
    let _ = committed;
}

#[test]
fn edits_and_ime_use_source_graphemes_but_paint_only_masks() {
    let mut v = view(html! {<input type="PaSsWoRd" aria-label="Passphrase"/>});
    let field = v.root;
    v.focus_node(field).unwrap();
    key_event(&mut v, "A", true, Modifiers::default(), Some("A"));
    shortcut(&mut v, "v", Some("é\r\n👩‍💻"));
    assert_eq!(attr(&v, field, "value"), Some("Aé👩‍💻"));
    masked(&v, 3, 3);
    key(&mut v, "End");
    let end = v.ime_area().unwrap();
    key_event(
        &mut v,
        "ArrowLeft",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.editor(field).unwrap().selected_text(), "👩‍💻");
    let start = v.ime_area().unwrap();
    assert!(start.x < end.x);
    for command in ["c", "x"] {
        shortcut(&mut v, command, None);
        assert_eq!(v.pending_clipboard_text(), None);
        v.finish_clipboard_write(true).unwrap();
        assert_eq!(v.editor(field).unwrap().selected_text(), "👩‍💻");
    }

    let clause = "ö🔐";
    v.handle(InputEvent::Preedit(clause.into(), Some((0, clause.len()))))
        .unwrap();
    assert_eq!(v.editor(field).unwrap().visible_selection(), 6..12);
    assert!(v.ime_area().unwrap().x > end.x);
    masked(&v, 4, 3);
    v.handle(InputEvent::CancelIme).unwrap();
    assert_eq!(v.editor(field).unwrap().selected_text(), "👩‍💻");
    masked(&v, 3, 3);
    v.handle(InputEvent::Preedit(clause.into(), None)).unwrap();
    masked(&v, 4, 3);
    v.handle(InputEvent::Commit(clause.into())).unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "Aéö🔐");
    masked(&v, 4, 4);
    key(&mut v, "Backspace");
    // A click at the second marker must land after the combining sequence.
    let point = [start.x, start.y + start.height / 2.];
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(&mut v, Pointer::Mouse, phase, point);
    }
    assert_eq!(v.editor(field).unwrap().caret(), "Aé".len());
    key(&mut v, "Delete");
    key(&mut v, "Backspace");
    assert_eq!(v.editor(field).unwrap().value(), "A");
    masked(&v, 1, 1);

    // The IME can supply just the accent for the previous grapheme.
    v.handle(InputEvent::Preedit("\u{301}".into(), Some((0, 2))))
        .unwrap();
    assert_eq!(v.editor(field).unwrap().visible_selection(), 0..3);
    assert_eq!(
        v.editor(field).unwrap().presentation(),
        ("•".into(), Some(3), Some(0..3))
    );
    masked(&v, 1, 1);
    v.handle(InputEvent::Commit("\u{301}".into())).unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "A\u{301}");
    key(&mut v, "Backspace");
    masked(&v, 0, 0);
}

#[test]
fn password_casing_protects_literals_and_bound_types_in_both_templates() {
    for body in [
        html! {<input TYPE="password" aria-label="Passphrase" value="Test"/>},
        html! {<input Type="PaSsWoRd" aria-label="Passphrase" value="Test"/>},
        html! {<input type={"PASSWORD"} aria-label="Passphrase" value="Test"/>},
        silvan::html_file!("password_case.html", kind = "Password"),
    ] {
        let mut v = view(body);
        let field = v.root;
        v.focus_node(field).unwrap();
        masked(&v, 4, 4);
        shortcut(&mut v, "a", None);
        for command in ["c", "x"] {
            shortcut(&mut v, command, None);
            assert_eq!(v.pending_clipboard_text(), None);
            assert_eq!(v.editor(field).unwrap().selected_text(), "Test");
        }
        v.handle(InputEvent::Preedit("é".into(), None)).unwrap();
        masked(&v, 1, 4);
        v.handle(InputEvent::Commit("é".into())).unwrap();
        masked(&v, 1, 1);
        assert!(!v.editor(field).unwrap().can_undo());
        assert!(!v.editor(field).unwrap().can_redo());
    }
}

#[test]
fn changing_protection_clears_pending_transfers_and_composition() {
    let kind = signal("text");
    let read = kind.clone();
    let mut v =
        view(html! {<input aria-label="Passphrase" Type={move ||read.get()} value="Key42"/>});
    let field = v.root;
    v.focus_node(field).unwrap();
    let plain = glyphs(&v);
    for command in ["c", "x"] {
        shortcut(&mut v, "a", None);
        shortcut(&mut v, command, None);
        assert_eq!(v.pending_clipboard_text(), Some("Key42"));
        kind.set("PASSWORD");
        v.refresh().unwrap();
        assert_eq!(v.pending_clipboard_text(), None);
        v.finish_clipboard_write(true).unwrap();
        assert_eq!(v.editor(field).unwrap().selected_text(), "Key42");
        masked(&v, 5, 5);
        assert_ne!(glyphs(&v), plain);
        v.handle(InputEvent::Preedit("Private".into(), None))
            .unwrap();
        masked(&v, 7, 5);
        kind.set("text");
        v.refresh().unwrap();
        assert!(!v.editor(field).unwrap().composing());
        assert_eq!(glyphs(&v), plain);
        #[cfg(feature = "accessibility")]
        assert!(
            v.accessibility_tree(1.)
                .nodes
                .iter()
                .any(|(_, n)| n.role() == silvan::accesskit::Role::TextInput
                    && n.value() == Some("Key42"))
        );
    }
    shortcut(&mut v, "x", None);
    assert_eq!(v.pending_clipboard_text(), Some("Key42"));
    v.finish_clipboard_write(true).unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "");
}

#[test]
fn undo_cannot_restore_a_deleted_password_after_revealing_the_field() {
    let kind = signal("password");
    let read = kind.clone();
    let mut v = view(html! {<input type={move ||read.get()} aria-label="Passphrase"/>});
    let field = v.root;
    v.focus_node(field).unwrap();
    v.handle(InputEvent::Commit("Private".into())).unwrap();
    shortcut(&mut v, "a", None);
    key(&mut v, "Delete");
    shortcut(&mut v, "z", None);
    assert_eq!(v.editor(field).unwrap().value(), "");
    kind.set("text");
    v.refresh().unwrap();
    shortcut(&mut v, "z", None);
    assert_eq!(v.editor(field).unwrap().value(), "");
    assert!(glyphs(&v).is_empty());
}

#[test]
fn remount_discards_password_state_and_rebuilds_masked_runs() {
    let mounted = signal(true);
    let show = mounted.clone();
    let mut v = view(html! {<main>
        if show.get() { html! {<input id="secret" aria-label="Passphrase" type="password" value="Sample"/>} }
    </main>});
    let old = id(&v, "secret");
    masked(&v, 6, 6);
    v.focus_node(old).unwrap();
    v.handle(InputEvent::Commit("🔑".into())).unwrap();
    masked(&v, 7, 7);
    v.handle(InputEvent::WindowBlur).unwrap();
    masked(&v, 7, 7);
    mounted.set(false);
    v.refresh().unwrap();
    assert!(v.editor(old).is_none());
    assert!(glyphs(&v).is_empty());
    mounted.set(true);
    v.refresh().unwrap();
    let new = id(&v, "secret");
    assert_ne!(new, old);
    v.focus_node(new).unwrap();
    assert_eq!(v.editor(new).unwrap().value(), "Sample");
    masked(&v, 6, 6);
    shortcut(&mut v, "a", None);
    shortcut(&mut v, "c", None);
    assert_eq!(v.pending_clipboard_text(), None);
}

#[cfg(feature = "accessibility")]
#[test]
fn accessible_selection_maps_mask_positions_to_real_graphemes() {
    use silvan::accesskit::{
        Action, ActionData, ActionRequest, TextPosition, TextSelection, TreeId,
    };
    let mut v = view(html! {<input type="password" aria-label="Passphrase" value="Aé👩‍💻Z"/>});
    v.focus_node(v.root).unwrap();
    masked(&v, 4, 4);
    let tree = v.accessibility_tree(2.);
    let field = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .unwrap()
        .1;
    assert_eq!(field.text_selection().unwrap().focus.character_index, 4);
    let run = field.children()[0];
    let position = |character_index| TextPosition {
        node: run,
        character_index,
    };
    let request = |action, data| ActionRequest {
        action,
        data: Some(data),
        target_tree: TreeId::ROOT,
        target_node: tree.focus,
    };
    assert!(
        v.accessibility_action(&request(
            Action::SetTextSelection,
            ActionData::SetTextSelection(TextSelection {
                anchor: position(1),
                focus: position(3)
            }),
        ))
        .unwrap()
    );
    assert_eq!(v.editor(v.root).unwrap().selected_text(), "é👩‍💻");
    assert!(
        v.accessibility_action(&request(
            Action::ReplaceSelectedText,
            ActionData::Value("🔐".into()),
        ))
        .unwrap()
    );
    assert_eq!(v.editor(v.root).unwrap().value(), "A🔐Z");
    masked(&v, 3, 3);
}

#[cfg(all(feature = "headless", feature = "raster-text"))]
#[test]
fn rendered_password_pixels_match_literal_masks_at_both_scales()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let clear = Color([255; 4]);
    let protected = view(html! {<input type="password" value="Aé👩‍💻Z"/>});
    let reference = view(html! {<input value="••••"/>});
    let plain = view(html! {<input value="Test"/>});
    let mut gpu = silvan::OffscreenRenderer::new(&protected.scene(clear))?;
    for scale in [1, 2] {
        let mut render = |v: &InputView<'_>| {
            gpu.set_scene(&v.scene(clear))?;
            gpu.render(320 * scale, 240 * scale, scale as f32)
        };
        let pixels = render(&protected)?;
        assert!(pixels == render(&reference)?);
        assert!(pixels != render(&plain)?);
    }
    Ok(())
}
