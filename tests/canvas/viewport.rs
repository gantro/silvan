#[path = "../../examples/viewport/view.rs"]
pub(super) mod view;

use silvan::{InputEvent, Modifiers, Pointer, PointerPhase, canvas::Point};

#[test]
fn cursor_zoom_repaints_the_pick_and_leaves_the_page_in_place() -> silvan::Result<()> {
    for scale in [1., 1.5, 2.] {
        let model = view::Viewport::new();
        let mut v = view::app()?.mount(|| model.root())?;
        model.bind(&mut v)?;
        v.refresh()?;
        let [canvas, inspector, next] =
            ["parts", "inspector", "next"].map(|id| v.document.find_id(v.root, id).unwrap());
        let text = v.document.node(inspector).unwrap().children()[0];
        let physical = [120. * scale, 110. * scale];
        let position = physical.map(|n| n / scale);
        let wheel = |dy| InputEvent::Scroll {
            position,
            delta: [0., dy],
        };
        let anchor = Point::new(120., 110.);
        #[cfg(feature = "headless")]
        let mut gpu = silvan::OffscreenRenderer::new(&v.scene(silvan::Color([255; 4])))?;
        for zoom in [1., 2.] {
            assert_eq!(model.selection.get(), [1]);
            for phase in [PointerPhase::Down, PointerPhase::Up] {
                v.handle(InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase,
                    position,
                })?;
            }
            assert_eq!(v.focused(), Some(canvas));
            assert_eq!(model.selection.get(), [0]);
            assert_eq!(model.camera.get().transform().inverse() * anchor, anchor);
            let expected = format!("Base  ·  {:.0}%", zoom * 100.);
            assert_eq!(
                v.document.node(text).unwrap().text(),
                Some(expected.as_str())
            );
            assert_eq!(
                v.document.node(next).unwrap().attribute("aria-label"),
                Some("Next part, currently Base")
            );
            #[cfg(feature = "accessibility")]
            assert!(
                v.accessibility_tree(scale.into())
                    .nodes
                    .iter()
                    .any(|(_, node)| node.role() == silvan::accesskit::Role::Button
                        && node.label() == Some("Next part, currently Base"))
            );
            #[cfg(feature = "headless")]
            {
                gpu.set_scene_at_scale(&v.scene(silvan::Color([255; 4])), scale)?;
                let width = (520. * scale) as u32;
                let pixels = gpu.render(width, (380. * scale) as u32, scale)?;
                // x=90 crosses the left edge when it moves from 100 to 80.
                let i = ((110. * scale) as usize * width as usize + (90. * scale) as usize) * 4;
                let expected = if zoom == 1. {
                    [20, 42, 61, 255]
                } else {
                    [64, 218, 186, 255]
                };
                assert_eq!(pixels[i..i + 4], expected);
            }
            if zoom == 1. {
                v.document.click(next);
                v.refresh()?;
                assert!(v.handle(wheel(-36.))?);
                assert_eq!(v.layout.scroll_offset(v.root), Some([0.; 2]));
                assert_eq!(model.zoom_level(), 2.);
            }
        }
        for (key, zoom) in [("+", 4.), ("-", 2.), ("0", 1.)] {
            v.handle(InputEvent::Key {
                key: key.into(),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::default(),
                text: None,
            })?;
            assert_eq!(model.zoom_level(), zoom);
        }
        assert!(v.handle(wheel(36.))?);
        assert_eq!(model.zoom_level(), 0.5);
        assert_eq!(v.layout.scroll_offset(v.root), Some([0.; 2]));
        assert!(v.handle_with_modifiers(
            wheel(36.),
            Modifiers {
                shift: true,
                ..Default::default()
            }
        )?);
        assert_eq!(model.zoom_level(), 0.5);
        assert_eq!(v.layout.scroll_offset(v.root), Some([0., 36.]));
    }
    Ok(())
}
