//! Plays a film on the elements the overlay drew for it.

use js_sys::{Function, Promise};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Element, HtmlCanvasElement};

use super::Film;
use super::maths::{clamp, ease_out, lerp};
use super::reel::Reel;
use super::story::Story;

/// How long the picture takes to fade into the app, in milliseconds
/// (`.opening-gone` in `opening.css`).
const FADE: i32 = 450;
/// More pixels for each point than this are not seen in something that
/// moves.
const SHARPEST: f64 = 1.75;

/// The words over the picture, as they are at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caption {
    pub name: &'static str,
    pub about: String,
    pub light: bool,
    /// From 0 to 1.
    pub shown: f64,
    /// How far each line still is below its place, in pixels.
    pub below: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Stage {
    pub caption: RwSignal<Caption>,
    /// Nothing is drawn yet.
    pub waits: RwSignal<bool>,
    /// The owner has seen enough.
    pub skipped: RwSignal<bool>,
    pub fades: RwSignal<bool>,
    /// Where the pointer is, from -1 to 1 each way.
    pub aim: RwSignal<[f64; 2]>,
}

impl Stage {
    pub fn new() -> Self {
        Self {
            caption: RwSignal::new(Caption::default()),
            waits: RwSignal::new(true),
            skipped: RwSignal::new(false),
            fades: RwSignal::new(false),
            aim: RwSignal::new([0.0; 2]),
        }
    }

    /// It was skipped, or taken off the page.
    fn over(&self) -> bool {
        self.skipped.try_get_untracked().unwrap_or(true)
    }
}

/// Wait this many milliseconds.
pub fn sleep(ms: i32) -> Promise {
    Promise::new(&mut |done: Function, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
        }
    })
}

/// Wait for the next picture the screen shows; its moment in milliseconds.
async fn frame() -> f64 {
    let next = Promise::new(&mut |done: Function, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.request_animation_frame(&done);
        }
    });
    JsFuture::from(next)
        .await
        .ok()
        .and_then(|at| at.as_f64())
        .unwrap_or(0.0)
}

fn caption(reel: &Reel, t: f64) -> Caption {
    let Some(w) = reel.words(t) else {
        return Caption::default();
    };
    let come = ease_out((t - w.from) / 0.8);
    let follow = ease_out((t - w.from - 0.15) / 0.85);
    Caption {
        name: w.name,
        about: w.about.clone(),
        light: w.light,
        shown: come * (1.0 - clamp((t - w.to + 0.4) / 0.4)),
        below: [come, follow].map(|v| (1.0 - v) * 24.0),
    }
}

/// Whether the device draws in time, and what to leave out when it does not.
struct Pace {
    frames: u32,
    spent: f64,
    /// The first pictures are always slow.
    warm: bool,
    grass: f64,
    sharp: f64,
}

impl Pace {
    /// A picture took `dt` seconds; whether something changed.
    fn count(&mut self, dt: f64) -> bool {
        self.frames += 1;
        self.spent += dt;
        if self.frames < 40 {
            return false;
        }
        let slow = self.warm && self.spent / f64::from(self.frames) > 0.026;
        (self.frames, self.spent, self.warm) = (0, 0.0, true);
        if !slow || self.grass <= 0.2 {
            return false;
        }
        self.grass *= 0.6;
        if self.grass < 0.5 {
            self.sharp = self.sharp.min(1.0);
        }
        true
    }
}

/// Play `story` until it is over or skipped, and fade. `still`: only its
/// last picture, for who asks for less motion.
pub async fn play(
    stage: Stage,
    host: &Element,
    canvases: [HtmlCanvasElement; 2],
    story: Story,
    film: Film,
    still: bool,
) -> Result<(), JsValue> {
    let space = || [host.client_width(), host.client_height()].map(f64::from);
    let small = space().iter().any(|v| *v < 600.0);
    let mut reel = Reel::new(story, film, &canvases[0], &canvases[1], small)?;
    let sharp = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
    let mut pace = Pace {
        frames: 0,
        spent: 0.0,
        warm: false,
        grass: 1.0,
        sharp: sharp.min(SHARPEST),
    };
    let length = reel.length();
    let hold = match film {
        Film::Full => 3.5,
        Film::Day => 1.2,
    };
    let mut t = if still { length } else { 0.0 };
    let (mut held, mut last, mut at) = (0.0, frame().await, [0.0; 2]);
    let mut drawn_at = ([0.0; 2], 0.0);
    while !stage.over() && held <= hold {
        let now = frame().await;
        let dt = ((now - last) / 1000.0).clamp(0.0, 0.1);
        last = now;
        let size = space();
        if size.contains(&0.0) {
            // Nowhere to draw: gone from the page, or not laid out.
            held += dt;
            continue;
        }
        if drawn_at != (size, pace.sharp) {
            drawn_at = (size, pace.sharp);
            for canvas in &canvases {
                canvas.set_width((size[0] * pace.sharp) as u32);
                canvas.set_height((size[1] * pace.sharp) as u32);
            }
            reel.resize(size, pace.sharp);
        }
        let plays = t < length;
        if plays {
            t = (t + dt * reel.rate(t)).min(length);
        } else {
            held += dt;
            if !still {
                reel.clock += dt;
            }
        }
        let aim = stage.aim.try_get_untracked().unwrap_or_default();
        at = std::array::from_fn(|i| lerp(at[i], aim[i], (dt * 3.0).min(1.0)));
        reel.draw(t, at);
        let caption = caption(&reel, t);
        if stage
            .caption
            .try_get_untracked()
            .is_some_and(|c| c != caption)
        {
            stage.caption.try_set(caption);
        }
        if stage.waits.try_get_untracked() == Some(true) {
            stage.waits.try_set(false);
        }
        if plays && pace.count(dt) {
            reel.thin(pace.grass);
        }
    }
    if !still {
        stage.fades.try_set(true);
        let _ = JsFuture::from(sleep(FADE)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_device_gets_less_grass_then_fewer_pixels() {
        let mut pace = Pace {
            frames: 0,
            spent: 0.0,
            warm: false,
            grass: 1.0,
            sharp: 1.75,
        };
        let run = |pace: &mut Pace, dt: f64| (0..40).filter(|_| pace.count(dt)).count();
        // The first ones are not held against it, nor is a fast device.
        assert_eq!(run(&mut pace, 0.05), 0);
        assert_eq!(run(&mut pace, 0.016), 0);
        assert_eq!(run(&mut pace, 0.05), 1);
        assert_eq!((pace.grass, pace.sharp), (0.6, 1.75));
        run(&mut pace, 0.05);
        assert_eq!(pace.sharp, 1.0);
    }
}
