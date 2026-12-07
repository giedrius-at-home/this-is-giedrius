//! Move → Gym: log a session by ticking what was done, starting from the
//! last session of the same kind (no typing); or, when asked for, describe
//! it in your own words (the server has Mistral turn "what did you do" into
//! exercises and sets) or type one exercise by hand. See the day's workout,
//! earlier ones, and how one exercise has gone over time.

use std::sync::Arc;

use leptos::prelude::*;
use move_types::{
    Exercise, ExerciseDay, KnownExercise, Load, QuickSession, SESSION_KINDS, SessionAnswers,
    Set as LiftSet, Workout, number, sets_text,
};
use serde_json::json;

use super::today::Unavailable;
use super::{Refusal, day_label, send, state};
use crate::api::load;
use crate::ds::charts::{Line, LineChart, Series};
use crate::ds::patterns::{ACTIONS, CHIPS, FIELD_ROW, HINT, MUTED, SECTION_GRID};
use crate::ds::{
    Button, CONTROL, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Icon, Input,
    Lucide, Select, Size, Skeleton, StepState, Variant, step_class,
};

/// One set being typed: (key, repetitions, kilograms).
type Row = (u32, RwSignal<String>, RwSignal<String>);

#[derive(Clone, Copy)]
struct Form {
    date: RwSignal<String>,
    /// The exercise being changed; empty while adding a new one.
    id: RwSignal<String>,
    name: RwSignal<String>,
    load: RwSignal<String>,
    note: RwSignal<String>,
    rows: RwSignal<Vec<Row>>,
    next: StoredValue<u32>,
    error: RwSignal<Option<String>>,
}

impl Form {
    fn new(date: String) -> Self {
        let form = Self {
            date: RwSignal::new(date),
            id: RwSignal::new(String::new()),
            name: RwSignal::new(String::new()),
            load: RwSignal::new(Load::Weight.id().to_owned()),
            note: RwSignal::new(String::new()),
            rows: RwSignal::new(Vec::new()),
            next: StoredValue::new(0),
            error: RwSignal::new(None),
        };
        form.set_rows(&[]);
        form
    }

    fn row(&self, reps: &str, kg: &str) -> Row {
        let key = self.next.get_value();
        self.next.set_value(key + 1);
        (
            key,
            RwSignal::new(reps.to_owned()),
            RwSignal::new(kg.to_owned()),
        )
    }

    /// The rows for `sets`; one empty row for none.
    fn set_rows(&self, sets: &[LiftSet]) {
        let rows = if sets.is_empty() {
            vec![self.row("", "")]
        } else {
            sets.iter()
                .map(|s| self.row(&s.reps.to_string(), &number(s.kg)))
                .collect()
        };
        self.rows.set(rows);
    }

    /// Another set like the last one.
    fn add_row(&self) {
        let last = self.rows.with_untracked(|r| {
            r.last()
                .map(|(_, reps, kg)| (reps.get_untracked(), kg.get_untracked()))
        });
        let (reps, kg) = last.unwrap_or_default();
        let row = self.row(&reps, &kg);
        self.rows.update(|r| r.push(row));
    }

    fn fill(&self, exercise: &Exercise) {
        self.id.set(exercise.id.clone());
        self.name.set(exercise.name.clone());
        self.load.set(exercise.load.id().to_owned());
        self.note.set(exercise.note.clone());
        self.set_rows(&exercise.sets);
        self.error.set(None);
    }

    fn clear(&self) {
        self.fill(&Exercise::default());
    }

    /// What the form holds, or why it cannot be saved.
    fn exercise(&self) -> Result<Exercise, String> {
        let load = Load::from_id(&self.load.get_untracked()).unwrap_or_default();
        let mut sets = Vec::new();
        for (i, (_, reps, kg)) in self.rows.get_untracked().iter().enumerate() {
            let reps_text = reps.get_untracked();
            if reps_text.trim().is_empty() && kg.get_untracked().trim().is_empty() {
                continue;
            }
            let reps = reps_text
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    format!("Set {}: enter the repetitions as a whole number.", i + 1)
                })?;
            let kg = match load {
                Load::Body => 0.0,
                _ => super::number(&kg.get_untracked())?.unwrap_or(0.0),
            };
            sets.push(LiftSet { reps, kg });
        }
        Ok(Exercise {
            id: self.id.get_untracked(),
            name: self.name.get_untracked(),
            load,
            sets,
            note: self.note.get_untracked(),
        })
    }
}

fn load_options() -> Vec<(String, String)> {
    Load::ALL
        .into_iter()
        .map(|l| (l.id().to_owned(), l.label().to_owned()))
        .collect()
}

#[component]
fn ExerciseForm(
    form: Form,
    known: Signal<Vec<KnownExercise>>,
    /// Whether the form was opened to add an exercise by hand.
    by_hand: RwSignal<bool>,
) -> impl IntoView {
    let saving = RwSignal::new(false);
    // Picking an exercise done before brings back what was done last time.
    let recall = move |name: &str| {
        if !form.id.get_untracked().is_empty() {
            return;
        }
        let found = known.with_untracked(|k| {
            k.iter()
                .find(|k| k.name.eq_ignore_ascii_case(name.trim()))
                .cloned()
        });
        if let Some(k) = found {
            form.load.set(k.load.id().to_owned());
            form.set_rows(&k.last_sets);
        }
    };
    let save = move |_| {
        let exercise = match form.exercise() {
            Ok(e) => e,
            Err(why) => return form.error.set(Some(why)),
        };
        saving.set(true);
        let draft = json!({ "draft": { "date": form.date.get_untracked(), "exercise": exercise } });
        send::<Workout>("move_save_exercise", draft, form.error, move |_| {
            form.clear()
        });
        saving.set(false);
    };
    let body_weight = move || form.load.get() == Load::Body.id();
    view! {
        <div class="grid gap-4">
            <div class=FIELD_ROW>
                <Field label="Day" id="gym-date" class="basis-40">
                    <Input value=form.date id="gym-date" kind="date" />
                </Field>
                <Field label="Exercise" id="gym-name" class="min-w-0 flex-1 basis-56">
                    <input
                        id="gym-name"
                        class=CONTROL
                        list="gym-known"
                        placeholder="Pull ups"
                        autocomplete="off"
                        prop:value=move || form.name.get()
                        on:input=move |e| form.name.set(event_target_value(&e))
                        on:change=move |e| recall(&event_target_value(&e))
                    />
                    <datalist id="gym-known">
                        {move || known.get().into_iter().map(|k| view! { <option value=k.name></option> }).collect_view()}
                    </datalist>
                </Field>
                <Field label="Counted as" id="gym-load" class="basis-40" hint="\"kg help\" is for assisted machines and bands: less help is the better day.">
                    <Select value=form.load options=Signal::derive(load_options) id="gym-load" />
                </Field>
            </div>
            <div class="grid gap-2">
                <span class="text-sm font-medium">"Sets"</span>
                <For
                    each={move || form.rows.get().into_iter().enumerate().collect::<Vec<_>>()}
                    key=|(i, (key, _, _))| (*i, *key)
                    children=move |(i, (key, reps, kg))| view! {
                        <div class="flex items-center gap-2">
                            <span class="w-6 shrink-0 text-xs tabular-nums text-fg-muted">{i + 1}</span>
                            <Input value=reps kind="number" min="1" placeholder="Reps" label=format!("Set {} repetitions", i + 1) class="w-24" />
                            <span class="text-fg-muted">"×"</span>
                            <Input
                                value=kg
                                kind="number"
                                step="0.5"
                                min="0"
                                placeholder="kg"
                                label=format!("Set {} kilograms", i + 1)
                                class="w-24"
                                disabled=Signal::derive(body_weight)
                            />
                            <span class="text-xs text-fg-muted">{move || if body_weight() { "" } else { "kg" }}</span>
                            <Button
                                variant=Variant::Ghost
                                size=Size::IconSm
                                label=format!("Remove set {}", i + 1)
                                disabled=Signal::derive(move || form.rows.with(Vec::len) < 2)
                                on_click=Callback::new(move |_| form.rows.update(|r| r.retain(|(k, _, _)| *k != key)))
                            >
                                <Lucide icon=Icon::X size=14 />
                            </Button>
                        </div>
                    }
                />
                <div class=ACTIONS>
                    <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| form.add_row())>
                        <Lucide icon=Icon::Plus size=14 />
                        "Same set again"
                    </Button>
                    <span class=HINT>"Each set can have its own repetitions and weight."</span>
                </div>
            </div>
            <Field label="Note" id="gym-note">
                <Input value=form.note id="gym-note" placeholder="Optional: grip, tempo, how it felt" />
            </Field>
            <div class=ACTIONS>
                <Button on_click=Callback::new(save) disabled=Signal::derive(move || saving.get())>
                    {move || if form.id.get().is_empty() { "Add to the workout" } else { "Save changes" }}
                </Button>
                <Button variant=Variant::Ghost on_click=Callback::new(move |_| {
                    form.clear();
                    by_hand.set(false);
                })>
                    {move || if form.id.get().is_empty() { "Close" } else { "Cancel" }}
                </Button>
            </div>
            <Refusal error=form.error />
        </div>
    }
}

/// [`CONTROL`] for a few lines of text.
const TEXT_AREA: &str = "min-h-24 w-full rounded-sm border border-border bg-card-strong px-3 py-2 text-sm text-fg placeholder:text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50";

/// A workout the way the owner would say it: "Pull ups 3 × 8 @ 40 kg help, …".
fn said(workout: &Workout) -> String {
    workout
        .exercises
        .iter()
        .map(|e| format!("{} {}", e.name, sets_text(e.load, &e.sets)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The kinds offered, then the owner's own session names.
fn session_kinds(all: &[Workout]) -> Vec<String> {
    let mut kinds: Vec<String> = SESSION_KINDS.iter().map(|k| (*k).to_owned()).collect();
    for w in all {
        let title = w.title.trim();
        if !title.is_empty()
            && kinds.len() < SESSION_KINDS.len() + 6
            && !kinds.iter().any(|k| k.eq_ignore_ascii_case(title))
        {
            kinds.push(title.to_owned());
        }
    }
    kinds
}

/// The kind of session, picked by a tap; a second tap unpicks it.
#[component]
fn KindChips(
    kind: RwSignal<String>,
    workouts: Signal<Vec<Workout>>,
    #[prop(into)] label: String,
) -> impl IntoView {
    let kinds = Memo::new(move |_| workouts.with(|all| session_kinds(all)));
    view! {
        <div class="grid gap-1.5">
            <span class="text-sm font-medium">{label}</span>
            <div class=CHIPS role="group" aria-label="Kind of session">
                {move || kinds.get().into_iter().map(|name| {
                    let (shown, picked) = (name.clone(), name.clone());
                    let on = move || kind.with(|k| *k == name);
                    view! {
                        <button
                            type="button"
                            aria-pressed={let on = on.clone(); move || on().to_string()}
                            class={let on = on.clone(); move || step_class(if on() { StepState::Current } else { StepState::Upcoming })}
                            on:click=move |_| kind.update(|k| {
                                *k = if *k == picked { String::new() } else { picked.clone() };
                            })
                        >
                            {shown}
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

/// One tap on the weight of a set moves it this far.
const KG_STEP: f64 = 2.5;
/// A session holds this many sets of one exercise at most (the server's limit).
const MAX_SETS: usize = 30;
/// Exercises done before that are offered to add, at most.
const MAX_OFFERED: usize = 14;

/// One exercise of the session being ticked.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    key: u32,
    name: String,
    load: Load,
    /// Done today.
    on: bool,
    /// Its sets are being changed.
    open: bool,
    sets: Vec<LiftSet>,
}

/// Every set with `reps` more repetitions and `kg` more weight, within
/// what can be saved.
fn nudged(sets: &[LiftSet], reps: i32, kg: f64) -> Vec<LiftSet> {
    sets.iter()
        .map(|s| LiftSet {
            reps: s.reps.saturating_add_signed(reps).clamp(1, 1000),
            kg: (s.kg + kg).clamp(0.0, 1000.0),
        })
        .collect()
}

/// One set more (the last one again) or one fewer; never none.
fn resized(sets: &[LiftSet], more: bool) -> Vec<LiftSet> {
    let mut sets = sets.to_vec();
    if more {
        if let Some(last) = sets.last().copied().filter(|_| sets.len() < MAX_SETS) {
            sets.push(last);
        }
    } else if sets.len() > 1 {
        sets.pop();
    }
    sets
}

/// The last session of `kind` on another day than `date`: its day and
/// exercises.
fn last_of_kind(all: &[Workout], kind: &str, date: &str) -> Option<(String, Vec<Exercise>)> {
    if kind.is_empty() {
        return None;
    }
    all.iter()
        .find(|w| {
            w.title.trim().eq_ignore_ascii_case(kind) && w.date != date && !w.exercises.is_empty()
        })
        .map(|w| (w.date.clone(), w.exercises.clone()))
}

/// A pair of buttons that make `what` of `name` less or more.
fn stepper(what: &'static str, name: &str, change: Callback<bool>) -> impl IntoView + use<> {
    view! {
        <span class="inline-flex items-center gap-1">
            <Button variant=Variant::Secondary size=Size::IconSm label=format!("Less {what} for {name}")
                on_click=Callback::new(move |_| change.run(false))>
                <Lucide icon=Icon::Minus size=14 />
            </Button>
            <span class="min-w-9 text-center text-xs text-fg-muted">{what}</span>
            <Button variant=Variant::Secondary size=Size::IconSm label=format!("More {what} for {name}")
                on_click=Callback::new(move |_| change.run(true))>
                <Lucide icon=Icon::Plus size=14 />
            </Button>
        </span>
    }
}

/// The session by taps: pick the kind and last time's session of that kind
/// is laid out, every exercise ticked with the sets done then. Untick what
/// was skipped, nudge what changed, add others done before, log.
#[component]
fn QuickForm(
    date: RwSignal<String>,
    workouts: Signal<Vec<Workout>>,
    known: Signal<Vec<KnownExercise>>,
) -> impl IntoView {
    let kind = RwSignal::new(String::new());
    let went = RwSignal::new(String::new());
    let lines = RwSignal::new(Vec::<Entry>::new());
    let next = StoredValue::new(0u32);
    let error = RwSignal::new(None::<String>);
    let (busy, logged) = (RwSignal::new(false), RwSignal::new(false));
    let line = move |name: &str, load: Load, sets: &[LiftSet]| {
        let key = next.get_value();
        next.set_value(key + 1);
        Entry {
            key,
            name: name.to_owned(),
            load,
            on: true,
            open: false,
            sets: sets.to_vec(),
        }
    };
    let last = Memo::new(move |_| {
        let (kind, date) = (kind.get(), date.get());
        workouts.with(|all| last_of_kind(all, &kind, &date))
    });
    // Another kind (or its last session changing) lays the session out anew.
    Effect::new(move |_| {
        let from = last
            .get()
            .map(|(_, exercises)| exercises)
            .unwrap_or_default();
        lines.set(
            from.iter()
                .map(|e| line(&e.name, e.load, &e.sets))
                .collect(),
        );
    });
    // Exercises done before that are not in the session yet.
    let offered = Memo::new(move |_| {
        let inside: Vec<String> = lines.with(|all| all.iter().map(|l| l.name.clone()).collect());
        known.with(|known| {
            known
                .iter()
                .filter(|k| !k.last_sets.is_empty())
                .filter(|k| !inside.iter().any(|name| name.eq_ignore_ascii_case(&k.name)))
                .take(MAX_OFFERED)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let ticked = move || lines.with(|all| all.iter().filter(|l| l.on).count());
    let log = move |_| {
        let session = QuickSession {
            date: date.get_untracked(),
            kind: kind.get_untracked(),
            went: went.get_untracked(),
            exercises: lines.with_untracked(|all| {
                all.iter()
                    .filter(|l| l.on)
                    .map(|l| Exercise {
                        name: l.name.clone(),
                        load: l.load,
                        sets: l.sets.clone(),
                        ..Exercise::default()
                    })
                    .collect()
            }),
        };
        busy.set(true);
        logged.set(false);
        send::<Workout>(
            "move_save_session",
            json!({ "session": session }),
            error,
            move |_| {
                kind.set(String::new());
                went.set(String::new());
                lines.set(Vec::new());
                logged.set(true);
            },
        );
    };
    Effect::new(move |_| {
        workouts.track();
        error.track();
        busy.set(false);
    });
    view! {
        <div class="grid gap-5">
            <Field label="Day" id="quick-date" class="max-w-44">
                <Input value=date id="quick-date" kind="date" />
            </Field>
            <KindChips kind workouts label="What kind of session?" />
            <div class="grid gap-2">
                <p class=HINT>
                    {move || match (last.get(), kind.get().is_empty()) {
                        (Some((day, _)), _) => format!("As on {}. Untick what you skipped; open an exercise to change its sets.", day_label(&day)),
                        (None, true) => "Pick the kind to start from last time, or tap the exercises you did.".to_owned(),
                        (None, false) => "No earlier session of this kind: tap the exercises you did. Next time they are here.".to_owned(),
                    }}
                </p>
                <ul class="m-0 list-none p-0">
                    <For
                        each=move || lines.get()
                        key=|l| l.key
                        children=move |l| {
                            let key = l.key;
                            let name = l.name.clone();
                            let read = move || lines.with(|all| all.iter().find(|l| l.key == key).cloned());
                            let change = move |f: &dyn Fn(&mut Entry)| lines.update(|all| {
                                if let Some(l) = all.iter_mut().find(|l| l.key == key) {
                                    f(l);
                                }
                            });
                            let on = move || read().is_some_and(|l| l.on);
                            let open = move || read().is_some_and(|l| l.open);
                            let body = l.load == Load::Body;
                            view! {
                                <li class="border-t border-line py-2 first:border-t-0">
                                    <div class="flex items-center gap-2">
                                        <button
                                            type="button"
                                            role="checkbox"
                                            aria-checked=move || on().to_string()
                                            class="flex min-h-9 min-w-0 flex-1 items-center gap-2 rounded-sm text-left text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                                            on:click=move |_| change(&|l| l.on = !l.on)
                                        >
                                            <span
                                                data-state=move || if on() { "checked" } else { "unchecked" }
                                                class="flex size-5 shrink-0 items-center justify-center rounded-[4px] border border-fg-muted bg-card-strong data-[state=checked]:border-contrast data-[state=checked]:bg-contrast data-[state=checked]:text-fg-on-contrast"
                                            >
                                                {move || on().then(|| view! { <Lucide icon=Icon::Check size=14 stroke=3.0 /> })}
                                            </span>
                                            <span class=move || if on() { "min-w-0 truncate font-medium" } else { "min-w-0 truncate text-fg-muted line-through" }>
                                                {name.clone()}
                                            </span>
                                        </button>
                                        <button
                                            type="button"
                                            aria-expanded=move || open().to_string()
                                            aria-label=format!("Change the sets of {name}")
                                            class="inline-flex min-h-9 shrink-0 items-center gap-1 rounded-sm text-sm tabular-nums text-fg-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                                            on:click=move |_| change(&|l| l.open = !l.open)
                                        >
                                            {move || read().map(|l| sets_text(l.load, &l.sets))}
                                            <Lucide icon=Icon::ChevronDown size=14 />
                                        </button>
                                    </div>
                                    {move || open().then(|| view! {
                                        <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-2 pl-7">
                                            {stepper("sets", &name, Callback::new(move |more| change(&|l| l.sets = resized(&l.sets, more))))}
                                            {stepper("reps", &name, Callback::new(move |more| change(&|l| l.sets = nudged(&l.sets, if more { 1 } else { -1 }, 0.0))))}
                                            {(!body).then(|| stepper("kg", &name, Callback::new(move |more| change(&|l| {
                                                l.sets = nudged(&l.sets, 0, if more { KG_STEP } else { -KG_STEP });
                                            }))))}
                                        </div>
                                    })}
                                </li>
                            }
                        }
                    />
                </ul>
            </div>
            {move || {
                let offered = offered.get();
                (!offered.is_empty()).then(|| view! {
                    <div class="grid gap-1.5">
                        <span class="text-sm font-medium">"Also did"</span>
                        <div class=CHIPS>
                            {offered.into_iter().map(|k| {
                                let shown = k.name.clone();
                                view! {
                                    <button
                                        type="button"
                                        class=step_class(StepState::Upcoming)
                                        title=sets_text(k.load, &k.last_sets)
                                        on:click=move |_| {
                                            let added = line(&k.name, k.load, &k.last_sets);
                                            lines.update(|all| all.push(added));
                                        }
                                    >
                                        <Lucide icon=Icon::Plus size=12 class="mr-1" />
                                        {shown}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                })
            }}
            <Field label="How did it go?" id="quick-went">
                <Input value=went id="quick-went" placeholder="Optional: strong, tired, shoulder felt off" />
            </Field>
            <div class=ACTIONS>
                <Button on_click=Callback::new(log) disabled=Signal::derive(move || busy.get() || (ticked() == 0 && kind.with(String::is_empty)))>
                    {move || match ticked() {
                        _ if busy.get() => "Saving…".to_owned(),
                        0 => "Log the session".to_owned(),
                        1 => "Log 1 exercise".to_owned(),
                        n => format!("Log {n} exercises"),
                    }}
                </Button>
                {move || logged.get().then(|| view! {
                    <span class=HINT role="status">"Logged. It is in the workout below; change anything there."</span>
                })}
            </div>
            <Refusal error />
        </div>
    }
}

/// The session as three questions, always the same: what kind, what was
/// done, how it went. The answers are free text; the server reads them.
#[component]
fn SessionForm(date: RwSignal<String>, workouts: Signal<Vec<Workout>>) -> impl IntoView {
    let kind = RwSignal::new(String::new());
    let did = RwSignal::new(String::new());
    let went = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let (busy, logged) = (RwSignal::new(false), RwSignal::new(false));
    // Reading ends with the workouts loaded anew or a refusal.
    Effect::new(move |_| {
        workouts.track();
        error.track();
        busy.set(false);
    });
    // The last session of the chosen kind, to go by.
    let last = Memo::new(move |_| {
        let (kind, date) = (kind.get(), date.get());
        if kind.is_empty() {
            return None;
        }
        workouts.with(|all| {
            all.iter()
                .find(|w| {
                    w.title.trim().eq_ignore_ascii_case(&kind)
                        && w.date != date
                        && !w.exercises.is_empty()
                })
                .map(|w| (day_label(&w.date), said(w)))
        })
    });
    let log = move |_| {
        let answers = SessionAnswers {
            date: date.get_untracked(),
            kind: kind.get_untracked(),
            did: did.get_untracked(),
            went: went.get_untracked(),
        };
        if answers.did.trim().is_empty() && answers.went.trim().is_empty() {
            return error.set(Some("Say what you did.".to_owned()));
        }
        busy.set(true);
        logged.set(false);
        send::<Workout>(
            "move_log_session",
            json!({ "answers": answers }),
            error,
            move |_| {
                kind.set(String::new());
                did.set(String::new());
                went.set(String::new());
                logged.set(true);
            },
        );
    };
    view! {
        <div class="grid gap-5">
            <Field label="Day" id="session-date" class="max-w-44">
                <Input value=date id="session-date" kind="date" />
            </Field>
            <KindChips kind workouts label="1. What kind of session?" />
            <Field label="2. What did you do?" id="session-did" hint="Say it as you would to a friend: the exercises, the sets and repetitions, the weight. \"With 40 kg help\" for assisted machines and bands.">
                <textarea
                    id="session-did"
                    class=TEXT_AREA
                    rows="4"
                    maxlength="2000"
                    placeholder="Pull ups 3x8 with 40 kg help, lat pulldown 55 kg 10, 10, 8, curls 3x12 at 12.5, 10 min on the bike"
                    prop:value=move || did.get()
                    on:input=move |e| did.set(event_target_value(&e))
                ></textarea>
            </Field>
            {move || last.get().map(|(day, text)| {
                let again = text.clone();
                view! {
                    <div class="grid gap-2">
                        <p class=HINT><span class="font-medium text-fg">{format!("Last time ({day}): ")}</span>{text}</p>
                        <div>
                            <Button variant=Variant::Secondary size=Size::Sm on_click=Callback::new(move |_| did.set(again.clone()))>
                                "Start from last time"
                            </Button>
                        </div>
                    </div>
                }
            })}
            <Field label="3. How did it go?" id="session-went">
                <Input value=went id="session-went" placeholder="Optional: strong, tired, shoulder felt off" />
            </Field>
            <div class=ACTIONS>
                <Button on_click=Callback::new(log) disabled=busy>
                    {move || if busy.get() { "Reading…" } else { "Log the session" }}
                </Button>
                {move || logged.get().then(|| view! {
                    <span class=HINT role="status">"Logged. It is in the workout below; change anything there."</span>
                })}
            </div>
            <Refusal error />
        </div>
    }
}

/// The exercises of one workout; with `form`, each can be changed or removed.
fn exercise_list(workout: &Workout, form: Option<Form>) -> impl IntoView + use<> {
    let error = RwSignal::new(None::<String>);
    let rows = workout
        .exercises
        .iter()
        .map(|e| {
            let (id, kept) = (e.id.clone(), StoredValue::new(e.clone()));
            view! {
                <li class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t border-line py-2 text-sm first:border-t-0">
                    <span class="min-w-0">
                        <span class="font-medium">{e.name.clone()}</span>
                        {(!e.note.is_empty()).then(|| view! { <span class="ml-2 text-xs text-fg-muted">{e.note.clone()}</span> })}
                    </span>
                    <span class="flex items-center gap-1">
                        <span class="tabular-nums text-fg-muted">{sets_text(e.load, &e.sets)}</span>
                        {form.map(|form| view! {
                            <Button variant=Variant::Ghost size=Size::IconSm label=format!("Change {}", e.name)
                                on_click=Callback::new(move |_| form.fill(&kept.get_value()))>
                                <Lucide icon=Icon::Pencil size=14 />
                            </Button>
                            <Button variant=Variant::Ghost size=Size::IconSm label=format!("Remove {}", e.name)
                                on_click=Callback::new({
                                    let id = id.clone();
                                    move |_| send::<()>("move_delete_exercise", json!({ "id": id.clone() }), error, |()| {})
                                })>
                                <Lucide icon=Icon::Trash2 size=14 />
                            </Button>
                        })}
                    </span>
                </li>
            }
        })
        .collect_view();
    view! {
        <ul class="m-0 list-none p-0">{rows}</ul>
        <Refusal error />
    }
}

#[component]
fn Progress(known: Signal<Vec<KnownExercise>>) -> impl IntoView {
    let app = state();
    let picked = RwSignal::new(String::new());
    // The exercise done most often, until another is chosen.
    Effect::new(move |_| {
        if picked.get_untracked().is_empty()
            && let Some(first) = known.with(|k| k.first().map(|k| k.name.clone()))
        {
            picked.set(first);
        }
    });
    let history = load::<Vec<ExerciseDay>, _>("move_exercise_history", move || {
        app.revision.track();
        json!({ "name": picked.get() })
    });
    let options = Signal::derive(move || {
        known
            .get()
            .into_iter()
            .map(|k| (k.name.clone(), format!("{} ({}×)", k.name, k.times)))
            .collect::<Vec<_>>()
    });
    view! {
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>"Progress"</CardTitle>
                    <CardDescription>"The best set of each day: the heaviest weight, or the least help."</CardDescription>
                </div>
                <div class="w-56 shrink-0"><Select value=picked options label="Exercise" /></div>
            </CardHeader>
            {move || match history.data.get() {
                Some(Ok(days)) if !days.is_empty() => {
                    let load = days.last().map(|d| d.load).unwrap_or_default();
                    let unit = match load {
                        Load::Weight => "kg",
                        Load::Assist => "kg help",
                        Load::Body => "reps",
                    };
                    let values = days
                        .iter()
                        .map(|d| Some(if load == Load::Body { f64::from(d.reps) } else { d.best_kg }))
                        .collect();
                    let categories = days.iter().map(|d| day_label(&d.date)).collect::<Vec<_>>();
                    let every = (categories.len() / 6).max(1);
                    view! {
                        <LineChart
                            categories
                            series=vec![Series::new(0, "best", unit, values).line(Line::Straight)]
                            format=Arc::new(move |v: f64| format!("{} {unit}", number(v)))
                            height=200
                            label_every=every
                            label="Best set by day".to_owned()
                        />
                        <ul class="m-0 mt-3 list-none p-0">
                            {days.iter().rev().take(8).map(|d| view! {
                                <li class="flex justify-between gap-3 border-t border-line py-1.5 text-sm first:border-t-0">
                                    <span class="text-fg-muted">{day_label(&d.date)}</span>
                                    <span class="tabular-nums">{sets_text(d.load, &d.sets)}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
                Some(Err(why)) => view! { <p class=MUTED>{why}</p> }.into_any(),
                _ => view! { <p class=MUTED>"Log an exercise and its progress shows here."</p> }.into_any(),
            }}
        </Card>
    }
}

#[component]
pub fn Gym() -> impl IntoView {
    let app = state();
    let form = Form::new(app.today.get_value());
    let workouts = load::<Vec<Workout>, _>("move_workouts", move || {
        app.revision.track();
        json!({})
    });
    let known_loaded = load::<Vec<KnownExercise>, _>("move_exercises", move || {
        app.revision.track();
        json!({})
    });
    let known = Signal::derive(move || {
        known_loaded
            .data
            .get()
            .and_then(Result::ok)
            .unwrap_or_default()
    });
    let of_day = Memo::new(move |_| {
        let date = form.date.get();
        workouts
            .data
            .get()
            .and_then(Result::ok)
            .and_then(|all| all.into_iter().find(|w| w.date == date))
    });
    let all = Signal::derive(move || workouts.data.get().and_then(Result::ok).unwrap_or_default());
    let (title, note) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    Effect::new(move |_| {
        let workout = of_day.get();
        title.set(
            workout
                .as_ref()
                .map(|w| w.title.clone())
                .unwrap_or_default(),
        );
        note.set(workout.map(|w| w.note).unwrap_or_default());
    });
    // The long ways in, shown only when asked for: the session described
    // in words, and one exercise typed by hand.
    let (describing, by_hand) = (RwSignal::new(false), RwSignal::new(false));
    let about_error = RwSignal::new(None::<String>);
    let save_about = move |_| {
        let args = json!({ "date": form.date.get_untracked(), "title": title.get_untracked(), "note": note.get_untracked() });
        send::<Workout>("move_save_workout", args, about_error, |_| {});
    };
    view! {
        <div class=SECTION_GRID>
            {move || match workouts.data.get() {
                Some(Err(why)) => view! { <Unavailable why /> }.into_any(),
                None => view! { <Skeleton class="h-56 rounded-xl" /> }.into_any(),
                Some(Ok(_)) => ().into_any(),
            }}
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>"Log a session"</CardTitle>
                        <CardDescription>
                            {move || if describing.get() {
                                "Three questions, answered in your own words; the exercises and sets are read from what you say."
                            } else {
                                "Tick what you did, starting from last time. Nothing to type."
                            }}
                        </CardDescription>
                    </div>
                </CardHeader>
                {move || if describing.get() {
                    view! { <SessionForm date=form.date workouts=all /> }.into_any()
                } else {
                    view! { <QuickForm date=form.date workouts=all known /> }.into_any()
                }}
                <div class="mt-4 flex flex-wrap gap-x-4 gap-y-2 border-t border-line pt-3 text-sm">
                    <Button variant=Variant::Link size=Size::Inline on_click=Callback::new(move |_| describing.update(|d| *d = !*d))>
                        {move || if describing.get() { "Back to ticking" } else { "Describe it in words instead" }}
                    </Button>
                    {move || (!by_hand.get() && form.id.get().is_empty()).then(|| view! {
                        <Button variant=Variant::Link size=Size::Inline on_click=Callback::new(move |_| by_hand.set(true))>
                            "Type one exercise by hand"
                        </Button>
                    })}
                </div>
            </Card>
            {move || (by_hand.get() || !form.id.get().is_empty()).then(|| view! {
                <Card>
                    <CardHeader>
                        <div>
                            <CardTitle level=Heading::H2>{move || if form.id.get().is_empty() { "One exercise by hand" } else { "Change the exercise" }}</CardTitle>
                            <CardDescription>"Type any exercise; one done before fills in last time's sets."</CardDescription>
                        </div>
                    </CardHeader>
                    <ExerciseForm form known by_hand />
                </Card>
            })}
            <Card>
                <CardHeader>
                    <div>
                        <CardTitle level=Heading::H2>{move || format!("Workout of {}", day_label(&form.date.get()))}</CardTitle>
                        <CardDescription>
                            {move || match of_day.get() {
                                Some(w) => format!("{} exercises.", w.exercises.len()),
                                None => "Nothing logged on this day.".to_owned(),
                            }}
                        </CardDescription>
                    </div>
                </CardHeader>
                {move || of_day.get().map(|w| exercise_list(&w, Some(form)))}
                <div class=cn_about()>
                    <Field label="Name of the session" id="gym-title" class="min-w-0 flex-1 basis-48">
                        <Input value=title id="gym-title" placeholder="Pull day" />
                    </Field>
                    <Field label="How it went" id="gym-about" class="min-w-0 flex-[2] basis-64">
                        <Input value=note id="gym-about" placeholder="Optional" />
                    </Field>
                    <Button variant=Variant::Secondary on_click=Callback::new(save_about)>"Save"</Button>
                </div>
                <Refusal error=about_error />
            </Card>
            <Progress known />
            <Card>
                <CardHeader>
                    <CardTitle level=Heading::H2>"Earlier workouts"</CardTitle>
                </CardHeader>
                {move || {
                    let all = workouts.data.get().and_then(Result::ok).unwrap_or_default();
                    if all.is_empty() {
                        return view! { <p class=MUTED>"No workouts yet."</p> }.into_any();
                    }
                    all.into_iter().take(30).map(|w| {
                        let date = w.date.clone();
                        view! {
                            <details class="border-t border-line py-2 first:border-t-0">
                                <summary class="flex cursor-pointer items-baseline justify-between gap-3 text-sm">
                                    <span class="font-medium">
                                        {day_label(&w.date)}
                                        {(!w.title.is_empty()).then(|| format!(" · {}", w.title))}
                                    </span>
                                    <span class="text-xs text-fg-muted">{format!("{} exercises", w.exercises.len())}</span>
                                </summary>
                                <div class="mt-2 grid gap-2">
                                    {(!w.note.is_empty()).then(|| view! { <p class=HINT>{w.note.clone()}</p> })}
                                    {exercise_list(&w, None)}
                                    <div>
                                        <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| {
                                            form.clear();
                                            form.date.set(date.clone());
                                        })>"Open this day"</Button>
                                    </div>
                                </div>
                            </details>
                        }
                    }).collect_view().into_any()
                }}
            </Card>
        </div>
    }
}

fn cn_about() -> &'static str {
    "mt-4 flex flex-wrap items-end gap-3 border-t border-line pt-4"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(reps: u32, kg: f64) -> LiftSet {
        LiftSet { reps, kg }
    }

    #[test]
    fn sets_are_nudged_within_what_can_be_saved() {
        let sets = [set(8, 40.0), set(1, 1.0)];
        assert_eq!(nudged(&sets, 1, 2.5), [set(9, 42.5), set(2, 3.5)]);
        assert_eq!(nudged(&sets, -1, -2.5), [set(7, 37.5), set(1, 0.0)]);
    }

    #[test]
    fn a_set_more_repeats_the_last_and_one_always_stays() {
        let sets = [set(8, 40.0), set(6, 45.0)];
        assert_eq!(
            resized(&sets, true),
            [set(8, 40.0), set(6, 45.0), set(6, 45.0)]
        );
        assert_eq!(resized(&resized(&sets, false), false), [set(8, 40.0)]);
        assert_eq!(resized(&[set(5, 0.0); MAX_SETS], true).len(), MAX_SETS);
    }

    #[test]
    fn the_last_session_of_a_kind_is_another_days() {
        let workout = |date: &str, title: &str| Workout {
            date: date.into(),
            title: title.into(),
            exercises: vec![Exercise {
                name: format!("{title} {date}"),
                sets: vec![set(8, 40.0)],
                ..Exercise::default()
            }],
            ..Workout::default()
        };
        let all = [
            workout("2026-12-07", "Pull"),
            workout("2026-12-05", "Legs"),
            workout("2026-12-03", "pull "),
        ];
        let name =
            |kind: &str| last_of_kind(&all, kind, "2026-12-07").map(|(_, e)| e[0].name.clone());
        assert_eq!(name("Pull").as_deref(), Some("pull  2026-12-03"));
        assert_eq!(name("Legs").as_deref(), Some("Legs 2026-12-05"));
        assert_eq!(name("Push"), None);
        assert_eq!(name(""), None);
        assert_eq!(session_kinds(&all).len(), SESSION_KINDS.len());
    }
}
