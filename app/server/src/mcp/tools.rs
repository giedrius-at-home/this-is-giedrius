//! The tools: what each is called, what it takes, and which of the
//! platform's commands it reads or writes. The tools that read are here;
//! those that write are in `writes.rs`, with the reads that only they need
//! (a preview before a change, a list to pick ids from).

use jiff::{ToSpan, Zoned, civil::Date};
use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

pub use super::writes::WRITES;

/// An answer may be this long; a longer one is sent as an outline or a page
/// of itself. About 20,000 tokens: Claude's clients cut or refuse more.
const MAX_ANSWER: usize = 60_000;
/// A value in an outline is shown as it is up to this length.
const SHORT: usize = 160;
/// The food log covers at most this many days a call.
const MAX_FOOD_DAYS: i32 = 31;
const PAGE_SIZE: u32 = 50;

/// Where the tools read: the server's command table, and the clock on the
/// owner's wall.
pub struct Platform<'a> {
    pub command: &'a dyn Fn(&str, Value) -> Result<Value, String>,
    pub now: Zoned,
}

impl std::fmt::Debug for Platform<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Platform")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

/// Every command a tool may read with. Each one only reads. Left out on
/// purpose: anything that sends or asks a model, the settings screens and
/// their secrets, and the body's pictures (`move_photo`), which are never
/// sent anywhere. The commands that change something are [`WRITES`].
pub const READS: [&str; 41] = [
    "status",
    "bank_sync_status",
    "dashboard",
    "day_summary",
    "search_transactions",
    "plot_query",
    "wishes",
    "events",
    "closure",
    "purchase_timing",
    "review",
    "move_settings",
    "move_today",
    "move_workouts",
    "move_exercises",
    "move_exercise_history",
    "move_food_day",
    "move_day_pace",
    "move_next_meal",
    "move_nutrition",
    "move_body",
    "move_watch",
    "learn_home",
    "learn_course",
    "learn_lesson",
    "learn_route",
    "learn_gaps",
    "learn_build",
    "calendar_status",
    "calendar_entries",
    "calendar_note",
    "avoidable_groups",
    "latest_brief",
    "unclassified_accounts",
    "personal_transactions",
    "preview_consolidation",
    "event_imports",
    "banks",
    "learn_reviews",
    "learn_practice",
    "manage_workspace",
];

impl Platform<'_> {
    pub(super) fn read(&self, command: &str, args: Value) -> Result<Value, String> {
        if !READS.contains(&command) {
            return Err(format!("{command} is not open to the assistant."));
        }
        (self.command)(command, args)
    }

    /// Change something, with one of [`WRITES`]. A command that answers
    /// nothing is said to be done.
    pub(super) fn write(&self, command: &str, args: Value) -> Result<Value, String> {
        if !WRITES.contains(&command) {
            return Err(format!("{command} is not open to the assistant."));
        }
        match (self.command)(command, args)? {
            Value::Null => Ok(json!({"done": true})),
            answer => Ok(answer),
        }
    }

    pub(super) fn today(&self) -> Date {
        self.now.date()
    }
}

pub(super) type Run = fn(&Args<'_>, &Platform<'_>) -> Result<Value, String>;

/// What a tool does to the platform, as its annotations tell the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Only reads.
    Read,
    /// Saves or changes something; what was there may be overwritten.
    Write,
    /// Deletes, archives or drops something.
    Delete,
}

/// One tool. `takes` is its arguments' JSON Schema properties; the types
/// they name go to the generator, which lists them under `$defs`.
#[derive(Debug)]
pub struct Tool {
    pub name: &'static str,
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub kind: Kind,
    pub(super) takes: fn(&mut SchemaGenerator) -> Value,
    pub(super) required: &'static [&'static str],
    pub(super) run: Run,
}

/// Every tool, the ones that read first.
pub fn all() -> impl Iterator<Item = &'static Tool> {
    TOOLS.iter().chain(super::writes::TOOLS)
}

/// The tool called `name`.
pub fn find(name: &str) -> Option<&'static Tool> {
    all().find(|t| t.name == name)
}

/// The schema of a `T`, described; what `T` is made of goes to `$defs`.
pub(super) fn schema_of<T: JsonSchema>(generator: &mut SchemaGenerator, what: &str) -> Value {
    let mut schema = generator.subschema_for::<T>().to_value();
    if !what.is_empty()
        && let Some(schema) = schema.as_object_mut()
    {
        schema.insert("description".into(), json!(what));
    }
    schema
}

fn generator() -> SchemaGenerator {
    SchemaSettings::draft2020_12().into_generator()
}

/// The arguments of a call.
#[derive(Debug)]
pub(super) struct Args<'a>(&'a Map<String, Value>);

impl Args<'_> {
    /// The arguments as the command takes them: all but `path` and
    /// `offset`, which are this layer's.
    pub(super) fn passed(&self) -> Value {
        let mut passed = self.0.clone();
        passed.remove("path");
        passed.remove("offset");
        Value::Object(passed)
    }

    /// [`Self::passed`], with `today` the owner's today when not given.
    pub(super) fn passed_today(&self, on: &Platform<'_>) -> Result<Value, String> {
        let today = self.date_or("today", on.today())?;
        let mut passed = self.passed();
        passed["today"] = json!(today.to_string());
        Ok(passed)
    }

    pub(super) fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name).filter(|v| !v.is_null())
    }

    pub(super) fn text(&self, name: &str) -> Result<Option<&str>, String> {
        self.get(name)
            .map(|v| v.as_str().ok_or_else(|| format!("{name} must be text.")))
            .transpose()
    }

    pub(super) fn needed(&self, name: &str) -> Result<&str, String> {
        self.text(name)?
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| format!("{name} is needed."))
    }

    pub(super) fn date(&self, name: &str) -> Result<Option<Date>, String> {
        self.text(name)?
            .map(|t| {
                t.parse()
                    .map_err(|_| format!("{name} must be a real day written YYYY-MM-DD."))
            })
            .transpose()
    }

    pub(super) fn date_or(&self, name: &str, otherwise: Date) -> Result<Date, String> {
        Ok(self.date(name)?.unwrap_or(otherwise))
    }

    fn count(&self, name: &str) -> Result<Option<u32>, String> {
        self.get(name)
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| format!("{name} must be a whole number, 0 or more."))
            })
            .transpose()
    }
}

fn none(_: &mut SchemaGenerator) -> Value {
    json!({})
}

pub(super) fn date_property(what: &str) -> Value {
    json!({"type": "string", "format": "date", "description": what})
}

fn a_day(_: &mut SchemaGenerator) -> Value {
    json!({"date": date_property("The day, YYYY-MM-DD; today when left out.")})
}

fn on_day(args: &Args<'_>, on: &Platform<'_>, command: &str) -> Result<Value, String> {
    let date = args.date_or("date", on.today())?;
    on.read(command, json!({"date": date.to_string()}))
}

/// A command's answer, or why there is none, so that one part that is off
/// does not hide the others.
fn or_error(answer: Result<Value, String>) -> Value {
    answer.unwrap_or_else(|why| json!({"unavailable": why}))
}

fn status(_: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let mut calendar = or_error(on.read("calendar_status", json!({})));
    if let Some(calendar) = calendar.as_object_mut() {
        // Its own tool answers with entries; the sign-in's address is of no use here.
        calendar.remove("coming_up");
        calendar.remove("address");
    }
    Ok(json!({
        "now": on.now.strftime("%Y-%m-%d %H:%M %A").to_string(),
        "timezone": on.now.time_zone().iana_name(),
        "money": or_error(on.read("status", json!({}))),
        "banks": or_error(on.read("bank_sync_status", json!({}))),
        "calendar": calendar,
    }))
}

fn search(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let mut query = json!({
        "q": args.text("text")?.unwrap_or(""),
        "page": args.count("page")?.unwrap_or(1).max(1),
        "page_size": args.count("page_size")?.unwrap_or(PAGE_SIZE).clamp(1, 100),
    });
    for name in ["from", "to"] {
        if let Some(date) = args.date(name)? {
            query[name] = json!(date.to_string());
        }
    }
    for name in ["account", "direction", "min", "max"] {
        if let Some(value) = args.get(name) {
            // Amounts are read as decimal text.
            query[name] = match value {
                Value::Number(n) => json!(n.to_string()),
                other => other.clone(),
            };
        }
    }
    on.read("search_transactions", json!({"query": query}))
}

fn analyse(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let period = match (args.date("from")?, args.date("to")?) {
        (None, None) => json!(args.text("period")?.unwrap_or("last6_months")),
        (Some(from), to) => {
            json!({"between": {"from": from.to_string(), "to": to.unwrap_or(on.today()).to_string()}})
        }
        (None, Some(_)) => return Err("Give from as well as to.".into()),
    };
    let mut filters = Map::new();
    for name in ["categories", "groups", "accounts", "merchant"] {
        if let Some(value) = args.get(name) {
            filters.insert(name.into(), value.clone());
        }
    }
    if let Some(only) = args.get("variable_only") {
        filters.insert("variable_only".into(), only.clone());
    }
    let mut spec = json!({
        "measures": [{"measure": args.text("measure")?.unwrap_or("spent")}],
        "by": args.text("by")?.unwrap_or("month"),
        "period": period,
        "filters": filters,
        "top": args.count("top")?.unwrap_or(20),
        "split_top": 6,
        // Only the numbers are read; a table takes every combination.
        "chart": "table",
    });
    if let Some(split) = args.get("split") {
        spec["split"] = split.clone();
    }
    on.read("plot_query", json!({"spec": spec}))
}

fn month_closure(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let month = args.needed("month")?;
    let first: Date = format!("{month}-01")
        .parse()
        .map_err(|_| "month must be written YYYY-MM.".to_owned())?;
    on.read("closure", json!({"month": first.to_string()}))
}

fn food_log(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let to = args.date_or("to", on.today())?;
    let from = args.date_or("from", to)?;
    let days = (to - from).get_days() + 1;
    if days < 1 {
        return Err("from must not be after to.".into());
    }
    if days > MAX_FOOD_DAYS {
        return Err(format!(
            "At most {MAX_FOOD_DAYS} days a call; ask for the rest in another."
        ));
    }
    let mut log = Vec::new();
    for back in 0..days {
        let date = from.saturating_add(back.days()).to_string();
        let mut day = on.read("move_food_day", json!({"date": date}))?;
        log.push(
            json!({"date": date, "drinks": day["drinks"].take(), "entries": day["entries"].take()}),
        );
    }
    Ok(json!({"days": log}))
}

fn day_so_far(_: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let ask = json!({"date": on.today().to_string(), "hour": on.now.hour()});
    Ok(json!({
        "pace": on.read("move_day_pace", ask.clone())?,
        "next_meal": on.read("move_next_meal", ask)?,
    }))
}

fn exercise(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    match args.text("name")? {
        Some(name) => on.read("move_exercise_history", json!({"name": name})),
        None => on.read("move_exercises", json!({})),
    }
}

fn learn_progress(_: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let ask = json!({"today": on.today().to_string()});
    Ok(json!({
        "home": on.read("learn_home", ask.clone())?,
        "route": on.read("learn_route", ask.clone())?,
        "gaps": on.read("learn_gaps", ask)?,
    }))
}

fn calendar(args: &Args<'_>, on: &Platform<'_>) -> Result<Value, String> {
    let from = args.date_or("from", on.today())?;
    let to = args.date_or("to", from.saturating_add(7.days()))?;
    if to < from {
        return Err("from must not be after to.".into());
    }
    on.read(
        "calendar_entries",
        json!({"from": from.to_string(), "to": to.to_string()}),
    )
}

fn an_id(what: &str) -> Value {
    json!({"id": {"type": "string", "description": what}})
}

fn by_id(args: &Args<'_>, on: &Platform<'_>, command: &str) -> Result<Value, String> {
    on.read(command, json!({"id": args.needed("id")?}))
}

/// The tools that read, in the order they are listed.
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "platform_status",
        title: "Status",
        description: "The owner's date and time now, how far the bank transactions reach, when each bank and the calendar last synced, and what is not available. Ask this first.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: status,
    },
    Tool {
        name: "money_overview",
        title: "Money overview",
        description: "The whole money dashboard as of now: net worth, cash, this month's spending and budgets per group, bills and subscriptions, planned payments, trends, forecasts, savings outlook and the money plan. It is long: without `path` expect an outline, then ask for a part, such as \"/net_worth\", \"/monthly_budgets\", \"/subscriptions\", \"/savings_outlooks\" or \"/money_plan\".",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("dashboard", json!({})),
    },
    Tool {
        name: "money_today",
        title: "Spending today",
        description: "Today's purchases, what is left a day in each spending group, and what pushed the day over.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("day_summary", json!({})),
    },
    Tool {
        name: "money_search_transactions",
        title: "Search transactions",
        description: "Single payments, newest first, with the number of matches and the total in and out over all of them (transfers between own accounts are not in the totals). Also lists the accounts with their ids.",
        kind: Kind::Read,
        takes: |_| {
            json!({
                "text": {"type": "string", "description": "Words that must all appear in the payment (name, description, category). Any case."},
                "from": date_property("First day, YYYY-MM-DD."),
                "to": date_property("Last day, YYYY-MM-DD."),
                "direction": {"type": "string", "enum": ["in", "out", "transfer"]},
                "min": {"type": "number", "description": "Smallest amount, always positive."},
                "max": {"type": "number", "description": "Largest amount, always positive."},
                "account": {"type": "string", "description": "An account_id from this tool's `accounts`."},
                "page": {"type": "integer", "minimum": 1, "default": 1},
                "page_size": {"type": "integer", "minimum": 1, "maximum": 100, "default": PAGE_SIZE},
            })
        },
        required: &[],
        run: search,
    },
    Tool {
        name: "money_analyse",
        title: "Analyse spending and income",
        description: "Money added up: one measure along one axis, over a period, filtered. Use it for questions like \"how much on groceries each month this year\" (by month, categories [\"Groceries\"]) or \"where did the money go last month\" (by category, period last_month). Category and group names are exact; find them with by=category or by=group first.",
        kind: Kind::Read,
        takes: |_| {
            let names = |what: &str| json!({"type": "array", "items": {"type": "string"}, "description": what});
            json!({
                "measure": {"type": "string", "enum": ["spent", "income", "net", "count", "average", "largest", "average_per_day"], "default": "spent"},
                "by": {"type": "string", "enum": ["day", "week", "month", "quarter", "year", "weekday", "day_of_month", "month_of_year", "category", "group", "merchant", "account", "fixed_or_variable"], "default": "month"},
                "split": {"type": "string", "enum": ["category", "group", "merchant", "account", "weekday", "year", "fixed_or_variable"], "description": "Split each point in up to 6 series; not the same as `by`."},
                "period": {"type": "string", "enum": ["this_month", "last_month", "last3_months", "last6_months", "last12_months", "this_year", "all_time"], "default": "last6_months"},
                "from": date_property("First day, instead of `period`."),
                "to": date_property("Last day, with `from`; today when left out."),
                "categories": names("Only these categories."),
                "groups": names("Only these spending groups."),
                "accounts": names("Only these accounts, by account_id."),
                "merchant": {"type": "string", "description": "Only payments whose other party has this in its name."},
                "variable_only": {"type": "boolean", "description": "Leave out bills and other fixed spending."},
                "top": {"type": "integer", "minimum": 1, "maximum": 20, "default": 20, "description": "How many categories, groups, merchants or accounts to show."},
            })
        },
        required: &[],
        run: analyse,
    },
    Tool {
        name: "money_plot_query",
        title: "Spending and income, every way to add it up",
        description: "The full query behind money_analyse and the Plots screen: one to three measures, any axis, a split into series, the value as an amount or its change, running totals (cumulative), a comparison with the period before or the average of the three before (compare), calendar or budget months (period_basis), and every filter. Use money_analyse for simple questions; this when it cannot say it. Leave out what you do not need: every field has a default.",
        kind: Kind::Read,
        takes: |g| json!({"spec": schema_of::<this_is_giedrius_types::plot::PlotSpec>(g, "What to add up and how.")}),
        required: &["spec"],
        run: |args, on| {
            let mut spec = args.get("spec").cloned().unwrap_or_else(|| json!({}));
            if spec.get("chart").is_none() {
                // Only the numbers are read; a table takes every combination.
                spec["chart"] = json!("table");
            }
            on.read("plot_query", json!({"spec": spec}))
        },
    },
    Tool {
        name: "money_accounts",
        title: "Accounts and banks",
        description: "Every account with its id, bank, role and balance, how far its transactions reach, the last imports, and the accounts that still need a role (for money_save_account_role). Owner settings (payday, timezone) are under /workspace/settings.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| {
            let mut workspace = or_error(on.read("manage_workspace", json!({})));
            if let Some(workspace) = workspace.as_object_mut() {
                // The settings screen's own history: nothing for the assistant.
                workspace.remove("revisions");
            }
            Ok(json!({
                "workspace": workspace,
                "banks": or_error(on.read("banks", json!({}))),
                "unclassified": or_error(on.read("unclassified_accounts", json!({}))),
            }))
        },
    },
    Tool {
        name: "money_spending_groups",
        title: "Spending groups",
        description: "Each spending group, and whether it counts as avoidable (by default or set by the owner).",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("avoidable_groups", json!({})),
    },
    Tool {
        name: "money_latest_brief",
        title: "The latest brief",
        description: "The last money brief that was written for the owner.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("latest_brief", json!({})),
    },
    Tool {
        name: "money_personal_transactions",
        title: "Payments to mark personal or shared",
        description: "Payments whose words match, with whether each is personal, shared or split, for money_save_personal_choice.",
        kind: Kind::Read,
        takes: |_| json!({"text": {"type": "string", "description": "Words in the payment; empty for the most recent."}}),
        required: &[],
        run: |args, on| {
            on.read(
                "personal_transactions",
                json!({"query": args.text("text")?.unwrap_or("")}),
            )
        },
    },
    Tool {
        name: "money_calendar_imports",
        title: "Calendar entries that can become events",
        description: "Calendar entries that could be turned into Money events, or linked to one (money_link_calendar_event).",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("event_imports", json!({})),
    },
    Tool {
        name: "money_wishes",
        title: "Wishes",
        description: "What the owner wants to buy or start, what is saved for each, and whether and when it fits the plan.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("wishes", json!({})),
    },
    Tool {
        name: "money_events",
        title: "Events",
        description: "Planned and past events (trips, visits, parties) with their dates, budgets and what they have cost.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("events", json!({})),
    },
    Tool {
        name: "money_month_closure",
        title: "Month closure",
        description: "How one month was or can be closed: what came in, what each group spent against its plan, what is left and where it goes.",
        kind: Kind::Read,
        takes: |_| json!({"month": {"type": "string", "pattern": "^\\d{4}-\\d{2}$", "description": "The month, YYYY-MM."}}),
        required: &["month"],
        run: month_closure,
    },
    Tool {
        name: "money_purchase_timing",
        title: "When purchases happen",
        description: "The hours and weekdays the owner buys on, from recent card payments.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("purchase_timing", json!({})),
    },
    Tool {
        name: "money_to_review",
        title: "Payments to review",
        description: "Payments that wait for the owner to confirm a category, with what is suggested.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("review", json!({})),
    },
    Tool {
        name: "move_today",
        title: "Move: a day at a glance",
        description: "Gym visits against the plan over twelve weeks, the last session, and the day's food and body figures.",
        kind: Kind::Read,
        takes: a_day,
        required: &[],
        run: |args, on| on_day(args, on, "move_today"),
    },
    Tool {
        name: "move_workouts",
        title: "Gym sessions",
        description: "The last 120 gym sessions, newest first, with every exercise and set. With load \"assist\" the kilograms are help, so less is better.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("move_workouts", json!({})),
    },
    Tool {
        name: "move_exercise_progress",
        title: "Progress on an exercise",
        description: "Each day one exercise was done, with its sets and best weight. Without a name: every exercise done, and how often.",
        kind: Kind::Read,
        takes: |_| json!({"name": {"type": "string", "description": "The exercise's name, as this tool lists it without one."}}),
        required: &[],
        run: exercise,
    },
    Tool {
        name: "move_food_log",
        title: "Food log",
        description: "What was eaten and drunk, food by food, with amounts and nutrients, over up to 31 days. For scores, targets and averages use move_food_day or move_nutrition.",
        kind: Kind::Read,
        takes: |_| {
            json!({
                "from": date_property("First day; the same as `to` when left out."),
                "to": date_property("Last day; today when left out."),
            })
        },
        required: &[],
        run: food_log,
    },
    Tool {
        name: "move_food_day",
        title: "A day's food, scored",
        description: "One day's food with its score and the parts of it, its portions by kind, and the two weeks up to it.",
        kind: Kind::Read,
        takes: a_day,
        required: &[],
        run: |args, on| {
            let mut day = on_day(args, on, "move_food_day")?;
            // The form's shortcuts for logging again say nothing about the day.
            if let Some(day) = day.as_object_mut() {
                day.remove("known");
                day.remove("dishes");
            }
            Ok(day)
        },
    },
    Tool {
        name: "move_nutrition",
        title: "Nutrition and the goal",
        description: "What the owner needs for the goal (energy, protein, fat, carbohydrates, fibre), what the last two weeks gave, how the weight is moving, and what to change.",
        kind: Kind::Read,
        takes: a_day,
        required: &[],
        run: |args, on| on_day(args, on, "move_nutrition"),
    },
    Tool {
        name: "move_day_so_far",
        title: "Today's food so far, and what to have next",
        description: "How today is going against a usual day at this hour, what is left of the targets, and ideas for the next meal from the owner's own log.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: day_so_far,
    },
    Tool {
        name: "move_body",
        title: "Body",
        description: "Weight, body fat and tape measurements over time with their source, body scans, and the days progress pictures were taken (the pictures themselves are not available).",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("move_body", json!({})),
    },
    Tool {
        name: "move_watch",
        title: "Watch",
        description: "What the watch recorded up to a day: steps, sleep and its stages, resting pulse, heart rate variability, energy, and exercise sessions over twelve weeks.",
        kind: Kind::Read,
        takes: a_day,
        required: &[],
        run: |args, on| on_day(args, on, "move_watch"),
    },
    Tool {
        name: "move_plan",
        title: "Move's plan",
        description: "The goal, the sessions and gym days planned a week, and the drinks limit.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("move_settings", json!({})),
    },
    Tool {
        name: "learn_progress",
        title: "Learn: progress",
        description: "The map of courses with how far each is, what is due today, and the gaps that questions missed have shown.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: learn_progress,
    },
    Tool {
        name: "learn_due",
        title: "Learn: questions due",
        description: "The review questions due on a day, with their ids, for learn_answer.",
        kind: Kind::Read,
        takes: |_| json!({"today": date_property("The day; today when left out.")}),
        required: &[],
        run: |args, on| {
            on.read(
                "learn_reviews",
                json!({"today": args.date_or("today", on.today())?.to_string()}),
            )
        },
    },
    Tool {
        name: "learn_practice",
        title: "Learn: practice on a lesson",
        description: "The practice questions offered on a lesson whose questions were missed, for learn_practice_answer.",
        kind: Kind::Read,
        takes: |_| json!({"lesson": {"type": "string", "description": "The lesson's id."}}),
        required: &["lesson"],
        run: |args, on| {
            on.read(
                "learn_practice",
                json!({"lesson": args.needed("lesson")?, "today": on.today().to_string()}),
            )
        },
    },
    Tool {
        name: "learn_course",
        title: "A course",
        description: "One course: its lessons with their ids and progress, its labs, its build and its reading list.",
        kind: Kind::Read,
        takes: |_| an_id("The course's id, from learn_progress."),
        required: &["id"],
        run: |args, on| by_id(args, on, "learn_course"),
    },
    Tool {
        name: "learn_lesson",
        title: "A lesson",
        description: "One lesson's text and questions, to explain it or quiz the owner on it.",
        kind: Kind::Read,
        takes: |_| an_id("The lesson's id, from learn_course."),
        required: &["id"],
        run: |args, on| by_id(args, on, "learn_lesson"),
    },
    Tool {
        name: "learn_build",
        title: "A build",
        description: "One build project: its spec, milestones reached and the measurements recorded.",
        kind: Kind::Read,
        takes: |_| an_id("The build's id, from learn_course."),
        required: &["id"],
        run: |args, on| by_id(args, on, "learn_build"),
    },
    Tool {
        name: "calendar_entries",
        title: "Calendar entries",
        description: "The owner's calendar between two days: titles, times and places. Guests and descriptions are never read.",
        kind: Kind::Read,
        takes: |_| {
            json!({
                "from": date_property("First day; today when left out."),
                "to": date_property("Last day; a week after `from` when left out."),
            })
        },
        required: &[],
        run: calendar,
    },
    Tool {
        name: "calendar_note",
        title: "What the owner can and cannot do",
        description: "The owner's general note, in their own words: what they can and cannot do these days. Read it before suggesting a plan, a workout, a meal or study.",
        kind: Kind::Read,
        takes: none,
        required: &[],
        run: |_, on| on.read("calendar_note", json!({})),
    },
];

/// The arguments every tool takes besides its own.
fn properties(tool: &Tool, generator: &mut SchemaGenerator) -> Value {
    let mut takes = (tool.takes)(generator);
    takes["path"] = json!({"type": "string", "description": "Only this part of the answer, as a JSON Pointer such as \"/net_worth\"."});
    takes["offset"] = json!({"type": "integer", "minimum": 0, "description": "Where to go on in a list that came in pages (its next_offset)."});
    takes
}

/// The tools as `tools/list` answers them.
pub fn listed() -> Vec<Value> {
    all()
        .map(|tool| {
            let mut generator = generator();
            let properties = properties(tool, &mut generator);
            let mut input = json!({
                "type": "object",
                "properties": properties,
                "required": tool.required,
                "additionalProperties": false,
            });
            let defs = generator.take_definitions(true);
            if !defs.is_empty() {
                input["$defs"] = Value::Object(defs);
            }
            json!({
                "name": tool.name,
                "title": tool.title,
                "description": tool.description,
                "inputSchema": input,
                "annotations": {
                    "readOnlyHint": tool.kind == Kind::Read,
                    "destructiveHint": tool.kind == Kind::Delete,
                    "idempotentHint": tool.kind == Kind::Read,
                    "openWorldHint": false,
                },
            })
        })
        .collect()
}

/// Run `tool`; the answer as JSON text, or what to do differently.
pub fn call(tool: &Tool, arguments: &Value, on: &Platform<'_>) -> Result<String, String> {
    let empty = Map::new();
    let given = match arguments {
        Value::Null => &empty,
        Value::Object(given) => given,
        _ => return Err("The arguments must be an object.".into()),
    };
    // A filter that is misspelled must not be dropped in silence: the
    // answer would look right and be about something else.
    let takes = properties(tool, &mut generator());
    if let Some(unknown) = given.keys().find(|k| takes.get(k.as_str()).is_none()) {
        let known: Vec<&str> = takes
            .as_object()
            .map(|t| t.keys().map(String::as_str).collect())
            .unwrap_or_default();
        return Err(format!(
            "{} does not take {unknown}. It takes: {}.",
            tool.name,
            known.join(", ")
        ));
    }
    let args = Args(given);
    let path = args.text("path")?.unwrap_or("").trim_end_matches('/');
    let offset = args.count("offset")?.unwrap_or(0) as usize;
    let answer = (tool.run)(&args, on)?;
    let part = answer.pointer(path).ok_or_else(|| {
        format!("There is nothing at {path}. Leave path out to see what there is.")
    })?;
    Ok(fitted(part, path, offset))
}

/// `part` whole when it is short enough; else a page of a list, or an
/// outline of an object that says what to ask for.
fn fitted(part: &Value, path: &str, offset: usize) -> String {
    let whole = part.to_string();
    if offset == 0 && whole.len() <= MAX_ANSWER {
        return whole;
    }
    match part {
        Value::Array(items) => page(items, path, offset),
        Value::Object(_) => json!({
            "too_long": format!("{} characters; this is an outline. Ask again with `path` for a part.", whole.len()),
            "path": path,
            "outline": outline(part, path),
        })
        .to_string(),
        // One text longer than an answer may be: its start.
        _ => whole.chars().take(MAX_ANSWER / 4).collect(),
    }
}

fn page(items: &[Value], path: &str, offset: usize) -> String {
    let mut length = 0;
    let fits: Vec<String> = items
        .iter()
        .skip(offset)
        .map(Value::to_string)
        .take_while(|item| {
            length += item.len() + 1;
            length <= MAX_ANSWER
        })
        .collect();
    let next = offset + fits.len();
    if fits.is_empty() && offset < items.len() {
        // Not even one fits: that one's outline.
        let at = format!("{path}/{offset}");
        return fitted(&items[offset], &at, 0);
    }
    let next = if next < items.len() {
        next.to_string()
    } else {
        "null".into()
    };
    format!(
        r#"{{"total":{},"offset":{offset},"next_offset":{next},"items":[{}]}}"#,
        items.len(),
        fits.join(",")
    )
}

/// Each part of an object: itself when short, else its path, kind and size.
fn outline(part: &Value, path: &str) -> Value {
    let Some(fields) = part.as_object() else {
        return Value::Null;
    };
    fields
        .iter()
        .map(|(name, value)| {
            let text = value.to_string();
            let shown = if text.len() <= SHORT {
                value.clone()
            } else {
                let kind = match value {
                    Value::Array(items) => format!("list of {}", items.len()),
                    Value::Object(inner) => {
                        let names: Vec<&str> = inner.keys().take(12).map(String::as_str).collect();
                        format!("object with {}", names.join(", "))
                    }
                    _ => "text".to_owned(),
                };
                // RFC 6901: "~" and "/" in a name are written ~0 and ~1.
                let step = name.replace('~', "~0").replace('/', "~1");
                json!({"path": format!("{path}/{step}"), "is": kind, "characters": text.len()})
            };
            (name.clone(), shown)
        })
        .collect::<Map<_, _>>()
        .into()
}
