//! Example SDK boundary. The worker can also read the line protocol from
//! a controller daemon. The UI resolves focus when each packet is delivered.
use silvan::{WindowHandle, devices::SixAxis};
use std::io::BufRead;

pub enum Message {
    Close,
    Packet(SixAxis),
    End,
}

// Recorded normalized output of a virtual six-axis source, in sample order.
// No physical controller identity is implied. The last report is stale.
#[cfg(feature = "accessibility")]
pub const RECORDING: &str = "connect
0.02 -0.01 0 0.05 0 0
0.55 0 0.55 0 0 0
0 0 0 0 0 0
0 0 0 0.55 -0.55 1
0 0 0 1 0.55 0.55
disconnect
1 1 1 1 1 1";

pub fn parse(line: &str) -> Option<SixAxis> {
    match line.trim() {
        "connect" => Some(SixAxis::Connected),
        "disconnect" => Some(SixAxis::Disconnected),
        line => {
            let mut it = line.split_whitespace();
            let mut axes = [0.; 6];
            for axis in &mut axes {
                *axis = it
                    .next()?
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (-1.0..=1.0).contains(v))?;
            }
            it.next().is_none().then_some(SixAxis::Motion(axes))
        }
    }
}
pub fn forward(reader: impl BufRead, window: WindowHandle<Message>) {
    for line in reader.lines().map_while(Result::ok) {
        let Some(packet) = parse(&line) else {
            eprintln!("Invalid controller packet, disconnecting.");
            break;
        };
        if !window.send(Message::Packet(packet)) {
            return;
        }
    }
    window.send(Message::End);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_partial_nonfinite_or_extra_reports() {
        for s in ["0 0 1", "0 0 0 0 0 0 0", "0 1 NaN 0 0 0", "0 0 2 0 0 0"] {
            assert!(parse(s).is_none());
        }
    }
}
