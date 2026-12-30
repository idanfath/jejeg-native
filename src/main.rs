mod blink;
mod camera;
mod face;
mod mesh;
mod net;
mod posture;
mod record;
mod view;

use camera::Camera;
use face::Detector;
use posture::{features, Baseline, Session};
use std::{env, fs, io::{IsTerminal, Write}, path::PathBuf, process::exit, thread::sleep, time::{Duration, Instant}};

const HELP: &str = "jejeg: watches your posture through the webcam. Nothing is sent anywhere,
and nothing is recorded unless you run `jejeg record`.

  jejeg              watch (calibrates first if needed)
  jejeg calibrate    sit straight for 5 seconds, then watch
  jejeg record       save webcam video for testing (3 minutes, on this PC only)
  jejeg replay FILE  run a recording: the first time saves the answers, later runs compare with them
  jejeg bench        detection speed and memory, without the camera

  --fps N            checks per second (default 5; with --line it depends on how much you move; 15 for record)
  --auto             replay: use the automatic pace of --line
  --half             replay: shrink the video to 320x240 first
  --blink            also count blinks (uses more CPU and memory)
  --sample ON/EVERY  count blinks for ON of every EVERY seconds, e.g. 60/300 (much lighter)
  --line             one line of numbers instead of the picture (lightest)
  --save             replay: make this run the new base
  --seconds N        stop after N seconds
  --device PATH      camera (default /dev/video0)";

fn die(e: impl std::fmt::Display) -> ! { eprintln!("jejeg: {e}"); exit(1) }

fn main() {
    let (mut cmd, mut fps, mut line, mut save_base, mut seconds, mut device) = (String::new(), None, false, false, None, "/dev/video0".to_string());
    let (mut file, mut auto, mut half) = (None, false, false);
    let (mut blinking, mut sample) = (false, None);
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        let mut num = || args.next().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0).unwrap_or_else(|| die(format!("{a} needs a number")));
        match a.as_str() {
            "--fps" => fps = Some(num().clamp(0.2, 30.0)),
            "--line" => line = true,
            "--blink" => blinking = true,
            "--sample" => {
                let v = args.next().and_then(|v| { let (a, b) = v.split_once('/')?; Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)) });
                sample = Some(v.filter(|(on, every)| *on > 0.0 && on < every).unwrap_or_else(|| die("--sample needs seconds, like 60/300")));
                blinking = true;
            }
            "--auto" => auto = true,
            "--half" => half = true,
            "--save" => save_base = true,
            "--seconds" => seconds = Some(num()),
            "--device" => device = args.next().unwrap_or_else(|| die("--device needs a path")),
            "-h" | "--help" | "help" => return println!("{HELP}"),
            "calibrate" | "bench" | "detect" | "record" | "replay" if cmd.is_empty() => { cmd = a; if cmd == "detect" { return detect_files(args) } }
            _ if cmd == "replay" && file.is_none() && !a.starts_with('-') => file = Some(PathBuf::from(a)),
            _ => die(format!("unknown option {a}\n\n{HELP}")),
        }
    }
    if cmd == "bench" { return bench(); }
    if cmd == "replay" { return record::replay(&file.unwrap_or_else(|| die("replay needs a recording (.mkv)")), (!auto).then(|| fps.unwrap_or(5.0)), half, save_base, blinking); }

    let saved = load();
    let mut cam = Camera::open(&device).unwrap_or_else(|e| die(e));
    let base = match saved { Some(b) if cmd != "calibrate" => b, _ => calibrate(&mut cam) };
    if cmd == "record" {
        drop(cam);
        let mut cam = Camera::open_continuous(&device).unwrap_or_else(|e| die(e));
        return record::record(&mut cam, &base, data_dir().join("recordings"), fps.unwrap_or(15.0), seconds.unwrap_or(180.0));
    }
    if blinking { drop(cam); cam = Camera::open_continuous(&device).unwrap_or_else(|e| die(e)); }
    let picture = !line && std::io::stdout().is_terminal();
    watch(&mut cam, base, fps.or(picture.then_some(5.0)), picture, seconds.unwrap_or(f32::INFINITY), blinking, sample);
}

fn calibrate(cam: &mut Camera) -> Baseline {
    let mut det = Detector::new();
    println!("Sit up straight and look at the screen.");
    let start = Instant::now();
    let mut samples = Vec::new();
    loop {
        let t = start.elapsed().as_secs_f32();
        if t > 8.0 { break; }
        let f = cam.frame(|f| det.detect(f).and_then(|x| features(&x))).unwrap_or_else(|e| die(e));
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

fn watch(cam: &mut Camera, base: Baseline, fps: Option<f32>, picture: bool, seconds: f32, blinking: bool, sample: Option<(f32, f32)>) {
    let tty = std::io::stdout().is_terminal();
    let start = Instant::now();
    let (mut session, mut last) = (Session::new(base), Instant::now());
    session.blinks = blinking.then(blink::Blinks::new);
    let (mut drawn, mut due, mut shown, mut was_closed) = (false, 0.0, 0.0, false);
    let (mut cpu, mut cpu_at, mut cpu_pct, mut next) = (cpu_time(), Instant::now(), 0.0, Instant::now());
    while start.elapsed().as_secs_f32() < seconds {
        let blinking = blinking && sample.is_none_or(|(on, every)| start.elapsed().as_secs_f32() % every < on);
        if let Some(b) = &mut session.blinks { b.set(blinking); cam.set_continuous(blinking).unwrap_or_else(|e| die(e)); }
        let seen = cam.frame(|fr| {
            let t = start.elapsed().as_secs_f32();
            if blinking { if t < due - 0.01 { return None; } due = (due + 1.0 / blink::FPS).max(t); }
            let dt = last.elapsed().as_secs_f32();
            last = Instant::now();
            Some((session.step(fr, dt), (fr.w as f32, fr.h as f32)))
        }).unwrap_or_else(|e| die(e));
        let Some((f, size)) = seen else { continue };
        if blinking {
            let (t, closed) = (start.elapsed().as_secs_f32(), session.blinks.as_ref().unwrap().closed());
            if t - shown < 0.19 && closed == was_closed { continue; }
            (shown, was_closed) = (t, closed);
        }
        let (state, smooth) = (session.tracker.state, session.tracker.smooth);

        if cpu_at.elapsed().as_secs_f32() > 3.0 {
            let now = cpu_time();
            cpu_pct = (now - cpu) / cpu_at.elapsed().as_secs_f32() * 100.0;
            (cpu, cpu_at) = (now, Instant::now());
        }
        let (name, colour) = state.label();
        let detail = match (smooth, f) {
            (Some(s), Some(f)) => format!("slouch {:5.2}   tilt {:5.1}°   {}", s.slump, s.lean * 12.0, if f.facing < 0.5 { "side view" } else { "" }),
            _ => "no face visible".into(),
        };
        let detail = session.blinks.as_ref().map_or(detail.clone(), |b| format!("{detail}   {}", view::blink_text(b)));
        let stats = format!("RAM {:.1} MB   CPU {:.1}%", ram_mb(), cpu_pct);
        if picture && fits() {
            let up = if drawn { format!("\x1b[{}A\r", view::ROWS) } else { String::new() };
            print!("{up}{}", view::draw(size, f.as_ref(), &base, state, smooth, session.blinks.as_ref(), &stats));
            let _ = std::io::stdout().flush();
            drawn = true;
        } else if tty { drawn = false; print!("\r\x1b[K\x1b[1;{colour}m{name}\x1b[0m  {detail}   |  {stats}"); let _ = std::io::stdout().flush(); }
        else { println!("{name}  {detail}   |  {stats}"); }

        if blinking { next = Instant::now(); continue; }
        let step = Duration::from_secs_f32(fps.map_or_else(|| session.pause(), |f| 1.0 / f));
        next = (next + step).max(Instant::now());
        sleep(next.saturating_duration_since(Instant::now()));
    }
    if tty { println!(); }
}

fn fits() -> bool {
    let mut z: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut z) == 0 && z.ws_row as usize > view::ROWS && z.ws_col as usize >= view::COLS }
}

fn bench() {
    let (mut net, rgb) = (net::Net::new(), vec![0.1; net::SIZE * net::SIZE * 3]);
    net.run(&rgb);
    let t = Instant::now();
    for _ in 0..200 { std::hint::black_box(net.run(&rgb).0[0]); }
    println!("{:.2} ms per detection, RAM {:.1} MB", t.elapsed().as_secs_f32() * 5.0, ram_mb());
}

fn detect_files(files: impl Iterator<Item = String>) {
    let mut det = Detector::new();
    for p in files {
        let d = fs::read(&p).unwrap_or_else(|e| die(format!("{p}: {e}")));
        if d.len() != 640 * 480 * 2 { die(format!("{p}: not a 640x480 YUYV frame")); }
        match det.detect(&face::Frame { w: 640, h: 480, stride: 1280, d: &d }).and_then(|f| features(&f)) {
            Some(f) => println!("{:.3} {:.3} {:.4} {:.3} {:.2}", f.cy, f.size, f.nose_drop, f.roll, f.facing),
            None => println!("none"),
        }
    }
}

fn path() -> PathBuf {
    let dir = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    dir.join("jejeg/calibration")
}

fn data_dir() -> PathBuf {
    env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share")).join("jejeg")
}

fn save(b: &Baseline) {
    let p = path();
    let r = fs::create_dir_all(p.parent().unwrap()).and_then(|_| fs::write(&p, format!("2 {} {} {} {}\n", b.cy, b.size, b.nose_drop, b.roll)));
    if let Err(e) = r { eprintln!("calibration not saved: {e}"); }
}

fn load() -> Option<Baseline> {
    let v: Vec<f32> = fs::read_to_string(path()).ok()?.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match v[..] { [2.0, cy, size, nose_drop, roll] if size > 0.0 => Some(Baseline { cy, size, nose_drop, roll }), _ => None }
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
