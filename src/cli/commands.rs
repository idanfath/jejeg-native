use jejeg::{
    camera::webcams,
    die, link,
    posture::features,
    ram_mb,
    settings::{calibration, config::Config},
    text,
    vision::{
        face::{Detector, Frame},
        net,
    },
};
use std::{fs, time::Instant};

pub fn cameras(choose: Option<String>) {
    let all = webcams::list();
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
    let used = webcams::pick(None, &Config::load().0.camera, &text::EN).map(|w| w.path);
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
            if calibration::load(w).is_some() {
                "calibrated"
            } else {
                "not calibrated"
            }
        );
    }
}

pub fn bench() {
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

pub fn detect_files(files: impl Iterator<Item = String>) {
    let mut det = Detector::new();
    for p in files {
        let d = fs::read(&p).unwrap_or_else(|e| die(format!("{p}: {e}")));
        if d.len() != 640 * 480 * 2 {
            die(format!("{p}: not a 640x480 YUYV frame"));
        }
        match det
            .detect(&Frame {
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
