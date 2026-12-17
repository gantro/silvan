//! A producer thread uses an absolute clock. Backpressure can replace the
//! pending sample but cannot slow the clock or skip any offered revision.
use super::*;
use silvan::{Counter, Presentation};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub struct Sample {
    tick: usize,
    revision: usize,
    x: f32,
    first: Instant,
    last: Instant,
}
type Inbox = Arc<Mutex<Option<Sample>>>;

fn ramp(i: usize) -> f32 {
    1. - (2. * ((i % 240) as f32 / 240.) - 1.).abs()
}

fn contains(list: &[silvan::PaintCommand], test: &impl Fn(&silvan::PaintCommand) -> bool) -> bool {
    list.iter()
        .any(|c| test(c) || matches!(c,silvan::PaintCommand::Group(_,kids) if contains(kids,test)))
}
fn start(h: WindowHandle<Message>, inbox: Inbox, ticks: usize, burst: bool, epoch: Instant) {
    std::thread::spawn(move || {
        let mut revision = 0;
        for i in 0..ticks {
            let due = epoch + Duration::from_secs_f64(i as f64 / 120.);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            let extra = if burst && i % 30 == 0 { 480 } else { 0 };
            let mut cell = inbox.lock().unwrap();
            let notify = cell.is_none();
            for j in 0..=extra {
                let t = if j == 0 {
                    ramp(i)
                } else if (i / 30) % 2 == 0 {
                    (j - 1) as f32 / 479.
                } else {
                    (480 - j) as f32 / 479.
                };
                revision += 1;
                let last = Instant::now();
                *cell = Some(Sample {
                    tick: i,
                    revision,
                    x: 60. + 600. * t,
                    first: cell.map_or(last, |s| s.first),
                    last,
                });
            }
            drop(cell);
            if notify && !h.send(Message::Motion) {
                return;
            }
        }
    });
}

const METRICS: [Counter; 10] = [
    Counter::SignalFlushNs,
    Counter::ProjectionNs,
    Counter::LayoutUpdateNs,
    Counter::PaintNs,
    Counter::InputRefreshNs,
    Counter::LayoutPasses,
    Counter::PaintedNodes,
    Counter::SemanticVisits,
    Counter::EffectEvaluations,
    Counter::InstanceBytes,
];

struct Frame {
    sample: Sample,
    dispatch: Instant,
    work: Duration,
    before: [u64; 10],
}
pub struct Trace {
    kind: String,
    seconds: usize,
    scale: f64,
    inbox: Inbox,
    current: Option<Frame>,
    epoch: Option<Instant>,
    rows: Vec<(Vec<u128>, Presentation)>,
    idle: Option<[u64; 2]>,
    peer: u64,
    warmed: usize,
}

impl Trace {
    pub fn new(args: &[String]) -> silvan::Result<Self> {
        let kind = args
            .get(1)
            .ok_or("Specify pan, orbit, drag or burst")?
            .clone();
        let seconds: usize = args
            .get(3)
            .map_or("60", String::as_str)
            .parse()
            .map_err(|_| "Bad duration")?;
        let scale = args
            .get(2)
            .ok_or("Missing replay scale")?
            .parse()
            .map_err(|_| "Bad scale")?;
        if !(1..=600).contains(&seconds)
            || !matches!(scale, 1. | 2.)
            || !matches!(kind.as_str(), "pan" | "orbit" | "drag" | "burst")
        {
            return Err("Bad trace parameters".into());
        }
        Ok(Self {
            kind,
            seconds,
            scale,
            inbox: Default::default(),
            current: None,
            epoch: None,
            rows: vec![],
            idle: None,
            peer: 0,
            warmed: 0,
        })
    }
    pub fn scale(&self) -> f64 {
        self.scale
    }
    fn dispatch(&mut self, s: &Studio, v: &mut InputView<'_>) -> silvan::Result<WindowAction> {
        let Some(mut sample) = self.inbox.lock().unwrap().take() else {
            return Ok(WindowAction::Keep);
        };
        let before = METRICS.map(Counter::read);
        let dispatch = Instant::now();
        let r = ramp(sample.tick);
        match self.kind.as_str() {
            "pan" => s.sheet.nav.pose.update(|p| {
                p.pan = [100. * r, 40. * r];
                p.log_zoom = (1. + 0.25 * r).ln();
            }),
            "orbit" => s.boxes.orbit(
                0.4 * r,
                0.95 + 0.05 * r,
                ((7919 * sample.tick + 23) % 10000) as u64,
            ),
            _ => s.handle.set(sample.x),
        }
        s.receipt.set(sample.revision);
        v.refresh()?;
        std::hint::black_box(v.accessibility_tree(self.scale));
        let scene = v.scene(BACKGROUND);
        let mut work = dispatch.elapsed();
        if sample.tick + 1 == self.seconds * 120 {
            use silvan::{CanvasGroup, Paint, PaintCommand::*};
            assert!(contains(
                &scene.commands,
                &|c| matches!(c,DrawTexture(_,id) if *id==s.boxes.surface.id())
            ));
            let x = if matches!(self.kind.as_str(), "drag" | "burst") {
                sample.x
            } else {
                60.
            };
            assert!(contains(
                &scene.commands,
                &|c| matches!(c,PaintRect(rect,Paint::Solid(ui::AMBER)) if *rect==Rect::new(x-5.,355.,10.,10.))
            ));
            if self.kind == "pan" {
                let expected = silvan::Affine::translate((f64::from(100. * r), f64::from(40. * r)))
                    * silvan::Affine::scale(f64::from((1. + 0.25 * r).ln().exp()));
                assert!(contains(
                    &scene.commands,
                    &|c| matches!(c,Group(CanvasGroup::Instance{transform,..},kids) if *transform==expected && kids.len()==10_000)
                ));
            }
        }
        let mut baseline = before;
        if let Some(previous) = self.current.take() {
            sample.first = previous.sample.first;
            work += previous.work;
            baseline = previous.before;
        }
        self.current = Some(Frame {
            sample,
            dispatch,
            before: baseline,
            work,
        });
        Ok(WindowAction::Replace(scene))
    }

    pub fn event(
        &mut self,
        e: InputWindowEvent<Message>,
        s: &Studio,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
        b: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        let counts = || {
            [
                h.last_presentation().unwrap().frames,
                b.last_presentation().unwrap().frames,
            ]
        };
        match e {
            InputWindowEvent::Presented
                if self.epoch.is_none() && b.last_presentation().is_some() =>
            {
                if self.warmed < 32 {
                    self.warmed += 1;
                    s.handle.set(60. + self.warmed as f32);
                    s.boxes.orbit(0.1, 0.95, 23);
                    if self.warmed == 32 {
                        s.handle.set(60.);
                        s.boxes.orbit(0., 0.95, 23);
                    }
                    return Ok(WindowAction::Refresh);
                }
                let p = h.last_presentation().unwrap();
                let scale = self.scale as u32;
                assert_eq!(p.physical_size, [1920 * scale, 1080 * scale]);
                assert_eq!(*s.boxes.size.lock().unwrap(), [720 * scale; 2]);
                println!(
                    "display\t{:?}\t{}\t{}\t{:?}\t{}\t{}\t{:?}",
                    p.physical_size,
                    p.scale,
                    h.placement().unwrap().scale,
                    p.refresh_millihertz,
                    p.adapter.name,
                    p.adapter.driver,
                    p.adapter.backend
                );
                self.peer = counts()[1];
                let epoch = Instant::now() + Duration::from_millis(500);
                self.epoch = Some(epoch);
                start(
                    h.clone(),
                    self.inbox.clone(),
                    self.seconds * 120,
                    self.kind == "burst",
                    epoch,
                );
            }
            InputWindowEvent::Presented if self.epoch.is_none() => {
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::Message(Message::Motion) => return self.dispatch(s, v),
            InputWindowEvent::Presented if self.current.is_some() => {
                let f = self.current.take().unwrap();
                let a = f.sample;
                assert_eq!(s.recorded.get(), a.revision);
                let p = h.last_presentation().unwrap();
                let gpu = &p.profile;
                let ns = |t: Instant| (t - self.epoch.unwrap()).as_nanos();
                let draw = gpu.submitted - p.draw_started;
                let after = METRICS.map(Counter::read);
                let mut row = vec![
                    a.revision as u128,
                    a.tick as u128,
                    ns(a.first),
                    ns(a.last),
                    ns(f.dispatch),
                    ns(p.draw_started),
                    ns(gpu.submitted),
                    ns(p.at),
                    f.work.as_nanos(),
                    draw.as_nanos(),
                    gpu.acquire.as_nanos(),
                    gpu.encode.as_nanos(),
                    gpu.submit.as_nanos(),
                    gpu.draws as u128,
                ];
                row.extend(after.iter().zip(f.before).map(|(n, m)| u128::from(n - m)));
                row.push(p.prepare.as_nanos());
                self.rows.push((row, p));
                let total = self.seconds * if self.kind == "burst" { 2040 } else { 120 };
                if a.revision == total {
                    if self.kind == "orbit" {
                        let r = ramp(a.tick);
                        let yaw = 0.4 * r;
                        assert_eq!(
                            *s.boxes.painted.lock().unwrap(),
                            Some([
                                yaw.cos(),
                                yaw.sin(),
                                0.95 + 0.05 * r,
                                ((7919 * a.tick + 23) % 10000) as f32
                            ])
                        );
                    }
                    assert!(h.drain_gpu());
                    delay(h, Message::Settled, 350);
                }
            }
            InputWindowEvent::Message(Message::Settled) => {
                self.idle = Some(counts());
                delay(h, Message::Finish, 10_000);
            }
            InputWindowEvent::Message(Message::Finish) => {
                let [a_count, b_count] = counts();
                let [a0, b0] = self.idle.unwrap();
                println!("idle\t{:?}", [a_count - a0, b_count - b0, b0 - self.peer]);
                for (mut row, p) in self.rows.drain(..) {
                    if let Some(times) = p.profile.gpu.get() {
                        row.extend(times.map(|d| d.as_nanos()));
                    }
                    println!("frame\t{row:?}");
                }
                assert!(b.close());
                return Ok(WindowAction::Close);
            }
            InputWindowEvent::TextureRejected(e) => return Err(e.to_string().into()),
            _ => {}
        }
        Ok(WindowAction::Keep)
    }
}
