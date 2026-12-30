static WEIGHTS: &[u8] = include_bytes!("../model/blazeface.f16");
pub const SIZE: usize = 128;
pub const ANCHORS: usize = 896;
const BLOCKS: [(usize, usize); 16] = [
    (24, 1), (28, 1), (32, 2), (36, 1), (42, 1), (48, 2), (56, 1), (64, 1), (72, 1), (80, 1), (88, 1),
    (96, 2), (96, 1), (96, 1), (96, 1), (96, 1),
];
const SPLIT: usize = 11;

const PANEL: usize = 16;
const PIXELS: usize = 4;

pub(crate) struct Dense { w: Vec<[f32; PANEL]>, b: Vec<[f32; PANEL]>, n: usize, out: usize }
pub(crate) struct Depthwise { w: Vec<f32>, b: Vec<f32> }
struct Block { dw: Depthwise, pw: Dense, stride: usize }
pub struct Net { stem: Dense, blocks: Vec<Block>, heads: [Dense; 4], x: Map, y: Map, tmp: Map, mid: Map, out: (Vec<f32>, Vec<f32>) }

#[derive(Default)]
pub(crate) struct Map { pub side: usize, pub ch: usize, pub d: Vec<f32> }

fn f16(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as u32, (h & 1023) as u32);
    if e == 0 { return m as f32 / 16_777_216.0 * if s == 1 { -1.0 } else { 1.0 }; }
    f32::from_bits(s << 31 | (e + 112) << 23 | m << 13)
}

pub(crate) struct Reader { pub src: &'static [u8], pub at: usize }
impl Reader {
    pub fn take(&mut self, n: usize) -> Vec<f32> {
        let v = self.src[self.at * 2..(self.at + n) * 2].chunks_exact(2).map(|c| f16(u16::from_le_bytes([c[0], c[1]]))).collect();
        self.at += n;
        v
    }
    pub fn depthwise(&mut self, ch: usize) -> Depthwise { Depthwise { w: self.take(9 * ch), b: self.take(ch) } }
    pub fn dense(&mut self, n: usize, out: usize) -> Dense {
        let (w, b) = (self.take(out * n), self.take(out));
        let panels = out.div_ceil(PANEL);
        let mut d = Dense { w: vec![[0.0; PANEL]; panels * n], b: vec![[0.0; PANEL]; panels], n, out };
        for o in 0..out {
            d.b[o / PANEL][o % PANEL] = b[o];
            for i in 0..n { d.w[o / PANEL * n + i][o % PANEL] = w[o * n + i]; }
        }
        d
    }
}

impl Dense {
    pub fn run(&self, x: &[f32], d: &mut Vec<f32>) {
        let (n, out) = (self.n, self.out);
        d.resize(x.len() / n * out, 0.0);
        for (x, d) in x.chunks_exact(n * PIXELS).zip(d.chunks_exact_mut(out * PIXELS)) {
            let (x0, r) = x.split_at(n);
            let (x1, r) = r.split_at(n);
            let (x2, x3) = r.split_at(n);
            for (p, (w, b)) in self.w.chunks_exact(n).zip(&self.b).enumerate() {
                let mut a = [*b; PIXELS];
                for ((((w, x0), x1), x2), x3) in w.iter().zip(x0).zip(x1).zip(x2).zip(x3) {
                    for (a, x) in a.iter_mut().zip([x0, x1, x2, x3]) {
                        for i in 0..PANEL { a[i] = x.mul_add(w[i], a[i]); }
                    }
                }
                let (at, len) = (p * PANEL, PANEL.min(out - p * PANEL));
                for (a, d) in a.iter().zip(d.chunks_exact_mut(out)) { d[at..at + len].copy_from_slice(&a[..len]); }
            }
        }
    }
}

fn pad(side: usize, k: usize, s: usize) -> usize { ((side.div_ceil(s) - 1) * s + k).saturating_sub(side) / 2 }

pub(crate) fn depthwise(x: &Map, l: &Depthwise, s: usize, out: &mut Map) {
    let (n, ch, p) = (x.side.div_ceil(s), x.ch, pad(x.side, 3, s));
    let zero = [0.0; 128];
    (out.side, out.ch) = (n, ch);
    out.d.resize(n * n * ch, 0.0);
    let w: [&[f32]; 9] = std::array::from_fn(|k| &l.w[k * ch..][..ch]);
    let b = &l.b[..ch];
    for (j, out) in out.d.chunks_exact_mut(ch).enumerate() {
        let v: [&[f32]; 9] = std::array::from_fn(|k| {
            let (sy, sx) = ((j / n * s + k / 3).wrapping_sub(p), (j % n * s + k % 3).wrapping_sub(p));
            if sy < x.side && sx < x.side { &x.d[(sy * x.side + sx) * ch..][..ch] } else { &zero[..ch] }
        });
        for i in 0..ch {
            let mut a = b[i];
            for k in 0..9 { a = v[k][i].mul_add(w[k][i], a); }
            out[i] = a;
        }
    }
}

impl Net {
    pub fn new() -> Net {
        let mut r = Reader { src: WEIGHTS, at: 0 };
        let stem = r.dense(75, 24);
        let mut ch = 24;
        let blocks = BLOCKS.iter().map(|&(out, stride)| {
            let dw = r.depthwise(ch);
            let pw = r.dense(ch, out);
            ch = out;
            Block { dw, pw, stride }
        }).collect();
        let heads = [r.dense(88, 2), r.dense(96, 6), r.dense(88, 32), r.dense(96, 96)];
        assert_eq!(r.at * 2, WEIGHTS.len());
        Net { stem, blocks, heads, x: Map::default(), y: Map::default(), tmp: Map::default(), mid: Map::default(), out: Default::default() }
    }

    pub fn run(&mut self, rgb: &[f32]) -> (&[f32], &[f32]) {
        assert_eq!(rgb.len(), SIZE * SIZE * 3);
        let Net { stem, blocks, heads, x, y, tmp, mid, out } = self;
        let (n, p) = (SIZE / 2, pad(SIZE, 5, 2));
        (x.side, x.ch) = (n, 24);
        x.d.resize(n * n * 24, 0.0);
        let mut patch = vec![0.0; n * 75];
        for row in 0..n {
            for (i, v) in patch.chunks_exact_mut(15).enumerate() {
                let (sy, sx) = ((row * 2 + i % 5).wrapping_sub(p), (i / 5 * 2) as isize - p as isize);
                for (kx, v) in v.chunks_exact_mut(3).enumerate() {
                    let sx = sx + kx as isize;
                    if sy < SIZE && (0..SIZE as isize).contains(&sx) { v.copy_from_slice(&rgb[(sy * SIZE + sx as usize) * 3..][..3]); } else { v.fill(0.0); }
                }
            }
            stem.run(&patch, &mut tmp.d);
            for (o, v) in x.d[row * n * 24..].iter_mut().zip(&tmp.d) { *o = v.max(0.0); }
        }
        for (i, b) in blocks.iter().enumerate() {
            depthwise(x, &b.dw, b.stride, tmp);
            b.pw.run(&tmp.d, &mut y.d);
            (y.side, y.ch) = (tmp.side, b.pw.out);
            for (j, out) in y.d.chunks_exact_mut(y.ch).enumerate() {
                let (oy, ox) = (j / y.side * b.stride, j % y.side * b.stride);
                let at = |dy: usize, dx: usize| &x.d[((oy + dy) * x.side + ox + dx) * x.ch..][..x.ch];
                if b.stride == 1 { for (o, v) in out.iter_mut().zip(at(0, 0)) { *o += v; } }
                else {
                    let (p, q, r, s) = (at(0, 0), at(0, 1), at(1, 0), at(1, 1));
                    for c in 0..x.ch { out[c] += p[c].max(q[c]).max(r[c].max(s[c])); }
                }
                for o in out { *o = o.max(0.0); }
            }
            std::mem::swap(x, y);
            if i == SPLIT { std::mem::swap(y, mid); }
        }
        let mut cat = |a: usize, b: usize, out: &mut Vec<f32>| {
            heads[a].run(&mid.d, out);
            heads[b].run(&x.d, &mut tmp.d);
            out.extend_from_slice(&tmp.d);
        };
        cat(0, 1, &mut out.0);
        cat(2, 3, &mut out.1);
        (&out.0, &out.1)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_reference_runtime() {
        let rgb: Vec<f32> = include_bytes!("../tests/data/face128.rgb").iter().map(|&v| v as f32 / 127.5 - 1.0).collect();
        let want: Vec<f32> = include_bytes!("../tests/data/face128.out").chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let mut net = super::Net::new();
        net.run(&vec![0.3; rgb.len()]);
        let (scores, boxes) = net.run(&rgb);
        let got = [scores, boxes].concat();
        assert_eq!(got.len(), want.len());
        let worst = got.iter().zip(&want).map(|(a, b)| (a - b).abs() / b.abs().max(1.0)).fold(0.0, f32::max);
        assert!(worst < 1e-3, "worst relative error {worst}");
    }
}
