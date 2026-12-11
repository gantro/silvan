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

#[test]
fn registry_orders_families_styles_weights_and_replaces_one_missing_grapheme() {
    use silvan_text::{
        FontRegistry, FontRequest, FontStyle,
        paragraph::{ShapedParagraph, Span, TextStyle},
    };
    let face = || Font::from_bytes(INTER.to_vec(), 0).unwrap();
    let regular = face();
    let normal = regular.id();
    let mut fonts = FontRegistry::new("Body", regular);
    let bold = fonts.register("Body", 700, FontStyle::Normal, face());
    let italic = fonts.register("Body", 400, FontStyle::Italic, face());
    let alternative = fonts.register("Other", 400, FontStyle::Normal, face());
    let mut hebrew = Font::from_bytes(
        include_bytes!("../assets/fonts/NotoSansHebrew.ttf").to_vec(),
        0,
    )
    .unwrap();
    let replacement = hebrew.shape("�", 18.).unwrap().glyphs[0].id;
    let fallback = fonts.register("Noto", 400, FontStyle::Normal, hebrew);
    for (names, weight, style, text, expected) in [
        (vec!["Body"], 400, FontStyle::Normal, "A", normal),
        (vec!["Body"], 650, FontStyle::Normal, "A", bold),
        (vec!["Body"], 700, FontStyle::Italic, "A", italic),
        (
            vec!["Missing", "Other", "Body"],
            400,
            FontStyle::Normal,
            "A",
            alternative,
        ),
        (vec!["Body", "Noto"], 400, FontStyle::Normal, "ש", fallback),
        (
            vec!["Noto", "Body"],
            400,
            FontStyle::Normal,
            "\u{10ffff}",
            fallback,
        ),
    ] {
        let style = TextStyle {
            font: FontRequest {
                families: names.into_iter().map(str::to_owned).collect(),
                weight,
                style,
            },
            size: 18.,
            line_height: 24.,
        };
        let p = ShapedParagraph::new(
            &mut fonts,
            &[Span {
                text,
                style: &style,
            }],
            false,
        )
        .unwrap();
        let lines = p.layout(300., true, false);
        let run = &lines[0].fragments[0].run;
        assert_eq!(run.face, expected);
        if text == "\u{10ffff}" {
            assert_eq!(run.glyphs[0].id, replacement);
        }
    }
}

#[test]
fn rich_spans_preserve_kerning_and_graphemes_and_respect_unicode_breaks() {
    use silvan_text::{
        FontRegistry,
        paragraph::{ShapedParagraph, Span, TextStyle},
    };
    let mut font = Font::from_bytes(INTER.to_vec(), 0).unwrap();
    let expected = font.shape("AV", 24.).unwrap().advance[0];
    let mut fonts = FontRegistry::new("Inter", font);
    let style = TextStyle {
        font: Default::default(),
        size: 24.,
        line_height: 30.,
    };
    let shape = |fonts: &mut FontRegistry, parts: &[&str]| {
        let spans: Vec<_> = parts
            .iter()
            .map(|text| Span {
                text,
                style: &style,
            })
            .collect();
        ShapedParagraph::new(fonts, &spans, false).unwrap()
    };
    let p = shape(&mut fonts, &["A", "V"]);
    let lines = p.layout(1., true, false);
    assert_eq!(lines.len(), 1);
    assert!((lines[0].width - expected).abs() < 0.001);
    assert_eq!(lines[0].fragments.len(), 2);
    let p = shape(&mut fonts, &["e", "\u{301}"]);
    let lines = p.layout(1., true, false);
    assert_eq!(lines[0].fragments.len(), 1);
    assert_eq!(
        lines[0].fragments[0]
            .stops
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        [0, 3]
    );
    assert_eq!(
        shape(&mut fonts, &["A\u{a0}V"])
            .layout(1., true, false)
            .len(),
        1
    );
    assert_eq!(
        shape(&mut fonts, &["A-", "V"])
            .layout(1., true, false)
            .len(),
        2
    );
    let hard = shape(&mut fonts, &["A\u{2028}V\n"]);
    let lines = hard.layout(500., false, true);
    assert_eq!(
        lines.iter().map(|line| line.start).collect::<Vec<_>>(),
        [0, 4, 6]
    );
}

const TILE: &[u8] = include_bytes!("../assets/fonts/SilvanColorTile.ttf");

#[cfg(feature = "system-fonts")]
#[test]
fn installed_face_fills_a_missing_grapheme_and_explicit_faces_win() {
    use silvan_text::{
        FontRegistry, FontStyle,
        paragraph::{ShapedParagraph, Span, TextStyle},
    };
    let face = Font::from_bytes(TILE.to_vec(), 0).unwrap();
    let primary = face.id();
    let mut fonts = FontRegistry::new("Tile", face);
    let style = TextStyle {
        font: Default::default(),
        size: 20.,
        line_height: 24.,
    };
    let shape = |fonts: &mut FontRegistry, text: &str| {
        ShapedParagraph::new(
            fonts,
            &[Span {
                text,
                style: &style,
            }],
            false,
        )
        .unwrap()
        .layout(300., true, false)[0]
            .fragments[0]
            .run
            .clone()
    };
    assert_eq!(shape(&mut fonts, "B").face, primary);
    let count = fonts.discover_system_fonts();
    assert!(count > 0, "desktop test requires an installed font");
    assert_eq!(count, fonts.discover_system_fonts());
    let fallback = shape(&mut fonts, "B\u{301}");
    assert_ne!(fallback.face, primary);
    assert!(fallback.glyphs.iter().all(|g| g.id != 0));
    assert_eq!(shape(&mut fonts, "B\u{301}").face, fallback.face);
    let explicit = fonts.register(
        "Body",
        400,
        FontStyle::Normal,
        Font::from_bytes(INTER.to_vec(), 0).unwrap(),
    );
    assert_eq!(shape(&mut fonts, "B\u{301}").face, explicit);
    assert_eq!(shape(&mut fonts, "A").face, primary);
    let missing = shape(&mut fonts, "\u{10ffff}");
    assert_eq!(missing.face, primary);
    assert_eq!(missing.glyphs.len(), 1);
    assert_eq!(missing.glyphs[0].id, 0); // primary has no replacement character
}

#[cfg(feature = "raster-text")]
#[test]
fn color_strike_shares_outline_baseline_logical_advances_and_caret_stops() {
    use silvan_text::{
        FontRegistry,
        paragraph::{ShapedParagraph, Span, TextStyle},
    };
    let mut face = Font::from_bytes(TILE.to_vec(), 0).unwrap();
    let text = "A\u{e042}A";
    let run = face.shape(text, 16.).unwrap();
    assert_eq!(
        run.glyphs.iter().map(|g| g.cluster).collect::<Vec<_>>(),
        [0, 1, 4]
    );
    assert!(run.glyphs[0].outline.is_some());
    let bitmap = run.glyphs[1].bitmap.as_ref().unwrap();
    assert_eq!(bitmap.image().size(), [16, 12]);
    assert_eq!(run.glyphs[1].advance, [16., 0.]);
    assert_eq!(bitmap.bounds().x, 1. / 16.);
    assert_eq!(bitmap.bounds().y, -0.75);
    assert_eq!(
        face.shape(text, 48.).unwrap().glyphs[1].bitmap.as_ref(),
        Some(bitmap)
    );
    let mut fonts = FontRegistry::new("Tile", face);
    let style = TextStyle {
        font: Default::default(),
        size: 16.,
        line_height: 22.,
    };
    let lines = ShapedParagraph::new(
        &mut fonts,
        &[Span {
            text,
            style: &style,
        }],
        false,
    )
    .unwrap()
    .layout(200., true, false);
    let line = &lines[0];
    assert!((line.width - run.advance[0]).abs() < 0.001);
    let mut expected = vec![(0, 0.)];
    for (glyph, end) in run.glyphs.iter().zip([1, 4, 5]) {
        expected.push((end, expected.last().unwrap().1 + glyph.advance[0]));
    }
    for (byte, x) in expected {
        assert!(line.fragments.iter().any(|f| {
            f.baseline == line.baseline
                && f.stops
                    .iter()
                    .any(|(b, s)| *b == byte && (s - x).abs() < 0.001)
        }));
    }
}

#[cfg(not(feature = "raster-text"))]
#[test]
fn bitmap_only_face_has_a_diagnostic_without_raster_support() {
    let mut face = Font::from_bytes(TILE.to_vec(), 0).unwrap();
    assert!(
        face.shape("\u{e042}", 16.)
            .unwrap_err()
            .contains("no supported")
    );
    assert!(face.shape("A", 16.).unwrap().glyphs[0].outline.is_some());
}

#[cfg(feature = "raster-text")]
#[test]
fn an_unusable_bitmap_strike_falls_through_to_the_next_registered_face() {
    use silvan_text::{
        FontRegistry, FontStyle,
        paragraph::{ShapedParagraph, Span, TextStyle},
    };
    let mut malformed = TILE.to_vec();
    let payload = malformed.windows(4).position(|s| s == b"IDAT").unwrap() + 4;
    malformed[payload] ^= 0xff;
    let mut fonts = FontRegistry::new("Broken", Font::from_bytes(malformed, 0).unwrap());
    let available = fonts.register(
        "Tile",
        400,
        FontStyle::Normal,
        Font::from_bytes(TILE.to_vec(), 0).unwrap(),
    );
    let style = TextStyle {
        font: Default::default(),
        size: 16.,
        line_height: 22.,
    };
    let lines = ShapedParagraph::new(
        &mut fonts,
        &[Span {
            text: "\u{e042}",
            style: &style,
        }],
        false,
    )
    .unwrap()
    .layout(100., true, false);
    let run = &lines[0].fragments[0].run;
    assert_eq!(run.face, available);
    assert!(run.glyphs[0].bitmap.is_some());
}
