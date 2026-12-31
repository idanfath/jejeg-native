use crate::{
    camera::Camera,
    posture::{
        blink::{self, Blinks},
        features, Baseline, Features, Session,
    },
    settings::config::Blink,
    text::Text,
    vision::face::Frame,
};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

pub const PICTURE: (usize, usize) = (320, 240);

pub fn picture(f: &Frame) -> Vec<u8> {
    let (w, h) = PICTURE;
    let mut o = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let line = &f.d[y * f.h / h * f.stride..];
        for x in (0..w).rev() {
            let p = &line[x * f.w / w / 2 * 4..][..4];
            let (l, u, v) = (
                1.164 * ((p[0] as f32 + p[2] as f32) / 2.0 - 16.0),
                p[1] as f32 - 128.0,
                p[3] as f32 - 128.0,
            );
            o.extend([l + 1.596 * v, l - 0.392 * u - 0.813 * v, l + 2.017 * u].map(|c| c as u8));
        }
    }
    o
}

pub struct Watcher {
    pub show: bool,
    cam: Camera,
    pub session: Session,
    blink: Blink,
    start: Instant,
    last: Instant,
    due: f32,
}

pub struct Look {
    pub f: Option<Features>,
    pub size: (f32, f32),
    pub dt: f32,
    pub picture: Option<Vec<u8>>,
}

impl Watcher {
    pub fn new(
        path: &str,
        base: Baseline,
        sensitivity: f32,
        blink: Blink,
    ) -> Result<Watcher, String> {
        let cam = if blink == Blink::Off {
            Camera::open(path)?
        } else {
            Camera::open_continuous(path)?
        };
        let mut session = Session::new(base);
        session.sensitivity = sensitivity;
        session.blinks = (blink != Blink::Off).then(Blinks::new);
        Ok(Watcher {
            show: false,
            cam,
            session,
            blink,
            start: Instant::now(),
            last: Instant::now(),
            due: 0.0,
        })
    }

    pub fn blinking(&self) -> bool {
        match self.blink {
            Blink::Off => false,
            Blink::On => true,
            Blink::Sample(on, every) => self.start.elapsed().as_secs_f32() % every < on,
        }
    }

    pub fn check(&mut self) -> Result<Option<Look>, String> {
        let on = self.blinking();
        if let Some(b) = &mut self.session.blinks {
            b.set(on);
            self.cam.set_continuous(on)?;
        }
        let Watcher {
            show,
            cam,
            session,
            start,
            last,
            due,
            ..
        } = self;
        cam.frame(|fr| {
            if on {
                let t = start.elapsed().as_secs_f32();
                if t < *due - 0.01 {
                    return None;
                }
                *due = (*due + 1.0 / blink::FPS).max(t);
            }
            let dt = last.elapsed().as_secs_f32();
            *last = Instant::now();
            Some(Look {
                f: session.step(fr, dt),
                size: (fr.w as f32, fr.h as f32),
                dt,
                picture: show.then(|| picture(fr)),
            })
        })
    }

    pub fn pause(&self, fps: Option<f32>) -> Duration {
        if self.blinking() {
            return Duration::ZERO;
        }
        Duration::from_secs_f32(fps.map_or_else(|| self.session.pause(), |f| 1.0 / f))
            .saturating_sub(self.last.elapsed())
    }
}

pub fn calibrate(
    path: &str,
    text: &Text,
    mut show: impl FnMut(f32, bool, bool, &Frame),
) -> Result<Baseline, String> {
    let (mut cam, mut det) = (Camera::open(path)?, crate::vision::face::Detector::new());
    let (start, mut samples) = (Instant::now(), Vec::new());
    loop {
        let t = start.elapsed().as_secs_f32();
        if t > 8.0 {
            break;
        }
        let f = cam.frame(|fr| {
            let f = det.detect(fr).and_then(|x| features(&x));
            show(
                if t < 3.0 { 3.0 - t } else { 8.0 - t },
                t >= 3.0,
                f.is_some(),
                fr,
            );
            f
        })?;
        if t > 3.0 {
            samples.extend(f);
        }
        sleep(Duration::from_millis(80));
    }
    Baseline::from(&samples).ok_or(text.face_unclear.into())
}
