//! Move → Gym: the day's session, logged while it happens. Last time's
//! session of the same kind is laid out and a tap on a set logs it (no
//! typing); or, when asked for, describe the session in your own words (the
//! server has Mistral turn "what did you do" into exercises and sets) or
//! type one exercise by hand. See earlier workouts, and how one exercise
//! has gone over time.

use std::sync::Arc;

use leptos::prelude::*;
use move_types::{
    Exercise, ExerciseDay, KnownExercise, Load, SESSION_KINDS, SessionAnswers, Set as LiftSet,
    Workout, number, sets_text,
};
use serde_json::json;

use super::today::Unavailable;
use super::{Refusal, day_label, send, state};
use crate::api::load;
use crate::ds::charts::{Line, LineChart, Series};
use crate::ds::patterns::{ACTIONS, CHIPS, FIELD_ROW, HINT, MUTED, SECTION_GRID};
use crate::ds::{
    Button, CONTROL, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Icon, Input,
    Lucide, Popup, Select, Size, Skeleton, StepState, Variant, step_class,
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
            form.clear();
            by_hand.set(false);
        });
        saving.set(false);
    };
    let body_weight = move || form.load.get() == Load::Body.id();
    view! {
        <div class="grid gap-4">
            <div class=FIELD_ROW>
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
                    {move || if form.id.get().is_empty() { "Add to the session" } else { "Save changes" }}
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

/// An exercise and what was done of it: the name on its own line, the sets
/// under it on a phone and beside it on a wide screen.
pub const SET_ROW: &str = "grid gap-x-4 gap-y-0.5 border-t border-line py-2 text-sm first:border-t-0 sm:grid-cols-[minmax(0,1fr)_auto]";
/// The sets of a [`SET_ROW`].
pub const SET_ROW_SETS: &str = "tabular-nums text-fg-muted sm:text-right";

/// A set, as wide as a thumb.
const SET_CHIP: &str = "inline-flex min-h-10 items-center gap-1.5 rounded-pill border px-3.5 text-sm font-medium tabular-nums";
const SET_DONE: &str = "border-contrast bg-contrast text-fg-on-contrast";
const SET_NEXT: &str = "border-accent bg-accent-soft text-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:opacity-60";
const SET_LATER: &str = "border-dashed border-border text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:opacity-60";

/// One exercise of the day's session: what is saved of it and what is
/// still to do.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    key: String,
    name: String,
    load: Load,
    /// As saved; `None` until its first set is done.
    saved: Option<Exercise>,
    /// The sets still to do, the next one first.
    todo: Vec<LiftSet>,
    /// Its sets on the last other day it was done.
    before: Vec<LiftSet>,
}

impl Entry {
    fn done(&self) -> &[LiftSet] {
        self.saved.as_ref().map_or(&[], |e| &e.sets)
    }

    /// The set a tap logs: the next one to do, or the last one again.
    fn next(&self) -> LiftSet {
        self.todo
            .first()
            .or(self.done().last())
            .copied()
            .unwrap_or(LiftSet { reps: 8, kg: 0.0 })
    }
}

/// "8 × 40 kg", or "8 reps" with body weight.
fn set_label(load: Load, set: LiftSet) -> String {
    match load {
        Load::Body => format!("{} reps", set.reps),
        _ => format!("{} × {} kg", set.reps, number(set.kg)),
    }
}

/// `sets` with `kg` more weight, within what can be saved.
fn heavier(sets: &[LiftSet], kg: f64) -> Vec<LiftSet> {
    sets.iter()
        .map(|s| LiftSet {
            reps: s.reps,
            kg: (s.kg + kg).clamp(0.0, 1000.0),
        })
        .collect()
}

/// What is left of last time's sets after the ones `done`. A weight that
/// was changed for the last set done stays changed for the rest.
fn left(done: &[LiftSet], target: &[LiftSet]) -> Vec<LiftSet> {
    let rest = target.get(done.len()..).unwrap_or_default();
    let meant = done.len().checked_sub(1).and_then(|i| target.get(i));
    match (done.last(), meant) {
        (Some(did), Some(meant)) => heavier(rest, did.kg - meant.kg),
        _ => rest.to_vec(),
    }
}

/// The sets of `name` on the last day it was done other than `date`.
fn before(all: &[Workout], name: &str, date: &str) -> Vec<LiftSet> {
    all.iter()
        .filter(|w| w.date != date)
        .flat_map(|w| &w.exercises)
        .find(|e| e.name.trim().eq_ignore_ascii_case(name.trim()))
        .map(|e| e.sets.clone())
        .unwrap_or_default()
}

/// The day's session: the exercises of `plan` in its order, each with what
/// is saved of it in `day`, then whatever else the day holds. An exercise
/// is one line however it got there, so nothing shows twice.
fn session(
    day: Option<&Workout>,
    plan: &[(String, Load)],
    all: &[Workout],
    date: &str,
) -> Vec<Entry> {
    let saved: &[Exercise] = day.map_or(&[], |w| &w.exercises);
    let mut used = vec![false; saved.len()];
    let line = |key: String, name: &str, load: Load, saved: Option<&Exercise>| {
        let before = before(all, name, date);
        Entry {
            key,
            name: name.to_owned(),
            load,
            todo: left(saved.map_or(&[], |e| &e.sets), &before),
            saved: saved.cloned(),
            before,
        }
    };
    let mut lines: Vec<Entry> = Vec::new();
    for (name, load) in plan {
        let key = name.trim().to_lowercase();
        if key.is_empty() || lines.iter().any(|l| l.key == key) {
            continue;
        }
        let found = (0..saved.len())
            .find(|i| !used[*i] && saved[*i].name.trim().to_lowercase() == key)
            .map(|i| {
                used[i] = true;
                &saved[i]
            });
        let (name, load) = found.map_or((name.as_str(), *load), |e| (e.name.as_str(), e.load));
        lines.push(line(key, name, load, found));
    }
    for (i, e) in saved.iter().enumerate() {
        if !used[i] {
            lines.push(line(format!("#{}", e.id), &e.name, e.load, Some(e)));
        }
    }
    lines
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

/// Less and more of the next set's `what`, around the number itself, which
/// can be typed over when the steps do not reach it.
fn stepper(
    what: &'static str,
    name: &str,
    value: String,
    step: Callback<bool>,
    typed: Callback<String>,
) -> impl IntoView + use<> {
    // Typing replaces the number instead of adding to it.
    let select_all =
        |e: leptos::ev::FocusEvent| event_target::<web_sys::HtmlInputElement>(&e).select();
    view! {
        <span class="inline-flex items-center gap-1.5">
            <Button variant=Variant::Secondary size=Size::Icon label=format!("Less {what} for {name}")
                on_click=Callback::new(move |_| step.run(false))>
                <Lucide icon=Icon::Minus size=16 />
            </Button>
            <input
                class=format!("{CONTROL} w-16 px-1 text-center tabular-nums")
                inputmode="decimal"
                autocomplete="off"
                aria-label=format!("{what} of the next set of {name}")
                prop:value=value
                on:focus=select_all
                on:change=move |e| typed.run(event_target_value(&e))
            />
            <Button variant=Variant::Secondary size=Size::Icon label=format!("More {what} for {name}")
                on_click=Callback::new(move |_| step.run(true))>
                <Lucide icon=Icon::Plus size=16 />
            </Button>
            <span class="text-xs text-fg-muted">{what}</span>
        </span>
    }
}

/// The day's session, logged while it happens: pick the kind and last
/// time's session of that kind is laid out, every exercise with the sets
/// done then. A tap on a set logs it, and it is saved at once; the
/// weight and repetitions of the next set move by steps.
#[component]
fn Session(
    date: RwSignal<String>,
    workouts: Signal<Vec<Workout>>,
    known: Signal<Vec<KnownExercise>>,
    /// The form an exercise is typed in by hand.
    form: Form,
    by_hand: RwSignal<bool>,
) -> impl IntoView {
    let kind = RwSignal::new(String::new());
    // Exercises added to today's plan, and the planned ones left out.
    let added = RwSignal::new(Vec::<(String, Load)>::new());
    let skipped = RwSignal::new(Vec::<String>::new());
    // The next set of a line, where it was changed from what was planned.
    let tweaks = RwSignal::new(Vec::<(String, LiftSet)>::new());
    let open = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let (title, note) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let day = Memo::new(move |_| {
        let date = date.get();
        workouts.with(|all| all.iter().find(|w| w.date == date).cloned())
    });
    // A day's name is its kind; another day starts clean.
    let named = Memo::new(move |_| {
        let title = day.with(|d| d.as_ref().map(|w| w.title.clone()));
        (date.get(), title.unwrap_or_default())
    });
    Effect::new(move |shown: Option<String>| {
        let (date, title) = named.get();
        kind.set(title);
        if shown.as_ref() != Some(&date) {
            added.set(Vec::new());
            skipped.set(Vec::new());
            tweaks.set(Vec::new());
            open.set(None);
        }
        date
    });
    Effect::new(move |_| {
        let (name, about) = day.with(|d| {
            d.as_ref()
                .map(|w| (w.title.clone(), w.note.clone()))
                .unwrap_or_default()
        });
        title.set(name);
        note.set(about);
    });
    // A save ends with the workouts loaded anew or a refusal.
    Effect::new(move |_| {
        workouts.track();
        error.track();
        busy.set(false);
    });
    let last = Memo::new(move |_| {
        let (kind, date) = (kind.get(), date.get());
        workouts.with(|all| last_of_kind(all, &kind, &date))
    });
    let lines = Memo::new(move |_| {
        let skipped = skipped.get();
        let mut plan: Vec<(String, Load)> = last
            .get()
            .map(|(_, exercises)| exercises.into_iter().map(|e| (e.name, e.load)).collect())
            .unwrap_or_default();
        plan.extend(added.get());
        plan.retain(|(name, _)| !skipped.contains(&name.trim().to_lowercase()));
        let date = date.get();
        workouts.with(|all| session(day.get().as_ref(), &plan, all, &date))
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
    let next_of = move |l: &Entry| {
        tweaks
            .with(|t| t.iter().find(|(key, _)| *key == l.key).map(|(_, set)| *set))
            .unwrap_or_else(|| l.next())
    };
    let tweak = move |l: &Entry, set: LiftSet| {
        tweaks.update(|t| {
            t.retain(|(key, _)| *key != l.key);
            t.push((l.key.clone(), set));
        });
    };
    // Save `l` as these sets; none removes it from the day.
    let save = move |l: &Entry, sets: Vec<LiftSet>| {
        if busy.get_untracked() {
            return;
        }
        let key = l.key.clone();
        let settled = move || tweaks.update(|t| t.retain(|(k, _)| *k != key));
        match (&l.saved, sets.is_empty()) {
            (None, true) => {}
            (Some(saved), true) => {
                busy.set(true);
                // A day left with nothing done and nothing said is no
                // visit: it goes with its last exercise, name and all.
                let emptied = day
                    .with_untracked(|d| d.clone())
                    .filter(|w| w.exercises.len() == 1 && w.note.trim().is_empty());
                let (cmd, id) = match emptied {
                    Some(workout) => ("move_delete_workout", workout.id),
                    None => ("move_delete_exercise", saved.id.clone()),
                };
                send::<()>(cmd, json!({ "id": id }), error, move |()| settled());
            }
            (saved, false) => {
                busy.set(true);
                let exercise = Exercise {
                    id: saved.as_ref().map(|e| e.id.clone()).unwrap_or_default(),
                    name: l.name.clone(),
                    load: l.load,
                    sets,
                    note: saved.as_ref().map(|e| e.note.clone()).unwrap_or_default(),
                };
                let draft = json!({ "draft": {
                    "date": date.get_untracked(),
                    "kind": kind.get_untracked(),
                    "exercise": exercise,
                } });
                send::<Workout>("move_save_exercise", draft, error, move |_| settled());
            }
        }
    };
    let save_about = move |_| {
        let name = Some(title.get_untracked())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| kind.get_untracked());
        let args =
            json!({ "date": date.get_untracked(), "title": name, "note": note.get_untracked() });
        send::<Workout>("move_save_workout", args, error, |_| {});
    };
    let row = move |l: Entry| {
        let at = StoredValue::new(l.clone());
        let name = l.name.clone();
        let done = l.done().to_vec();
        let next = next_of(&l);
        // The sets still to do, as they would be logged now.
        let todo: Vec<LiftSet> = match l.todo.split_first() {
            Some((first, rest)) => {
                let mut todo = vec![next];
                todo.extend(heavier(rest, next.kg - first.kg));
                todo
            }
            None => Vec::new(),
        };
        let nothing_left = todo.is_empty();
        let complete = !done.is_empty() && nothing_left;
        let is_open = open.with(|o| o.as_deref() == Some(l.key.as_str()));
        let last_time = (!l.before.is_empty()).then(|| sets_text(l.load, &l.before));
        let summary = match (done.len(), last_time) {
            (0, None) => "First time".to_owned(),
            (0, Some(last)) => format!("Last time {last}"),
            (1, None) => "1 set done".to_owned(),
            (n, None) => format!("{n} sets done"),
            (n, Some(last)) => format!("{n} of {} sets · last time {last}", n + todo.len()),
        };
        let log_next = move |_| {
            let l = at.get_value();
            let mut sets = l.done().to_vec();
            sets.push(next_of(&l));
            save(&l, sets);
        };
        let log_all = {
            let todo = todo.clone();
            move |_| {
                let l = at.get_value();
                let mut sets = l.done().to_vec();
                sets.extend(todo.iter().copied());
                if !todo.is_empty() {
                    save(&l, sets);
                }
            }
        };
        let step_reps = Callback::new(move |more: bool| {
            let reps = next.reps.saturating_add_signed(if more { 1 } else { -1 });
            tweak(
                &at.get_value(),
                LiftSet {
                    reps: reps.clamp(1, 1000),
                    ..next
                },
            );
        });
        let type_reps = Callback::new(move |text: String| match text.trim().parse::<u32>() {
            Ok(reps) if (1..=1000).contains(&reps) => {
                error.set(None);
                tweak(&at.get_value(), LiftSet { reps, ..next });
            }
            _ => error.set(Some("Enter the repetitions as a whole number.".to_owned())),
        });
        let step_kg = Callback::new(move |more: bool| {
            let kg = next.kg + if more { KG_STEP } else { -KG_STEP };
            tweak(
                &at.get_value(),
                LiftSet {
                    kg: kg.clamp(0.0, 1000.0),
                    ..next
                },
            );
        });
        let type_kg = Callback::new(move |text: String| match super::number(&text) {
            Ok(kg) => {
                error.set(None);
                let kg = kg.unwrap_or(0.0).clamp(0.0, 1000.0);
                tweak(&at.get_value(), LiftSet { kg, ..next });
            }
            Err(why) => error.set(Some(why)),
        });
        let toggle = {
            let key = l.key.clone();
            move |_| {
                open.update(|o| {
                    *o = if o.as_deref() == Some(key.as_str()) {
                        None
                    } else {
                        Some(key.clone())
                    }
                })
            }
        };
        let more_sets = todo.is_empty() && done.len() < MAX_SETS;
        let later = todo.len().saturating_sub(1);
        view! {
            <li class="border-t border-line py-3 first:border-t-0">
                <div class="flex items-start gap-3">
                    <button
                        type="button"
                        role="checkbox"
                        aria-checked=complete.to_string()
                        aria-label=format!("All sets of {name} done")
                        disabled=move || busy.get() || nothing_left
                        data-state=if complete { "checked" } else { "unchecked" }
                        class="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-full border border-fg-muted bg-card-strong text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring data-[state=checked]:border-contrast data-[state=checked]:bg-contrast data-[state=checked]:text-fg-on-contrast"
                        on:click=log_all
                    >
                        <Lucide icon=Icon::Check size=16 stroke=3.0 />
                    </button>
                    <button
                        type="button"
                        aria-expanded=is_open.to_string()
                        class="flex min-w-0 flex-1 items-start gap-2 rounded-sm text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                        on:click=toggle
                    >
                        <span class="grid min-w-0 flex-1 gap-0.5">
                            <span class="text-sm font-medium break-words">{name.clone()}</span>
                            <span class="text-xs text-fg-muted">{summary}</span>
                        </span>
                        <span class="mt-1 inline-flex shrink-0 items-center gap-1 text-xs text-fg-muted">
                            {if is_open { "Close" } else { "Change" }}
                            <Lucide icon=Icon::ChevronDown size=14 class=if is_open { "rotate-180" } else { "" } />
                        </span>
                    </button>
                </div>
                <div class="mt-2 flex flex-wrap gap-2 sm:pl-12">
                    {done.iter().map(|s| view! {
                        <span class=format!("{SET_CHIP} {SET_DONE}")>
                            <Lucide icon=Icon::Check size=14 stroke=3.0 />
                            {set_label(l.load, *s)}
                        </span>
                    }).collect_view()}
                    {todo.first().map(|s| view! {
                        <button type="button" class=format!("{SET_CHIP} {SET_NEXT}") disabled=move || busy.get()
                            aria-label=format!("Log {} of {name}", set_label(l.load, *s)) on:click=log_next>
                            {set_label(l.load, *s)}
                        </button>
                    })}
                    {todo.iter().skip(1).map(|s| view! {
                        <button type="button" class=format!("{SET_CHIP} {SET_LATER}") disabled=move || busy.get()
                            aria-label=format!("Log the next set of {name}") on:click=log_next>
                            {set_label(l.load, *s)}
                        </button>
                    }).collect_view()}
                    {more_sets.then(|| view! {
                        <button type="button" class=format!("{SET_CHIP} {SET_LATER}") disabled=move || busy.get()
                            aria-label=format!("Log one more set of {name}: {}", set_label(l.load, next)) on:click=log_next>
                            <Lucide icon=Icon::Plus size=14 />
                            {set_label(l.load, next)}
                        </button>
                    })}
                </div>
                {is_open.then(|| view! {
                    <div class="mt-3 grid gap-3 sm:pl-12">
                        <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
                            {stepper("reps", &name, next.reps.to_string(), step_reps, type_reps)}
                            {(l.load != Load::Body).then(|| stepper(
                                if l.load == Load::Assist { "kg help" } else { "kg" },
                                &name,
                                number(next.kg),
                                step_kg,
                                type_kg,
                            ))}
                        </div>
                        <p class=HINT>
                            {match later {
                                0 => "For the next set.".to_owned(),
                                _ => "For the next set; the weight also for the sets after it.".to_owned(),
                            }}
                        </p>
                        <div class=ACTIONS>
                            {(!done.is_empty()).then(|| view! {
                                <Button variant=Variant::Secondary size=Size::Sm disabled=busy on_click=Callback::new(move |_| {
                                    let l = at.get_value();
                                    let sets = l.done();
                                    save(&l, sets[..sets.len() - 1].to_vec());
                                })>"Undo the last set"</Button>
                            })}
                            {l.saved.clone().map(|saved| view! {
                                <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| form.fill(&saved))>
                                    <Lucide icon=Icon::Pencil size=14 />
                                    "Type it by hand"
                                </Button>
                            })}
                            {if l.saved.is_some() {
                                view! {
                                    <Button variant=Variant::Ghost size=Size::Sm disabled=busy on_click=Callback::new(move |_| save(&at.get_value(), Vec::new()))>
                                        <Lucide icon=Icon::Trash2 size=14 />
                                        "Remove"
                                    </Button>
                                }.into_any()
                            } else {
                                view! {
                                    <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| {
                                        let key = at.get_value().key;
                                        added.update(|a| a.retain(|(name, _)| name.trim().to_lowercase() != key));
                                        skipped.update(|s| s.push(key));
                                    })>"Not today"</Button>
                                }.into_any()
                            }}
                        </div>
                    </div>
                })}
            </li>
        }
    };
    let started = move || day.with(|d| d.as_ref().is_some_and(|w| !w.exercises.is_empty()));
    view! {
        <div class="grid gap-5">
            <Field label="Day" id="quick-date" class="max-w-44">
                <Input value=date id="quick-date" kind="date" />
            </Field>
            // Once the session is under way its kind is settled: its name
            // is below, and the chips would only be in the way.
            {move || (!started() || kind.with(String::is_empty)).then(|| view! {
                <div class="grid gap-2">
                    <KindChips kind workouts label="What kind of session?" />
                    <p class=HINT>
                        {move || match (last.get(), kind.with(String::is_empty)) {
                            (Some((day, _)), _) => format!("Laid out as on {}. Tap a set when you have done it: it is saved at once.", day_label(&day)),
                            (None, true) => "Pick the kind and last time's session is laid out, or add exercises below.".to_owned(),
                            (None, false) => "No earlier session of this kind. Add the exercises you do; next time they are laid out.".to_owned(),
                        }}
                    </p>
                </div>
            })}
            {move || {
                let lines = lines.get();
                (!lines.is_empty()).then(|| view! {
                    <ul class="m-0 list-none p-0">{lines.into_iter().map(row).collect_view()}</ul>
                })
            }}
            <div class="grid gap-1.5">
                <span class="text-sm font-medium">"Add an exercise"</span>
                <div class=CHIPS>
                    {move || offered.get().into_iter().map(|k| {
                        let shown = k.name.clone();
                        view! {
                            <button
                                type="button"
                                class=step_class(StepState::Upcoming)
                                title=sets_text(k.load, &k.last_sets)
                                on:click=move |_| {
                                    let key = k.name.trim().to_lowercase();
                                    skipped.update(|s| s.retain(|name| *name != key));
                                    added.update(|a| a.push((k.name.clone(), k.load)));
                                }
                            >
                                <Lucide icon=Icon::Plus size=12 class="mr-1" />
                                {shown}
                            </button>
                        }
                    }).collect_view()}
                    <button type="button" class=step_class(StepState::Upcoming) on:click=move |_| {
                        form.clear();
                        by_hand.set(true);
                    }>
                        <Lucide icon=Icon::Pencil size=12 class="mr-1" />
                        "A new one"
                    </button>
                </div>
            </div>
            <Refusal error />
            {move || day.with(Option::is_some).then(|| view! {
                <div class="flex flex-wrap items-end gap-3 border-t border-line pt-4">
                    <Field label="Name of the session" id="gym-title" class="min-w-0 flex-1 basis-40">
                        <Input value=title id="gym-title" placeholder="Pull day" />
                    </Field>
                    <Field label="How it went" id="gym-about" class="min-w-0 flex-[2] basis-56">
                        <Input value=note id="gym-about" placeholder="Optional: strong, tired, shoulder felt off" />
                    </Field>
                    <Button variant=Variant::Secondary on_click=Callback::new(save_about)>"Save"</Button>
                </div>
            })}
        </div>
    }
}

/// The session as three questions, always the same: what kind, what was
/// done, how it went. The answers are free text; the server reads them.
#[component]
fn SessionForm(
    date: RwSignal<String>,
    workouts: Signal<Vec<Workout>>,
    /// Whether this form is shown; logging closes it.
    describing: RwSignal<bool>,
) -> impl IntoView {
    let kind = RwSignal::new(String::new());
    let did = RwSignal::new(String::new());
    let went = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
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
        send::<Workout>(
            "move_log_session",
            json!({ "answers": answers }),
            error,
            move |_| describing.set(false),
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
            </div>
            <Refusal error />
        </div>
    }
}

/// The exercises of one workout.
fn exercise_list(workout: &Workout) -> impl IntoView + use<> {
    let rows = workout
        .exercises
        .iter()
        .map(|e| {
            view! {
                <li class=SET_ROW>
                    <span class="min-w-0 font-medium break-words">{e.name.clone()}</span>
                    <span class=SET_ROW_SETS>{sets_text(e.load, &e.sets)}</span>
                    {(!e.note.is_empty()).then(|| view! { <span class="text-xs text-fg-muted sm:col-span-2">{e.note.clone()}</span> })}
                </li>
            }
        })
        .collect_view();
    view! { <ul class="m-0 list-none p-0">{rows}</ul> }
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
            <CardHeader class="flex-wrap">
                <div>
                    <CardTitle level=Heading::H2>"Progress"</CardTitle>
                    <CardDescription>"The best set of each day: the heaviest weight, or the least help."</CardDescription>
                </div>
                <div class="w-full sm:w-56"><Select value=picked options label="Exercise" /></div>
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
                                    <span class="shrink-0 text-fg-muted">{day_label(&d.date)}</span>
                                    <span class="min-w-0 text-right tabular-nums">{sets_text(d.load, &d.sets)}</span>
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
    let all = Signal::derive(move || workouts.data.get().and_then(Result::ok).unwrap_or_default());
    // The long ways in, shown only when asked for: the session described
    // in words, and one exercise typed by hand.
    let (describing, by_hand) = (RwSignal::new(false), RwSignal::new(false));
    let close = Callback::new(move |()| {
        form.clear();
        by_hand.set(false);
    });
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
                        <CardTitle level=Heading::H2>
                            {move || if form.date.get() == app.today.get_value() {
                                "Today's session".to_owned()
                            } else {
                                format!("Session of {}", day_label(&form.date.get()))
                            }}
                        </CardTitle>
                        <CardDescription>
                            {move || if describing.get() {
                                "Three questions, answered in your own words; the exercises and sets are read from what you say."
                            } else {
                                "Tap a set when you have done it. Nothing to type."
                            }}
                        </CardDescription>
                    </div>
                </CardHeader>
                {move || if describing.get() {
                    view! { <SessionForm date=form.date workouts=all describing /> }.into_any()
                } else {
                    view! { <Session date=form.date workouts=all known form by_hand /> }.into_any()
                }}
                <div class="mt-4 border-t border-line pt-3 text-sm">
                    <Button variant=Variant::Link size=Size::Inline on_click=Callback::new(move |_| describing.update(|d| *d = !*d))>
                        {move || if describing.get() { "Back to the session" } else { "Describe it in words instead" }}
                    </Button>
                </div>
            </Card>
            {move || (by_hand.get() || !form.id.get().is_empty()).then(|| {
                let (title, description) = if form.id.get_untracked().is_empty() {
                    ("A new exercise", "Type any exercise; one done before fills in last time's sets.")
                } else {
                    ("Change the exercise", "Each set with its own repetitions and weight.")
                };
                view! {
                    <Popup title description on_close=close>
                        <ExerciseForm form known by_hand />
                    </Popup>
                }
            })}
            <Progress known />
            <Card>
                <CardHeader>
                    <CardTitle level=Heading::H2>"Other workouts"</CardTitle>
                </CardHeader>
                {move || {
                    // The day shown above is not listed a second time.
                    let shown = form.date.get();
                    let mut all = workouts.data.get().and_then(Result::ok).unwrap_or_default();
                    all.retain(|w| w.date != shown);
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
                                    {exercise_list(&w)}
                                    <div>
                                        <Button variant=Variant::Ghost size=Size::Sm on_click=Callback::new(move |_| {
                                            form.clear();
                                            form.date.set(date.clone());
                                            window().scroll_to_with_x_and_y(0.0, 0.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn set(reps: u32, kg: f64) -> LiftSet {
        LiftSet { reps, kg }
    }

    fn done(id: &str, name: &str, sets: &[LiftSet]) -> Exercise {
        Exercise {
            id: id.into(),
            name: name.into(),
            sets: sets.to_vec(),
            ..Exercise::default()
        }
    }

    fn on(date: &str, title: &str, exercises: Vec<Exercise>) -> Workout {
        Workout {
            date: date.into(),
            title: title.into(),
            exercises,
            ..Workout::default()
        }
    }

    #[test]
    fn what_is_left_follows_a_changed_weight() {
        let target = [set(8, 40.0), set(8, 40.0), set(6, 45.0)];
        assert_eq!(left(&[], &target), target);
        assert_eq!(left(&[set(8, 40.0)], &target), target[1..]);
        // Heavier on the first set: the rest goes up as much.
        assert_eq!(left(&[set(7, 42.5)], &target), [set(8, 42.5), set(6, 47.5)]);
        assert_eq!(left(&[set(8, 40.0); 3], &target), []);
        assert_eq!(left(&[set(8, 40.0); 5], &target), []);
        assert_eq!(left(&[set(8, 40.0)], &[]), []);
    }

    #[test]
    fn an_exercise_is_one_line_planned_or_saved() {
        let today = on(
            "2026-12-07",
            "Pull",
            vec![
                done("7", "Curls", &[set(12, 10.0)]),
                done("8", "pull ups", &[set(8, 40.0)]),
                done("9", "Curls", &[set(10, 10.0)]),
            ],
        );
        let earlier = on(
            "2026-12-03",
            "Pull",
            vec![
                done("1", "Pull ups", &[set(8, 40.0); 3]),
                done("2", "Rows", &[set(10, 50.0); 2]),
            ],
        );
        let all = [today.clone(), earlier];
        let plan = [
            ("Pull ups".to_owned(), Load::Weight),
            ("Rows".to_owned(), Load::Weight),
            ("rows ".to_owned(), Load::Weight),
        ];
        let lines = session(Some(&today), &plan, &all, "2026-12-07");
        let shown: Vec<(&str, usize, usize)> = lines
            .iter()
            .map(|l| (l.name.as_str(), l.done().len(), l.todo.len()))
            .collect();
        assert_eq!(
            shown,
            [
                ("pull ups", 1, 2),
                ("Rows", 0, 2),
                ("Curls", 1, 0),
                ("Curls", 1, 0)
            ]
        );
        assert_eq!(lines[1].next(), set(10, 50.0));
        // Nothing left to do: one more is the last one again.
        assert_eq!(lines[2].next(), set(12, 10.0));
        assert_eq!(lines[2].key, "#7");
        assert_eq!(before(&all, "curls", "2026-12-07"), []);
        assert_eq!(set_label(Load::Assist, set(8, 42.5)), "8 × 42.5 kg");
        assert_eq!(set_label(Load::Body, set(8, 0.0)), "8 reps");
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
