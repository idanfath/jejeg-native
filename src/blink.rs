use crate::{face::{Face, Frame}, mesh::Eyelids};

pub const FPS: f32 = 15.0;

pub enum Eyes { Edges, Lids(Box<Eyelids>) }

pub struct Blinks { pub eyes: Eyes, level: Option<f32>, closed_at: Option<f32>, clock: f32, watched: f32, pub times: Vec<f32>, pub open: Option<f32> }

impl Blinks {
    pub fn new(eyes: Eyes) -> Self { Blinks { eyes, level: None, closed_at: None, clock: 0.0, watched: 0.0, times: Vec::new(), open: None } }

    pub fn closed(&self) -> bool { self.closed_at.is_some() }

    pub fn rate(&self) -> Option<f32> {
        let n = self.times.iter().rev().take_while(|t| **t > self.clock - 60.0).count();
        (self.watched > 20.0).then(|| n as f32 * 60.0 / self.watched.min(60.0))
    }

    pub fn update(&mut self, dt: f32, raw: Option<f32>) {
        self.clock += dt;
        let Some(v) = raw else { self.closed_at = None; self.open = None; return };
        self.watched += dt;
        let (shut, reopened, up) = match self.eyes { Eyes::Edges => (0.76, 0.83, 0.1), Eyes::Lids(_) => (0.6, 0.75, 0.2) };
        let level = self.level.get_or_insert(v);
        let open = v / level.max(1e-6);
        *level += (v - *level) * if v > *level { up } else { 0.02 };
        self.open = Some(open);
        match self.closed_at {
            None if open < shut => self.closed_at = Some(self.clock),
            Some(at) if open > reopened => {
                self.closed_at = None;
                if self.clock - at < 0.8 { self.times.push(at); }
            }
            _ => {}
        }
    }
}

pub fn edges(f: &Frame, face: &Face, size: f32) -> Option<f32> {
    const W: usize = 19;
    const H: usize = 8;
    let k = size * 0.62 / 24.0;
    let (a, b) = (face.k[0], face.k[1]);
    let r = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0);
    let (c, s) = ((b[0] - a[0]) / r, (b[1] - a[1]) / r);
    let mut sum = 0.0;
    for e in [a, b] {
        let (mut change, mut light) = (0.0, 0.0);
        for y in 0..H {
            let mut last = 0.0;
            for x in 0..W {
                let (u, v) = ((x as f32 - (W - 1) as f32 / 2.0) * k, (y as f32 - (H - 1) as f32 / 2.0) * k);
                let (px, py) = (e[0] + u * c - v * s, e[1] + u * s + v * c);
                if px < 0.0 || py < 0.0 || px >= (f.w - 1) as f32 || py >= (f.h - 1) as f32 { return None; }
                let (xi, yi) = (px as usize, py as usize);
                let (fx, fy) = (px - xi as f32, py - yi as f32);
                let l = |dx: usize, dy: usize| f.d[(yi + dy) * f.stride + (xi + dx) * 2] as f32;
                let p = (l(0, 0) * (1.0 - fx) + l(1, 0) * fx) * (1.0 - fy) + (l(0, 1) * (1.0 - fx) + l(1, 1) * fx) * fy;
                light += p;
                if x > 0 { change += (p - last).abs(); }
                last = p;
            }
        }
        sum += change / (light + 5.0);
    }
    Some(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_blinks_but_not_long_closures() {
        let mut b = Blinks::new(Eyes::Edges);
        let mut run = |v: f32, n: usize| for _ in 0..n { b.update(1.0 / FPS, Some(v)); };
        run(1.0, 30); run(0.4, 1); run(1.0, 30); run(0.4, 4); run(1.0, 30);
        run(0.4, 30); run(1.0, 300);
        b.update(0.1, None);
        assert_eq!((b.times.len(), b.closed()), (2, false));
        assert!(b.rate().is_some_and(|r| (3.0..6.0).contains(&r)));
    }
}
