//! The one dropdown: a native select with the app's look and chevron.

use leptos::prelude::*;

use super::patterns::{SELECT_CHEVRON, SELECT_WRAP};
use super::{CONTROL, Icon, Lucide, cn};

/// A select whose `<option>`s are its children; for forms that need their own
/// placeholder or disabled option. [`super::Select`] and [`Choice`] build on it.
#[component]
pub fn SelectBox(
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_change: Callback<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: MaybeProp<String>,
    #[prop(optional, into)] name: MaybeProp<String>,
    #[prop(optional, into)] label: MaybeProp<String>,
    #[prop(optional, into)] title: MaybeProp<String>,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] disabled: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=SELECT_WRAP>
            <select
                id=move || id.get()
                name=move || name.get()
                aria-label=move || label.get()
                title=move || title.get()
                required=required
                class=cn([CONTROL, "appearance-none pr-9", class.as_str()])
                disabled=move || disabled.get()
                on:change=move |e| {
                    let _ = on_change.try_run(event_target_value(&e));
                }
                prop:value=move || value.get()
            >
                {children()}
            </select>
            <span aria-hidden="true" class=SELECT_CHEVRON>
                <Lucide icon=Icon::ChevronDown size=16 />
            </span>
        </div>
    }
}

/// A select over (value, label, disabled) triples that reports the picked value.
#[component]
pub fn Choice(
    #[prop(into)] value: Signal<String>,
    #[prop(into)] options: Signal<Vec<(String, String, bool)>>,
    on_change: Callback<String>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] id: MaybeProp<String>,
    #[prop(optional, into)] label: MaybeProp<String>,
    #[prop(optional, into)] title: MaybeProp<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
) -> impl IntoView {
    view! {
        <SelectBox value on_change class id label title disabled>
            {move || {
                let current = value.get();
                options
                    .get()
                    .into_iter()
                    .map(|(v, l, off)| {
                        let selected = v == current;
                        view! { <option value=v selected=selected disabled=off>{l}</option> }
                    })
                    .collect_view()
            }}
        </SelectBox>
    }
}
