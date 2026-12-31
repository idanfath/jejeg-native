use super::{
    answers::{compare, Answer},
    ffmpeg::decode,
};
use crate::{
    cpu_time, die,
    posture::{
        blink::{self, Blinks},
        features, Baseline, Session, State,
    },
    ram_mb,
    vision::face::{Detector, Frame},
};
use std::{fs, io::Read, path::Path};

fn halve(d: &[u8], w: usize, h: usize) -> Vec<u8> {
    let px = |x: usize, y: usize| d[y * w * 2 + x * 2] as u32;
    let uv = |x: usize, y: usize, c: usize| d[y * w * 2 + x / 2 * 4 + c] as u32;
    let mut o = Vec::with_capacity(d.len() / 4);
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(4) {
            let l = |x| (px(x, y) + px(x + 1, y) + px(x, y + 1) + px(x + 1, y + 1) + 2) / 4;
            let c =
                |c| (uv(x, y, c) + uv(x + 2, y, c) + uv(x, y + 1, c) + uv(x + 2, y + 1, c) + 2) / 4;
            o.extend([l(x), c(1), l(x + 2), c(3)].map(|v| v as u8));
        }
    }
    o
}

pub fn replay(video: &Path, fps: Option<f32>, half: bool, save: bool, blinking: bool) {
    let times = fs::read_to_string(video.with_extension("times"))
        .unwrap_or_else(|e| die(format!("{}: {e}", video.with_extension("times").display())));
    let mut lines = times.lines();
    let head: Vec<f32> = lines
        .next()
        .unwrap_or("")
        .split(' ')
        .filter_map(|x| x.parse().ok())
        .collect();
    let (w, h, mut base) = match head[..] {
        [w, h, 2.0, cy, size, nose_drop, roll] => (
            w,
            h,
            Some(Baseline {
                cy,
                size,
                nose_drop,
                roll,
            }),
        ),
        [w, h, _, _, _, _] => (w, h, None),
        _ => die("the .times file is damaged"),
    };
    let (w, h) = (w as usize, h as usize);

    let mut dec = decode(video);
    let mut pipe = dec.stdout.take().unwrap();
    let mut d = vec![0; w * h * 2];
    let k = if half { 0.5 } else { 1.0 };
    if base.is_none() {
        let mut dec = decode(video);
        let mut early = Vec::new();
        let (mut pipe, mut det) = (dec.stdout.take().unwrap(), Detector::new());
        for _ in lines
            .clone()
            .take_while(|ms| ms.parse::<f32>().is_ok_and(|t| t < 3000.0))
        {
            pipe.read_exact(&mut d).unwrap_or_else(|e| die(e));
            early.extend(
                det.detect(&Frame {
                    w,
                    h,
                    stride: w * 2,
                    d: &d,
                })
                .and_then(|f| features(&f)),
            );
        }
        let _ = (dec.kill(), dec.wait());
        base = Baseline::from(&early);
    }
    let b = base.unwrap_or_else(|| die("no usable face in the first 3 seconds"));
    let mut s = Session::new(Baseline {
        cy: b.cy * k,
        size: b.size * k,
        ..b
    });
    let fps = if blinking { Some(blink::FPS) } else { fps };
    s.blinks = blinking.then(Blinks::new);
    let (mut out, mut cpu, mut next, mut last) = (Vec::new(), 0.0, 0.0, 0.0);
    for ms in lines {
        if let Err(e) = pipe.read_exact(&mut d) {
            die(format!("the video is shorter than its .times file: {e}"));
        }
        let t = ms
            .parse::<f32>()
            .unwrap_or_else(|_| die("the .times file is damaged"))
            / 1000.0;
        if t < next - 0.01 {
            continue;
        }
        let small = if half { halve(&d, w, h) } else { Vec::new() };
        let frame = if half {
            Frame {
                w: w / 2,
                h: h / 2,
                stride: w,
                d: &small,
            }
        } else {
            Frame {
                w,
                h,
                stride: w * 2,
                d: &d,
            }
        };
        let c = cpu_time();
        let f = s.step(&frame, t - last);
        cpu += cpu_time() - c;
        next = (next + fps.map_or_else(|| s.pause(), |f| 1.0 / f)).max(t);
        last = t;
        out.push(Answer {
            t,
            state: s.tracker.state,
            v: f.map(|f| {
                let m = s.tracker.smooth.unwrap();
                [m.slump, m.lean * 12.0, f.cy / k, f.size / k, f.nose_drop]
            }),
        });
    }
    drop(pipe);
    let _ = dec.wait();
    if out.is_empty() {
        die("the recording is empty");
    }

    let count = |st| out.iter().filter(|a| a.state == st).count() as f32 / out.len() as f32 * 100.0;
    println!(
        "{} checks over {last:.0} s: upright {:.0}%, slouch {:.0}%, tilted {:.0}%, away {:.0}%",
        out.len(),
        count(State::Upright),
        count(State::Slouch),
        count(State::Lean),
        count(State::Away)
    );
    println!(
        "CPU {:.2} ms per check = {:.2}% of one core, RAM {:.1} MB",
        cpu * 1000.0 / out.len() as f32,
        cpu / last.max(0.001) * 100.0,
        ram_mb()
    );

    if let Some(b) = &s.blinks {
        let at: Vec<String> = b.times.iter().map(|t| format!("{t:.1}")).collect();
        return println!("\n{} blinks, at seconds: {}", at.len(), at.join(" "));
    }

    let file = video.with_extension("base");
    if save || !file.exists() {
        fs::write(&file, out.iter().map(Answer::line).collect::<String>())
            .unwrap_or_else(|e| die(e));
        return println!(
            "\nSaved as the base for later comparisons: {}",
            file.display()
        );
    }
    let base: Vec<Answer> = fs::read_to_string(&file)
        .unwrap_or_else(|e| die(e))
        .lines()
        .map(|l| Answer::parse(l).unwrap_or_else(|| die("the .base file is damaged")))
        .collect();
    if base.is_empty() {
        die("the .base file is empty");
    }
    compare(&base, &out);
}
