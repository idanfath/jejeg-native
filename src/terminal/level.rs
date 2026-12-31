use super::look::*;
use crate::link::{Kind, Status};

pub const DIAL: usize = 36;

pub fn dial(l: Look, s: &Status) -> Vec<String> {
    let (slump, lean) = s.dev.unwrap_or((0.0, 0.0));
    let (on, out) = (s.dev.is_some(), matches!(s.kind, Kind::Slouch | Kind::Tilt));
    let (mid, limit) = (17.5f32, 8.5);
    let k = 1.5 / lean.hypot(slump).max(1.5);
    let (bx, by) = (mid + lean * k * limit, mid + slump * k * limit);
    let ring: Vec<(i32, i32)> = (0..28)
        .map(|i| {
            let (s, c) = ((i as f32 + 0.5) * std::f32::consts::PI / 14.0).sin_cos();
            (
                (mid + 11.5 * c).round() as i32,
                (mid + 11.5 * s).round() as i32,
            )
        })
        .collect();
    let mark = if out { RED } else { DARK };
    let dot = |x: i32, y: i32| -> Option<Ink> {
        let (dx, dy) = (x as f32 - mid, y as f32 - mid);
        let (r, b) = (dx.hypot(dy), (x as f32 - bx).hypot(y as f32 - by));
        Some(if r > 18.0 {
            return None;
        } else if r > 16.9 {
            RIM
        } else if on && b < 3.1 {
            BUBBLE
        } else if on && b < 4.0 {
            mark
        } else if (dx.abs() < 1.0 || dy.abs() < 1.0) && r > 14.0 {
            DARK
        } else if ring.contains(&(x, y)) {
            mark
        } else if (r - 4.6).abs() < 0.55 {
            DARK
        } else if on {
            FLUID
        } else {
            EMPTY
        })
    };
    (0..DIAL as i32 / 2)
        .map(|row| {
            let (mut o, mut last) = (String::new(), String::new());
            for x in 0..DIAL as i32 {
                let (code, ch) = match (dot(x, row * 2), dot(x, row * 2 + 1)) {
                    (None, None) => ("0".into(), ' '),
                    (Some(a), None) => (format!("0;{}", l.code(38, a)), '▀'),
                    (None, Some(b)) => (format!("0;{}", l.code(38, b)), '▄'),
                    (Some(a), Some(b)) => (format!("0;{};{}", l.code(38, a), l.code(48, b)), '▀'),
                };
                if code != last {
                    o += &format!("\x1b[{code}m");
                    last = code;
                }
                o.push(ch);
            }
            o + "\x1b[0m"
        })
        .collect()
}
