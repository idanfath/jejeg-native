use crate::posture::blink::Blinks;
use crate::posture::{deviation, Baseline, Deviation, Features, State};

pub const COLS: usize = 48;
pub const PIC_ROWS: usize = 18;
pub const ROWS: usize = PIC_ROWS + 7;

struct Canvas {
    bits: Vec<u8>,
    colour: Vec<u8>,
}

impl Canvas {
    fn dot(&mut self, x: f32, y: f32, colour: u8) {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= (COLS * 2) as f32 || y >= (PIC_ROWS * 4) as f32 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let i = y / 4 * COLS + x / 2;
        if self.colour[i] != colour {
            self.bits[i] = 0;
            self.colour[i] = colour;
        }
        self.bits[i] |= [[1, 8], [2, 16], [4, 32], [64, 128]][y % 4][x % 2];
    }

    #[allow(clippy::too_many_arguments)]
    fn face(
        &mut self,
        w: f32,
        cx: f32,
        cy: f32,
        eyes: f32,
        nose: f32,
        roll: f32,
        step: usize,
        colour: u8,
        lids: Option<bool>,
    ) {
        let k = (COLS * 2) as f32 / w;
        let (s, c) = roll.to_radians().sin_cos();
        let mut put = |u: f32, v: f32| {
            let (u, v) = (u * eyes, v * eyes);
            self.dot(
                (w - (cx + u * c - v * s)) * k,
                (cy + u * s + v * c) * k,
                colour,
            );
        };
        for i in (0..360).step_by(step) {
            let (b, a) = (i as f32).to_radians().sin_cos();
            put(a * 1.15, 0.35 + b * 1.6);
        }
        for i in -2..=2 {
            let d = i as f32 * 0.08;
            put(d, 1.1);
            if lids.is_none() {
                put(-0.5 + d, 0.0);
                put(0.5 + d, 0.0);
            }
        }
        for i in (0..360).step_by(15).filter(|_| lids.is_some()) {
            let (b, a) = (i as f32).to_radians().sin_cos();
            let b = if lids == Some(true) { 0.0 } else { b * 0.14 };
            put(-0.5 + a * 0.26, b);
            put(0.5 + a * 0.26, b);
        }
        for i in 0..6 {
            put(0.0, nose * i as f32 / 5.0);
        }
    }
}

fn bar(name: &str, v: f32, note: &str) -> String {
    let n = (v.clamp(0.0, 2.0) * 10.0).round() as usize;
    let cells: String = (0..20)
        .map(|i| {
            if i == 10 {
                '┃'
            } else if i < n {
                '█'
            } else {
                '·'
            }
        })
        .collect();
    format!(
        "{name:7}\x1b[{}m{cells}\x1b[0m {note}\x1b[K\n",
        if v > 1.0 { 31 } else { 32 }
    )
}

pub fn draw(
    size: (f32, f32),
    f: Option<&Features>,
    base: &Baseline,
    state: State,
    smooth: Option<Deviation>,
    blinks: Option<&Blinks>,
    stats: &str,
) -> String {
    let (name, colour) = state.label();
    let mut c = Canvas {
        bits: vec![0; COLS * PIC_ROWS],
        colour: vec![0; COLS * PIC_ROWS],
    };
    c.face(
        size.0,
        f.map_or(size.0 / 2.0, |f| f.cx),
        base.cy,
        base.size,
        base.nose_drop,
        base.roll,
        9,
        90,
        None,
    );
    if let Some(f) = f {
        c.face(
            size.0,
            f.cx,
            f.cy,
            f.size,
            f.nose_drop,
            base.roll + (f.roll - base.roll) * f.facing,
            2,
            colour,
            blinks.and_then(|b| b.open.map(|_| b.closed())),
        );
    }

    let mut o = format!("\x1b[1;{colour}m{name}\x1b[0m\x1b[K\n");
    for row in 0..PIC_ROWS {
        for i in row * COLS..(row + 1) * COLS {
            if c.bits[i] == 0 {
                o.push(' ');
            } else {
                o += &format!(
                    "\x1b[{}m{}",
                    c.colour[i],
                    char::from_u32(0x2800 + c.bits[i] as u32).unwrap()
                );
            }
        }
        o += "\x1b[0m\x1b[K\n";
    }
    let s = smooth.unwrap_or(Deviation {
        slump: 0.0,
        lean: 0.0,
    });
    o += &bar("slouch", s.slump, "");
    o += &if f.is_some_and(|f| f.facing < 0.5) {
        "tilt    can't be judged from the side\x1b[K\n".into()
    } else {
        bar(
            "tilt",
            s.lean.abs(),
            &format!("{:.0}°", (s.lean * 12.0).abs()),
        )
    };
    o += &format!(
        "{}\x1b[K\n",
        blinks.map_or("blinks off (--blink)".into(), blink_text)
    );
    o += &match f {
        Some(f) => format!("{}\x1b[K\n", why(f, base)),
        None => "no face visible\x1b[K\n".into(),
    };
    o += &format!(
        "\x1b[90mgrey: your calibrated position\x1b[0m\x1b[K\n\x1b[90m{stats}\x1b[0m\x1b[K\n"
    );
    o
}

pub fn blink_text(b: &Blinks) -> String {
    let rate = b
        .rate()
        .map_or("measuring".into(), |r| format!("{r:.0} per minute"));
    let now = match b.open {
        _ if !b.on => "resting",
        None => "\x1b[90mcan't see the eyes\x1b[0m",
        Some(_) if b.closed() => "\x1b[1;36mCLOSED\x1b[0m",
        _ => "open",
    };
    format!("blinks {:<4} {rate:14} {now}", b.times.len())
}

fn why(f: &Features, b: &Baseline) -> String {
    let (lower, closer, down) = (
        (f.cy - b.cy) / b.size,
        f.size / b.size - 1.0,
        f.nose_drop - b.nose_drop,
    );
    let mut v = Vec::new();
    if lower.abs() > 0.12 {
        v.push(if lower > 0.0 {
            "head lower"
        } else {
            "head higher"
        });
    }
    if closer.abs() > 0.08 {
        v.push(if closer > 0.0 {
            "closer"
        } else {
            "further back"
        });
    }
    if down.abs() > 0.08 {
        v.push(if down > 0.0 {
            "looking down"
        } else {
            "looking up"
        });
    }
    if deviation(f, b).lean.abs() > 0.5 {
        v.push("tilted");
    }
    if v.is_empty() {
        "matches your calibration".into()
    } else {
        v.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_its_height_and_explains_the_slouch() {
        let b = Baseline {
            cy: 200.0,
            size: 70.0,
            nose_drop: 0.5,
            roll: 0.0,
        };
        let f = Features {
            cx: 320.0,
            cy: 250.0,
            size: 80.0,
            nose_drop: 0.6,
            roll: 8.0,
            facing: 1.0,
            bottom: 380.0,
        };
        let d = deviation(&f, &b);
        let s = draw(
            (640.0, 480.0),
            Some(&f),
            &b,
            State::Slouch,
            Some(d),
            None,
            "stats",
        );
        println!("{s}");
        assert_eq!(s.lines().count(), ROWS);
        let side = draw(
            (640.0, 480.0),
            Some(&Features { facing: 0.0, ..f }),
            &b,
            State::Slouch,
            Some(d),
            None,
            "stats",
        );
        assert!(side.lines().count() == ROWS && side.contains("from the side"));
        assert!(s.contains("head lower, closer, looking down, tilted"));
        draw(
            (640.0, 480.0),
            Some(&Features {
                cy: 9000.0,
                cx: -900.0,
                ..f
            }),
            &b,
            State::Slouch,
            None,
            None,
            "",
        );
        assert_eq!(
            draw((640.0, 480.0), None, &b, State::Away, None, None, "")
                .lines()
                .count(),
            ROWS
        );
    }
}
