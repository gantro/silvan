use silvan::{
    Cascade, Document, Font, InputEvent, InputView, LayoutTree, TextRenderMode, css, html,
    virtual_list,
};

#[test]
fn hundred_thousand_rows_scroll_resize_shrink_and_keep_overlapping_ids() {
    let (root_view, controller) = virtual_list(100_000, 20., 2, |i| {
        if i == 4 {
            html! { <p id={i}>{i}<b id="pin"/></p> }
        } else {
            html! { <p id={i}>{i}</p> }
        }
    })
    .unwrap();
    let list = controller.clone();
    let mut doc = Document::new();
    let root = doc.mount(root_view);
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    let layout = LayoutTree::new(
        Cascade::new(
            &[],
            &[css!(
                "p {height:20px} #pin{position:fixed;top:1px;left:1px;width:12px;height:8px;background:red;z-index:1}"
            )],
        ),
        font,
    );
    let mut view = InputView::new(doc, root, layout, [300., 100.], TextRenderMode::Raster).unwrap();
    view.bind_virtual_list(root, controller).unwrap();
    assert_eq!(list.window().rows, 0..7);
    assert_eq!(view.layout.scroll_limit(root).unwrap()[1], 1_999_900.);
    let initial = view.document.find_id(root, "0").unwrap();
    let shared = view.document.find_id(root, "4").unwrap();
    let wheel = |dy| InputEvent::Scroll {
        position: [2., 2.],
        delta: [0., dy],
    };
    assert!(view.handle(wheel(61.)).unwrap());
    assert_eq!(list.window().rows, 1..11);
    assert_eq!(list.window().intersecting, 3..9);
    assert_eq!(list.window().fully_visible, 4..8);
    assert_eq!(view.document.find_id(root, "4"), Some(shared));
    assert!(view.document.node(initial).is_none());
    assert!((view.layout.bounds(shared).unwrap().y - 19.).abs() < 0.01);
    let pin = view.document.find_id(root, "pin").unwrap();
    assert_eq!(view.layout.hit_test([3., 3.]), Some(pin));
    assert!(view.layout.display_list(silvan::Color([0;4]),TextRenderMode::Raster).commands.iter().any(|c|matches!(c,silvan::PaintCommand::FillRect(r,silvan::Color([255,0,0,255])) if r.y==1.)));
    assert!(view.handle(wheel(3_000_000.)).unwrap());
    assert_ne!(view.layout.hit_test([3., 3.]), Some(pin));
    assert!(view.layout.bounds(pin).is_none());
    assert_eq!(list.window().rows, 99_993..100_000);
    assert!(view.document.subtree(root).len() <= 24);
    assert!(view.document.find_id(root, "99999").is_some());
    view.handle(InputEvent::Resize([300., 200.])).unwrap();
    assert_eq!(list.window().rows, 99_988..100_000);
    list.set_count(3).unwrap();
    assert_eq!(list.row_count(), 3);
    assert_eq!(list.window().rows, 0..3);
    view.try_refresh().unwrap();
    assert_eq!(list.window().rows, 0..3);
    assert_eq!(view.layout.scroll_offset(root).unwrap()[1], 0.);
    view.set_virtual_list_count(root, 0).unwrap();
    assert_eq!(list.window().rows, 0..0);
    assert_eq!(view.document.subtree(root).len(), 4);
}

#[test]
fn invalid_row_metrics_are_rejected() {
    for h in [0., -2., f32::NAN, f32::INFINITY] {
        assert!(silvan::VirtualList::new(1, h, 0).is_err());
    }
}

#[test]
fn controller_reads_subscribe_and_rejected_extents_publish_nothing() {
    let list = silvan::VirtualList::new(1, f32::MAX, 2).unwrap();
    let count = list.clone();
    let range = list.clone();
    let mut doc = Document::new();
    let root = doc
        .try_mount(html! {
            <div><span>{count.row_count()}</span><span>{range.window().after}</span></div>
        })
        .unwrap();
    let before = list.window();
    assert_eq!(
        list.set_count(2),
        Err(silvan::CollectionError::ExtentOverflow)
    );
    assert_eq!(list.row_count(), 1);
    assert_eq!(list.window(), before);
    assert!(doc.try_flush().unwrap().is_empty());
    list.set_count(0).unwrap();
    assert_eq!(doc.try_flush().unwrap().len(), 2);
    assert_eq!(list.window(), silvan::RowWindow::default());
    assert!(doc.unmount(root));
}
