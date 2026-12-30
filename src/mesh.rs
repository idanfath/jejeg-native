use crate::{face::{rgb, Face, Frame}, net::{depthwise, Dense, Depthwise, Map, Reader}};

static WEIGHTS: &[u8] = include_bytes!("../model/facemesh.f16");
const SIZE: usize = 256;
const STAGES: [usize; 7] = [16, 32, 64, 128, 128, 128, 128];
const POINTS: usize = 20;

struct Block { down: bool, a: Dense, slope: Vec<f32>, dw: Depthwise, b: Dense, out_slope: Vec<f32> }
struct Net { stem: Dense, slope: Vec<f32>, blocks: Vec<Block>, points: Dense, presence: Dense, x: Map, y: Map, mid: Map, tmp: Map, patch: Vec<f32> }

fn prelu(d: &mut [f32], slope: &[f32]) {
    for px in d.chunks_exact_mut(slope.len()) { for (v, s) in px.iter_mut().zip(slope) { if *v < 0.0 { *v *= s; } } }
}

impl Net {
    fn new() -> Net {
        let mut r = Reader { src: WEIGHTS, at: 0 };
        let (stem, slope) = (r.dense(27, 16), r.take(16));
        let (mut blocks, mut ch) = (Vec::new(), 16);
        for (stage, &out) in STAGES.iter().enumerate() { for i in 0..if stage == 0 { 4 } else { 5 } {
            let down = stage > 0 && i == 0;
            let m = out / 2;
            let a = r.dense(if down { ch * 4 } else { ch }, m);
            blocks.push(Block { down, a, slope: r.take(m), dw: r.depthwise(m), b: r.dense(m, out), out_slope: r.take(out) });
            ch = out;
        } }
        let (presence, points) = (r.dense(512, 1), r.dense(512, POINTS * 2));
        assert_eq!(r.at * 2, WEIGHTS.len());
        Net { stem, slope, blocks, points, presence, x: Map::default(), y: Map::default(), mid: Map::default(), tmp: Map::default(), patch: Vec::new() }
    }

    fn run(&mut self, rgb: &[f32]) -> (f32, [[f32; 2]; POINTS]) {
        let Net { stem, slope, blocks, points, presence, x, y, mid, tmp, patch } = self;
        let n = SIZE / 2;
        (x.side, x.ch) = (n, 16);
        x.d.resize(n * n * 16, 0.0);
        patch.resize(n * 27, 0.0);
        for row in 0..n {
            for (i, v) in patch.chunks_exact_mut(9).enumerate() {
                let (sy, sx) = (row * 2 + i % 3, i / 3 * 2);
                v.fill(0.0);
                if sy < SIZE { let w = (SIZE - sx).min(3) * 3; v[..w].copy_from_slice(&rgb[(sy * SIZE + sx) * 3..][..w]); }
            }
            stem.run(&patch[..n * 27], &mut tmp.d);
            x.d[row * n * 16..][..n * 16].copy_from_slice(&tmp.d);
        }
        prelu(&mut x.d, slope);
        for b in blocks {
            if b.down { patches(x, patch); b.a.run(patch, &mut mid.d); } else { b.a.run(&x.d, &mut mid.d); }
            (mid.side, mid.ch) = (if b.down { x.side / 2 } else { x.side }, b.slope.len());
            prelu(&mut mid.d, &b.slope);
            depthwise(mid, &b.dw, 1, tmp);
            b.b.run(&tmp.d, &mut y.d);
            (y.side, y.ch) = (mid.side, b.out_slope.len());
            if b.down {
                for (j, out) in y.d.chunks_exact_mut(y.ch).enumerate() {
                    let at = |dy: usize, dx: usize| &x.d[((j / y.side * 2 + dy) * x.side + j % y.side * 2 + dx) * x.ch..][..x.ch];
                    let (p, q, r, s) = (at(0, 0), at(0, 1), at(1, 0), at(1, 1));
                    for c in 0..x.ch { out[c] += p[c].max(q[c]).max(r[c].max(s[c])); }
                }
            } else { for (o, v) in y.d.iter_mut().zip(&x.d) { *o += v; } }
            prelu(&mut y.d, &b.out_slope);
            std::mem::swap(x, y);
        }
        patch.clear();
        patch.extend_from_slice(&x.d);
        patch.resize(512 * 4, 0.0);
        presence.run(patch, &mut tmp.d);
        let sure = tmp.d[0];
        points.run(patch, &mut tmp.d);
        (sure, std::array::from_fn(|i| [tmp.d[i * 2], tmp.d[i * 2 + 1]]))
    }
}

fn patches(x: &Map, out: &mut Vec<f32>) {
    out.clear();
    for y in (0..x.side).step_by(2) { for c in (0..x.side).step_by(2) { for dy in 0..2 {
        out.extend_from_slice(&x.d[((y + dy) * x.side + c) * x.ch..][..x.ch * 2]);
    } } }
}

#[derive(Clone, Copy)]
struct Crop { x: f32, y: f32, side: f32, cos: f32, sin: f32 }

pub struct Eyelids { net: Net, input: Vec<f32>, crop: Option<Crop> }

impl Eyelids {
    pub fn new() -> Self { Eyelids { net: Net::new(), input: vec![0.0; SIZE * SIZE * 3], crop: None } }
    pub fn tracking(&self) -> bool { self.crop.is_some() }

    pub fn start(&mut self, f: &Face) {
        let (dx, dy) = (f.k[1][0] - f.k[0][0], f.k[1][1] - f.k[0][1]);
        let r = dx.hypot(dy).max(1.0);
        self.crop = Some(Crop { x: f.x, y: f.y, side: f.w.max(f.h) * 1.5, cos: dx / r, sin: dy / r });
    }

    pub fn look(&mut self, f: &Frame) -> Option<f32> {
        let c = self.crop.take()?;
        sample(f, c, &mut self.input);
        let (sure, p) = self.net.run(&self.input);
        if sure < 0.0 { return None; }
        let d = |a: usize, b: usize| (p[a][0] - p[b][0]).hypot(p[a][1] - p[b][1]);
        let eye = |i: usize| (d(i + 2, i + 3) + d(i + 4, i + 5) + d(i + 6, i + 7)) / 3.0 / d(i, i + 1).max(1.0);
        let (dx, dy) = (p[9][0] - p[0][0], p[9][1] - p[0][1]);
        let r = dx.hypot(dy).max(1.0);
        let (co, si) = (dx / r, dy / r);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in &p {
            let v = [q[0] * co + q[1] * si, q[1] * co - q[0] * si];
            for i in 0..2 { lo[i] = lo[i].min(v[i]); hi[i] = hi[i].max(v[i]); }
        }
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (k, half) = (c.side / SIZE as f32, SIZE as f32 / 2.0);
        let (u, v) = ((m[0] * co - m[1] * si - half) * k, (m[0] * si + m[1] * co - half) * k);
        let side = (hi[0] - lo[0]).max(hi[1] - lo[1]) * k * 1.5;
        if side > 20.0 { self.crop = Some(Crop { x: c.x + u * c.cos - v * c.sin, y: c.y + u * c.sin + v * c.cos, side, cos: c.cos * co - c.sin * si, sin: c.sin * co + c.cos * si }); }
        Some((eye(0) + eye(8)) / 2.0)
    }
}

fn sample(f: &Frame, c: Crop, out: &mut [f32]) {
    let k = c.side / SIZE as f32;
    let (ux, uy) = (c.cos * k, c.sin * k);
    for (row, line) in out.chunks_exact_mut(SIZE * 3).enumerate() {
        let (u, v) = ((0.5 - SIZE as f32 / 2.0) * k, (row as f32 + 0.5 - SIZE as f32 / 2.0) * k);
        let (x0, y0) = (c.x + u * c.cos - v * c.sin - 0.5, c.y + u * c.sin + v * c.cos - 0.5);
        for (i, px) in line.chunks_exact_mut(3).enumerate() {
            let (x, y) = (x0 + i as f32 * ux, y0 + i as f32 * uy);
            if x < 0.0 || y < 0.0 || x >= (f.w - 1) as f32 || y >= (f.h - 1) as f32 { px.fill(0.0); continue; }
            let (xi, yi) = (x as usize, y as usize);
            let (fx, fy) = (x - xi as f32, y - yi as f32);
            let r = &f.d[yi * f.stride..][..f.stride + f.w * 2];
            let l = |dx: usize, dy: usize| r[dy * f.stride + (xi + dx) * 2] as f32;
            let luma = (l(0, 0) * (1.0 - fx) + l(1, 0) * fx) * (1.0 - fy) + (l(0, 1) * (1.0 - fx) + l(1, 1) * fx) * fy;
            let p = (xi & !1) * 2;
            for (o, v) in px.iter_mut().zip(rgb(luma - 16.0, r[p + 1] as f32 - 128.0, r[p + 3] as f32 - 128.0)) { *o = v.clamp(0.0, 255.0) / 255.0; }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_reference_runtime() {
        let rgb: Vec<f32> = include_bytes!("../tests/data/face256.rgb").iter().map(|&v| v as f32 / 255.0).collect();
        let want: Vec<f32> = include_bytes!("../tests/data/face256.out").chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let mut net = super::Net::new();
        net.run(&vec![0.3; rgb.len()]);
        let (sure, p) = net.run(&rgb);
        assert!((sure - want[0]).abs() < 0.05, "presence {sure} vs {}", want[0]);
        let worst = p.iter().flatten().zip(&want[1..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 0.05, "worst error {worst} px");
        let t = std::time::Instant::now();
        for _ in 0..50 { std::hint::black_box(net.run(&rgb).0); }
        println!("{:.2} ms", t.elapsed().as_secs_f32() * 20.0);
    }
}
