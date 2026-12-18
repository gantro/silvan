//! The guided version waits for real native scale changes. No replay override.
use super::*;

const SIZES: [[u32; 2]; 4] = [[1100, 720], [1160, 760], [1140, 740], [1100, 720]];
const RESIZE_TIMEOUT: Duration = Duration::from_secs(10);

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
            let start = Instant::now();
            self.request = Some(start);
            self.request_size(h, start)?;
        }
        Ok(())
    }

    fn request_size(&self, h: &WindowHandle<Message>, start: Instant) -> silvan::Result<()> {
        h.request_resize(SIZES[self.index])
            .map_err(|e| e.to_string())?;
        // A native move loop can overwrite the request with its DPI-adjusted
        // bounds. It may also stop delivering frames once the drag ends.
        if self.scales.is_some() {
            delay(h, Message::CheckResize(start), 250);
        }
        Ok(())
    }

    fn retry_due(&self, start: Instant, now: Instant) -> silvan::Result<bool> {
        // A completed step or a move back to another scale retires its timer.
        if self.request != Some(start) {
            return Ok(false);
        }
        if now.duration_since(start) >= RESIZE_TIMEOUT {
            return Err(format!(
                "monitor walk timed out at step {} waiting for {:?} logical pixels",
                self.index + 1,
                SIZES[self.index]
            )
            .into());
        }
        Ok(true)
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
            InputWindowEvent::Message(Message::Close) => {
                b.close();
                return Ok(WindowAction::Close);
            }
            InputWindowEvent::Message(Message::CheckResize(start)) => {
                if self.retry_due(start, Instant::now())? {
                    // Measure from the original request even after retrying.
                    eprintln!("Retrying monitor resize at step {}", self.index + 1);
                    self.request_size(h, start)?;
                    return Ok(WindowAction::Refresh);
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_resize_retries_expire_and_cannot_resize_a_later_step() {
        let mut trace = Trace::new(&["--monitor-walk".into()]).unwrap();
        let first = Instant::now();
        let next = first + Duration::from_millis(250);
        trace.index = 1;
        trace.request = Some(first);
        assert!(trace.retry_due(first, next).unwrap());
        assert_eq!(trace.request, Some(first));
        assert!(trace.retry_due(first, first + RESIZE_TIMEOUT).is_err());

        trace.request = None;
        assert!(!trace.retry_due(first, next).unwrap());
        trace.index += 1;
        trace.request = Some(next);
        assert!(!trace.retry_due(first, first + RESIZE_TIMEOUT).unwrap());
        assert!(
            trace
                .retry_due(next, next + Duration::from_millis(250))
                .unwrap()
        );
    }
}
