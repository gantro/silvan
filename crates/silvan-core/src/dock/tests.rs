use super::*;
const A: PanelId = PanelId(1);
const B: PanelId = PanelId(2);
const C: PanelId = PanelId(3);
const AREAS: [WorkArea; 2] = [
    WorkArea {
        monitor: 1,
        bounds: Rect::new(0., 0., 1080., 680.),
        scale: 1.,
    },
    WorkArea {
        monitor: 2,
        bounds: Rect::new(-900., 10., 900., 740.),
        scale: 2.,
    },
];
fn dock() -> Dock {
    Dock::new(
        [A, B, C]
            .map(|id| Panel::new(id, "Panel", [100., 60.]))
            .into(),
        DockLayout::new(vec![
            DockNode::Split {
                axis: Axis::Horizontal,
                ratio: 0.5,
                first: 1,
                second: 2,
            },
            DockNode::tabs([A, B]),
            DockNode::tabs([C]),
        ]),
    )
    .unwrap()
}
#[test]
fn split_minima_activation_close_reopen_and_reset() {
    let d = dock();
    let original = d.snapshot();
    d.set_bounds(Rect::new(12., 18., 606., 300.));
    assert!(d.resize(0, -900.));
    assert_eq!(d.placement(A).unwrap().content.unwrap().width, 100.);
    d.activate(B).unwrap();
    assert!(d.placement(A).unwrap().content.is_none());
    d.close(B).unwrap();
    d.split(A, 2, Axis::Vertical, 0.5).unwrap();
    d.reopen(B).unwrap();
    assert_eq!(d.layout().slot(B).unwrap().group, 1);
    d.close(C).unwrap();
    d.close(A).unwrap();
    assert_eq!(d.close(B), Err(DockError::LastPanel));
    d.reset();
    assert_eq!(d.snapshot(), original);
    d.set_bounds(Rect::new(0., 0., 64., 20.));
    assert_eq!(d.placement(A).unwrap().tab.width, 14.5);
    assert_eq!(d.placement(C).unwrap().tab.x, 35.);
}

#[test]
fn corrupt_snapshots_always_have_a_usable_default() {
    let d = dock();
    let good = d.snapshot();
    for (bad, error) in [
        (good.replace("SILVAN 1", "SILVAN 3"), DockError::Version),
        (good.replace("0.5 1 2", "0.5 0 2"), DockError::BadTree),
        (good.replace("0.5 1 2", "0.5 1 1"), DockError::BadTree),
        (good.replace("0.5 1 2", "0.5 1 9"), DockError::BadTree),
        (good.replace("0.5", "NaN"), DockError::InvalidRatio),
        (good.replace("0.5", "-0.2"), DockError::InvalidRatio),
        (
            good.replace("T 0 2 1 2", "T 0 2 1 1"),
            DockError::DuplicatePanel(A),
        ),
        (
            good.replace("T 0 2 1 2", "T 0 2 1 8"),
            DockError::UnknownPanel(PanelId(8)),
        ),
        (
            good.replace("T 0 2 1 2", "T 0 1 1"),
            DockError::MissingPanel(B),
        ),
        (good.replace("T 0 2", "T 3 2"), DockError::InvalidGroup),
        (good.clone() + "extra", DockError::InvalidSnapshot),
        ("SILVAN 1 99999999".into(), DockError::InvalidSnapshot),
        ("".into(), DockError::InvalidSnapshot),
    ] {
        d.close(C).unwrap();
        assert_eq!(d.restore(&bad, &AREAS), Err(error), "{bad}");
        assert_eq!(good, d.snapshot());
        assert_eq!(d.owner(C), Some(DockOwner::Group(2)));
    }
}
#[test]
fn transactional_ownership_and_monitor_recovery() {
    let d = dock();
    let window = DockWindowId(42);
    let prepare = || {
        d.prepare_detach(A, window, 2, Rect::new(-1200., -30., 400., 900.), &AREAS)
            .unwrap()
    };
    let original = d.snapshot();
    drop(prepare());
    assert_eq!(original, d.snapshot());
    let old = prepare();
    d.close(B).unwrap();
    assert_eq!(d.commit_detach(old), Err(DockError::StaleTransfer));
    d.reopen(B).unwrap();
    let staged = prepare();
    assert_eq!(staged.destination.bounds, Rect::new(-900., 10., 400., 740.));
    d.commit_detach(staged).unwrap();
    assert_eq!(d.owner(A), Some(DockOwner::Floating(window)));
    assert!(matches!(
        d.prepare_detach(B, window, 1, Rect::new(0., 0., 200., 200.), &AREAS),
        Err(DockError::DuplicateWindow)
    ));
    let saved = d.snapshot();
    assert!(!d.restore(&saved, &AREAS).unwrap());
    assert_eq!(saved, d.snapshot());
    let ticket = d.stage_floating(window).unwrap();
    assert!(matches!(d.owner(A), Some(DockOwner::Group(_))));
    d.commit_detach(ticket).unwrap();
    assert_eq!(saved, d.snapshot());
    assert!(d.restore(&saved, &AREAS[..1]).unwrap());
    let f = d.layout().floating[0];
    assert_eq!(f.bounds, Rect::new(0., 0., 400., 680.));
    assert_eq!(f.monitor, 1);
    assert_eq!(d.redock(window), Ok(A));
    assert_eq!(d.redock(window), Err(DockError::StaleTransfer));
    for invalid in ["NaN", "-1", "inf", "0"] {
        assert_eq!(
            d.restore(&saved.replace("400 740", &format!("{invalid} 740")), &AREAS),
            Err(DockError::InvalidBounds)
        );
        assert_eq!(d.snapshot(), original);
    }
}
#[test]
fn a_replacement_manager_rejects_both_outcomes_of_a_previous_save() {
    let (document, view) = (DocumentId(7), ViewId(1));
    let start = |value| {
        let mut docs = Documents::default();
        assert!(docs.open(document, 0));
        assert!(docs.attach(view, ViewState::new(document)));
        assert!(docs.edit(document, value));
        let revision = docs.revision(document).unwrap();
        let (ticket, copy) = docs.save_and_close(view, revision).unwrap();
        assert_eq!(copy, value);
        (docs, ticket)
    };
    let (_, old) = start(42);
    let (mut current, own) = start(99);
    assert_eq!(old.revision, own.revision);
    assert_ne!(old, own);
    for success in [true, false] {
        assert_eq!(current.finish_save(old, success), SaveOutcome::Stale);
        assert_eq!(current.pending(document), Some(own));
        assert_eq!(current.value(document), Some(&99));
        assert!(current.dirty(document));
        assert_eq!(current.close(view), CloseDecision::Pending);
    }
    assert_eq!(current.finish_save(own, false), SaveOutcome::Failed);
    assert!(current.dirty(document));
    let (retry, _) = current.save_and_close(view, own.revision).unwrap();
    assert_eq!(current.finish_save(retry, true), SaveOutcome::Closed(view));
    assert!(current.view(view).is_none());
}
#[test]
fn save_tickets_cannot_close_a_different_revision_or_document() {
    let mut docs = Documents::default();
    let (a, b) = (DocumentId(2), DocumentId(5));
    let (first, second, other) = (ViewId(1), ViewId(2), ViewId(3));
    for (id, n) in [(a, 0), (b, 20)] {
        assert!(docs.open(id, n));
    }
    for (id, doc) in [(first, a), (second, a), (other, b)] {
        assert!(docs.attach(id, ViewState::new(doc)));
    }
    let mut state = docs.view(first).unwrap().clone();
    state.tool = "Sketch".into();
    state.zoom = 6.;
    docs.update_view(first, state);
    assert_eq!(docs.view(second).unwrap().zoom, 1.);
    assert_eq!(docs.view(other).unwrap().tool, "");
    docs.edit(a, 1);
    docs.edit(b, 21);
    assert!(docs.undo(b) && !docs.dirty(b) && docs.dirty(a));
    assert!(docs.redo(b));
    let (save_b, _) = docs.save(b).unwrap();
    assert_eq!(docs.close(first), CloseDecision::Closed);
    let CloseDecision::Prompt { revision, .. } = docs.close(second) else {
        panic!()
    };
    let (failed, _) = docs.save_and_close(second, revision).unwrap();
    assert_eq!(docs.close(second), CloseDecision::Pending);
    assert!(docs.save(a).is_none());
    assert_eq!(docs.finish_save(failed, false), SaveOutcome::Failed);
    let (slow, value) = docs.save_and_close(second, revision).unwrap();
    assert_eq!(value, 1);
    assert_eq!(docs.finish_save(failed, true), SaveOutcome::Stale);
    assert_eq!(docs.pending(a), Some(slow));
    assert!(docs.undo(a));
    assert_eq!(docs.finish_save(slow, true), SaveOutcome::Stale);
    assert!(docs.dirty(a));
    assert!(!docs.discard(second, revision));
    assert_eq!(docs.value(a), Some(&0));
    assert_eq!(docs.finish_save(save_b, true), SaveOutcome::Saved);
    let latest = docs.revision(a).unwrap();
    let (ok, _) = docs.save_and_close(second, latest).unwrap();
    assert_eq!(docs.finish_save(ok, true), SaveOutcome::Closed(second));
    assert_eq!(docs.close(other), CloseDecision::Closed);
    assert!(docs.open(a, 0) && docs.attach(second, ViewState::new(a)));
    assert_eq!(docs.finish_save(ok, true), SaveOutcome::Stale);
    assert!(docs.view(second).is_some());
    docs.edit(a, 42);
    let (old, _) = docs
        .save_and_close(second, docs.revision(a).unwrap())
        .unwrap();
    assert!(docs.attach(first, ViewState::new(a)));
    assert_eq!(docs.close(second), CloseDecision::Closed);
    assert!(docs.attach(second, ViewState::new(a)));
    assert_eq!(docs.close(first), CloseDecision::Closed);
    assert_eq!(docs.finish_save(old, true), SaveOutcome::Saved);
    assert!(docs.view(second).is_some());
}
