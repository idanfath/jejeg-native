static WEIGHTS: &[u8] = include_bytes!("../model/blazeface.f16");
pub const SIZE: usize = 128;
pub const ANCHORS: usize = 896;
const BLOCKS: [(usize, usize); 16] = [
    (24, 1), (28, 1), (32, 2), (36, 1), (42, 1), (48, 2), (56, 1), (64, 1), (72, 1), (80, 1), (88, 1),
    (96, 2), (96, 1), (96, 1), (96, 1), (96, 1),
];
const SPLIT: usize = 11;

struct Layer { w: Vec<f32>, b: Vec<f32> }
struct Block { dw: Layer, pw: Layer, out: usize, stride: usize }
pub struct Net { stem: Layer, blocks: Vec<Block>, heads: [Layer; 4] }

struct Map { side: usize, ch: usize, d: Vec<f32> }

fn f16(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as u32, (h & 1023) as u32);
    if e == 0 { return m as f32 / 16_777_216.0 * if s == 1 { -1.0 } else { 1.0 }; }
    f32::from_bits(s << 31 | (e + 112) << 23 | m << 13)
}

struct Reader { at: usize }
impl Reader {
    fn take(&mut self, n: usize) -> Vec<f32> {
        let v = WEIGHTS[self.at * 2..(self.at + n) * 2].chunks_exact(2).map(|c| f16(u16::from_le_bytes([c[0], c[1]]))).collect();
        self.at += n;
        v
    }
    fn conv(&mut self, k: usize, i: usize, o: usize) -> Layer {
        let (src, n) = (self.take(o * k * k * i), k * k * i);
        let mut w = vec![0.0; src.len()];
        for a in 0..o { for c in 0..n { w[c * o + a] = src[a * n + c]; } }
        Layer { w, b: self.take(o) }
    }
}

#[inline(always)]
fn axpy(out: &mut [f32], x: f32, w: &[f32]) {
    for (o, w) in out.iter_mut().zip(w) { *o = x.mul_add(*w, *o); }
}

fn pointwise(x: &Map, l: &Layer) -> Map {
    let o = l.b.len();
    let mut d = Vec::with_capacity(x.side * x.side * o);
    for px in x.d.chunks_exact(x.ch) {
        let at = d.len();
        d.extend_from_slice(&l.b);
        for (v, w) in px.iter().zip(l.w.chunks_exact(o)) { axpy(&mut d[at..], *v, w); }
    }
    Map { side: x.side, ch: o, d }
}

fn pad(side: usize, k: usize, s: usize) -> usize { ((side.div_ceil(s) - 1) * s + k).saturating_sub(side) / 2 }

fn depthwise(x: &Map, l: &Layer, s: usize) -> Map {
    let (n, ch, p) = (x.side.div_ceil(s), x.ch, pad(x.side, 3, s));
    let mut d = Vec::with_capacity(n * n * ch);
    for y in 0..n { for xx in 0..n {
        let at = d.len();
        d.extend_from_slice(&l.b);
        let out = &mut d[at..];
        for ky in 0..3 { for kx in 0..3 {
            let (sy, sx) = ((y * s + ky).wrapping_sub(p), (xx * s + kx).wrapping_sub(p));
            if sy >= x.side || sx >= x.side { continue; }
            let src = &x.d[(sy * x.side + sx) * ch..][..ch];
            let w = &l.w[(ky * 3 + kx) * ch..][..ch];
            for i in 0..ch { out[i] = src[i].mul_add(w[i], out[i]); }
        } }
    } }
    Map { side: n, ch, d }
}

impl Net {
    pub fn new() -> Net {
        let mut r = Reader { at: 0 };
        let stem = r.conv(5, 3, 24);
        let mut ch = 24;
        let blocks = BLOCKS.iter().map(|&(out, stride)| {
            let dw = Layer { w: r.take(9 * ch), b: r.take(ch) };
            let pw = r.conv(1, ch, out);
            ch = out;
            Block { dw, pw, out, stride }
        }).collect();
        let heads = [r.conv(1, 88, 2), r.conv(1, 96, 6), r.conv(1, 88, 32), r.conv(1, 96, 96)];
        assert_eq!(r.at * 2, WEIGHTS.len());
        Net { stem, blocks, heads }
    }

    pub fn run(&self, rgb: &[f32]) -> (Vec<f32>, Vec<f32>) {
        assert_eq!(rgb.len(), SIZE * SIZE * 3);
        let (n, p) = (SIZE / 2, pad(SIZE, 5, 2));
        let mut d = Vec::with_capacity(n * n * 24);
        for y in 0..n { for x in 0..n {
            let at = d.len();
            d.extend_from_slice(&self.stem.b);
            for ky in 0..5 { for kx in 0..5 {
                let (sy, sx) = ((y * 2 + ky).wrapping_sub(p), (x * 2 + kx).wrapping_sub(p));
                if sy >= SIZE || sx >= SIZE { continue; }
                for c in 0..3 { axpy(&mut d[at..], rgb[(sy * SIZE + sx) * 3 + c], &self.stem.w[((ky * 5 + kx) * 3 + c) * 24..][..24]); }
            } }
        } }
        for v in &mut d { *v = v.max(0.0); }
        let mut x = Map { side: n, ch: 24, d };
        let mut mid = None;
        for (i, b) in self.blocks.iter().enumerate() {
            let mut y = pointwise(&depthwise(&x, &b.dw, b.stride), &b.pw);
            for (j, out) in y.d.chunks_exact_mut(b.out).enumerate() {
                let (oy, ox) = (j / y.side * b.stride, j % y.side * b.stride);
                let at = |dy: usize, dx: usize| &x.d[((oy + dy) * x.side + ox + dx) * x.ch..][..x.ch];
                if b.stride == 1 { for (o, v) in out.iter_mut().zip(at(0, 0)) { *o += v; } }
                else {
                    let (p, q, r, s) = (at(0, 0), at(0, 1), at(1, 0), at(1, 1));
                    for c in 0..x.ch { out[c] += p[c].max(q[c]).max(r[c].max(s[c])); }
                }
                for o in out { *o = o.max(0.0); }
            }
            let prev = std::mem::replace(&mut x, y);
            if i == SPLIT { mid = Some(prev); }
        }
        let mid = mid.unwrap();
        let cat = |a: usize, b: usize| { let mut v = pointwise(&mid, &self.heads[a]).d; v.extend(pointwise(&x, &self.heads[b]).d); v };
        (cat(0, 1), cat(2, 3))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_reference_runtime() {
        let rgb: Vec<f32> = include_bytes!("../tests/data/face128.rgb").iter().map(|&v| v as f32 / 127.5 - 1.0).collect();
        let want: Vec<f32> = include_bytes!("../tests/data/face128.out").chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let (mut got, boxes) = super::Net::new().run(&rgb);
        got.extend(boxes);
        assert_eq!(got.len(), want.len());
        let worst = got.iter().zip(&want).map(|(a, b)| (a - b).abs() / b.abs().max(1.0)).fold(0.0, f32::max);
        assert!(worst < 1e-3, "worst relative error {worst}");
    }
}
