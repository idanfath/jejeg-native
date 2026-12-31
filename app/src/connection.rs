use crate::{monitor::show, state::*, *};
use jejeg::{
    background::watcher::PICTURE,
    link::{self, Status},
};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::{
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub type Link = Arc<Mutex<UnixStream>>;

pub fn send(l: &Link, cmd: &str) {
    link::send(&l.lock().unwrap(), cmd);
}

pub fn listen(ui: slint::Weak<App>, l: Link, mut bg: UnixStream) {
    let mut rgb = vec![0; PICTURE.0 * PICTURE.1 * 3];
    loop {
        let mut from = BufReader::new(&bg);
        let mut line = String::new();
        while {
            line.clear();
            from.read_line(&mut line).is_ok_and(|n| n > 0)
        } {
            let done = if let Some(marks) = line.strip_prefix("P ") {
                if from.read_exact(&mut rgb).is_err() {
                    break;
                }
                let m: Vec<f32> = marks
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                let picture = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                    &rgb,
                    PICTURE.0 as u32,
                    PICTURE.1 as u32,
                );
                ui.upgrade_in_event_loop(move |ui| {
                    if !ui.get_camera() || with(|s| s.camera_off) {
                        return;
                    }
                    with(|s| s.seen = Instant::now());
                    ui.set_picture(Image::from_rgb8(picture));
                    if let [x, y, base] = m[..] {
                        ui.set_eye_x(x);
                        ui.set_eye_y(y);
                        ui.set_eye_base(base);
                    }
                    ui.set_has_picture(true);
                })
            } else if let Some(pid) = line.strip_prefix("W ") {
                if pid.trim() == std::process::id().to_string() {
                    continue;
                }
                std::process::exit(0);
            } else {
                let Some(s) = Status::parse(&line) else { break };
                ui.upgrade_in_event_loop(move |ui| show(&ui, &s))
            };
            if done.is_err() {
                return;
            }
        }
        thread::sleep(Duration::from_millis(100));
        let Some(again) = link::connect() else {
            let _ = slint::quit_event_loop();
            return;
        };
        *l.lock().unwrap() = again.try_clone().unwrap_or_else(|e| jejeg::die(e));
        bg = again;
        let l = l.clone();
        let _ = ui.upgrade_in_event_loop(move |ui| {
            if ui.get_camera() {
                send(&l, "picture on");
            }
        });
    }
}
