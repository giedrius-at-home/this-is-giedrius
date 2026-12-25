//! Move → Gym: the day's session, logged while it happens. Last time's
//! session of the same kind is laid out as a short list: a tap logs the
//! next set or the whole exercise, and a tap on its name opens all of its
//! sets in one box, filled in and ready to change. An exercise is added
//! from those done before, or by typing a new name; or the session is
//! described in the owner's own words (the server has Mistral turn "what
//! did you do" into exercises and sets). See earlier workouts, and how one
//! exercise has gone over time.

use std::sync::Arc;

use leptos::prelude::*;
use move_types::{
    Exercise, ExerciseDay, KnownExercise, Load, SESSION_KINDS, SessionAnswers, Set as LiftSet,
    Workout, number, sets_text, time_text,
};
use serde_json::json;

use super::{Refusal, Tab, day_label, send, state};
use crate::api::{Loaded, load};
use crate::ds::charts::{Line, LineChart, Series};
use crate::ds::patterns::{ACTIONS, CHIPS, HINT, MUTED};
use crate::ds::{
    Button, Card, CardDescription, CardHeader, CardTitle, Field, Heading, Icon, Input, Lucide,
    Select, SidePanel, Size, Skeleton, StepState, TEXT_AREA, Variant, step_class,
};
use crate::layout::{Initial, PanelDef};

/// A session holds this many sets of one exercise at most (the server's limit).
const MAX_SETS: usize = 30;
/// Exercises done before that are offered to add, at most.
const MAX_OFFERED: usize = 40;
/// One tap on the weight of a set moves it this far.
const KG_STEP: f64 = 2.5;

/// One set in the box: what is typed in its fields.
#[derive(Clone, Copy)]
struct Row {
    key: u32,
    /// Whether it is saved as done already.
    done: bool,
    reps: RwSignal<String>,
    min: RwSignal<String>,
    sec: RwSignal<String>,
    kg: RwSignal<String>,
}

/// The set typed as `reps` (or `min` and `sec`) and `kg`.
fn typed_set(load: Load, reps: &str, min: &str, sec: &str, kg: &str) -> Result<LiftSet, String> {
    let whole = |text: &str| match text.trim() {
        "" => Some(0),
        text => text.parse::<u32>().ok().filter(|n| *n <= 100_000),
    };
    let kg = match load {
        Load::Body => 0.0,
        _ => super::number(kg)?.unwrap_or(0.0),
    };
    if load == Load::Time {
        let secs = whole(min).zip(whole(sec)).map(|(m, s)| m * 60 + s);
        let secs = secs
            .filter(|n| *n > 0)
            .ok_or("enter the time in whole minutes and seconds.")?;
        return Ok(LiftSet {
            kg,
            ..LiftSet::timed(secs)
        });
    }
    let reps = whole(reps)
        .filter(|n| *n > 0)
        .ok_or("enter the repetitions as a whole number.")?;
    Ok(LiftSet::of(reps, kg))
}

/// One tap more or less on a time: 5 seconds for a hold, a minute from two
/// minutes up.
fn step_secs(secs: u32, more: bool) -> u32 {
    match (more, secs) {
        (true, 120..) => secs + 60,
        (true, _) => secs + 5,
        (false, 180..) => secs - 60,
        (false, 121..) => 120,
        (false, _) => secs.saturating_sub(5).max(5),
    }
}

/// An exercise left with its sets half typed, for when it is opened again.
#[derive(Clone)]
struct Left {
    date: String,
    line: Option<Entry>,
    name: String,
    load: Load,
    note: String,
    rows: Vec<Row>,
}

/// The exercise open in the side panel, with all of its sets.
#[derive(Clone, Copy)]
struct Form {
    open: RwSignal<bool>,
    /// The day it is of, and that day's kind of session: another day may be
    /// looked at while it is open.
    date: RwSignal<String>,
    kind: RwSignal<String>,
    /// The line it was opened from, as it was then.
    line: StoredValue<Option<Entry>>,
    left: StoredValue<Vec<Left>>,
    /// The line it was opened from; empty for an exercise being added.
    key: RwSignal<String>,
    /// Its id once saved.
    id: RwSignal<String>,
    name: RwSignal<String>,
    load: RwSignal<Load>,
    note: RwSignal<String>,
    rows: RwSignal<Vec<Row>>,
    next: StoredValue<u32>,
    /// What the fields of the sets belong to: the session, not the list or
    /// box whose tap made them, which may be gone while they are shown.
    owner: StoredValue<Option<Owner>>,
}

impl Form {
    fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            date: RwSignal::new(String::new()),
            kind: RwSignal::new(String::new()),
            line: StoredValue::new(None),
            left: StoredValue::new(Vec::new()),
            key: RwSignal::new(String::new()),
            id: RwSignal::new(String::new()),
            name: RwSignal::new(String::new()),
            load: RwSignal::new(Load::default()),
            note: RwSignal::new(String::new()),
            rows: RwSignal::new(Vec::new()),
            next: StoredValue::new(0),
            owner: StoredValue::new(Owner::current()),
        }
    }

    fn row(&self, set: LiftSet, done: bool) -> Row {
        let key = self.next.get_value();
        self.next.set_value(key + 1);
        let fields = || Row {
            key,
            done,
            reps: RwSignal::new(set.reps.to_string()),
            min: RwSignal::new((set.secs / 60).to_string()),
            sec: RwSignal::new((set.secs % 60).to_string()),
            kg: RwSignal::new(number(set.kg)),
        };
        match self.owner.get_value() {
            Some(owner) => owner.with(fields),
            None => fields(),
        }
    }

    /// Keep what is typed of the open exercise, for when it is opened again.
    fn put_aside(&self) {
        if !self.open.get_untracked() {
            return;
        }
        let left = Left {
            date: self.date.get_untracked(),
            line: self.line.get_value(),
            name: self.name.get_untracked(),
            load: self.load.get_untracked(),
            note: self.note.get_untracked(),
            rows: self.rows.get_untracked(),
        };
        self.left.update_value(|all| {
            all.retain(|l| !same_exercise(l, &left));
            all.push(left);
        });
        self.open.set(false);
    }

    /// Put back what was typed of an exercise, unless it has changed since.
    fn take_back(&self, line: Option<&Entry>, name: &str) {
        let date = self.date.get_untracked();
        let left = self.left.try_update_value(|all| {
            let at = all.iter().position(|l| {
                l.date == date
                    && l.line.as_ref() == line
                    && (line.is_some() || line_key(&l.name) == line_key(name))
            })?;
            Some(all.remove(at))
        });
        if let Some(left) = left.flatten() {
            self.name.set(left.name);
            self.load.set(left.load);
            self.note.set(left.note);
            self.rows.set(left.rows);
        }
    }

    /// Open a line of the session: the sets done, then the ones to do.
    fn edit(&self, line: &Entry) {
        self.show(line.load, line.done(), &line.todo);
        self.line.set_value(Some(line.clone()));
        self.key.set(line.key.clone());
        self.name.set(line.name.clone());
        if let Some(saved) = &line.saved {
            self.id.set(saved.id.clone());
            self.note.set(saved.note.clone());
        }
        self.take_back(Some(line), &line.name);
    }

    /// Open an exercise that is not in the session yet.
    fn add(&self, name: &str, load: Load, sets: &[LiftSet]) {
        self.show(load, &[], sets);
        self.name.set(name.trim().to_owned());
        self.take_back(None, name);
    }

    fn show(&self, load: Load, done: &[LiftSet], todo: &[LiftSet]) {
        let mut rows: Vec<Row> = done.iter().map(|s| self.row(*s, true)).collect();
        rows.extend(todo.iter().map(|s| self.row(*s, false)));
        if rows.is_empty() {
            let usual = usual_sets(load);
            rows.extend(usual.into_iter().map(|s| self.row(s, false)));
        }
        self.rows.set(rows);
        self.load.set(load);
        self.line.set_value(None);
        self.key.set(String::new());
        self.id.set(String::new());
        self.note.set(String::new());
        self.open.set(true);
    }

    /// Another set like the last one.
    fn add_row(&self) {
        let last = self.rows.with_untracked(|r| r.last().copied());
        let row = self.row(LiftSet::of(8, 0.0), false);
        if let Some(last) = last {
            row.reps.set(last.reps.get_untracked());
            row.min.set(last.min.get_untracked());
            row.sec.set(last.sec.get_untracked());
            row.kg.set(last.kg.get_untracked());
        }
        self.rows.update(|r| r.push(row));
    }

    /// Count the exercise another way; fields that now matter and hold
    /// nothing get a usual value.
    fn count_as(&self, load: Load) {
        self.load.set(load);
        let usual = usual_sets(load)[0];
        for row in self.rows.get_untracked() {
            let zero = |field: RwSignal<String>| {
                field.with_untracked(|t| t.trim().is_empty() || t.trim() == "0")
            };
            if load == Load::Time && zero(row.min) && zero(row.sec) {
                row.sec.set(usual.secs.to_string());
            } else if load != Load::Time && zero(row.reps) {
                row.reps.set(usual.reps.to_string());
            }
        }
    }

    /// The weight of `row` becomes `text`, and with it that of the later
    /// sets still to do that had the same one.
    fn set_kg(&self, row: Row, text: String) {
        let was = row.kg.get_untracked();
        let rows = self.rows.get_untracked();
        let later = rows.iter().skip_while(|r| r.key != row.key).skip(1);
        for r in later.filter(|r| !r.done && r.kg.with_untracked(|kg| *kg == was)) {
            r.kg.set(text.clone());
        }
        row.kg.set(text);
    }

    /// The sets typed, each with whether it was done before, or why they
    /// cannot be saved.
    fn sets(&self) -> Result<Vec<(bool, LiftSet)>, String> {
        let load = self.load.get_untracked();
        self.rows
            .get_untracked()
            .iter()
            .enumerate()
            .map(|(i, r)| {
                typed_set(
                    load,
                    &r.reps.get_untracked(),
                    &r.min.get_untracked(),
                    &r.sec.get_untracked(),
                    &r.kg.get_untracked(),
                )
                .map(|set| (r.done, set))
                .map_err(|why| format!("Set {}: {why}", i + 1))
            })
            .collect()
    }
}

/// Whether both are what was typed of the same exercise on the same day.
fn same_exercise(a: &Left, b: &Left) -> bool {
    let key = |l: &Left| match &l.line {
        Some(line) => line.key.clone(),
        None => line_key(&l.name),
    };
    a.date == b.date && key(a) == key(b)
}

/// What a first time starts from: three sets of eight, or half a minute.
fn usual_sets(load: Load) -> Vec<LiftSet> {
    match load {
        Load::Time => vec![LiftSet::timed(30)],
        _ => vec![LiftSet::of(8, 0.0); 3],
    }
}

const STEPPER: &str = "flex h-11 min-w-0 items-stretch overflow-hidden rounded-sm border border-border bg-card-strong focus-within:outline-2 focus-within:outline-offset-1 focus-within:outline-ring";
const STEP: &str = "flex w-9 shrink-0 items-center justify-center text-fg-muted hover:bg-soft hover:text-fg active:bg-soft focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring";
const STEP_FIELD: &str =
    "w-0 min-w-0 flex-1 bg-transparent p-0 text-center text-sm tabular-nums text-fg outline-none";

/// A number that is typed: a tap on it selects it, so typing replaces it.
fn number_field(
    label: String,
    decimal: bool,
    value: RwSignal<String>,
    typed: Callback<String>,
) -> impl IntoView {
    let select_all =
        |e: leptos::ev::FocusEvent| event_target::<web_sys::HtmlInputElement>(&e).select();
    view! {
        <input
            class=STEP_FIELD
            inputmode=if decimal { "decimal" } else { "numeric" }
            autocomplete="off"
            aria-label=label
            prop:value=move || value.get()
            on:focus=select_all
            on:input=move |e| typed.run(event_target_value(&e))
        />
    }
}

/// `fields` between a minus and a plus, wide enough for a thumb.
fn stepper(what: String, step: Callback<bool>, fields: impl IntoView) -> impl IntoView {
    view! {
        <div class=STEPPER>
            <button type="button" class=STEP aria-label=format!("Less: {what}") on:click=move |_| step.run(false)>
                <Lucide icon=Icon::Minus size=14 />
            </button>
            {fields}
            <button type="button" class=STEP aria-label=format!("More: {what}") on:click=move |_| step.run(true)>
                <Lucide icon=Icon::Plus size=14 />
            </button>
        </div>
    }
}

/// The columns of the sets in the panel, by what they hold.
fn set_columns(load: Load) -> &'static str {
    match load {
        Load::Body => "grid grid-cols-[1.25rem_minmax(0,1fr)_2rem] items-center gap-1.5",
        Load::Time => "grid grid-cols-[1.25rem_minmax(0,1fr)_4rem_2rem] items-center gap-1.5",
        _ => "grid grid-cols-[1.25rem_minmax(0,1fr)_minmax(0,1fr)_2rem] items-center gap-1.5",
    }
}

/// One set in the panel, every number of it open to change.
fn set_row(form: Form, i: usize, row: Row) -> impl IntoView {
    let set = i + 1;
    let step_reps = Callback::new(move |more: bool| {
        let now = row.reps.get_untracked().trim().parse::<u32>().unwrap_or(0);
        let next = now.saturating_add_signed(if more { 1 } else { -1 });
        row.reps.set(next.clamp(1, 1000).to_string());
    });
    let step_time = Callback::new(move |more: bool| {
        let part = |field: RwSignal<String>| {
            let n = field.with_untracked(|t| t.trim().parse::<u32>());
            n.unwrap_or(0).min(100_000)
        };
        let secs = step_secs(part(row.min) * 60 + part(row.sec), more);
        row.min.set((secs / 60).to_string());
        row.sec.set((secs % 60).to_string());
    });
    let step_kg = Callback::new(move |more: bool| {
        let now = super::number(&row.kg.get_untracked()).ok().flatten();
        let next = now.unwrap_or(0.0) + if more { KG_STEP } else { -KG_STEP };
        form.set_kg(row, number(next.clamp(0.0, 1000.0)));
    });
    let type_kg = Callback::new(move |text| form.set_kg(row, text));
    let plain = |field: RwSignal<String>| Callback::new(move |text| field.set(text));
    view! {
        <li class=move || set_columns(form.load.get())>
            <span class="flex justify-center text-xs tabular-nums text-fg-muted">
                {if row.done {
                    view! { <span role="img" aria-label=format!("Set {set}, done") class="text-accent"><Lucide icon=Icon::Check size=14 stroke=3.0 /></span> }.into_any()
                } else {
                    set.into_any()
                }}
            </span>
            {move || match form.load.get() {
                Load::Time => view! {
                    {stepper(format!("time of set {set}"), step_time, view! {
                        {number_field(format!("Set {set} minutes"), false, row.min, plain(row.min))}
                        <span class="self-center text-fg-muted">":"</span>
                        {number_field(format!("Set {set} seconds"), false, row.sec, plain(row.sec))}
                    })}
                    <div class=STEPPER>{number_field(format!("Set {set} extra kilograms"), true, row.kg, type_kg)}</div>
                }.into_any(),
                load => view! {
                    {stepper(
                        format!("repetitions of set {set}"),
                        step_reps,
                        number_field(format!("Set {set} repetitions"), false, row.reps, plain(row.reps)),
                    )}
                    {(load != Load::Body).then(|| stepper(
                        format!("kilograms of set {set}"),
                        step_kg,
                        number_field(format!("Set {set} kilograms"), true, row.kg, type_kg),
                    ))}
                }.into_any(),
            }}
            <button
                type="button"
                aria-label=format!("Remove set {set}")
                disabled=move || form.rows.with(Vec::len) < 2
                class="flex h-11 items-center justify-center rounded-sm text-fg-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-30"
                on:click=move |_| form.rows.update(|r| r.retain(|r| r.key != row.key))
            >
                <Lucide icon=Icon::X size=16 />
            </button>
        </li>
    }
}

/// All the sets of one exercise: saved as done with one tap, or
/// kept as the plan for the sets still to come.
#[component]
fn ExerciseForm(
    form: Form,
    error: RwSignal<Option<String>>,
    busy: RwSignal<bool>,
    /// Save it; `true` when every set shown is done.
    on_save: Callback<bool>,
    /// Take the exercise out of the session.
    on_remove: Callback<()>,
) -> impl IntoView {
    let adding = form.key.with_untracked(String::is_empty);
    let sets = move || form.rows.with(Vec::len);
    let to_do = move || form.rows.with(|r| r.iter().any(|r| !r.done));
    view! {
        // Every exercise opens in this one panel: a number typed for one must
        // not be put back as the draft of another.
        <div class="grid gap-4" data-no-draft="">
            <div class="grid gap-2">
                <div class=move || format!("{} text-center text-xs text-fg-muted", set_columns(form.load.get())) aria-hidden="true">
                    <span></span>
                    {move || match form.load.get() {
                        Load::Time => view! { <span>"min : sec"</span><span>"extra kg"</span> }.into_any(),
                        Load::Body => view! { <span>"reps"</span> }.into_any(),
                        Load::Weight => view! { <span>"reps"</span><span>"kg"</span> }.into_any(),
                        Load::Assist => view! { <span>"reps"</span><span>"kg help"</span> }.into_any(),
                    }}
                </div>
                <ul class="m-0 grid list-none gap-2 p-0">
                    <For
                        each={move || form.rows.get().into_iter().enumerate().collect::<Vec<_>>()}
                        key=|(i, row)| (*i, row.key)
                        children=move |(i, row)| set_row(form, i, row)
                    />
                </ul>
                <Button variant=Variant::Secondary disabled=Signal::derive(move || sets() >= MAX_SETS) on_click=Callback::new(move |_| form.add_row())>
                    <Lucide icon=Icon::Plus size=14 />
                    "One more set"
                </Button>
            </div>
            <details open=adding class="border-t border-line pt-3">
                <summary class="cursor-pointer text-sm text-fg-muted">"Name, counted as, note"</summary>
                <div class="mt-3 grid gap-3">
                    <div class=CHIPS role="group" aria-label="Counted as">
                        {Load::ALL.into_iter().map(|l| view! {
                            <button
                                type="button"
                                aria-pressed=move || (form.load.get() == l).to_string()
                                class=move || step_class(if form.load.get() == l { StepState::Current } else { StepState::Upcoming })
                                on:click=move |_| form.count_as(l)
                            >
                                {l.label()}
                            </button>
                        }).collect_view()}
                    </div>
                    <Input value=form.name label="Name of the exercise" placeholder="Name" />
                    <Input value=form.note label="Note" placeholder="Note: grip, tempo, how it felt" />
                </div>
            </details>
            <Refusal error />
            <div class="grid gap-2">
                <Button class="h-12" disabled=busy on_click=Callback::new(move |_| on_save.run(true))>
                    <Lucide icon=Icon::Check size=16 />
                    {move || match (to_do(), sets()) {
                        (false, _) => "Save".to_owned(),
                        (true, 1) => "Done".to_owned(),
                        (true, n) => format!("All {n} sets done"),
                    }}
                </Button>
                <div class="flex flex-wrap justify-between gap-2">
                    {move || to_do().then(|| view! {
                        <Button variant=Variant::Ghost disabled=busy on_click=Callback::new(move |_| on_save.run(false))>
                            "Keep for later"
                        </Button>
                    })}
                    {(!adding).then(|| view! {
                        <Button variant=Variant::Ghost disabled=busy on_click=Callback::new(move |_| on_remove.run(()))>
                            <Lucide icon=Icon::Trash2 size=14 />
                            "Remove"
                        </Button>
                    })}
                </div>
            </div>
        </div>
    }
}

/// Which exercise to add: one done before by a tap, or a new one by its
/// name.
#[component]
fn Picker(offered: Memo<Vec<KnownExercise>>, on_pick: Callback<String>) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let typed = Memo::new(move |_| query.with(|q| q.trim().to_owned()));
    let found = move || {
        let wanted = typed.get().to_lowercase();
        let mut found = offered.get();
        found.retain(|k| k.name.to_lowercase().contains(&wanted));
        found.truncate(MAX_OFFERED);
        found
    };
    let is_new = move || {
        let typed = typed.get();
        !typed.is_empty()
            && !offered.with(|o| o.iter().any(|k| k.name.trim().eq_ignore_ascii_case(&typed)))
    };
    view! {
        <form class="grid gap-3" data-no-draft="" on:submit=move |e| {
            e.prevent_default();
            let name = typed.get_untracked();
            if !name.is_empty() {
                on_pick.run(name);
            }
        }>
            <Input value=query label="Find an exercise or type a new one" placeholder="Find, or type a new one" />
            {move || is_new().then(|| view! {
                <Button submit=true class="h-auto min-h-11 whitespace-normal py-2">
                    <Lucide icon=Icon::Plus size=14 />
                    {format!("Add “{}”", typed.get())}
                </Button>
            })}
            <ul class="m-0 list-none p-0">
                {move || found().into_iter().map(|k| {
                    let name = k.name.clone();
                    view! {
                        <li class="border-t border-line first:border-t-0">
                            <button
                                type="button"
                                class="grid min-h-12 w-full gap-0.5 py-2 text-left hover:bg-soft focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                                on:click=move |_| on_pick.run(name.clone())
                            >
                                <span class="text-sm font-medium break-words">{k.name.clone()}</span>
                                <span class="text-xs tabular-nums text-fg-muted">{sets_text(k.load, &k.last_sets)}</span>
                            </button>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </form>
    }
}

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

/// An exercise and what was done of it: the name on its own line, the sets
/// under it on a phone and beside it on a wide screen.
pub const SET_ROW: &str = "grid gap-x-4 gap-y-0.5 border-t border-line py-2 text-sm first:border-t-0 sm:grid-cols-[minmax(0,1fr)_auto]";
/// The sets of a [`SET_ROW`].
pub const SET_ROW_SETS: &str = "tabular-nums text-fg-muted sm:text-right";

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
}

impl Entry {
    fn done(&self) -> &[LiftSet] {
        self.saved.as_ref().map_or(&[], |e| &e.sets)
    }
}

/// "8 × 40 kg", or "8 reps" with body weight.
fn set_label(load: Load, set: LiftSet) -> String {
    match load {
        Load::Body => format!("{} reps", set.reps),
        Load::Time if set.kg == 0.0 => time_text(set.secs),
        Load::Time => format!("{} @ {} kg", time_text(set.secs), number(set.kg)),
        _ => format!("{} × {} kg", set.reps, number(set.kg)),
    }
}

/// `sets` with `kg` more weight, within what can be saved.
fn heavier(sets: &[LiftSet], kg: f64) -> Vec<LiftSet> {
    sets.iter()
        .map(|s| LiftSet {
            kg: (s.kg + kg).clamp(0.0, 1000.0),
            ..*s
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

/// What an exercise of the plan goes by: its name, however it was typed.
fn line_key(name: &str) -> String {
    name.trim().to_lowercase()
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

/// The day's session, logged while it happens: pick the kind and last
/// time's session of that kind is laid out, one line for each exercise.
/// A tap logs its next set or all of them, saved at once; a tap on the
/// name opens its sets beside the page, one exercise at a time.
#[component]
fn Session(
    date: RwSignal<String>,
    workouts: Signal<Vec<Workout>>,
    known: Signal<Vec<KnownExercise>>,
    /// Opens the session to describe in words.
    describing: RwSignal<bool>,
    /// The day that is described: the one shown when it was opened.
    describe_on: RwSignal<String>,
) -> impl IntoView {
    let form = Form::new();
    let kind = RwSignal::new(String::new());
    // Exercises added to today's plan, and the planned ones left out.
    let added = RwSignal::new(Vec::<(String, Load)>::new());
    let skipped = RwSignal::new(Vec::<String>::new());
    // The sets still to do of a line, where they are not last time's.
    let plans = RwSignal::new(Vec::<(String, Vec<LiftSet>)>::new());
    let (picking, about) = (RwSignal::new(false), RwSignal::new(false));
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
            plans.set(Vec::new());
        }
        date
    });
    // The day "How it went" is about, and what was saved of it when its
    // fields were filled: what is typed stays until that changes.
    let about_day = RwSignal::new(None::<(String, String, String)>);
    let open_about = move || {
        let saved = day.with_untracked(|d| {
            d.as_ref()
                .map(|w| (w.title.clone(), w.note.clone()))
                .unwrap_or_default()
        });
        let now = (date.get_untracked(), saved.0, saved.1);
        if about_day.with_untracked(|d| d.as_ref() != Some(&now)) {
            title.set(now.1.clone());
            note.set(now.2.clone());
            about_day.set(Some(now));
        }
        error.set(None);
        form.put_aside();
        picking.set(false);
        describing.set(false);
        about.set(true);
    };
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
        plan.retain(|(name, _)| !skipped.contains(&line_key(name)));
        let date = date.get();
        let mut lines = workouts.with(|all| session(day.get().as_ref(), &plan, all, &date));
        plans.with(|plans| {
            for line in &mut lines {
                if let Some((_, todo)) = plans.iter().find(|(key, _)| *key == line.key) {
                    line.todo.clone_from(todo);
                }
            }
        });
        lines
    });
    // Exercises done before that are not in the session yet.
    let offered = Memo::new(move |_| {
        let inside: Vec<String> = lines.with(|all| all.iter().map(|l| line_key(&l.name)).collect());
        let mut offered = known.get();
        offered.retain(|k| !k.last_sets.is_empty() && !inside.contains(&line_key(&k.name)));
        offered
    });
    // The exercise in the panel: its day and its name when it was opened.
    let opened = RwSignal::new((String::new(), String::new()));
    let is_open = move |key: &str| {
        form.open.get_untracked()
            && form.key.with_untracked(|k| k == key)
            && form.date.get_untracked() == date.get_untracked()
    };
    let plan_for = move |key: String, todo: Vec<LiftSet>| {
        plans.update(|p| {
            p.retain(|(k, _)| *k != key);
            p.push((key, todo));
        });
    };
    let put = move |(on, kind): (String, String), exercise: Exercise, saved: Box<dyn FnOnce()>| {
        busy.set(true);
        let draft = json!({ "draft": {
            "date": on,
            "kind": kind,
            "exercise": exercise,
        } });
        send::<Workout>("move_save_exercise", draft, error, move |_| saved());
    };
    // Log the next `count` sets of a line as they are planned.
    let log = move |l: &Entry, count: usize| {
        let count = count.min(l.todo.len());
        if busy.get_untracked() || count == 0 {
            return;
        }
        let (now, rest) = l.todo.split_at(count);
        let saved = l.saved.clone().unwrap_or_default();
        let exercise = Exercise {
            name: l.name.clone(),
            load: l.load,
            sets: [l.done(), now].concat(),
            ..saved
        };
        let (key, rest) = (l.key.clone(), rest.to_vec());
        let of = (date.get_untracked(), kind.get_untracked());
        put(of, exercise, Box::new(move || plan_for(key, rest)));
    };
    let leave_out = move |key: &str| {
        added.update(|a| a.retain(|(name, _)| line_key(name) != key));
        plans.update(|p| p.retain(|(k, _)| k != key));
    };
    // Take the saved sets of the open exercise off the day.
    let delete = move |id: String, done: Box<dyn FnOnce()>| {
        busy.set(true);
        // A day left with nothing done and nothing said is no visit: it
        // goes with its last exercise, name and all.
        let emptied = workouts
            .with_untracked(|all| {
                let on = form.date.get_untracked();
                all.iter().find(|w| w.date == on).cloned()
            })
            .filter(|w| w.exercises.len() == 1 && w.note.trim().is_empty());
        let (cmd, id) = match emptied {
            Some(workout) => ("move_delete_workout", workout.id),
            None => ("move_delete_exercise", id),
        };
        send::<()>(cmd, json!({ "id": id }), error, move |()| done());
    };
    // What is planned is of the day shown, which may not be the form's.
    let on_its_day = move || form.date.get_untracked() == date.get_untracked();
    let remove = Callback::new(move |()| {
        let (key, id) = (form.key.get_untracked(), form.id.get_untracked());
        if busy.get_untracked() {
            return;
        }
        let gone = move || {
            if on_its_day() {
                leave_out(&key);
                skipped.update(|s| s.push(key));
            }
            form.open.set(false);
        };
        if id.is_empty() {
            gone();
        } else {
            delete(id, Box::new(gone));
        }
    });
    let save = Callback::new(move |all: bool| {
        if busy.get_untracked() {
            return;
        }
        let name = form.name.get_untracked().trim().to_owned();
        if name.is_empty() {
            return error.set(Some("Enter the name of the exercise.".to_owned()));
        }
        let sets = match form.sets() {
            Ok(sets) => sets,
            Err(why) => return error.set(Some(why)),
        };
        let (done, todo): (Vec<_>, Vec<_>) = sets.into_iter().partition(|(done, _)| all || *done);
        let plain = |sets: Vec<(bool, LiftSet)>| sets.into_iter().map(|(_, s)| s).collect();
        let (done, todo): (Vec<LiftSet>, Vec<LiftSet>) = (plain(done), plain(todo));
        let (was, id) = (form.key.get_untracked(), form.id.get_untracked());
        let exercise = Exercise {
            id: id.clone(),
            name,
            load: form.load.get_untracked(),
            sets: done,
            note: form.note.get_untracked(),
        };
        let nothing_done = exercise.sets.is_empty();
        let (name, load) = (exercise.name.clone(), exercise.load);
        let settled = move || {
            if !on_its_day() {
                return form.open.set(false);
            }
            // A line of the plan goes by its name, and keeps its place.
            let key = if was.starts_with('#') && !nothing_done {
                was
            } else {
                let key = line_key(&name);
                if was != key && !was.is_empty() {
                    leave_out(&was);
                    skipped.update(|s| s.push(was));
                }
                skipped.update(|s| s.retain(|k| *k != key));
                added.update(|a| match a.iter_mut().find(|(n, _)| line_key(n) == key) {
                    Some(line) => line.1 = load,
                    None => a.push((name, load)),
                });
                key
            };
            plan_for(key, todo);
            form.open.set(false);
        };
        match (nothing_done, id.is_empty()) {
            (false, _) => {
                let of = (form.date.get_untracked(), form.kind.get_untracked());
                put(of, exercise, Box::new(settled));
            }
            (true, true) => settled(),
            (true, false) => delete(id, Box::new(settled)),
        }
    });
    // One panel at a time: what is typed in the one before is kept.
    let only_form = move || {
        error.set(None);
        form.put_aside();
        picking.set(false);
        about.set(false);
        describing.set(false);
        form.date.set(date.get_untracked());
        form.kind.set(kind.get_untracked());
    };
    let edit = move |l: &Entry| {
        if is_open(&l.key) {
            return;
        }
        only_form();
        form.edit(l);
        opened.set((form.date.get_untracked(), l.name.clone()));
    };
    let pick = Callback::new(move |name: String| {
        picking.set(false);
        let key = line_key(&name);
        // One already in the session is changed, not added again.
        if let Some(line) =
            lines.with_untracked(|all| all.iter().find(|l| line_key(&l.name) == key).cloned())
        {
            return edit(&line);
        }
        only_form();
        let before =
            known.with_untracked(|all| all.iter().find(|k| line_key(&k.name) == key).cloned());
        match before {
            Some(k) => form.add(&k.name, k.load, &k.last_sets),
            None => form.add(&name, Load::guess(&name), &[]),
        }
        opened.set((form.date.get_untracked(), name));
    });
    let save_about = move |_| {
        let name = Some(title.get_untracked())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| kind.get_untracked());
        let on = about_day
            .with_untracked(|d| d.as_ref().map(|d| d.0.clone()))
            .unwrap_or_else(|| date.get_untracked());
        let args = json!({ "date": on, "title": name, "note": note.get_untracked() });
        send::<Workout>("move_save_workout", args, error, move |_| about.set(false));
    };
    let row = move |l: Entry| {
        let name = l.name.clone();
        // While its sets are open beside the page they are logged there: a
        // tap here would log them twice.
        let key = StoredValue::new(l.key.clone());
        let held = Signal::derive(move || {
            busy.get()
                || form.open.get()
                    && key.with_value(|key| form.key.with(|k| k == key))
                    && form.date.with(|d| date.with(|on| d == on))
        });
        let (done, left) = (l.done().len(), l.todo.len());
        let complete = done > 0 && left == 0;
        let summary = match (done, left) {
            (0, 0) => "First time".to_owned(),
            (0, _) => sets_text(l.load, &l.todo),
            (_, 0) => sets_text(l.load, l.done()),
            _ => format!(
                "{done} of {} sets · {}",
                done + left,
                sets_text(l.load, l.done())
            ),
        };
        let next = l.todo.first().map(|s| set_label(l.load, *s));
        let line = StoredValue::new(l);
        view! {
            <li class="flex items-center gap-3 border-t border-line py-2 first:border-t-0">
                <button
                    type="button"
                    role="checkbox"
                    aria-checked=complete.to_string()
                    aria-label=format!("All sets of {name} done")
                    disabled=move || held.get() || left == 0
                    data-state=if complete { "checked" } else { "unchecked" }
                    class="flex size-11 shrink-0 items-center justify-center rounded-full border border-fg-muted bg-card-strong text-fg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring data-[state=checked]:border-contrast data-[state=checked]:bg-contrast data-[state=checked]:text-fg-on-contrast"
                    on:click=move |_| line.with_value(|l| log(l, MAX_SETS))
                >
                    <Lucide icon=Icon::Check size=18 stroke=3.0 />
                </button>
                <button
                    type="button"
                    aria-haspopup="dialog"
                    class="grid min-h-11 min-w-0 flex-1 content-center gap-0.5 rounded-sm text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                    on:click=move |_| line.with_value(edit)
                >
                    <span class="text-sm font-medium break-words">{name.clone()}</span>
                    <span class="text-xs tabular-nums text-fg-muted">{summary}</span>
                </button>
                // With one set left the tick does the same.
                {next.filter(|_| left > 1).map(|next| view! {
                    <button
                        type="button"
                        disabled=move || held.get()
                        aria-label=format!("Log set {} of {name}: {next}", done + 1)
                        class="inline-flex min-h-11 shrink-0 items-center rounded-pill border border-accent bg-accent-soft px-3.5 text-sm font-medium text-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:opacity-60"
                        on:click=move |_| line.with_value(|l| log(l, 1))
                    >
                        {format!("Set {}", done + 1)}
                    </button>
                })}
            </li>
        }
    };
    let started = move || day.with(|d| d.as_ref().is_some_and(|w| !w.exercises.is_empty()));
    let form_title = Signal::derive(move || {
        // The name can be typed over in the panel; its title keeps still.
        opened.get().1
    });
    let form_about = Signal::derive(move || day_label(&form.date.get()));
    let about_when = Signal::derive(move || {
        about_day.with(|d| d.as_ref().map(|d| day_label(&d.0)).unwrap_or_default())
    });
    // Memos: opened again for something else, a panel stays and its content
    // changes.
    let (show_form, show_picker, show_about) = (
        Memo::new(move |_| form.open.get()),
        Memo::new(move |_| picking.get()),
        Memo::new(move |_| about.get()),
    );
    let boxed = move || form.open.get() || picking.get() || about.get();
    view! {
            <div class="grid gap-5">
                <Field label="Day" id="quick-date" class="max-w-44">
                    <Input value=date id="quick-date" kind="date" />
                </Field>
                // Once the session is under way its kind is settled, and the
                // chips would only be in the way.
                {move || (!started() || kind.with(String::is_empty)).then(|| view! {
                    <div class="grid gap-2">
                        <KindChips kind workouts label="What kind of session?" />
                        <p class=HINT>
                            {move || match (last.get(), kind.with(String::is_empty)) {
                                (Some((day, _)), _) => format!("Laid out as on {}.", day_label(&day)),
                                (None, true) => "Pick the kind and last time's session is laid out.".to_owned(),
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
                <Button class="h-12" on_click=Callback::new(move |_| {
                    error.set(None);
                    form.put_aside();
                    about.set(false);
                    describing.set(false);
                    picking.set(true);
                })>
                    <Lucide icon=Icon::Plus size=16 />
                    "Add an exercise"
                </Button>
                {move || (!boxed()).then(|| view! { <Refusal error /> })}
                <div class=ACTIONS>
                    {move || day.with(Option::is_some).then(|| view! {
                        <Button variant=Variant::Secondary on_click=Callback::new(move |_| open_about())>"How it went"</Button>
                    })}
                    <Button variant=Variant::Secondary on_click=Callback::new(move |_| {
                        form.put_aside();
                        picking.set(false);
                        about.set(false);
                        describe_on.set(date.get_untracked());
                        describing.set(true);
                    })>
                        "Describe it in words"
                    </Button>
                </div>
                {move || show_picker.get().then(|| view! {
                    <SidePanel title="Add an exercise" on_close=Callback::new(move |()| picking.set(false))>
                        <Picker offered on_pick=pick />
                    </SidePanel>
                })}
                {move || show_form.get().then(|| view! {
                    <SidePanel title=form_title description=form_about on_close=Callback::new(move |()| {
                        error.set(None);
                        form.open.set(false);
                    })>
                        // Drawn anew for another exercise, not for each number.
                        {move || {
                            opened.track();
                            view! { <ExerciseForm form error busy on_save=save on_remove=remove /> }
                        }}
                    </SidePanel>
                })}
                {move || show_about.get().then(|| view! {
                    <SidePanel title="How it went" description=about_when on_close=Callback::new(move |()| about.set(false))>
                        <div class="grid gap-4" data-no-draft="">
    <Field label="Name of the session" id="gym-title">
                            <Input value=title id="gym-title" placeholder="Pull day" />
                        </Field>
                        <Field label="How it went" id="gym-about">
                            <Input value=note id="gym-about" placeholder="Strong, tired, shoulder felt off" />
                        </Field>
                        </div>
    <Refusal error />
                        <Button class="h-12" on_click=Callback::new(save_about)>"Save"</Button>
                    </SidePanel>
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
    /// What was typed (kind, what was done, how it went), kept while the
    /// box is closed.
    draft: [RwSignal<String>; 3],
) -> impl IntoView {
    let [kind, did, went] = draft;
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
            move |_| {
                for field in draft {
                    field.set(String::new());
                }
                // Closed once the fields are drawn empty, so that what was
                // logged is not kept as their draft.
                set_timeout(
                    move || {
                        describing.try_set(false);
                    },
                    std::time::Duration::ZERO,
                );
            },
        );
    };
    view! {
        <div class="grid gap-5">
            <Field label="Day" id="session-date" class="max-w-44">
                <Input value=date id="session-date" kind="date" />
            </Field>
            <KindChips kind workouts label="1. What kind of session?" />
            <Field label="2. What did you do?" id="session-did" hint="Say it as you would to a friend: the exercises, the sets and repetitions or the time, the weight. \"With 40 kg help\" for assisted machines and bands.">
                <textarea
                    id="session-did"
                    class=TEXT_AREA
                    rows="4"
                    maxlength="2000"
                    placeholder="Pull ups 3x8 with 40 kg help, lat pulldown 55 kg 10, 10, 8, curls 3x12 at 12.5, plank 3x45 s, 10 min on the bike"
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

/// The exercises done before, the most frequent first.
fn load_known() -> Signal<Vec<KnownExercise>> {
    let app = state();
    let known = load::<Vec<KnownExercise>, _>("move_exercises", move || {
        app.revision.track();
        json!({})
    });
    Signal::derive(move || known.data.get().and_then(Result::ok).unwrap_or_default())
}

#[component]
fn Progress() -> impl IntoView {
    let app = state();
    let known = use_context::<GymDay>().map_or_else(load_known, |g| g.known);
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
                    <CardDescription>"The best set of each day: the heaviest weight, the least help, or the longest time."</CardDescription>
                </div>
                <div class="w-full sm:w-56"><Select value=picked options label="Exercise" /></div>
            </CardHeader>
            {move || match history.data.get() {
                Some(Ok(days)) if !days.is_empty() => {
                    let load = days.last().map(|d| d.load).unwrap_or_default();
                    let minutes = days.iter().any(|d| d.best_secs >= 180);
                    let unit = match load {
                        Load::Weight => "kg",
                        Load::Assist => "kg help",
                        Load::Body => "reps",
                        // In minutes once a set lasts some.
                        Load::Time if minutes => "min",
                        Load::Time => "s",
                    };
                    let values = days
                        .iter()
                        .map(|d| {
                            // A day counted another way is not on this scale.
                            (d.load == load).then(|| match load {
                                Load::Body => f64::from(d.reps),
                                Load::Time if minutes => f64::from(d.best_secs) / 60.0,
                                Load::Time => f64::from(d.best_secs),
                                _ => d.best_kg,
                            })
                        })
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

/// The panels of Gym. The session and the other workouts share the day shown,
/// so they stay on this page.
pub const PANELS: &[PanelDef] = &[
    PanelDef {
        id: "gym.session",
        title: "The day's session",
        page: "gym",
        movable: false,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || session_panel().into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "gym.progress",
        title: "Progress",
        page: "gym",
        movable: true,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || view! { <Progress /> }.into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "gym.others",
        title: "Other workouts",
        page: "gym",
        movable: false,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || other_workouts().into_any(),
        summary: None,
        shown: None,
    },
];

/// What the page's panels share.
#[derive(Clone, Copy)]
struct GymDay {
    /// The day shown.
    date: RwSignal<String>,
    workouts: Loaded<Vec<Workout>>,
    known: Signal<Vec<KnownExercise>>,
    /// The session is being described in words.
    describing: RwSignal<bool>,
    /// The day that is described: the one shown when it was opened.
    describe_on: RwSignal<String>,
}

impl GymDay {
    fn all(&self) -> Signal<Vec<Workout>> {
        let workouts = self.workouts;
        Signal::derive(move || workouts.data.get().and_then(Result::ok).unwrap_or_default())
    }
}

fn session_panel() -> impl IntoView {
    let app = state();
    let day = expect_context::<GymDay>();
    let GymDay {
        date,
        workouts,
        known,
        describing,
        describe_on,
    } = day;
    view! {
        <Show when=move || workouts.data.with(Option::is_none)>
            <Skeleton class="h-56 rounded-xl" />
        </Show>
        <Card>
            <CardHeader>
                <div>
                    <CardTitle level=Heading::H2>
                        {move || if date.get() == app.today.get_value() {
                            "Today's session".to_owned()
                        } else {
                            format!("Session of {}", day_label(&date.get()))
                        }}
                    </CardTitle>
                    <CardDescription>"Tick what you have done; tap a name to change its sets."</CardDescription>
                </div>
            </CardHeader>
            <Session date workouts=day.all() known describing describe_on />
        </Card>
    }
}

fn other_workouts() -> impl IntoView {
    let GymDay { date, workouts, .. } = expect_context::<GymDay>();
    view! {
        <Card>
            <CardHeader>
                <CardTitle level=Heading::H2>"Other workouts"</CardTitle>
            </CardHeader>
            {move || {
                // The day shown above is not listed a second time.
                let shown = date.get();
                let mut all = workouts.data.get().and_then(Result::ok).unwrap_or_default();
                all.retain(|w| w.date != shown);
                if all.is_empty() {
                    return view! { <p class=MUTED>"No workouts yet."</p> }.into_any();
                }
                all.into_iter().take(30).map(|w| {
                    let that_day = w.date.clone();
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
                                        date.set(that_day.clone());
                                        window().scroll_to_with_x_and_y(0.0, 0.0);
                                    })>"Open this day"</Button>
                                </div>
                            </div>
                        </details>
                    }
                }).collect_view().into_any()
            }}
        </Card>
    }
}

#[component]
pub fn Gym() -> impl IntoView {
    let app = state();
    let day = GymDay {
        date: RwSignal::new(app.today.get_value()),
        workouts: load("move_workouts", move || {
            app.revision.track();
            json!({})
        }),
        known: load_known(),
        // The session described in words, opened only when asked for.
        describing: RwSignal::new(false),
        describe_on: RwSignal::new(app.today.get_value()),
    };
    provide_context(day);
    let GymDay {
        describing,
        describe_on,
        ..
    } = day;
    let show_describing = Memo::new(move |_| describing.get());
    let draft = [(); 3].map(|()| RwSignal::new(String::new()));
    view! {
        {super::panels_of(Tab::Gym, day.workouts)}
        {move || show_describing.get().then(|| view! {
            <SidePanel title="Describe the session" on_close=Callback::new(move |()| describing.set(false))>
                <SessionForm date=describe_on workouts=day.all() describing draft />
            </SidePanel>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(reps: u32, kg: f64) -> LiftSet {
        LiftSet::of(reps, kg)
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
    fn a_set_is_read_from_what_is_typed() {
        let lifted = |reps, kg| typed_set(Load::Weight, reps, "", "", kg);
        assert_eq!(lifted(" 8 ", "42,5"), Ok(set(8, 42.5)));
        assert_eq!(lifted("8", ""), Ok(set(8, 0.0)));
        assert!(lifted("", "40").is_err());
        assert!(lifted("8.5", "40").is_err());
        assert!(lifted("8", "heavy").is_err());
        assert_eq!(typed_set(Load::Body, "8", "", "", "40"), Ok(set(8, 0.0)));
        let held = |min, sec| typed_set(Load::Time, "8", min, sec, "0");
        assert_eq!(held("", "45"), Ok(LiftSet::timed(45)));
        assert_eq!(held("1", "30"), Ok(LiftSet::timed(90)));
        assert_eq!(held("0", "90"), Ok(LiftSet::timed(90)));
        assert!(held("0", "0").is_err());
        assert!(held("a", "5").is_err());
    }

    #[test]
    fn a_time_steps_by_seconds_then_minutes() {
        let steps = [(30, 35), (115, 120), (120, 180), (600, 660)];
        for (less, more) in steps {
            assert_eq!(step_secs(less, true), more);
            assert_eq!(step_secs(more, false), less);
        }
        assert_eq!(step_secs(150, false), 120);
        assert_eq!(step_secs(5, false), 5);
        assert_eq!(set_label(Load::Time, LiftSet::timed(90)), "1 min 30 s");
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
        assert_eq!(lines[1].todo[0], set(10, 50.0));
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
