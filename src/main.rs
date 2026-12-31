mod cli;

use cli::{
    commands::{bench, cameras, detect_files},
    help::HELP,
    live::watch,
};
use jejeg::{
    background::{
        self,
        watcher::{self, Watcher},
    },
    camera::{self, record, replay, webcams},
    die, install, link,
    settings::{
        calibration,
        config::{Blink, Config},
        folders, login,
    },
    stats, terminal, text,
};
use std::{
    env,
    io::{IsTerminal, Write},
    path::PathBuf,
};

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
                    Some("--foreground") => background::run(),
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
            "autostart" => return login::autostart(args.next()),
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
        return terminal::run(None);
    }
    if cmd == "calibrate" && screen && device.is_none() {
        return terminal::run(Some("calibrate"));
    }

    if link::connect().is_some() {
        die("Jejeg is using the webcam in the background; `jejeg stop` first, or just run `jejeg`");
    }
    let cfg = Config::load().0;
    let webcam =
        webcams::pick(device.as_deref(), &cfg.camera, &text::EN).unwrap_or_else(|e| die(e));
    let base = match calibration::load(&webcam) {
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
            calibration::save(&webcam, &b);
            b
        }
    };
    if cmd == "record" {
        let mut cam = camera::Camera::open_continuous(&webcam.path).unwrap_or_else(|e| die(e));
        return record::record(
            &mut cam,
            &base,
            folders::data().join("recordings"),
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
