//! Move's small figures, built from the design system's tokens: a score as
//! a ring, a whole cut into its parts, and a labelled bar with an aim on
//! it. They stand where a sentence or a table row used to carry a number.
//!
//! Colour follows the thing, never its rank: a group of kinds has one
//! chart colour everywhere ([`group_color`]). The status colours are kept
//! for standings, and always come with the standing in words.

use leptos::prelude::*;
use move_types::{Verdict, food_kind_group};

use crate::ds::{Badge, Help, Tone, cn};

/// The chart colour of a group of kinds ([`move_types::FOOD_GROUPS`]).
pub fn group_color(group: &str) -> &'static str {
    match group {
        "plants" => "var(--ds-chart-2)",
        "protein" => "var(--ds-chart-1)",
        "starches" => "var(--ds-chart-6)",
        "fats" => "var(--ds-chart-3)",
        "treats" => "var(--ds-chart-4)",
        "drinks" => "var(--ds-chart-5)",
        _ => "var(--ds-chart-limit)",
    }
}

/// The colour of a kind of food: its group's.
pub fn kind_color(kind: &str) -> &'static str {
    group_color(food_kind_group(kind))
}

/// The standing of a score out of 100.
pub fn score_verdict(score: u32) -> Verdict {
    match score {
        80.. => Verdict::OnTrack,
        50..80 => Verdict::Close,
        _ => Verdict::Off,
    }
}

pub fn verdict_tone(verdict: Verdict) -> Tone {
    match verdict {
        Verdict::OnTrack => Tone::Positive,
        Verdict::Close => Tone::Warning,
        Verdict::Off => Tone::Negative,
    }
}

/// How much of `whole` `part` is, 0 to 1; 0 when there is no whole.
pub fn share_of(part: f64, whole: f64) -> f64 {
    if whole > 0.0 && part.is_finite() {
        (part / whole).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn percent(share: f64) -> String {
    format!("{:.2}%", share.clamp(0.0, 1.0) * 100.0)
}

/// A colour swatch before a name.
#[component]
pub fn Dot(#[prop(into)] color: String) -> impl IntoView {
    view! { <span aria-hidden="true" class="size-2.5 shrink-0 rounded-[3px]" style:background-color=color></span> }
}

/// A score out of 100 as a ring, the figure in its middle and its
/// standing in words beside it.
#[component]
pub fn ScoreRing(
    score: u32,
    /// What is scored ("Day score").
    #[prop(into)]
    label: String,
    #[prop(default = 104)] size: u32,
    /// The day is still going: the score is what is earned so far, and is
    /// not judged as a whole day would be.
    #[prop(optional)]
    so_far: bool,
) -> impl IntoView {
    let verdict = score_verdict(score);
    let stroke = match verdict {
        _ if so_far => "stroke-accent",
        Verdict::OnTrack => "stroke-positive",
        Verdict::Close => "stroke-warning",
        Verdict::Off => "stroke-negative",
    };
    let (standing, tone) = if so_far {
        ("So far", Tone::Outline)
    } else {
        (verdict.label(), verdict_tone(verdict))
    };
    let radius = 42.0_f64;
    let around = 2.0 * std::f64::consts::PI * radius;
    let drawn = around * f64::from(score.min(100)) / 100.0;
    view! {
        <div class="flex items-center gap-4">
            <div
                class="relative shrink-0"
                style=format!("width:{size}px;height:{size}px")
                role="img"
                aria-label=format!("{label}: {score} of 100, {}", standing.to_lowercase())
            >
                <svg viewBox="0 0 100 100" class="size-full -rotate-90">
                    <circle cx="50" cy="50" r="42" fill="none" stroke-width="9" class="stroke-soft"></circle>
                    <circle
                        cx="50"
                        cy="50"
                        r="42"
                        fill="none"
                        stroke-width="9"
                        stroke-linecap="round"
                        stroke-dasharray=format!("{drawn:.2} {around:.2}")
                        class=stroke
                    ></circle>
                </svg>
                <div class="absolute inset-0 grid place-content-center text-center">
                    <strong class="text-2xl font-semibold tabular-nums leading-none tracking-tight">{score}</strong>
                    <span class="mt-0.5 text-eyebrow text-fg-muted">"of 100"</span>
                </div>
            </div>
            <div class="grid min-w-0 justify-items-start gap-1.5">
                <span class="text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted">{label}</span>
                <Badge tone=tone>{standing}</Badge>
            </div>
        </div>
    }
}

/// A whole cut into its parts: one bar, a segment each, and under it every
/// part by name with its figure. Parts of nothing are left out.
#[component]
pub fn ShareBar(
    /// What the whole is, for a screen reader.
    #[prop(into)]
    label: String,
    /// (name, size, colour, the figure as it reads: "3.2", "24%").
    parts: Vec<(String, f64, String, String)>,
) -> impl IntoView {
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(_, size, _, _)| *size > 0.0)
        .collect();
    let segments = parts
        .iter()
        .map(|(name, size, color, figure)| {
            view! {
                <div
                    class="min-w-1 basis-0 rounded-[2px]"
                    style=format!("flex-grow:{size};background:{color}")
                    title=format!("{name}: {figure}")
                ></div>
            }
        })
        .collect_view();
    let legend = parts
        .into_iter()
        .map(|(name, _, color, figure)| {
            view! {
                <li class="flex items-center gap-1.5">
                    <Dot color />
                    <span>{name}</span>
                    <span class="font-medium tabular-nums text-fg">{figure}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="grid gap-2" role="group" aria-label=label>
            <div class="flex h-3 gap-0.5 overflow-hidden rounded-pill" aria-hidden="true">{segments}</div>
            <ul class="m-0 flex list-none flex-wrap gap-x-4 gap-y-1 p-0 text-xs text-fg-muted">{legend}</ul>
        </div>
    }
}

/// A name, a bar and its figure: how much of something there is, with the
/// aim as a line across the bar when there is one.
#[component]
pub fn Meter(
    #[prop(into)] label: String,
    /// The figure at the far side ("1.5 of 2", "3 days").
    #[prop(into)]
    value: String,
    /// How full the bar is, 0 to 1.
    share: f64,
    /// Where the aim is on the bar, 0 to 1.
    #[prop(optional)]
    mark: Option<f64>,
    /// The bar's own colour (a group's); the accent without one.
    #[prop(optional, into)]
    color: Option<String>,
    /// A standing, in its colour and in words. Takes the place of `color`.
    #[prop(optional_no_strip)]
    verdict: Option<Verdict>,
    /// A swatch before the name, in the bar's colour.
    #[prop(optional)]
    dot: bool,
    /// Why, behind an info mark.
    #[prop(optional, into)]
    help: Option<String>,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let fill = match verdict {
        Some(Verdict::OnTrack) => "var(--ds-positive)".to_owned(),
        Some(Verdict::Close) => "var(--ds-warning)".to_owned(),
        Some(Verdict::Off) => "var(--ds-negative)".to_owned(),
        None => color.unwrap_or_else(|| "var(--ds-accent)".to_owned()),
    };
    let spoken = match verdict {
        Some(v) => format!("{label}: {value}, {}", v.label().to_lowercase()),
        None => format!("{label}: {value}"),
    };
    view! {
        <div class=cn(["grid min-w-0 gap-1", class.as_str()]) role="img" aria-label=spoken>
            <div class="flex items-center justify-between gap-3 text-sm">
                <span class="flex min-w-0 items-center gap-1.5 font-medium">
                    {dot.then(|| view! { <Dot color=fill.clone() /> })}
                    <span class="truncate" title=label.clone()>{label.clone()}</span>
                    {help.map(|text| view! { <Help text /> })}
                </span>
                <span class="flex shrink-0 items-center gap-2 text-xs tabular-nums text-fg-muted">
                    {value}
                    {verdict.map(|v| view! { <Badge tone=verdict_tone(v) class="px-2 py-0">{v.label()}</Badge> })}
                </span>
            </div>
            <div class="relative py-0.5" aria-hidden="true">
                <div class="h-2 overflow-hidden rounded-pill bg-soft">
                    <div class="h-full rounded-pill" style=format!("width:{};background:{fill}", percent(share))></div>
                </div>
                {mark.map(|at| view! {
                    <div class="absolute inset-y-0 w-0.5 -translate-x-1/2 rounded-pill bg-fg/60" style:left=percent(at)></div>
                })}
            </div>
        </div>
    }
}

/// Meters side by side from a phone's width up.
pub const METERS: &str =
    "grid grid-cols-[minmax(0,1fr)] gap-x-8 gap-y-3 sm:grid-cols-[repeat(2,minmax(0,1fr))]";

/// A small heading over a figure inside a card.
pub const FIGURE_TITLE: &str = "text-eyebrow font-bold uppercase tracking-eyebrow text-fg-muted";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_keeps_its_colour_and_a_score_its_standing() {
        assert_eq!(kind_color("vegetables"), group_color("plants"));
        assert_eq!(kind_color("cheese"), group_color("protein"));
        assert_ne!(group_color("plants"), group_color("treats"));
        assert_eq!(kind_color("made_up"), group_color(""));
        assert_eq!(score_verdict(80), Verdict::OnTrack);
        assert_eq!(score_verdict(79), Verdict::Close);
        assert_eq!(score_verdict(49), Verdict::Off);
    }

    #[test]
    fn shares_stay_between_nothing_and_all() {
        assert_eq!(share_of(1.0, 4.0), 0.25);
        assert_eq!(share_of(9.0, 4.0), 1.0);
        assert_eq!(share_of(1.0, 0.0), 0.0);
        assert_eq!(share_of(f64::NAN, 4.0), 0.0);
        assert_eq!(percent(0.5), "50.00%");
    }
}
