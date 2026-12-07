//! Suggestions to pick from, shared by Money (the categories suggested for
//! a transaction) and Move (food to log again): a card each, whose text
//! wraps inside it instead of running off a phone's screen, one column on a
//! phone and two from `sm`.

use leptos::prelude::*;

use super::patterns::Disclosure;
use super::{Size, Variant, button_class, cn};

/// The cards of a set of suggestions.
pub const SUGGESTION_GRID: &str = "grid min-w-0 gap-2 sm:grid-cols-2";

/// One suggestion's card, over the button's look.
const OPTION: &str = "h-auto min-h-14 w-full min-w-0 justify-start gap-3 whitespace-normal rounded-lg px-3 py-2.5 text-left";

/// The round mark before a suggestion: its rank, or a sign.
const LEAD: &str = "grid size-6 flex-none place-items-center rounded-pill bg-accent-soft text-xs font-bold text-accent";

/// The first of `count` suggestions that show at once; the rest wait under
/// "N more".
pub fn shown_first(count: usize, first: usize) -> usize {
    // One left over is not worth a fold.
    if count <= first + 1 { count } else { first }
}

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

/// A set of suggestions: the first few, and the rest folded under "N more"
/// so a long list does not push the page away on a phone.
#[component]
pub fn Suggestions(
    /// What the set is, for a screen reader.
    #[prop(into)]
    label: String,
    /// How many show before the fold.
    #[prop(default = usize::MAX)]
    first: usize,
    mut items: Vec<AnyView>,
) -> impl IntoView {
    let rest = items.split_off(shown_first(items.len(), first));
    let more = rest.len();
    view! {
        <div class="grid min-w-0 gap-2">
            <div class=SUGGESTION_GRID role="group" aria-label=label.clone()>{items}</div>
            {(more > 0).then(|| view! {
                <Disclosure summary=format!("{more} more") summary_class="text-xs font-medium text-fg-muted">
                    <div class=cn([SUGGESTION_GRID, "mt-2"]) role="group" aria-label=format!("{label}, more")>{rest}</div>
                </Disclosure>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::shown_first;

    #[test]
    fn a_long_set_folds_and_a_short_one_does_not() {
        assert_eq!(shown_first(3, 4), 3);
        assert_eq!(shown_first(5, 4), 5);
        assert_eq!(shown_first(10, 4), 4);
        assert_eq!(shown_first(2, usize::MAX - 1), 2);
    }
}
