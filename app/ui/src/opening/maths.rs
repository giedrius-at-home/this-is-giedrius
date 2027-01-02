//! Small mathematics of the film: easing, a repeatable noise, and the
//! camera's turning.

pub type V3 = [f64; 3];

pub const TAU: f64 = std::f64::consts::TAU;

pub fn clamp(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn lerp3(a: V3, b: V3, t: f64) -> V3 {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}

/// How far `t` is between `a` and `b`, from 0 to 1.
pub fn seg(t: f64, a: f64, b: f64) -> f64 {
    clamp((t - a) / (b - a))
}

/// The same with a soft start and end.
pub fn soft(a: f64, b: f64, x: f64) -> f64 {
    let q = seg(x, a, b);
    q * q * (3.0 - 2.0 * q)
}

/// Slow, fast, slow.
pub fn in_out(x: f64) -> f64 {
    if x < 0.5 {
        4.0 * x.powi(3)
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

/// Fast, then slow.
pub fn ease_out(x: f64) -> f64 {
    1.0 - (1.0 - clamp(x)).powi(3)
}

/// A bell around 0, `w` wide.
pub fn bell(x: f64, w: f64) -> f64 {
    (-(x / w).powi(2)).exp()
}

/// A number from 0 to 1 that looks random and is the same every time.
pub fn hash(n: f64) -> f64 {
    let s = (n * 127.1 + 311.7).sin() * 43758.5453;
    s - s.floor()
}

/// Smooth noise over the plane, from 0 to 1.
#[derive(Clone, Debug)]
pub struct Noise(Vec<f64>);

impl Noise {
    pub fn new() -> Self {
        Self((0..4096).map(|i| hash(f64::from(i) + 0.5)).collect())
    }

    fn corner(&self, x: f64, y: f64) -> f64 {
        let mix = |v: f64, by: i32| ((v * 8.0).floor() as i32).wrapping_mul(by);
        let at = (mix(x, 374_761) ^ mix(y, 668_265)) as u32 >> 7;
        self.0[(at & 4095) as usize]
    }

    pub fn at(&self, x: f64, y: f64) -> f64 {
        let (i, j) = (x.floor(), y.floor());
        let ease = |f: f64| f * f * (3.0 - 2.0 * f);
        let (u, v) = (ease(x - i), ease(y - j));
        lerp(
            lerp(self.corner(i, j), self.corner(i + 1.0, j), u),
            lerp(self.corner(i, j + 1.0), self.corner(i + 1.0, j + 1.0), u),
            v,
        )
    }

    /// Four sizes of it, one on the other.
    pub fn rough(&self, x: f64, y: f64) -> f64 {
        self.at(x, y) * 0.5
            + self.at(x * 2.1 + 5.0, y * 2.1) * 0.27
            + self.at(x * 4.3, y * 4.3 + 9.0) * 0.14
            + self.at(x * 8.9 + 3.0, y * 8.9) * 0.07
    }
}

/// Values at moments, and a smooth way through them: the values at `t`.
pub fn through<const N: usize>(keys: &[(f64, [f64; N])], t: f64) -> [f64; N] {
    let mut i = 0;
    while i + 2 < keys.len() && t >= keys[i + 1].0 {
        i += 1;
    }
    let (a, b) = (keys[i], keys[i + 1]);
    let before = i.checked_sub(1).map(|i| keys[i]);
    let after = keys.get(i + 2);
    let d = b.0 - a.0;
    let q = clamp((t - a.0) / d);
    let (q2, q3) = (q * q, q * q * q);
    std::array::from_fn(|j| {
        let m0 = before.map_or(0.0, |p| (b.1[j] - p.1[j]) / (b.0 - p.0) * d);
        let m1 = after.map_or(0.0, |n| (n.1[j] - a.1[j]) / (n.0 - a.0) * d);
        (2.0 * q3 - 3.0 * q2 + 1.0) * a.1[j]
            + (q3 - 2.0 * q2 + q) * m0
            + (-2.0 * q3 + 3.0 * q2) * b.1[j]
            + (q3 - q2) * m1
    })
}

/// A turn, as a quaternion: x, y, z, w.
pub type Turn = [f64; 4];

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: V3) -> V3 {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
    v.map(|x| x / l)
}

/// The turn of a camera at `eye` that looks at `to`, upright.
pub fn look_at(eye: V3, to: V3) -> Turn {
    let mut z = unit(std::array::from_fn(|i| eye[i] - to[i]));
    if z[0].hypot(z[2]) < 1e-6 {
        z[2] += 1e-4;
        z = unit(z);
    }
    let x = unit(cross([0.0, 1.0, 0.0], z));
    let y = cross(z, x);
    let trace = x[0] + y[1] + z[2];
    if trace > 0.0 {
        let s = 0.5 / (trace + 1.0).sqrt();
        [
            (y[2] - z[1]) * s,
            (z[0] - x[2]) * s,
            (x[1] - y[0]) * s,
            0.25 / s,
        ]
    } else if x[0] > y[1] && x[0] > z[2] {
        let s = 2.0 * (1.0 + x[0] - y[1] - z[2]).sqrt();
        [
            0.25 * s,
            (y[0] + x[1]) / s,
            (z[0] + x[2]) / s,
            (y[2] - z[1]) / s,
        ]
    } else if y[1] > z[2] {
        let s = 2.0 * (1.0 + y[1] - x[0] - z[2]).sqrt();
        [
            (y[0] + x[1]) / s,
            0.25 * s,
            (z[1] + y[2]) / s,
            (z[0] - x[2]) / s,
        ]
    } else {
        let s = 2.0 * (1.0 + z[2] - x[0] - y[1]).sqrt();
        [
            (z[0] + x[2]) / s,
            (z[1] + y[2]) / s,
            0.25 * s,
            (x[1] - y[0]) / s,
        ]
    }
}

/// From one turn to another, the short way.
pub fn turn_between(a: Turn, b: Turn, k: f64) -> Turn {
    let dot: f64 = (0..4).map(|i| a[i] * b[i]).sum();
    let (b, dot) = if dot < 0.0 {
        (b.map(|v| -v), -dot)
    } else {
        (b, dot)
    };
    let (ka, kb) = if dot > 0.9999 {
        (1.0 - k, k)
    } else {
        let angle = dot.acos();
        let s = angle.sin();
        (((1.0 - k) * angle).sin() / s, (k * angle).sin() / s)
    };
    let mixed: Turn = std::array::from_fn(|i| a[i] * ka + b[i] * kb);
    let l = mixed.iter().map(|v| v * v).sum::<f64>().sqrt();
    mixed.map(|v| v / l)
}

/// What a camera sees: its matrices, each as four columns.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: V3,
    /// From the world to the camera.
    pub view: [f32; 16],
    /// From the camera to the screen.
    pub projection: [f32; 16],
    axes: [V3; 3],
    /// Across and up: how much a slope of 1 takes of half the screen.
    zoom: [f64; 2],
}

const NEAR: f64 = 0.4;
const FAR: f64 = 1400.0;
/// Half the angle the camera sees from top to bottom, in degrees.
pub const HALF_ANGLE: f64 = 23.0;

impl Camera {
    pub fn new(eye: V3, [x, y, z, w]: Turn, aspect: f64) -> Self {
        let axes = [
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + z * w),
                2.0 * (x * z - y * w),
            ],
            [
                2.0 * (x * y - z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + x * w),
            ],
            [
                2.0 * (x * z + y * w),
                2.0 * (y * z - x * w),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ];
        let mut view = [0.0_f32; 16];
        for (row, axis) in axes.iter().enumerate() {
            for column in 0..3 {
                view[column * 4 + row] = axis[column] as f32;
            }
            view[12 + row] = -(0..3).map(|i| axis[i] * eye[i]).sum::<f64>() as f32;
        }
        view[15] = 1.0;
        let up = 1.0 / HALF_ANGLE.to_radians().tan();
        let zoom = [up / aspect, up];
        let mut projection = [0.0_f32; 16];
        projection[0] = zoom[0] as f32;
        projection[5] = zoom[1] as f32;
        projection[10] = (-(FAR + NEAR) / (FAR - NEAR)) as f32;
        projection[11] = -1.0;
        projection[14] = (-2.0 * FAR * NEAR / (FAR - NEAR)) as f32;
        Self {
            eye,
            view,
            projection,
            axes,
            zoom,
        }
    }

    /// Where a point is on the screen, each way from -1 to 1 with y up;
    /// `None` when it is behind the camera or too far.
    pub fn sees(&self, p: V3) -> Option<[f64; 2]> {
        let d: V3 = std::array::from_fn(|i| p[i] - self.eye[i]);
        let [x, y, z] = self.axes.map(|a| (0..3).map(|i| a[i] * d[i]).sum::<f64>());
        let deep = -z;
        (deep > 0.0 && deep < FAR).then(|| [x * self.zoom[0] / deep, y * self.zoom[1] / deep])
    }

    pub fn far(&self, p: V3) -> f64 {
        (0..3)
            .map(|i| (p[i] - self.eye[i]).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smooth_way_passes_its_points() {
        let keys = [(0.0, [1.0]), (2.0, [5.0]), (3.0, [4.0])];
        for (t, [v]) in keys {
            assert!((through(&keys, t)[0] - v).abs() < 1e-9);
        }
        assert_eq!(through(&keys, 9.0), [4.0]);
    }

    #[test]
    fn what_a_camera_looks_at_is_in_the_middle() {
        for (eye, to) in [
            ([0.0, 5.0, 0.0], [9.0, 1.0, -4.0]),
            ([3.0, 80.0, 0.6], [3.0, 0.0, 0.0]),
            ([0.0, 2.0, -50.0], [0.0, 2.0, 50.0]),
        ] {
            let camera = Camera::new(eye, look_at(eye, to), 1.5);
            let [x, y] = camera.sees(to).unwrap();
            assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "{x} {y}");
            let above = [to[0], to[1] + 1.0, to[2] - 0.1];
            assert!(camera.sees(above).unwrap()[1] > 0.0);
            let behind = std::array::from_fn(|i| 2.0 * eye[i] - to[i]);
            assert_eq!(camera.sees(behind), None);
        }
    }

    #[test]
    fn a_turn_ends_where_it_should() {
        let a = look_at([0.0; 3], [1.0, 0.0, 0.0]);
        let b = look_at([0.0; 3], [0.0, 0.3, 1.0]);
        for (k, to) in [(0.0, a), (1.0, b)] {
            let at = turn_between(a, b, k);
            let same: f64 = (0..4).map(|i| at[i] * to[i]).sum();
            assert!((same.abs() - 1.0).abs() < 1e-9);
        }
    }
}
