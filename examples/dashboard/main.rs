//! A retained wind farm dashboard with a canvas timeline and two embedded WGPU passes.
#[cfg(feature = "headless")]
mod bench;
mod chart;
mod model;
mod surfaces;

use chart::Chart;
use model::{CAPACITY, INITIAL, Panel, Selection};
use silvan::{
    Cascade, Color, Document, Font, InputView, LayoutTree, NodeId, Rect, Signal, TextRenderMode,
    canvas::{Canvas, ExternalTextures},
    css_file, html, signal,
};
use surfaces::Instrument;

const PAPER: Color = Color([239, 244, 245, 255]);
const SIZE: [u32; 2] = [1160, 764];

struct Dashboard {
    view: InputView<'static>,
    textures: ExternalTextures,
    state: Signal<Selection>,
    timeline: NodeId,
    field: NodeId,
}

fn dashboard() -> silvan::Result<Dashboard> {
    let mut font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let chart = Chart::new(&mut font)?;
    let markers = chart::markers()?;
    let state = signal(INITIAL);
    let [
        clock,
        power,
        percent,
        selected,
        turbine,
        output,
        wind,
        rotor,
        direction,
    ] = std::array::from_fn(|_| state.clone());
    let step = |amount| {
        let state = state.clone();
        move |_| state.update(|s| s.step(amount))
    };
    let reset = state.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main>
            <header>
                <div class="brand"><canvas id="logo" width="40" height="40"/><strong>"Windward"</strong></div>
                <div class="meta"><span class="badge">"SIMULATED"</span><span>"12 Dec 2026"</span></div>
            </header>
            <article>
                <div class="toolbar">
                    <div>
                        <h1>"North Bank"</h1>
                        <p>"Offshore wind farm    /    32 turbines    /    256 MW installed"</p>
                    </div>
                    <div class="controls">
                        <button aria-label="Previous quarter hour" on:click={step(-1)}>"‹"</button>
                        <div class="clock">{clock.get().time()}</div>
                        <button aria-label="Next quarter hour" on:click={step(1)}>"›"</button>
                        <button class="reset" on:click={move |_| reset.set(INITIAL)}>"Reset view"</button>
                    </div>
                </div>
                <div class="plots">
                    <section class="chart">
                        <div class="row">
                            <h2>"Farm output"</h2>
                            <div class="legend"><div class="solid"/><span>"Actual"</span><div class="dash"/><span>"Forecast"</span></div>
                        </div>
                        <div class="power">
                            <strong>{format!("{:.1} MW", Selection::total(power.get().tick))}</strong>
                            <span>{format!("{:.0}% of capacity", Selection::total(percent.get().tick) * 100. / CAPACITY)}</span>
                        </div>
                        <canvas id="timeline" tabindex="0" width="604" height="244"
                            aria-label="Farm output timeline. Drag or use the arrow keys to change time."/>
                    </section>
                    <section class="map">
                        <div class="row"><h2>"Wind field"</h2><span>{format!("T-{:02} selected", selected.get().unit+1)}</span></div>
                        <canvas id="field" tabindex="0" width="420" height="266"
                            aria-label="Wind farm map. Select a turbine with the pointer or arrow keys."/>
                        <div class="scale"><span>"Slower"</span><div/><span>"Faster"</span></div>
                    </section>
                </div>
                <section class="details">
                    <div class="identity">
                        <p>"SELECTED TURBINE"</p>
                        <strong>{format!("T-{:02}", turbine.get().unit+1)}</strong>
                    </div>
                    <div><p>"Power output"</p><strong>{format!("{:.2} MW", output.get().output())}</strong></div>
                    <div><p>"Wind speed"</p><strong>{format!("{:.1} m/s", wind.get().wind())}</strong></div>
                    <div><p>"Rotor speed"</p><strong>{format!("{:.1} rpm", rotor.get().wind()*1.24)}</strong></div>
                    <div class="bearing"><div><p>"Wind from"</p><strong>{format!("{:.0}°", direction.get().direction())}</strong></div>
                        <canvas id="compass" width="80" height="80" aria-label="Wind direction"/>
                    </div>
                </section>
                <footer>"Drag the chart to change time. Select a turbine on the map. Use Tab and the arrow keys for keyboard control."</footer>
            </article>
        </main>
    });
    let node = |name| doc.find_id(root, name).unwrap();
    let (timeline, field, compass, logo) = (
        node("timeline"),
        node("field"),
        node("compass"),
        node("logo"),
    );
    Panel::Timeline.connect(&mut doc, timeline, &state);
    Panel::Field.connect(&mut doc, field, &state);

    let mut textures = ExternalTextures::new();
    let flow = Instrument::new(&mut textures, [840, 532], "field");
    let dial = Instrument::new(&mut textures, [160, 160], "compass");
    let cursor = state.clone();
    doc.bind_canvas(timeline, move || chart.select(cursor.get().tick))?;
    let picked = state.clone();
    doc.bind_canvas(field, move || {
        let s = picked.get();
        // The field uses the farm's reference sensor. Picking a different
        // turbine changes only the marker overlay and the detail compass.
        flow.set(Selection { unit: 0, ..s });
        markers(s.unit, flow.surface.id())
    })?;
    let bearing = state.clone();
    doc.bind_canvas(compass, move || {
        dial.set(bearing.get());
        let mut c = Canvas::new();
        c.texture(Rect::new(0., 0., 80., 80.), dial.surface.id());
        c.finish()
    })?;
    let mut layout = LayoutTree::new(Cascade::new(&[], &[css_file!("dashboard.css")]), font);
    layout.set_canvas(&doc, logo, chart::logo()?)?;
    let view = InputView::new(
        doc,
        root,
        layout,
        SIZE.map(|v| v as f32),
        TextRenderMode::Raster,
    )?;
    Ok(Dashboard {
        view,
        textures,
        state,
        timeline,
        field,
    })
}

fn main() -> silvan::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let dashboard = dashboard()?;
    match args.as_slice() {
        #[cfg(feature = "headless")]
        [flag] if flag == "--bench" => bench::run(dashboard),
        #[cfg(feature = "headless")]
        [flag, path] if flag == "--snapshot" => bench::snapshot(dashboard, path),
        #[cfg(feature = "desktop")]
        [] => window(dashboard, false),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--smoke" => window(dashboard, true),
        _ => Err(
            "usage: dashboard [--smoke] (desktop) or --bench | --snapshot FILE (enable headless)"
                .into(),
        ),
    }
}

#[cfg(feature = "desktop")]
fn window(dashboard: Dashboard, smoke: bool) -> silvan::Result<()> {
    use silvan::{InputEvent, Modifiers, WindowAction, run_input_window_with_textures};
    let Dashboard {
        view,
        textures,
        state,
        timeline,
        field,
    } = dashboard;
    let mut frame = 0;
    run_input_window_with_textures(
        "Windward · North Bank",
        SIZE,
        view,
        PAPER,
        textures,
        move |view| {
            if !smoke {
                return Ok(WindowAction::Keep);
            }
            let id = match frame {
                0 => timeline,
                1 => field,
                _ if state.get()
                    == (Selection {
                        tick: INITIAL.tick + 1,
                        unit: INITIAL.unit + 1,
                    }) =>
                {
                    return Ok(WindowAction::Close);
                }
                _ => return Err("dashboard keyboard interaction failed".into()),
            };
            view.focus_node(id)?;
            view.handle(InputEvent::Key {
                key: "ArrowRight".into(),
                modifiers: Modifiers::default(),
                pressed: true,
                repeat: false,
                text: None,
            })?;
            frame += 1;
            Ok(WindowAction::Replace(view.scene(PAPER)))
        },
    )
}
