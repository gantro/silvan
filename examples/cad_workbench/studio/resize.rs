//! The guided version waits for real native scale changes. No replay override.
use super::*;

const SIZES: [[u32; 2]; 4] = [[1100, 720], [1160, 760], [1140, 740], [1100, 720]];

pub(super) struct Trace {
    scales: Option<[f64; 4]>,
    index: usize,
    request: Option<Instant>,
    idle: Option<[u64; 2]>,
}

impl Trace {
    pub fn new(args: &[String]) -> Option<Self> {
        let scales = match args.first()?.as_str() {
            "--monitor-walk" if args.get(1).is_some_and(|s| s == "--three-displays") => {
                Some([1., 1.5, 2., 1.])
            }
            // Exercise two different sizes on the secondary before returning
            // to the original monitor and client size.
            "--monitor-walk" => Some([1.5, 1., 1., 1.5]),
            "--resize" => None,
            _ => return None,
        };
        Some(Self {
            scales,
            index: 0,
            request: None,
            idle: None,
        })
    }

    fn next(&mut self, h: &WindowHandle<Message>, scale: f64) -> silvan::Result<()> {
        if self.index == SIZES.len() {
            delay(h, Message::Settled, 350);
        } else if let Some(scales) = self.scales
            && scale != scales[self.index]
        {
            println!("Move Assembly A to a {}x monitor", scales[self.index]);
        } else {
            self.request = Some(Instant::now());
            h.request_resize(SIZES[self.index])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn event(
        &mut self,
        event: InputWindowEvent<Message>,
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
        match event {
            InputWindowEvent::Presented if self.index < SIZES.len() => {
                let p = h.last_presentation().unwrap();
                let scale = p.scale;
                let Some(start) = self.request else {
                    self.next(h, scale)?;
                    return Ok(WindowAction::Keep);
                };
                let logical = SIZES[self.index];
                let expected = logical.map(|x| (f64::from(x) * scale).round() as u32);
                if self
                    .scales
                    .is_some_and(|scales| scale != scales[self.index])
                {
                    self.request = None;
                    self.next(h, scale)?;
                } else if p.physical_size == expected && start <= p.at {
                    scenario::resized_hit(s, v, scale)?;
                    let elapsed = (p.at - start).as_nanos();
                    let monitor = h.placement().and_then(|a| a.monitor).map(|m| m.monitor);
                    println!(
                        "resize\t{logical:?}\t{expected:?}\t{scale}\t{elapsed}\t1000\t{monitor:?}"
                    );
                    self.request = None;
                    self.index += 1;
                    self.next(h, scale)?;
                    return Ok(WindowAction::Refresh);
                }
            }
            InputWindowEvent::Message(Message::Settled) => {
                self.idle = Some(counts());
                delay(h, Message::Finish, 10_000);
            }
            InputWindowEvent::Message(Message::Finish) => {
                assert_eq!(self.idle, Some(counts()));
                println!("resize-idle\t[0, 0]");
                assert!(b.close());
                return Ok(WindowAction::Close);
            }
            InputWindowEvent::TextureRejected(e) => return Err(e.to_string().into()),
            _ => {}
        }
        Ok(WindowAction::Keep)
    }
}
