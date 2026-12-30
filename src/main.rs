mod camera;
mod face;
mod net;
mod posture;
mod view;

use camera::Camera;
use face::Detector;
use posture::{deviation, features, Baseline, Features, Tracker};
use std::{env, fs, io::{IsTerminal, Write}, path::PathBuf, process::exit, thread::sleep, time::{Duration, Instant}};

const HELP: &str = "jejeg: watches your posture through the webcam. Nothing is recorded or sent.

  jejeg              watch (calibrates first if needed)
  jejeg calibrate    sit straight for 5 seconds, then watch
  jejeg bench        detection speed and memory, without the camera

  --fps N            checks per second (default 5, or 2 with --line)
  --line             one line of numbers instead of the picture (lightest)
  --seconds N        stop after N seconds
  --device PATH      camera (default /dev/video0)";

fn die(e: impl std::fmt::Display) -> ! { eprintln!("jejeg: {e}"); exit(1) }

fn main() {
    let (mut cmd, mut fps, mut line, mut seconds, mut device) = (String::new(), None, false, f32::INFINITY, "/dev/video0".to_string());
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        let mut num = || args.next().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0).unwrap_or_else(|| die(format!("{a} needs a number")));
        match a.as_str() {
            "--fps" => fps = Some(num().clamp(0.2, 30.0)),
            "--line" => line = true,
            "--seconds" => seconds = num(),
            "--device" => device = args.next().unwrap_or_else(|| die("--device needs a path")),
            "-h" | "--help" | "help" => return println!("{HELP}"),
            "calibrate" | "bench" | "detect" => { cmd = a; if cmd == "detect" { return detect_files(args) } }
            _ => die(format!("unknown option {a}\n\n{HELP}")),
        }
    }
    if cmd == "bench" { return bench(); }

    let saved = load();
    let mut cam = Camera::open(&device).unwrap_or_else(|e| die(e));
    let mut det = Detector::new();
    let base = match saved { Some(b) if cmd != "calibrate" => b, _ => calibrate(&mut cam, &mut det) };
    let picture = !line && std::io::stdout().is_terminal();
    watch(&mut cam, &mut det, base, fps.unwrap_or(if picture { 5.0 } else { 2.0 }), picture, seconds);
}

fn look(cam: &mut Camera, det: &mut Detector) -> (Option<Features>, (f32, f32)) {
    cam.frame(|f| (det.detect(f).and_then(|x| features(&x)), (f.w as f32, f.h as f32))).unwrap_or_else(|e| die(e))
}

fn calibrate(cam: &mut Camera, det: &mut Detector) -> Baseline {
    println!("Sit up straight and look at the screen.");
    let start = Instant::now();
    let mut samples = Vec::new();
    loop {
        let t = start.elapsed().as_secs_f32();
        if t > 8.0 { break; }
        let f = look(cam, det).0;
        if t > 3.0 { samples.extend(f); }
        let text = if t < 3.0 { format!("starting in {:.0}", (3.0 - t).ceil()) } else { format!("hold still {:.0}", (8.0 - t).ceil()) };
        print!("\r\x1b[K{text}{}", if f.is_none() { "   (no face visible)" } else { "" });
        let _ = std::io::stdout().flush();
        sleep(Duration::from_millis(80));
    }
    println!("\r\x1b[K");
    let b = Baseline::from(&samples).unwrap_or_else(|| die("couldn't see your face well enough; check the light and the camera, then try again"));
    save(&b);
    b
}

fn watch(cam: &mut Camera, det: &mut Detector, base: Baseline, fps: f32, picture: bool, seconds: f32) {
    let tty = std::io::stdout().is_terminal();
    let (start, step) = (Instant::now(), Duration::from_secs_f32(1.0 / fps));
    let (mut tracker, mut last, mut last_seen) = (Tracker::new(), Instant::now(), None::<(Features, f32)>);
    let mut drawn = false;
    let (mut cpu, mut cpu_at, mut cpu_pct, mut next) = (cpu_time(), Instant::now(), 0.0, Instant::now());
    while start.elapsed().as_secs_f32() < seconds {
        let (f, size) = look(cam, det);
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        let dev = f.map(|f| deviation(&f, &base));
        if let (Some(f), Some(d)) = (f, dev) { last_seen = Some((f, d.slump)); }
        let lost_down = last_seen.is_some_and(|(f, slump)| f.bottom > size.1 * 0.92 || slump > 0.8);
        let state = tracker.update(dt, dev, lost_down);

        if cpu_at.elapsed().as_secs_f32() > 3.0 {
            let now = cpu_time();
            cpu_pct = (now - cpu) / cpu_at.elapsed().as_secs_f32() * 100.0;
            (cpu, cpu_at) = (now, Instant::now());
        }
        let (name, colour) = state.label();
        let detail = match (tracker.smooth, f) {
            (Some(s), Some(f)) => format!("slouch {:5.2}   tilt {:5.1}°   turned {:2.0}°", s.slump, s.lean * 12.0, f.yaw),
            _ => "no face visible".into(),
        };
        let stats = format!("RAM {:.1} MB   CPU {:.1}%", ram_mb(), cpu_pct);
        if picture && fits() {
            let up = if drawn { format!("\x1b[{}A\r", view::ROWS) } else { String::new() };
            print!("{up}{}", view::draw(size, f.as_ref(), &base, state, tracker.smooth, &stats));
            let _ = std::io::stdout().flush();
            drawn = true;
        } else if tty { drawn = false; print!("\r\x1b[K\x1b[1;{colour}m{name}\x1b[0m  {detail}   |  {stats}"); let _ = std::io::stdout().flush(); }
        else { println!("{name}  {detail}   |  {stats}"); }

        next = (next + step).max(Instant::now() - step);
        sleep(next.saturating_duration_since(Instant::now()));
    }
    if tty { println!(); }
}

fn fits() -> bool {
    let mut z: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut z) == 0 && z.ws_row as usize > view::ROWS && z.ws_col as usize >= view::COLS }
}

fn bench() {
    let (net, rgb) = (net::Net::new(), vec![0.1; net::SIZE * net::SIZE * 3]);
    net.run(&rgb);
    let t = Instant::now();
    for _ in 0..200 { std::hint::black_box(net.run(&rgb)); }
    println!("{:.2} ms per detection, RAM {:.1} MB", t.elapsed().as_secs_f32() * 5.0, ram_mb());
}

fn detect_files(files: impl Iterator<Item = String>) {
    let mut det = Detector::new();
    for p in files {
        let d = fs::read(&p).unwrap_or_else(|e| die(format!("{p}: {e}")));
        if d.len() != 640 * 480 * 2 { die(format!("{p}: not a 640x480 YUYV frame")); }
        match det.detect(&face::Frame { w: 640, h: 480, stride: 1280, d: &d }).and_then(|f| features(&f)) {
            Some(f) => println!("{:.3} {:.3} {:.4} {:.3} {:.2}", f.cy, f.eyes, f.nose_drop, f.roll, f.yaw),
            None => println!("none"),
        }
    }
}

fn path() -> PathBuf {
    let dir = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    dir.join("jejeg/calibration")
}

fn save(b: &Baseline) {
    let p = path();
    let r = fs::create_dir_all(p.parent().unwrap()).and_then(|_| fs::write(&p, format!("{} {} {} {}\n", b.cy, b.eyes, b.nose_drop, b.roll)));
    if let Err(e) = r { eprintln!("calibration not saved: {e}"); }
}

fn load() -> Option<Baseline> {
    let v: Vec<f32> = fs::read_to_string(path()).ok()?.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match v[..] { [cy, eyes, nose_drop, roll] if eyes > 0.0 => Some(Baseline { cy, eyes, nose_drop, roll }), _ => None }
}

fn ram_mb() -> f32 {
    let pages = fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split(' ').nth(1)?.parse::<f32>().ok()).unwrap_or(0.0);
    pages * unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as f32 / 1048576.0
}

fn cpu_time() -> f32 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) };
    t.tv_sec as f32 + t.tv_nsec as f32 / 1e9
}
