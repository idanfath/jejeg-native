use crate::{
    blink::{self, Blinks},
    camera::Camera,
    cpu_time, die,
    face::{Detector, Frame},
    posture::{features, Baseline, Session, State},
    ram_mb,
};
use std::{
    fs,
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Instant,
};

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn on_stop(_: i32) {
    STOP.store(true, Relaxed);
}

fn ffmpeg(args: &[&str]) -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(args)
        .process_group(0);
    c
}

fn spawn(mut c: Command) -> Child {
    c.spawn()
        .unwrap_or_else(|e| die(format!("can't run ffmpeg: {e}")))
}

fn decode(video: &Path) -> Child {
    let mut c = ffmpeg(&["-i"]);
    c.arg(video)
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuyv422",
            "-",
        ])
        .stdout(Stdio::piped());
    spawn(c)
}

pub fn record(cam: &mut Camera, base: &Baseline, dir: PathBuf, fps: f32, seconds: f32) {
    unsafe {
        libc::umask(0o077);
        libc::signal(
            libc::SIGINT,
            on_stop as extern "C" fn(i32) as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGTERM,
            on_stop as extern "C" fn(i32) as libc::sighandler_t,
        );
    }
    fs::create_dir_all(&dir).unwrap_or_else(|e| die(format!("{}: {e}", dir.display())));
    let name = std::time::UNIX_EPOCH
        .elapsed()
        .map_or(0, |d| d.as_secs())
        .to_string();
    let video = dir.join(&name).with_extension("mkv");
    let (w, h) = cam.size();
    let mut enc = spawn({
        let mut c = ffmpeg(&[
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuyv422",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &fps.to_string(),
            "-i",
            "-",
            "-c:v",
            "ffv1",
            "-level",
            "3",
            "-pix_fmt",
            "yuv422p",
        ]);
        c.arg(&video).stdin(Stdio::piped());
        c
    });
    let mut pipe = enc.stdin.take().unwrap();
    let mut times = format!(
        "{w} {h} 2 {} {} {} {}\n",
        base.cy, base.size, base.nose_drop, base.roll
    );
    let (start, mut next, mut shown, mut n) = (Instant::now(), 0.0, u32::MAX, 0);
    let mut failed = None;
    println!("Recording. Just use your PC normally. Ctrl+C stops and saves.");
    while !STOP.load(Relaxed) && start.elapsed().as_secs_f32() < seconds {
        let r = cam.frame(|f| {
            let t = start.elapsed().as_secs_f32();
            if t < next - 0.01 {
                return Ok(());
            }
            next = (next + 1.0 / fps).max(t);
            times += &format!("{}\n", (t * 1000.0) as u32);
            n += 1;
            f.d.chunks_exact(f.stride)
                .try_for_each(|row| pipe.write_all(&row[..w * 2]))
        });
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                failed = Some(format!("ffmpeg stopped: {e}"));
                break;
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
        let s = start.elapsed().as_secs() as u32;
        if s != shown {
            shown = s;
            print!(
                "\r\x1b[K{}:{:02} of {}:{:02}",
                s / 60,
                s % 60,
                seconds as u32 / 60,
                seconds as u32 % 60
            );
            let _ = std::io::stdout().flush();
        }
    }
    drop(pipe);
    let ok = enc.wait().is_ok_and(|s| s.success());
    fs::write(video.with_extension("times"), times).unwrap_or_else(|e| die(e));
    println!();
    if let Some(e) = failed {
        eprintln!("jejeg: {e}");
    }
    if !ok {
        die("ffmpeg could not save the video");
    }
    let mb = fs::metadata(&video).map_or(0, |m| m.len()) as f32 / 1e6;
    println!(
        "Saved {n} frames ({:.1} per second), {mb:.0} MB\n\nnext:  jejeg replay {}",
        n as f32 / start.elapsed().as_secs_f32(),
        video.display()
    );
}

struct Answer {
    t: f32,
    state: State,
    v: Option<[f32; 5]>,
}

impl Answer {
    fn line(&self) -> String {
        let v = self
            .v
            .map_or("none".into(), |v| v.map(|x| format!("{x:.4}")).join(" "));
        format!("{:.3} {:?} {v}\n", self.t, self.state)
    }
    fn parse(l: &str) -> Option<Answer> {
        let mut p = l.split(' ');
        let t = p.next()?.parse().ok()?;
        let name = p.next()?;
        let state = [State::Upright, State::Slouch, State::Lean, State::Away]
            .into_iter()
            .find(|s| format!("{s:?}") == name)?;
        let v: Option<Vec<f32>> = p.map(|x| x.parse().ok()).collect();
        Some(Answer {
            t,
            state,
            v: v.and_then(|v| v.try_into().ok()),
        })
    }
}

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

fn compare(base: &[Answer], new: &[Answer]) {
    let (mut same, mut lost, mut found, mut n, mut sum, mut max) =
        (0, 0, 0, 0f32, [0f32; 5], [0f32; 5]);
    let mut differ: Vec<(f32, f32, State, State)> = Vec::new();
    let mut open = false;
    for b in base {
        let a = &new[new
            .partition_point(|a| a.t <= b.t + 0.001)
            .saturating_sub(1)];
        if a.state == b.state {
            same += 1;
            open = false;
        } else {
            match differ.last_mut() {
                Some(l) if open && (l.2, l.3) == (b.state, a.state) => l.1 = b.t,
                _ => differ.push((b.t, b.t, b.state, a.state)),
            }
            open = true;
        }
        match (b.v, a.v) {
            (Some(x), Some(y)) => {
                n += 1.0;
                for i in 0..5 {
                    let d = (x[i] - y[i]).abs();
                    sum[i] += d;
                    max[i] = max[i].max(d);
                }
            }
            (Some(_), None) => lost += 1,
            (None, Some(_)) => found += 1,
            _ => {}
        }
    }
    println!(
        "\nCompared with the base:\n  same state         {:.1}% of the time",
        same as f32 / base.len() as f32 * 100.0
    );
    println!(
        "  face lost / newly found   {lost} / {found} of {} checks",
        base.len()
    );
    for (i, name) in [
        "slouch score",
        "tilt (deg)",
        "eye height (px)",
        "face size (px)",
        "nose",
    ]
    .iter()
    .enumerate()
    {
        println!(
            "  {name:18} differs {:.3} on average, {:.3} at most",
            sum[i] / n.max(1.0),
            max[i]
        );
    }
    if !differ.is_empty() {
        println!("  different at:");
    }
    for (a, b, was, now) in differ.iter().take(20) {
        println!("    {a:.1}-{b:.1} s   {was:?} -> {now:?}");
    }
    if differ.len() > 20 {
        println!("    ... and {} more", differ.len() - 20);
    }
}
