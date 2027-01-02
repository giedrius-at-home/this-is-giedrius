//! The film: where the line, the camera, the hour and the weather are at
//! each moment, and the words on it. Every picture follows from its moment,
//! `t`, in seconds; the chapters are My day, Money, Move, Learn and what is
//! ahead, between the signature and the land seen whole.

use std::f64::consts::PI;

use calendar_types::Sky;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, Path2d};

use super::Film;
use super::gl::{Blend, Painter, Uniform, Value};
use super::land::{Land, PEAK};
use super::maths::{
    Camera, HALF_ANGLE, TAU, V3, bell, clamp, ease_out, hash, in_out, lerp, lerp3, look_at, seg,
    soft, through, turn_between,
};
use super::scene::{GRAINS, Scene, Thread, colour, post};
use super::story::{Season, Story};
use crate::format;

const WHITE: &str = "#fff";
const INK: &str = "#0b0d13";
const PINK: &str = "#b3124f";

/// Days on each of the three lines of steps.
const LINE_DAYS: usize = 28;
/// What is further ahead than this, in days, has another colour.
const SOON: i64 = 45;

/// The sky's colours by the hour: at the horizon, overhead, of the sun and
/// of the shade, and how high the sun stands. From night to paper white.
const HOURS: [([u32; 4], f64); 6] = [
    ([0x0b1c3d, 0x03060f, 0x000000, 0x14294f], -0.08),
    ([0x2a5080, 0x0a1c40, 0x6b3320, 0x1f4a7c], 0.0),
    ([0xffbd94, 0x2f79c4, 0xffa066, 0x4a86ae], 0.2),
    ([0xffdcc4, 0x4a93e0, 0xffc08c, 0x7fb0d6], 0.27),
    ([0xe3ecf7, 0x5a9bf0, 0xffe9d2, 0xa9c4ec], 0.42),
    ([0xf4f6fa, 0xa8c8f4, 0xfff6ea, 0xc9d7ee], 0.8),
];

/// The words of a chapter: from when, until when, its name, what it says,
/// and whether they are light on dark.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub from: f64,
    pub to: f64,
    pub name: &'static str,
    pub about: String,
    pub light: bool,
}

/// A day as a post of light.
#[derive(Debug)]
struct Post {
    thread: Thread,
    top: V3,
    text: String,
    ahead: bool,
    /// Which of its kind it is.
    i: usize,
    far_off: bool,
}

/// What is written at a place on the land.
type Sign = (V3, String);

#[derive(Debug)]
struct View {
    eye: V3,
    to: V3,
    /// On the way up at the end: from where it left, to which view, and how
    /// far it is.
    rise: Option<(V3, [V3; 2], f64)>,
}

#[derive(Debug)]
pub struct Reel {
    film: Film,
    story: Story,
    land: Land,
    scene: Scene,
    page: CanvasRenderingContext2d,
    /// The camera's way: the line, smoothed so that no bend throws it about.
    way: Vec<[f64; 2]>,
    /// Where on the line, how high above it, how far ahead to look and how
    /// high, by moment.
    ride: Vec<(f64, [f64; 4])>,
    /// Chapters with much to show take longer, empty ones are hurried
    /// through: from when, until when, and how fast.
    pace: [(f64, f64, f64); 5],
    words: Vec<Words>,
    crests: Vec<Thread>,
    pulses: Vec<Thread>,
    posts: Vec<Post>,
    peaks: Vec<Sign>,
    stops: Vec<Sign>,
    /// The month most was spent in.
    dearest: usize,
    hours: [([[f32; 3]; 4], f64); 6],
    /// Where the summit's look ahead is from.
    look: V3,
    /// The picture's size, and how many pixels one of its points has.
    size: [f64; 2],
    density: f64,
    /// Seconds the weather went on after the film's end.
    pub clock: f64,
}

/// A beat of a heart, over `x` from 0 to 1.
fn beat(x: f64) -> f64 {
    let x = x.fract();
    let g = |c: f64, w: f64, h: f64| h * bell(x - c, w);
    g(0.3, 0.03, 0.12) - g(0.41, 0.012, 0.14) + g(0.45, 0.014, 1.0) - g(0.49, 0.014, 0.3)
        + g(0.66, 0.05, 0.2)
}

fn towards_grey(c: [f32; 3], share: f64, light: f64) -> [f32; 3] {
    let l = (f64::from(c[0]) * 0.3 + f64::from(c[1]) * 0.55 + f64::from(c[2]) * 0.15) * light;
    let grey = [l * 0.95, l, l * 1.06];
    std::array::from_fn(|i| lerp(f64::from(c[i]), grey[i], share) as f32)
}

fn words(story: &Story) -> Vec<Words> {
    let say = |from, to, name, about: &str, light| Words {
        from,
        to,
        name,
        about: about.to_owned(),
        light,
    };
    let either = |there: bool, yes: &'static str, no: &'static str| if there { yes } else { no };
    let lessons = &story.lessons;
    let climbed = format!("{} of {} lessons climbed.", lessons.done, lessons.all);
    vec![
        say(
            5.9,
            9.0,
            "My day",
            either(
                !story.done.is_empty(),
                "Where you have been lately.",
                "Nothing in the calendar lately.",
            ),
            true,
        ),
        say(
            9.9,
            13.2,
            "Money",
            either(
                !story.months.is_empty(),
                "Each ridge is a month of spending, day by day.",
                "No spending to show yet.",
            ),
            false,
        ),
        say(
            14.2,
            17.4,
            "Move",
            either(
                story.steps.iter().any(|s| s.1 > 0),
                "Each beat is a day, as high as its steps.",
                "No steps from the watch yet.",
            ),
            false,
        ),
        say(
            19.0,
            22.2,
            "Learn",
            if lessons.stages.is_empty() {
                "No course started yet."
            } else {
                &climbed
            },
            false,
        ),
        say(
            23.5,
            27.4,
            "Ahead",
            either(
                !story.ahead.is_empty(),
                "What is coming, nearest first.",
                "Nothing planned yet.",
            ),
            false,
        ),
    ]
}

fn pace(story: &Story) -> [(f64, f64, f64); 5] {
    // `most` less `each` for every one there is.
    let by = |n: usize, most: f64, each: f64, [low, high]: [f64; 2], none: f64| {
        if n == 0 {
            none
        } else {
            (most - n as f64 * each).clamp(low, high)
        }
    };
    let walked = story.steps.iter().filter(|s| s.1 > 0).count();
    [
        (5.8, 9.4, by(story.done.len(), 1.15, 0.07, [0.55, 1.1], 1.8)),
        (
            9.9,
            13.0,
            by(story.months.len(), 1.1, 0.022, [0.8, 1.1], 2.0),
        ),
        (13.8, 17.6, by(walked, 1.0, 0.0, [1.0, 1.0], 2.0)),
        (
            18.8,
            22.0,
            by(story.lessons.stages.len(), 1.0, 0.0, [1.0, 1.0], 2.0),
        ),
        (
            23.2,
            27.6,
            by(story.ahead.len(), 1.5, 0.09, [0.85, 1.5], 2.2),
        ),
    ]
}

/// The stops on the way: where on the line each chapter is.
struct Places {
    day: f64,
    money: f64,
    moves: f64,
    learn: f64,
}

fn ride(p: &Places) -> Vec<(f64, [f64; 4])> {
    vec![
        (4.9, [-0.005, 9.0, 0.05, 3.0]),
        (6.5, [0.05, 7.5, 0.055, 8.0]),
        (9.2, [p.day - 0.02, 9.0, 0.06, 3.0]),
        (11.4, [lerp(p.day, p.money, 0.5), 11.5, 0.06, 1.0]),
        (13.4, [p.money, 8.5, 0.06, 2.5]),
        (15.4, [lerp(p.money, p.moves, 0.5), 6.5, 0.055, 4.0]),
        (17.2, [p.moves - 0.02, 13.0, 0.06, 4.0]),
        (18.6, [p.learn - 0.045, 20.0, 0.07, 8.0]),
        (20.4, [lerp(p.learn, 1.0, 0.4), 10.0, 0.07, 3.0]),
        (22.4, [0.965, 9.0, 0.05, -1.0]),
    ]
}

fn smooth_way(land: &Land) -> Vec<[f64; 2]> {
    let p = &land.stroke.points;
    let last = land.stroke.last() as i32;
    (0..=last)
        .map(|i| {
            let (mut x, mut z, mut weight) = (0.0, 0.0, 0.0);
            for j in -44..=44 {
                let g = bell(f64::from(j), 19.0);
                let q = p[(i + j).clamp(0, last) as usize];
                x += q[0] * g;
                z += q[1] * g;
                weight += g;
            }
            [x / weight, z / weight]
        })
        .collect()
}

/// The lines of steps beside the way, the newest nearest, and a sign on
/// the best day of each and on the last workout's.
fn pulses(
    scene: &Scene,
    land: &Land,
    story: &Story,
    p: &Places,
) -> Result<(Vec<Thread>, Vec<Sign>), JsValue> {
    let most = story.steps.iter().map(|s| s.1).max().unwrap_or(0).max(1);
    let (mut lines, mut signs) = (Vec::new(), Vec::new());
    for (j, days) in story.steps.rchunks_exact(LINE_DAYS).enumerate() {
        const FINE: usize = LINE_DAYS * 44;
        let out = 5.5 + j as f64 * 7.0;
        let points: Vec<V3> = (0..=FINE)
            .map(|i| {
                let f = i as f64 / FINE as f64;
                let s = land.stroke.at(lerp(p.money, p.moves, f), 3);
                let (x, z) = (s.x + s.side[0] * out, s.z + s.side[1] * out);
                let day = ((f * LINE_DAYS as f64) as usize).min(LINE_DAYS - 1);
                let high = f64::from(days[day].1) / f64::from(most) * 17.0;
                let y = scene.net.height(x, z) + 0.5 + beat(f * LINE_DAYS as f64) * high;
                [x, y, z]
            })
            .collect();
        let mut sign = |day: usize, text: String| {
            let i = ((day as f64 + 0.45) / LINE_DAYS as f64 * FINE as f64).round() as usize;
            let [x, y, z] = points[i];
            signs.push(([x, y + 0.6, z], text));
        };
        let best = (0..LINE_DAYS).fold(0, |b, i| if days[i].1 > days[b].1 { i } else { b });
        if days[best].1 > 0 {
            let steps = format::count(u64::from(days[best].1));
            sign(best, format!("{}  {steps} steps", days[best].0));
        }
        if let Some((day, what)) = &story.gym
            && let Some(i) = days.iter().position(|d| d.0 == *day)
            && i != best
        {
            sign(i, format!("{day}  {what}"));
        }
        let (hex, width) = if j == 0 {
            (0xff2f7d, 3.0)
        } else {
            (0xff6fa5, 1.8)
        };
        lines.push(scene.thread(&points, hex, width, 260.0)?);
    }
    Ok((lines, signs))
}

/// Posts of light: the days behind stand beside the way, those ahead go out
/// to the horizon from the summit.
fn posts(
    scene: &Scene,
    land: &Land,
    story: &Story,
    day: f64,
    look: V3,
) -> Result<Vec<Post>, JsValue> {
    let mut posts = Vec::new();
    let last = (story.done.len().max(2) - 1) as f64;
    for (i, e) in story.done.iter().enumerate() {
        let s = land.stroke.at(lerp(0.035, day + 0.035, i as f64 / last), 2);
        let (out, high) = if i % 2 == 1 { (-3.4, 7.2) } else { (3.4, 5.4) };
        let (x, z) = (s.x + s.side[0] * out, s.z + s.side[1] * out);
        let y = scene.net.height(x, z);
        let top = [x, y + high, z];
        posts.push(Post {
            thread: scene.thread(&post([x, y, z], top), 0xfff3dc, 2.4, 1200.0)?,
            top,
            text: format!("{}  {}", e.day, e.title),
            ahead: false,
            i,
            far_off: false,
        });
    }
    let last = story.ahead.len().max(2) - 1;
    for (i, e) in story.ahead.iter().enumerate() {
        let away = 48.0 + 190.0 * (1.0 + e.away as f64).ln() / 300_f64.ln();
        let rise = (-18.0 + 24.0 * i as f64 / last as f64).to_radians();
        let side = if i % 2 == 1 { -1.0 } else { 1.0 };
        let turn = side
            * if i == last {
                0.02
            } else {
                0.09 + 0.04 * (i % 3) as f64
            };
        let (x, z) = (look[0] + away * turn.cos(), look[2] + away * turn.sin());
        let y = scene.net.height(x, z);
        let top = [x, (look[1] + away * rise.tan()).max(y + 4.0), z];
        let far_off = e.away > SOON;
        let hex = if far_off { 0xff2f7d } else { 0x1f63ff };
        posts.push(Post {
            thread: scene.thread(&post([x, y, z], top), hex, 2.6, 1200.0)?,
            top,
            text: format!("{}  {}", e.day, e.title),
            ahead: true,
            i,
            far_off,
        });
    }
    Ok(posts)
}

/// The stages of Learn up the mountain, each as high as its first lesson.
fn stops(land: &Land, story: &Story, from: f64) -> Vec<Sign> {
    let lessons = &story.lessons;
    let p = &land.stroke.points;
    let first = (from * land.stroke.last() as f64).round() as usize;
    let high = |i: usize| land.base(p[i][0], p[i][1]);
    let (low, top) = (high(first), high(land.stroke.last()));
    let all = f64::from(lessons.all.max(1));
    let here = lessons
        .stages
        .iter()
        .position(|s| s.done < s.lessons)
        .unwrap_or(0);
    lessons
        .stages
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut share = f64::from(s.before) / all;
            let mut text = s.title.clone();
            if i == here {
                share = share.max((f64::from(lessons.done) / all).min(0.97));
                text = format!("You are here: {text}, {} of {}", s.done, s.lessons);
            }
            let y = lerp(low, top, share);
            let at = (first..land.stroke.last())
                .find(|i| high(*i) >= y)
                .unwrap_or(land.stroke.last());
            ([p[at][0] + 2.2, high(at) + 0.5, p[at][1] + 3.9], text)
        })
        .collect()
}

impl Reel {
    pub fn new(
        story: Story,
        film: Film,
        ground: &HtmlCanvasElement,
        marks: &HtmlCanvasElement,
        small: bool,
    ) -> Result<Self, JsValue> {
        let page = marks
            .get_context("2d")?
            .ok_or("no drawing")?
            .dyn_into::<CanvasRenderingContext2d>()?;
        let land = Land::new(&story);
        let scene = Scene::new(
            Painter::new(ground)?,
            &land,
            story.season,
            small,
            film == Film::Day,
        )?;
        let places = Places {
            day: land.along(-34.0, -79.0, 0.0, 1.0),
            money: land.along(-52.0, 40.0, 0.0, 1.0),
            moves: land.along(40.0, 24.0, 0.0, 0.6),
            learn: land.along(-4.0, 74.0, 0.75, 1.0),
        };
        let dearest = (0..story.months.len()).fold(0, |b, i| {
            if story.months[i].total > story.months[b].total {
                i
            } else {
                b
            }
        });
        let crests = land
            .ridges
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let points: Vec<V3> = (0..=208)
                    .map(|i| {
                        let x = -126.0 + f64::from(i) * 0.5;
                        let high = [-0.4, 0.0, 0.4]
                            .map(|dz| scene.net.height(x, r.z + dz))
                            .into_iter()
                            .fold(f64::MIN, f64::max);
                        [x, high + 0.16, r.z]
                    })
                    .collect();
                let (hex, width) = if k == dearest {
                    (0xff3b86, 2.8)
                } else {
                    (0x2b74ff, 1.8)
                };
                scene.thread(&points, hex, width, 260.0)
            })
            .collect::<Result<_, _>>()?;
        let (pulses, peaks) = pulses(&scene, &land, &story, &places)?;
        let look = [PEAK[0] + 5.0, land.base(PEAK[0], PEAK[1]) + 12.0, PEAK[1]];
        Ok(Self {
            posts: posts(&scene, &land, &story, places.day, look)?,
            stops: stops(&land, &story, places.learn),
            way: smooth_way(&land),
            ride: ride(&places),
            pace: pace(&story),
            words: words(&story),
            hours: HOURS.map(|(c, sun)| (c.map(colour), sun)),
            size: [1.0, 1.0],
            density: 1.0,
            clock: 0.0,
            film,
            story,
            land,
            scene,
            page,
            crests,
            pulses,
            peaks,
            dearest,
            look,
        })
    }

    /// How long it is, in its own seconds.
    pub fn length(&self) -> f64 {
        match self.film {
            Film::Full => 32.4,
            Film::Day => 3.9,
        }
    }

    /// How fast it goes at `t`.
    pub fn rate(&self, t: f64) -> f64 {
        if self.film == Film::Day {
            return 1.0;
        }
        let start = if t < 3.0 { 0.62 } else { 1.0 };
        let chapters = self.pace.iter().map(|(from, to, v)| {
            (v - 1.0) * soft(*from, from + 0.7, t) * (1.0 - soft(to - 0.5, to + 0.2, t))
        });
        start + chapters.sum::<f64>()
    }

    /// On a clear day petals or leaves fall.
    fn falls_dry(&self) -> bool {
        self.story.sky == Sky::Clear && matches!(self.story.season, Season::Spring | Season::Autumn)
    }

    /// The chapter's words at `t`.
    pub fn words(&self, t: f64) -> Option<&Words> {
        (self.film == Film::Full)
            .then(|| self.words.iter().find(|w| t >= w.from && t < w.to))
            .flatten()
    }

    /// Less grass, on a device that cannot keep up.
    pub fn thin(&mut self, share: f64) {
        self.scene.thin(share);
    }

    pub fn resize(&mut self, size: [f64; 2], density: f64) {
        self.size = size;
        self.density = density;
    }

    fn aspect(&self) -> f64 {
        self.size[0] / self.size[1]
    }

    fn small(&self) -> bool {
        self.size[0] < 600.0
    }

    /// The camera's place beside the line, `u` of the way; past the end it
    /// goes straight on.
    fn way_at(&self, u: f64) -> [f64; 2] {
        let last = self.way.len() - 1;
        let q = clamp(u) * last as f64;
        let i = (q as usize).min(last - 1);
        let over = (u - 1.0).max(0.0) * last as f64 / 8.0;
        std::array::from_fn(|k| {
            lerp(self.way[i][k], self.way[i + 1][k], q - i as f64)
                + (self.way[last][k] - self.way[last - 8][k]) * over
        })
    }

    /// How much of the G is written: slowly while it is close, then in one
    /// sweep.
    fn written(&self, t: f64) -> f64 {
        if self.film == Film::Day {
            return in_out(seg(t, 0.35, 2.9));
        }
        if t < 1.2 {
            return 0.012 + 0.045 * t / 1.2;
        }
        let w = seg(t, 1.2, 2.95);
        (0.057 + 0.066 * w + 0.877 * w * w * (3.0 - 2.0 * w)).min(1.0)
    }

    /// Where the line is being made, at its tip and then ahead of the
    /// camera, and how large the work is.
    fn work(&self, t: f64) -> (f64, f64) {
        if self.film == Film::Day {
            return (self.written(t), 6.5);
        }
        if t < 3.3 {
            let size = lerp(1.5, 6.5, in_out(seg(t, 1.2, 2.5)));
            return (self.written(t), size * (1.0 - soft(2.95, 3.3, t)));
        }
        if t > 29.0 {
            return (1.0, 0.0);
        }
        let u = through(&self.ride, t.clamp(4.9, 22.4))[0];
        (
            u + 0.032 + 0.012 * soft(6.0, 8.0, t),
            2.0 * soft(4.3, 5.0, t) * (1.0 - soft(21.0, 21.6, t)),
        )
    }

    /// The place on the line, and the way it goes there: to the east and to
    /// the south.
    fn spot(&self, u: f64) -> (V3, [f64; 2]) {
        let s = self.land.stroke.at(u, 3);
        let y = self
            .land
            .base(s.x, s.z)
            .max(self.scene.net.height(s.x, s.z));
        ([s.x, y, s.z], [s.side[1], -s.side[0]])
    }

    /// From straight above, far enough for the whole G: how much of the
    /// height it fills, and how far down the picture it is moved.
    fn above(&self, fill: f64, down: f64) -> [V3; 2] {
        let a = self.aspect();
        let tan = HALF_ANGLE.to_radians().tan();
        let wide = if a < 1.0 { 196.0 } else { 230.0 };
        let high = (228.0 / fill / 2.0 / tan).max(wide / 0.82 / 2.0 / tan / a);
        let z = 7.0 + down * high;
        [[10.0, high, z + 0.6], [10.0, 0.0, z]]
    }

    /// Where it all ends: the land seen whole, with room for the words.
    fn rest(&self) -> [V3; 2] {
        self.above(0.6, if self.aspect() < 1.0 { 0.09 } else { 0.075 })
    }

    fn view(&self, t: f64, aim: [f64; 2]) -> View {
        let still = |[eye, to]: [V3; 2]| View {
            eye,
            to,
            rise: None,
        };
        if self.film == Film::Day {
            return still(self.rest());
        }
        let [u, up, ahead, lift] = through(&self.ride, t.clamp(4.9, 22.4));
        let (a, b) = (self.way_at(u), self.way_at(u + ahead));
        let base = |p: [f64; 2]| self.land.base(p[0], p[1]);
        let soon = [lerp(a[0], b[0], 0.15), lerp(a[1], b[1], 0.15)];
        let along = [
            [a[0], (base(a) + up).max(base(soon) + 4.0), a[1]],
            [b[0], base(b) + lift, b[1]],
        ];
        let [mut eye, mut to] = along;
        if t < 2.9 {
            [eye, to] = self.crane(t);
        } else if t < 5.6 {
            let q = in_out(seg(t, 2.9, 5.6));
            let top = self.above(0.7, 0.0);
            eye = lerp3(top[0], along[0], q);
            to = lerp3(top[1], along[1], q);
            eye[1] = lerp(top[0][1], along[0][1], 1.0 - (1.0 - q).powf(1.6));
        }
        // At sunrise it looks at the sun.
        let q = 0.62 * soft(5.7, 6.8, t) * (1.0 - soft(7.9, 9.2, t));
        if q > 0.0 {
            let d = (to[0] - eye[0]).hypot(to[2] - eye[2]);
            let sun = [eye[0] - 0.975 * d, eye[1] + d * 0.1, eye[2] - 0.22 * d];
            to = lerp3(to, sun, q);
        }
        // On the summit it looks out at what is coming.
        if t > 21.4 {
            let q = in_out(seg(t, 21.4, 23.6));
            let c = self.look;
            let on = soft(23.0, 28.0, t) * 5.0;
            eye = lerp3(along[0], [c[0] + on, c[1] + on * 0.5, c[2]], q);
            to = lerp3(along[1], [c[0] + 100.0, c[1] - 9.0, c[2]], q);
        }
        // Then it rises until the land is the G.
        let mut rise = None;
        if t > 27.6 {
            let (from, end) = (eye, self.rest());
            let k = in_out(seg(t, 27.6, 30.8));
            eye = lerp3(from, end[0], k);
            eye[1] = lerp(from[1], end[0][1], k.powf(0.8));
            rise = Some((from, end, k));
        }
        let free = soft(4.5, 6.0, t) * (1.0 - soft(27.4, 28.4, t));
        eye[0] += aim[0] * 1.2 * free;
        to[0] += aim[0] * 5.0 * free;
        to[1] -= aim[1] * 3.0 * free;
        View { eye, to, rise }
    }

    /// The first shot: close behind the tip of the line, then straight up
    /// until the G stands upright.
    fn crane(&self, t: f64) -> [V3; 2] {
        let (tip, _) = self.spot(self.written(t));
        let end = self.above(0.7, 0.0);
        let q = in_out(seg(t, 1.0, 2.65));
        let over = soft(1.5, 2.65, t);
        let p = &self.land.stroke.points;
        let last = self.land.stroke.last();
        let at = ((self.written(t.min(1.0)) * last as f64).round() as usize).saturating_sub(9);
        let (a, b) = (p[at], p[(at + 18).min(last)]);
        let start = (b[0] - a[0]).atan2(b[1] - a[1]) - 0.42;
        let turn = (PI - start).rem_euclid(TAU);
        let turn = if turn > PI { turn - TAU } else { turn };
        let side = start + turn * q;
        let away = 8.6 * (end[0][1] / 8.6).powf(q);
        let high = lerp(0.3 - 0.02 * t, 1.5695, 1.0 - (1.0 - q).powf(1.7));
        let to = [
            lerp(tip[0], end[1][0], over),
            lerp(tip[1] + 1.5, 0.0, q),
            lerp(tip[2], end[1][2], over),
        ];
        let mut eye = [
            to[0] - side.sin() * high.cos() * away,
            to[1] + high.sin() * away,
            to[2] - side.cos() * high.cos() * away,
        ];
        eye[1] = eye[1].max(self.scene.net.height(eye[0], eye[2]) + 1.5);
        [eye, to]
    }

    fn camera(&self, view: &View) -> Camera {
        let turn = match view.rise {
            Some((from, end, k)) => {
                turn_between(look_at(from, view.to), look_at(end[0], end[1]), k)
            }
            None => look_at(view.eye, view.to),
        };
        Camera::new(view.eye, turn, self.aspect())
    }

    /// Draw the picture `time` seconds in; `aim` is where the pointer is,
    /// from -1 to 1 each way.
    pub fn draw(&mut self, time: f64, aim: [f64; 2]) {
        let day = self.film == Film::Day;
        // The short film is the signature, and then the end of the long one.
        let t = match (day, time < 1.7) {
            (false, _) => time,
            (true, true) => time * 1.7,
            (true, false) => 29.0 + (time - 1.7) * 1.55,
        };
        let camera = self.camera(&self.view(t, aim));
        // The hour: night, dawn, morning, day.
        let hour = if day {
            5.0 * soft(1.15, 2.7, time)
        } else {
            let hours = [
                (0.0, [0.0]),
                (4.6, [0.35]),
                (6.2, [1.45]),
                (8.8, [2.3]),
                (13.0, [3.0]),
                (18.0, [3.7]),
                (27.4, [4.1]),
                (30.6, [5.0]),
            ];
            through(&hours, t)[0]
        };
        let (shared, lamp) = self.look_of(t, time, hour, &camera);
        self.carry(t);
        let [w, h] = self.size.map(|v| v * self.density);
        let scene = &self.scene;
        scene.painter.clear(w as i32, h as i32);
        scene.draw(&scene.sky, Blend::Backdrop, &shared, &[]);
        scene.draw(&scene.land, Blend::Solid, &shared, &[]);
        let high = day || t > 28.2;
        if let Some(grass) = &scene.grass
            && !high
            && !(1.9..=3.6).contains(&t)
        {
            scene.draw(grass, Blend::Solid, &shared, &[]);
        }
        let printed = if day {
            time > 1.5
        } else {
            !(2.25..=4.75).contains(&t)
        };
        if printed && let Some(flowers) = &scene.sunflowers {
            scene.draw(flowers, Blend::Solid, &shared, &[]);
        }
        if lamp.is_some() {
            self.throw(t, hour, &camera);
        }
        let seen = [
            ("viewMatrix", Value::M4(camera.view)),
            ("projectionMatrix", Value::M4(camera.projection)),
        ];
        let half = self.size.map(|v| v / 2.0);
        let posts = self.posts.iter().map(|p| &p.thread);
        for thread in self.crests.iter().chain(&self.pulses).chain(posts) {
            scene.draw_thread(thread, half, &seen);
        }
        if printed {
            scene.draw(&scene.print, Blend::Edged, &shared, &[]);
        }
        let falling = if day { 1.0 } else { soft(3.2, 5.0, t) };
        self.fall(t, hour, falling, &shared);
        let ink = if day {
            1.0 - soft(1.6, 2.2, time)
        } else {
            1.0 - soft(3.1, 4.2, t)
        };
        // A mark that cannot be drawn is left out; the picture is there.
        let _ = self.write(t, ink, &camera);
    }

    /// How everything looks at this hour in this weather, and the light the
    /// line's maker carries, when there is one.
    fn look_of(&self, t: f64, time: f64, hour: f64, camera: &Camera) -> (Vec<Uniform>, Option<V3>) {
        let day = self.film == Film::Day;
        let story = &self.story;
        let winter = story.season == Season::Winter;
        let i = (hour.clamp(0.0, 4.999)) as usize;
        let f = hour - i as f64;
        let ((a, sun_a), (b, sun_b)) = (self.hours[i], self.hours[i + 1]);
        let mix = |k: usize| -> [f32; 3] {
            std::array::from_fn(|c| lerp(f64::from(a[k][c]), f64::from(b[k][c]), f) as f32)
        };
        let (clouds, grey, thick) = match story.sky {
            Sky::Clear => (0.12, 0.0, 330.0),
            Sky::Cloudy => (0.85, 0.6, 300.0),
            Sky::Rain => (1.0, 0.85, 190.0),
            Sky::Snow => (0.9, 0.6, 200.0),
            Sky::Fog => (0.5, 0.55, 85.0),
        };
        let sun_light = mix(2).map(|v| v * (1.0 - grey as f32 * 0.8));
        let mut sun = lerp(sun_a, sun_b, f);
        if hour < 0.9 {
            sun = sun.max(-0.1);
        }
        let star = (1.0 - soft(0.6, 2.0, hour)) * (1.0 - grey);
        let mut mist = soft(0.8, 2.0, hour) * (1.0 - soft(3.0, 4.4, hour));
        if story.sky == Sky::Fog {
            mist = mist.max(0.9);
        }
        if day {
            mist = 0.0;
        }
        let early = if day { 0.0 } else { 1.0 - soft(1.1, 2.1, t) };
        let fog = (1.0 - soft(27.8, 29.9, t)) * soft(3.0, 5.0, t).max(early);
        let glow = (1.0 - soft(2.2, 4.0, hour)) * 0.9 * soft(2.7, 3.8, t);
        let glow_colour = if hour < 0.8 {
            [0.35, 0.6, 1.0]
        } else {
            lerp3([0.5, 0.66, 0.95], [1.0, 0.55, 0.34], soft(0.6, 2.0, hour))
        };
        let (u, size) = self.work(t);
        let lamp = (size > 0.05).then(|| {
            let (p, go) = self.spot(u);
            [p[0] + go[0] * 1.5, p[1] + 0.6, p[2] + go[1] * 1.5]
        });
        let lit = if size < 3.0 { 0.6 } else { 0.0 } * (1.0 - soft(1.4, 2.8, hour));
        let at = lamp.unwrap_or([0.0, -99.0, 0.0]);
        let drawn = if day {
            if time < 1.5 { 0.0 } else { 1.0 }
        } else if t < 3.3 {
            self.written(t)
        } else if t < 21.6 {
            lerp(1.0, u, soft(4.0, 4.1, t))
        } else {
            1.0
        };
        // The colours of low land, high land and rock, and from which
        // height snow lies.
        let (low, tall, rock, snow_from) = match story.season {
            Season::Winter => ([0.8, 0.84, 0.9], [0.8, 0.84, 0.9], [0.8, 0.84, 0.9], -20.0),
            Season::Spring => ([0.2, 0.4, 0.12], [0.34, 0.5, 0.2], [0.4, 0.4, 0.38], 27.0),
            Season::Summer => (
                [0.2, 0.36, 0.09],
                [0.6, 0.5, 0.19],
                [0.52, 0.42, 0.3],
                300.0,
            ),
            Season::Autumn => (
                [0.6, 0.24, 0.06],
                [0.66, 0.42, 0.12],
                [0.4, 0.32, 0.3],
                33.0,
            ),
        };
        let kind = match story.season {
            Season::Winter => 0.0,
            Season::Summer => 1.0,
            Season::Spring => 2.0,
            Season::Autumn => 3.0,
        };
        let high = day || t > 28.2;
        let snowing = story.sky == Sky::Snow;
        let when = |yes: bool, value: f64| if yes { value } else { 0.0 };
        let number = |name, v: f64| (name, Value::F(v as f32));
        let place = |name, v: V3| (name, Value::V3(v.map(|v| v as f32)));
        let uniforms = vec![
            ("viewMatrix", Value::M4(camera.view)),
            ("projectionMatrix", Value::M4(camera.projection)),
            ("hor", Value::V3(towards_grey(mix(0), grey * 0.8, 0.9))),
            ("zen", Value::V3(towards_grey(mix(1), grey, 1.5))),
            ("sun", Value::V3(sun_light)),
            ("amb", Value::V3(towards_grey(mix(3), grey * 0.7, 1.25))),
            place("L", [-0.975, sun, -0.22]),
            place("eye", camera.eye),
            number("star", star),
            number("mist", mist),
            number("fog", fog),
            number("glow", glow),
            place("glowC", glow_colour),
            number(
                "paper",
                if day {
                    soft(1.7, 2.7, time)
                } else {
                    soft(28.0, 30.4, t)
                },
            ),
            number("time", t + self.clock),
            number("disc", 1.0 - soft(0.2, 0.7, grey)),
            number("cl", clouds),
            number("thick", thick),
            place("lo", low),
            place("hi", tall),
            place("rock", rock),
            number("snowL", snow_from),
            (
                "lamp",
                Value::V4([at[0] as f32, at[1] as f32, at[2] as f32, lit as f32]),
            ),
            number("drawn", drawn),
            number("top", if day { 1.0 } else { soft(27.9, 29.3, t) }),
            number(
                "hw",
                if day {
                    1.0
                } else {
                    lerp(0.62, 0.95, soft(4.0, 5.5, t))
                },
            ),
            number("kind", kind),
            number(
                "wet",
                match story.sky {
                    Sky::Rain => 1.0,
                    Sky::Fog => 0.35,
                    _ => 0.0,
                },
            ),
            number("wind", story.wind),
            number("dust", when((snowing || story.snow_lies) && !winter, 0.95)),
            number(
                "spark",
                when(winter && (snowing || story.sky == Sky::Clear), 1.0),
            ),
            number("fill", when(snowing && winter && !high, 0.25)),
            number("grow", if t < 2.0 { 1.0 } else { soft(4.7, 5.9, t) }),
            number("len", self.land.stroke.length),
        ];
        (uniforms, lamp)
    }

    /// What the line throws up where it is being made: snow, petals, soil
    /// or chaff.
    fn throw(&self, t: f64, hour: f64, camera: &Camera) {
        let (u, size) = self.work(t);
        let moves = (self.work(t + 0.03).0 - u).abs() > 2e-4;
        let clock = t + self.clock;
        let mut at = Vec::with_capacity(GRAINS * 3);
        let mut fresh = Vec::with_capacity(GRAINS);
        for i in 0..GRAINS {
            let n = i as f64;
            let age = (clock * 1.5 + hash(n * 1.7)).fract() * 0.55;
            let (u, v) = self.work((t - age).max(0.0));
            if !moves || v < 0.05 {
                at.extend([0.0; 3]);
                fresh.push(0.0);
                continue;
            }
            let (p, go) = self.spot(u);
            let out = (hash(n * 3.1) - 0.5) * 2.0 * (0.35 + age * 3.4) * size * 0.62;
            let high = ((hash(n * 5.3) * 5.2 + 0.6) * age - 9.0 * age * age).max(0.0);
            at.extend(
                [
                    p[0] + go[1] * out - go[0] * size * 0.12,
                    p[1] + 0.2 + high * size * 0.62,
                    p[2] - go[0] * out - go[1] * size * 0.12,
                ]
                .map(|v| v as f32),
            );
            fresh.push((1.0 - age / 0.55) as f32);
        }
        let scene = &self.scene;
        scene.painter.refill(&scene.spray.mesh, "position", &at);
        scene.painter.refill(&scene.spray.mesh, "f", &fresh);
        let hex = match self.story.season {
            Season::Winter => 0xffffff,
            Season::Spring => 0xffc21e,
            Season::Summer => 0x5a3a20,
            Season::Autumn => 0xf0c860,
        };
        let light = lerp(0.6, 1.0, soft(0.5, 3.0, hour)) as f32;
        let grain = self.size[1] * self.density * 0.15 * size.min(6.0);
        // A colour of the screen, not of light: this shader writes it as is.
        let c = [16, 8, 0].map(|shift| (hex >> shift & 255) as f32 / 255.0 * light);
        scene.draw(
            &scene.spray,
            Blend::Clear,
            &[
                ("viewMatrix", Value::M4(camera.view)),
                ("projectionMatrix", Value::M4(camera.projection)),
            ],
            &[("c", Value::V3(c)), ("px", Value::F(grain as f32))],
        );
    }

    /// Snow, petals, leaves or rain; `shown` of it, from 0 to 1.
    fn fall(&self, t: f64, hour: f64, shown: f64, shared: &[Uniform]) {
        let snow = self.story.sky == Sky::Snow;
        let scene = &self.scene;
        let time = ("tm", Value::F((t + self.clock) as f32));
        if (snow || self.falls_dry()) && shown > 0.0 {
            let colour = match (snow, self.story.season) {
                (true, _) => [1.0, 1.0, 1.0],
                (false, Season::Spring) => [1.0, 0.72, 0.82],
                (false, _) => [0.85, 0.36, 0.08],
            };
            let light = lerp(0.55, 1.0, soft(0.5, 3.0, hour)) as f32;
            let grain = self.size[1] * self.density / 46.0 * 1.1;
            scene.draw(
                &scene.flakes,
                Blend::Clear,
                shared,
                &[
                    time,
                    ("al", Value::F(if snow { 0.92 } else { 0.9 } * shown as f32)),
                    ("amt", Value::F(if snow { 1.0 } else { 0.1 })),
                    ("big", Value::F(if snow { 1.0 } else { 1.9 })),
                    ("px", Value::F(grain as f32)),
                    ("fc", Value::V3(colour.map(|v: f32| v * light))),
                ],
            );
        }
        if self.story.sky == Sky::Rain {
            scene.draw(
                &scene.rain,
                Blend::Clear,
                shared,
                &[time, ("al", Value::F(0.5 * shown as f32))],
            );
        }
    }

    /// How much of each line of figures is there at `t`.
    fn carry(&mut self, t: f64) {
        for (k, c) in self.crests.iter_mut().enumerate() {
            let from = 9.0 + k as f64 * 0.3;
            c.shown = soft(from, from + 0.5, t)
                * (1.0 - 0.75 * soft(17.0, 20.0, t))
                * (1.0 - soft(28.0, 29.4, t) * 0.4);
            c.drawn = ease_out(seg(t, from, from + 1.3));
        }
        for (j, p) in self.pulses.iter_mut().enumerate() {
            let j = j as f64;
            p.shown = soft(12.8 + j * 0.2, 14.0 + j * 0.2, t)
                * (1.0 - soft(18.5, 20.5, t))
                * (1.0 - j * 0.2);
            p.runs = Some((t * 0.42 - j * 0.13).rem_euclid(1.3));
        }
        for p in &mut self.posts {
            let from = 23.0 + p.i as f64 * 0.3;
            (p.thread.shown, p.thread.drawn) = if p.ahead {
                (
                    soft(from, from + 0.5, t) * (1.0 - soft(27.8, 28.8, t)),
                    ease_out(seg(t, from, from + 0.8)),
                )
            } else {
                (soft(5.2, 6.0, t) * (1.0 - soft(9.6, 10.4, t)), 1.0)
            };
        }
    }

    /// Where a place is on the page, in points from its top left.
    fn on_page(&self, camera: &Camera, p: V3) -> Option<[f64; 2]> {
        let [x, y] = camera.sees(p)?;
        Some([
            (x + 1.0) / 2.0 * self.size[0],
            (1.0 - y) / 2.0 * self.size[1],
        ])
    }

    /// Nothing of the land is between the camera and a place.
    fn in_sight(&self, camera: &Camera, p: V3) -> bool {
        (1..26).map(|i| f64::from(i) / 26.0).all(|f| {
            let q = lerp3(camera.eye, p, f);
            self.scene.net.height(q[0], q[2]) <= q[1] + 0.15
        })
    }

    fn font(&self, size: f64, weight: u32) {
        self.page
            .set_font(&format!("{weight} {size}px \"Alegreya Sans\", sans-serif"));
    }

    /// The pen's stroke seen from above, and every word on the land. `ink`
    /// is how much of the stroke is there.
    fn write(&self, t: f64, ink: f64, camera: &Camera) -> Result<(), JsValue> {
        let x = &self.page;
        let [w, h] = self.size;
        let d = self.density;
        x.set_transform(d, 0.0, 0.0, d, 0.0, 0.0)?;
        x.clear_rect(0.0, 0.0, w, h);
        x.set_text_baseline("middle");
        let day = self.film == Film::Day;
        if ink > 0.0 && (day || (t > 1.4 && t < 4.3)) {
            self.stroke(t, ink, camera)?;
        }
        if day {
            self.close(t, camera)?;
            return Ok(());
        }
        let mut signs = Signs {
            reel: self,
            camera,
            // The Skip button's corner.
            taken: vec![[w - 130.0, h - 84.0, 130.0, 84.0]],
        };
        for p in &self.posts {
            let far = camera.far(p.top);
            let near = if p.ahead {
                1.0
            } else {
                soft(75.0, 50.0, far) * soft(5.0, 9.0, far)
            };
            let back = if p.far_off { PINK } else { INK };
            signs.put(p.top, &p.text, p.thread.shown * near, back)?;
        }
        if t > 9.3 && t < 13.4 {
            for (i, (r, m)) in self
                .land
                .ridges
                .iter()
                .zip(&self.story.months)
                .enumerate()
                .rev()
            {
                if r.z <= camera.eye[2] + 6.0 {
                    continue;
                }
                let back = if i == self.dearest { PINK } else { INK };
                let text = format!("{}  {}", m.name, m.label);
                let from = 9.6 + i as f64 * 0.15;
                let shown = soft(from, from + 0.4, t) * (1.0 - soft(12.8, 13.3, t));
                // On its highest day, or where there is room.
                for at in [r.top, -38.0, -30.0, -88.0, -100.0] {
                    let p = [at, self.scene.net.height(at, r.z) + 1.8, r.z];
                    if signs.put(p, &text, shown * soft(95.0, 55.0, camera.far(p)), back)? {
                        break;
                    }
                }
            }
        }
        let shown = soft(14.0, 14.6, t) * (1.0 - soft(17.2, 17.8, t));
        for (p, text) in &self.peaks {
            signs.put(*p, text, shown, INK)?;
        }
        let shown = soft(18.9, 19.6, t) * (1.0 - soft(22.0, 22.6, t));
        for (p, text) in &self.stops {
            signs.put(*p, text, shown * soft(4.0, 8.0, camera.far(*p)), INK)?;
        }
        self.close(t, camera)
    }

    fn stroke(&self, t: f64, ink: f64, camera: &Camera) -> Result<(), JsValue> {
        let x = &self.page;
        let day = self.film == Film::Day;
        let to = self.written(t);
        if to <= 0.002 {
            return Ok(());
        }
        let map = |a: f64, b: f64| self.on_page(camera, [a, 0.0, b]).unwrap_or_default();
        let (width, shown) = if day {
            (11.0, 1.0)
        } else {
            (
                lerp(1.5, 10.0, soft(1.5, 2.4, t)) * lerp(1.0, 0.25, soft(2.9, 4.2, t)),
                soft(1.5, 2.2, t),
            )
        };
        let k = (map(50.0, 0.0)[0] - map(0.0, 0.0)[0]) / 50.0;
        let path = self.land.stroke.outline(width, to, k.abs(), map);
        let path = Path2d::new_with_path_string(&path)?;
        x.save();
        x.set_global_alpha(ink * shown);
        x.set_shadow_color("#5fa0ff");
        x.set_fill_style_str(WHITE);
        for blur in [34.0, 9.0] {
            x.set_shadow_blur(blur * self.density);
            x.fill_with_path_2d(&path);
        }
        x.restore();
        Ok(())
    }

    /// By daylight: the four places by name, and what is next.
    fn close(&self, t: f64, camera: &Camera) -> Result<(), JsValue> {
        let shown = soft(30.5, 31.3, t);
        if shown <= 0.0 {
            return Ok(());
        }
        let x = &self.page;
        let [w, h] = self.size;
        let small = self.small();
        x.set_global_alpha(shown);
        self.font(if small { 15.0 } else { 19.0 }, 700);
        for (name, east, south, colour, left) in [
            ("My day", 18.0, -112.0, "#0b7d73", true),
            ("Money", -128.0, -6.0, "#1553c4", false),
            ("Move", -34.0, 80.0, "#c81f63", false),
            ("Learn", 116.0, -14.0, "#0d6f96", true),
        ] {
            let Some([at, y]) = self.on_page(camera, [east, 0.0, south]) else {
                continue;
            };
            let wide = x.measure_text(name)?.width();
            x.set_fill_style_str(colour);
            x.set_text_align(if left { "left" } else { "right" });
            let (low, high) = if left {
                (14.0, w - wide - 14.0)
            } else {
                (wide + 14.0, w - 14.0)
            };
            let down = (1.0 - shown) * 8.0;
            x.fill_text(name, at.min(high).max(low), y + down)?;
        }
        x.set_fill_style_str(INK);
        x.set_text_align("center");
        self.font((w * 0.118).min(h * 0.085).min(74.0), 300);
        // Above the Skip button, where that is in the middle's way.
        let title = h * if small { 0.825 } else { 0.865 };
        x.fill_text("This is Giedrius", w / 2.0, title)?;
        self.font(if small { 18.0 } else { 22.0 }, 400);
        let mut y = title + (w * 0.105).min(h * 0.075).min(64.0) * 0.5 + 16.0;
        let next = self.story.next.join("  ·  ");
        let fits = |line: &str| x.measure_text(line).is_ok_and(|m| m.width() <= w - 28.0);
        let next = match self.story.next.last() {
            Some(last) if !fits(&next) => last,
            _ => &next,
        };
        for line in [next, &self.story.weather] {
            if !line.is_empty() {
                x.fill_text(line, w / 2.0, y)?;
                y += if small { 22.0 } else { 27.0 };
            }
        }
        x.set_global_alpha(1.0);
        Ok(())
    }
}

/// The signs on one picture: none over another, nor over the words.
struct Signs<'a> {
    reel: &'a Reel,
    camera: &'a Camera,
    /// Left, top, width and height of what is taken.
    taken: Vec<[f64; 4]>,
}

impl Signs<'_> {
    /// Write `text` at `p`, `shown` of it; whether there was room.
    fn put(&mut self, p: V3, text: &str, shown: f64, back: &str) -> Result<bool, JsValue> {
        let reel = self.reel;
        let [w, h] = reel.size;
        if shown <= 0.02 {
            return Ok(false);
        }
        let Some([px, py]) = reel.on_page(self.camera, p) else {
            return Ok(false);
        };
        let inside = (20.0..=h - 20.0).contains(&py) && (-20.0..=w + 20.0).contains(&px);
        if !inside || !reel.in_sight(self.camera, p) {
            return Ok(false);
        }
        let x = &reel.page;
        let size = if reel.small() { 14.5 } else { 17.0 };
        reel.font(size, 700);
        let wide = x.measure_text(text)?.width() + 20.0;
        let high = size + 13.0;
        let left = (px - wide / 2.0).min(w - wide - 10.0).max(10.0);
        let top = py - high / 2.0;
        // The chapter's words are in this corner.
        let words = if reel.small() {
            [330.0, 138.0]
        } else {
            [420.0, 182.0]
        };
        let pushed = (px - left - wide / 2.0).abs() > wide * 0.75;
        let over = self.taken.iter().any(|t| {
            left < t[0] + t[2] + 4.0
                && left + wide + 4.0 > t[0]
                && top < t[1] + t[3] + 3.0
                && top + high + 3.0 > t[1]
        });
        if pushed || over || (py < words[1] && left < words[0]) {
            return Ok(false);
        }
        self.taken.push([left, top, wide, high]);
        x.set_global_alpha(shown);
        x.set_fill_style_str(back);
        x.begin_path();
        let r = high / 2.0;
        x.arc(left + r, top + r, r, PI / 2.0, PI * 1.5)?;
        x.arc(left + wide - r, top + r, r, -PI / 2.0, PI / 2.0)?;
        x.fill();
        x.set_fill_style_str(WHITE);
        x.set_text_align("center");
        x.fill_text(text, left + wide / 2.0, py + 1.0)?;
        x.set_global_alpha(1.0);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::story::{Read, tell};
    use super::*;

    #[test]
    fn a_film_of_nothing_says_so_and_hurries() {
        let story = tell(&Read::default(), "2026-12-10");
        let said: Vec<_> = words(&story).into_iter().map(|w| w.about).collect();
        assert_eq!(said[1], "No spending to show yet.");
        assert_eq!(said[3], "No course started yet.");
        assert!(pace(&story).iter().all(|(_, _, fast)| *fast > 1.5));
    }

    #[test]
    fn a_beat_rises_once() {
        let top = (0..100)
            .map(|i| beat(f64::from(i) / 100.0))
            .fold(0.0, f64::max);
        assert!((beat(0.45) - top).abs() < 0.05 && top > 0.9);
    }
}
