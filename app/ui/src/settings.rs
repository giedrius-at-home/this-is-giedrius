//! Settings: the one place where everything is set up, whichever app it is
//! for, sorted by what it is (banks, keys, AI, …) and not by app. It is not
//! an app itself: the button in every app's header opens it, and its own
//! goes back to that app.

use leptos::prelude::*;

use crate::browser;
use crate::ds::patterns::TAB_SCROLL;
use crate::ds::{HeaderButton, Icon, Pages, SegmentedControl, Skeleton, TextLink};
use crate::layout::{self, LayoutState, PageView, PanelDef};
use crate::pages::{self, closure, manage};
use crate::shell::{AppFrame, AppTabs};
use crate::{AppState, Apps, Which, sidebar};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Banks,
    Keys,
    Ai,
    Notifications,
    Connections,
    Money,
    App,
    Design,
}

impl Section {
    const ALL: [Self; 8] = [
        Self::Banks,
        Self::Keys,
        Self::Ai,
        Self::Notifications,
        Self::Connections,
        Self::Money,
        Self::App,
        Self::Design,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Banks => "Banks",
            Self::Keys => "Keys",
            Self::Ai => "AI",
            Self::Notifications => "Notifications",
            Self::Connections => "Connections",
            Self::Money => "Money",
            Self::App => "App",
            Self::Design => "Design system",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Banks => Icon::Landmark,
            Self::Keys => Icon::KeyRound,
            Self::Ai => Icon::Sparkles,
            Self::Notifications => Icon::Bell,
            Self::Connections => Icon::Link2,
            Self::Money => Icon::Wallet,
            Self::App => Icon::SlidersHorizontal,
            Self::Design => Icon::Palette,
        }
    }

    fn named(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.label() == label)
    }

    /// The page its panels are on; none for the sections drawn their own way.
    fn page(self) -> Option<&'static str> {
        match self {
            Self::Banks | Self::Design => None,
            Self::Keys => Some(manage::KEYS),
            Self::Ai => Some(manage::AI),
            Self::Notifications => Some(manage::NOTIFICATIONS),
            Self::Connections => Some(manage::CONNECTIONS),
            Self::Money => Some(manage::MONEY),
            Self::App => Some(manage::APP),
        }
    }
}

/// The pages of Banks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BanksPage {
    Banks,
    CloseMonth,
    Import,
    Status,
}

impl BanksPage {
    const ALL: [Self; 4] = [Self::Banks, Self::CloseMonth, Self::Import, Self::Status];

    fn label(self) -> &'static str {
        match self {
            Self::Banks => "Banks",
            Self::CloseMonth => "Close month",
            Self::Import => "Import",
            Self::Status => "Status",
        }
    }

    fn named(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.label() == label)
    }
}

/// Where Settings is, and what outlives it.
#[derive(Clone, Copy)]
struct Place {
    section: RwSignal<Section>,
    banks: RwSignal<BanksPage>,
    /// The app it was opened from, to go back to.
    from: RwSignal<Which>,
    /// Bumped when something of Money's was written here.
    written: RwSignal<u32>,
}

/// Where the app to go back to is kept across a reload.
const FROM: &str = "settings.from";

/// Set up once, over every app.
pub fn provide(which: RwSignal<Which>) {
    let place = Place {
        section: RwSignal::new(Section::Banks),
        banks: RwSignal::new(BanksPage::Banks),
        from: RwSignal::new(Which::from_address(&browser::session_get(FROM), "")),
        written: RwSignal::new(0),
    };
    browser::keep_choice("settings.section", place.section, &Section::ALL);
    browser::keep_choice("settings.banks", place.banks, &BanksPage::ALL);
    Effect::new(move |_| {
        let now = which.get();
        if now != Which::Settings {
            place.from.set(now);
            browser::session_set(FROM, now.hash());
        }
    });
    provide_context(place);
}

/// Every panel of Settings, in section order.
pub fn panels() -> impl Iterator<Item = &'static PanelDef> {
    manage::banks_panels().chain(manage::PANELS)
}

/// Read again (by bumping `revision`) what was written in Settings: an app
/// left with a side panel open is still there on the way back.
pub fn read_again_on_write(revision: RwSignal<u32>) {
    let written = expect_context::<Place>().written;
    Effect::new(move |first: Option<()>| {
        written.track();
        if first.is_some() {
            revision.update(|n| *n += 1);
        }
    });
}

/// Leave the app on screen for Settings, at the top of `section`.
pub fn open_settings(section: Section) {
    open_settings_at(section, "");
}

/// Leave the app on screen for Settings, at the panel `panel` of `section`.
pub fn open_settings_at(section: Section, panel: &str) {
    if let Some(page) = section.page() {
        layout::menu_at(page, panel);
    }
    expect_context::<Place>().section.set(section);
    expect_context::<Apps>().0.set(Which::Settings);
}

/// Leave the app on screen for Settings → Banks, at one of its pages.
pub fn open_banks(page: BanksPage) {
    expect_context::<Place>().banks.set(page);
    open_settings(Section::Banks);
}

/// A link in a sentence to a section of Settings.
#[component]
pub fn SettingsLink(
    to: Section,
    /// The panel of `to` it opens at; its first without one.
    #[prop(default = "")]
    panel: &'static str,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    view! {
        <TextLink class=class on_click=Callback::new(move |()| open_settings_at(to, panel))>
            {children()}
        </TextLink>
    }
}

/// The button that opens Settings, in every app's header on a phone (from
/// `sm` the rail has it); in Settings, the one that goes back to the app.
#[component]
pub fn SettingsButton() -> impl IntoView {
    let which = expect_context::<Apps>().0;
    let from = expect_context::<Place>().from;
    // An app kept behind Settings keeps its own button.
    let inside = use_context::<Inside>().is_some();
    let label = move || match (inside, from.get()) {
        (false, _) => "Settings".to_owned(),
        (true, Which::Home) => "Back to all apps".to_owned(),
        (true, app) => format!("Back to {}", sidebar::name_of(app)),
    };
    view! {
        <div class=if inside { "contents" } else { "contents sm:hidden" }>
        <HeaderButton
            icon=if inside { Icon::ArrowLeft } else { Icon::Settings }
            text=Signal::derive(label)
            on_click=Callback::new(move |()| which.set(if inside { from.get_untracked() } else { Which::Settings }))
        />
        </div>
    }
}

/// In context on Settings' own screens.
#[derive(Clone, Copy)]
struct Inside;

/// Header, the sections and the chosen one.
#[component]
pub fn Settings() -> impl IntoView {
    provide_context(Inside);
    let Place {
        section, written, ..
    } = expect_context::<Place>();
    // Money's panels read its state and its saved layout (their folds).
    let app = AppState::new();
    provide_context(app);
    app.follow();
    Effect::new(move |first: Option<()>| {
        app.revision.track();
        if first.is_some() {
            written.update(|n| *n += 1);
        }
    });
    provide_context(LayoutState::load(&pages::MONEY));
    sidebar::list_named(
        &Section::ALL,
        |s| (s.icon(), s.label()),
        move || section.get(),
        move |s| section.set(s),
    );
    view! {
        <AppFrame name="This is Giedrius" title="Settings" note=|| "Everything that is set up, for every app.">
            <AppTabs
                label="Settings"
                tabs=Section::ALL.iter().map(|s| (s.icon(), s.label().to_owned())).collect()
                chosen=Signal::derive(move || Section::ALL.iter().position(|s| *s == section.get()).unwrap_or(0))
                on_choose=Callback::new(move |i: usize| {
                    if let Some(s) = Section::ALL.get(i) {
                        section.set(*s);
                    }
                })
            />
            <div class="page-stack mt-0 min-w-0">
                <Pages
                    shown=Signal::derive(move || section.get().label().to_owned())
                    page=Callback::new(|label: String| Section::named(&label).map(section_view).into_any())
                />
            </div>
        </AppFrame>
    }
}

fn section_view(section: Section) -> AnyView {
    let app = crate::state();
    match (section, section.page()) {
        (Section::Banks, _) => view! { <Banks /> }.into_any(),
        (Section::Money, Some(page)) => {
            // The preferences list the report's categories, so they wait for it.
            let report_read = Memo::new(move |_| app.report.data.with(Option::is_some));
            (move || {
                if report_read.get() {
                    view! { <manage::WorkspacePage page /> }.into_any()
                } else {
                    view! { <Skeleton class="h-56 rounded-xl" /> }.into_any()
                }
            })
            .into_any()
        }
        (Section::App, Some(page)) => view! { <manage::WorkspacePage page /> }.into_any(),
        (_, Some(page)) => {
            view! { <PageView tab="manage" tab_name="Settings" page=page menu=true /> }.into_any()
        }
        (_, None) => view! { <pages::design::DesignSystem /> }.into_any(),
    }
}

/// The banks themselves, and what is done with what they send.
#[component]
fn Banks() -> impl IntoView {
    let chosen = expect_context::<Place>().banks;
    view! {
        <div class=TAB_SCROLL>
            <SegmentedControl
                label="Banks"
                class="w-max"
                value=Signal::derive(move || chosen.get().label().to_owned())
                on_change=Callback::new(move |v: String| {
                    if let Some(p) = BanksPage::named(&v) {
                        chosen.set(p);
                    }
                })
                items=BanksPage::ALL.iter().map(|p| (p.label().to_owned(), p.label().to_owned())).collect()
            />
        </div>
        <Pages
            shown=Signal::derive(move || chosen.get().label().to_owned())
            page=Callback::new(|label: String| match BanksPage::named(&label) {
                Some(BanksPage::Banks) => manage::Banks().into_any(),
                Some(BanksPage::CloseMonth) => closure::MonthClosure().into_any(),
                Some(BanksPage::Import) => manage::Import().into_any(),
                Some(BanksPage::Status) => manage::Status().into_any(),
                None => ().into_any(),
            })
        />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_is_found_by_its_name_and_has_something_on_it() {
        for s in Section::ALL {
            assert_eq!(Section::named(s.label()), Some(s));
            if let Some(page) = s.page() {
                assert!(panels().any(|p| p.page == page), "{page} is empty");
            }
        }
        for p in BanksPage::ALL {
            assert_eq!(BanksPage::named(p.label()), Some(p));
        }
    }
}
