use super::folders;
use crate::{
    camera::webcams::{self, Webcam},
    posture::Baseline,
};
use std::{fs, path::PathBuf};

fn file(cam: &Webcam) -> PathBuf {
    let slug: String = cam
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    folders::config().join(format!("calibration-{slug}"))
}

pub fn save(cam: &Webcam, b: &Baseline) {
    let r = fs::create_dir_all(folders::config()).and_then(|_| {
        fs::write(
            file(cam),
            format!("2 {} {} {} {}\n", b.cy, b.size, b.nose_drop, b.roll),
        )
    });
    if let Err(e) = r {
        eprintln!("calibration not saved: {e}");
    }
}

pub fn load(cam: &Webcam) -> Option<Baseline> {
    let old = folders::config().join("calibration");
    if old.exists() && !file(cam).exists() && webcams::list().len() == 1 {
        let _ = fs::rename(&old, file(cam));
    }
    let v: Vec<f32> = fs::read_to_string(file(cam))
        .ok()?
        .split_whitespace()
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    match v[..] {
        [2.0, cy, size, nose_drop, roll] if size > 0.0 => Some(Baseline {
            cy,
            size,
            nose_drop,
            roll,
        }),
        _ => None,
    }
}
