use crate::vision::net::{Net, ANCHORS, SIZE};

pub struct Frame<'a> {
    pub w: usize,
    pub h: usize,
    pub stride: usize,
    pub d: &'a [u8],
}

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub score: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub k: [[f32; 2]; 6],
}

#[derive(Clone, Copy)]
struct Crop {
    x: f32,
    y: f32,
    side: f32,
}

pub struct Detector {
    net: Net,
    crop: Option<Crop>,
    input: Vec<f32>,
}

impl Detector {
    pub fn new() -> Self {
        Detector {
            net: Net::new(),
            crop: None,
            input: vec![0.0; SIZE * SIZE * 3],
        }
    }

    pub fn detect(&mut self, f: &Frame) -> Option<Face> {
        if let Some(c) = self.crop {
            if let Some(face) = self.look(f, c) {
                return Some(self.follow(f, c, face));
            }
            self.crop = None;
        }
        let side = f.w.max(f.h) as f32;
        let whole = Crop {
            x: (f.w as f32 - side) / 2.0,
            y: (f.h as f32 - side) / 2.0,
            side,
        };
        let found = self.look(f, whole)?;
        Some(self.follow(f, whole, found))
    }

    fn follow(&mut self, f: &Frame, c: Crop, face: Face) -> Face {
        let want = face.w.max(face.h) * 2.2;
        let off = (face.x - c.x - c.side / 2.0)
            .abs()
            .max((face.y - c.y - c.side / 2.0).abs());
        if self.crop.is_some() && off < c.side * 0.12 && (want / c.side - 1.0).abs() < 0.2 {
            return face;
        }
        let next = Crop {
            x: face.x - want / 2.0,
            y: face.y - want / 2.0,
            side: want,
        };
        match self.look(f, next) {
            Some(better) => {
                self.crop = Some(next);
                better
            }
            None => {
                self.crop = None;
                face
            }
        }
    }

    fn look(&mut self, f: &Frame, c: Crop) -> Option<Face> {
        sample(f, c, &mut self.input);
        let (scores, raw) = self.net.run(&self.input);
        decode(scores, raw).map(|mut g| {
            let s = c.side;
            g.x = c.x + g.x * s;
            g.y = c.y + g.y * s;
            g.w *= s;
            g.h *= s;
            for p in &mut g.k {
                *p = [c.x + p[0] * s, c.y + p[1] * s];
            }
            g
        })
    }
}

fn sample(f: &Frame, c: Crop, out: &mut [f32]) {
    let step = c.side / SIZE as f32;
    let n = (step.ceil() as usize).max(2);
    let sub = step / n as f32;
    let col: Vec<usize> = (0..SIZE * n)
        .map(|i| (c.x + (i as f32 + 0.5) * sub).floor())
        .map(|x| {
            if x >= 0.0 && x < f.w as f32 {
                x as usize
            } else {
                usize::MAX
            }
        })
        .collect();
    for (row, line) in out.chunks_exact_mut(SIZE * 3).enumerate() {
        let mut acc = [[0i32; 4]; SIZE];
        for k in 0..n {
            let y = (c.y + ((row * n + k) as f32 + 0.5) * sub).floor();
            if y < 0.0 || y >= f.h as f32 {
                continue;
            }
            let src = &f.d[y as usize * f.stride..][..f.w * 2];
            for (i, &x) in col.iter().enumerate() {
                if x == usize::MAX {
                    continue;
                }
                let (a, p) = (&mut acc[i / n], (x & !1) * 2);
                a[0] += src[x * 2] as i32;
                a[1] += src[p + 1] as i32;
                a[2] += src[p + 3] as i32;
                a[3] += 1;
            }
        }
        let inv = 1.0 / (n * n) as f32;
        for (px, a) in line.chunks_exact_mut(3).zip(&acc) {
            let m = a[3] as f32;
            for (o, v) in px.iter_mut().zip(rgb(
                a[0] as f32 - 16.0 * m,
                a[1] as f32 - 128.0 * m,
                a[2] as f32 - 128.0 * m,
            )) {
                *o = (v * inv).clamp(0.0, 255.0) / 127.5 - 1.0;
            }
        }
    }
}

#[inline(always)]
pub fn rgb(y: f32, u: f32, v: f32) -> [f32; 3] {
    let y = 1.164 * y;
    [y + 1.596 * v, y - 0.392 * u - 0.813 * v, y + 2.017 * u]
}

fn anchor(i: usize) -> [f32; 2] {
    let (cell, n) = if i < 512 {
        (i / 2, 16)
    } else {
        ((i - 512) / 6, 8)
    };
    [(cell % n) as f32 + 0.5, (cell / n) as f32 + 0.5].map(|v| v / n as f32)
}

fn decode(scores: &[f32], raw: &[f32]) -> Option<Face> {
    let faces: Vec<Face> = (0..ANCHORS)
        .filter(|&i| scores[i] > 0.0)
        .map(|i| {
            let (r, a, s) = (&raw[i * 16..][..16], anchor(i), SIZE as f32);
            let mut k = [[0.0; 2]; 6];
            for (j, p) in k.iter_mut().enumerate() {
                *p = [r[4 + j * 2] / s + a[0], r[5 + j * 2] / s + a[1]];
            }
            Face {
                score: 1.0 / (1.0 + (-scores[i]).exp()),
                x: r[0] / s + a[0],
                y: r[1] / s + a[1],
                w: r[2] / s,
                h: r[3] / s,
                k,
            }
        })
        .collect();
    let best = *faces
        .iter()
        .max_by(|a, b| (a.score * a.w).total_cmp(&(b.score * b.w)))?;
    let mut sum = Face {
        score: 0.0,
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        k: [[0.0; 2]; 6],
    };
    for f in faces.iter().filter(|f| overlap(f, &best) > 0.3) {
        let s = f.score;
        sum.score += s;
        sum.x += f.x * s;
        sum.y += f.y * s;
        sum.w += f.w * s;
        sum.h += f.h * s;
        for (a, b) in sum.k.iter_mut().zip(&f.k) {
            a[0] += b[0] * s;
            a[1] += b[1] * s;
        }
    }
    let t = sum.score;
    Some(Face {
        score: best.score,
        x: sum.x / t,
        y: sum.y / t,
        w: sum.w / t,
        h: sum.h / t,
        k: sum.k.map(|p| [p[0] / t, p[1] / t]),
    })
}

fn overlap(a: &Face, b: &Face) -> f32 {
    let side = |p: f32, pw: f32, q: f32, qw: f32| {
        ((p + pw / 2.0).min(q + qw / 2.0) - (p - pw / 2.0).max(q - qw / 2.0)).max(0.0)
    };
    let i = side(a.x, a.w, b.x, b.w) * side(a.y, a.h, b.y, b.h);
    i / (a.w * a.h + b.w * b.h - i)
}
