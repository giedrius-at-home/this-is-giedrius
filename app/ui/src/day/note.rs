//! What the owner can and cannot do these days: one note, read here and
//! edited in place, that every app's helper is told.

use calendar_types::GeneralNote;
use leptos::prelude::*;
use serde_json::json;

use super::state;
use crate::api::{NoArgs, load, send};
use crate::dates::day_label;
use crate::ds::patterns::{ACTIONS, ERROR_LINE, HINT, MUTED};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Icon, Lucide, Size,
    Skeleton, TEXT_AREA, Variant,
};

fn side(label: &'static str, icon: Icon, text: String) -> impl IntoView {
    (!text.is_empty()).then(|| {
        view! {
            <div class="grid gap-1">
                <dt class="flex items-center gap-1.5 text-sm font-semibold"><Lucide icon size=15 />{label}</dt>
                <dd class="whitespace-pre-line break-words text-sm">{text}</dd>
            </div>
        }
    })
}

#[component]
fn Form(note: GeneralNote, editing: RwSignal<bool>) -> impl IntoView {
    let app = state();
    let can = RwSignal::new(note.can);
    let cannot = RwSignal::new(note.cannot);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    Effect::new(move |_| {
        if error.get().is_some() {
            busy.set(false);
        }
    });
    let save = move |_| {
        error.set(None);
        busy.set(true);
        let note = json!({ "can": can.get_untracked(), "cannot": cannot.get_untracked() });
        send::<GeneralNote>("calendar_save_note", note, app.revision, error, move |_| {
            editing.set(false);
        });
    };
    let area = |id: &'static str, value: RwSignal<String>, example: &'static str| {
        view! {
            <textarea
                id=id
                class=TEXT_AREA
                rows="3"
                maxlength=GeneralNote::MAX.to_string()
                placeholder=example
                prop:value=move || value.get()
                on:input=move |e| value.set(event_target_value(&e))
            ></textarea>
        }
    };
    view! {
        <div class="grid gap-4">
            <Field label="I can" id="note-can">
                {area("note-can", can, "Walk and swim, study an hour in the evening")}
            </Field>
            <Field label="I can't" id="note-cannot">
                {area("note-cannot", cannot, "Lift heavy until my wrist is better, eat dairy")}
            </Field>
            {move || error.get().map(|why| view! { <p role="alert" class=ERROR_LINE>{why}</p> })}
            <div class=ACTIONS>
                <Button disabled=busy on_click=Callback::new(save)>"Save"</Button>
                <Button variant=Variant::Secondary disabled=busy on_click=Callback::new(move |_| editing.set(false))>"Cancel"</Button>
            </div>
        </div>
    }
}

#[component]
pub fn Note() -> impl IntoView {
    let app = state();
    let note = load::<GeneralNote, _>("calendar_note", move || {
        app.revision.track();
        NoArgs {}
    });
    let editing = RwSignal::new(false);
    let shown = move || match note.data.get() {
        None => view! { <Skeleton class="h-24 rounded-xl" /> }.into_any(),
        Some(Err(why)) => view! { <p role="alert" class=ERROR_LINE>{why}</p> }.into_any(),
        Some(Ok(note)) if editing.get() => view! { <Form note editing /> }.into_any(),
        Some(Ok(note)) if note.is_empty() => view! {
            <p class=MUTED>"Nothing written yet."</p>
        }
        .into_any(),
        Some(Ok(note)) => view! {
            <dl class="grid gap-4">
                {side("I can", Icon::CircleCheck, note.can)}
                {side("I can't", Icon::CircleX, note.cannot)}
            </dl>
            <p class=format!("mt-3 {HINT}")>{format!("Saved {}", day_label(&note.updated_on))}</p>
        }
        .into_any(),
    };
    let ready = move || !editing.get() && matches!(note.data.get(), Some(Ok(_)));
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"What I can and can't do"</CardTitle>
                    <CardDescription>"True for every day until you change it. The daily brief and email, the meal ideas, the week in Move and the tutor go by it."</CardDescription>
                </div>
                {move || ready().then(|| view! {
                    <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| editing.set(true))>"Edit"</Button>
                })}
            </CardHeader>
            {shown}
        </Card>
    }
}
