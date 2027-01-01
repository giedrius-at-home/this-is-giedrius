//! The personal site's design system (`components/ui`), ported to Leptos with
//! the same Tailwind classes so screens look the same as the web finance UI.

pub mod arrange;
pub mod board;
pub mod builder;
pub mod charts;
mod cn;
pub mod icons;
pub mod money_plan;
pub mod panel;
pub mod patterns;
pub mod rail;
mod select;
pub mod side;
pub mod suggest;

pub use arrange::{Confirm, EditBar, Gallery, TabChip};
pub use board::{Block, Board, BoardArea};
pub use cn::cn;
pub use icons::{Icon, Lucide};
pub use panel::{PanelAction, PanelFrame, SWITCHER, SWITCHER_ROW, SectionMenu, menu_beside};
pub use rail::{RailButton, RailMenu};
pub use select::{Choice, SelectBox};
pub use side::{Pages, SidePanel, on_screen};
pub use suggest::{SUGGESTION_GRID, Suggestion};

use leptos::html;
use leptos::prelude::*;
use rust_decimal::Decimal;
use this_is_giedrius_types::report::Currency;

use crate::format;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Accent,
    Danger,
    Link,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Sm,
    #[default]
    Md,
    Lg,
    Icon,
    IconSm,
    Inline,
}

pub fn button_class(variant: Variant, size: Size) -> String {
    let variant = match variant {
        Variant::Primary => "bg-contrast text-fg-on-contrast hover:bg-contrast/90",
        Variant::Secondary => {
            "border border-fg-muted/40 bg-card-strong text-fg hover:border-fg hover:bg-soft"
        }
        Variant::Ghost => "text-fg-muted hover:bg-soft hover:text-fg",
        Variant::Accent => "bg-accent-strong text-fg-on-accent hover:bg-accent-strong/90",
        Variant::Danger => "border border-negative/40 text-negative-fg hover:bg-negative/10",
        Variant::Link => "underline underline-offset-2 hover:no-underline",
        Variant::Plain => "",
    };
    let size = match size {
        Size::Sm => "h-8 px-3 font-sans text-xs font-medium",
        Size::Md => "h-10 px-4 font-sans text-sm font-medium",
        Size::Lg => "h-12 px-6 font-sans text-base font-semibold",
        Size::Icon => "size-10 font-sans text-sm font-medium",
        Size::IconSm => "size-8 font-sans text-sm font-medium",
        Size::Inline => "rounded-sm",
    };
    cn([
        "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-pill transition-[color,background-color,border-color,scale] duration-150 ease-standard active:scale-[0.98] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50 [&_svg]:shrink-0",
        variant,
        size,
    ])
}

#[component]
pub fn Button(
    #[prop(optional, into)] variant: Signal<Variant>,
    #[prop(optional)] size: Size,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// Waiting for its own action: a spinner shows and it takes no clicks.
    #[prop(optional, into)]
    loading: Signal<bool>,
    #[prop(optional, into)] title: Option<String>,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] submit: bool,
    /// To give it the focus.
    #[prop(optional)]
    node_ref: NodeRef<html::Button>,
    #[prop(optional, into)] on_click: Option<Callback<leptos::ev::MouseEvent>>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type=if submit { "submit" } else { "button" }
            node_ref=node_ref
            class=move || cn([button_class(variant.get(), size).as_str(), class.as_str()])
            disabled=move || disabled.get() || loading.get()
            aria-busy=move || loading.get().then_some("true")
            title=title
            aria-label=label
            on:click=move |e| {
                if let Some(f) = on_click {
                    f.run(e);
                }
            }
        >
            {move || loading.get().then(|| view! { <Spinner /> })}
            {children()}
        </button>
    }
}

/// A link inside a sentence that does something in the app, so a button; it
/// wraps with the words around it.
#[component]
pub fn TextLink(
    #[prop(optional, into)] class: String,
    /// Said instead of its words.
    #[prop(optional, into)]
    label: Option<String>,
    on_click: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class=cn([
                "rounded-sm text-left font-medium underline underline-offset-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                class.as_str(),
            ])
            aria-label=label
            on:click=move |_| {
                // The page it is on may be gone by then.
                let _ = on_click.try_run(());
            }
        >
            {children()}
        </button>
    }
}

/// A link to another site, in a tab of its own.
#[component]
pub fn ExternalLink(
    #[prop(into)] href: String,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    view! {
        <a
            href=href
            target="_blank"
            rel="noopener noreferrer"
            class=cn([
                "rounded-sm font-medium underline underline-offset-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                class.as_str(),
            ])
        >
            {children()}
        </a>
    }
}

/// A quiet button that goes to where the thing beside it is changed.
#[component]
pub fn GoButton(
    #[prop(into)] text: String,
    #[prop(optional, into)] class: String,
    on_click: Callback<()>,
) -> impl IntoView {
    view! {
        <Button
            variant=Variant::Ghost
            size=Size::Sm
            class=cn(["shrink-0 text-accent", class.as_str()])
            on_click=Callback::new(move |_| on_click.run(()))
        >
            {text}
            <Lucide icon=Icon::ArrowRight size=14 />
        </Button>
    }
}

/// One of a few choices, on or off; the caller says if several can be on.
#[component]
pub fn ChoiceChip(
    #[prop(into)] on: Signal<bool>,
    on_click: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            aria-pressed=move || on.get().to_string()
            class=move || step_class(if on.get() { StepState::Current } else { StepState::Upcoming })
            on:click=move |_| on_click.run(())
        >
            {children()}
        </button>
    }
}

/// A button of an app's header: its icon alone on a phone, with its words
/// from `sm`.
#[component]
pub fn HeaderButton(
    icon: Icon,
    /// Its words.
    #[prop(into)]
    text: Signal<String>,
    /// Said instead of its words, when they are too short to stand alone.
    #[prop(optional, into)]
    label: Option<Signal<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// At work: the icon turns.
    #[prop(optional, into)]
    turning: Signal<bool>,
    on_click: Callback<()>,
) -> impl IntoView {
    let said = label.unwrap_or(text);
    view! {
        <button
            type="button"
            class=cn([
                button_class(Variant::Secondary, Size::Md).as_str(),
                "size-9 px-0 sm:size-auto sm:h-10 sm:px-4",
            ])
            disabled=disabled
            aria-label=said
            title=said
            on:click=move |_| on_click.run(())
        >
            <span class=move || if turning.get() { "inline-flex motion-safe:animate-spin" } else { "inline-flex" }>
                <Lucide icon=icon size=15 />
            </span>
            <span class="sr-only sm:not-sr-only">{text}</span>
        </button>
    }
}

/// One key, password or token: a field to save or replace it, and "Remove"
/// while there is one. What is stored is never shown.
#[component]
pub fn SecretField(
    /// What it is, before the field and for a screen reader.
    #[prop(into)]
    label: String,
    #[prop(into)] placeholder: String,
    #[prop(into)] stored: Signal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
    on_save: Callback<String>,
    on_forget: Callback<()>,
    /// Another button while it is stored.
    #[prop(optional)]
    on_test: Option<Callback<()>>,
) -> impl IntoView {
    let field = NodeRef::<html::Input>::new();
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let Some(el) = field.get() else { return };
        let value = el.value();
        el.set_value("");
        on_save.run(value);
    };
    view! {
        <form class="flex flex-col gap-3 sm:flex-row sm:items-end" on:submit=save>
            <span class="min-w-36 text-sm font-semibold sm:self-center">{label.clone()}</span>
            <input
                node_ref=field
                class=cn([CONTROL, "sm:max-w-sm"])
                type="password"
                autocomplete="off"
                placeholder=move || if stored.get() { "Saved".to_owned() } else { placeholder.clone() }
                aria-label=label
            />
            <Button submit=true variant=Variant::Secondary disabled=disabled>
                {move || if stored.get() { "Replace" } else { "Save" }}
            </Button>
            {move || stored.get().then(|| view! {
                {on_test.map(|test| view! {
                    <Button variant=Variant::Ghost disabled=disabled on_click=Callback::new(move |_| test.run(()))>"Test"</Button>
                })}
                <Button variant=Variant::Ghost disabled=disabled on_click=Callback::new(move |_| on_forget.run(()))>"Remove"</Button>
            })}
        </form>
    }
}

/// A turning ring for work in progress; still under reduced motion.
#[component]
pub fn Spinner(#[prop(optional, into)] class: String) -> impl IntoView {
    view! {
        <span
            aria-hidden="true"
            class=cn(["size-4 shrink-0 animate-spin rounded-pill border-2 border-current border-r-transparent", class.as_str()])
        ></span>
    }
}

/// A boxed message in one of the status tones.
#[component]
pub fn Alert(
    #[prop(optional)] tone: Tone,
    #[prop(into)] title: String,
    #[prop(optional, into)] class: String,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let (tone, icon) = match tone {
        Tone::Positive => ("border-positive bg-positive/10", Icon::CircleCheck),
        Tone::Negative => ("border-negative bg-negative/10", Icon::CircleX),
        Tone::Warning => ("border-warning bg-warning/10", Icon::TriangleAlert),
        Tone::Accent => ("border-accent bg-accent-soft", Icon::Info),
        Tone::Neutral | Tone::Outline => ("border-fg-muted bg-card-muted", Icon::Info),
    };
    view! {
        <div role="status" class=cn(["flex gap-3 rounded-lg border-l-4 px-4 py-3 text-sm text-fg", tone, class.as_str()])>
            <span aria-hidden="true" class="mt-0.5"><Lucide icon=icon size=16 /></span>
            <div class="grid min-w-0 gap-1">
                <strong class="font-semibold">{title}</strong>
                {children.map(|c| c())}
            </div>
        </div>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardTone {
    #[default]
    Default,
    Muted,
    Contrast,
}

pub fn card_class(tone: CardTone) -> &'static str {
    match tone {
        // A box on the page; inside another card or a panel it has none of its own.
        CardTone::Default => "card min-w-0 text-fg",
        // A quiet panel inside a section.
        CardTone::Muted => "rounded-lg bg-card-muted p-5 text-fg sm:p-6",
        CardTone::Contrast => {
            "rounded-xl border border-transparent bg-contrast p-5 text-fg-on-contrast sm:p-6"
        }
    }
}

#[component]
pub fn Card(
    #[prop(optional)] tone: CardTone,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] label: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <div id=id aria-label=label class=cn([card_class(tone), class.as_str()])>
            {children()}
        </div>
    }
}

#[component]
pub fn CardHeader(#[prop(optional, into)] class: String, children: Children) -> impl IntoView {
    view! { <div class=cn(["mb-4 flex items-start justify-between gap-3", class.as_str()])>{children()}</div> }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Heading {
    H2,
    #[default]
    H3,
    H4,
    P,
    Span,
}

/// A heading element chosen at runtime, so ports keep the site's levels.
fn heading(level: Heading, class: String, children: Children) -> AnyView {
    match level {
        Heading::H2 => view! { <h2 class=class>{children()}</h2> }.into_any(),
        Heading::H3 => view! { <h3 class=class>{children()}</h3> }.into_any(),
        Heading::H4 => view! { <h4 class=class>{children()}</h4> }.into_any(),
        Heading::P => view! { <p class=class>{children()}</p> }.into_any(),
        Heading::Span => view! { <span class=class>{children()}</span> }.into_any(),
    }
}

#[component]
pub fn CardTitle(
    #[prop(optional)] level: Heading,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    heading(
        level,
        cn(["text-lg font-semibold leading-tight", class.as_str()]),
        children,
    )
}

#[component]
pub fn CardDescription(#[prop(optional, into)] class: String, children: Children) -> impl IntoView {
    view! { <p class=cn(["mt-1 text-sm text-fg-muted", class.as_str()])>{children()}</p> }
}

#[component]
pub fn Eyebrow(
    #[prop(optional)] level: Option<Heading>,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    heading(
        level.unwrap_or(Heading::Span),
        cn([
            "text-eyebrow font-semibold tracking-eyebrow text-fg-muted",
            class.as_str(),
        ]),
        children,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Positive,
    Negative,
    Warning,
    Outline,
}

#[component]
pub fn Badge(
    #[prop(optional)] tone: Tone,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    let tone = match tone {
        Tone::Neutral => "border-border bg-soft text-fg",
        Tone::Accent => "border-transparent bg-accent-soft text-accent",
        Tone::Positive => "border-positive/30 bg-positive/10 text-positive-fg",
        Tone::Negative => "border-negative/30 bg-negative/10 text-negative-fg",
        Tone::Warning => "border-warning/30 bg-warning/10 text-warning-fg",
        Tone::Outline => "border-border text-fg",
    };
    view! {
        <span class=cn([
            "inline-flex items-center gap-1 rounded-pill border px-2.5 py-0.5 text-xs font-medium",
            tone,
            class.as_str(),
        ])>{children()}</span>
    }
}

/// `formatUnitMoney`: en-IE currency text with a true minus sign.
pub fn money(value: Decimal, unit: &Currency) -> String {
    format::money_dp(value, &unit.code, u32::from(unit.minor_unit))
}

/// The site's `Money`: tabular figures, red when negative unless `neutral`.
#[component]
pub fn Money(
    value: Decimal,
    unit: Currency,
    #[prop(optional)] neutral: bool,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let negative = value.is_sign_negative() && !value.is_zero();
    let tone = if !neutral && negative {
        "text-over-fg"
    } else {
        ""
    };
    view! { <span class=cn(["tabular-nums", tone, class.as_str()])>{money(value, &unit)}</span> }
}

#[component]
pub fn Stat(
    #[prop(into)] label: String,
    children: Children,
    #[prop(optional, into)] delta: Option<String>,
    #[prop(optional)] tone: Tone,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let tone = match tone {
        Tone::Positive => "text-positive-fg",
        Tone::Negative => "text-over-fg",
        _ => "text-fg-muted",
    };
    view! {
        <dl class=class>
            <div class="flex min-w-0 flex-col gap-0.5">
                <dt class="text-xs text-fg-muted">{label}</dt>
                <dd class="truncate text-base font-semibold tabular-nums">{children()}</dd>
                {delta.map(|d| view! { <dd class=format!("text-xs {tone}")>{d}</dd> })}
            </div>
        </dl>
    }
}

/// One dashboard field: a label, its value, an optional status chip and
/// labelled facts under it. Replaces a sentence that carried numbers.
#[component]
pub fn Metric(
    #[prop(into)] label: String,
    children: Children,
    #[prop(optional, into)] chip: Option<(Tone, String)>,
    #[prop(optional)] facts: Vec<(String, String)>,
    /// The headline size (`text-display`, `text-2xl` on a phone, unless given).
    #[prop(optional, into)]
    size: Option<&'static str>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    // One signal per figure: a chip that only repeats the label says nothing.
    let chip = chip.filter(|(_, text)| !text.eq_ignore_ascii_case(&label));
    view! {
        <div class=cn(["grid min-w-0 content-start gap-1.5", class.as_str()])>
            <span class="text-eyebrow font-semibold tracking-eyebrow text-fg-muted">{label}</span>
            <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                <strong class=cn(["font-light tabular-nums tracking-tight", size.unwrap_or("text-2xl sm:text-display")])>
                    {children()}
                </strong>
                {chip.map(|(tone, text)| view! { <Badge tone=tone>{text}</Badge> })}
            </div>
            <Facts rows=facts />
        </div>
    }
}

/// Small label/value rows: the numbers a sentence used to string together.
#[component]
pub fn Facts(rows: Vec<(String, String)>, #[prop(optional, into)] class: String) -> impl IntoView {
    (!rows.is_empty()).then(|| {
        view! {
            <dl class=cn(["grid max-w-72 gap-1 text-xs", class.as_str()])>
                {rows
                    .into_iter()
                    .map(|(label, value)| {
                        view! {
                            <div class="flex items-baseline justify-between gap-4">
                                <dt class="min-w-0 truncate text-fg-muted">{label}</dt>
                                <dd class="whitespace-nowrap font-medium tabular-nums">{value}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        }
    })
}

/// The same label/value pairs laid in a line: a row's details as fields
/// instead of one string joined with dots.
#[component]
pub fn FactsRow(
    rows: Vec<(String, String)>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    (!rows.is_empty()).then(|| {
        view! {
            <dl class=cn(["flex flex-wrap gap-x-6 gap-y-2 text-sm", class.as_str()])>
                {rows
                    .into_iter()
                    .map(|(label, value)| {
                        view! {
                            <div class="grid gap-0.5">
                                <dt class="text-eyebrow font-semibold tracking-eyebrow text-fg-muted">{label}</dt>
                                <dd class="tabular-nums">{value}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        }
    })
}

/// A board of state columns (kanban): each column a stack of compact boxes.
pub const BOARD: &str = "grid items-start gap-3 sm:grid-cols-2 xl:grid-cols-4";
/// One box on a board.
pub const BOARD_CARD: &str =
    "grid min-w-0 gap-1.5 rounded-lg border border-border bg-card-strong p-3 text-sm shadow-xs";

/// One state of a board: its name, how many boxes it holds, an optional
/// total, and the boxes.
#[component]
pub fn BoardColumn(
    #[prop(into)] title: String,
    /// The dot beside the title.
    #[prop(optional)]
    tone: Tone,
    count: usize,
    #[prop(optional, into)] total: Option<String>,
    /// A box being dragged may be let go here.
    #[prop(optional, into)]
    accepts: Signal<bool>,
    /// A box was let go here.
    #[prop(optional, into)]
    on_drop: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let dot = match tone {
        Tone::Positive => "bg-positive",
        Tone::Negative => "bg-negative",
        Tone::Warning => "bg-warning",
        Tone::Accent => "bg-accent",
        _ => "bg-fg-muted/50",
    };
    let label = title.clone();
    view! {
        <section
            aria-label=label
            class=move || cn([
                "grid min-w-0 content-start gap-2 rounded-xl bg-soft/70 p-2.5 transition-shadow",
                if accepts.get() { "ring-2 ring-accent/50" } else { "" },
            ])
            on:dragover=move |e| {
                if accepts.get_untracked() {
                    e.prevent_default();
                }
            }
            on:drop=move |e| {
                e.prevent_default();
                if accepts.get_untracked()
                    && let Some(on_drop) = on_drop
                {
                    on_drop.run(());
                }
            }
        >
            <header class="flex items-center gap-2 px-1 pt-0.5">
                <i aria-hidden="true" class=cn(["size-2 rounded-pill", dot])></i>
                <h3 class="text-eyebrow font-semibold tracking-eyebrow text-fg-muted">{title}</h3>
                <span class="rounded-pill bg-card-strong px-1.5 text-xs tabular-nums text-fg-muted">{count}</span>
                {total.map(|t| view! { <span class="ml-auto text-xs font-medium tabular-nums">{t}</span> })}
            </header>
            {children()}
            {(count == 0).then(|| view! { <p class="px-1 pb-1 text-xs text-fg-muted">"Nothing here"</p> })}
        </section>
    }
}

/// Fields side by side across the page, a rule between neighbours.
pub const METRIC_STRIP: &str = "metric-strip grid grid-cols-2 gap-3 md:grid-cols-3";

#[component]
pub fn EmptyState(
    #[prop(into)] title: String,
    #[prop(optional)] icon: Option<Icon>,
    #[prop(optional, into)] description: Option<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional)] action: Option<Children>,
) -> impl IntoView {
    view! {
        <div class=cn([
            "flex flex-col items-center gap-2 rounded-xl border border-dashed border-border p-8 text-center",
            class.as_str(),
        ])>
            {icon.map(|i| view! { <div aria-hidden="true" class="text-fg-muted"><Lucide icon=i size=18 /></div> })}
            <p class="text-base font-semibold">{title}</p>
            {description.map(|d| view! { <p class="max-w-prose text-sm text-fg-muted">{d}</p> })}
            {action.map(|a| view! { <div class="mt-2">{a()}</div> })}
        </div>
    }
}

#[component]
pub fn Skeleton(#[prop(optional, into)] class: String) -> impl IntoView {
    view! { <div aria-hidden="true" class=cn(["animate-pulse rounded-md bg-soft", class.as_str()])></div> }
}

#[component]
pub fn Switch(
    checked: Signal<bool>,
    on_change: Callback<bool>,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] label: Option<String>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            role="switch"
            id=id
            aria-label=label
            aria-checked=move || checked.get().to_string()
            data-state=move || if checked.get() { "checked" } else { "unchecked" }
            disabled=move || disabled.get()
            class="inline-flex h-6 w-10 shrink-0 items-center rounded-pill border border-transparent bg-fg-muted p-0.5 data-[state=checked]:bg-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50"
            on:click=move |_| on_change.run(!checked.get_untracked())
        >
            <span
                data-state=move || if checked.get() { "checked" } else { "unchecked" }
                class="block size-5 rounded-pill bg-card-strong shadow-xs transition-transform data-[state=checked]:translate-x-4"
            ></span>
        </button>
    }
}

/// A slider: its label, the value in words, and the track.
#[component]
pub fn Slider(
    #[prop(into)] label: String,
    min: f64,
    max: f64,
    step: f64,
    #[prop(into)] value: Signal<f64>,
    /// The value as it is read ("8 bits").
    #[prop(into)]
    shown: Signal<String>,
    on_change: Callback<f64>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    view! {
        <label class=cn(["grid gap-1.5", class.as_str()])>
            <span class="flex items-baseline justify-between gap-3 text-sm">
                <span class="font-medium text-fg">{label}</span>
                <span class="tabular-nums text-fg-muted">{move || shown.get()}</span>
            </span>
            <input
                type="range"
                class="h-6 w-full cursor-pointer accent-accent"
                min=min
                max=max
                step=step
                prop:value=move || value.get().to_string()
                on:input=move |e| {
                    if let Ok(v) = event_target_value(&e).parse::<f64>() {
                        on_change.run(v);
                    }
                }
            />
        </label>
    }
}

pub const CONTROL: &str = "h-10 w-full rounded-md border border-fg-muted/50 bg-card-strong px-3 text-sm text-fg placeholder:text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring aria-invalid:border-negative disabled:cursor-not-allowed disabled:opacity-50";

/// [`CONTROL`] for a few lines of text.
pub const TEXT_AREA: &str = "min-h-24 w-full rounded-md border border-fg-muted/50 bg-card-strong px-3 py-2 text-sm text-fg placeholder:text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50";

/// Keep an input's text equal to `value` without rewriting it on every
/// keystroke. Writing `value` to a number input while the owner types
/// "630." makes WebKit sanitise the text and throw the caret to the start,
/// so the digits that follow land in front; writing only when the element
/// already differs leaves the caret alone.
pub fn sync_value(node: NodeRef<html::Input>, value: impl Fn() -> String + Send + Sync + 'static) {
    Effect::new(move |_| {
        let wanted = value();
        if let Some(input) = node.get()
            && input.value() != wanted
        {
            input.set_value(&wanted);
        }
    });
}

/// A text input bound to `value`.
#[component]
pub fn Input(
    value: RwSignal<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional, into)] kind: Option<String>,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] step: Option<String>,
    #[prop(optional, into)] min: Option<String>,
    #[prop(optional, into)] max: Option<String>,
) -> impl IntoView {
    let node = NodeRef::<html::Input>::new();
    sync_value(node, move || value.get());
    view! {
        <input
            node_ref=node
            id=id
            type=kind.unwrap_or_else(|| "text".into())
            class=cn([CONTROL, class.as_str()])
            placeholder=placeholder
            aria-label=label
            step=step
            min=min
            max=max
            disabled=move || disabled.get()
            on:input=move |e| value.set(event_target_value(&e))
        />
    }
}

/// A select bound to `value`; `options` are (value, label) pairs.
#[component]
pub fn Select(
    value: RwSignal<String>,
    #[prop(into)] options: Signal<Vec<(String, String)>>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: MaybeProp<String>,
    #[prop(optional, into)] label: MaybeProp<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// Runs with the picked value, after `value` is set.
    #[prop(optional)]
    on_change: Option<Callback<String>>,
) -> impl IntoView {
    let picked = Callback::new(move |v: String| {
        value.set(v.clone());
        if let Some(f) = on_change {
            f.run(v);
        }
    });
    view! {
        <SelectBox value=value on_change=picked class id label disabled>
            {move || {
                options
                    .get()
                    .into_iter()
                    .map(|(v, l)| {
                        let selected = v == value.get_untracked();
                        view! { <option value=v selected=selected>{l}</option> }
                    })
                    .collect_view()
            }}
        </SelectBox>
    }
}

/// How wide the note of a [`Help`] mark is, in px, on a screen that has
/// the room.
const HELP_WIDTH: f64 = 256.0;

/// How far left of its mark a help note begins so that all of it is on
/// the screen: the mark is `left` px into a screen `screen` px wide.
fn help_shift(left: f64, screen: f64) -> f64 {
    let width = HELP_WIDTH.min(screen - 16.0);
    let begins = (left - 12.0).min(screen - width - 8.0).max(8.0);
    begins - left
}

/// An explanation kept off the page: an info mark that shows `text` in a
/// note under it, in place of a sentence under a control or a heading.
/// The note opens on hover and on keyboard focus, and a click or a tap
/// keeps it open until the next one, Escape, or a click elsewhere.
#[component]
pub fn Help(#[prop(into)] text: String, #[prop(optional, into)] class: String) -> impl IntoView {
    let (near, pinned) = (RwSignal::new(false), RwSignal::new(false));
    let shift = RwSignal::new(0.0_f64);
    let mark = NodeRef::<html::Span>::new();
    let place = move || {
        let screen = window()
            .inner_width()
            .ok()
            .and_then(|w| w.as_f64())
            .unwrap_or(HELP_WIDTH);
        if let Some(mark) = mark.get_untracked() {
            shift.set(help_shift(mark.get_bounding_client_rect().left(), screen));
        }
    };
    let close = move || {
        near.set(false);
        pinned.set(false);
    };
    let toggle = move || {
        if pinned.get_untracked() {
            close();
        } else {
            place();
            pinned.set(true);
        }
    };
    let open = move || near.get() || pinned.get();
    view! {
        <span
            node_ref=mark
            class="relative inline-flex shrink-0"
            on:mouseenter=move |_| {
                place();
                near.set(true);
            }
            on:mouseleave=move |_| near.set(false)
        >
            <span
                tabindex="0"
                role="button"
                aria-label=text.clone()
                aria-expanded=move || open().to_string()
                class=cn([
                    "inline-flex cursor-help rounded-pill text-fg-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                    class.as_str(),
                ])
                on:click=move |e| {
                    // Inside a label or a row, the click is the mark's own.
                    e.prevent_default();
                    e.stop_propagation();
                    toggle();
                }
                on:keydown=move |e| match e.key().as_str() {
                    "Enter" | " " => {
                        e.prevent_default();
                        toggle();
                    }
                    "Escape" => close(),
                    _ => {}
                }
                on:focus=move |_| {
                    place();
                    near.set(true);
                }
                on:blur=move |_| close()
            >
                <Lucide icon=Icon::Info size=14 />
            </span>
            <span
                role="tooltip"
                class=move || cn([
                    "absolute top-full z-50 mt-1.5 w-64 max-w-[calc(100vw-1rem)] whitespace-normal rounded-lg border border-border bg-card-strong p-3 text-left text-xs font-normal normal-case leading-relaxed tracking-normal text-fg shadow-pop",
                    if open() { "block" } else { "hidden" },
                ])
                style:left=move || format!("{:.0}px", shift.get())
            >
                {text}
            </span>
        </span>
    }
}

#[component]
pub fn Field(
    #[prop(into)] label: String,
    #[prop(into)] id: String,
    #[prop(optional, into)] hint: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=cn(["grid gap-1.5", class.as_str()])>
            <span class="flex items-center gap-1.5">
                <label for=id class="text-sm font-medium text-fg">{label}</label>
                {hint.map(|h| view! { <Help text=h /> })}
            </span>
            {children()}
            {move || error.get().map(|e| view! { <p class="text-xs text-negative-fg">{e}</p> })}
        </div>
    }
}

#[component]
pub fn Checkbox(
    checked: Signal<bool>,
    on_change: Callback<bool>,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            role="checkbox"
            aria-label=label
            aria-checked=move || checked.get().to_string()
            data-state=move || if checked.get() { "checked" } else { "unchecked" }
            disabled=move || disabled.get()
            class="flex size-4 shrink-0 items-center justify-center rounded-[4px] border border-fg-muted bg-card-strong data-[state=checked]:border-contrast data-[state=checked]:bg-contrast data-[state=checked]:text-fg-on-contrast focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50"
            on:click=move |_| on_change.run(!checked.get_untracked())
        >
            {move || checked.get().then(|| view! { <Lucide icon=Icon::Check size=12 stroke=3.0 /> })}
        </button>
    }
}

/// The names in a comma list, trimmed, without blanks.
pub fn list_names(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `names` with `name` switched: removed when present (any letter case),
/// added at the end otherwise.
pub fn toggle_name(names: &[String], name: &str) -> Vec<String> {
    let same = |n: &String| n.eq_ignore_ascii_case(name);
    if names.iter().any(same) {
        names.iter().filter(|n| !same(n)).cloned().collect()
    } else {
        names.iter().cloned().chain([name.to_owned()]).collect()
    }
}

/// Pick several of `options` as chips. `value` stays the comma list the
/// forms save; a saved name that is no longer an option keeps its chip.
#[component]
pub fn MultiSelect(
    value: RwSignal<String>,
    options: Vec<String>,
    #[prop(into)] label: String,
    #[prop(optional, into)] id: String,
) -> impl IntoView {
    // A long list shows what is chosen and a search box for the rest.
    let long = options.len() > LONG_LIST;
    let options = StoredValue::new(options);
    let query = RwSignal::new(String::new());
    let chips = move || {
        let chosen = list_names(&value.get());
        let mut all = options.get_value();
        for name in &chosen {
            if !all.iter().any(|o| o.eq_ignore_ascii_case(name)) {
                all.push(name.clone());
            }
        }
        let shown = shown_names(&all, &chosen, long.then(|| query.get()).as_deref());
        shown
            .into_iter()
            .map(|name| {
                let on = chosen.iter().any(|c| c.eq_ignore_ascii_case(&name));
                let text = name.clone();
                view! {
                    <button
                        type="button"
                        aria-pressed=on.to_string()
                        class=cn([patterns::CHIP, if on { patterns::CHIP_ON } else { patterns::CHIP_OFF }])
                        on:click=move |_| {
                            let next = toggle_name(&list_names(&value.get_untracked()), &name);
                            value.set(next.join(", "));
                        }
                    >
                        {on.then(|| view! { <Lucide icon=Icon::Check size=12 stroke=3.0 /> })}
                        {text}
                    </button>
                }
            })
            .collect_view()
    };
    let search = long.then(|| {
        let placeholder = format!("Search {} to add", options.with_value(Vec::len));
        view! {
            <input
                type="search"
                class=cn([CONTROL, "h-8 max-w-xs basis-full"])
                placeholder=placeholder
                aria-label=format!("Search {label}")
                prop:value=move || query.get()
                on:input=move |ev| query.set(event_target_value(&ev))
            />
        }
    });
    view! {
        <div id=id role="group" aria-label=label.clone() class="flex flex-wrap gap-1.5">
            {search}
            {chips}
            {move || {
                (options.with_value(Vec::is_empty) && list_names(&value.get()).is_empty())
                    .then(|| view! { <p class="text-sm text-fg-muted">"Nothing to choose from yet."</p> })
            }}
        </div>
    }
}

/// More options than this and [`MultiSelect`] searches instead of listing.
pub(crate) const LONG_LIST: usize = 24;

/// The chips to show: all of them for a short list (`query` is `None`);
/// for a long one the chosen names, then the others matching `query`.
pub fn shown_names(all: &[String], chosen: &[String], query: Option<&str>) -> Vec<String> {
    let Some(query) = query else {
        return all.to_vec();
    };
    let query = query.trim().to_lowercase();
    let is_chosen = |n: &String| chosen.iter().any(|c| c.eq_ignore_ascii_case(n));
    let mut out: Vec<String> = all.iter().filter(|n| is_chosen(n)).cloned().collect();
    if !query.is_empty() {
        out.extend(
            all.iter()
                .filter(|n| !is_chosen(n) && n.to_lowercase().contains(&query))
                .cloned(),
        );
    }
    out
}

/// The site's `SegmentedControl`: a pill of mutually exclusive options.
#[component]
pub fn SegmentedControl(
    value: Signal<String>,
    on_change: Callback<String>,
    items: Vec<(String, String)>,
    #[prop(into)] label: String,
    #[prop(optional)] small: bool,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let size = if small { "h-7 px-3 text-xs" } else { "h-8" };
    view! {
        <div
            role="group"
            aria-label=label
            class=cn([
                "glass-card inline-flex items-center gap-1 rounded-pill border border-border bg-card-muted p-1",
                class.as_str(),
            ])
        >
            {items
                .into_iter()
                .map(|(v, l)| {
                    let on = {
                        let v = v.clone();
                        move || value.get() == v
                    };
                    let on2 = on.clone();
                    view! {
                        <button
                            type="button"
                            aria-pressed=move || on().to_string()
                            data-state=move || if on2() { "on" } else { "off" }
                            class=cn([
                                "inline-flex items-center gap-1.5 rounded-pill px-3.5 text-sm text-fg-muted transition-colors hover:text-fg data-[state=on]:bg-contrast data-[state=on]:text-fg-on-contrast focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                                size,
                            ])
                            on:click=move |_| on_change.run(v.clone())
                        >
                            {l}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// A row of pills, each standing on the page by itself.
pub const TABS_LIST: &str = "inline-flex items-center gap-1.5";
pub const TABS_TRIGGER: &str = "inline-flex min-h-10 items-center gap-2 rounded-pill border border-border bg-card-strong px-4 text-sm font-medium text-fg transition-colors hover:border-fg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring data-[state=active]:border-contrast data-[state=active]:bg-contrast data-[state=active]:text-fg-on-contrast";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Current,
    Upcoming,
}

pub fn step_class(state: StepState) -> String {
    let state = match state {
        StepState::Done => "border-border text-fg",
        StepState::Current => "border-accent bg-accent-soft text-accent",
        StepState::Upcoming => "border-border text-fg-muted",
    };
    cn([
        "inline-flex min-h-8 items-center rounded-pill border px-3 text-xs font-medium transition-colors duration-150 ease-standard hover:border-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50",
        state,
    ])
}

/// A box opened over the page, for something to read or answer; what is
/// edited opens in a [`SidePanel`] instead. `on_close` runs on the backdrop, the close
/// button and Escape. The caller renders it only while it is open.
#[component]
pub fn Popup(
    #[prop(into)] title: String,
    #[prop(optional, into)] description: Option<String>,
    #[prop(optional, into)] class: String,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    let label = title.clone();
    // Escape closes it wherever focus is, not only inside the box.
    let handle = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" {
            // Taken: a side panel under the box stays open.
            e.prevent_default();
            on_close.run(());
        }
    });
    on_cleanup(move || handle.remove());
    view! {
        <div
            class="fixed inset-0 z-50 flex overflow-y-auto overscroll-contain bg-[oklch(0.18_0.012_260/0.6)] p-4"
            on:click=move |_| on_close.run(())
        >
            <div
                role="dialog"
                aria-modal="true"
                aria-label=label
                class=cn([
                    "popup relative m-auto grid w-[min(94vw,36rem)] gap-6 rounded-xl border border-border bg-card-strong p-6 text-fg shadow-pop sm:p-8",
                    class.as_str(),
                ])
                on:click=move |e| e.stop_propagation()
            >
                <div class="grid gap-1.5 pr-10">
                    <h2 class="text-lg font-semibold">{title}</h2>
                    {description.map(|d| view! { <p class="text-sm text-fg-muted">{d}</p> })}
                </div>
                {children()}
                <button
                    type="button"
                    aria-label="Close"
                    class=format!("absolute right-4 top-4 {}", button_class(Variant::Ghost, Size::IconSm))
                    on:click=move |_| on_close.run(())
                >
                    <Lucide icon=Icon::X size=16 />
                </button>
            </div>
        </div>
    }
}

pub const TABLE: &str = "group/table w-full border-collapse text-sm text-fg";
pub const TH: &str = "px-2 pb-2 text-eyebrow font-semibold tracking-eyebrow text-fg-muted";
pub const TH_NUM: &str =
    "px-2 pb-2 text-eyebrow font-semibold tracking-eyebrow text-fg-muted text-right tabular-nums";
pub const TROW: &str = "border-t border-line";
pub const TCELL: &str = "px-2 py-2.5 align-top group-data-[density=sm]/table:py-1.5";
pub const TCELL_NUM: &str = "px-2 py-2.5 align-top group-data-[density=sm]/table:py-1.5 text-right tabular-nums whitespace-nowrap";
pub const TABLE_CONTAINER: &str = "w-full overflow-x-auto rounded-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

/// The one table: ruled rows in the app's type. `density` "sm" or "md" sets
/// how tight its rows are.
#[component]
pub fn Table(
    #[prop(optional, into)] class: String,
    #[prop(optional)] density: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    view! { <table class=cn([TABLE, class.as_str()]) data-density=density>{children()}</table> }
}

#[component]
pub fn MonthSwitcher(
    month: Signal<String>,
    on_change: Callback<String>,
    #[prop(optional, into)] min: Option<String>,
    #[prop(optional, into)] max: Option<String>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let previous = move || format::add_months(&month.get(), -1);
    let next = move || format::add_months(&month.get(), 1);
    view! {
        <div class=cn(["inline-flex items-center gap-2", class.as_str()])>
            <button
                type="button"
                aria-label="Previous month"
                class=button_class(Variant::Secondary, Size::IconSm)
                disabled=move || min.as_ref().is_some_and(|m| previous() < *m)
                on:click=move |_| on_change.run(previous())
            >
                <Lucide icon=Icon::ChevronLeft size=16 />
            </button>
            <span aria-live="polite" class="min-w-32 text-center text-sm font-semibold">
                {move || format::month_long(&month.get())}
            </span>
            <button
                type="button"
                aria-label="Next month"
                class=button_class(Variant::Secondary, Size::IconSm)
                disabled=move || max.as_ref().is_some_and(|m| next() > *m)
                on:click=move |_| on_change.run(next())
            >
                <Lucide icon=Icon::ChevronRight size=16 />
            </button>
        </div>
    }
}

#[cfg(test)]
mod help_tests {
    use super::help_shift;

    #[test]
    fn a_help_note_stays_on_the_screen() {
        // Room to the right: it begins a little left of its mark.
        assert_eq!(help_shift(300.0, 1200.0), -12.0);
        // At the right edge it is moved left until all of it shows.
        assert_eq!(help_shift(1180.0, 1200.0), 1200.0 - 256.0 - 8.0 - 1180.0);
        // At the left edge it keeps a margin.
        assert_eq!(help_shift(4.0, 1200.0), 4.0);
        // On a phone it is as wide as the screen allows.
        assert_eq!(help_shift(200.0, 240.0), 8.0 - 200.0);
    }
}
