use silvan::{Color, DisplayList, Font, GlyphRun, OffscreenRenderer, PaintCommand, TextRenderMode};
use std::sync::Arc;

fn run() -> silvan::Result<Arc<GlyphRun>> {
    Ok(Arc::new(
        Font::from_bytes(
            include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?
        .shape("A", 5.)?,
    ))
}
fn scene(run: &Arc<GlyphRun>, mode: TextRenderMode) -> DisplayList {
    DisplayList {
        clear: Color([0; 4]),
        commands: vec![PaintCommand::DrawGlyphRun {
            run: run.clone(),
            baseline: [2., 20.],
            color: Color([255; 4]),
            mode,
        }],
    }
}
#[test]
fn auto_uses_an_available_provider_and_explicit_modes_report_unavailability() -> silvan::Result<()>
{
    let run = run()?;
    for (mode, available) in [
        (
            TextRenderMode::Auto,
            cfg!(any(feature = "slug", feature = "raster-text")),
        ),
        (TextRenderMode::Slug, cfg!(feature = "slug")),
        (TextRenderMode::Raster, cfg!(feature = "raster-text")),
    ] {
        match OffscreenRenderer::new(&scene(&run, mode)) {
            Ok(mut gpu) => {
                assert!(available);
                assert!(
                    gpu.render(28, 24, 1.)?
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[3] > 0)
                );
            }
            Err(e) => {
                assert!(!available, "{mode:?}: {e}");
                assert!(
                    e.to_string().contains("provider is disabled")
                        || e.to_string().contains("text requires")
                );
            }
        }
    }
    Ok(())
}

#[cfg(all(feature = "raster-text", feature = "slug"))]
#[test]
fn auto_hysteresis_is_local_to_each_retained_occurrence_and_survives_zoom_reversal()
-> silvan::Result<()> {
    use silvan_schema::canvas::{Affine, CanvasGroup};
    let run = run()?;
    let mut gpu = OffscreenRenderer::new(&DisplayList {
        clear: Color([0; 4]),
        commands: vec![],
    })?;
    let backend = format!("{:?}", gpu.adapter_info().backend);
    let qualified = u64::from(matches!(backend.as_str(), "Vulkan" | "Dx12"));
    let high = u64::from(backend == "Vulkan");
    for (angle, scale, expected_slug) in [
        (0., 0.5, 0),
        (0.1, 2., 0),
        (0.25, 2., qualified),
        (0.1, 4., qualified),
        (15., 8., high),
        (15., 4., high),
        (15., 2., qualified),
        (0., 0.5, 0),
    ] {
        let mut pair = scene(&run, TextRenderMode::Auto);
        let rotated = PaintCommand::Group(
            CanvasGroup::Transform(Affine::rotate(f64::to_radians(angle))),
            pair.commands.clone().into(),
        );
        pair.commands.insert(0, rotated);
        let before = gpu.glyph_cache_stats();
        gpu.set_scene_at_scale(&pair, scale)?;
        let after = gpu.glyph_cache_stats();
        assert_eq!(
            after.slug_hits + after.slug_uploads - before.slug_hits - before.slug_uploads,
            expected_slug
        );
        assert_eq!(
            after.raster_hits + after.raster_uploads - before.raster_hits - before.raster_uploads,
            2 - expected_slug
        );
    }
    Ok(())
}

#[cfg(all(feature = "raster-text", feature = "slug"))]
#[test]
fn auto_keeps_an_outline_drawable_above_the_raster_mask_limit() -> silvan::Result<()> {
    let mut run = run()?;
    Arc::make_mut(&mut run).size = 5000.;
    assert!(OffscreenRenderer::new(&scene(&run, TextRenderMode::Raster)).is_err());
    let gpu = OffscreenRenderer::new(&scene(&run, TextRenderMode::Auto))?;
    assert_eq!(gpu.glyph_cache_stats().slug_uploads, 1);
    Ok(())
}
