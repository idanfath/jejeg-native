use crate::vision::mesh::Eyelids;

pub const FPS: f32 = 15.0;

pub struct Blinks {
    pub on: bool,
    pub lids: Eyelids,
    level: Option<f32>,
    closed_at: Option<f32>,
    clock: f32,
    pub watched: f32,
    pub times: Vec<f32>,
    pub open: Option<f32>,
}

impl Blinks {
    pub fn new() -> Self {
        Blinks {
            on: true,
            lids: Eyelids::new(),
            level: None,
            closed_at: None,
            clock: 0.0,
            watched: 0.0,
            times: Vec::new(),
            open: None,
        }
    }

    pub fn set(&mut self, on: bool) {
        if on != self.on {
            self.on = on;
            self.lids.lose();
            self.closed_at = None;
            self.open = None;
        }
    }

    pub fn closed(&self) -> bool {
        self.closed_at.is_some()
    }

    pub fn rate(&self) -> Option<f32> {
        let n = self
            .times
            .iter()
            .rev()
            .take_while(|t| **t > self.clock - 60.0)
            .count();
        (self.watched > 20.0).then(|| n as f32 * 60.0 / self.watched.min(60.0))
    }

    pub fn update(&mut self, dt: f32, raw: Option<f32>) {
        self.clock += dt;
        let Some(v) = raw else {
            self.closed_at = None;
            self.open = None;
            return;
        };
        self.watched += dt;
        let (shut, reopened) = (0.6, 0.75);
        let level = self.level.get_or_insert(v);
        let open = v / level.max(1e-6);
        *level += (v - *level) * if v > *level { 0.2 } else { 0.02 };
        self.open = Some(open);
        match self.closed_at {
            None if open < shut => self.closed_at = Some(self.clock),
            Some(at) if open > reopened => {
                self.closed_at = None;
                if self.clock - at < 0.8 {
                    self.times.push(at);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_blinks_but_not_long_closures() {
        let mut b = Blinks::new();
        let mut run = |v: f32, n: usize| {
            for _ in 0..n {
                b.update(1.0 / FPS, Some(v));
            }
        };
        run(1.0, 30);
        run(0.4, 1);
        run(1.0, 30);
        run(0.4, 4);
        run(1.0, 30);
        run(0.4, 30);
        run(1.0, 300);
        b.update(0.1, None);
        assert_eq!((b.times.len(), b.closed()), (2, false));
        assert!(b.rate().is_some_and(|r| (3.0..6.0).contains(&r)));
    }
}
