use crate::face::{Detector, Face, Frame};

#[derive(Clone, Copy, Debug)]
pub struct Features { pub cx: f32, pub cy: f32, pub eyes: f32, pub nose_drop: f32, pub roll: f32, pub yaw: f32, pub bottom: f32 }

pub fn features(f: &Face) -> Option<Features> {
    let [a, b, nose, ..] = f.k;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let eyes = dx.hypot(dy);
    if eyes < 4.0 { return None; }
    let (ex, ey) = (dx / eyes, dy / eyes);
    let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let v = [nose[0] - c[0], nose[1] - c[1]];
    let yaw = ((v[0] * ex + v[1] * ey).abs() / eyes / 0.6).min(1.0).asin();
    Some(Features {
        cx: c[0],
        cy: c[1],
        eyes: eyes / yaw.cos().max(0.5),
        nose_drop: (v[1] * ex - v[0] * ey) / eyes,
        roll: ey.atan2(ex).to_degrees(),
        yaw: yaw.to_degrees(),
        bottom: f.y + f.h / 2.0,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Baseline { pub cy: f32, pub eyes: f32, pub nose_drop: f32, pub roll: f32 }

impl Baseline {
    pub fn from(samples: &[Features]) -> Option<Baseline> {
        if samples.len() < 10 { return None; }
        let mid = |k: fn(&Features) -> f32| { let mut v: Vec<f32> = samples.iter().map(k).collect(); v.sort_by(f32::total_cmp); v[v.len() / 2] };
        Some(Baseline { cy: mid(|f| f.cy), eyes: mid(|f| f.eyes), nose_drop: mid(|f| f.nose_drop), roll: mid(|f| f.roll) })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Deviation { pub slump: f32, pub lean: f32 }

pub fn deviation(f: &Features, b: &Baseline) -> Deviation {
    let lower = (f.cy - b.cy) / b.eyes;
    let closer = f.eyes / b.eyes - 1.0;
    let pitched = f.nose_drop - b.nose_drop;
    Deviation { slump: 0.6 * lower / 0.3 + 0.25 * closer / 0.1 + 0.25 * pitched / 0.1, lean: -(f.roll - b.roll) / 12.0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Upright, Slouch, Lean, Away }

impl State {
    pub fn label(self) -> (&'static str, u8) {
        match self { State::Upright => ("UPRIGHT", 32), State::Slouch => ("SLOUCH ", 31), State::Lean => ("TILTED ", 33), State::Away => ("AWAY   ", 90) }
    }
}

pub struct Tracker { pub state: State, pub smooth: Option<Deviation>, lost: f32 }

const LOST_DOWN_MAX: f32 = 120.0;

impl Tracker {
    pub fn new() -> Self { Tracker { state: State::Away, smooth: None, lost: 0.0 } }

    pub fn update(&mut self, dt: f32, dev: Option<Deviation>, lost_down: bool) -> State {
        let Some(d) = dev else {
            self.lost += dt;
            if lost_down && self.lost < LOST_DOWN_MAX { self.state = State::Slouch; } else { self.smooth = None; self.state = State::Away; }
            return self.state;
        };
        self.lost = 0.0;
        let a = 1.0 - (-dt.min(2.0) / 0.8).exp();
        let s = self.smooth.map_or(d, |s| Deviation { slump: s.slump + a * (d.slump - s.slump), lean: s.lean + a * (d.lean - s.lean) });
        self.smooth = Some(s);
        let limit = |st| if self.state == st { 0.75 } else { 1.0 };
        self.state = if s.slump > limit(State::Slouch) { State::Slouch } else if s.lean.abs() > limit(State::Lean) { State::Lean } else { State::Upright };
        self.state
    }
}

pub struct Session { pub det: Detector, pub base: Baseline, pub tracker: Tracker, last_seen: Option<(Features, f32)> }

impl Session {
    pub fn new(base: Baseline) -> Self { Session { det: Detector::new(), base, tracker: Tracker::new(), last_seen: None } }

    pub fn step(&mut self, frame: &Frame, dt: f32) -> Option<Features> {
        let f = self.det.detect(frame).and_then(|x| features(&x));
        let dev = f.map(|f| deviation(&f, &self.base));
        if let (Some(f), Some(d)) = (f, dev) { self.last_seen = Some((f, d.slump)); }
        let lost_down = self.last_seen.is_some_and(|(f, slump)| f.bottom > frame.h as f32 * 0.92 || slump > 0.8);
        self.tracker.update(dt, dev, lost_down);
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const B: Baseline = Baseline { cy: 200.0, eyes: 60.0, nose_drop: 0.5, roll: 0.0 };
    const F: Features = Features { cx: 320.0, cy: 200.0, eyes: 60.0, nose_drop: 0.5, roll: 0.0, yaw: 0.0, bottom: 300.0 };

    #[test]
    fn slouch_and_lean_with_hysteresis() {
        let mut t = Tracker::new();
        let mut go = |f: Features| t.update(5.0, Some(deviation(&f, &B)), false);
        assert_eq!(go(F), State::Upright);
        assert_eq!((0..5).map(|_| go(Features { cy: 235.0, ..F })).last(), Some(State::Slouch));
        assert_eq!((0..5).map(|_| go(Features { cy: 226.0, ..F })).last(), Some(State::Slouch));
        assert_eq!((0..5).map(|_| go(F)).last(), Some(State::Upright));
        assert_eq!((0..5).map(|_| go(Features { roll: 15.0, ..F })).last(), Some(State::Lean));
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
