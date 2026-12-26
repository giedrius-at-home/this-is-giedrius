//! "This is Giedrius": the owner's apps in one window. A home screen picks
//! Money (the finance app: this file's shell, shared state and navigation,
//! after the owner's web finance UI, personal-site `integrated-finance.tsx`)
//! My day (`day`: the calendar's day with what every app has for it), Move
//! (`moves`: gym, food and body), Learn (`learn`: the courses) or
//! Settings (`settings`: what every app shares, and what Money and Move
//! each need). `shell` is the frame they are all drawn in, `sidebar` the
//! way between them and `split` two of them side by side.

mod api;
mod browser;
mod dates;
mod day;
mod drafts;
// The whole design system is ported so screens can follow the site; not
// every screen uses every part.
#[allow(dead_code)]
mod ds;
mod format;
mod layout;
mod learn;
mod moves;
mod pages;
mod pairs;
mod plots;
mod settings;
mod shell;
mod sidebar;
mod split;
mod strip;

use leptos::ev;
use leptos::prelude::*;
use this_is_giedrius_types::report::Dashboard;

use crate::api::{Loaded, NoArgs, load};
use crate::ds::patterns::TAB_SCROLL;
use crate::ds::{Eyebrow, Heading, Icon, Lucide, Pages, SegmentedControl, cn};
use crate::layout::tabs::{Tabs, own_or_built_in, page_key};
use crate::shell::{AppFrame, header_button};

/// The seven primary sections (the site's top tabs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Transactions,
    Spending,
    Plan,
    Wishes,
    Events,
    Manage,
}

impl Tab {
    const ALL: [Self; 7] = [
        Self::Overview,
        Self::Transactions,
        Self::Spending,
        Self::Plan,
        Self::Wishes,
        Self::Events,
        Self::Manage,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Transactions => "transactions",
            Self::Spending => "spending",
            Self::Plan => "plan",
            Self::Wishes => "wishes",
            Self::Events => "events",
            Self::Manage => "manage",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpendingSection {
    PlanPatterns,
    Organise,
    History,
}

impl SpendingSection {
    const ALL: [Self; 3] = [Self::PlanPatterns, Self::Organise, Self::History];

    fn label(self) -> &'static str {
        match self {
            Self::PlanPatterns => "Habits & goals",
            Self::Organise => "Organise categories",
            Self::History => "All spending history",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManageSection {
    Banks,
    CloseMonth,
    Import,
    Status,
}

impl ManageSection {
    const ALL: [Self; 4] = [Self::Banks, Self::CloseMonth, Self::Import, Self::Status];

    fn label(self) -> &'static str {
        match self {
            Self::Banks => "Banks",
            Self::CloseMonth => "Close month",
            Self::Import => "Import",
            Self::Status => "Status",
        }
    }
}

/// Navigation and refresh state every screen can reach.
#[derive(Clone, Copy, Debug)]
pub struct AppState {
    pub tab: RwSignal<Tab>,
    pub spending: RwSignal<SpendingSection>,
    pub manage: RwSignal<ManageSection>,
    /// Bumped after every write so screens reload their data.
    pub revision: RwSignal<u32>,
    /// When the shown data was built (local `YYYY-MM-DD HH:MM`).
    pub updated: RwSignal<Option<String>>,
    pub refresh_failed: RwSignal<bool>,
    /// Some(id): an own tab is shown instead of `tab`.
    pub own_tab: RwSignal<Option<String>>,
    pub busy: RwSignal<bool>,
    /// The dashboard report every screen reads; reloaded on `revision`.
    pub report: Loaded<Dashboard>,
}

impl AppState {
    /// A fresh state on the Overview; the report starts loading.
    fn new() -> Self {
        let revision = RwSignal::new(0_u32);
        Self {
            tab: RwSignal::new(Tab::Overview),
            spending: RwSignal::new(SpendingSection::PlanPatterns),
            manage: RwSignal::new(ManageSection::Banks),
            revision,
            updated: RwSignal::new(None),
            refresh_failed: RwSignal::new(false),
            own_tab: RwSignal::new(None),
            busy: RwSignal::new(false),
            report: load("dashboard", move || {
                revision.track();
                NoArgs {}
            }),
        }
    }

    pub fn go(&self, tab: Tab) {
        self.own_tab.set(None);
        self.tab.set(tab);
    }

    pub fn go_spending(&self, section: SpendingSection) {
        self.spending.set(section);
        self.go(Tab::Spending);
    }

    pub fn go_manage(&self, section: ManageSection) {
        self.manage.set(section);
        self.go(Tab::Manage);
    }

    /// Re-read the data from disk and reload every screen.
    pub fn refresh(&self) {
        let revision = self.revision;
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let _ = api::invoke::<()>("refresh", &NoArgs {}).await;
            revision.update(|n| *n += 1);
        });
    }
}

pub fn state() -> AppState {
    expect_context::<AppState>()
}

/// The apps of "This is Giedrius".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Home,
    Day,
    Money,
    Move,
    Learn,
    Settings,
}

impl Which {
    /// The address fragment that opens it (`/#move`, as notifications link).
    fn hash(self) -> &'static str {
        match self {
            Self::Home => "",
            Self::Day => "#day",
            Self::Money => "#money",
            Self::Move => "#move",
            Self::Learn => "#learn",
            Self::Settings => "#settings",
        }
    }

    /// What the address asks for: its fragment, or else the site's name
    /// (`move.…` opens Move, `money.…` Money), or else the home screen.
    fn from_address(hash: &str, host: &str) -> Self {
        match hash {
            "#day" => Self::Day,
            "#money" => Self::Money,
            "#move" => Self::Move,
            // Learn keeps its own place after the name (`#learn/lesson/…`).
            h if h == "#learn" || h.starts_with("#learn/") => Self::Learn,
            "#settings" => Self::Settings,
            "#home" => Self::Home,
            _ if host.starts_with("move.") => Self::Move,
            _ if host.starts_with("money.") || host.starts_with("finance.") => Self::Money,
            _ => Self::Home,
        }
    }
}

/// Which app is on screen, for the sidebar and for a link into another app.
#[derive(Clone, Copy, Debug)]
struct Apps(RwSignal<Which>, sidebar::Nav);

/// Leave the app on screen for the Settings app, at the top of `section`.
pub fn open_settings(section: settings::Section) {
    match section {
        settings::Section::General => layout::menu_from_the_top(pages::manage::GENERAL_PAGE),
        settings::Section::Money => layout::menu_from_the_top(pages::manage::MONEY_PAGE),
        settings::Section::Move | settings::Section::Design => {}
    }
    expect_context::<RwSignal<settings::Section>>().set(section);
    expect_context::<Apps>().0.set(Which::Settings);
}

/// Leave the app on screen for Money, at one of its tabs.
pub fn open_money(tab: Tab) {
    // Money reads the tab it was left at when it opens (`keep_choice`).
    let at = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
    browser::session_set("money.tab", &at.to_string());
    browser::session_set("money.own-tab", "");
    switch_to(Which::Money, tab.id());
}

/// Leave the app on screen for Move, at one of its tabs.
pub fn open_move(tab: moves::Tab) {
    moves::keep_tab(tab);
    switch_to(Which::Move, tab.id());
}

/// Show `app` at its page `page`. One kept for its open panel does not read
/// the choice kept for it again, so it is also told.
fn switch_to(app: Which, page: &'static str) {
    let Apps(which, nav) = expect_context::<Apps>();
    sidebar::ask(nav, app, page);
    which.set(app);
}

/// Leave the app on screen for Learn.
pub fn open_learn() {
    expect_context::<Apps>().0.set(Which::Learn);
}

#[component]
fn App() -> impl IntoView {
    let host = browser::host_name();
    let which = RwSignal::new(Which::from_address(&browser::hash(), &host));
    let nav = sidebar::Nav::new();
    provide_context(nav);
    provide_context(Apps(which, nav));
    let settings_section = RwSignal::new(settings::Section::General);
    browser::keep_choice(
        "settings.section",
        settings_section,
        &settings::Section::ALL,
    );
    provide_context(settings_section);
    // What is typed in a field outlives a reload, until the app is closed.
    drafts::keep();
    // Back and forward, and a notification's link while the app is open.
    let on_hash = window_event_listener(ev::hashchange, {
        let host = host.clone();
        move |_| which.set(Which::from_address(&browser::hash(), &host))
    });
    on_cleanup(move || on_hash.remove());
    Effect::new(move |_| {
        let now = which.get();
        // On its own site an app is the address itself; "#home" leaves it.
        let own = Which::from_address("", &host);
        // Learn's own place in the address stays as it is.
        if now != Which::Learn || Which::from_address(&browser::hash(), "") != Which::Learn {
            browser::set_hash(match now {
                Which::Home if own != Which::Home => "#home",
                _ if now == own => "",
                _ => now.hash(),
            });
        }
        browser::set_accent(match now {
            Which::Move => "personal",
            Which::Learn => "learn",
            Which::Day => "day",
            _ => "finance",
        });
        browser::set_title(match now {
            Which::Home => "This is Giedrius",
            Which::Day => "My day · This is Giedrius",
            Which::Money => "Money · This is Giedrius",
            Which::Move => "Move · This is Giedrius",
            Which::Learn => "Learn · This is Giedrius",
            Which::Settings => "Settings · This is Giedrius",
        });
    });
    if api::in_app()
        && let Some(root) = document().document_element()
    {
        let _ = root.class_list().add_1("glass");
    }
    // An app left with a side panel open is kept, so nothing typed is lost.
    let page = move || {
        view! {
            <Pages
                shown=Signal::derive(move || which.get().hash().to_owned())
                class="h-full min-w-0"
                page=Callback::new(move |key: String| {
                    let app = Which::from_address(&key, "");
                    let own = sidebar::Nav::new();
                    provide_context(own);
                    let on_screen = ds::on_screen();
                    sidebar::show_while(own, nav, app, move || which.get() == app && on_screen());
                    match app {
                        Which::Home => view! { <Home which /> }.into_any(),
                        Which::Day => view! { <day::MyDay /> }.into_any(),
                        Which::Money => view! { <Money /> }.into_any(),
                        Which::Move => view! { <moves::Move /> }.into_any(),
                        Which::Learn => view! { <learn::Learn /> }.into_any(),
                        Which::Settings => view! { <settings::Settings /> }.into_any(),
                    }
                })
            />
        }
    };
    // The second side of a split is the app alone.
    if split::embedded() {
        split::go_to_asked_page(nav, which.get_untracked());
        pairs::report(nav, which);
        return view! { <div class="h-full min-w-0 font-sans text-fg">{page}</div> }.into_any();
    }
    provide_context(split::Split::new());
    provide_context(pairs::Pairs::new());
    view! {
        <div class="flex h-full min-w-0 flex-col font-sans text-fg sm:flex-row">
            <sidebar::Sidebar />
            <div class="flex min-h-0 min-w-0 flex-1 flex-col" data-split-main="">
                <strip::TabStrip />
                <div class="min-h-0 flex-1">{page}</div>
            </div>
            <split::SplitPane />
            <split::DropZones />
            <sidebar::PhoneBar />
        </div>
    }
    .into_any()
}

/// The home screen: one card per app.
#[component]
fn Home(which: RwSignal<Which>) -> impl IntoView {
    let card = move |to: Which, icon: Icon, name: &'static str, about: &'static str| {
        view! {
            <button
                type="button"
                class="group grid content-start gap-3 rounded-lg border border-border bg-card-strong p-6 text-left transition-colors hover:border-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                on:click=move |_| which.set(to)
            >
                <span class="flex size-10 items-center justify-center rounded-pill bg-contrast text-fg-on-contrast">
                    <Lucide icon=icon size=18 />
                </span>
                <span class="text-2xl font-semibold tracking-tight">{name}</span>
                <span class="text-sm text-fg-muted">{about}</span>
                <span class="mt-2 inline-flex items-center gap-1 text-xs font-semibold text-fg-muted group-hover:text-fg">
                    "Open" <Lucide icon=Icon::ArrowRight size=13 />
                </span>
            </button>
        }
    };
    view! {
        <div class="app-surface h-full overflow-y-auto font-sans text-fg">
            <div class="fixed inset-x-0 top-0 z-40 hidden h-10 [.glass_&]:block" data-tauri-drag-region=""></div>
            <div class="flex min-h-full items-center justify-center sm:p-6">
            <main class="sheet w-full max-w-3xl px-4 py-[calc(3rem+env(safe-area-inset-top))] text-center sm:p-12">
                <Eyebrow level=Heading::P>"This is Giedrius"</Eyebrow>
                <h1 class="mt-1.5 text-display font-semibold leading-none tracking-tight">"Your apps"</h1>
                <div class="mt-10 grid gap-4 text-left sm:grid-cols-2">
                    {card(Which::Day, Icon::CalendarDays, "My day", "Your calendar, what every app has for the day, and what you can and can't do.")}
                    {card(Which::Money, Icon::Wallet, "Money", "Spending, plans, wishes and the banks.")}
                    {card(Which::Move, Icon::Activity, "Move", "Gym, food and drink, body and the watch.")}
                    {card(Which::Learn, Icon::GraduationCap, "Learn", "Courses, labs and builds towards ML and data infrastructure.")}
                    {card(Which::Settings, Icon::Settings, "Settings", "The Mistral key, notifications and updates, and what Money and Move each need.")}
                </div>
            </main>
            </div>
        </div>
    }
}

/// The Money app.
#[component]
fn Money() -> impl IntoView {
    let app = AppState::new();
    let revision = app.revision;
    provide_context(app);
    split::read_again_on_change(revision);
    // Separate from `AppState`: a layout change never bumps `revision`.
    let layout = layout::LayoutState::load(&pages::MONEY);
    provide_context(layout);
    // A reload keeps the section on screen (until the app is closed).
    browser::keep_choice("money.tab", app.tab, &Tab::ALL);
    browser::keep_choice("money.spending", app.spending, &SpendingSection::ALL);
    browser::keep_choice("money.manage", app.manage, &ManageSection::ALL);
    Effect::new(move |_| {
        if let Some(result) = app.report.data.get() {
            app.busy.set(app.report.loading.get());
            match result {
                Ok(report) => {
                    app.updated.set(Some(report.generated_at.clone()));
                    app.refresh_failed.set(false);
                }
                Err(_) => app.refresh_failed.set(true),
            }
        }
    });
    // A scheduled bank sync wrote new transactions: reload every screen.
    let on_sync = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        revision.try_update(|n| *n += 1);
    });
    api::listen("bank-sync", &on_sync);
    // A suggestion pass stored proposals or saved categories.
    api::listen("ai-suggestions", &on_sync);
    on_sync.forget();
    // The forecast model finished a background run: reload for its forecasts.
    let on_forecast = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        revision.try_update(|n| *n += 1);
    });
    api::listen("daily-forecast", &on_forecast);
    on_forecast.forget();

    // ⌘R refreshes; the tab bar has the tabs' keys.
    let shown = ds::on_screen();
    let handle = window_event_listener(ev::keydown, move |e| {
        if shown()
            && e.key() == "r"
            && e.meta_key()
            && !(e.shift_key() || e.alt_key() || e.ctrl_key())
        {
            e.prevent_default();
            app.refresh();
        }
    });
    on_cleanup(move || handle.remove());

    view! {
        <AppFrame
            name="Money"
            title="Your money"
            note=move || view! {
                <span class="flex items-center gap-2">
                    <span
                        aria-hidden="true"
                        class=move || cn([
                            "size-1.5 shrink-0 rounded-pill",
                            if app.refresh_failed.get() { "bg-warning" } else { "bg-positive" },
                        ])
                    ></span>
                    <span>{move || app.updated.get().map(|u| format!("Updated {}", format::stamp(&u))).unwrap_or_else(|| "Loading…".into())}</span>
                </span>
            }
            actions=Box::new(move || view! {
                <button
                    type="button"
                    class=header_button()
                    disabled=move || app.busy.get()
                    aria-label=move || if app.busy.get() { "Refreshing finance report" } else { "Refresh finance report" }
                    on:click=move |_| app.refresh()
                >
                    <span class=move || if app.busy.get() { "inline-flex motion-safe:animate-spin" } else { "inline-flex" }>
                        <Lucide icon=Icon::RefreshCw size=15 />
                    </span>
                    <span class="sr-only sm:not-sr-only">{move || if app.busy.get() { "Refreshing…" } else { "Refresh" }}</span>
                </button>
            }.into_any())
        >
            <Tabs
                label="Finance sections"
                keep="money.own-tab"
                own=app.own_tab
                chosen=Signal::derive(move || app.tab.get().id().to_owned())
                on_choose=Callback::new(move |id: String| if let Some(tab) = Tab::from_id(&id) { app.go(tab) })
                page_of=Callback::new(move |id: String| {
                    tab_page(&id, app.spending.get_untracked(), app.manage.get_untracked())
                })
            />
            <div role="tabpanel" class="page-stack mt-0 min-w-0">
                <Pages
                    shown=Signal::derive(move || page_key(app.own_tab.get(), app.tab.get().id()))
                    page=Callback::new(|key: String| own_or_built_in(key, |id| match Tab::from_id(id) {
                        Some(tab) => match tab {
                            Tab::Overview => pages::overview::Overview().into_any(),
                            Tab::Transactions => pages::transactions::Transactions().into_any(),
                            Tab::Spending => view! { <SpendingTabs /> }.into_any(),
                            Tab::Plan => pages::plan::Plan().into_any(),
                            Tab::Wishes => pages::wishes::Wishes().into_any(),
                            Tab::Events => pages::events::Events().into_any(),
                            Tab::Manage => view! { <ManageTabs /> }.into_any(),
                        },
                        None => ().into_any(),
                    }))
                />
            </div>
            {(!split::embedded()).then(|| view! { <pages::brief_popup::BriefPopup /> })}
        </AppFrame>
    }
}

#[component]
fn SpendingTabs() -> impl IntoView {
    let app = state();
    view! {
        <div class=TAB_SCROLL>
            <SegmentedControl
                label="Spending workspace"
                class="w-max"
                value=Signal::derive(move || app.spending.get().label().to_owned())
                on_change=Callback::new(move |v: String| {
                    if let Some(s) = SpendingSection::ALL.into_iter().find(|s| s.label() == v) {
                        app.spending.set(s);
                    }
                })
                items=SpendingSection::ALL.iter().map(|s| (s.label().to_owned(), s.label().to_owned())).collect()
            />
        </div>
        <Pages
            shown=Signal::derive(move || app.spending.get().label().to_owned())
            page=Callback::new(|label: String| match SpendingSection::ALL.into_iter().find(|s| s.label() == label) {
                Some(SpendingSection::PlanPatterns) => pages::spending::PlanPatterns().into_any(),
                Some(SpendingSection::Organise) => pages::spending::Organise().into_any(),
                Some(SpendingSection::History) => pages::spending::History().into_any(),
                None => ().into_any(),
            })
        />
    }
}

#[component]
fn ManageTabs() -> impl IntoView {
    let app = state();
    view! {
        <div class=TAB_SCROLL>
            <SegmentedControl
                label="Manage finance"
                class="w-max"
                value=Signal::derive(move || app.manage.get().label().to_owned())
                on_change=Callback::new(move |v: String| {
                    if let Some(s) = ManageSection::ALL.into_iter().find(|s| s.label() == v) {
                        app.manage.set(s);
                    }
                })
                items=ManageSection::ALL.iter().map(|s| (s.label().to_owned(), s.label().to_owned())).collect()
            />
        </div>
        <Pages
            shown=Signal::derive(move || app.manage.get().label().to_owned())
            page=Callback::new(|label: String| match ManageSection::ALL.into_iter().find(|s| s.label() == label) {
                Some(ManageSection::Banks) => pages::manage::Banks().into_any(),
                Some(ManageSection::CloseMonth) => pages::manage::CloseMonth().into_any(),
                Some(ManageSection::Import) => pages::manage::Import().into_any(),
                Some(ManageSection::Status) => pages::manage::Status().into_any(),
                None => ().into_any(),
            })
        />
    }
}

/// The page tab `id` shows: for Spending and Manage the selected sub-section.
pub fn tab_page(id: &str, spending: SpendingSection, manage: ManageSection) -> String {
    let page = match id {
        "spending" => match spending {
            SpendingSection::PlanPatterns => "spending.habits",
            SpendingSection::Organise => "spending.organise",
            SpendingSection::History => "spending.history",
        },
        "manage" => match manage {
            ManageSection::Banks => "manage.banks",
            ManageSection::CloseMonth => "manage.close",
            ManageSection::Import => "manage.import",
            ManageSection::Status => "manage.status",
        },
        _ => id,
    };
    page.into()
}

fn main() {
    console_error_panic_hook::set_once();
    api::keep_details_open();
    api::watch_connection();
    leptos::mount::mount_to_body(App);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_dropped_on_a_tab_goes_to_the_page_it_shows() {
        let (s, m) = (SpendingSection::History, ManageSection::CloseMonth);
        assert_eq!(tab_page("spending", s, m), "spending.history");
        assert_eq!(tab_page("manage", s, m), "manage.close");
        assert_eq!(tab_page("plan", s, m), "plan");
        assert_eq!(tab_page("own-2", s, m), "own-2");
    }

    #[test]
    fn tab_ids_round_trip() {
        for t in Tab::ALL {
            assert_eq!(Tab::from_id(t.id()), Some(t));
        }
        assert_eq!(Tab::from_id("own-1"), None);
    }

    #[test]
    fn the_tabs_are_the_ones_the_layout_knows() {
        let ids = Tab::ALL.map(Tab::id);
        assert!(pages::MONEY.tabs.iter().map(|(id, _)| *id).eq(ids));
        assert_eq!(pages::MONEY.keep, Tab::Manage.id());
    }
}
