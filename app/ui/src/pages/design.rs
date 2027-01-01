//! Settings → Design system: every shared piece of the app, drawn by the
//! same components and classes the screens use, so a change in `ds` shows
//! here and everywhere at once. Nothing on this page saves anything.

use leptos::prelude::*;
use rust_decimal::Decimal;
use this_is_giedrius_types::report::Currency;
use this_is_giedrius_types::ui::Place;

use crate::ds::charts::{
    BarChart, BarTone, BudgetBar, DataTable, Donut, Fmt, Heatmap, LineChart, ProgressBar, Ranked,
    Scatter, Series, Slice, fmt, series_color,
};
use crate::ds::patterns::{
    ACTIONS, CARD_GRID, CHIP, CHIP_OFF, CHIP_ON, CHIPS, Disclosure, DisclosureKind, ERROR,
    ERROR_LINE, FIELD_ROW, HINT, MUTED, SECTION_GRID, STACK, SWITCH_FIELD, TAB_SCROLL,
    WARNING_LINE,
};
use crate::ds::{
    Alert, BOARD, BOARD_CARD, Badge, Block, Board, BoardArea, BoardColumn, Button, Card,
    CardDescription, CardHeader, CardTitle, CardTone, Checkbox, ChoiceChip, Confirm, EditBar,
    EmptyState, ExternalLink, Eyebrow, Facts, FactsRow, Field, GoButton, HeaderButton, Heading,
    Help, Icon, Input, Lucide, METRIC_STRIP, Metric, Money, MonthSwitcher, MultiSelect, PanelFrame,
    Popup, RailButton, RailMenu, SUGGESTION_GRID, SWITCHER, SecretField, SegmentedControl, Select,
    SidePanel, Size, Skeleton, Slider, Spinner, Stat, StepState, Suggestion, Switch,
    TABLE_CONTAINER, TABS_LIST, TABS_TRIGGER, TCELL, TCELL_NUM, TEXT_AREA, TH, TH_NUM, TROW, Table,
    TextLink, Tone, Variant, cn, step_class,
};

const PARTS: [&str; 8] = [
    "Principles",
    "Foundations",
    "Actions",
    "Inputs",
    "Overlays",
    "Feedback",
    "Data",
    "Charts",
];

#[component]
pub fn DesignSystem() -> impl IntoView {
    let part = RwSignal::new(PARTS[0].to_owned());
    view! {
        <div class=TAB_SCROLL>
            <SegmentedControl
                label="Design system part"
                class="w-max"
                small=true
                value=part.into()
                on_change=Callback::new(move |v: String| part.set(v))
                items=PARTS.iter().map(|p| ((*p).to_owned(), (*p).to_owned())).collect()
            />
        </div>
        <div class="page-stack min-w-0">
            {move || match part.get().as_str() {
                "Foundations" => view! { <Foundations /> }.into_any(),
                "Actions" => view! { <Actions /> }.into_any(),
                "Inputs" => view! { <Inputs /> }.into_any(),
                "Overlays" => view! { <Overlays /> }.into_any(),
                "Feedback" => view! { <Feedback /> }.into_any(),
                "Data" => view! { <Data /> }.into_any(),
                "Charts" => view! { <Charts /> }.into_any(),
                _ => view! { <Principles /> }.into_any(),
            }}
        </div>
    }
}

/// One group of the gallery: its name, a line on when to use it, the pieces.
#[component]
fn Group(
    #[prop(into)] title: String,
    #[prop(optional, into)] about: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>{title}</CardTitle>
                    {about.map(|a| view! { <CardDescription>{a}</CardDescription> })}
                </div>
            </CardHeader>
            <div class=STACK>{children()}</div>
        </Card>
    }
}

/// A labelled row of examples.
#[component]
fn Row(#[prop(into)] name: String, children: Children) -> impl IntoView {
    view! {
        <div class="grid gap-2 sm:grid-cols-[9rem_minmax(0,1fr)] sm:items-center">
            <code class=HINT>{name}</code>
            <div class=ACTIONS>{children()}</div>
        </div>
    }
}

/// The rules the look follows: rule, what the app does about it, source.
const RULES: [(&str, &str, &str, &str); 10] = [
    (
        "One thing in the middle",
        "One panel in a black frame holds each screen, with one card in colour on it.",
        "Palmer and colleagues: a single object is preferred at the frame's center.",
        "https://palmerlab.berkeley.edu/spatial.html",
    ),
    (
        "Simple and familiar",
        "Ordinary tabs, forms and tables, with little decoration.",
        "Tuch et al. 2012: looks are judged in 17–50 ms; low complexity and typical layouts score higher.",
        "https://research.google/blog/users-love-simple-and-familiar-designs-why-websites-need-to-make-a-great-first-impression/",
    ),
    (
        "High contrast",
        "Near-black ink on white, or white on charcoal; muted text stays above 4.5:1.",
        "Reber, Schwarz and Winkielman 2004: what is easy to see is liked more.",
        "https://pages.ucsd.edu/~pwinkielman/reber-schwarz-winkielman-beauty-PSPR-2004.pdf",
    ),
    (
        "Room to read",
        "Wide margins, and more space between groups than inside them.",
        "Chaparro et al. 2004: margins changed reading speed, comprehension and satisfaction.",
        "https://portfolio.erau.edu/en/publications/reading-online-text-a-comparison-of-four-white-space-layouts/",
    ),
    (
        "Curves over corners",
        "Round buttons, soft boxes, superellipse corners where the browser has them.",
        "Bertamini et al. 2015: curved shapes are preferred to angular ones.",
        "https://pmc.ncbi.nlm.nih.gov/articles/PMC4975689",
    ),
    (
        "Corners that nest",
        "Outer radius is larger than inner: panel and card 24, box 16, field 12, small 8.",
        "A drawing rule: outer radius = inner radius + the padding between them.",
        "https://jakub.kr/work/concentric-border-radius",
    ),
    (
        "Proximity and common region",
        "What belongs together sits together or shares a box.",
        "Laws of UX (Gestalt).",
        "https://lawsofux.com/",
    ),
    (
        "Only the chosen one is black",
        "The selected tab and the main action stand out; the rest stay quiet.",
        "Von Restorff effect.",
        "https://lawsofux.com/von-restorff-effect/",
    ),
    (
        "Big enough to hit",
        "Controls are 32 to 48 px high.",
        "Fitts's law.",
        "https://lawsofux.com/fittss-law/",
    ),
    (
        "Quick to answer",
        "Motion takes 150 to 200 ms and stops under reduced motion.",
        "Doherty threshold: answer within 400 ms.",
        "https://lawsofux.com/doherty-threshold/",
    ),
];

#[component]
fn Principles() -> impl IntoView {
    view! {
        <Group title="Principles" about="What the look is built on, and where each rule comes from.">
            <dl class="grid gap-x-10 gap-y-8 md:grid-cols-2">
                {RULES
                    .iter()
                    .map(|(rule, does, source, link)| {
                        view! {
                            <div class="grid content-start gap-1.5 border-t border-line pt-4">
                                <dt class="text-lg font-semibold">{*rule}</dt>
                                <dd class="text-sm">{*does}</dd>
                                <dd class=HINT>
                                    <ExternalLink href=*link>{*source}</ExternalLink>
                                </dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        </Group>
    }
}

/// A named colour drawn by its utility class.
fn swatch(name: &'static str, class: &'static str) -> impl IntoView {
    view! {
        <div class="grid gap-1.5">
            <div class=cn(["h-14 rounded-md border border-border", class])></div>
            <code class=HINT>{name}</code>
        </div>
    }
}

#[component]
fn Foundations() -> impl IntoView {
    let colours = [
        ("page", "bg-page"),
        ("card-strong", "bg-card-strong"),
        ("card-muted", "bg-card-muted"),
        ("soft", "bg-soft"),
        ("border", "bg-border"),
        ("fg-muted", "bg-fg-muted"),
        ("contrast", "bg-contrast"),
        ("accent", "bg-accent"),
        ("accent-soft", "bg-accent-soft"),
        ("positive", "bg-positive"),
        ("warning", "bg-warning"),
        ("negative", "bg-negative"),
        ("chart-1", "bg-chart-1"),
        ("chart-2", "bg-chart-2"),
        ("chart-3", "bg-chart-3"),
        ("chart-4", "bg-chart-4"),
        ("chart-5", "bg-chart-5"),
        ("chart-6", "bg-chart-6"),
    ];
    let type_scale = [
        ("text-display", "text-display font-semibold"),
        ("text-2xl", "text-2xl font-semibold"),
        ("text-xl", "text-xl font-semibold"),
        ("text-lg", "text-lg font-semibold"),
        ("text-base", "text-base"),
        ("text-sm", "text-sm"),
        ("text-xs", "text-xs"),
        ("text-eyebrow", "text-eyebrow font-semibold text-fg-muted"),
    ];
    let radii = [
        ("sm · 8", "rounded-sm"),
        ("md · 12", "rounded-md"),
        ("lg · 16", "rounded-lg"),
        ("xl · 24", "rounded-xl"),
        ("pill", "rounded-pill"),
    ];
    let shadows = [
        ("xs", "shadow-xs"),
        ("pop", "shadow-pop"),
        ("sheet", "shadow-sheet"),
    ];
    view! {
        <Group title="Colour" about="Charts use the Okabe–Ito hues, which stay apart for colour-blind eyes.">
            <div class="grid grid-cols-3 gap-3 sm:grid-cols-6">
                {colours.into_iter().map(|(n, c)| swatch(n, c)).collect_view()}
            </div>
        </Group>
        <Group title="Type" about="Atkinson Hyperlegible Next, with figures of one width.">
            {type_scale
                .into_iter()
                .map(|(name, class)| view! {
                    <div class="grid gap-1 sm:grid-cols-[9rem_minmax(0,1fr)] sm:items-baseline">
                        <code class=HINT>{name}</code>
                        <p class=class>"Spent €1,234.56 of 2 000 · Il1 O0"</p>
                    </div>
                })
                .collect_view()}
        </Group>
        <Group title="Corners and depth">
            <div class="flex flex-wrap gap-4">
                {radii
                    .into_iter()
                    .map(|(name, class)| view! {
                        <div class=cn(["grid h-20 w-28 place-items-center border-2 border-contrast", class])>
                            <code class=HINT>{name}</code>
                        </div>
                    })
                    .collect_view()}
            </div>
            <div class="flex flex-wrap gap-6">
                {shadows
                    .into_iter()
                    .map(|(name, class)| view! {
                        <div class=cn(["grid h-20 w-28 place-items-center rounded-lg bg-card-strong", class])>
                            <code class=HINT>{name}</code>
                        </div>
                    })
                    .collect_view()}
            </div>
        </Group>
        <Group title="Icons" about="Lucide, one meaning each.">
            <div class="grid grid-cols-4 gap-3 sm:grid-cols-8">
                {Icon::ALL
                    .iter()
                    .map(|icon| view! {
                        <div class="grid justify-items-center gap-1.5 rounded-md border border-line p-3 text-center">
                            <Lucide icon=*icon size=18 />
                            <code class="w-full break-words text-eyebrow text-fg-muted">{format!("{icon:?}")}</code>
                        </div>
                    })
                    .collect_view()}
            </div>
        </Group>
    }
}

#[component]
fn Actions() -> impl IntoView {
    let variants = [
        ("Primary", Variant::Primary),
        ("Secondary", Variant::Secondary),
        ("Accent", Variant::Accent),
        ("Danger", Variant::Danger),
        ("Ghost", Variant::Ghost),
        ("Link", Variant::Link),
        ("Plain", Variant::Plain),
    ];
    let sizes = [("Sm", Size::Sm), ("Md", Size::Md), ("Lg", Size::Lg)];
    let tab = RwSignal::new(0_usize);
    let rail_list = RwSignal::new(false);
    view! {
        <Group title="Button" about="One primary action in a view. Rest, loading and disabled; hover, press and focus by using it.">
            {variants
                .into_iter()
                .map(|(name, variant)| view! {
                    <Row name=name>
                        <Button variant=variant>"Save"</Button>
                        <Button variant=variant loading=true>"Saving"</Button>
                        <Button variant=variant disabled=true>"Disabled"</Button>
                    </Row>
                })
                .collect_view()}
            {sizes
                .into_iter()
                .map(|(name, size)| view! {
                    <Row name=name>
                        <Button size=size><Lucide icon=Icon::Plus size=15 />"Add"</Button>
                        <Button size=size variant=Variant::Secondary>"Cancel"</Button>
                    </Row>
                })
                .collect_view()}
            <Row name="Icon">
                <Button size=Size::Icon label="Add"><Lucide icon=Icon::Plus size=16 /></Button>
                <Button size=Size::IconSm variant=Variant::Secondary label="Edit"><Lucide icon=Icon::Pencil size=14 /></Button>
                <Button size=Size::IconSm variant=Variant::Ghost label="Close"><Lucide icon=Icon::X size=14 /></Button>
            </Row>
            <Row name="Header">
                <HeaderButton icon=Icon::Settings text=Signal::stored("Settings".to_owned()) on_click=Callback::new(|()| {}) />
                <HeaderButton icon=Icon::RefreshCw text=Signal::stored("Refreshing…".to_owned()) disabled=true turning=true on_click=Callback::new(|()| {}) />
            </Row>
            <Row name="In a sentence">
                <p class=MUTED>"The key is in "<TextLink on_click=Callback::new(|()| {})>"Keys"</TextLink>"."</p>
            </Row>
            <Row name="Another site">
                <p class=MUTED>"From "<ExternalLink href="https://lucide.dev">"Lucide"</ExternalLink>"."</p>
            </Row>
            <Row name="Go">
                <GoButton text="Edit plan" on_click=Callback::new(|()| {}) />
            </Row>
            <Row name="Confirm">
                <Confirm label="Delete" question="Delete it?" on_yes=Callback::new(|()| {}) />
            </Row>
        </Group>
        <Group title="Rail" about="The apps, on the black frame beside every page. Point at an icon for its name.">
            <div class="app-frame flex w-17 flex-col items-center gap-2 rounded-xl py-4 text-rail-fg/65">
                <RailButton icon=Icon::Wallet name="Money" on=Signal::stored(true) on_click=Callback::new(|_| {}) />
                <RailButton icon=Icon::Activity name="Move" on_click=Callback::new(|_| {}) />
                <RailMenu icon=Icon::Columns2 name="Saved pairs" open=rail_list>
                    <p class=cn([HINT, "p-2"])>"A short list"</p>
                </RailMenu>
            </div>
        </Group>
        <Group title="Tabs and steps">
            <Row name="Tabs">
                <div role="tablist" aria-label="Example tabs" class=TABS_LIST>
                    {["Today", "Gym", "Body"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| view! {
                            <button
                                type="button"
                                role="tab"
                                class=TABS_TRIGGER
                                aria-selected=move || (tab.get() == i).to_string()
                                data-state=move || if tab.get() == i { "active" } else { "inactive" }
                                on:click=move |_| tab.set(i)
                            >
                                {name}
                            </button>
                        })
                        .collect_view()}
                </div>
            </Row>
            <Row name="Steps">
                <button type="button" class=step_class(StepState::Done)>"Done"</button>
                <button type="button" class=step_class(StepState::Current)>"Current"</button>
                <button type="button" class=step_class(StepState::Upcoming)>"Upcoming"</button>
            </Row>
        </Group>
    }
}

#[component]
fn Inputs() -> impl IntoView {
    let text = RwSignal::new(String::new());
    let number = RwSignal::new("80.5".to_owned());
    let pick = RwSignal::new("b".to_owned());
    let many = RwSignal::new("Groceries".to_owned());
    let checked = RwSignal::new(true);
    let on = RwSignal::new(true);
    let level = RwSignal::new(8.0);
    let month = RwSignal::new("2026-12".to_owned());
    let view_of = RwSignal::new("Week".to_owned());
    let options = Signal::stored(vec![
        ("a".to_owned(), "First".to_owned()),
        ("b".to_owned(), "Second".to_owned()),
    ]);
    view! {
        <Group title="Fields">
            <div class=CARD_GRID>
                <crate::ds::money_plan::KeepAmount
                    shown="€120.00".to_owned()
                    start="120.00".to_owned()
                    suggested=Some("€135.00".to_owned())
                    account="Groceries".to_owned()
                    on_save=Callback::new(|_| {})
                />
                <Field label="Text" id="ds-text" hint="A hint hides behind the mark.">
                    <Input value=text id="ds-text" placeholder="Type here" />
                </Field>
                <Field label="Number" id="ds-number">
                    <Input value=number id="ds-number" kind="number" step="0.1" />
                </Field>
                <Field label="With an error" id="ds-error" error=Signal::stored(Some("Enter a whole number.".to_owned()))>
                    <input id="ds-error" class=crate::ds::CONTROL aria-invalid="true" value="2,5x" />
                </Field>
                <Field label="Disabled" id="ds-off">
                    <Input value=text id="ds-off" placeholder="Not now" disabled=true />
                </Field>
                <Field label="Select" id="ds-select">
                    <Select value=pick options=options id="ds-select" />
                </Field>
                <Field label="Search" id="ds-search">
                    <Input value=text id="ds-search" kind="search" placeholder="Search" />
                </Field>
            </div>
            <Field label="Text area" id="ds-area">
                <textarea id="ds-area" class=TEXT_AREA placeholder="A few lines"></textarea>
            </Field>
            <SecretField label="A secret" placeholder="API key" stored=false on_save=Callback::new(|_| {}) on_forget=Callback::new(|()| {}) />
            <SecretField label="A saved one" placeholder="API key" stored=true on_save=Callback::new(|_| {}) on_forget=Callback::new(|()| {}) on_test=Callback::new(|()| {}) />
            <Slider label="Slider" min=1.0 max=16.0 step=1.0 value=level shown=Signal::derive(move || format!("{:.0} bits", level.get())) on_change=Callback::new(move |v| level.set(v)) />
        </Group>
        <Group title="Choices">
            <Row name="Checkbox">
                <Checkbox checked=checked.into() on_change=Callback::new(move |v| checked.set(v)) label="Example" />
                <Checkbox checked=Signal::stored(false) on_change=Callback::new(|_| {}) label="Disabled" disabled=true />
            </Row>
            <Row name="Switch">
                <label class=SWITCH_FIELD>
                    <Switch checked=on.into() on_change=Callback::new(move |v| on.set(v)) label="Example switch" />
                    {move || if on.get() { "On" } else { "Off" }}
                </label>
            </Row>
            <Row name="Segmented">
                <SegmentedControl
                    label="Example period"
                    value=view_of.into()
                    on_change=Callback::new(move |v| view_of.set(v))
                    items=["Week", "Month", "Year"].map(|v| (v.to_owned(), v.to_owned())).to_vec()
                />
            </Row>
            <Row name="Month">
                <MonthSwitcher month=month.into() on_change=Callback::new(move |v| month.set(v)) />
            </Row>
            <Row name="Choices">
                <ChoiceChip on=on on_click=Callback::new(move |()| on.update(|o| *o = !*o))>"Monday"</ChoiceChip>
                <ChoiceChip on=false on_click=Callback::new(|()| {})>"Tuesday"</ChoiceChip>
            </Row>
            <Row name="Chips">
                <MultiSelect value=many options=["Groceries", "Transport", "Rent"].map(str::to_owned).to_vec() label="Categories" />
            </Row>
            <Row name="Chip">
                <span class=CHIPS>
                    <span class=cn([CHIP, CHIP_ON])>"On"</span>
                    <span class=cn([CHIP, CHIP_OFF])>"Off"</span>
                </span>
            </Row>
            <div class=SUGGESTION_GRID>
                <Suggestion title="Groceries" detail="Food · Home" lead="1" trail="92%" chosen=true on_pick=Callback::new(|()| {}) />
                <Suggestion title="Food and drinks out" lead="2" trail="6%" on_pick=Callback::new(|()| {}) />
            </div>
        </Group>
    }
}

#[component]
fn Overlays() -> impl IntoView {
    let open = RwSignal::new(false);
    let beside = RwSignal::new(false);
    let folded = RwSignal::new(true);
    let section = RwSignal::new("Payments".to_owned());
    view! {
        <Group title="Page layout" about="A long page shows one section at a time, and the row above it picks which. A page that is a board shows them all.">
            <Row name="Sections">
                <SegmentedControl
                    label="Example sections"
                    class=SWITCHER
                    value=section.into()
                    on_change=Callback::new(move |v| section.set(v))
                    items=["Payments", "Add a payment", "Bills"].map(|v| (v.to_owned(), v.to_owned())).to_vec()
                />
            </Row>
            <Row name="Side panel">
                <Button variant=Variant::Secondary on_click=Callback::new(move |_| beside.set(true))>"Edit beside the page"</Button>
            </Row>
            <Row name="Panel">
                <div class="w-full">
                    <PanelFrame
                        title=Signal::stored("A foldable panel".to_owned())
                        summary=Signal::stored(Some("Folded, in Edit layout".to_owned()))
                        folded=folded
                        on_toggle=Callback::new(move |()| folded.update(|f| *f = !*f))
                    >
                        <p class=MUTED>"Its content."</p>
                    </PanelFrame>
                </div>
            </Row>
        </Group>
        <Group title="Board" about="Blocks stand where they are put and close up. Drag a block to move it, its corner to size it; with the keyboard, the arrow keys on its grip, and Shift for the size.">
            {example_board()}
        </Group>
        {move || beside.get().then(|| view! {
            <SidePanel title="Edit a payment" on_close=Callback::new(move |()| beside.set(false))>
                <p class=MUTED>"The page stays in use beside it."</p>
            </SidePanel>
        })}
        <Group title="Popup, help and disclosure" about="A popup closes on Escape, its cross or a click outside.">
            <Row name="Popup">
                <Button on_click=Callback::new(move |_| open.set(true))>"Open a popup"</Button>
            </Row>
            <Row name="Help">
                <span class=MUTED>"Safe to spend"</span>
                <Help text="What is left after bills and budgets." />
            </Row>
            <Disclosure summary="A disclosure">
                <p class=MUTED>"The detail opens in place."</p>
            </Disclosure>
            <Disclosure summary="A panel disclosure" kind=DisclosureKind::Panel>
                <p class=MUTED>"The same in a quiet box."</p>
            </Disclosure>
        </Group>
        {move || open.get().then(|| view! {
            <Popup title="Add a payment" description="One thing at a time, over the page." on_close=Callback::new(move |()| open.set(false))>
                <Field label="Name" id="ds-popup-name">
                    <input id="ds-popup-name" class=crate::ds::CONTROL placeholder="Rent" />
                </Field>
                <div class="flex justify-end gap-2">
                    <Button variant=Variant::Ghost on_click=Callback::new(move |_| open.set(false))>"Cancel"</Button>
                    <Button on_click=Callback::new(move |_| open.set(false))>"Add"</Button>
                </div>
            </Popup>
        })}
    }
}

#[component]
fn Feedback() -> impl IntoView {
    view! {
        <Group title="Messages">
            <Alert title="Saved.">"Every screen reads the new value."</Alert>
            <Alert tone=Tone::Positive title="On track" />
            <Alert tone=Tone::Warning title="The bank's consent ends in 5 days" />
            <Alert tone=Tone::Negative title="Sync failed">"Try again in an hour."</Alert>
            <p class=ERROR>"An error box."</p>
            <p class=ERROR_LINE>"An error line."</p>
            <p class=WARNING_LINE>"A warning line."</p>
        </Group>
        <Group title="Badges">
            <div class=CHIPS>
                <Badge>"Neutral"</Badge>
                <Badge tone=Tone::Accent>"Accent"</Badge>
                <Badge tone=Tone::Positive>"Positive"</Badge>
                <Badge tone=Tone::Negative>"Negative"</Badge>
                <Badge tone=Tone::Warning>"Warning"</Badge>
                <Badge tone=Tone::Outline>"Outline"</Badge>
            </div>
        </Group>
        <Group title="Waiting and empty">
            <Row name="Spinner"><Spinner /></Row>
            <Skeleton class="h-16" />
            <EmptyState title="Nothing here yet" icon=Icon::Inbox description="Say what will appear, and how to add the first." />
            <ProgressBar value=60.0 max=100.0 label="Lesson progress" />
            <ProgressBar value=90.0 max=100.0 label="Near the limit" tone=BarTone::Warning />
        </Group>
    }
}

fn euro() -> Fmt {
    fmt(|v| format!("€{v:.0}"))
}

#[component]
fn Data() -> impl IntoView {
    let unit = || Currency::new("EUR");
    let amount = |cents: i64| Decimal::new(cents, 2);
    let facts = vec![
        ("Planned".to_owned(), "€900".to_owned()),
        ("Spent".to_owned(), "€612".to_owned()),
    ];
    let rows = vec![
        ("Groceries".to_owned(), 31_240, 40_000),
        ("Transport".to_owned(), 8_800, 9_000),
        ("Clothing".to_owned(), 12_050, 10_000),
    ];
    view! {
        <Group title="Figures">
            <div class=METRIC_STRIP>
                <Metric label="Spendable now" chip=(Tone::Positive, "Covered".to_owned())>"€1,240"</Metric>
                <Metric label="Left in plan" facts=facts.clone()>"€288"</Metric>
                <Stat label="This week" delta="+2 on last week" tone=Tone::Positive>"3 visits"</Stat>
            </div>
            <FactsRow rows=facts.clone() />
            <Facts rows=facts />
        </Group>
        <Group title="Table">
            <div class=TABLE_CONTAINER>
                <Table>
                    <thead>
                        <tr>
                            <th class=cn([TH, "text-left"])>"Group"</th>
                            <th class=TH_NUM>"Spent"</th>
                            <th class=TH_NUM>"Budget"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {rows
                            .into_iter()
                            .map(|(name, spent, budget)| view! {
                                <tr class=TROW>
                                    <td class=TCELL>{name}</td>
                                    <td class=TCELL_NUM><Money value=amount(spent) unit=unit() /></td>
                                    <td class=TCELL_NUM><Money value=amount(budget) unit=unit() /></td>
                                </tr>
                            })
                            .collect_view()}
                    </tbody>
                </Table>
            </div>
        </Group>
        <Group title="Board and cards">
            <div class=BOARD>
                <BoardColumn title="To do" count=1>
                    <div class=BOARD_CARD><strong>"Rent"</strong><span class=HINT>"1 Jan"</span></div>
                </BoardColumn>
                <BoardColumn title="Paid" count=0 tone=Tone::Positive>{""}</BoardColumn>
            </div>
            <div class=SECTION_GRID>
                <Card tone=CardTone::Muted><Eyebrow>"Muted card"</Eyebrow><p class=MUTED>"A quiet box inside a section."</p></Card>
                <Card tone=CardTone::Contrast><p>"Contrast card, for the one thing to do now."</p></Card>
            </div>
            <div class=FIELD_ROW>
                <span class=MUTED>"Signed money:"</span>
                <Money value=amount(-4_250) unit=unit() />
                <Money value=amount(12_000) unit=unit() />
            </div>
        </Group>
    }
}

#[component]
fn Charts() -> impl IntoView {
    let months = || {
        ["Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            .map(str::to_owned)
            .to_vec()
    };
    let some = |v: [f64; 6]| v.map(Some).to_vec();
    let series = vec![
        Series::new(
            0,
            "food",
            "Food",
            some([320.0, 290.0, 340.0, 310.0, 360.0, 330.0]),
        ),
        Series::new(
            1,
            "move",
            "Transport",
            some([90.0, 110.0, 80.0, 95.0, 70.0, 85.0]),
        ),
    ];
    let slices = ["Food", "Transport", "Rent", "Fun"]
        .into_iter()
        .zip([330.0, 85.0, 890.0, 120.0])
        .enumerate()
        .map(|(i, (name, value))| Slice {
            key: name.to_owned(),
            label: name.to_owned(),
            value,
            color: series_color(i, None),
        })
        .collect::<Vec<_>>();
    let items = vec![
        ("Rent".to_owned(), 890.0),
        ("Food".to_owned(), 330.0),
        ("Fun".to_owned(), 120.0),
    ];
    view! {
        <Group title="Lines and bars">
            <LineChart categories=months() series=series.clone() format=euro() label="Spending by month" />
            <BarChart categories=months() series=series format=euro() stacked=true label="Stacked by month" />
        </Group>
        <Group title="Shares and ranks">
            <Donut data=slices format=euro() label="December by group" />
            <Ranked items=items format=euro() label="Largest groups" />
            <BudgetBar spent=612.0 limit=900.0 forecast=840.0 label="Groceries" format=euro() />
        </Group>
        <Group title="Grid, points and table">
            <Heatmap
                rows=vec!["Food".to_owned(), "Fun".to_owned()]
                columns=months()
                values=vec![
                    vec![Some(1.0), Some(4.0), Some(2.0), Some(8.0), Some(3.0), Some(6.0)],
                    vec![Some(5.0), None, Some(1.0), Some(2.0), Some(7.0), Some(2.0)],
                ]
                format=euro()
                label="Spending heat"
            />
            <Scatter
                points=vec![("Jul".to_owned(), 8.0, 320.0), ("Aug".to_owned(), 6.0, 290.0), ("Sep".to_owned(), 11.0, 360.0)]
                x_format=fmt(|v| format!("{v:.0}"))
                y_format=euro()
                x_label="Visits"
                y_label="Spent"
            />
            <DataTable
                columns=vec!["Group".to_owned(), "Spent".to_owned()]
                rows=vec![("Food".to_owned(), vec![Some(330.0)]), ("Rent".to_owned(), vec![Some(890.0)])]
                totals=Some(vec![Some(1220.0)])
                format=euro()
                label="Spent by group"
            />
        </Group>
    }
}
/// Four blocks to move and size; nothing is saved.
fn example_board() -> impl IntoView {
    let place = |at, x, w| Place { at, x, w, h: None };
    let blocks = RwSignal::new(vec![
        ("Balance".to_owned(), place(0, 0, 7)),
        ("Today".to_owned(), place(1, 7, 5)),
        ("Bills".to_owned(), place(2, 0, 4)),
        ("Wishes".to_owned(), place(3, 4, 8)),
    ]);
    let sorted = Signal::derive(move || blocks.get());
    let board = Board::new(
        RwSignal::new(false),
        sorted,
        Callback::new(move |to| blocks.set(to)),
        Callback::new(|_| ()),
    );
    let fixed =
        move |name: &str| blocks.with(|b| b.iter().any(|(id, p)| id == name && p.h.is_some()));
    let block = move |(name, _): (String, Place)| {
        let id = StoredValue::new(name.clone());
        view! {
            <Block board=board id=name.clone() on=true editing=true>
                <section class="relative">
                    <EditBar
                        title=name.clone()
                        fixed=Signal::derive(move || id.with_value(|id| fixed(id)))
                        on_grab=Callback::new(move |e| id.with_value(|id| board.grab(id, &e, false)))
                        on_key=Callback::new(move |e| id.with_value(|id| {
                            board.key(id, &e);
                        }))
                        on_fit=Callback::new(move |()| id.with_value(|id| board.fit(id)))
                        on_remove=Callback::new(move |()| blocks.update(|b| {
                            b.retain(|(i, _)| id.with_value(|id| i != id));
                        }))
                    />
                    <Card>
                        <CardTitle>{name}</CardTitle>
                        <p class=MUTED>"Its content."</p>
                    </Card>
                </section>
            </Block>
        }
    };
    view! {
        <BoardArea board=board on=true>
            <For each=move || blocks.get() key=|(id, _)| id.clone() children=block />
        </BoardArea>
    }
}
