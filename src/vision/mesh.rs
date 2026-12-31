use crate::{
    vision::face::{rgb, Face, Frame},
    vision::net::{depthwise_row, Dense, Depthwise, Reader, PIXELS},
};

static WEIGHTS: &[u8] = include_bytes!("../../model/facemesh.f16");
const SIZE: usize = 256;
const STAGES: [usize; 7] = [16, 32, 64, 128, 128, 128, 128];
const POINTS: usize = 20;

struct Block {
    down: bool,
    a: Dense,
    slope: Vec<f32>,
    dw: Depthwise,
    b: Dense,
    out_slope: Vec<f32>,
}
struct Net {
    stem: Dense,
    slope: Vec<f32>,
    blocks: Vec<Block>,
    points: Dense,
    presence: Dense,
    x: Vec<f32>,
    rows: [Vec<f32>; 3],
    row: Vec<f32>,
    patch: Vec<f32>,
    out: Vec<f32>,
}

impl Net {
    fn new() -> Net {
        let mut r = Reader {
            src: WEIGHTS,
            at: 0,
        };
        let (stem, slope) = (r.dense(27, 16), r.take(16));
        let (mut blocks, mut ch) = (Vec::new(), 16);
        for (stage, &out) in STAGES.iter().enumerate() {
            for i in 0..if stage == 0 { 4 } else { 5 } {
                let down = stage > 0 && i == 0;
                let m = out / 2;
                let a = r.dense(if down { ch * 4 } else { ch }, m);
                blocks.push(Block {
                    down,
                    a,
                    slope: r.take(m),
                    dw: r.depthwise(m),
                    b: r.dense(m, out),
                    out_slope: r.take(out),
                });
                ch = out;
            }
        }
        let (presence, points) = (r.dense(512, 1), r.dense(512, POINTS * 2));
        assert_eq!(r.at * 2, WEIGHTS.len());
        Net {
            stem,
            slope,
            blocks,
            points,
            presence,
            x: Vec::new(),
            rows: Default::default(),
            row: Vec::new(),
            patch: Vec::new(),
            out: Vec::new(),
        }
    }

    fn run(&mut self, mut line: impl FnMut(usize, &mut [f32])) -> (f32, [[f32; 2]; POINTS]) {
        let Net {
            stem,
            slope,
            blocks,
            points,
            presence,
            x,
            rows,
            row,
            patch,
            out,
        } = self;
        let mut side = SIZE / 2;
        x.resize(side * side * 16, 0.0);
        for r in rows.iter_mut() {
            r.clear();
            r.resize((SIZE + 1) * 3, 0.0);
        }
        line(0, &mut rows[2][..SIZE * 3]);
        patch.resize(side * 27, 0.0);
        for (y, d) in x.chunks_exact_mut(side * 16).enumerate() {
            let [top, mid, low] = rows;
            std::mem::swap(top, low);
            line(y * 2 + 1, &mut mid[..SIZE * 3]);
            if y * 2 + 2 < SIZE {
                line(y * 2 + 2, &mut low[..SIZE * 3]);
            } else {
                low.fill(0.0);
            }
            for (i, v) in patch.chunks_exact_mut(27).enumerate() {
                for (v, r) in v.chunks_exact_mut(9).zip([&*top, &*mid, &*low]) {
                    v.copy_from_slice(&r[i * 6..][..9]);
                }
            }
            stem.run_prelu(&patch[..side * 27], d, slope, false);
        }

        let mut ch = 16;
        for b in blocks {
            let (m, o) = (b.slope.len(), b.out_slope.len());
            let from = side;
            if b.down {
                side /= 2;
            }
            let wide = side.max(PIXELS);
            for r in rows.iter_mut() {
                r.clear();
                r.resize((wide + 2) * m, 0.0);
            }
            row.clear();
            row.resize(wide * m, 0.0);
            let mut middle = |x: &[f32], y: usize, r: &mut [f32]| {
                if b.down {
                    patch.clear();
                    for c in 0..side {
                        for dy in 0..2 {
                            patch.extend_from_slice(
                                &x[((y * 2 + dy) * from + c * 2) * ch..][..ch * 2],
                            );
                        }
                    }
                } else if side < PIXELS {
                    patch.clear();
                    patch.extend_from_slice(&x[y * side * ch..][..side * ch]);
                }
                if side < PIXELS {
                    patch.resize(PIXELS * if b.down { ch * 4 } else { ch }, 0.0);
                }
                let input = if b.down || side < PIXELS {
                    &patch[..]
                } else {
                    &x[y * side * ch..][..side * ch]
                };
                b.a.run_prelu(input, &mut r[m..(wide + 1) * m], &b.slope, false);
                r[(side + 1) * m..].fill(0.0);
            };
            middle(x, 0, &mut rows[2]);
            for y in 0..side {
                rows.rotate_left(1);
                if y + 1 < side {
                    middle(x, y + 1, &mut rows[2]);
                } else {
                    rows[2].fill(0.0);
                }
                depthwise_row(
                    [
                        &rows[0][..(side + 2) * m],
                        &rows[1][..(side + 2) * m],
                        &rows[2][..(side + 2) * m],
                    ],
                    &b.dw,
                    &mut row[..side * m],
                );
                out.clear();
                if b.down {
                    for c in 0..side {
                        let at = |dy: usize, dx: usize| {
                            &x[((y * 2 + dy) * from + c * 2 + dx) * ch..][..ch]
                        };
                        let (p, q, r, s) = (at(0, 0), at(0, 1), at(1, 0), at(1, 1));
                        out.extend((0..ch).map(|i| p[i].max(q[i]).max(r[i].max(s[i]))));
                        out.resize((c + 1) * o, 0.0);
                    }
                }
                let d = &mut x[y * side * o..];
                if b.down {
                    d[..side * o].copy_from_slice(out);
                }
                if side < PIXELS {
                    out.clear();
                    out.extend_from_slice(&d[..side * o]);
                    out.resize(wide * o, 0.0);
                    b.b.run_prelu(row, out, &b.out_slope, true);
                    d[..side * o].copy_from_slice(&out[..side * o]);
                } else {
                    b.b.run_prelu(row, &mut d[..side * o], &b.out_slope, true);
                }
            }
            ch = o;
        }
        patch.clear();
        patch.extend_from_slice(&x[..512]);
        patch.resize(512 * PIXELS, 0.0);
        presence.run(patch, out);
        let sure = out[0];
        points.run(patch, out);
        (sure, std::array::from_fn(|i| [out[i * 2], out[i * 2 + 1]]))
    }
}

#[derive(Clone, Copy)]
struct Crop {
    x: f32,
    y: f32,
    side: f32,
    cos: f32,
    sin: f32,
}

pub struct Eyelids {
    net: Net,
    crop: Option<Crop>,
}

impl Eyelids {
    pub fn new() -> Self {
        Eyelids {
            net: Net::new(),
            crop: None,
        }
    }
    pub fn tracking(&self) -> bool {
        self.crop.is_some()
    }

    pub fn lose(&mut self) {
        self.crop = None;
    }

    pub fn start(&mut self, f: &Face) {
        let (dx, dy) = (f.k[1][0] - f.k[0][0], f.k[1][1] - f.k[0][1]);
        let r = dx.hypot(dy).max(1.0);
        self.crop = Some(Crop {
            x: f.x,
            y: f.y,
            side: f.w.max(f.h) * 1.5,
            cos: dx / r,
            sin: dy / r,
        });
    }

    pub fn look(&mut self, f: &Frame) -> Option<f32> {
        let c = self.crop.take()?;
        let (sure, p) = self.net.run(|y, out| sample(f, c, y, out));
        if sure < 0.0 {
            return None;
        }
        let d = |a: usize, b: usize| (p[a][0] - p[b][0]).hypot(p[a][1] - p[b][1]);
        let eye = |i: usize| {
            (d(i + 2, i + 3) + d(i + 4, i + 5) + d(i + 6, i + 7)) / 3.0 / d(i, i + 1).max(1.0)
        };
        let (dx, dy) = (p[9][0] - p[0][0], p[9][1] - p[0][1]);
        let r = dx.hypot(dy).max(1.0);
        let (co, si) = (dx / r, dy / r);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in &p {
            let v = [q[0] * co + q[1] * si, q[1] * co - q[0] * si];
            for i in 0..2 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (k, half) = (c.side / SIZE as f32, SIZE as f32 / 2.0);
        let (u, v) = (
            (m[0] * co - m[1] * si - half) * k,
            (m[0] * si + m[1] * co - half) * k,
        );
        let side = (hi[0] - lo[0]).max(hi[1] - lo[1]) * k * 1.5;
        if side > 20.0 {
            self.crop = Some(Crop {
                x: c.x + u * c.cos - v * c.sin,
                y: c.y + u * c.sin + v * c.cos,
                side,
                cos: c.cos * co - c.sin * si,
                sin: c.sin * co + c.cos * si,
            });
        }
        Some((eye(0) + eye(8)) / 2.0)
    }
}

fn sample(f: &Frame, c: Crop, row: usize, out: &mut [f32]) {
    let k = c.side / SIZE as f32;
    let (ux, uy) = (c.cos * k, c.sin * k);
    let (u, v) = (
        (0.5 - SIZE as f32 / 2.0) * k,
        (row as f32 + 0.5 - SIZE as f32 / 2.0) * k,
    );
    let (x0, y0) = (
        c.x + u * c.cos - v * c.sin - 0.5,
        c.y + u * c.sin + v * c.cos - 0.5,
    );
    for (i, px) in out.chunks_exact_mut(3).enumerate() {
        let (x, y) = (x0 + i as f32 * ux, y0 + i as f32 * uy);
        if x < 0.0 || y < 0.0 || x >= (f.w - 1) as f32 || y >= (f.h - 1) as f32 {
            px.fill(0.0);
            continue;
        }
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let r = &f.d[yi * f.stride..][..f.stride + f.w * 2];
        let l = |dx: usize, dy: usize| r[dy * f.stride + (xi + dx) * 2] as f32;
        let luma = (l(0, 0) * (1.0 - fx) + l(1, 0) * fx) * (1.0 - fy)
            + (l(0, 1) * (1.0 - fx) + l(1, 1) * fx) * fy;
        let p = (xi & !1) * 2;
        for (o, v) in px.iter_mut().zip(rgb(
            luma - 16.0,
            r[p + 1] as f32 - 128.0,
            r[p + 3] as f32 - 128.0,
        )) {
            *o = v.clamp(0.0, 255.0) / 255.0;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_reference_runtime() {
        let rgb: Vec<f32> = include_bytes!("../../tests/data/face256.rgb")
            .iter()
            .map(|&v| v as f32 / 255.0)
            .collect();
        let want: Vec<f32> = include_bytes!("../../tests/data/face256.out")
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let mut net = super::Net::new();
        net.run(|_, out| out.fill(0.3));
        let (sure, p) = net.run(|y, out| out.copy_from_slice(&rgb[y * 768..][..768]));
        assert!(
            (sure - want[0]).abs() < 0.05,
            "presence {sure} vs {}",
            want[0]
        );
        let worst = p
            .iter()
            .flatten()
            .zip(&want[1..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.05, "worst error {worst} px");
        let t = std::time::Instant::now();
        for _ in 0..50 {
            std::hint::black_box(
                net.run(|y, out| out.copy_from_slice(&rgb[y * 768..][..768]))
                    .0,
            );
        }
        println!("{:.2} ms", t.elapsed().as_secs_f32() * 20.0);
    }
}
