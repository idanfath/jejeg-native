pub mod blink;

use crate::{
    posture::blink::Blinks,
    text::Text,
    vision::face::{Detector, Face, Frame},
};

#[derive(Clone, Copy, Debug)]
pub struct Features {
    pub cx: f32,
    pub cy: f32,
    pub size: f32,
    pub nose_drop: f32,
    pub roll: f32,
    pub facing: f32,
    pub bottom: f32,
}

const EYES_PER_HEIGHT: f32 = 0.455;

pub fn features(f: &Face) -> Option<Features> {
    let [a, b, nose, ..] = f.k;
    let (dx, dy, size) = (b[0] - a[0], b[1] - a[1], f.h * EYES_PER_HEIGHT);
    if size < 4.0 {
        return None;
    }
    let cy = (a[1] + b[1]) / 2.0;
    Some(Features {
        cx: (a[0] + b[0]) / 2.0,
        cy,
        size,
        nose_drop: (nose[1] - cy) / size,
        roll: dy.atan2(dx).to_degrees(),
        facing: ((dx.hypot(dy) / size - 0.55) / 0.25).clamp(0.0, 1.0),
        bottom: f.y + f.h / 2.0,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Baseline {
    pub cy: f32,
    pub size: f32,
    pub nose_drop: f32,
    pub roll: f32,
}

impl Baseline {
    pub fn from(samples: &[Features]) -> Option<Baseline> {
        if samples.len() < 10 {
            return None;
        }
        let mid = |k: fn(&Features) -> f32| {
            let mut v: Vec<f32> = samples.iter().map(k).collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        };
        Some(Baseline {
            cy: mid(|f| f.cy),
            size: mid(|f| f.size),
            nose_drop: mid(|f| f.nose_drop),
            roll: mid(|f| f.roll),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Deviation {
    pub slump: f32,
    pub lean: f32,
}

pub fn deviation(f: &Features, b: &Baseline) -> Deviation {
    let lower = (f.cy - b.cy) / b.size;
    let closer = f.size / b.size - 1.0;
    let pitched = f.nose_drop - b.nose_drop;
    Deviation {
        slump: 0.6 * lower / 0.3 + 0.25 * closer / 0.1 + 0.25 * pitched / 0.1,
        lean: -(f.roll - b.roll) / 12.0 * f.facing,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Upright,
    Slouch,
    Lean,
    Away,
}

impl State {
    pub fn label(self) -> (&'static str, u8) {
        match self {
            State::Upright => ("UPRIGHT", 32),
            State::Slouch => ("SLOUCH ", 31),
            State::Lean => ("TILTED ", 33),
            State::Away => ("AWAY   ", 90),
        }
    }
}

pub fn slouch_reason(f: Option<&Features>, b: &Baseline, t: &Text) -> &'static str {
    let Some(f) = f else { return t.out_of_view };
    let (lower, closer, down) = (
        0.6 * (f.cy - b.cy) / b.size / 0.3,
        0.25 * (f.size / b.size - 1.0) / 0.1,
        0.25 * (f.nose_drop - b.nose_drop) / 0.1,
    );
    if lower >= closer && lower >= down {
        t.lower
    } else if closer >= down {
        t.closer
    } else {
        t.looking_down
    }
}

pub struct Tracker {
    pub state: State,
    pub smooth: Option<Deviation>,
    lost: f32,
}

const LOST_DOWN_MAX: f32 = 120.0;

impl Tracker {
    pub fn new() -> Self {
        Tracker {
            state: State::Away,
            smooth: None,
            lost: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32, dev: Option<Deviation>, lost_down: bool) -> State {
        let Some(d) = dev else {
            self.lost += dt;
            if lost_down && self.lost < LOST_DOWN_MAX {
                self.state = State::Slouch;
            } else {
                self.smooth = None;
                self.state = State::Away;
            }
            return self.state;
        };
        self.lost = 0.0;
        let a = 1.0 - (-dt.min(2.0) / 0.8).exp();
        let s = self.smooth.map_or(d, |s| Deviation {
            slump: s.slump + a * (d.slump - s.slump),
            lean: s.lean + a * (d.lean - s.lean),
        });
        self.smooth = Some(s);
        let limit = |st| if self.state == st { 0.75 } else { 1.0 };
        self.state = if s.slump > limit(State::Slouch) {
            State::Slouch
        } else if s.lean.abs() > limit(State::Lean) {
            State::Lean
        } else {
            State::Upright
        };
        self.state
    }
}

pub struct Session {
    pub det: Detector,
    pub base: Baseline,
    pub tracker: Tracker,
    last_seen: Option<(Features, f32)>,
    busy: f32,
    pub blinks: Option<Blinks>,
    pub sensitivity: f32,
    since: f32,
    last: Option<Features>,
}

const BUSY_STEP: f32 = 0.5;
const CALM_STEP: f32 = 2.0;

impl Session {
    pub fn new(base: Baseline) -> Self {
        Session {
            det: Detector::new(),
            base,
            tracker: Tracker::new(),
            last_seen: None,
            busy: 3.0,
            blinks: None,
            sensitivity: 1.0,
            since: 0.0,
            last: None,
        }
    }

    pub fn step(&mut self, frame: &Frame, dt: f32) -> Option<Features> {
        self.since += dt;
        if let (Some(b), Some(last)) = (self.blinks.as_mut().filter(|b| b.on), self.last) {
            if self.since < 0.19 && b.lids.tracking() {
                let v = b.lids.look(frame);
                b.update(dt, v.filter(|_| last.facing > 0.5));
                return self.last;
            }
        }
        let gap = std::mem::take(&mut self.since);
        let face = self.det.detect(frame);
        let f = face.as_ref().and_then(features);
        self.last = f;
        if let Some(b) = self.blinks.as_mut().filter(|b| b.on) {
            let v = face.as_ref().and_then(|g| {
                if !b.lids.tracking() {
                    b.lids.start(g);
                }
                b.lids.look(frame)
            });
            b.update(dt, v.filter(|_| f.is_some_and(|f| f.facing > 0.5)));
        }
        let dt = gap;
        let k = self.sensitivity;
        let dev = f.map(|f| {
            let d = deviation(&f, &self.base);
            Deviation {
                slump: d.slump * k,
                lean: d.lean * k,
            }
        });
        if let (Some(f), Some(d)) = (f, dev) {
            self.last_seen = Some((f, d.slump));
        }
        let lost_down = self
            .last_seen
            .is_some_and(|(f, slump)| f.bottom > frame.h as f32 * 0.92 || slump > 0.8);
        let (was, before) = (self.tracker.state, self.tracker.smooth);
        let state = self.tracker.update(dt, dev, lost_down);
        let near = |v: f32| (0.7..1.3).contains(&v);
        let moved = match (before, dev) {
            (Some(s), Some(d)) => {
                (d.slump - s.slump).abs() > 0.2
                    || (d.lean - s.lean).abs() > 0.25
                    || near(d.slump)
                    || near(d.lean.abs())
            }
            (None, None) => false,
            _ => true,
        };
        self.busy = if moved || state != was {
            2.0
        } else {
            self.busy - dt
        };
        f
    }

    pub fn pause(&self) -> f32 {
        if self.busy > 0.0 {
            BUSY_STEP
        } else {
            CALM_STEP
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const B: Baseline = Baseline {
        cy: 200.0,
        size: 60.0,
        nose_drop: 0.5,
        roll: 0.0,
    };
    const F: Features = Features {
        cx: 320.0,
        cy: 200.0,
        size: 60.0,
        nose_drop: 0.5,
        roll: 0.0,
        facing: 1.0,
        bottom: 300.0,
    };

    #[test]
    fn slouch_and_lean_with_hysteresis() {
        let mut t = Tracker::new();
        let mut go = |f: Features| t.update(5.0, Some(deviation(&f, &B)), false);
        assert_eq!(go(F), State::Upright);
        assert_eq!(
            (0..5).map(|_| go(Features { cy: 235.0, ..F })).last(),
            Some(State::Slouch)
        );
        assert_eq!(
            (0..5).map(|_| go(Features { cy: 226.0, ..F })).last(),
            Some(State::Slouch)
        );
        assert_eq!((0..5).map(|_| go(F)).last(), Some(State::Upright));
        assert_eq!(
            (0..5).map(|_| go(Features { roll: 15.0, ..F })).last(),
            Some(State::Lean)
        );
    }

    #[test]
    fn eye_line_noise_from_the_side_is_not_a_tilt() {
        let d = deviation(
            &Features {
                roll: 40.0,
                facing: 0.0,
                ..F
            },
            &B,
        );
        assert_eq!((d.slump, d.lean.abs()), (0.0, 0.0));
    }

    #[test]
    fn dropping_out_of_frame_is_a_slouch_for_two_minutes() {
        let mut t = Tracker::new();
        t.update(0.5, Some(deviation(&F, &B)), false);
        assert_eq!(t.update(60.0, None, true), State::Slouch);
        assert_eq!(t.update(61.0, None, true), State::Away);
        assert_eq!(Tracker::new().update(0.5, None, false), State::Away);
    }
}
