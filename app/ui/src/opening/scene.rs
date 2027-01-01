//! The things of the film's world, built once: the land, the sky, the
//! print the line leaves, what grows along it, what falls, and the thin
//! lines that carry figures.

use wasm_bindgen::prelude::*;
use web_sys::WebGl2RenderingContext as Gl;

use super::gl::{Blend, Mesh, Painter, Program, Uniform, Value};
use super::land::{Land, Net};
use super::maths::{TAU, V3, hash, lerp};
use super::story::Season;

const COMMON: &str = include_str!("shaders/common.glsl");
const TONE: &str = include_str!("shaders/tone.glsl");
const RELIEF: &str = include_str!("shaders/relief.glsl");

/// A program and the one mesh it draws.
#[derive(Debug)]
pub struct Thing {
    pub program: Program,
    pub mesh: Mesh,
}

/// A line of even width on the screen.
#[derive(Debug)]
pub struct Thread {
    mesh: Mesh,
    colour: [f32; 3],
    /// Half its width, in pixels.
    width: f32,
    /// Where it fades with distance.
    far: f32,
    pub shown: f64,
    /// How much of it is drawn, from its start.
    pub drawn: f64,
    /// Where the light that runs along it is; none for a plain line.
    pub runs: Option<f64>,
}

/// Grains thrown up where the line is being made.
pub const GRAINS: usize = 420;
const FLAKES: usize = 2200;
const DROPS: usize = 1500;

#[derive(Debug)]
pub struct Scene {
    pub painter: Painter,
    pub net: Net,
    pub land: Thing,
    pub sky: Thing,
    pub print: Thing,
    pub grass: Option<Thing>,
    /// How many blades there are at most.
    blades: i32,
    pub sunflowers: Option<Thing>,
    pub flakes: Thing,
    pub rain: Thing,
    pub spray: Thing,
    thread: Program,
}

/// An `#rrggbb` colour as light, 0 to 1.
pub fn colour(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| {
        let c = f64::from(hex >> shift & 255) / 255.0;
        let light = if c < 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        light as f32
    })
}

/// Triangles for a strip of `rows` rows of `across` squares.
fn strip(rows: usize, across: usize) -> Vec<u32> {
    let row = across as u32 + 1;
    (0..rows as u32)
        .flat_map(|i| (0..across as u32).map(move |j| i * row + j))
        .flat_map(|k| [k, k + 1, k + row, k + row, k + 1, k + row + 1])
        .collect()
}

fn ball(radius: f64, round: usize, high: usize) -> (Vec<f32>, Vec<u32>) {
    let mut points = Vec::new();
    for j in 0..=high {
        let down = j as f64 / high as f64 * TAU / 2.0;
        for i in 0..=round {
            let a = i as f64 / round as f64 * TAU;
            points.extend(
                [down.sin() * a.cos(), down.cos(), down.sin() * a.sin()]
                    .map(|v| (v * radius) as f32),
            );
        }
    }
    (points, strip(high, round))
}

/// The print: a strip along the G, fine enough to have a relief of its own.
fn print(painter: &Painter, land: &Land, net: &Net, small: bool) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[COMMON, RELIEF, include_str!("shaders/print.vert.glsl")],
        &[
            COMMON,
            TONE,
            RELIEF,
            include_str!("shaders/print.frag.glsl"),
        ],
    )?;
    let (rows, across) = if small { (1900, 20) } else { (3600, 32) };
    let (mut at, mut side, mut up, mut place) = (vec![], vec![], vec![], vec![]);
    for i in 0..=rows {
        let u = i as f64 / rows as f64;
        let s = land.stroke.at(u, 1);
        let slope = [
            net.height(s.x - 1.0, s.z) - net.height(s.x + 1.0, s.z),
            2.0,
            net.height(s.x, s.z - 1.0) - net.height(s.x, s.z + 1.0),
        ];
        let l = slope.iter().map(|v| v * v).sum::<f64>().sqrt();
        for j in 0..=across {
            let a = j as f64 / across as f64 * 2.0 - 1.0;
            let (x, z) = (s.x + s.side[0] * a * 1.9, s.z + s.side[1] * a * 1.9);
            at.extend([s.x as f32, net.height(x, z) as f32, s.z as f32]);
            side.extend(s.side.map(|v| v as f32));
            up.extend(slope.map(|v| (v / l) as f32));
            place.extend([a as f32, u as f32, s.pressure as f32]);
        }
    }
    let mesh = painter.mesh(
        &program,
        Gl::TRIANGLES,
        &[
            ("position", 3, &at),
            ("b", 2, &side),
            ("up", 3, &up),
            ("sk", 3, &place),
        ],
        &[],
        &strip(rows, across),
    )?;
    Ok(Thing { program, mesh })
}

/// Tufts of grass or wheat along the way: they bend with the wind, and the
/// line takes them down.
fn grass(painter: &Painter, land: &Land, net: &Net, small: bool) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[COMMON, include_str!("shaders/blades.vert.glsl")],
        &[COMMON, TONE, include_str!("shaders/blades.frag.glsl")],
    )?;
    let (tufts, blades) = if small { (22_000, 6) } else { (62_000, 8) };
    let (mut shape, mut offset, mut index) = (vec![], vec![], vec![]);
    for b in 0..blades {
        let n = f64::from(b);
        let angle = hash(n * 3.3) * TAU;
        let out = ((n + 0.5) / f64::from(blades)).sqrt() * 0.5;
        for [x, y] in [
            [-1.0, 0.0],
            [1.0, 0.0],
            [-0.75, 0.5],
            [0.75, 0.5],
            [0.0, 1.0],
        ] {
            shape.extend([x, y, 0.0_f32]);
            offset.extend([angle.cos() * out, angle.sin() * out, hash(n * 7.9)].map(|v| v as f32));
        }
        index.extend([0, 1, 2, 2, 1, 3, 2, 3, 4].map(|k| b as u32 * 5 + k));
    }
    let n = land.stroke.last() as f64;
    let (mut at, mut each) = (vec![], vec![]);
    for i in 0..tufts {
        let i = f64::from(i);
        let s = land.stroke.at(hash(i * 1.13), 1);
        let side = if hash(i * 2.71) < 0.5 { -1.0 } else { 1.0 };
        let out = side * hash(i * 3.17).powf(1.35) * 10.0;
        let (x, z) = (s.x + s.side[0] * out, s.z + s.side[1] * out);
        // The line may pass here again, nearer than where it was sown from.
        let (mut best, mut when) = (f64::MAX, 0);
        for (j, p) in land.stroke.points.iter().enumerate().step_by(3) {
            let d = (p[0] - x).powi(2) + (p[1] - z).powi(2);
            if d < best {
                (best, when) = (d, j);
            }
        }
        at.extend([x, net.height(x, z), z].map(|v| v as f32));
        each.extend(
            [
                when as f64 / n,
                best.sqrt(),
                hash(i * 5.9),
                hash(i * 7.3) * TAU,
            ]
            .map(|v| v as f32),
        );
    }
    let mesh = painter.mesh(
        &program,
        Gl::TRIANGLES,
        &[("position", 3, &shape), ("of", 3, &offset)],
        &[("ip", 3, &at), ("ia", 4, &each)],
        &index,
    )?;
    Ok(Thing { program, mesh })
}

/// One sunflower: its points, which way they face, and for each what it is
/// part of (0 stem and leaves, about a half the disc, above that a petal).
#[derive(Default)]
struct Flower {
    points: Vec<f32>,
    faces: Vec<f32>,
    part: Vec<f32>,
    index: Vec<u32>,
}

impl Flower {
    fn add(&mut self, points: &[[f64; 3]], face: V3, parts: &[f32], triangles: &[u32]) {
        let k = self.part.len() as u32;
        for p in points {
            self.points.extend(p.map(|v| v as f32));
            self.faces.extend(face.map(|v| v as f32));
        }
        self.part.extend(parts);
        self.index.extend(triangles.iter().map(|t| k + t));
    }

    fn new() -> Self {
        let mut f = Self::default();
        for [x, z] in [[1.0, 0.0], [0.0, 1.0]] {
            let (w, t) = (0.014, 0.011);
            f.add(
                &[
                    [-w * x, 0.0, -w * z],
                    [w * x, 0.0, w * z],
                    [t * x, 0.86, t * z],
                    [-t * x, 0.86, -t * z],
                ],
                [z, 0.3, x],
                &[0.0; 4],
                &[0, 1, 2, 0, 2, 3],
            );
        }
        for (angle, y) in [(0.4_f64, 0.22), (2.5, 0.4), (4.5, 0.55)] {
            let (s, c) = angle.sin_cos();
            f.add(
                &[
                    [-s * 0.02, y, c * 0.02],
                    [s * 0.02, y, -c * 0.02],
                    [c * 0.12 - s * 0.075, y + 0.08, s * 0.12 + c * 0.075],
                    [c * 0.12 + s * 0.075, y + 0.08, s * 0.12 - c * 0.075],
                    [c * 0.27, y - 0.02, s * 0.27],
                ],
                [-c * 0.5, 0.8, -s * 0.5],
                &[0.0; 5],
                &[0, 1, 2, 2, 1, 3, 2, 3, 4],
            );
        }
        // The head lies flat here and looks up; the shader turns it to the
        // sun. Two rings of petals round a domed disc.
        for (from, to, y, w, turn) in [
            (0.085, 0.25, 0.0, 0.05, 0.0),
            (0.08, 0.215, 0.022, 0.045, 0.5),
        ] {
            for i in 0..11 {
                let (s, c) = ((f64::from(i) + turn) / 11.0 * TAU).sin_cos();
                let m = (from + to) * 0.52;
                f.add(
                    &[
                        [c * from, y, s * from],
                        [c * m - s * w, y + 0.018, s * m + c * w],
                        [c * m + s * w, y + 0.018, s * m - c * w],
                        [c * to, y - 0.012, s * to],
                    ],
                    [c * 0.25, 1.0, s * 0.25],
                    &[0.7, 0.85, 0.85, 1.0],
                    &[0, 1, 2, 2, 1, 3],
                );
            }
        }
        let middle = f.part.len() as u32;
        f.add(&[[0.0, 0.045, 0.0]], [0.0, 1.0, 0.0], &[0.4], &[]);
        for i in 0..10_u32 {
            let (s, c) = (f64::from(i) / 10.0 * TAU).sin_cos();
            f.add(
                &[[c * 0.1, 0.022, s * 0.1]],
                [c * 0.6, 0.8, s * 0.6],
                &[0.55],
                &[],
            );
            f.index
                .extend([middle, middle + 1 + i, middle + 1 + (i + 1) % 10]);
        }
        f
    }
}

/// Sunflowers in rows. They come up where the line has just been.
fn sunflowers(painter: &Painter, land: &Land, net: &Net, small: bool) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[COMMON, RELIEF, include_str!("shaders/sunflowers.vert.glsl")],
        &[COMMON, TONE, include_str!("shaders/sunflowers.frag.glsl")],
    )?;
    const ROWS: usize = 5;
    let apart = if small { 0.62 } else { 0.36 };
    let long = (land.stroke.length / apart) as usize;
    let (mut at, mut place, mut each) = (vec![], vec![], vec![]);
    for i in 0..long * ROWS {
        let n = i as f64;
        let u = (((i / ROWS) as f64 + hash(n * 1.9) * 0.7) / long as f64).min(1.0);
        let s = land.stroke.at(u, 1);
        let row = (i % ROWS) as f64 / (ROWS - 1) as f64 * 2.0 - 1.0;
        let a = row * 0.68 + (hash(n * 4.3) - 0.5) * 0.1;
        let y = net.height(s.x + s.side[0] * a * 1.9, s.z + s.side[1] * a * 1.9);
        at.extend([s.x, y, s.z].map(|v| v as f32));
        place.extend([s.side[0], s.side[1], a, u].map(|v| v as f32));
        each.extend([hash(n * 6.1), s.pressure].map(|v| v as f32));
    }
    let f = Flower::new();
    let mesh = painter.mesh(
        &program,
        Gl::TRIANGLES,
        &[
            ("position", 3, &f.points),
            ("normal", 3, &f.faces),
            ("pt", 1, &f.part),
        ],
        &[("ip", 3, &at), ("ib", 4, &place), ("iq", 2, &each)],
        &f.index,
    )?;
    Ok(Thing { program, mesh })
}

/// Snowflakes, petals or leaves: they fill a box round the camera.
fn flakes(painter: &Painter) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[include_str!("shaders/flakes.vert.glsl")],
        &[include_str!("shaders/flakes.frag.glsl")],
    )?;
    let many = |n: usize, by: f64, and: f64| -> Vec<f32> {
        (0..n).map(|i| hash(i as f64 * by + and) as f32).collect()
    };
    let mesh = painter.mesh(
        &program,
        Gl::POINTS,
        &[
            ("position", 3, &many(FLAKES * 3, 1.0, 0.3)),
            ("k", 1, &many(FLAKES, 3.7, 0.0)),
        ],
        &[],
        &[],
    )?;
    Ok(Thing { program, mesh })
}

fn rain(painter: &Painter) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[include_str!("shaders/rain.vert.glsl")],
        &[include_str!("shaders/rain.frag.glsl")],
    )?;
    let (mut at, mut end) = (vec![], vec![]);
    for i in 0..DROPS {
        let p: [f32; 3] = std::array::from_fn(|j| hash((i * 3 + j) as f64 + 0.7) as f32);
        at.extend(p);
        at.extend(p);
        end.extend([0.0, 1.0]);
    }
    let mesh = painter.mesh(
        &program,
        Gl::LINES,
        &[("position", 3, &at), ("e", 1, &end)],
        &[],
        &[],
    )?;
    Ok(Thing { program, mesh })
}

fn spray(painter: &Painter) -> Result<Thing, JsValue> {
    let program = painter.program(
        &[include_str!("shaders/spray.vert.glsl")],
        &[include_str!("shaders/spray.frag.glsl")],
    )?;
    let mesh = painter.mesh(
        &program,
        Gl::POINTS,
        &[
            ("position", 3, &[0.0; GRAINS * 3]),
            ("f", 1, &[0.0; GRAINS]),
        ],
        &[],
        &[],
    )?;
    Ok(Thing { program, mesh })
}

impl Scene {
    /// `small` is a phone's screen; a `short` film shows no grass.
    pub fn new(
        painter: Painter,
        land: &Land,
        season: Season,
        small: bool,
        short: bool,
    ) -> Result<Self, JsValue> {
        let net = Net::new(land, if small { 330 } else { 430 });
        let ground = {
            let program = painter.program(
                &[COMMON, include_str!("shaders/land.vert.glsl")],
                &[COMMON, TONE, include_str!("shaders/land.frag.glsl")],
            )?;
            let mesh = painter.mesh(
                &program,
                Gl::TRIANGLES,
                &[
                    ("position", 3, &net.points),
                    ("normal", 3, &net.normals()),
                    ("dst", 1, &net.near),
                ],
                &[],
                &net.triangles(),
            )?;
            Thing { program, mesh }
        };
        let sky = {
            let program = painter.program(
                &[COMMON, include_str!("shaders/sky.vert.glsl")],
                &[COMMON, TONE, include_str!("shaders/sky.frag.glsl")],
            )?;
            let (points, index) = ball(900.0, 40, 24);
            let mesh = painter.mesh(
                &program,
                Gl::TRIANGLES,
                &[("position", 3, &points)],
                &[],
                &index,
            )?;
            Thing { program, mesh }
        };
        let grass = (season != Season::Winter && !short)
            .then(|| grass(&painter, land, &net, small))
            .transpose()?;
        let sunflowers = (season == Season::Spring)
            .then(|| sunflowers(&painter, land, &net, small))
            .transpose()?;
        Ok(Self {
            land: ground,
            sky,
            print: print(&painter, land, &net, small)?,
            blades: grass.as_ref().and_then(|g| g.mesh.copies).unwrap_or(0),
            grass,
            sunflowers,
            flakes: flakes(&painter)?,
            rain: rain(&painter)?,
            spray: spray(&painter)?,
            thread: painter.program(
                &[include_str!("shaders/line.vert.glsl")],
                &[include_str!("shaders/line.frag.glsl")],
            )?,
            net,
            painter,
        })
    }

    /// Show this share of the grass.
    pub fn thin(&mut self, share: f64) {
        if let Some(grass) = &mut self.grass {
            grass.mesh.copies = Some((f64::from(self.blades) * share) as i32);
        }
    }

    pub fn thread(&self, points: &[V3], hex: u32, width: f32, far: f32) -> Result<Thread, JsValue> {
        let n = points.len();
        let (mut at, mut before, mut after) = (vec![], vec![], vec![]);
        let (mut side, mut along) = (vec![], vec![]);
        for (i, p) in points.iter().enumerate() {
            for s in [-1.0, 1.0] {
                at.extend(p.map(|v| v as f32));
                before.extend(points[i.saturating_sub(1)].map(|v| v as f32));
                after.extend(points[(i + 1).min(n - 1)].map(|v| v as f32));
                side.push(s);
                along.push((i as f64 / (n - 1) as f64) as f32);
            }
        }
        let mesh = self.painter.mesh(
            &self.thread,
            Gl::TRIANGLES,
            &[
                ("position", 3, &at),
                ("a0", 3, &before),
                ("b0", 3, &after),
                ("sd", 1, &side),
                ("q", 1, &along),
            ],
            &[],
            &strip(n - 1, 1),
        )?;
        Ok(Thread {
            mesh,
            colour: colour(hex),
            width,
            far,
            shown: 0.0,
            drawn: 1.0,
            runs: None,
        })
    }

    /// `half` is half the picture's size; `seen` the camera's matrices.
    pub fn draw_thread(&self, t: &Thread, half: [f64; 2], seen: &[Uniform]) {
        if t.shown <= 0.01 {
            return;
        }
        let p = &self.painter;
        p.set(&self.thread, seen);
        p.set(
            &self.thread,
            &[
                ("col", Value::V3(t.colour)),
                ("w", Value::F(t.width)),
                ("res", Value::V2(half.map(|v| v as f32))),
                ("al", Value::F(t.shown as f32)),
                ("draw", Value::F(t.drawn as f32)),
                ("run", Value::F(t.runs.unwrap_or(-1.0) as f32)),
                ("far", Value::F(t.far)),
            ],
        );
        p.draw(&self.thread, &t.mesh, Blend::Clear);
    }

    /// Draw `thing` with what is the same for everything and what is its own.
    pub fn draw(&self, thing: &Thing, blend: Blend, shared: &[Uniform], own: &[Uniform]) {
        self.painter.set(&thing.program, shared);
        self.painter.set(&thing.program, own);
        self.painter.draw(&thing.program, &thing.mesh, blend);
    }
}

/// Points evenly spaced from `a` to `b`.
pub fn post(a: V3, b: V3) -> Vec<V3> {
    (0..5)
        .map(|i| f64::from(i) / 4.0)
        .map(|f| std::array::from_fn(|k| lerp(a[k], b[k], f)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_uses_every_point_and_no_other() {
        let index = strip(3, 2);
        assert_eq!(index.len(), 3 * 2 * 6);
        assert_eq!(index.iter().max(), Some(&(4 * 3 - 1)));
    }

    #[test]
    fn a_sunflower_is_whole() {
        let f = Flower::new();
        assert_eq!(f.points.len(), f.part.len() * 3);
        assert_eq!(f.faces.len(), f.points.len());
        assert!(f.index.iter().all(|i| (*i as usize) < f.part.len()));
    }

    #[test]
    fn colours_are_light() {
        assert_eq!(colour(0xff_00_00), [1.0, 0.0, 0.0]);
        assert!((colour(0x80_80_80)[0] - 0.2159).abs() < 1e-3);
    }
}
