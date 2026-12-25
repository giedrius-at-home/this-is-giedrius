//! The Events section: wishes with dates. An event owns the day-to-day
//! spending of its days, is judged on what that costs above the usual, and
//! is paced while it runs. Each event is the wish row it also is (parts,
//! saved money, must), with its own numbers, payments and dates around it.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use rust_decimal::Decimal;
use serde::Serialize;
use this_is_giedrius_types::gateway::{
    EventDetails, EventLink, EventPick, MAX_EVENT_NOTE, Wish, WishKind, WishSource,
};
use this_is_giedrius_types::report::Currency;
use this_is_giedrius_types::report::events::{
    EventDetailLine, EventPhase, EventRow, EventsView, Pace,
};
use this_is_giedrius_types::report::review::SearchRow;
use this_is_giedrius_types::report::wishes::WishMonth;

use crate::api::{NoArgs, load};
use crate::dates::day_label;
use crate::ds::patterns::{
    BADGE_TIGHT, BOARD_SECTION, BOARD_TITLE, CARD_NAME, CHECK_LABEL_START, DATE, EVENT_FORM_ROW,
    FIGURE, INLINE_TOOLS, LEGEND_ITEM, LINE_LIST, METER, METER_BLOCK, METER_SCALE, MUTED, NAME_ROW,
    PAYMENT_ROW, SKELETON_CARD, SKELETON_HEADER, STACK, TRUNCATE,
};
use crate::ds::{
    BOARD_CARD, Badge, BoardColumn, Button, CONTROL, Card, CardTone, Checkbox, Eyebrow, Facts,
    FactsRow, Field, Icon, Lucide, SidePanel, Size, Skeleton, Tone, Variant, card_class, cn,
};
use crate::format;
use crate::layout::{Initial, PageView, PanelDef};
use crate::pages::Problem;
use crate::pages::manage::calendar::{here, moment};
use crate::pages::payment_pick::{Ask, PaymentPicker};
use crate::pages::wishes::{
    AMOUNT_PATTERN, Context, Draft, DraftArgs, Fact, Ui, WishIdArgs, amount, feedback,
    parse_amount, priced, today, wish_row,
};

#[derive(Serialize)]
struct CloseArgs {
    wish_id: String,
    close: bool,
}

#[derive(Serialize)]
struct LinkArgs {
    event_id: String,
    into_id: String,
}

#[derive(Serialize)]
struct PickArgs {
    wish_id: String,
    transaction_id: String,
    pick: EventPick,
}

/// How an event's amount counts: `total` (its parts come out of it) or
/// `extra` (on top of its parts).
const MODES: [(&str, &str); 2] = [
    ("total", "In total, parts included"),
    ("extra", "Extra, on top of the parts"),
];

fn mode_select(id: String, value: RwSignal<String>) -> impl IntoView {
    view! {
        <select
            id=id
            class=CONTROL
            prop:value=move || value.get()
            on:change=move |e| value.set(event_target_value(&e))
        >
            {MODES
                .into_iter()
                .map(|(v, label)| {
                    let selected = v == value.get_untracked();
                    view! { <option value=v selected=selected>{label}</option> }
                })
                .collect_view()}
        </select>
    }
}

fn on_top(e: &EventRow) -> bool {
    e.row.wish.event.as_ref().is_some_and(|d| d.on_top)
}

/// Everything the event is planned to cost: its amount, and its parts too
/// when the amount is on top of them.
pub fn planned_total(e: &EventRow) -> Decimal {
    let parts: Decimal = if on_top(e) {
        e.row
            .children
            .iter()
            .map(|c| match c.wish.status {
                this_is_giedrius_types::gateway::WishStatus::Planned => c.wish.amount,
                this_is_giedrius_types::gateway::WishStatus::Bought => {
                    c.wish.bought.as_ref().map_or(c.wish.amount, |p| p.amount)
                }
                _ => Decimal::ZERO,
            })
            .sum()
    } else {
        Decimal::ZERO
    };
    e.row.wish.amount + parts
}

/// Made from the calendar with no amount yet.
fn unpriced(e: &EventRow) -> bool {
    e.row.wish.event.as_ref().is_some_and(|d| d.unpriced)
}

/// Whether the event carries money figures: a total, a meter, a verdict.
/// Not when it has no budget yet, nor at €0.
pub fn shows_money(e: &EventRow) -> bool {
    priced(&e.row.wish)
}

fn link(e: &EventRow) -> EventLink {
    e.row.wish.event.as_ref().map_or(EventLink::App, |d| d.link)
}

/// The mark of an event that comes from the calendar.
pub fn calendar_chip(e: &EventRow) -> Option<(Tone, &'static str)> {
    match link(e) {
        EventLink::Google => Some((Tone::Outline, "From the calendar")),
        EventLink::Removed => Some((Tone::Warning, "Removed from the calendar")),
        EventLink::App | EventLink::Kept => None,
    }
}

/// When a calendar detail happens: its day, or its day and time. A timed
/// one is read on its own clock; the caller puts it on this device's first.
pub fn detail_when(line: &EventDetailLine) -> String {
    match &line.starts_at {
        Some(at) => moment(at),
        None => day_label(&line.first_day),
    }
}

/// What an event's buttons are.
#[derive(Debug, PartialEq, Eq)]
pub struct Actions {
    /// The label of the button that opens the change form.
    pub change: &'static str,
    /// The change form has a Name box: a calendar event the owner linked to
    /// his own keeps his name.
    pub name: bool,
    /// The change form has the dates (Google's are changed in Google).
    pub dates: bool,
    /// `Back to wishes`.
    pub back: bool,
    /// `Keep` and `Drop`: its calendar entry was removed.
    pub keep_or_drop: bool,
}

pub fn actions(e: &EventRow) -> Actions {
    let link = link(e);
    let google = link == EventLink::Google;
    let name = google && own_name(&e.row.wish);
    Actions {
        change: if name {
            "Change name, amount or note"
        } else if google {
            "Change amount or note"
        } else {
            "Change dates, amount or note"
        },
        name,
        dates: !google,
        back: e.phase == EventPhase::Upcoming
            && shows_money(e)
            && !matches!(link, EventLink::Google | EventLink::Removed),
        keep_or_drop: link == EventLink::Removed,
    }
}

/// What a calendar event that may be another one offers.
#[derive(Debug, PartialEq, Eq)]
pub enum Same {
    /// A button that names the wish.
    Wish { into_id: String, button: String },
    /// The question with the event's name, and `Link them`.
    Event { into_id: String, facts: Vec<Fact> },
}

pub fn same_offer(e: &EventRow) -> Option<Same> {
    let same = e.same_as.as_ref()?;
    let into_id = same.wish_id.clone();
    Some(if same.event {
        Same::Event {
            into_id,
            facts: vec![("Same event?".to_owned(), same.name.clone())],
        }
    } else {
        Same::Wish {
            into_id,
            button: format!("Same as the wish {}", same.name),
        }
    })
}

/// Whether the event keeps the owner's name over its calendar entry's.
fn own_name(wish: &Wish) -> bool {
    wish.event.as_ref().is_some_and(|d| d.own_name)
}

/// What the change form shows and does not change: Google's facts, and the
/// plain line under them. `None` when every field is typed.
pub fn read_only(e: &EventRow) -> Option<(Vec<Fact>, &'static str)> {
    let offers = actions(e);
    if offers.dates {
        return None;
    }
    let details = e.row.wish.event.clone().unwrap_or_default();
    let mut facts = Vec::new();
    if !offers.name {
        facts.push(("Name".to_owned(), e.row.wish.name.clone()));
    }
    facts.push(("From".to_owned(), format::date(&details.starts_on)));
    facts.push(("Until".to_owned(), format::date(&details.ends_on)));
    Some((
        facts,
        if offers.name {
            "The dates follow Google Calendar. Change them there."
        } else {
            "The name and the dates follow Google Calendar. Change them there."
        },
    ))
}

/// What the link asks before it merges: the owner's event keeps its name
/// and takes the calendar's days, and it cannot be undone.
pub fn link_question(e: &EventRow) -> Option<String> {
    let same = e.same_as.as_ref()?;
    Some(format!(
        "Link {owner} with {calendar}? {owner} keeps its name. It takes the days from \
         the calendar. The two become one event. This cannot be undone.",
        owner = same.name,
        calendar = e.row.wish.name,
    ))
}

/// The event the side panel shows: the one picked, or, once a link has merged
/// it away, the event it became.
pub fn shown_event<'a>(
    events: &'a [EventRow],
    selected: &str,
    follow: Option<&str>,
) -> Option<&'a EventRow> {
    let find = |id: &str| events.iter().find(|e| e.row.wish.wish_id == id);
    find(selected).or_else(|| follow.and_then(find))
}

/// Whether a box lists its parts' prices: not on an event at €0.
pub fn part_prices(e: &EventRow) -> bool {
    !e.row.wish.is_plain_event()
}

/// The amount box read: `(amount, typed 0)`. Empty is no amount yet for an
/// event that has none, and nothing for any other; `None` when unreadable.
pub fn typed_amount(text: &str, unpriced: bool) -> Option<(Decimal, bool)> {
    if text.trim().is_empty() {
        return unpriced.then_some((Decimal::ZERO, false));
    }
    let value = parse_amount(text).ok()?;
    Some((value, value.is_zero()))
}

/// What the amount box of the change form starts with: empty while there
/// is no budget yet, not "0".
pub fn amount_text(wish: &Wish) -> String {
    if wish.event.as_ref().is_some_and(|e| e.unpriced) {
        String::new()
    } else {
        wish.amount.normalize().to_string()
    }
}

/// The change form as typed.
pub struct ChangeForm {
    pub amount: String,
    pub starts: String,
    pub ends: String,
    /// The amount is on top of the parts.
    pub extra: bool,
    pub note: String,
    /// Away from home, and without a gym, on its days.
    pub away: bool,
    pub no_gym: bool,
    /// Sent only for a calendar event with the owner's own name.
    pub name: String,
}

/// The draft the change form saves, over what is stored of the event;
/// `None` when the amount cannot be read. Google's dates stay as stored, and
/// so does the name unless it is the owner's own.
pub(crate) fn change_draft(stored: &Wish, form: &ChangeForm) -> Option<Draft> {
    let details = stored.event.clone().unwrap_or_default();
    let name = if details.link == EventLink::Google && details.own_name {
        form.name.clone()
    } else {
        stored.name.clone()
    };
    let (value, zero_typed) = typed_amount(&form.amount, details.unpriced)?;
    let (starts, ends) = if details.link == EventLink::Google {
        (details.starts_on.clone(), details.ends_on.clone())
    } else {
        (form.starts.clone(), form.ends.clone())
    };
    Some(Draft {
        wish_id: Some(stored.wish_id.clone()),
        parent_id: None,
        name,
        amount: value,
        currency: stored.currency.clone(),
        due_on: starts.clone(),
        source: stored.source.clone(),
        kind: stored.kind.clone(),
        must: stored.must,
        event: Some(EventDetails {
            starts_on: starts,
            ends_on: ends,
            on_top: form.extra,
            note: form.note.clone(),
            away: form.away,
            no_gym: form.no_gym,
            ..details
        }),
        zero_typed,
    })
}

/// The chip of an event's box: how it stands, or the ladder's verdict
/// while upcoming. None at €0, and none when over its plan (the "Over plan"
/// row says it).
pub fn box_chip(e: &EventRow) -> Option<(Tone, &'static str)> {
    if !shows_money(e) {
        return standing(e);
    }
    let chip = standing(e).unwrap_or(if e.row.short > Decimal::ZERO {
        (Tone::Negative, "Short")
    } else if e.row.tradeoffs {
        (Tone::Warning, "With trade-offs")
    } else {
        (Tone::Positive, "Affordable")
    });
    (overspent(e) <= Decimal::ZERO).then_some(chip)
}

/// The numbers of an event's box. With no budget yet only what it spent
/// once it has started; at €0 none.
pub fn box_facts(e: &EventRow, code: &str) -> Vec<Fact> {
    let m = |value: Decimal| amount(value, code);
    if !shows_money(e) {
        return if unpriced(e) && e.phase != EventPhase::Upcoming {
            vec![("Spent".to_owned(), m(e.spent))]
        } else {
            Vec::new()
        };
    }
    let mut facts = match e.phase {
        EventPhase::Upcoming => vec![("Extra to find".to_owned(), m(e.extra))],
        EventPhase::Running => {
            let mut rows = vec![("Left".to_owned(), m(e.left))];
            if e.left > Decimal::ZERO {
                rows.push(("A day".to_owned(), m(e.per_day)));
            }
            rows
        }
        EventPhase::Past => vec![("Spent".to_owned(), m(e.spent))],
    };
    let over = overspent(e);
    if over > Decimal::ZERO {
        facts.insert(0, ("Over plan".to_owned(), m(over)));
    }
    facts
}

/// The event's own numbers, one value per fact, only those that apply.
pub fn event_facts(e: &EventRow, code: &str) -> Vec<Fact> {
    let m = |value: Decimal| amount(value, code);
    if !shows_money(e) {
        if !unpriced(e) {
            return Vec::new();
        }
        let mut facts = vec![
            ("Usual those days".to_owned(), m(e.usual)),
            ("Spent".to_owned(), m(e.spent)),
        ];
        if e.phase == EventPhase::Running {
            facts.push(("Days left".to_owned(), e.days_left.to_string()));
        }
        return facts;
    }
    let wish = &e.row.wish;
    let mut facts = vec![("Planned".to_owned(), m(planned_total(e)))];
    let mut push = |label: &str, value: String| facts.push((label.to_owned(), value));
    if on_top(e) {
        push("Of it, for the days", m(wish.amount));
    }
    let parts: Decimal = e
        .row
        .children
        .iter()
        .filter(|c| c.wish.status == this_is_giedrius_types::gateway::WishStatus::Planned)
        .map(|c| c.wish.amount)
        .sum();
    if parts > Decimal::ZERO {
        push("Parts planned", m(parts));
    }
    if e.paid_ahead > Decimal::ZERO {
        push("Paid ahead", m(e.paid_ahead));
    }
    push("Usual those days", m(e.usual));
    push("Extra to find", m(e.extra));
    if e.phase == EventPhase::Upcoming {
        if let Some(fits) = e.fits_up_to {
            push("Fits without trade-offs", m(fits));
        }
    } else {
        push("Spent", m(e.spent));
    }
    if e.phase == EventPhase::Running {
        push("Left", m(e.left));
        push("Days left", e.days_left.to_string());
        if e.left > Decimal::ZERO {
            push("A day, to stay inside", m(e.per_day));
        }
    }
    facts
}

/// The chip that says how a running or finished event stands; an upcoming
/// one is judged by its wish row's own chip.
/// No budget yet comes first: nothing was planned to be over or under. An
/// event at €0 stands nowhere.
pub fn standing(e: &EventRow) -> Option<(Tone, &'static str)> {
    if unpriced(e) {
        return Some((Tone::Neutral, "No budget yet"));
    }
    if e.row.wish.is_plain_event() {
        return None;
    }
    match (e.phase, e.pace) {
        (EventPhase::Upcoming, _) => None,
        (EventPhase::Past, _) => Some((Tone::Outline, "Done")),
        (EventPhase::Running, Pace::OnTrack) => Some((Tone::Positive, "On track")),
        (EventPhase::Running, Pace::Fast) => Some((Tone::Warning, "Spending fast")),
        (EventPhase::Running, Pace::Over) => Some((Tone::Negative, "Over")),
    }
}

/// Form state of the screen, beside the wish rows' own.
#[derive(Clone, Copy)]
struct Own {
    name: RwSignal<String>,
    amount: RwSignal<String>,
    starts: RwSignal<String>,
    ends: RwSignal<String>,
    must: RwSignal<bool>,
    /// The event whose form is open, and which: `part`, `dates` or `link`.
    open: RwSignal<Option<(String, &'static str)>>,
    /// The event a link merged the open one into, shown once the refreshed
    /// view has it.
    follow: RwSignal<Option<String>>,
    part_name: RwSignal<String>,
    part_amount: RwSignal<String>,
    part_on: RwSignal<String>,
    new_name: RwSignal<String>,
    new_starts: RwSignal<String>,
    new_ends: RwSignal<String>,
    new_amount: RwSignal<String>,
    /// What the event was about: the add form's, and the change form's.
    note: RwSignal<String>,
    new_note: RwSignal<String>,
    /// Away from home, and no gym there: the add form's, and the change form's.
    away: RwSignal<bool>,
    no_gym: RwSignal<bool>,
    new_away: RwSignal<bool>,
    new_no_gym: RwSignal<bool>,
    /// `total` or `extra`: the add form's, and the change form's.
    mode: RwSignal<String>,
    new_mode: RwSignal<String>,
}

impl Own {
    fn new() -> Self {
        let text = || RwSignal::new(String::new());
        Self {
            name: text(),
            amount: text(),
            starts: text(),
            ends: text(),
            must: RwSignal::new(false),
            open: RwSignal::new(None),
            follow: RwSignal::new(None),
            part_name: text(),
            part_amount: text(),
            part_on: text(),
            new_name: text(),
            new_starts: text(),
            new_ends: text(),
            new_amount: text(),
            note: text(),
            new_note: text(),
            away: RwSignal::new(false),
            no_gym: RwSignal::new(false),
            new_away: RwSignal::new(false),
            new_no_gym: RwSignal::new(false),
            mode: RwSignal::new("total".into()),
            new_mode: RwSignal::new("total".into()),
        }
    }

    fn is_open(self, id: &str, form: &'static str) -> bool {
        self.open
            .with(|o| o.as_ref().is_some_and(|(i, f)| i == id && *f == form))
    }

    fn toggle(self, id: &str, form: &'static str) {
        let open = self.is_open(id, form);
        self.open.set((!open).then(|| (id.to_owned(), form)));
    }
}

fn text_input(id: String, value: RwSignal<String>, kind: &'static str) -> impl IntoView {
    input_box(id, value, kind, true)
}

/// A box of the form; `required` off for an amount that may stay empty.
fn input_box(
    id: String,
    value: RwSignal<String>,
    kind: &'static str,
    required: bool,
) -> impl IntoView {
    let (inputmode, pattern) = if kind == "amount" {
        (Some("decimal"), Some(AMOUNT_PATTERN))
    } else {
        (None, None)
    };
    view! {
        <input
            id=id
            type=if kind == "date" { "date" } else { "text" }
            inputmode=inputmode
            pattern=pattern
            required=required
            maxlength="128"
            class=CONTROL
            prop:value=move || value.get()
            on:input=move |e| value.set(event_target_value(&e))
        />
    }
}

/// What the event was about, in the owner's words; may stay empty.
fn note_field(id: String, value: RwSignal<String>) -> impl IntoView {
    view! {
        <Field label="What it was about (optional)" id=id.clone() class="sm:col-span-full">
            <input
                id=id
                type="text"
                maxlength=MAX_EVENT_NOTE.to_string()
                placeholder="My mom visited, I paid for nearly everything"
                class=CONTROL
                prop:value=move || value.get()
                on:input=move |e| value.set(event_target_value(&e))
            />
        </Field>
    }
}

/// What the days of the event are like, for everything that would judge
/// them by the days at home.
fn place_fields(away: RwSignal<bool>, no_gym: RwSignal<bool>) -> impl IntoView {
    let tick = |label: &'static str, value: RwSignal<bool>| {
        view! {
            <label class=CHECK_LABEL_START>
                <Checkbox
                    checked=Signal::derive(move || value.get())
                    on_change=Callback::new(move |v| value.set(v))
                />
                {label}
            </label>
        }
    };
    view! {
        <div class="col-span-full flex flex-wrap gap-x-6 gap-y-3">
            {tick("Away from home", away)}
            {tick("No gym there", no_gym)}
        </div>
    }
}

/// What the ticks mean elsewhere in the app; `None` without any.
fn place_line(away: bool, no_gym: bool) -> Option<&'static str> {
    match (away, no_gym) {
        (true, true) => Some(
            "Away from home, no gym: your coach does not judge these days by the ones at home, and the gym plan rests.",
        ),
        (true, false) => {
            Some("Away from home: your coach does not judge these days by the ones at home.")
        }
        (false, true) => Some("No gym: the gym plan rests on these days."),
        (false, false) => None,
    }
}

/// Events' panels, in their first-run order.
pub const PANELS: &[PanelDef] = &[
    PanelDef {
        id: "events.board",
        title: "Events",
        page: PAGE,
        movable: false,
        initial: Initial::Open,
        half: false,
        side: false,
        render: || with_data(board).into_any(),
        summary: None,
        shown: None,
    },
    PanelDef {
        id: "events.add",
        title: "New event",
        page: PAGE,
        movable: false,
        initial: Initial::Folded,
        half: false,
        side: false,
        render: || {
            with_data(|ui, own, d| {
                let form = add_form(ui, own, d.view.currency.clone());
                view! {
                    <Card>
                        <Eyebrow>"NEW EVENT"</Eyebrow>
                        {form}
                    </Card>
                }
                .into_any()
            })
            .into_any()
        },
        summary: None,
        shown: None,
    },
];

const PAGE: &str = "events";

/// One load of the view, with what the page reads from the report.
#[derive(Clone)]
struct Data {
    view: EventsView,
    ctx: Context,
}

/// The page state and each load by context; the picked event opens beside the
/// page, outside the panels.
#[component]
pub fn Events() -> impl IntoView {
    let ui = Ui::new();
    let own = Own::new();
    let revision = ui.app.revision;
    let view_data = load::<EventsView, _>("events", move || {
        revision.track();
        NoArgs {}
    });
    // Every panel redrawn on each load or report change, as the whole page was.
    let data = Memo::new_with_compare(
        move |_| {
            let ctx = ui.app.report.data.with(|d| {
                d.as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .map(Context::from)
                    .unwrap_or_default()
            });
            view_data.data.with(|d| {
                d.as_ref()?.as_ref().ok().map(|view| Data {
                    view: view.clone(),
                    ctx,
                })
            })
        },
        |_, _| true,
    );
    provide_context(ui);
    provide_context(own);
    provide_context(data);
    // A link merged the open event away: once the refreshed view has the
    // event it became, that one is the picked one.
    Effect::new(move |_| {
        let Some(follow) = own.follow.get() else {
            return;
        };
        let arrived = data.with(|d| {
            d.as_ref().is_some_and(|d| {
                d.view.events.iter().any(|e| e.row.wish.wish_id == follow)
                    && ui.selected.with_untracked(|s| {
                        s.as_deref()
                            .is_none_or(|s| !d.view.events.iter().any(|e| e.row.wish.wish_id == s))
                    })
            })
        });
        if arrived {
            own.follow.set(None);
            ui.selected.set(Some(follow));
        }
    });
    // A memo: a load that brings nothing new for the picked event leaves its
    // forms, and what is being typed in them, alone.
    let shown = Memo::new(move |_| {
        let id = ui.selected.get()?;
        let follow = own.follow.get();
        data.with(|d| {
            let d = d.as_ref()?;
            let event = shown_event(&d.view.events, &id, follow.as_deref()).cloned()?;
            Some((
                event,
                d.view.months.clone(),
                d.ctx.clone(),
                d.view.currency.clone(),
            ))
        })
    });
    let is_open = Memo::new(move |_| shown.with(Option::is_some));
    let title = Signal::derive(move || {
        shown.with(|s| {
            s.as_ref()
                .map(|(event, ..)| event.row.wish.name.clone())
                .unwrap_or_default()
        })
    });
    let close = Callback::new(move |()| {
        ui.leave();
        own.open.set(None);
        own.follow.set(None);
        ui.selected.set(None);
    });
    let picked = move || {
        is_open.get().then(|| {
            view! {
                <SidePanel title=title on_close=close>
                    {move || shown.get().map(|(event, months, ctx, currency)| {
                        event_block(
                            ui,
                            own,
                            &event,
                            StoredValue::new(months),
                            StoredValue::new(ctx),
                            &currency,
                        )
                    })}
                </SidePanel>
            }
        })
    };
    // None while loading, then the error, if any.
    let status = Memo::new(move |_| {
        view_data
            .data
            .with(|d| d.as_ref().map(|r| r.as_ref().err().cloned()))
    });
    move || match status.get() {
        None => view! {
            <div class=STACK>
                <Skeleton class=SKELETON_HEADER />
                <Skeleton class=SKELETON_CARD />
            </div>
        }
        .into_any(),
        Some(Some(e)) => view! { <Problem error=e /> }.into_any(),
        Some(None) => view! {
            <PageView tab="events" tab_name="Events" page=PAGE />
            {picked}
        }
        .into_any(),
    }
}

/// `f` over the page state and the loaded view.
fn with_data(f: fn(Ui, Own, &Data) -> AnyView) -> impl IntoView {
    let ui = expect_context::<Ui>();
    let own = expect_context::<Own>();
    let data = expect_context::<Memo<Option<Data>>>();
    move || data.with(|d| d.as_ref().map(|d| f(ui, own, d)))
}

/// The board: every event a box under its phase; the one picked opens with
/// its numbers, parts and payments over the page.
fn board(ui: Ui, _: Own, d: &Data) -> AnyView {
    let view = &d.view;
    let board = [
        ("Upcoming", Tone::Accent, EventPhase::Upcoming),
        ("Running", Tone::Positive, EventPhase::Running),
        ("Past", Tone::Neutral, EventPhase::Past),
    ]
    .into_iter()
    .map(|(title, tone, phase)| {
        let boxes: Vec<_> = view
            .events
            .iter()
            .filter(|e| e.phase == phase)
            .map(|e| event_box(ui, e, &view.currency.code))
            .collect();
        let count = boxes.len();
        view! { <BoardColumn title=title tone=tone count=count>{boxes}</BoardColumn> }
    })
    .collect_view();
    let empty = view.events.is_empty().then(|| {
        view! { <p class=MUTED>"No events yet."</p> }
    });
    view! {
        <section aria-label="Events board" class=cn([card_class(CardTone::Default), BOARD_SECTION])>
            <div>
                <Eyebrow>"EVENTS"</Eyebrow>
                <h2 class=BOARD_TITLE>"Planned days and trips"</h2>
            </div>
            <div class="grid items-start gap-3 md:grid-cols-3">{board}</div>
            {empty}
        </section>
    }
    .into_any()
}

/// What an event has used of its plan, past 100 when over. What is spent
/// already holds what was paid ahead.
pub fn used_percent(e: &EventRow) -> u32 {
    use rust_decimal::prelude::ToPrimitive;
    let plan = planned_total(e);
    if plan <= Decimal::ZERO {
        return 0;
    }
    (e.spent.max(Decimal::ZERO) / plan * Decimal::ONE_HUNDRED)
        .floor()
        .to_u32()
        .unwrap_or(u32::MAX)
}

/// How much an event spent past its plan; zero when inside it.
pub fn overspent(e: &EventRow) -> Decimal {
    (e.spent - planned_total(e)).max(Decimal::ZERO)
}

/// An event as a box on the board: name, plan, days, how it stands, what
/// is used, and its parts as small boxes.
fn event_box(ui: Ui, event: &EventRow, code: &str) -> impl IntoView + use<> {
    let wish = &event.row.wish;
    let id = wish.wish_id.clone();
    let m = |value: Decimal| amount(value, code);
    let days = wish.event.as_ref().map_or_else(String::new, |d| {
        if d.starts_on == d.ends_on {
            format::day_month(&d.starts_on)
        } else {
            format!(
                "{} – {}",
                format::day_month(&d.starts_on),
                format::day_month(&d.ends_on)
            )
        }
    });
    let money = shows_money(event);
    let over = if money {
        overspent(event)
    } else {
        Decimal::ZERO
    };
    let chip = box_chip(event);
    let mark = calendar_chip(event);
    let facts = box_facts(event, code);
    let percent = used_percent(event);
    let used = m(event.spent);
    let prices = part_prices(event);
    let parts = (!event.row.children.is_empty()).then(|| {
        let boxes = event
            .row
            .children
            .iter()
            .map(|part| {
                let bought = part.wish.status == this_is_giedrius_types::gateway::WishStatus::Bought;
                let cost = part.wish.bought.as_ref().map_or(part.wish.amount, |p| p.amount);
                view! {
                    <li class="flex items-baseline justify-between gap-2 rounded-sm bg-soft px-2 py-1 text-xs">
                        <span class=cn([TRUNCATE, if bought { "text-fg-muted" } else { "" }])>
                            {if bought { "\u{2713} " } else { "" }}{part.wish.name.clone()}
                        </span>
                        {prices.then(|| view! { <span class=FIGURE>{m(cost)}</span> })}
                    </li>
                }
            })
            .collect_view();
        view! { <ul class=LINE_LIST>{boxes}</ul> }
    });
    let total = money.then(|| view! { <strong class=FIGURE>{m(planned_total(event))}</strong> });
    let meter = money.then(|| {
        view! {
            <span class=METER_BLOCK>
                <span role="img" aria-label=format!("Used {used}") class=METER>
                    <i
                        class=cn(["block h-full rounded-pill", if over > Decimal::ZERO { "bg-negative" } else { "bg-accent" }])
                        style:width=format!("{}%", percent.min(100))
                    ></i>
                </span>
                <span class=METER_SCALE>
                    <span>{format!("Used {used}")}</span>
                    <span class=cn(["tabular-nums", if over > Decimal::ZERO { "font-semibold text-negative-fg" } else { "" }])>
                        {format!("{percent}%")}
                    </span>
                </span>
            </span>
        }
    });
    let facts = (!facts.is_empty()).then(|| view! { <Facts rows=facts /> });
    view! {
        <button
            type="button"
            class=cn([BOARD_CARD, "text-left transition-colors hover:border-accent"])
            on:click=move |_| {
                // A form left open in another one keeps what is typed.
                ui.selected.set(Some(id.clone()));
            }
        >
            <span class=NAME_ROW>
                <strong class=CARD_NAME>{wish.name.clone()}</strong>
                {total}
            </span>
            <span class="flex flex-wrap items-center justify-between gap-1.5 text-xs text-fg-muted">
                <span class=LEGEND_ITEM>
                    {wish.must.then(|| view! { <Badge tone=Tone::Accent class=BADGE_TIGHT>"Must"</Badge> })}
                    {mark.map(|(tone, text)| view! { <Badge tone=tone class=BADGE_TIGHT>{text}</Badge> })}
                    {chip.map(|(tone, text)| view! { <Badge tone=tone class=BADGE_TIGHT>{text}</Badge> })}
                </span>
                <span class="whitespace-nowrap">{days}</span>
            </span>
            {meter}
            {facts}
            {parts}
        </button>
    }
}

fn add_form(ui: Ui, own: Own, currency: Currency) -> impl IntoView + use<> {
    let submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        let Some((value, zero_typed)) = typed_amount(&own.amount.get_untracked(), false) else {
            ui.set_message("event-add", "Enter what you want to spend.", true);
            return;
        };
        let starts = own.starts.get_untracked();
        let draft = Draft {
            wish_id: None,
            parent_id: None,
            name: own.name.get_untracked().trim().to_owned(),
            amount: value,
            currency: currency.clone(),
            due_on: starts.clone(),
            source: WishSource::Card,
            kind: WishKind::OneOff,
            must: own.must.get_untracked(),
            event: Some(EventDetails {
                starts_on: starts,
                ends_on: own.ends.get_untracked(),
                on_top: own.mode.get_untracked() == "extra",
                note: own.note.get_untracked(),
                away: own.away.get_untracked(),
                no_gym: own.no_gym.get_untracked(),
                ..EventDetails::default()
            }),
            zero_typed,
        };
        ui.write(
            "event-add".into(),
            "save_wish",
            DraftArgs { draft },
            "Event planned.",
            move || {
                for field in [own.name, own.amount, own.starts, own.ends, own.note] {
                    field.set(String::new());
                }
                own.must.set(false);
                own.away.set(false);
                own.no_gym.set(false);
            },
        );
    };
    view! {
        <form class="mt-4 grid items-start gap-3 sm:grid-cols-2 lg:grid-cols-4" on:submit=submit>
            <Field label="Name" id="event-name">{text_input("event-name".into(), own.name, "text")}</Field>
            <Field label="First day" id="event-starts">{text_input("event-starts".into(), own.starts, "date")}</Field>
            <Field label="Last day" id="event-ends">{text_input("event-ends".into(), own.ends, "date")}</Field>
            <Field label="To spend" id="event-amount" hint="Everything those days, not only what is above the usual.">
                {text_input("event-amount".into(), own.amount, "amount")}
            </Field>
            <Field label="The amount is" id="event-mode" hint="In total: wishes put into the event come out of it. Extra: it is for the days, and those wishes come on top.">
                {mode_select("event-mode".into(), own.mode)}
            </Field>
            {note_field("event-note".into(), own.note)}
            {place_fields(own.away, own.no_gym)}
            <label class=CHECK_LABEL_START>
                <Checkbox
                    checked=Signal::derive(move || own.must.get())
                    on_change=Callback::new(move |v| own.must.set(v))
                />
                "Must happen"
            </label>
            <Button submit=true variant=Variant::Secondary class="sm:col-start-1" disabled=Signal::derive(move || ui.busy.get())>
                <Lucide icon=Icon::Plus size=15 />
                "Plan event"
            </Button>
        </form>
        {feedback(ui, "event-add".into())}
    }
}

/// One event: its standing and numbers, the wish row it is, its payments
/// and the forms that add a part, a payment or new dates.
fn event_block(
    ui: Ui,
    own: Own,
    event: &EventRow,
    months: StoredValue<Vec<WishMonth>>,
    ctx: StoredValue<Context>,
    currency: &Currency,
) -> impl IntoView + use<> {
    let code = currency.code.clone();
    let wish = event.row.wish.clone();
    let id = StoredValue::new(wish.wish_id.clone());
    let target = format!("event:{}", wish.wish_id);
    let mark = calendar_chip(event).map(|(tone, text)| view! { <Badge tone=tone>{text}</Badge> });
    let chip = standing(event).map(|(tone, text)| view! { <Badge tone=tone>{text}</Badge> });
    let facts = event_facts(event, &code);
    let facts = (!facts.is_empty()).then(|| view! { <FactsRow rows=facts /> });
    let offers = actions(event);
    let past = event.phase == EventPhase::Past;

    // What the calendar has inside the event, each on this device's clock.
    let calendar_lines = event
        .details
        .iter()
        .map(|line| {
            let here_line = EventDetailLine {
                starts_at: line.starts_at.as_deref().map(here),
                ..line.clone()
            };
            view! {
                <li class=PAYMENT_ROW>
                    <span class=DATE>{detail_when(&here_line)}</span>
                    <span class=TRUNCATE>{line.title.clone()}</span>
                    <span class=TRUNCATE>{line.location.clone()}</span>
                    <span></span>
                </li>
            }
        })
        .collect_view();
    let has_calendar_lines = !event.details.is_empty();

    // The wish or app-made event this one may be: merged into it once the
    // owner has said yes to what that does.
    let question = link_question(event).unwrap_or_default();
    let same = same_offer(event).map(|offer| {
        let (into_id, button, facts) = match offer {
            Same::Wish { into_id, button } => (into_id, button, None),
            Same::Event { into_id, facts } => (into_id, "Link them".to_owned(), Some(facts)),
        };
        let link_target = target.clone();
        let link = move |_| {
            let into_id = into_id.clone();
            let into_target = format!("event:{into_id}");
            ui.write(
                link_target.clone(),
                "link_calendar_event",
                LinkArgs {
                    event_id: id.get_value(),
                    into_id: into_id.clone(),
                },
                "Linked.",
                move || {
                    // This event is merged away: the one it became opens
                    // once the refreshed view has it.
                    own.open.set(None);
                    ui.set_message(&into_target, "Linked.", false);
                    own.follow.set(Some(into_id));
                },
            );
        };
        let ask = move |_| {
            ui.close_forms();
            id.with_value(|id| own.toggle(id, "link"));
        };
        let asking = move || id.with_value(|id| own.is_open(id, "link"));
        view! {
            <div class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                {facts.map(|rows| view! { <FactsRow rows=rows /> })}
                <Button size=Size::Sm variant=Variant::Secondary on_click=Callback::new(ask)>
                    {button}
                </Button>
            </div>
            <Show when=asking>
                <div class=INLINE_TOOLS>
                    <span>{question.clone()}</span>
                    <Button size=Size::Sm variant=Variant::Danger disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(link.clone())>
                        "Link"
                    </Button>
                    <Button size=Size::Sm variant=Variant::Secondary on_click=Callback::new(move |_| own.open.set(None))>
                        "Cancel"
                    </Button>
                </div>
            </Show>
        }
    });

    // Its calendar entry is gone: kept in the app only, or dropped through
    // the wish row's own confirm.
    let keep_target = target.clone();
    let keep = move |_| {
        ui.write(
            keep_target.clone(),
            "keep_event",
            WishIdArgs {
                wish_id: id.get_value(),
            },
            "Kept in the app.",
            || {},
        );
    };
    let drop_event = move |_| {
        ui.close_forms();
        own.open.set(None);
        ui.dropping.set(Some(id.get_value()));
    };
    let details = wish.event.clone().unwrap_or_default();
    let running = event.phase == EventPhase::Running;
    let closed = details.closed_on.is_some();

    let payments = event
        .transactions
        .iter()
        .map(|t| {
            let tx = t.transaction_id.clone();
            let target = target.clone();
            let remove = move |_| {
                ui.write(
                    target.clone(),
                    "set_event_transaction",
                    PickArgs {
                        wish_id: id.get_value(),
                        transaction_id: tx.clone(),
                        pick: EventPick::Exclude,
                    },
                    "Taken out of the event.",
                    || {},
                );
            };
            let note = if t.part_id.is_some() {
                "A part"
            } else if t.picked {
                "Picked in"
            } else {
                ""
            };
            // A bought part's payment leaves with the part, not from here.
            let action = t.part_id.is_none().then(|| {
                view! {
                    <Button size=Size::Sm variant=Variant::Ghost disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(remove)>
                        "Not part of this"
                    </Button>
                }
            });
            view! {
                <li class=PAYMENT_ROW>
                    <span class=DATE>{format::date(&t.on)}</span>
                    <span class=TRUNCATE>
                        {t.description.clone()}
                        {(!note.is_empty()).then(|| view! { <span class="ml-2 text-xs text-fg-muted">{note}</span> })}
                    </span>
                    <span class="tabular-nums">{amount(t.amount, &code)}</span>
                    <span class="min-w-[7.5rem] text-right">{action}</span>
                </li>
            }
        })
        .collect_view();
    let has_payments = !event.transactions.is_empty();
    let body = wish_row(ui, event.row.clone(), months, ctx);

    // Add a part: a sub-wish of the event.
    let part_target = target.clone();
    let part_currency = currency.clone();
    let part_default_day = details.starts_on.clone();
    let add_part = move |ev: SubmitEvent| {
        ev.prevent_default();
        let Ok(value) = parse_amount(&own.part_amount.get_untracked()) else {
            ui.set_message(&part_target, "Enter what the part costs.", true);
            return;
        };
        let draft = Draft {
            wish_id: None,
            parent_id: Some(id.get_value()),
            name: own.part_name.get_untracked().trim().to_owned(),
            amount: value,
            currency: part_currency.clone(),
            due_on: own.part_on.get_untracked(),
            source: WishSource::Card,
            kind: WishKind::OneOff,
            must: false,
            event: None,
            zero_typed: false,
        };
        ui.write(
            part_target.clone(),
            "save_wish",
            DraftArgs { draft },
            "Part added.",
            move || {
                own.part_name.set(String::new());
                own.part_amount.set(String::new());
                own.open.set(None);
            },
        );
    };

    // Add a payment: the shared picker, leaving out what the event holds.
    let pay_ask = RwSignal::new(None::<Ask>);
    let ask = StoredValue::new(Ask {
        id: wish.wish_id.clone(),
        name: wish.name.clone(),
        currency: code.clone(),
        incoming: false,
        amount: Decimal::ZERO,
        taken: Some(
            event
                .transactions
                .iter()
                .map(|t| t.transaction_id.clone())
                .collect(),
        ),
    });
    let open_pay = move |_| {
        own.open.set(None);
        pay_ask.set(Some(ask.get_value()));
    };
    let pick_target = target.clone();
    let on_pick = Callback::new(move |(a, row): (Ask, SearchRow)| {
        ui.write(
            pick_target.clone(),
            "set_event_transaction",
            PickArgs {
                wish_id: a.id,
                transaction_id: row.transaction_id,
                pick: EventPick::Pick,
            },
            "Payment added.",
            move || pay_ask.set(None),
        );
    });

    // New dates, amount or way of counting; or back to a plain wish while
    // it has not started.
    let dates_target = target.clone();
    let kept = StoredValue::new(wish.clone());
    let save_dates = move |ev: SubmitEvent| {
        ev.prevent_default();
        let form = ChangeForm {
            amount: own.new_amount.get_untracked(),
            starts: own.new_starts.get_untracked(),
            ends: own.new_ends.get_untracked(),
            extra: own.new_mode.get_untracked() == "extra",
            note: own.new_note.get_untracked(),
            away: own.new_away.get_untracked(),
            no_gym: own.new_no_gym.get_untracked(),
            name: own.new_name.get_untracked(),
        };
        let Some(draft) = kept.with_value(|stored| change_draft(stored, &form)) else {
            ui.set_message(&dates_target, "Enter what you want to spend.", true);
            return;
        };
        ui.write(
            dates_target.clone(),
            "save_wish",
            DraftArgs { draft },
            "Saved.",
            move || own.open.set(None),
        );
    };
    let back_target = target.clone();
    let back = move |_| {
        ui.write(
            back_target.clone(),
            "wish_back_from_event",
            WishIdArgs {
                wish_id: id.get_value(),
            },
            "Back among the wishes.",
            || {},
        );
    };
    let close_target = target.clone();
    let close = move |_| {
        ui.write(
            close_target.clone(),
            "close_event",
            CloseArgs {
                wish_id: id.get_value(),
                close: !closed,
            },
            if closed {
                "Open again."
            } else {
                "Closed. Nothing after yesterday follows it."
            },
            || {},
        );
    };
    let planned_amount = amount_text(&wish);
    let no_budget = details.unpriced;
    let extra = details.on_top;
    // What Google keeps, shown and not changed here.
    let google_facts = read_only(event);
    let name_box = offers.name;
    let open_dates = {
        let (starts, ends) = (details.starts_on.clone(), details.ends_on.clone());
        let note = details.note.clone();
        let (away, no_gym) = (details.away, details.no_gym);
        let name = wish.name.clone();
        move |_| {
            own.new_name.set(name.clone());
            own.new_starts.set(starts.clone());
            own.new_ends.set(ends.clone());
            own.new_amount.set(planned_amount.clone());
            own.new_note.set(note.clone());
            own.new_away.set(away);
            own.new_no_gym.set(no_gym);
            own.new_mode
                .set(if extra { "extra" } else { "total" }.into());
            id.with_value(|id| own.toggle(id, "dates"));
        }
    };
    let open_part = move |_| {
        if own.part_on.get_untracked().is_empty() {
            own.part_on.set(part_default_day.clone().max(today()));
        }
        id.with_value(|id| own.toggle(id, "part"));
    };
    let is = move |form: &'static str| id.with_value(|id| own.is_open(id, form));
    let ids = StoredValue::new(wish.wish_id.clone());
    let field_id = move |name: &str| format!("{name}-{}", ids.get_value());
    let add_part = StoredValue::new(add_part);
    let save_dates = StoredValue::new(save_dates);

    view! {
        <div>
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                {mark}
                {chip}
                {facts}
            </div>
            {(!details.note.is_empty()).then(|| view! {
                <p class=cn([MUTED, "mt-2"])>{details.note.clone()}</p>
            })}
            {place_line(details.away, details.no_gym).map(|line| view! {
                <p class=cn([MUTED, "mt-2"])>{line}</p>
            })}
            {same}
            <div class="mt-3">{body}</div>
            {has_payments.then(|| view! {
                <div class="mt-2">
                    <Eyebrow>"PAYMENTS"</Eyebrow>
                    <ul class="mt-1">{payments}</ul>
                </div>
            })}
            {has_calendar_lines.then(|| view! {
                <div class="mt-2">
                    <Eyebrow>"IN THE CALENDAR"</Eyebrow>
                    <ul class="mt-1">{calendar_lines}</ul>
                </div>
            })}
            <div class="mt-3 flex flex-wrap gap-2">
                {(!past).then(|| view! {
                    <Button size=Size::Sm variant=Variant::Secondary on_click=Callback::new(open_part)>"Add a part"</Button>
                })}
                <Button
                    size=Size::Sm
                    variant=Variant::Secondary
                    on_click=Callback::new(open_pay)
                >
                    "Add a payment"
                </Button>
                {offers.keep_or_drop.then(|| view! {
                    <Button size=Size::Sm variant=Variant::Secondary disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(keep)>
                        "Keep in the app"
                    </Button>
                    <Button size=Size::Sm variant=Variant::Ghost disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(drop_event)>
                        "Drop"
                    </Button>
                })}
                <Button size=Size::Sm variant=Variant::Ghost on_click=Callback::new(open_dates)>{offers.change}</Button>
                {offers.back.then(|| view! {
                    <Button size=Size::Sm variant=Variant::Ghost disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(back)>
                        "Back to wishes"
                    </Button>
                })}
                {(running || closed).then(|| view! {
                    <Button size=Size::Sm variant=Variant::Ghost disabled=Signal::derive(move || ui.busy.get()) on_click=Callback::new(close)>
                        {if closed { "Open again" } else { "Close now" }}
                    </Button>
                })}
            </div>
            <Show when=move || is("part")>
                <form
                    class=EVENT_FORM_ROW
                    on:submit=move |ev: SubmitEvent| add_part.with_value(|f| f(ev))
                >
                    <Field label="Part" id=field_id("part-name")>{text_input(field_id("part-name"), own.part_name, "text")}</Field>
                    <Field label="Costs" id=field_id("part-amount")>{text_input(field_id("part-amount"), own.part_amount, "amount")}</Field>
                    <Field label="By" id=field_id("part-on")>{text_input(field_id("part-on"), own.part_on, "date")}</Field>
                    <Button submit=true size=Size::Sm disabled=Signal::derive(move || ui.busy.get())>"Add part"</Button>
                </form>
            </Show>
            <PaymentPicker
                ask=pay_ask
                busy=Signal::derive(move || ui.busy.get())
                on_pick=on_pick
                otherwise="Newest first. Type a shop, a name or a description to narrow them."
            />
            <Show when=move || is("dates")>
                <form
                    class=EVENT_FORM_ROW
                    on:submit=move |ev: SubmitEvent| save_dates.with_value(|f| f(ev))
                >
                    {name_box.then(|| view! {
                        <Field label="Name" id=field_id("new-name")>{text_input(field_id("new-name"), own.new_name, "text")}</Field>
                    })}
                    {match google_facts.clone() {
                        Some((rows, line)) => view! {
                            <div class="sm:col-span-full">
                                <FactsRow rows=rows />
                                <p class=cn([MUTED, "mt-1"])>{line}</p>
                            </div>
                        }
                        .into_any(),
                        None => view! {
                            <Field label="First day" id=field_id("new-starts")>{text_input(field_id("new-starts"), own.new_starts, "date")}</Field>
                            <Field label="Last day" id=field_id("new-ends")>{text_input(field_id("new-ends"), own.new_ends, "date")}</Field>
                        }
                        .into_any(),
                    }}
                    {if no_budget {
                        view! {
                            <Field label="To spend" id=field_id("new-amount") hint="Leave it empty while there is no budget yet.">
                                {input_box(field_id("new-amount"), own.new_amount, "amount", false)}
                            </Field>
                        }
                        .into_any()
                    } else {
                        view! {
                            <Field label="To spend" id=field_id("new-amount")>
                                {text_input(field_id("new-amount"), own.new_amount, "amount")}
                            </Field>
                        }
                        .into_any()
                    }}
                    <Field label="The amount is" id=field_id("new-mode")>{mode_select(field_id("new-mode"), own.new_mode)}</Field>
                    {note_field(field_id("new-note"), own.new_note)}
                    {place_fields(own.new_away, own.new_no_gym)}
                    <Button submit=true size=Size::Sm disabled=Signal::derive(move || ui.busy.get())>"Save"</Button>
                </form>
            </Show>
            {feedback(ui, target)}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use this_is_giedrius_types::gateway::{EventLink, Wish, WishStatus};
    use this_is_giedrius_types::report::events::{EventDetailLine, SameAs};
    use this_is_giedrius_types::report::wishes::WishRow;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn row(id: &str, amount: &str, parent: Option<&str>) -> WishRow {
        WishRow {
            wish: Wish {
                wish_id: id.into(),
                parent_id: parent.map(str::to_owned),
                name: id.into(),
                amount: d(amount),
                currency: Currency::new("EUR"),
                due_on: "2026-11-30".into(),
                source: WishSource::Card,
                saved: Decimal::ZERO,
                saved_month: None,
                status: WishStatus::Planned,
                bought: None,
                kind: WishKind::OneOff,
                must: false,
                event: None,
                created_at: String::new(),
            },
            children: Vec::new(),
            rest: Decimal::ZERO,
            over_cap: false,
            monthly_set_aside: Decimal::ZERO,
            suggested_saved: Decimal::ZERO,
            short: Decimal::ZERO,
            tradeoffs: false,
            not_judged: None,
        }
    }

    fn event(phase: EventPhase) -> EventRow {
        EventRow {
            row: row("Parents", "400", None),
            phase,
            usual: d("150"),
            extra: d("250"),
            paid_ahead: Decimal::ZERO,
            spent: Decimal::ZERO,
            left: d("400"),
            days: 6,
            days_left: 0,
            per_day: Decimal::ZERO,
            pace: Pace::OnTrack,
            fits_up_to: Some(d("520")),
            months: Vec::new(),
            transactions: Vec::new(),
            details: Vec::new(),
            same_as: None,
        }
    }

    fn labels(facts: &[Fact]) -> Vec<&str> {
        facts.iter().map(|(label, _)| label.as_str()).collect()
    }

    #[test]
    fn an_upcoming_event_shows_what_it_costs_and_not_what_is_spent() {
        let facts = event_facts(&event(EventPhase::Upcoming), "EUR");
        assert_eq!(
            labels(&facts),
            [
                "Planned",
                "Usual those days",
                "Extra to find",
                "Fits without trade-offs"
            ]
        );
        assert_eq!(standing(&event(EventPhase::Upcoming)), None);
    }

    #[test]
    fn an_event_spent_past_its_plan_reads_over_not_full() {
        let e = EventRow {
            spent: d("794"),
            ..event(EventPhase::Past)
        };
        assert_eq!(used_percent(&e), 198);
        assert_eq!(overspent(&e), d("394"));
        assert_eq!(overspent(&event(EventPhase::Past)), Decimal::ZERO);
    }

    #[test]
    fn an_amount_on_top_of_the_parts_adds_them_to_the_plan() {
        let mut e = event(EventPhase::Upcoming);
        let own = e.row.wish.amount;
        e.row.children.push(row("Zoo", "18", Some("Parents")));
        // In total: the part comes out of the amount.
        assert_eq!(planned_total(&e), own);
        e.row.wish.event = Some(EventDetails {
            on_top: true,
            ..EventDetails::default()
        });
        assert_eq!(planned_total(&e), own + d("18"));
    }

    #[test]
    fn a_running_event_shows_its_pace_and_a_day_only_while_money_is_left() {
        let mut running = EventRow {
            spent: d("187.60"),
            left: d("166.40"),
            days_left: 4,
            per_day: d("41.60"),
            paid_ahead: d("28"),
            ..event(EventPhase::Running)
        };
        running.row.children.push(row("Zoo", "18", Some("Parents")));
        let facts = event_facts(&running, "EUR");
        assert_eq!(
            labels(&facts),
            [
                "Planned",
                "Parts planned",
                "Paid ahead",
                "Usual those days",
                "Extra to find",
                "Spent",
                "Left",
                "Days left",
                "A day, to stay inside"
            ]
        );
        assert_eq!(facts[8].1, "€41.60");
        let over = EventRow {
            left: d("-20"),
            pace: Pace::Over,
            ..running
        };
        assert!(!labels(&event_facts(&over, "EUR")).contains(&"A day, to stay inside"));
        assert_eq!(standing(&over), Some((Tone::Negative, "Over")));
    }

    /// An event made from the calendar: `link`, and unpriced when it has
    /// no amount yet.
    fn calendar_event(phase: EventPhase, link: EventLink, unpriced: bool) -> EventRow {
        let mut e = event(phase);
        e.row.wish.amount = Decimal::ZERO;
        e.row.wish.event = Some(EventDetails {
            starts_on: "2026-12-22".into(),
            ends_on: "2026-12-27".into(),
            entry_id: Some("g1".into()),
            link,
            unpriced,
            ..EventDetails::default()
        });
        e.extra = Decimal::ZERO;
        e.left = Decimal::ZERO;
        e.fits_up_to = None;
        e
    }

    #[test]
    fn an_unpriced_event_reads_no_budget_yet_with_usual_and_spent() {
        let e = EventRow {
            spent: d("794"),
            ..calendar_event(EventPhase::Upcoming, EventLink::Google, true)
        };
        assert_eq!(standing(&e), Some((Tone::Neutral, "No budget yet")));
        assert_eq!(
            labels(&event_facts(&e, "EUR")),
            ["Usual those days", "Spent"]
        );
        // Never over or short: nothing was planned.
        let past = EventRow {
            pace: Pace::Over,
            ..calendar_event(EventPhase::Past, EventLink::Google, true)
        };
        assert_eq!(standing(&past), Some((Tone::Neutral, "No budget yet")));
        assert_eq!(box_chip(&past), Some((Tone::Neutral, "No budget yet")));
        let running = EventRow {
            days_left: 3,
            pace: Pace::Over,
            ..calendar_event(EventPhase::Running, EventLink::Google, true)
        };
        assert_eq!(
            labels(&event_facts(&running, "EUR")),
            ["Usual those days", "Spent", "Days left"]
        );
        assert_eq!(standing(&running), Some((Tone::Neutral, "No budget yet")));
        // On the board: no total, no meter, no "Over plan", only what it spent.
        let spent = EventRow {
            spent: d("120"),
            ..running.clone()
        };
        assert!(!shows_money(&spent));
        assert_eq!(labels(&box_facts(&spent, "EUR")), ["Spent"]);
        assert!(box_facts(&e, "EUR").is_empty());
    }

    #[test]
    fn a_zero_event_is_a_plain_row() {
        for phase in [EventPhase::Upcoming, EventPhase::Running, EventPhase::Past] {
            let e = EventRow {
                spent: d("40"),
                ..calendar_event(phase, EventLink::Google, false)
            };
            assert_eq!(standing(&e), None);
            assert!(event_facts(&e, "EUR").is_empty());
            assert_eq!(box_chip(&e), None);
            assert!(box_facts(&e, "EUR").is_empty());
            assert!(!shows_money(&e));
            assert!(!part_prices(&e), "no part prices on a €0 card");
        }
        assert!(part_prices(&calendar_event(
            EventPhase::Upcoming,
            EventLink::Google,
            true
        )));
        // A priced event keeps its numbers and its chip.
        let priced = event(EventPhase::Upcoming);
        assert!(shows_money(&priced));
        assert_eq!(box_chip(&priced), Some((Tone::Positive, "Affordable")));
        assert_eq!(labels(&box_facts(&priced, "EUR")), ["Extra to find"]);
    }

    #[test]
    fn the_calendar_marks_its_events() {
        let mark = |link| calendar_chip(&calendar_event(EventPhase::Upcoming, link, true));
        assert_eq!(
            mark(EventLink::Google),
            Some((Tone::Outline, "From the calendar"))
        );
        assert_eq!(
            mark(EventLink::Removed),
            Some((Tone::Warning, "Removed from the calendar"))
        );
        assert_eq!(mark(EventLink::App), None);
        assert_eq!(mark(EventLink::Kept), None);
        assert_eq!(calendar_chip(&event(EventPhase::Upcoming)), None);
    }

    #[test]
    fn a_detail_shows_its_day_or_its_time() {
        let flight = EventDetailLine {
            entry_id: "f".into(),
            title: "Flight to Kaunas".into(),
            first_day: "2026-12-22".into(),
            starts_at: Some("2026-12-22T18:15:00+01:00".into()),
            location: "Schiphol".into(),
        };
        assert_eq!(detail_when(&flight), "Tue 22 Dec, 18:15");
        let all_day = EventDetailLine {
            first_day: "2027-01-05".into(),
            starts_at: None,
            ..flight
        };
        assert_eq!(detail_when(&all_day), "Tue 5 Jan");
    }

    #[test]
    fn each_kind_of_event_offers_its_own_buttons() {
        let google = actions(&calendar_event(
            EventPhase::Upcoming,
            EventLink::Google,
            true,
        ));
        assert_eq!(
            google,
            Actions {
                change: "Change amount or note",
                name: false,
                dates: false,
                back: false,
                keep_or_drop: false,
            }
        );
        // Linked by the owner: the name is his, the dates are Google's.
        let mut own = calendar_event(EventPhase::Upcoming, EventLink::Google, false);
        own.row.wish.event.as_mut().unwrap().own_name = true;
        assert_eq!(
            actions(&own),
            Actions {
                change: "Change name, amount or note",
                name: true,
                dates: false,
                back: false,
                keep_or_drop: false,
            }
        );
        let removed = actions(&calendar_event(
            EventPhase::Upcoming,
            EventLink::Removed,
            false,
        ));
        assert_eq!(
            removed,
            Actions {
                change: "Change dates, amount or note",
                name: false,
                dates: true,
                back: false,
                keep_or_drop: true,
            }
        );
        for link in [EventLink::App, EventLink::Kept] {
            let mut e = calendar_event(EventPhase::Upcoming, link, false);
            // No amount, none to take back to the wishes: the server refuses.
            assert!(!actions(&e).back, "€0 {link:?}");
            let unpriced = calendar_event(EventPhase::Upcoming, link, true);
            assert!(!actions(&unpriced).back, "no budget yet {link:?}");
            e.row.wish.amount = d("400");
            assert_eq!(
                actions(&e),
                Actions {
                    change: "Change dates, amount or note",
                    name: false,
                    dates: true,
                    back: true,
                    keep_or_drop: false,
                },
                "{link:?}"
            );
            // Back to wishes only before it starts.
            let running = EventRow {
                phase: EventPhase::Running,
                ..e
            };
            assert!(!actions(&running).back);
        }
    }

    #[test]
    fn a_calendar_event_like_another_offers_to_link_them() {
        let mut e = calendar_event(EventPhase::Upcoming, EventLink::Google, true);
        assert_eq!(same_offer(&e), None);
        e.same_as = Some(SameAs {
            wish_id: "w1".into(),
            name: "Kaunas".into(),
            event: false,
        });
        assert_eq!(
            same_offer(&e),
            Some(Same::Wish {
                into_id: "w1".into(),
                button: "Same as the wish Kaunas".into(),
            })
        );
        e.same_as = Some(SameAs {
            wish_id: "e1".into(),
            name: "Christmas in Kaunas".into(),
            event: true,
        });
        assert_eq!(
            same_offer(&e),
            Some(Same::Event {
                into_id: "e1".into(),
                facts: vec![("Same event?".into(), "Christmas in Kaunas".into())],
            })
        );
    }

    #[test]
    fn a_link_asks_first_and_says_what_it_does() {
        let mut e = calendar_event(EventPhase::Upcoming, EventLink::Google, true);
        e.row.wish.name = "Kaunas trip".into();
        assert_eq!(link_question(&e), None);
        e.same_as = Some(SameAs {
            wish_id: "w1".into(),
            name: "Christmas in Kaunas".into(),
            event: true,
        });
        assert_eq!(
            link_question(&e).as_deref(),
            Some(
                "Link Christmas in Kaunas with Kaunas trip? Christmas in Kaunas keeps its \
                 name. It takes the days from the calendar. The two become one event. This \
                 cannot be undone."
            )
        );
    }

    #[test]
    fn after_a_link_the_popup_shows_the_merged_event() {
        let mut merged = event(EventPhase::Upcoming);
        merged.row.wish.wish_id = "e1".into();
        let calendar = calendar_event(EventPhase::Upcoming, EventLink::Google, true);
        let before = vec![calendar.clone(), merged.clone()];
        let after = vec![merged];
        let id = |e: Option<&EventRow>| e.map(|e| e.row.wish.wish_id.clone());
        // Until the refreshed view comes, the calendar event stays open.
        assert_eq!(
            id(shown_event(&before, "Parents", Some("e1"))).as_deref(),
            Some("Parents")
        );
        // Then the event it became, without closing in between.
        assert_eq!(
            id(shown_event(&after, "Parents", Some("e1"))).as_deref(),
            Some("e1")
        );
        assert_eq!(id(shown_event(&after, "Parents", None)), None);
        assert_eq!(id(shown_event(&after, "e1", None)).as_deref(), Some("e1"));
    }

    fn form(amount: &str) -> ChangeForm {
        ChangeForm {
            amount: amount.into(),
            starts: "2026-12-23".into(),
            ends: "2026-12-28".into(),
            extra: false,
            note: "With Sanne".into(),
            away: true,
            no_gym: false,
            name: "Sanne's birthday".into(),
        }
    }

    #[test]
    fn the_change_form_shows_what_google_keeps() {
        let google = calendar_event(EventPhase::Upcoming, EventLink::Google, true);
        let (facts, line) = read_only(&google).unwrap();
        assert_eq!(labels(&facts), ["Name", "From", "Until"]);
        assert_eq!(facts[0].1, "Parents");
        assert_eq!(
            line,
            "The name and the dates follow Google Calendar. Change them there."
        );
        // Linked by the owner: only the dates are read-only.
        let mut own = google.clone();
        own.row.wish.event.as_mut().unwrap().own_name = true;
        let (facts, line) = read_only(&own).unwrap();
        assert_eq!(labels(&facts), ["From", "Until"]);
        assert_eq!(line, "The dates follow Google Calendar. Change them there.");
        // Made, kept or removed in the app: everything is typed.
        for link in [EventLink::App, EventLink::Kept, EventLink::Removed] {
            let mut e = calendar_event(EventPhase::Upcoming, link, false);
            e.row.wish.event.as_mut().unwrap().own_name = true;
            assert_eq!(read_only(&e), None, "{link:?}");
        }
    }

    #[test]
    fn an_event_with_its_own_name_sends_the_typed_name_and_googles_dates() {
        let mut own = calendar_event(EventPhase::Upcoming, EventLink::Google, false)
            .row
            .wish;
        own.event.as_mut().unwrap().own_name = true;
        let draft = change_draft(&own, &form("100")).unwrap();
        assert_eq!(draft.name, "Sanne's birthday");
        let event = draft.event.unwrap();
        assert_eq!(
            (event.starts_on.as_str(), event.ends_on.as_str()),
            ("2026-12-22", "2026-12-27")
        );
        assert!(event.own_name);
        // Without its own name the stored one goes back, whatever is typed.
        let google = calendar_event(EventPhase::Upcoming, EventLink::Google, false)
            .row
            .wish;
        assert_eq!(change_draft(&google, &form("100")).unwrap().name, "Parents");
    }

    #[test]
    fn no_budget_yet_stays_until_an_amount_is_typed() {
        let unpriced = calendar_event(EventPhase::Upcoming, EventLink::Kept, true)
            .row
            .wish;
        assert_eq!(
            amount_text(&unpriced),
            "",
            "an unpriced amount starts empty"
        );
        // Left empty: it stays without a budget.
        let empty = change_draft(&unpriced, &form("  ")).unwrap();
        assert_eq!((empty.amount, empty.zero_typed), (Decimal::ZERO, false));
        // 0 typed on purpose: €0.
        let zero = change_draft(&unpriced, &form("0")).unwrap();
        assert_eq!((zero.amount, zero.zero_typed), (Decimal::ZERO, true));
        // An amount typed.
        let typed = change_draft(&unpriced, &form("250,50")).unwrap();
        assert_eq!((typed.amount, typed.zero_typed), (d("250.50"), false));
        // A hand-made event needs an amount; 0 is one.
        let hand = event(EventPhase::Upcoming).row.wish;
        assert_eq!(amount_text(&hand), "400");
        assert!(change_draft(&hand, &form("")).is_none());
        assert!(change_draft(&hand, &form("lots")).is_none());
        let zero = change_draft(&hand, &form("0")).unwrap();
        assert_eq!((zero.amount, zero.zero_typed), (Decimal::ZERO, true));
        assert_eq!(typed_amount("0", false), Some((Decimal::ZERO, true)));
        assert_eq!(typed_amount("", false), None);
        // A priced Google event whose box was cleared: an error, not €0.
        let mut google = calendar_event(EventPhase::Upcoming, EventLink::Google, false)
            .row
            .wish;
        google.amount = d("300");
        assert_eq!(amount_text(&google), "300");
        assert!(change_draft(&google, &form("")).is_none());
        // Something unreadable on an unpriced event: an error, not empty.
        assert!(change_draft(&unpriced, &form("lots")).is_none());
    }

    #[test]
    fn a_change_keeps_what_is_stored_and_google_keeps_its_dates() {
        let mut kept = calendar_event(EventPhase::Upcoming, EventLink::Kept, true)
            .row
            .wish;
        if let Some(e) = kept.event.as_mut() {
            e.transaction_ids = vec!["t1".into()];
            e.picked_only = true;
        }
        let draft = change_draft(&kept, &form("")).unwrap();
        let event = draft.event.unwrap();
        assert_eq!(
            (event.starts_on.as_str(), event.ends_on.as_str()),
            ("2026-12-23", "2026-12-28")
        );
        assert_eq!(draft.due_on, "2026-12-23");
        assert_eq!(event.note, "With Sanne");
        assert!(event.away && !event.no_gym);
        assert_eq!(event.entry_id.as_deref(), Some("g1"));
        assert_eq!(event.link, EventLink::Kept);
        assert_eq!(event.transaction_ids, ["t1"]);
        assert!(event.picked_only);
        assert_eq!(draft.wish_id.as_deref(), Some("Parents"));
        assert_eq!(draft.name, "Parents");
        // Google's name and dates are changed in Google: the form's are not sent.
        let google = calendar_event(EventPhase::Upcoming, EventLink::Google, true)
            .row
            .wish;
        let draft = change_draft(&google, &form("100")).unwrap();
        let event = draft.event.unwrap();
        assert_eq!(
            (event.starts_on.as_str(), event.ends_on.as_str()),
            ("2026-12-22", "2026-12-27")
        );
        assert_eq!(draft.due_on, "2026-12-22");
        assert_eq!(draft.amount, d("100"));
    }
}
