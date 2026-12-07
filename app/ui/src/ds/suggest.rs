//! Suggestions to pick from (the categories Money suggests for a
//! transaction): a card each, whose text wraps inside it instead of running
//! off a phone's screen, one column on a phone and two from `sm`.

use leptos::prelude::*;

use super::{Size, Variant, button_class, cn};

/// The cards of a set of suggestions.
pub const SUGGESTION_GRID: &str = "grid min-w-0 gap-2 sm:grid-cols-2";

/// One suggestion's card, over the button's look.
const OPTION: &str = "h-auto min-h-14 w-full min-w-0 justify-start gap-3 whitespace-normal rounded-lg px-3 py-2.5 text-left";

/// The round mark before a suggestion: its rank, or a sign.
const LEAD: &str = "grid size-6 flex-none place-items-center rounded-pill bg-accent-soft text-xs font-bold text-accent";

/// One suggestion: its name (two lines at most, the whole of it in the
/// tooltip), a line of detail under it, and a figure at the far side.
#[component]
pub fn Suggestion(
    #[prop(into)] title: String,
    /// Under the title, in small print ("Poultry · Vegetables").
    #[prop(optional, into)]
    detail: Option<String>,
    /// In the round mark before the title ("1", "+").
    #[prop(optional, into)]
    lead: Option<String>,
    /// At the far side ("92%").
    #[prop(optional, into)]
    trail: Option<String>,
    /// The one picked.
    #[prop(optional, into)]
    chosen: Signal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
    on_pick: Callback<()>,
) -> impl IntoView {
    let tooltip = title.clone();
    view! {
        <button
            type="button"
            class=move || cn([
                button_class(if chosen.get() { Variant::Primary } else { Variant::Secondary }, Size::Md).as_str(),
                OPTION,
            ])
            aria-pressed=move || chosen.get().to_string()
            disabled=move || disabled.get()
            title=tooltip
            on:click=move |_| on_pick.run(())
        >
            {lead.map(|lead| view! { <span class=LEAD aria-hidden="true">{lead}</span> })}
            <span class="grid min-w-0 flex-1 gap-0.5">
                <span class="line-clamp-2 break-words">{title}</span>
                {detail.map(|detail| view! { <span class="line-clamp-2 break-words text-xs font-normal opacity-70">{detail}</span> })}
            </span>
            {trail.map(|trail| view! { <span class="flex-none text-xs tabular-nums opacity-80">{trail}</span> })}
        </button>
    }
}
