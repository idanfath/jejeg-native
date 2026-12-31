static WEIGHTS: &[u8] = include_bytes!("../../model/blazeface.f16");
pub const SIZE: usize = 128;
pub const ANCHORS: usize = 896;
const BLOCKS: [(usize, usize); 16] = [
    (24, 1),
    (28, 1),
    (32, 2),
    (36, 1),
    (42, 1),
    (48, 2),
    (56, 1),
    (64, 1),
    (72, 1),
    (80, 1),
    (88, 1),
    (96, 2),
    (96, 1),
    (96, 1),
    (96, 1),
    (96, 1),
];
const SPLIT: usize = 11;

pub(crate) struct Dense {
    w: Vec<f32>,
    b: Vec<f32>,
    n: usize,
    out: usize,
    panel: usize,
}
pub const PIXELS: usize = 4;
pub(crate) struct Depthwise {
    w: Vec<f32>,
    b: Vec<f32>,
}
struct Block {
    dw: Depthwise,
    pw: Dense,
    stride: usize,
}
pub struct Net {
    stem: Dense,
    blocks: Vec<Block>,
    heads: [Dense; 4],
    x: Map,
    y: Map,
    tmp: Map,
    mid: Map,
    out: (Vec<f32>, Vec<f32>),
}

#[derive(Default)]
pub(crate) struct Map {
    pub side: usize,
    pub ch: usize,
    pub d: Vec<f32>,
}

fn f16(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as u32, (h & 1023) as u32);
    if e == 0 {
        return m as f32 / 16_777_216.0 * if s == 1 { -1.0 } else { 1.0 };
    }
    f32::from_bits(s << 31 | (e + 112) << 23 | m << 13)
}

pub(crate) struct Reader {
    pub src: &'static [u8],
    pub at: usize,
}
impl Reader {
    pub fn take(&mut self, n: usize) -> Vec<f32> {
        let v = self.src[self.at * 2..(self.at + n) * 2]
            .chunks_exact(2)
            .map(|c| f16(u16::from_le_bytes([c[0], c[1]])))
            .collect();
        self.at += n;
        v
    }
    pub fn depthwise(&mut self, ch: usize) -> Depthwise {
        Depthwise {
            w: self.take(9 * ch),
            b: self.take(ch),
        }
    }
    pub fn dense(&mut self, n: usize, out: usize) -> Dense {
        let (w, b) = (self.take(out * n), self.take(out));
        let p = if out <= 8 { 8 } else { 16 };
        let mut d = Dense {
            w: vec![0.0; out.div_ceil(p) * p * n],
            b: vec![0.0; out.next_multiple_of(p)],
            n,
            out,
            panel: p,
        };
        d.b[..out].copy_from_slice(&b);
        for o in 0..out {
            for i in 0..n {
                d.w[(o / p * n + i) * p + o % p] = w[o * n + i];
            }
        }
        d
    }
}

#[inline(always)]
fn kernel<const P: usize>(x: &[f32], n: usize, w: &[f32], b: &[f32]) -> [[f32; P]; PIXELS] {
    assert!(x.len() == n * PIXELS && w.len() == n * P && b.len() == P);
    #[cfg(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "fma"
    ))]
    // SAFETY: the lengths are checked above and P is 8 or 16.
    unsafe {
        use std::arch::x86_64::*;
        let mut a = [[
            _mm256_loadu_ps(b.as_ptr()),
            _mm256_loadu_ps(b.as_ptr().add(P - 8)),
        ]; PIXELS];
        for i in 0..n {
            let w = w.as_ptr().add(i * P);
            let (w0, w1) = (_mm256_loadu_ps(w), _mm256_loadu_ps(w.add(P - 8)));
            for (p, a) in a.iter_mut().enumerate() {
                let v = _mm256_broadcast_ss(&*x.as_ptr().add(p * n + i));
                a[0] = _mm256_fmadd_ps(v, w0, a[0]);
                if P > 8 {
                    a[1] = _mm256_fmadd_ps(v, w1, a[1]);
                }
            }
        }
        let mut out = [[0.0; P]; PIXELS];
        for (o, a) in out.iter_mut().zip(a) {
            _mm256_storeu_ps(o.as_mut_ptr(), a[0]);
            if P > 8 {
                _mm256_storeu_ps(o.as_mut_ptr().add(8), a[1]);
            }
        }
        out
    }
    #[cfg(not(all(
        target_arch = "x86_64",
        target_feature = "avx2",
        target_feature = "fma"
    )))]
    kernel_portable(x, n, w, b)
}

#[allow(dead_code)]
fn kernel_portable<const P: usize>(
    x: &[f32],
    n: usize,
    w: &[f32],
    b: &[f32],
) -> [[f32; P]; PIXELS] {
    let mut a = [[0.0; P]; PIXELS];
    for (a, x) in a.iter_mut().zip(x.chunks_exact(n)) {
        a.copy_from_slice(b);
        for (x, w) in x.iter().zip(w.chunks_exact(P)) {
            for i in 0..P {
                a[i] = x.mul_add(w[i], a[i]);
            }
        }
    }
    a
}

impl Dense {
    pub fn run(&self, x: &[f32], d: &mut Vec<f32>) {
        d.resize(x.len() / self.n * self.out, 0.0);
        self.each(x, d, |d, a| d.copy_from_slice(a));
    }

    pub fn run_prelu(&self, x: &[f32], d: &mut [f32], slope: &[f32], add: bool) {
        if self.panel == 8 {
            self.prelu::<8>(x, d, slope, add)
        } else {
            self.prelu::<16>(x, d, slope, add)
        }
    }

    fn prelu<const P: usize>(&self, x: &[f32], d: &mut [f32], slope: &[f32], add: bool) {
        let (n, out) = (self.n, self.out);
        assert!(out % P == 0 && slope.len() == out);
        for (x, d) in x
            .chunks_exact(n * PIXELS)
            .zip(d.chunks_exact_mut(out * PIXELS))
        {
            for (p, ((w, b), s)) in self
                .w
                .chunks_exact(n * P)
                .zip(self.b.chunks_exact(P))
                .zip(slope.chunks_exact(P))
                .enumerate()
            {
                let a = kernel::<P>(x, n, w, b);
                for (a, d) in a.iter().zip(d.chunks_exact_mut(out)) {
                    let d = &mut d[p * P..][..P];
                    for i in 0..P {
                        let v = if add { d[i] + a[i] } else { a[i] };
                        d[i] = v.max(0.0) + v.min(0.0) * s[i];
                    }
                }
            }
        }
    }

    fn each(&self, x: &[f32], d: &mut [f32], put: impl Fn(&mut [f32], &[f32])) {
        if self.panel == 8 {
            self.panels::<8>(x, d, put)
        } else {
            self.panels::<16>(x, d, put)
        }
    }

    fn panels<const P: usize>(&self, x: &[f32], d: &mut [f32], put: impl Fn(&mut [f32], &[f32])) {
        let (n, out) = (self.n, self.out);
        for (x, d) in x
            .chunks_exact(n * PIXELS)
            .zip(d.chunks_exact_mut(out * PIXELS))
        {
            for (p, (w, b)) in self
                .w
                .chunks_exact(n * P)
                .zip(self.b.chunks_exact(P))
                .enumerate()
            {
                let (at, len) = (p * P, P.min(out - p * P));
                let a = kernel::<P>(x, n, w, b);
                for (a, d) in a.iter().zip(d.chunks_exact_mut(out)) {
                    put(&mut d[at..at + len], &a[..len]);
                }
            }
        }
    }
}

pub(crate) fn depthwise_row(rows: [&[f32]; 3], l: &Depthwise, out: &mut [f32]) {
    let ch = l.b.len();
    let side = out.len() / ch;
    assert!(ch % 8 == 0 && rows.iter().all(|r| r.len() == (side + 2) * ch));
    let w: [&[f32]; 9] = std::array::from_fn(|k| &l.w[k * ch..][..ch]);
    for (x, out) in out.chunks_exact_mut(ch).enumerate() {
        let v: [&[f32]; 9] = std::array::from_fn(|k| &rows[k / 3][(x + k % 3) * ch..][..ch]);
        for c in (0..ch).step_by(8) {
            let mut a: [f32; 8] = l.b[c..c + 8].try_into().unwrap();
            for k in 0..9 {
                let (v, w): (&[f32; 8], &[f32; 8]) = (
                    v[k][c..c + 8].try_into().unwrap(),
                    w[k][c..c + 8].try_into().unwrap(),
                );
                for i in 0..8 {
                    a[i] = v[i].mul_add(w[i], a[i]);
                }
            }
            out[c..c + 8].copy_from_slice(&a);
        }
    }
}

fn pad(side: usize, k: usize, s: usize) -> usize {
    ((side.div_ceil(s) - 1) * s + k).saturating_sub(side) / 2
}

pub(crate) fn depthwise(x: &Map, l: &Depthwise, s: usize, out: &mut Map) {
    let (n, ch, p) = (x.side.div_ceil(s), x.ch, pad(x.side, 3, s));
    let zero = [0.0; 128];
    (out.side, out.ch) = (n, ch);
    out.d.resize(n * n * ch, 0.0);
    let w: [&[f32]; 9] = std::array::from_fn(|k| &l.w[k * ch..][..ch]);
    let b = &l.b[..ch];
    for (j, out) in out.d.chunks_exact_mut(ch).enumerate() {
        let v: [&[f32]; 9] = std::array::from_fn(|k| {
            let (sy, sx) = (
                (j / n * s + k / 3).wrapping_sub(p),
                (j % n * s + k % 3).wrapping_sub(p),
            );
            if sy < x.side && sx < x.side {
                &x.d[(sy * x.side + sx) * ch..][..ch]
            } else {
                &zero[..ch]
            }
        });
        for i in 0..ch {
            let mut a = b[i];
            for k in 0..9 {
                a = v[k][i].mul_add(w[k][i], a);
            }
            out[i] = a;
        }
    }
}

impl Net {
    pub fn new() -> Net {
        let mut r = Reader {
            src: WEIGHTS,
            at: 0,
        };
        let stem = r.dense(75, 24);
        let mut ch = 24;
        let blocks = BLOCKS
            .iter()
            .map(|&(out, stride)| {
                let dw = r.depthwise(ch);
                let pw = r.dense(ch, out);
                ch = out;
                Block { dw, pw, stride }
            })
            .collect();
        let heads = [
            r.dense(88, 2),
            r.dense(96, 6),
            r.dense(88, 32),
            r.dense(96, 96),
        ];
        assert_eq!(r.at * 2, WEIGHTS.len());
        Net {
            stem,
            blocks,
            heads,
            x: Map::default(),
            y: Map::default(),
            tmp: Map::default(),
            mid: Map::default(),
            out: Default::default(),
        }
    }

    pub fn run(&mut self, rgb: &[f32]) -> (&[f32], &[f32]) {
        assert_eq!(rgb.len(), SIZE * SIZE * 3);
        let Net {
            stem,
            blocks,
            heads,
            x,
            y,
            tmp,
            mid,
            out,
        } = self;
        let (n, p) = (SIZE / 2, pad(SIZE, 5, 2));
        (x.side, x.ch) = (n, 24);
        x.d.resize(n * n * 24, 0.0);
        let mut patch = vec![0.0; n * 75];
        for row in 0..n {
            for (i, v) in patch.chunks_exact_mut(15).enumerate() {
                let (sy, sx) = (
                    (row * 2 + i % 5).wrapping_sub(p),
                    (i / 5 * 2) as isize - p as isize,
                );
                for (kx, v) in v.chunks_exact_mut(3).enumerate() {
                    let sx = sx + kx as isize;
                    if sy < SIZE && (0..SIZE as isize).contains(&sx) {
                        v.copy_from_slice(&rgb[(sy * SIZE + sx as usize) * 3..][..3]);
                    } else {
                        v.fill(0.0);
                    }
                }
            }
            stem.run(&patch, &mut tmp.d);
            for (o, v) in x.d[row * n * 24..].iter_mut().zip(&tmp.d) {
                *o = v.max(0.0);
            }
        }
        for (i, b) in blocks.iter().enumerate() {
            depthwise(x, &b.dw, b.stride, tmp);
            b.pw.run(&tmp.d, &mut y.d);
            (y.side, y.ch) = (tmp.side, b.pw.out);
            for (j, out) in y.d.chunks_exact_mut(y.ch).enumerate() {
                let (oy, ox) = (j / y.side * b.stride, j % y.side * b.stride);
                let at =
                    |dy: usize, dx: usize| &x.d[((oy + dy) * x.side + ox + dx) * x.ch..][..x.ch];
                if b.stride == 1 {
                    for (o, v) in out.iter_mut().zip(at(0, 0)) {
                        *o += v;
                    }
                } else {
                    let (p, q, r, s) = (at(0, 0), at(0, 1), at(1, 0), at(1, 1));
                    for c in 0..x.ch {
                        out[c] += p[c].max(q[c]).max(r[c].max(s[c]));
                    }
                }
                for o in out {
                    *o = o.max(0.0);
                }
            }
            std::mem::swap(x, y);
            if i == SPLIT {
                std::mem::swap(y, mid);
            }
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
    fn portable_kernel_agrees() {
        let v = |n: usize, k: u32| {
            (0..n as u32)
                .map(|i| ((i * 37 + k) % 101) as f32 / 50.0 - 1.0)
                .collect::<Vec<f32>>()
        };
        let (x, w, b) = (v(4 * 20, 1), v(20 * 16, 2), v(16, 3));
        assert_eq!(
            super::kernel::<16>(&x, 20, &w, &b),
            super::kernel_portable::<16>(&x, 20, &w, &b)
        );
        assert_eq!(
            super::kernel::<8>(&x, 20, &w[..160], &b[..8]),
            super::kernel_portable::<8>(&x, 20, &w[..160], &b[..8])
        );
    }

    #[test]
    fn matches_reference_runtime() {
        let rgb: Vec<f32> = include_bytes!("../../tests/data/face128.rgb")
            .iter()
            .map(|&v| v as f32 / 127.5 - 1.0)
            .collect();
        let want: Vec<f32> = include_bytes!("../../tests/data/face128.out")
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let mut net = super::Net::new();
        net.run(&vec![0.3; rgb.len()]);
        let (scores, boxes) = net.run(&rgb);
        let got = [scores, boxes].concat();
        assert_eq!(got.len(), want.len());
        let worst = got
            .iter()
            .zip(&want)
            .map(|(a, b)| (a - b).abs() / b.abs().max(1.0))
            .fold(0.0, f32::max);
        assert!(worst < 1e-3, "worst relative error {worst}");
    }
}
