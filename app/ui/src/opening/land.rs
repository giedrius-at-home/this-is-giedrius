//! The land the G lies on, made of the figures: a mountain for what is to
//! learn, a ridge for each month of spending, and quiet hills between.

use super::maths::{Noise, bell, clamp, lerp, soft};
use super::pen::Stroke;
use super::story::{Month, Story};

/// The top of the mountain, where the G ends.
pub const PEAK: [f64; 2] = [97.0, 20.0];

/// A month of spending across the valley: along it, each rise is a day.
/// The G passes between two of them.
#[derive(Clone, Debug)]
pub struct Ridge {
    pub z: f64,
    /// Where its highest day is.
    pub top: f64,
    /// Its height every half step from [`RIDGE_FROM`].
    heights: Vec<f64>,
}

const RIDGE_FROM: f64 = -128.0;
const RIDGE_STEPS: usize = 220;

impl Ridge {
    fn new(stroke: &Stroke, k: usize, days: &[f64], most: f64) -> Self {
        let z = -50.0 + k as f64 * 8.0;
        let pass = stroke
            .points
            .iter()
            .filter(|p| p[0] < -20.0)
            .min_by(|a, b| (a[1] - z).abs().total_cmp(&(b[1] - z).abs()))
            .map_or(-60.0, |p| p[0]);
        let (left, right) = (pass - 9.0 + 120.0, -27.0 - pass - 9.0);
        let n = days.len();
        let cut = (n as f64 * left / (left + right)).round() as usize;
        let (before, after) = (
            left / cut.max(1) as f64,
            right / (n - cut.min(n)).max(1) as f64,
        );
        let at = |i: usize| {
            if i < cut {
                -120.0 + before * (i as f64 + 0.5)
            } else {
                pass + 9.0 + after * ((i - cut) as f64 + 0.5)
            }
        };
        let heights = (0..RIDGE_STEPS)
            .map(|q| {
                let x = RIDGE_FROM + q as f64 * 0.5;
                let rise = days
                    .iter()
                    .enumerate()
                    .fold(0.0_f64, |most_so_far, (i, v)| {
                        let wide = if i < cut { before } else { after } * 0.62;
                        most_so_far.max(21.0 * (v / most).sqrt() * bell(x - at(i), wide))
                    });
                (-((x + 74.0) / 50.0).powi(6)).exp() * (2.6 + rise)
            })
            .collect();
        let best = (0..n).fold(0, |b, i| if days[i] > days[b] { i } else { b });
        Self {
            z,
            top: at(best),
            heights,
        }
    }

    fn height(&self, x: f64) -> f64 {
        let q = ((x - RIDGE_FROM) * 2.0).clamp(0.0, (RIDGE_STEPS - 2) as f64);
        let i = q as usize;
        lerp(self.heights[i], self.heights[i + 1], q - i as f64)
    }
}

#[derive(Debug)]
pub struct Land {
    pub stroke: Stroke,
    pub ridges: Vec<Ridge>,
    noise: Noise,
}

impl Land {
    pub fn new(story: &Story) -> Self {
        let stroke = Stroke::new(420);
        let most = story
            .months
            .iter()
            .flat_map(|m: &Month| &m.days)
            .fold(1.0_f64, |a, b| a.max(*b));
        let ridges = story
            .months
            .iter()
            .enumerate()
            .map(|(k, m)| Ridge::new(&stroke, k, &m.days, most))
            .collect();
        Self {
            stroke,
            ridges,
            noise: Noise::new(),
        }
    }

    /// The quiet shape of the land. The G lies on it, so where it crosses
    /// itself both lines are as high.
    pub fn base(&self, x: f64, z: f64) -> f64 {
        let r = (x - PEAK[0]).hypot(z - PEAK[1]);
        2.4 * self.noise.at(x * 0.018 + 3.0, z * 0.018) + 33.0 * bell(r, 33.0) + 9.0 * bell(r, 70.0)
    }

    /// How far the G is: a rough look along it, then exact beside the best
    /// point.
    pub fn near(&self, x: f64, z: f64) -> f64 {
        if !(-105.0..=135.0).contains(&x) || !(-135.0..=150.0).contains(&z) {
            return 60.0;
        }
        let p = &self.stroke.points;
        let square = |q: &[f64; 3]| (q[0] - x).powi(2) + (q[1] - z).powi(2);
        let (mut best, mut b) = (f64::MAX, 0);
        for i in (0..p.len()).step_by(7) {
            let d = square(&p[i]);
            if d < best {
                (best, b) = (d, i);
            }
        }
        if best > 2500.0 {
            return best.sqrt();
        }
        for i in b.saturating_sub(7)..(b + 7).min(self.stroke.last()) {
            let (a, c) = (p[i], p[i + 1]);
            let (u, v) = (c[0] - a[0], c[1] - a[1]);
            let k = clamp(((x - a[0]) * u + (z - a[1]) * v) / (u * u + v * v));
            best = best.min(square(&[a[0] + u * k, a[1] + v * k, 0.0]));
        }
        best.sqrt()
    }

    /// The height of the land; `d` is how far the G is.
    fn height(&self, x: f64, z: f64, d: f64) -> f64 {
        let r = (x - PEAK[0]).hypot(z - PEAK[1]);
        let noise = &self.noise;
        let valley = soft(-10.0, -34.0, x) * soft(-72.0, -46.0, z) * soft(60.0, 34.0, z);
        let plain = (-((x - 5.0) / 60.0).powi(4) - ((z - 72.0) / 34.0).powi(4)).exp();
        let first = soft(-40.0, -62.0, z);
        let mut up = 7.0
            * noise.rough(x * 0.03 + 1.0, z * 0.03).powf(1.5)
            * (1.0 - valley)
            * (1.0 - plain * 0.85);
        let folds = noise.at(x * 0.022 + z * 0.016, z * 0.045);
        up += first * 5.0 * (1.0 - (2.0 * folds - 1.0).abs()) * (1.0 - valley);
        up += (5.0 * noise.rough(x * 0.1, z * 0.1) - 1.6) * bell(r, 40.0);
        if valley > 0.0 {
            let ridge = self
                .ridges
                .iter()
                .filter(|q| (z - q.z).abs() < 6.0)
                .fold(0.0_f64, |m, q| m.max(q.height(x) * bell(z - q.z, 2.0)));
            up += ridge * valley;
        }
        let far = soft(135.0, 300.0, x.hypot(z));
        self.base(x, z)
            + up * soft(2.5, 12.0, d)
            + far * (18.0 + 70.0 * noise.rough(x * 0.011 + 7.0, z * 0.011).powf(1.6))
    }

    /// How far along the G, from 0 to 1, it is nearest to a place, looked
    /// for between two parts of it.
    pub fn along(&self, x: f64, z: f64, from: f64, to: f64) -> f64 {
        let n = self.stroke.last() as f64;
        let p = &self.stroke.points;
        let square = |i: &usize| (p[*i][0] - x).powi(2) + (p[*i][1] - z).powi(2);
        ((from * n).round() as usize..=(to * n) as usize)
            .min_by(|a, b| square(a).total_cmp(&square(b)))
            .map_or(0.0, |i| i as f64 / n)
    }
}

/// The land as it is drawn: a net that is fine in the middle and coarse at
/// the horizon.
#[derive(Debug)]
pub struct Net {
    /// Squares each way.
    pub n: usize,
    pub points: Vec<f32>,
    /// For each point, how far the G is.
    pub near: Vec<f32>,
}

/// Where a line of the net is, from -1 to 1 across it.
fn spread(s: f64) -> f64 {
    s * (0.3 + 0.7 * s * s) * 430.0
}

/// The net lies a little to the east.
const EAST: f64 = 4.0;

impl Net {
    pub fn new(land: &Land, n: usize) -> Self {
        let line = |i: usize| spread(i as f64 / n as f64 * 2.0 - 1.0);
        let mut points = Vec::with_capacity((n + 1).pow(2) * 3);
        let mut near = Vec::with_capacity((n + 1).pow(2));
        for j in 0..=n {
            for i in 0..=n {
                let (x, z) = (line(i) + EAST, line(j));
                let d = land.near(x, z);
                points.extend([x as f32, land.height(x, z, d) as f32, z as f32]);
                near.push(d as f32);
            }
        }
        Self { n, points, near }
    }

    /// Two triangles for each square.
    pub fn triangles(&self) -> Vec<u32> {
        let row = self.n as u32 + 1;
        (0..row - 1)
            .flat_map(|j| (0..row - 1).map(move |i| j * row + i))
            .flat_map(|a| [a, a + row, a + 1, a + 1, a + row, a + row + 1])
            .collect()
    }

    /// Which way each point of the net faces.
    pub fn normals(&self) -> Vec<f32> {
        let at = |i: u32| -> [f32; 3] {
            let i = i as usize * 3;
            [self.points[i], self.points[i + 1], self.points[i + 2]]
        };
        let mut sum = vec![0.0_f32; self.points.len()];
        for t in self.triangles().chunks(3) {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            let (u, v): ([f32; 3], [f32; 3]) = (
                std::array::from_fn(|i| c[i] - b[i]),
                std::array::from_fn(|i| a[i] - b[i]),
            );
            let face = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            for i in t {
                for (k, f) in face.iter().enumerate() {
                    sum[*i as usize * 3 + k] += f;
                }
            }
        }
        for n in sum.chunks_mut(3) {
            let l = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            n.iter_mut().for_each(|v| *v /= l);
        }
        sum
    }

    /// The line of the net before `v`, and how far `v` is to the next.
    fn between(&self, v: f64) -> (usize, f64) {
        let line = |i: usize| spread(i as f64 / self.n as f64 * 2.0 - 1.0);
        let (mut a, mut b) = (0, self.n);
        while b - a > 1 {
            let m = (a + b) / 2;
            if line(m) <= v {
                a = m;
            } else {
                b = m;
            }
        }
        (a, (v - line(a)) / (line(b) - line(a)))
    }

    /// The height of the land as it is drawn.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let ((i, f), (j, e)) = (self.between(x - EAST), self.between(z));
        let y = |i: usize, j: usize| f64::from(self.points[(j * (self.n + 1) + i) * 3 + 1]);
        if f + e < 1.0 {
            y(i, j) * (1.0 - f - e) + y(i + 1, j) * f + y(i, j + 1) * e
        } else {
            y(i + 1, j + 1) * (f + e - 1.0) + y(i + 1, j) * (1.0 - e) + y(i, j + 1) * (1.0 - f)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::story::{Read, tell};
    use super::*;

    fn land(months: &[&[f64]]) -> Land {
        let mut story = tell(&Read::default(), "2026-12-10");
        story.months = months
            .iter()
            .map(|days| Month {
                days: days.to_vec(),
                ..Month::default()
            })
            .collect();
        Land::new(&story)
    }

    #[test]
    fn a_dear_day_stands_out_on_its_ridge() {
        let mut days = vec![1.0; 30];
        days[3] = 90.0;
        let land = land(&[&days]);
        let ridge = &land.ridges[0];
        assert!(ridge.height(ridge.top) > 15.0);
        assert!(ridge.height(ridge.top) > 2.0 * ridge.height(ridge.top + 15.0));
    }

    #[test]
    fn a_month_of_any_length_makes_a_ridge() {
        for n in 1..=31 {
            let land = land(&[&vec![2.0; n]]);
            assert!(land.ridges[0].heights.iter().all(|h| h.is_finite()));
        }
    }

    #[test]
    fn the_g_lies_on_the_land_and_the_net_follows_it() {
        let land = land(&[]);
        let spot = land.stroke.at(0.4, 1);
        assert!(land.near(spot.x, spot.z) < 1e-6);
        let net = Net::new(&land, 60);
        let k = (30 * 61 + 20) * 3;
        let [x, y, z] = [0, 1, 2].map(|i| f64::from(net.points[k + i]));
        assert!((net.height(x, z) - y).abs() < 1e-3);
        assert!(net.normals().chunks(3).all(|n| n[1] > 0.0));
    }
}
