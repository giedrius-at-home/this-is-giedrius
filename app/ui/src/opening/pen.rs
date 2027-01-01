//! The handwritten G, the same stroke as the logo's: points a pen goes
//! through, the smooth line between them, and the pen's pressure.

use std::fmt::Write;

/// x, y and the pressure; y points down, in a box of ±100.
const HAND: [[f64; 3]; 21] = [
    [57.0, -56.0, 0.5],
    [46.0, -80.0, 0.7],
    [12.0, -95.0, 0.85],
    [-37.0, -77.0, 1.02],
    [-65.0, -25.0, 1.15],
    [-58.0, 30.0, 1.12],
    [-22.0, 59.0, 0.95],
    [17.0, 48.0, 0.78],
    [45.0, 18.0, 0.7],
    [64.0, -7.0, 0.66],
    [63.0, -21.0, 0.66],
    [53.0, -17.0, 0.72],
    [50.0, 6.0, 0.9],
    [50.0, 38.0, 1.1],
    [41.0, 77.0, 1.15],
    [18.0, 106.0, 1.0],
    [-12.0, 110.0, 0.85],
    [-25.0, 94.0, 0.7],
    [-4.0, 74.0, 0.6],
    [42.0, 54.0, 0.52],
    [92.0, 24.0, 0.34],
];

/// The stroke, as points evenly spaced along it.
#[derive(Clone, Debug)]
pub struct Stroke {
    pub points: Vec<[f64; 3]>,
    /// Its length on the ground.
    pub length: f64,
}

/// A point of the stroke, between two of its own.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub x: f64,
    pub z: f64,
    pub pressure: f64,
    /// Across the stroke, one long.
    pub side: [f64; 2],
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

impl Stroke {
    /// The G in `steps` pieces: a centripetal Catmull-Rom line through
    /// [`HAND`], made even and then a little softer.
    pub fn new(steps: usize) -> Self {
        let n = HAND.len();
        let past = |end: usize, next: usize| -> [f64; 3] {
            std::array::from_fn(|i| 2.0 * HAND[end][i] - HAND[next][i])
        };
        let mut knots = vec![past(0, 1)];
        knots.extend(HAND);
        knots.push(past(n - 1, n - 2));
        let mut fine = Vec::new();
        for q in knots.windows(4) {
            let mut at = [0.0; 4];
            for i in 1..4 {
                at[i] = at[i - 1] + apart(q[i - 1], q[i]).sqrt() + 1e-6;
            }
            for s in 0..40 {
                let t = at[1] + (at[2] - at[1]) * f64::from(s) / 40.0;
                let mix = |a: [f64; 3], b: [f64; 3], from: f64, to: f64| -> [f64; 3] {
                    std::array::from_fn(|i| (a[i] * (to - t) + b[i] * (t - from)) / (to - from))
                };
                let a = mix(q[0], q[1], at[0], at[1]);
                let b = mix(q[1], q[2], at[1], at[2]);
                let c = mix(q[2], q[3], at[2], at[3]);
                let (a, b) = (mix(a, b, at[0], at[2]), mix(b, c, at[1], at[3]));
                fine.push(mix(a, b, at[1], at[2]));
            }
        }
        fine.push(HAND[n - 1]);
        let mut along = vec![0.0];
        for pair in fine.windows(2) {
            along.push(along[along.len() - 1] + apart(pair[0], pair[1]));
        }
        let length = along[along.len() - 1];
        let mut points = Vec::with_capacity(steps + 1);
        let mut j = 0;
        for i in 0..=steps {
            let s = length * i as f64 / steps as f64;
            while j + 2 < along.len() && along[j + 1] < s {
                j += 1;
            }
            let f = (s - along[j]) / (along[j + 1] - along[j]);
            points.push(std::array::from_fn(|k| {
                fine[j][k] + (fine[j + 1][k] - fine[j][k]) * f
            }));
        }
        for _ in 0..5 {
            let mut before = points[0];
            for i in 1..steps {
                let here: [f64; 3] = points[i];
                points[i] =
                    std::array::from_fn(|k| (before[k] + 2.0 * here[k] + points[i + 1][k]) / 4.0);
                before = here;
            }
        }
        Self { points, length }
    }

    /// The index of its last point.
    pub fn last(&self) -> usize {
        self.points.len() - 1
    }

    /// The point `u` of the way along it, from 0 to 1. `reach` is how many
    /// points each way its direction is taken from.
    pub fn at(&self, u: f64, reach: usize) -> Spot {
        let n = self.last();
        let q = u.clamp(0.0, 1.0) * n as f64;
        let i = (q as usize).min(n - 1);
        let f = q - i as f64;
        let (a, b) = (self.points[i], self.points[i + 1]);
        let from = self.points[i.saturating_sub(reach)];
        let to = self.points[(i + 1 + reach).min(n)];
        let l = apart(from, to);
        Spot {
            x: a[0] + (b[0] - a[0]) * f,
            z: a[1] + (b[1] - a[1]) * f,
            pressure: a[2] + (b[2] - a[2]) * f,
            side: [-(to[1] - from[1]) / l, (to[0] - from[0]) / l],
        }
    }

    /// Its outline as an SVG path, `width` wide, from the start to `to` of
    /// its length, each point put through `map`, which makes it `k` times
    /// as large.
    pub fn outline(
        &self,
        width: f64,
        to: f64,
        k: f64,
        map: impl Fn(f64, f64) -> [f64; 2],
    ) -> String {
        let n = ((self.last() as f64 * to).round() as usize).max(1);
        let edge = |i: usize, side: f64| {
            let (a, b) = (
                self.points[i.saturating_sub(1)],
                self.points[(i + 1).min(self.last())],
            );
            let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
            let half = side * width * self.points[i][2] / 2.0;
            let [x, y, _] = self.points[i];
            map(x + angle.sin() * half, y - angle.cos() * half)
        };
        let round = |i: usize| width * self.points[i][2] / 2.0 * k;
        let mut path = String::with_capacity(n * 30);
        let mut go = |command: &str, [x, y]: [f64; 2]| {
            // Writing to a String cannot fail.
            let _ = write!(path, "{command}{x:.2} {y:.2}");
        };
        go("M", edge(0, 1.0));
        for i in 1..=n {
            go("L", edge(i, 1.0));
        }
        let arc = |r: f64| format!("A{r:.2} {r:.2} 0 0 1 ");
        go(&arc(round(n)), edge(n, -1.0));
        for i in (0..n).rev() {
            go("L", edge(i, -1.0));
        }
        go(&arc(round(0)), edge(0, 1.0));
        path.push('Z');
        path
    }
}

/// The G as an SVG path in a box of -105 -112 210 232.
pub fn mark() -> String {
    Stroke::new(220).outline(13.0, 1.0, 1.0, |x, y| [x, y])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stroke_is_even_and_ends_where_the_hand_does() {
        let stroke = Stroke::new(420);
        assert_eq!(stroke.points.len(), 421);
        assert_eq!(stroke.points[0], HAND[0]);
        let even = stroke.length / 420.0;
        for pair in stroke.points.windows(2) {
            let d = apart(pair[0], pair[1]);
            assert!(d > even * 0.5 && d < even * 1.1, "{d} {even}");
        }
        let end = stroke.at(1.0, 1);
        assert!((end.x - 92.0).abs() < 1e-9 && (end.z - 24.0).abs() < 1e-9);
        assert!((end.side[0].hypot(end.side[1]) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_mark_is_one_closed_shape() {
        let path = mark();
        assert!(path.starts_with('M') && path.ends_with('Z'));
        assert_eq!(path.matches('M').count(), 1);
        assert!(!path.contains("NaN"));
    }
}
