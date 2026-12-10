use silvan_text::Font;
const INTER: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");

#[test]
fn shaping_preserves_kerning_clusters_spaces_and_size_independent_outlines() {
    let mut face = Font::from_bytes(INTER.to_vec(), 0).unwrap();
    let pair = face.shape("AV", 32.).unwrap();
    let a = face.shape("A", 32.).unwrap();
    let v = face.shape("V", 32.).unwrap();
    assert!(pair.advance[0] < a.advance[0] + v.advance[0]);
    assert_eq!(pair.glyphs[1].origin[0], pair.glyphs[0].advance[0]);
    let small = face.shape("é A", 16.).unwrap();
    let large = face.shape("é A", 32.).unwrap();
    assert_eq!(
        small.glyphs.iter().map(|g| g.cluster).collect::<Vec<_>>(),
        [0, 2, 3]
    );
    assert!(small.glyphs[1].outline.is_none());
    assert!(small.glyphs[1].advance[0] > 0.);
    let combined = face.shape("e\u{301}", 16.).unwrap();
    assert_eq!(combined.glyphs.len(), 1);
    assert_eq!(combined.glyphs[0].id, small.glyphs[0].id);
    assert_eq!(large.advance[0], 2. * small.advance[0]);
    assert_eq!(large.ascent, 2. * small.ascent);
    assert_eq!(large.descent, 2. * small.descent);
    for (a, b) in small.glyphs.iter().zip(&large.glyphs) {
        assert_eq!((a.id, a.cluster, &a.outline), (b.id, b.cluster, &b.outline));
        assert_eq!(b.origin, a.origin.map(|p| p * 2.));
    }
    assert!(face.shape("", 18.).unwrap().glyphs.is_empty());
    assert!(face.shape("x", 0.).is_err());
    assert!(Font::from_bytes(vec![0; 24], 0).is_err());
}
