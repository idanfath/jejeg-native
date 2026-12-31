use config::{Blink, Config};

use jejeg::{
    camera::{self, record, replay},
    config, cpu_time, die, install, link, posture, ram_mb, stats, text, tray, tui, view,
    vision::{
        face::{self, Detector},
        net,
    },
    watcher,
};
use posture::{features, Baseline};
use std::{
    env, fs,
    io::{IsTerminal, Write},
    path::PathBuf,
    thread::sleep,
    time::Instant,
};
use watcher::{Look, Watcher};

const HELP: &str = "jejeg: watches your posture through the webcam. Nothing is sent anywhere,
and nothing is recorded unless you run `jejeg record`.

  jejeg              open the screen: live posture, summary and settings
  jejeg window       the same in a window
  jejeg run          watch in the background only: tray icon and reminders
  jejeg stop         stop watching
  jejeg calibrate    sit straight for 8 seconds; this becomes your straight position
  jejeg stats        the last 7 days
  jejeg config       where the settings are, and what they are now
  jejeg cameras [N]  list the webcams, or choose number N
  jejeg autostart    show whether it starts at login; add on or off to change it
  jejeg install      add the `jejeg` command and an app menu entry; run it again to update
  jejeg uninstall    remove those; settings and statistics stay

For testing (these use the webcam themselves, so `jejeg stop` first):
  jejeg record       save webcam video for testing (3 minutes, on this PC only)
  jejeg replay FILE  run a recording: the first time saves the answers, later runs compare with them
  jejeg bench        detection speed and memory, without the camera

  --fps N            checks per second (default 5; with --line it depends on how much you move; 15 for record)
  --auto             replay: use the automatic pace of --line
  --half             replay: shrink the video to 320x240 first
  --blink            also count blinks (uses more CPU and memory)
  --sample ON/EVERY  count blinks for ON of every EVERY seconds, e.g. 60/300 (much lighter)
  --line             one line of numbers instead of the picture (lightest)
  --picture          your face as an outline, next to where it was at calibration
  --save             replay: make this run the new base
  --seconds N        stop after N seconds
  --device PATH      camera, instead of the one in the settings";

fn main() {
    let (mut cmd, mut fps, mut line, mut save_base, mut seconds, mut device) =
        (String::new(), None, false, false, None, None);
    let (mut file, mut auto, mut half) = (None, false, false);
    let mut blink = Blink::Off;
    let mut args = env::args().skip(1);
    let bare = args.len() == 0;
    while let Some(a) = args.next() {
        let mut num = || {
            args.next()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
                .unwrap_or_else(|| die(format!("{a} needs a number")))
        };
        match a.as_str() {
            "--fps" => fps = Some(num().clamp(0.2, 30.0)),
            "--line" => line = true,
            "--picture" => {}
            "--blink" => blink = Blink::On,
            "--sample" => {
                blink = args
                    .next()
                    .and_then(|v| Blink::parse(&v))
                    .unwrap_or_else(|| die("--sample needs seconds, like 60/300"))
            }
            "--auto" => auto = true,
            "--half" => half = true,
            "--save" => save_base = true,
            "--seconds" => seconds = Some(num()),
            "--device" => {
                device = Some(args.next().unwrap_or_else(|| die("--device needs a path")))
            }
            "-h" | "--help" | "help" => return println!("{HELP}"),
            "run" => {
                return match args.next().as_deref() {
                    Some("--foreground") => tray::run(),
                    Some(x) => die(format!("unknown option {x}")),
                    None if link::connect().is_some() => {
                        println!("Already running. `jejeg` opens the screen.")
                    }
                    None => {
                        link::start();
                        println!("Jejeg is watching: look for the dot in the top bar. `jejeg` opens the screen, `jejeg stop` ends it.");
                    }
                }
            }
            "stop" => {
                return println!(
                    "{}",
                    if link::stop() {
                        Config::load().0.text().stopped
                    } else {
                        "Jejeg isn't running."
                    }
                )
            }
            "install" => return install::install(),
            "uninstall" => return install::uninstall(),
            "window" => {
                return if !link::open_window(None) {
                    die("the window (jejeg-app) isn't installed next to this program")
                }
            }
            "stats" => return stats::print(),
            "autostart" => return config::autostart(args.next()),
            "cameras" => return cameras(args.next()),
            "config" => {
                let (c, bad) = Config::load();
                println!("{}\n\n{c:#?}", Config::path().display());
                for l in bad {
                    println!("ignored: {l}");
                }
                return;
            }
            "calibrate" | "bench" | "detect" | "record" | "replay" if cmd.is_empty() => {
                cmd = a;
                if cmd == "detect" {
                    return detect_files(args);
                }
            }
            _ if cmd == "replay" && file.is_none() && !a.starts_with('-') => {
                file = Some(PathBuf::from(a))
            }
            _ => die(format!("unknown option {a}\n\n{HELP}")),
        }
    }
    if cmd == "bench" {
        return bench();
    }
    if cmd == "replay" {
        return replay::replay(
            &file.unwrap_or_else(|| die("replay needs a recording (.mkv)")),
            (!auto).then(|| fps.unwrap_or(5.0)),
            half,
            save_base,
            blink != Blink::Off,
        );
    }

    let screen = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if bare && screen {
        return tui::run(None);
    }
    if cmd == "calibrate" && screen && device.is_none() {
        return tui::run(Some("calibrate"));
    }

    if link::connect().is_some() {
        die("Jejeg is using the webcam in the background; `jejeg stop` first, or just run `jejeg`");
    }
    let cfg = Config::load().0;
    let webcam =
        config::pick_webcam(device.as_deref(), &cfg.camera, &text::EN).unwrap_or_else(|e| die(e));
    let base = match config::load_calibration(&webcam) {
        Some(b) if cmd != "calibrate" => b,
        _ => {
            println!("Sit up straight and look at the screen.");
            let b = watcher::calibrate(&webcam.path, &text::EN, |left, measuring, face, _| {
                print!(
                    "\r\x1b[K{} {:.0}{}",
                    if measuring {
                        "hold still"
                    } else {
                        "starting in"
                    },
                    left.ceil(),
                    if face { "" } else { "   (no face visible)" }
                );
                let _ = std::io::stdout().flush();
            });
            println!("\r\x1b[K");
            let b = b.unwrap_or_else(|e| die(e));
            config::save_calibration(&webcam, &b);
            b
        }
    };
    if cmd == "record" {
        let mut cam = camera::Camera::open_continuous(&webcam.path).unwrap_or_else(|e| die(e));
        return record::record(
            &mut cam,
            &base,
            config::data_dir().join("recordings"),
            fps.unwrap_or(15.0),
            seconds.unwrap_or(180.0),
        );
    }
    let picture = !line && std::io::stdout().is_terminal();
    let w = Watcher::new(&webcam.path, base, cfg.sensitivity, blink).unwrap_or_else(|e| die(e));
    watch(
        w,
        base,
        fps.or(picture.then_some(5.0)),
        picture,
        seconds.unwrap_or(f32::INFINITY),
    );
}

fn cameras(choose: Option<String>) {
    let all = config::webcams();
    if let Some(n) = choose {
        let c = n
            .parse::<usize>()
            .ok()
            .and_then(|n| all.get(n.wrapping_sub(1)))
            .unwrap_or_else(|| die("no webcam with that number, see `jejeg cameras`"));
        Config::set("camera", &c.name).unwrap_or_else(|e| die(e));
        if let Some(s) = link::connect() {
            link::send(&s, "reload");
        }
        return println!("Using {}.", c.name);
    }
    if all.is_empty() {
        println!("no webcam found");
    }
    let used = config::pick_webcam(None, &Config::load().0.camera, &text::EN).map(|w| w.path);
    for (i, w) in all.iter().enumerate() {
        println!(
            "{} {}  {}  ({}, {})",
            if used.as_ref() == Ok(&w.path) {
                "*"
            } else {
                " "
            },
            i + 1,
            w.name,
            w.path,
            if config::load_calibration(w).is_some() {
                "calibrated"
            } else {
                "not calibrated"
            }
        );
    }
}

fn watch(mut w: Watcher, base: Baseline, fps: Option<f32>, picture: bool, seconds: f32) {
    let tty = std::io::stdout().is_terminal();
    let start = Instant::now();
    let (mut drawn, mut shown, mut was_closed) = (false, 0.0, false);
    let (mut cpu, mut cpu_at, mut cpu_pct) = (cpu_time(), Instant::now(), 0.0);
    while start.elapsed().as_secs_f32() < seconds {
        sleep(w.pause(fps));
        let Some(Look { f, size, .. }) = w.check().unwrap_or_else(|e| die(e)) else {
            continue;
        };
        let (state, smooth, blinks) = (
            w.session.tracker.state,
            w.session.tracker.smooth,
            w.session.blinks.as_ref(),
        );
        if w.blinking() {
            let (t, closed) = (
                start.elapsed().as_secs_f32(),
                blinks.is_some_and(|b| b.closed()),
            );
            if t - shown < 0.19 && closed == was_closed {
                continue;
            }
            (shown, was_closed) = (t, closed);
        }
        if cpu_at.elapsed().as_secs_f32() > 3.0 {
            let now = cpu_time();
            cpu_pct = (now - cpu) / cpu_at.elapsed().as_secs_f32() * 100.0;
            (cpu, cpu_at) = (now, Instant::now());
        }
        let stats = format!("RAM {:.1} MB   CPU {:.1}%", ram_mb(), cpu_pct);
        if picture && fits() {
            let up = if drawn {
                format!("\x1b[{}A\r", view::ROWS)
            } else {
                String::new()
            };
            print!(
                "{up}{}",
                view::draw(size, f.as_ref(), &base, state, smooth, blinks, &stats)
            );
            let _ = std::io::stdout().flush();
            drawn = true;
            continue;
        }
        let (name, colour) = state.label();
        let detail = match (smooth, f) {
            (Some(s), Some(f)) if f.facing < 0.5 => format!(
                "slouch {:5.2}   tilt can't be judged from the side",
                s.slump
            ),
            (Some(s), Some(_)) => format!("slouch {:5.2}   tilt {:5.1}°", s.slump, s.lean * 12.0),
            _ => "no face visible".into(),
        } + &blinks.map_or(String::new(), |b| format!("   {}", view::blink_text(b)));
        if tty {
            drawn = false;
            print!("\r\x1b[K\x1b[1;{colour}m{name}\x1b[0m  {detail}   |  {stats}");
            let _ = std::io::stdout().flush();
        } else {
            println!("{name}  {detail}   |  {stats}");
        }
    }
    if tty {
        println!();
    }
}

fn fits() -> bool {
    let mut z: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe {
        libc::ioctl(1, libc::TIOCGWINSZ, &mut z) == 0
            && z.ws_row as usize > view::ROWS
            && z.ws_col as usize >= view::COLS
    }
}

fn bench() {
    let (mut net, rgb) = (net::Net::new(), vec![0.1; net::SIZE * net::SIZE * 3]);
    net.run(&rgb);
    let t = Instant::now();
    for _ in 0..200 {
        std::hint::black_box(net.run(&rgb).0[0]);
    }
    println!(
        "{:.2} ms per detection, RAM {:.1} MB",
        t.elapsed().as_secs_f32() * 5.0,
        ram_mb()
    );
}

fn detect_files(files: impl Iterator<Item = String>) {
    let mut det = Detector::new();
    for p in files {
        let d = fs::read(&p).unwrap_or_else(|e| die(format!("{p}: {e}")));
        if d.len() != 640 * 480 * 2 {
            die(format!("{p}: not a 640x480 YUYV frame"));
        }
        match det
            .detect(&face::Frame {
                w: 640,
                h: 480,
                stride: 1280,
                d: &d,
            })
            .and_then(|f| features(&f))
        {
            Some(f) => println!(
                "{:.3} {:.3} {:.4} {:.3} {:.2}",
                f.cy, f.size, f.nose_drop, f.roll, f.facing
            ),
            None => println!("none"),
        }
    }
}
