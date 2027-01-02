//! The opening: a film of the owner's own year that plays over the app when
//! it opens or reloads, all of it the first time on a device and a few
//! seconds of it after that. `story` says what it is made of; `reel` is the
//! film, on the `land` and the `scene` made of it; `player` plays it. It is
//! drawn with WebGL 2 (`gl`), with the shaders beside it.

mod gl;
mod land;
mod maths;
mod panel;
mod pen;
mod player;
mod reel;
mod scene;
mod story;

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Promise, Reflect};
use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use this_is_giedrius_types::plot::{Axis, Chart, Period, PlotSpec};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise};

pub use panel::OpeningCard;

use crate::ds::{Button, Size, Variant};
use crate::{api, browser};
use player::Stage;
use story::Read;

/// The device asks for less motion.
fn calm() -> bool {
    window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// The device's time zone, as `Europe/Amsterdam`; empty when it is not told.
fn time_zone() -> String {
    let format = js_sys::Intl::DateTimeFormat::new(&Array::new(), &js_sys::Object::new());
    Reflect::get(&format.resolved_options(), &"timeZone".into())
        .ok()
        .and_then(|zone| zone.as_string())
        .unwrap_or_default()
}

/// Kept on the device: when it plays, as [`Plays::kept`].
const PLAYS: &str = "opening";
/// Kept on the device: the day it last played.
const DAY: &str = "opening.day";
/// Kept on the device: `yes` once the whole film has played.
const SEEN: &str = "opening.seen";
/// Kept on the device: the town the weather is for; empty for the one the
/// device's time zone is named after.
const PLACE: &str = "weather.place";

/// How long the figures are waited for, in milliseconds: what is not there
/// by then is left out.
const PATIENCE: i32 = 6000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Film {
    /// All of it: every app, and what comes.
    Full,
    /// Only the signature and today.
    Day,
}

/// Which film is on, over every screen.
#[derive(Clone, Copy)]
pub struct Theatre(RwSignal<Option<Film>>);

/// When the film plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plays {
    /// Whenever the app opens or reloads, whichever app is on screen.
    Always,
    /// The first time in a day that it opens on the home screen.
    Daily,
    Never,
}

impl Plays {
    const ALL: [Self; 3] = [Self::Always, Self::Daily, Self::Never];

    fn label(self) -> &'static str {
        match self {
            Self::Always => "Every time",
            Self::Daily => "Once a day",
            Self::Never => "Never",
        }
    }

    /// As it is kept on the device; nothing kept is every time.
    fn kept(self) -> &'static str {
        match self {
            Self::Always => "",
            Self::Daily => "day",
            Self::Never => "off",
        }
    }

    fn from_kept(kept: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.kept() == kept)
            .unwrap_or(Self::Always)
    }
}

/// The film for an app that opens on `today`, on its home screen or not;
/// none when it is not its time.
fn film_for(plays: Plays, home: bool, last: &str, seen: bool, today: &str) -> Option<Film> {
    let now = match plays {
        Plays::Always => true,
        Plays::Daily => home && last != today,
        Plays::Never => false,
    };
    now.then_some(if seen { Film::Day } else { Film::Full })
}

/// Set up once, over every app. `home`: the app opens on the home screen;
/// `alone`: it is not the second side of a split, which has no film.
pub fn provide(home: bool, alone: bool) -> Theatre {
    let today = browser::local_today();
    let film = film_for(
        Plays::from_kept(&browser::remembered(PLAYS)),
        home,
        &browser::remembered(DAY),
        !browser::remembered(SEEN).is_empty(),
        &today,
    )
    .filter(|_| alone && !calm());
    if film.is_some() {
        browser::remember(DAY, &today);
    }
    if film == Some(Film::Full) {
        browser::remember(SEEN, "yes");
    }
    let theatre = Theatre(RwSignal::new(film));
    provide_context(theatre);
    theatre
}

/// Ask for the weather where this device is, or at the place set.
fn weather_ask() -> serde_json::Value {
    json!({ "place": browser::remembered(PLACE), "zone": time_zone() })
}

/// Read `cmd` and keep the answer with `put`; what cannot be read is left
/// out.
fn ask<T: DeserializeOwned + 'static>(
    found: &Rc<RefCell<Read>>,
    cmd: &'static str,
    args: impl Serialize + 'static,
    put: fn(&mut Read, T),
) -> Promise {
    let found = found.clone();
    future_to_promise(async move {
        if let Ok(answer) = api::read::<T>(cmd, &args).await {
            put(&mut found.borrow_mut(), answer);
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// What the film is made of, read side by side, and its letters; after
/// [`PATIENCE`] with what there is by then.
async fn read(today: &str) -> Read {
    let spent = PlotSpec {
        by: Axis::Day,
        chart: Chart::Table,
        period: Period::Between {
            from: story::spent_from(today),
            to: today.to_owned(),
        },
        ..PlotSpec::default()
    };
    let days = json!({
        "from": crate::dates::shift_day(today, -story::BEHIND),
        "to": crate::dates::shift_day(today, story::AHEAD),
    });
    let found = Rc::new(RefCell::new(Read::default()));
    let f = &found;
    let all = Array::new();
    all.push(&ask(f, "calendar_entries", days, |r, v| {
        r.entries = Some(v)
    }));
    let spec = json!({ "spec": spent });
    all.push(&ask(f, "plot_query", spec, |r, v| r.spent = Some(v)));
    let day = json!({ "date": today });
    all.push(&ask(f, "move_watch", day, |r, v: move_types::Watch| {
        r.watch = Some(v.days);
    }));
    all.push(&ask(f, "move_workouts", json!({}), |r, v| {
        r.workouts = Some(v);
    }));
    let day = json!({ "today": today });
    all.push(&ask(f, "learn_home", day, |r, v| r.learn = Some(v)));
    all.push(&ask(f, "calendar_weather", weather_ask(), |r, v| {
        r.weather = Some(v);
    }));
    // A canvas does not wait for a font as a page does.
    for weight in [300, 400, 700] {
        let fonts = document().fonts();
        all.push(&fonts.load(&format!("{weight} 20px \"Alegreya Sans\"")));
    }
    let first = Array::of2(&Promise::all(&all), &player::sleep(PATIENCE));
    let _ = JsFuture::from(Promise::race(&first)).await;
    found.take()
}

/// Read, then play; whatever goes wrong, the app is there underneath.
async fn show(
    stage: Stage,
    host: &web_sys::Element,
    canvases: [web_sys::HtmlCanvasElement; 2],
    film: Film,
) -> Result<(), JsValue> {
    let today = browser::local_today();
    let read = read(&today).await;
    // Closed while it was reading.
    if read.is_empty() || stage.skipped.try_get_untracked() != Some(false) {
        return Ok(());
    }
    let story = story::tell(&read, &today);
    player::play(stage, host, canvases, story, film, calm()).await
}

/// The film that is on, over the whole window; nothing when none is.
#[component]
pub fn Opening() -> impl IntoView {
    let Theatre(on) = expect_context::<Theatre>();
    move || on.get().map(|film| view! { <Screen film on /> })
}

#[component]
fn Screen(film: Film, on: RwSignal<Option<Film>>) -> impl IntoView {
    let host = NodeRef::<html::Div>::new();
    let (land, marks) = (
        NodeRef::<html::Canvas>::new(),
        NodeRef::<html::Canvas>::new(),
    );
    let skip_button = NodeRef::<html::Button>::new();
    let stage = Stage::new();
    Effect::new(move |_| {
        let (Some(host), Some(land), Some(marks)) = (host.get(), land.get(), marks.get()) else {
            return;
        };
        if let Some(button) = skip_button.get_untracked() {
            let _ = button.focus();
        }
        spawn_local(async move {
            if let Err(why) = show(stage, &host, [land, marks], film).await {
                web_sys::console::warn_2(&"The opening did not play.".into(), &why);
            }
            on.try_set(None);
        });
    });
    // A film that plays fades first; one that still loads just goes.
    let skip = move || {
        stage.skipped.set(true);
        if stage.waits.get_untracked() {
            on.set(None);
        }
    };
    let keys = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" {
            skip();
        }
    });
    on_cleanup(move || keys.remove());
    let point = move |e: ev::PointerEvent| {
        let part = |at: i32, of: Result<JsValue, JsValue>| {
            let of = of.ok().and_then(|v| v.as_f64()).unwrap_or(1.0);
            f64::from(at) / of * 2.0 - 1.0
        };
        stage.aim.set([
            part(e.client_x(), window().inner_width()),
            part(e.client_y(), window().inner_height()),
        ]);
    };
    let caption = stage.caption;
    let name = Memo::new(move |_| caption.with(|c| c.name));
    let about = Memo::new(move |_| caption.with(|c| c.about.clone()));
    let below = move |line: usize| caption.with(|c| format!("translateY({:.1}px)", c.below[line]));
    view! {
        <div
            node_ref=host
            class="opening"
            class:opening-gone=stage.fades
            role="dialog"
            aria-modal="true"
            aria-label="Opening"
            on:pointermove=point
        >
            <canvas node_ref=land></canvas>
            <canvas node_ref=marks></canvas>
            <div
                class="opening-words"
                class:opening-light=move || caption.with(|c| c.light)
                style:opacity=move || caption.with(|c| format!("{:.3}", c.shown))
            >
                <h2 style:transform=move || below(0)>{name}</h2>
                <p style:transform=move || below(1)>{about}</p>
            </div>
            {move || {
                stage
                    .waits
                    .get()
                    .then(|| {
                        view! {
                            <div class="opening-wait">
                                <svg viewBox="-105 -112 210 232" aria-hidden="true">
                                    <path d=pen::mark() fill="currentColor" />
                                </svg>
                            </div>
                        }
                    })
            }}
            <div class="opening-drag" data-tauri-drag-region=""></div>
            <div class="opening-skip">
                <Button
                    node_ref=skip_button
                    variant=Variant::Secondary
                    size=Size::Lg
                    on_click=Callback::new(move |_| skip())
                >
                    "Skip"
                </Button>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-10";

    #[test]
    fn every_time_plays_on_any_screen_the_whole_film_first() {
        let on = |home, last, seen| film_for(Plays::Always, home, last, seen, TODAY);
        assert_eq!(on(false, "", false), Some(Film::Full));
        assert_eq!(on(true, TODAY, true), Some(Film::Day));
        assert_eq!(on(false, TODAY, true), Some(Film::Day));
    }

    #[test]
    fn once_a_day_plays_on_the_home_screen_only() {
        let on = |home, last, seen| film_for(Plays::Daily, home, last, seen, TODAY);
        assert_eq!(on(true, "", false), Some(Film::Full));
        assert_eq!(on(true, TODAY, true), None);
        assert_eq!(on(true, "2026-12-09", true), Some(Film::Day));
        assert_eq!(on(false, "2026-12-09", true), None);
    }

    #[test]
    fn never_stays_off_and_nothing_kept_is_every_time() {
        assert_eq!(film_for(Plays::Never, true, "", false, TODAY), None);
        assert_eq!(Plays::from_kept("off"), Plays::Never);
        assert_eq!(Plays::from_kept(""), Plays::Always);
        for p in Plays::ALL {
            assert_eq!(Plays::from_kept(p.kept()), p);
        }
    }
}
