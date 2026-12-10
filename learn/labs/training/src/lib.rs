//! What the lab's programs share: the help desk's tickets, made from a
//! seed; the course's toy model (64 hashed word counts, 128 hidden units,
//! 8 classes) with its forward and backward pass written out; ranks that
//! are threads of one process joined by TCP on 127.0.0.1, with counters;
//! the ring and the tree all-reduce; and half precision emulated with
//! integer operations on the bits.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

pub const FEATURES: usize = 64;
pub const HIDDEN: usize = 128;
pub const CLASSES: usize = 8;
/// Words in a ticket, and the size of the vocabulary they come from.
pub const WORDS: usize = 24;
pub const VOCAB: u64 = 5_000;
/// The parameters: w1 (64 × 128), b1, w2 (128 × 8), b2.
pub const PARAMS: usize = FEATURES * HIDDEN + HIDDEN + HIDDEN * CLASSES + CLASSES;
const B1: usize = FEATURES * HIDDEN;
const W2: usize = B1 + HIDDEN;
const B2: usize = W2 + HIDDEN * CLASSES;

/// `--name value` options, `--name` alone for a switch, and the rest in order.
pub struct Args {
    pub words: Vec<String>,
    flags: HashMap<String, String>,
}

impl Args {
    pub fn read() -> Args {
        let mut words = Vec::new();
        let mut flags = HashMap::new();
        let mut it = std::env::args().skip(1).peekable();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                let value = match it.peek() {
                    Some(v) if !v.starts_with("--") => it.next().unwrap(),
                    _ => "true".to_owned(),
                };
                flags.insert(name.to_owned(), value);
            } else {
                words.push(a);
            }
        }
        Args { words, flags }
    }

    /// The value of `--name`, or `default`.
    pub fn get<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        match self.flags.get(name) {
            Some(v) => v
                .parse()
                .unwrap_or_else(|_| panic!("--{name} {v}: not a valid value")),
            None => default,
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }
}

/// SplitMix64: a small generator whose whole state is one `u64`.
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A float in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A permutation of 0..n (Fisher and Yates).
    pub fn shuffle(&mut self, n: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            v.swap(i, (self.next_u64() % (i as u64 + 1)) as usize);
        }
        v
    }
}

/// The fixed random "teacher" that labels tickets: a 64 × 8 matrix.
pub fn teacher() -> Vec<f32> {
    let mut r = Rng(2024);
    (0..FEATURES * CLASSES)
        .map(|_| r.unit() * 2.0 - 1.0)
        .collect()
}

/// Ticket `id`: 24 words drawn from its own seed, counted into 64 buckets
/// by a hash of the word, and the teacher's class for those counts.
pub fn ticket(id: u64, teacher: &[f32], x: &mut [f32]) -> usize {
    let mut r = Rng(id.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 7);
    x.fill(0.0);
    for _ in 0..WORDS {
        let word = r.next_u64() % VOCAB;
        x[(word.wrapping_mul(0x9e37_79b9) >> 7) as usize % FEATURES] += 1.0;
    }
    let mut best = (f32::MIN, 0);
    for c in 0..CLASSES {
        let s: f32 = (0..FEATURES).map(|f| x[f] * teacher[f * CLASSES + c]).sum();
        if s > best.0 {
            best = (s, c);
        }
    }
    best.1
}

/// A batch: `x` holds `y.len()` rows of 64 features.
pub struct Batch {
    pub x: Vec<f32>,
    pub y: Vec<usize>,
}

/// The tickets `ids`, made and labelled.
pub fn batch(ids: &[u64], teacher: &[f32]) -> Batch {
    let mut x = vec![0.0; ids.len() * FEATURES];
    let y = ids
        .iter()
        .zip(x.chunks_mut(FEATURES))
        .map(|(&id, row)| ticket(id, teacher, row))
        .collect();
    Batch { x, y }
}

/// Initial weights from `seed`: uniform within ±1/√(inputs), biases 0.
pub fn init(seed: u64) -> Vec<f32> {
    let mut r = Rng(seed);
    let mut p = vec![0.0; PARAMS];
    let a1 = 1.0 / (FEATURES as f32).sqrt();
    let a2 = 1.0 / (HIDDEN as f32).sqrt();
    for v in &mut p[..B1] {
        *v = (r.unit() * 2.0 - 1.0) * a1;
    }
    for v in &mut p[W2..B2] {
        *v = (r.unit() * 2.0 - 1.0) * a2;
    }
    p
}

/// Forward: `h` = ReLU(x·w1 + b1), `z` = h·w2 + b2, for every row.
pub fn forward(p: &[f32], b: &Batch, h: &mut Vec<f32>, z: &mut Vec<f32>) {
    let n = b.y.len();
    h.clear();
    h.resize(n * HIDDEN, 0.0);
    z.clear();
    z.resize(n * CLASSES, 0.0);
    for i in 0..n {
        let x = &b.x[i * FEATURES..(i + 1) * FEATURES];
        let hi = &mut h[i * HIDDEN..(i + 1) * HIDDEN];
        hi.copy_from_slice(&p[B1..W2]);
        for (f, &xf) in x.iter().enumerate() {
            for (u, hu) in hi.iter_mut().enumerate() {
                *hu += xf * p[f * HIDDEN + u];
            }
        }
        for hu in hi.iter_mut() {
            *hu = hu.max(0.0);
        }
        let zi = &mut z[i * CLASSES..(i + 1) * CLASSES];
        zi.copy_from_slice(&p[B2..]);
        for (u, &hu) in hi.iter().enumerate() {
            for (c, zc) in zi.iter_mut().enumerate() {
                *zc += hu * p[W2 + u * CLASSES + c];
            }
        }
    }
}

/// The mean cross-entropy of softmax(z), and in `dz` its gradient
/// for each row's outputs, divided by `divide` (the batch, or another count).
pub fn loss(z: &[f32], y: &[usize], divide: f32, dz: &mut Vec<f32>) -> f32 {
    dz.clear();
    dz.resize(z.len(), 0.0);
    let mut total = 0.0;
    for (i, &label) in y.iter().enumerate() {
        let zi = &z[i * CLASSES..(i + 1) * CLASSES];
        let top = zi.iter().fold(f32::MIN, |a, &b| a.max(b));
        let sum: f32 = zi.iter().map(|v| (v - top).exp()).sum();
        total += sum.ln() + top - zi[label];
        for c in 0..CLASSES {
            let s = (zi[c] - top).exp() / sum;
            dz[i * CLASSES + c] = (s - if c == label { 1.0 } else { 0.0 }) / divide;
        }
    }
    total / y.len() as f32
}

/// Backward: the gradient of every parameter into `g`. Hidden units the
/// ReLU set to zero pass nothing back, so they are skipped. Returns the
/// multiply-adds done.
pub fn backward(p: &[f32], b: &Batch, h: &[f32], dz: &[f32], g: &mut [f32]) -> u64 {
    g.fill(0.0);
    let mut work = 0;
    for i in 0..b.y.len() {
        let x = &b.x[i * FEATURES..(i + 1) * FEATURES];
        let dzi = &dz[i * CLASSES..(i + 1) * CLASSES];
        for c in 0..CLASSES {
            g[B2 + c] += dzi[c];
        }
        for u in 0..HIDDEN {
            let hu = h[i * HIDDEN + u];
            if hu <= 0.0 {
                continue;
            }
            let mut dh = 0.0;
            for c in 0..CLASSES {
                g[W2 + u * CLASSES + c] += hu * dzi[c];
                dh += dzi[c] * p[W2 + u * CLASSES + c];
            }
            g[B1 + u] += dh;
            for f in 0..FEATURES {
                g[f * HIDDEN + u] += x[f] * dh;
            }
            work += (2 * CLASSES + FEATURES) as u64;
        }
    }
    work
}

/// The forward pass's multiply-adds for one ticket.
pub const FORWARD_WORK: u64 = (FEATURES * HIDDEN + HIDDEN * CLASSES) as u64;

/// The mean gradient of the batch, and its loss.
pub fn gradient(p: &[f32], b: &Batch, g: &mut [f32]) -> f32 {
    let (mut h, mut z, mut dz) = (Vec::new(), Vec::new(), Vec::new());
    forward(p, b, &mut h, &mut z);
    let l = loss(&z, &b.y, b.y.len() as f32, &mut dz);
    backward(p, b, &h, &dz, g);
    l
}

/// Plain SGD: p ← p − lr·g.
pub fn sgd(p: &mut [f32], g: &[f32], lr: f32) {
    for (w, d) in p.iter_mut().zip(g) {
        *w -= lr * d;
    }
}

/// The largest difference between two vectors of weights.
pub fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

/// FNV-1a over the bits of the floats: equal fingerprints, equal bits.
pub fn fingerprint(v: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in v {
        for byte in x.to_bits().to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// How long a rank waits on a link before it gives up.
pub const LINK_LIMIT: Duration = Duration::from_secs(10);

/// One rank's ends of TCP connections to every other rank, on 127.0.0.1,
/// with what it has sent, and an optional delay that stands for a slow
/// link: `delay_per_mb` ms of sleep before every million bytes sent, and
/// the time those sleeps really took (a sleep can last longer than asked).
pub struct Mesh {
    pub rank: usize,
    pub size: usize,
    links: Vec<Option<TcpStream>>,
    pub messages: u64,
    pub bytes: u64,
    pub delay_per_mb: f64,
    pub slept: Duration,
}

/// `size` ranks joined two by two: each listens on a port the system
/// chooses, and every pair gets one connection.
#[allow(clippy::needless_range_loop)] // i and j both index `links`
pub fn meshes(size: usize) -> Vec<Mesh> {
    let listeners: Vec<TcpListener> = (0..size)
        .map(|_| TcpListener::bind("127.0.0.1:0").expect("listen on 127.0.0.1"))
        .collect();
    let mut links: Vec<Vec<Option<TcpStream>>> = (0..size)
        .map(|_| (0..size).map(|_| None).collect())
        .collect();
    for i in 0..size {
        for j in i + 1..size {
            let a = TcpStream::connect(listeners[j].local_addr().unwrap()).unwrap();
            let (b, _) = listeners[j].accept().unwrap();
            for s in [&a, &b] {
                s.set_nodelay(true).unwrap();
                s.set_read_timeout(Some(LINK_LIMIT)).unwrap();
                s.set_write_timeout(Some(LINK_LIMIT)).unwrap();
            }
            links[i][j] = Some(a);
            links[j][i] = Some(b);
        }
    }
    links
        .into_iter()
        .enumerate()
        .map(|(rank, links)| Mesh {
            rank,
            size,
            links,
            messages: 0,
            bytes: 0,
            delay_per_mb: 0.0,
            slept: Duration::ZERO,
        })
        .collect()
}

/// Send one message, after the delay; returns the time really slept.
fn write_to(mut s: &TcpStream, data: &[f32], delay_per_mb: f64) -> Duration {
    let payload = data.len() * 4;
    let start = Instant::now();
    if delay_per_mb > 0.0 {
        thread::sleep(Duration::from_secs_f64(
            delay_per_mb * payload as f64 / 1e6 / 1e3,
        ));
    }
    let slept = start.elapsed();
    let mut buf = Vec::with_capacity(4 + payload);
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    for v in data {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    s.write_all(&buf)
        .expect("send: the other rank did not read for 10 s");
    slept
}

fn read_from(mut s: &TcpStream) -> Vec<f32> {
    let mut head = [0; 4];
    s.read_exact(&mut head)
        .expect("receive: nothing came for 10 s");
    let mut buf = vec![0; u32::from_le_bytes(head) as usize * 4];
    s.read_exact(&mut buf).expect("receive: cut short");
    buf.chunks(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

impl Mesh {
    fn link(&self, other: usize) -> &TcpStream {
        self.links[other].as_ref().expect("no link to itself")
    }

    /// Send `data` to rank `to`. Counted: one message, 4 bytes a float (the
    /// 4-byte length in front of each message is not counted).
    pub fn send(&mut self, to: usize, data: &[f32]) {
        self.messages += 1;
        self.bytes += data.len() as u64 * 4;
        self.slept += write_to(self.link(to), data, self.delay_per_mb);
    }

    pub fn recv(&self, from: usize) -> Vec<f32> {
        read_from(self.link(from))
    }

    /// Send to `to` and receive from `from` at the same time, so that a
    /// ring of ranks that all send first cannot wait on each other.
    pub fn exchange(&mut self, to: usize, data: &[f32], from: usize) -> Vec<f32> {
        self.messages += 1;
        self.bytes += data.len() as u64 * 4;
        let (out, inn, delay) = (self.link(to), self.link(from), self.delay_per_mb);
        let (slept, came) = thread::scope(|s| {
            let sending = s.spawn(move || write_to(out, data, delay));
            let came = read_from(inn);
            (sending.join().expect("the sending thread"), came)
        });
        self.slept += slept;
        came
    }
}

/// Where chunk `c` of `p` starts in a vector of `n`.
pub fn lo(c: usize, p: usize, n: usize) -> usize {
    c * n / p
}

/// Ring all-reduce (a sum) in place: P − 1 steps of reduce-scatter, then
/// P − 1 of all-gather, one chunk of about n/P a step.
pub fn ring(m: &mut Mesh, v: &mut [f32]) {
    let (r, p, n) = (m.rank, m.size, v.len());
    if p == 1 {
        return;
    }
    let (next, prev) = ((r + 1) % p, (r + p - 1) % p);
    for s in 0..p - 1 {
        let c = (r + p - s) % p; // the chunk this rank sends
        let got = (prev + p - s) % p; // the one its left neighbour sends
        let out = v[lo(c, p, n)..lo(c + 1, p, n)].to_vec();
        let came = m.exchange(next, &out, prev);
        for (x, y) in v[lo(got, p, n)..lo(got + 1, p, n)].iter_mut().zip(came) {
            *x += y; // the partial that came, added to this rank's own
        }
    }
    for s in 0..p - 1 {
        let c = (r + 1 + p - s) % p;
        let got = (prev + 1 + p - s) % p;
        let out = v[lo(c, p, n)..lo(c + 1, p, n)].to_vec();
        let came = m.exchange(next, &out, prev);
        v[lo(got, p, n)..lo(got + 1, p, n)].copy_from_slice(&came);
    }
}

/// Binomial-tree all-reduce: reduce to rank 0 in ⌈log₂ P⌉ rounds of whole
/// vectors, then broadcast back down the same tree.
pub fn tree(m: &mut Mesh, v: &mut [f32]) {
    let (r, p) = (m.rank, m.size);
    let mut step = 1;
    while step < p {
        step *= 2;
    }
    let mut s = step / 2;
    while s >= 1 {
        // ranks s..2s send to r − s, which adds the vector to its own
        if r >= s && r < 2 * s {
            m.send(r - s, v);
        } else if r < s && r + s < p {
            for (x, y) in v.iter_mut().zip(m.recv(r + s)) {
                *x += y;
            }
        }
        s /= 2;
    }
    let mut s = 1;
    while s < p {
        if r < s && r + s < p {
            m.send(r + s, v);
        } else if r >= s && r < 2 * s {
            v.copy_from_slice(&m.recv(r - s));
        }
        s *= 2;
    }
}

/// f32 to IEEE binary16 bits, round to nearest, ties to even (the lesson's).
pub fn half_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 112;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let mut q = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        if rem > half || (rem == half && q & 1 == 1) {
            q += 1;
        }
        return sign | q as u16;
    }
    let mut out = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && out & 1 == 1) {
        out += 1;
    }
    sign | out as u16
}

/// The value of binary16 bits, exactly, as an f32.
pub fn half_value(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    sign * match exp {
        0 => man * 2f32.powi(-24),
        0x1f if man == 0.0 => f32::INFINITY,
        0x1f => f32::NAN,
        _ => (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// An f32 rounded to the nearest half: what storing it in fp16 keeps.
pub fn half(x: f32) -> f32 {
    half_value(half_bits(x))
}

/// An f32 rounded to the nearest bfloat16 (the top 16 bits, ties to even).
pub fn bf16(x: f32) -> f32 {
    if x.is_nan() {
        return x;
    }
    let b = x.to_bits();
    f32::from_bits(((b + 0x7fff + ((b >> 16) & 1)) >> 16) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_halves_are_right() {
        assert_eq!(half_bits(1.0), 0x3c00);
        assert_eq!(half_bits(65_504.0), 0x7bff);
        assert_eq!(half_bits(65_520.0), 0x7c00);
        assert_eq!(half_bits(2f32.powi(-24)), 0x0001);
        assert_eq!(half_bits(2f32.powi(-25)), 0x0000);
        assert_eq!(half(2049.0), 2048.0);
        assert_eq!(bf16(1.0 + 2f32.powi(-9)), 1.0);
        for h in 0..=0xffffu16 {
            let v = half_value(h);
            if !v.is_nan() {
                assert_eq!(half_bits(v), h, "{h:#x}");
            }
        }
    }

    #[test]
    fn the_gradient_is_the_slope_of_the_loss() {
        let t = teacher();
        let b = batch(&(0..16).collect::<Vec<_>>(), &t);
        let p = init(1);
        let mut g = vec![0.0; PARAMS];
        gradient(&p, &b, &mut g);
        for k in [5, B1 + 3, W2 + 17, B2 + 2] {
            let mut q = p.clone();
            let mut scratch = vec![0.0; PARAMS];
            q[k] += 1e-2;
            let up = gradient(&q, &b, &mut scratch);
            q[k] -= 2e-2;
            let down = gradient(&q, &b, &mut scratch);
            let slope = (up - down) / 2e-2;
            assert!((slope - g[k]).abs() < 2e-3, "{k}: {slope} against {}", g[k]);
        }
    }

    fn all_reduce(p: usize, n: usize, f: fn(&mut Mesh, &mut [f32])) -> Vec<(Vec<f32>, u64, u64)> {
        thread::scope(|s| {
            let hs: Vec<_> = meshes(p)
                .into_iter()
                .map(|mut m| {
                    s.spawn(move || {
                        let mut v: Vec<f32> = (0..n).map(|i| (i * (m.rank + 1)) as f32).collect();
                        f(&mut m, &mut v);
                        (v, m.messages, m.bytes)
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        })
    }

    #[test]
    fn ring_and_tree_sum_and_count_as_the_formulas_say() {
        for p in 2..=8 {
            let n = 840;
            let want: Vec<f32> = (0..n).map(|i| (i * p * (p + 1) / 2) as f32).collect();
            let ring_out = all_reduce(p, n, ring);
            let tree_out = all_reduce(p, n, tree);
            let rounds = (p as f64).log2().ceil() as u64;
            for (r, (v, msgs, bytes)) in ring_out.iter().enumerate() {
                assert_eq!(v, &want, "ring P={p} rank {r}");
                assert_eq!(*msgs, 2 * (p as u64 - 1));
                assert_eq!(*bytes, 2 * (p as u64 - 1) * (n / p) as u64 * 4);
            }
            let busiest = tree_out.iter().map(|o| o.2).max().unwrap();
            assert_eq!(busiest, rounds * n as u64 * 4, "tree P={p}");
            let all: u64 = tree_out.iter().map(|o| o.2).sum();
            assert_eq!(all, 2 * (p as u64 - 1) * n as u64 * 4);
            for (v, _, _) in &tree_out {
                assert_eq!(v, &want);
            }
        }
    }
}
