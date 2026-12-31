use crate::link;
use std::{
    fs,
    process::{Command, Stdio},
    thread,
};

const RATE: f32 = 48000.0;
pub const NAMES: [&str; 5] = ["off", "knock", "bell", "marimba", "glass"];

fn partials(name: &str) -> Vec<(f32, f32, f32, f32, f32)> {
    match name {
        "knock" => vec![
            (0.0, 196.0, 0.5, 0.18, 0.002),
            (0.0, 523.0, 0.25, 0.06, 0.001),
            (0.0, 1307.0, 0.08, 0.025, 0.001),
        ],
        "bell" => [
            (1.0, 0.32, 2.4),
            (2.0, 0.12, 1.6),
            (2.76, 0.1, 1.1),
            (5.4, 0.04, 0.5),
        ]
        .map(|(r, g, d)| (0.0, 784.0 * r, g, d, 0.006))
        .into(),
        "marimba" => [(0.0, 659.3), (0.16, 523.3)]
            .iter()
            .flat_map(|&(t, f)| [(t, f, 0.4, 0.7, 0.003), (t, f * 3.93, 0.08, 0.12, 0.002)])
            .collect(),
        "glass" => vec![
            (0.0, 1568.0, 0.18, 1.2, 0.002),
            (0.0, 1568.0 * 2.71, 0.05, 0.5, 0.002),
        ],
        _ => vec![],
    }
}

fn samples(name: &str) -> Vec<i16> {
    let p = partials(name);
    let end = p.iter().map(|p| p.0 + p.3).fold(0.0, f32::max) + 0.05;
    (0..(end * RATE) as usize)
        .map(|i| {
            let v: f32 = p
                .iter()
                .map(|&(start, freq, gain, len, attack)| {
                    let t = i as f32 / RATE - start;
                    if !(0.0..=len).contains(&t) {
                        return 0.0;
                    }
                    let loud = if t < attack {
                        gain * t / attack
                    } else {
                        gain * (0.0001 / gain).powf((t - attack) / (len - attack))
                    };
                    loud * (std::f32::consts::TAU * freq * t).sin()
                })
                .sum();
            ((v * 0.8).clamp(-1.0, 1.0) * 32767.0) as i16
        })
        .collect()
}

fn wav(name: &str) -> Vec<u8> {
    let s = samples(name);
    let (rate, bytes) = (RATE as u32, s.len() as u32 * 2);
    let mut o = b"RIFF".to_vec();
    o.extend((36 + bytes).to_le_bytes());
    o.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    o.extend(rate.to_le_bytes());
    o.extend((rate * 2).to_le_bytes());
    o.extend(b"\x02\0\x10\0data");
    o.extend(bytes.to_le_bytes());
    o.extend(s.iter().flat_map(|v| v.to_le_bytes()));
    o
}

pub fn play(name: &'static str) {
    if name == NAMES[0] {
        return;
    }
    thread::spawn(move || {
        let file = link::dir().join(format!("jejeg-{name}.wav"));
        if !file.exists() {
            let new = file.with_extension(std::process::id().to_string());
            if let Err(e) = fs::write(&new, wav(name)).and_then(|_| fs::rename(&new, &file)) {
                return eprintln!("no sound: {e}");
            }
        }
        let works = ["pw-play", "paplay", "aplay"].iter().any(|p| {
            Command::new(p)
                .arg(&file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        });
        if !works {
            eprintln!("no sound: pw-play, paplay and aplay all failed");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_chime_is_audible_and_ends_in_silence() {
        for n in &NAMES[1..] {
            let s = samples(n);
            let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!((3000..32767).contains(&peak), "{n} {peak}");
            assert!(
                s[0] == 0 && s[s.len() - 2000..].iter().all(|v| v.abs() < 20),
                "{n} clicks"
            );
            let w = wav(n);
            assert_eq!(
                (w.len(), &w[4..8]),
                (44 + s.len() * 2, &(w.len() as u32 - 8).to_le_bytes()[..])
            );
            if let Ok(d) = std::env::var("JEJEG_SOUNDS") {
                fs::write(format!("{d}/{n}.wav"), w).unwrap();
            }
        }
    }
}
