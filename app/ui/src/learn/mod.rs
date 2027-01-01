//! Learn: the owner's courses towards ML and data infrastructure. The
//! fourth app of "This is Giedrius": a map of the curriculum, each
//! course's lessons (text, figures to play with, questions), its build,
//! the review of questions as they come due, and the tutor (the day's
//! route and the gaps on the map, a panel in a lesson and a build).
//!
//! The words come from the server (`learn_…` commands); the figures are
//! `learn-content`'s, run here in the browser.

mod build;
mod course;
mod figure;
mod home;
mod lesson;
mod question;
mod review;
mod rich;
mod tutor;

use leptos::ev;
use leptos::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::browser;
use crate::dates::day_label;
use crate::ds::{Button, Icon, Lucide, Size, Variant, cn};
use crate::shell::{AppFrame, AppTabs, ServerOnly};
use crate::sidebar;

/// Where in Learn the owner is. It is also the end of the address, so
/// back and forward work and a lesson can be linked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Map,
    Course(String),
    Lesson(String),
    Build(String),
    Review,
}

/// A page that is read from top to bottom sits in one centred column,
/// narrow enough for a line of text to be followed.
const READING_COLUMN: &str = "mx-auto w-full max-w-3xl";

impl Place {
    /// Whether this page is read from top to bottom (a lesson, a build's
    /// brief) and not looked over (the map, a course's list).
    fn is_read(&self) -> bool {
        matches!(self, Self::Lesson(_) | Self::Build(_))
    }

    fn hash(&self) -> String {
        match self {
            Self::Map => "#learn".to_owned(),
            Self::Course(id) => format!("#learn/course/{id}"),
            Self::Lesson(id) => format!("#learn/lesson/{id}"),
            Self::Build(id) => format!("#learn/build/{id}"),
            Self::Review => "#learn/review".to_owned(),
        }
    }

    fn from_hash(hash: &str) -> Self {
        let rest = hash.strip_prefix("#learn").unwrap_or("");
        let mut parts = rest.trim_matches('/').splitn(2, '/');
        match (parts.next(), parts.next()) {
            (Some("course"), Some(id)) if !id.is_empty() => Self::Course(id.to_owned()),
            (Some("lesson"), Some(id)) if !id.is_empty() => Self::Lesson(id.to_owned()),
            (Some("build"), Some(id)) if !id.is_empty() => Self::Build(id.to_owned()),
            (Some("review"), None) => Self::Review,
            _ => Self::Map,
        }
    }
}

/// What every Learn screen can reach.
#[derive(Clone, Copy, Debug)]
pub struct LearnState {
    pub place: RwSignal<Place>,
    /// Bumped after every write so screens reload their data.
    pub revision: RwSignal<u32>,
    /// Today on this device.
    pub today: StoredValue<String>,
    /// Set when the owner asks for a lesson's practice from the gaps: the
    /// lesson's page then scrolls to it, once.
    pub to_practice: StoredValue<bool>,
}

impl LearnState {
    /// Go to `place`, from the top of its page.
    pub fn go(&self, place: Place) {
        browser::set_hash(&place.hash());
        self.place.set(place);
        browser::scroll_to_top();
    }

    pub fn today(&self) -> String {
        self.today.get_value()
    }
}

pub fn state() -> LearnState {
    expect_context::<LearnState>()
}

/// Run a write; every screen reloads after it.
pub fn send<T: DeserializeOwned + 'static>(
    cmd: &'static str,
    args: impl Serialize + 'static,
    error: RwSignal<Option<String>>,
    done: impl FnOnce(T) + 'static,
) {
    crate::api::send(cmd, args, state().revision, error, done);
}

/// Shown when Learn's commands do not answer.
#[component]
pub fn Unavailable(why: String) -> impl IntoView {
    view! { <ServerOnly app="Learn" why /> }
}

/// The way back up from a page inside Learn.
#[component]
pub fn Back(to: Place, #[prop(into)] label: String) -> impl IntoView {
    let app = state();
    view! {
        <div>
            <Button
                variant=Variant::Ghost
                size=Size::Sm
                class="-ml-3"
                on_click=Callback::new(move |_| app.go(to.clone()))
            >
                <Lucide icon=Icon::ArrowLeft size=14 />
                {label}
            </Button>
        </div>
    }
}

/// The Learn app: header, tabs and the chosen page.
#[component]
pub fn Learn() -> impl IntoView {
    let app = LearnState {
        place: RwSignal::new(Place::from_hash(&browser::hash())),
        revision: RwSignal::new(0),
        today: StoredValue::new(browser::local_today()),
        to_practice: StoredValue::new(false),
    };
    provide_context(app);
    crate::split::read_again_on_change(app.revision);
    // Back and forward inside Learn.
    let on_hash = window_event_listener(ev::hashchange, move |_| {
        let hash = browser::hash();
        if hash.starts_with("#learn") {
            app.place.set(Place::from_hash(&hash));
        }
    });
    on_cleanup(move || on_hash.remove());
    let chosen = Signal::derive(move || usize::from(app.place.get() == Place::Review));
    // Inside a course no page of the list is the one on screen.
    sidebar::list_pages(
        move || {
            let now = app.place.get();
            [
                (Icon::Map, "Map", Place::Map),
                (Icon::Repeat, "Review", Place::Review),
            ]
            .into_iter()
            .map(|(icon, name, place)| sidebar::PageLink {
                id: name.into(),
                name: name.into(),
                icon,
                on: now == place,
            })
            .collect()
        },
        move |id| {
            app.go(if id == "Review" {
                Place::Review
            } else {
                Place::Map
            });
        },
    );
    // A lesson is read without the tab bar over it.
    let in_lesson = move || matches!(app.place.get(), Place::Lesson(_));
    view! {
        <AppFrame name="Learn" title="Your road" note=move || day_label(&app.today())>
            <Show when=move || !in_lesson()>
                <AppTabs
                    label="Learn sections"
                    tabs=vec![(Icon::LayoutDashboard, "Map".to_owned()), (Icon::RefreshCw, "Review".to_owned())]
                    chosen
                    on_choose=Callback::new(move |i: usize| {
                        app.go(if i == 1 { Place::Review } else { Place::Map });
                    })
                />
            </Show>
            <div class=move || {
                let column = if app.place.with(Place::is_read) { READING_COLUMN } else { "" };
                cn(["page-stack mt-0 min-w-0", column])
            }>
                {move || match app.place.get() {
                    Place::Map => view! { <home::Map /> }.into_any(),
                    Place::Course(id) => view! { <course::CoursePage id /> }.into_any(),
                    Place::Lesson(id) => view! { <lesson::LessonPage id /> }.into_any(),
                    Place::Build(id) => view! { <build::BuildPage id /> }.into_any(),
                    Place::Review => view! { <review::ReviewPage /> }.into_any(),
                }}
            </div>
        </AppFrame>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_its_address() {
        for place in [
            Place::Map,
            Place::Course("bits".into()),
            Place::Lesson("bits.binary".into()),
            Place::Build("riscv".into()),
            Place::Review,
        ] {
            assert_eq!(Place::from_hash(&place.hash()), place);
        }
        assert_eq!(Place::from_hash("#learn/"), Place::Map);
        assert_eq!(Place::from_hash("#learn/lesson/"), Place::Map);
        assert_eq!(Place::from_hash("#learn/nothing/here"), Place::Map);
    }
}
