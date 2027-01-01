//! The tools that change something: every command the screens save the
//! owner's data with, under the name of what it changes. Each tool's
//! arguments are the command's own, as the screens send them, and their
//! schema is made from the same Rust types the command reads them into, so
//! the two cannot drift apart.
//!
//! Left out on purpose: secrets and sign-ins (keys, tokens, passwords, bank
//! links and consents; syncing a linked bank is open), Google's client), where messages go (email, push, Telegram, the
//! brief's settings), the settings screen, imports from a file, pictures,
//! the screens' own layout, and anything that asks a model.

use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Value, json};

use super::tools::{Args, Kind, Platform, Tool, date_property, schema_of};

use move_types as mv;
use this_is_giedrius_types::{gateway as gw, report::closure as cl, report::review as rv};

/// Every command a tool may change something with.
pub const WRITES: [&str; 58] = [
    "set_avoidable_group",
    "save_budget_plan",
    "save_spending_group",
    "create_spending_group",
    "create_planned_payment",
    "archive_planned_payment",
    "tie_planned_payment",
    "closure_action",
    "save_wish",
    "record_wish_saved",
    "drop_wish",
    "plan_wish_as_event",
    "wish_back_from_event",
    "close_event",
    "keep_event",
    "link_calendar_event",
    "move_wish",
    "set_event_transaction",
    "set_wish_must",
    "mark_wish_bought",
    "start_wish",
    "save_wish_settings",
    "save_account_role",
    "save_keep_override",
    "sync_bank",
    "save_personal_choice",
    "set_transaction_category",
    "review_decisions",
    "review_batch",
    "save_review_details",
    "audit_daily_review",
    "apply_consolidation",
    "create_bill",
    "edit_bill",
    "archive_bill",
    "save_subscription_categories",
    "link_bill_payment",
    "decline_bill_match",
    "move_save_settings",
    "move_save_exercise",
    "move_delete_exercise",
    "move_save_workout",
    "move_save_session",
    "move_delete_workout",
    "move_save_food",
    "move_delete_food",
    "move_log_dish",
    "move_save_measurements",
    "move_delete_measurement",
    "move_save_scan",
    "move_delete_scan",
    "learn_reach",
    "learn_answer",
    "learn_set_milestone",
    "learn_add_measurement",
    "learn_delete_measurement",
    "learn_decide_gap",
    "learn_practice_answer",
];

fn text(what: &str) -> Value {
    json!({"type": "string", "description": what})
}

fn flag(what: &str) -> Value {
    json!({"type": "boolean", "description": what})
}

fn whole(what: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": what})
}

fn today() -> Value {
    date_property("The day it happened; today when left out.")
}

/// A command's arguments, given as they are.
fn pass(args: &Args<'_>, on: &Platform<'_>, command: &str) -> Result<Value, String> {
    on.write(command, args.passed())
}

/// The same, with `today` filled in when the call leaves it out.
fn pass_today(args: &Args<'_>, on: &Platform<'_>, command: &str) -> Result<Value, String> {
    on.write(command, args.passed_today(on)?)
}

fn one<T: JsonSchema>(g: &mut SchemaGenerator, name: &str, what: &str) -> Value {
    json!({ name: schema_of::<T>(g, what) })
}

const WISH_ID: &str = "The wish's or event's wish_id, from money_wishes or money_events.";

/// The tools that write, in the order they are listed.
pub const TOOLS: &[Tool] = &[
    // Money: budgets and groups.
    Tool {
        name: "money_save_budget_plan",
        title: "Save a month's budget plan",
        description: "Replace one month's budget plan: every group with its amount, the categories, groups and payments it holds, its importance and floor. Read the plan first (money_overview, path /monthly_budgets or money_month_closure) and send it back whole with `revision` as read: a plan changed since is refused.",
        kind: Kind::Write,
        takes: |g| {
            one::<gw::BudgetPlan>(
                g,
                "plan",
                "The whole plan; month is its first day, YYYY-MM-01.",
            )
        },
        required: &["plan"],
        run: |a, on| pass(a, on, "save_budget_plan"),
    },
    Tool {
        name: "money_set_category_group",
        title: "Put a category in a spending group",
        description: "Which spending group a category's payments count in; group null takes it out of every group. `revision` is the category's as read (money_spending_groups / money_overview).",
        kind: Kind::Write,
        takes: |_| {
            json!({
                "category": text("The category, exactly as named."),
                "group": {"type": ["string", "null"], "description": "The group; null for none."},
                "revision": whole("The mapping's revision as read; 0 for a category never mapped."),
            })
        },
        required: &["category", "revision"],
        run: |a, on| pass(a, on, "save_spending_group"),
    },
    Tool {
        name: "money_create_spending_group",
        title: "Make a spending group",
        description: "A new, empty spending group.",
        kind: Kind::Write,
        takes: |_| json!({"group": text("Its name.")}),
        required: &["group"],
        run: |a, on| pass(a, on, "create_spending_group"),
    },
    Tool {
        name: "money_set_group_avoidable",
        title: "Mark a spending group avoidable or not",
        description: "Whether a group's spending counts as avoidable; null puts it back to its default.",
        kind: Kind::Write,
        takes: |_| {
            json!({
                "group": text("The group's name, from money_spending_groups."),
                "avoidable": {"type": ["boolean", "null"]},
            })
        },
        required: &["group"],
        run: |a, on| pass(a, on, "set_avoidable_group"),
    },
    // Money: planned payments.
    Tool {
        name: "money_create_planned_payment",
        title: "Plan a payment or expected income",
        description: "A one-off payment the owner expects to make (direction outflow) or money expected in (inflow), matched to the bank payment when it comes.",
        kind: Kind::Write,
        takes: |g| one::<gw::PlannedPaymentRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "create_planned_payment"),
    },
    Tool {
        name: "money_archive_planned_payment",
        title: "Archive a planned payment",
        description: "Take a planned payment off the plan.",
        kind: Kind::Delete,
        takes: |_| json!({"plan_id": text("Its plan_id, from money_overview /planned_payments.")}),
        required: &["plan_id"],
        run: |a, on| pass(a, on, "archive_planned_payment"),
    },
    Tool {
        name: "money_tie_planned_payment",
        title: "Tie a payment to a planned one",
        description: "Say which bank payment paid a planned payment, whatever its category, amount or date; transaction_id null unties it.",
        kind: Kind::Write,
        takes: |_| {
            json!({
                "plan_id": text("The planned payment's plan_id."),
                "transaction_id": {"type": ["string", "null"], "description": "The payment's id, from money_search_transactions."},
            })
        },
        required: &["plan_id"],
        run: |a, on| pass(a, on, "tie_planned_payment"),
    },
    // Money: the month's closure and accounts.
    Tool {
        name: "money_closure_action",
        title: "Close a month: one step",
        description: "One step of closing a month, as the Closure screen takes it: moving what is left, settling a group, and the rest the schema lists. Read money_month_closure first for the ids and amounts; when its `early_close` is set, ask the owner where transactions after the close go before finalize.",
        kind: Kind::Write,
        takes: |g| one::<cl::ClosureAction>(g, "action", ""),
        required: &["action"],
        run: |a, on| pass(a, on, "closure_action"),
    },
    Tool {
        name: "money_save_account_role",
        title: "Give an account its role",
        description: "What an account is for (spending, savings, shared and so on), as money_accounts /unclassified asks.",
        kind: Kind::Write,
        takes: |g| one::<cl::AccountRoleDraft>(g, "role", ""),
        required: &["role"],
        run: |a, on| pass(a, on, "save_account_role"),
    },
    Tool {
        name: "money_save_keep_override",
        title: "Set your own amount to keep",
        description: "Replace the money plan's suggested \"keep\" amount of a spending account for one month (YYYY-MM-01) with the owner's own; leave out the amount to go back to the suggestion.",
        kind: Kind::Write,
        takes: |g| one::<cl::KeepOverride>(g, "keep", ""),
        required: &["keep"],
        run: |a, on| pass(a, on, "save_keep_override"),
    },
    Tool {
        name: "money_sync_bank",
        title: "Fetch a bank's new transactions",
        description: "Sync one linked bank now, as the Banks screen's button does. The answer's `status` says how it went (reauthorization_required: the owner must renew the consent in the app), `created` how many transactions are new. A bank still rate limited is refused; see platform_status /banks for when each last synced.",
        kind: Kind::Write,
        takes: |_| json!({"bank": {"type": "string", "enum": ["abnamro", "revolut", "swedbank"], "description": "Which bank."}}),
        required: &["bank"],
        run: |a, on| pass(a, on, "sync_bank"),
    },
    // Money: transactions and review.
    Tool {
        name: "money_set_transaction_category",
        title: "Change a payment's category",
        description: "Give one payment another category (and, with the options the schema lists, the ones like it).",
        kind: Kind::Write,
        takes: |g| one::<rv::CategoryChange>(g, "change", ""),
        required: &["change"],
        run: |a, on| pass(a, on, "set_transaction_category"),
    },
    Tool {
        name: "money_save_personal_choice",
        title: "Mark a payment personal, shared or split",
        description: "Whether a payment was the owner's own, shared, or split, as money_personal_transactions lists them.",
        kind: Kind::Write,
        takes: |g| one::<rv::PersonalChoice>(g, "choice", ""),
        required: &["choice"],
        run: |a, on| pass(a, on, "save_personal_choice"),
    },
    Tool {
        name: "money_review_decisions",
        title: "Decide payments waiting for review",
        description: "Accept or change the suggested category of payments from money_to_review, several at once.",
        kind: Kind::Write,
        takes: |g| json!({"decisions": {"type": "array", "items": schema_of::<rv::ReviewDecision>(g, ""), "minItems": 1}}),
        required: &["decisions"],
        run: |a, on| pass(a, on, "review_decisions"),
    },
    Tool {
        name: "money_review_batch",
        title: "Decide a batch of payments",
        description: "The review screen's batch: a decision for each of several payments.",
        kind: Kind::Write,
        takes: |g| json!({"items": {"type": "array", "items": schema_of::<rv::BatchDecision>(g, ""), "minItems": 1}}),
        required: &["items"],
        run: |a, on| pass(a, on, "review_batch"),
    },
    Tool {
        name: "money_save_review_details",
        title: "Save a payment's details",
        description: "The details of one payment under review (its note, merchant and the rest the schema lists).",
        kind: Kind::Write,
        takes: |g| one::<rv::DetailsSave>(g, "details", ""),
        required: &["details"],
        run: |a, on| pass(a, on, "save_review_details"),
    },
    Tool {
        name: "money_mark_reviewed",
        title: "Mark a payment checked",
        description: "Mark one payment as checked in the daily review, as it is.",
        kind: Kind::Write,
        takes: |_| json!({"transaction": text("The payment's id.")}),
        required: &["transaction"],
        run: |a, on| pass(a, on, "audit_daily_review"),
    },
    Tool {
        name: "money_preview_consolidation",
        title: "Preview merging categories or merchants",
        description: "What money_apply_consolidation would change, without changing it. Always preview first and tell the owner.",
        kind: Kind::Read,
        takes: |g| one::<rv::Consolidation>(g, "request", ""),
        required: &["request"],
        run: |a, on| on.read("preview_consolidation", a.passed()),
    },
    Tool {
        name: "money_apply_consolidation",
        title: "Merge categories or merchants",
        description: "Merge names into one across every payment, as previewed with money_preview_consolidation.",
        kind: Kind::Write,
        takes: |g| one::<rv::Consolidation>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "apply_consolidation"),
    },
    // Money: bills and subscriptions.
    Tool {
        name: "money_create_bill",
        title: "Add a bill or subscription",
        description: "A recurring bill or subscription, with its amount, how often and how its payments are matched.",
        kind: Kind::Write,
        takes: |g| one::<gw::BillCreateRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "create_bill"),
    },
    Tool {
        name: "money_edit_bill",
        title: "Change a bill",
        description: "Change a bill or subscription; its id from money_overview /subscriptions.",
        kind: Kind::Write,
        takes: |g| one::<gw::BillEditRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "edit_bill"),
    },
    Tool {
        name: "money_archive_bill",
        title: "Archive a bill",
        description: "Stop a bill or subscription; its past payments stay.",
        kind: Kind::Delete,
        takes: |g| one::<gw::BillRef>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "archive_bill"),
    },
    Tool {
        name: "money_save_subscription_categories",
        title: "Which categories are subscriptions",
        description: "The categories whose payments count as subscriptions.",
        kind: Kind::Write,
        takes: |g| one::<gw::SubscriptionCategoriesRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "save_subscription_categories"),
    },
    Tool {
        name: "money_link_bill_payment",
        title: "Link a payment to a bill",
        description: "Say a payment paid a bill.",
        kind: Kind::Write,
        takes: |g| one::<gw::BillMatchRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "link_bill_payment"),
    },
    Tool {
        name: "money_decline_bill_match",
        title: "Say a payment is not a bill's",
        description: "Turn down a suggested match between a payment and a bill.",
        kind: Kind::Write,
        takes: |g| one::<gw::BillMatchRequest>(g, "request", ""),
        required: &["request"],
        run: |a, on| pass(a, on, "decline_bill_match"),
    },
    // Money: wishes.
    Tool {
        name: "money_save_wish",
        title: "Add or change a wish",
        description: "A wish (something to buy or start) or an event (with `event` set). Without wish_id it is new; with one, that wish is replaced by what is sent, so read it first (money_wishes / money_events) and send it whole.",
        kind: Kind::Write,
        takes: |g| one::<gw::WishDraft>(g, "draft", ""),
        required: &["draft"],
        run: |a, on| pass(a, on, "save_wish"),
    },
    Tool {
        name: "money_record_wish_saved",
        title: "Record what is saved for a wish",
        description: "How much is put aside for a wish so far, in all.",
        kind: Kind::Write,
        takes: |g| json!({"wish_id": text(WISH_ID), "saved": schema_of::<rust_decimal::Decimal>(g, "The total saved, a decimal.")}),
        required: &["wish_id", "saved"],
        run: |a, on| pass(a, on, "record_wish_saved"),
    },
    Tool {
        name: "money_set_wish_must",
        title: "Mark a wish a must-have",
        description: "A must-have is paid for before anything else is.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID), "must": flag("A must-have.")}),
        required: &["wish_id", "must"],
        run: |a, on| pass(a, on, "set_wish_must"),
    },
    Tool {
        name: "money_start_wish",
        title: "Start a wish",
        description: "Start paying for a wish; its payments are then matched, by match_category when given.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID), "match_category": {"type": ["string", "null"], "description": "The category its payments come in."}}),
        required: &["wish_id"],
        run: |a, on| pass(a, on, "start_wish"),
    },
    Tool {
        name: "money_mark_wish_bought",
        title: "Mark a wish bought",
        description: "The wish was bought: for how much, when, paid from where, and the bank payment that was it when known.",
        kind: Kind::Write,
        takes: |g| json!({"wish_id": text(WISH_ID), "purchase": schema_of::<gw::WishPurchase>(g, "")}),
        required: &["wish_id", "purchase"],
        run: |a, on| pass(a, on, "mark_wish_bought"),
    },
    Tool {
        name: "money_drop_wish",
        title: "Drop a wish",
        description: "The owner no longer wants it.",
        kind: Kind::Delete,
        takes: |_| json!({"wish_id": text(WISH_ID)}),
        required: &["wish_id"],
        run: |a, on| pass(a, on, "drop_wish"),
    },
    Tool {
        name: "money_move_wish",
        title: "Put a wish under an event",
        description: "Make a wish part of an event, or take it out of one with event_id null.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID), "event_id": {"type": ["string", "null"], "description": "The event's wish_id; null for none."}}),
        required: &["wish_id"],
        run: |a, on| pass(a, on, "move_wish"),
    },
    Tool {
        name: "money_save_wish_settings",
        title: "Save the credit cards wishes may use",
        description: "The credit cards the wishes may lean on, with their limits and what is used. Send the whole list as read (money_wishes).",
        kind: Kind::Write,
        takes: |g| one::<gw::WishSettings>(g, "settings", ""),
        required: &["settings"],
        run: |a, on| pass(a, on, "save_wish_settings"),
    },
    // Money: events.
    Tool {
        name: "money_plan_wish_as_event",
        title: "Turn a wish into an event",
        description: "Make a wish an event on these days.",
        kind: Kind::Write,
        takes: |_| {
            json!({
                "wish_id": text(WISH_ID),
                "starts_on": date_property("First day, YYYY-MM-DD."),
                "ends_on": date_property("Last day, YYYY-MM-DD."),
            })
        },
        required: &["wish_id", "starts_on", "ends_on"],
        run: |a, on| pass(a, on, "plan_wish_as_event"),
    },
    Tool {
        name: "money_event_back_to_wish",
        title: "Turn an event back into a wish",
        description: "An event made from a wish goes back to being a wish.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID)}),
        required: &["wish_id"],
        run: |a, on| pass(a, on, "wish_back_from_event"),
    },
    Tool {
        name: "money_close_event",
        title: "Close or reopen an event",
        description: "A closed event takes no more payments.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID), "close": flag("true closes, false reopens.")}),
        required: &["wish_id", "close"],
        run: |a, on| pass(a, on, "close_event"),
    },
    Tool {
        name: "money_keep_event",
        title: "Keep an event whose calendar entry was deleted",
        description: "Keep it in the app only.",
        kind: Kind::Write,
        takes: |_| json!({"wish_id": text(WISH_ID)}),
        required: &["wish_id"],
        run: |a, on| pass(a, on, "keep_event"),
    },
    Tool {
        name: "money_link_calendar_event",
        title: "Link a calendar entry to an event",
        description: "Say a calendar entry (money_calendar_imports) is the same as an event in the app.",
        kind: Kind::Write,
        takes: |_| json!({"event_id": text("The calendar entry's event_id."), "into_id": text("The app event's wish_id.")}),
        required: &["event_id", "into_id"],
        run: |a, on| pass(a, on, "link_calendar_event"),
    },
    Tool {
        name: "money_set_event_payment",
        title: "Count a payment on an event or not",
        description: "pick counts a payment on the event whatever its date or group, exclude keeps it out though it falls in the dates, clear lets the date decide.",
        kind: Kind::Write,
        takes: |g| {
            json!({
                "wish_id": text(WISH_ID),
                "transaction_id": text("The payment's id."),
                "pick": schema_of::<gw::EventPick>(g, ""),
            })
        },
        required: &["wish_id", "transaction_id", "pick"],
        run: |a, on| pass(a, on, "set_event_transaction"),
    },
    // Move.
    Tool {
        name: "move_save_plan",
        title: "Save Move's plan and settings",
        description: "The goal, sessions and gym days a week, the drinks limit and the rest of Move's settings. Read move_plan first and send it back whole with what changed.",
        kind: Kind::Write,
        takes: |g| one::<mv::Settings>(g, "settings", ""),
        required: &["settings"],
        run: |a, on| pass(a, on, "move_save_settings"),
    },
    Tool {
        name: "move_log_session",
        title: "Log a gym session",
        description: "A whole session: its day, kind, how it went and every exercise with its sets.",
        kind: Kind::Write,
        takes: |g| one::<mv::QuickSession>(g, "session", ""),
        required: &["session"],
        run: |a, on| pass(a, on, "move_save_session"),
    },
    Tool {
        name: "move_add_exercise",
        title: "Add or change an exercise in a session",
        description: "One exercise with its sets, on a day's session (made when the day has none). With the exercise's id set, that exercise is replaced.",
        kind: Kind::Write,
        takes: |g| one::<mv::ExerciseDraft>(g, "draft", ""),
        required: &["draft"],
        run: |a, on| pass(a, on, "move_save_exercise"),
    },
    Tool {
        name: "move_delete_exercise",
        title: "Delete an exercise from a session",
        description: "By its id, from move_workouts.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The exercise's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "move_delete_exercise"),
    },
    Tool {
        name: "move_save_workout",
        title: "Name a session or note on it",
        description: "A day's session's title and note (the session is made when the day has none).",
        kind: Kind::Write,
        takes: |_| json!({"date": date_property("The day, YYYY-MM-DD."), "title": text("Its title."), "note": text("A note; empty for none.")}),
        required: &["date", "title", "note"],
        run: |a, on| pass(a, on, "move_save_workout"),
    },
    Tool {
        name: "move_delete_workout",
        title: "Delete a gym session",
        description: "The whole session with its exercises, by its id from move_workouts.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The session's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "move_delete_workout"),
    },
    Tool {
        name: "move_save_food",
        title: "Log or change a food",
        description: "One food or drink eaten, with its meal and amount; id empty for a new one, else that entry is replaced (read it with move_food_log first). Leave kinds and nutrients out to have them worked out from the name.",
        kind: Kind::Write,
        takes: |g| one::<mv::Food>(g, "food", ""),
        required: &["food"],
        run: |a, on| pass(a, on, "move_save_food"),
    },
    Tool {
        name: "move_delete_food",
        title: "Delete a food entry",
        description: "By its id, from move_food_log.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The entry's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "move_delete_food"),
    },
    Tool {
        name: "move_log_dish",
        title: "Log a known dish again",
        description: "Every food of a dish the owner has logged before, at once, on a day and meal. Answers how many foods were logged.",
        kind: Kind::Write,
        takes: |_| json!({"name": text("The dish's name, as logged before."), "date": date_property("The day, YYYY-MM-DD."), "meal": text("Breakfast, Lunch, Dinner, Snack or the owner's own word.")}),
        required: &["name", "date", "meal"],
        run: |a, on| pass(a, on, "move_log_dish"),
    },
    Tool {
        name: "move_save_measurements",
        title: "Log body measurements",
        description: "Measurements taken on one day: each [kind, unit, value], such as [\"weight\", \"kg\", 81.4] or [\"waist\", \"cm\", 86]. Use the kinds and units move_body shows.",
        kind: Kind::Write,
        takes: |g| one::<mv::MeasurementsDraft>(g, "draft", ""),
        required: &["draft"],
        run: |a, on| pass(a, on, "move_save_measurements"),
    },
    Tool {
        name: "move_delete_measurement",
        title: "Delete a body measurement",
        description: "By its id, from move_body.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The measurement's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "move_delete_measurement"),
    },
    Tool {
        name: "move_save_scan",
        title: "Save a body scan",
        description: "A body composition scan's figures, typed in (no picture). With its id set, that scan is replaced.",
        kind: Kind::Write,
        takes: |g| one::<mv::Scan>(g, "scan", ""),
        required: &["scan"],
        run: |a, on| {
            let mut args = a.passed();
            args["sheet"] = Value::Null;
            on.write("move_save_scan", args)
        },
    },
    Tool {
        name: "move_delete_scan",
        title: "Delete a body scan",
        description: "By its id, from move_body.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The scan's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "move_delete_scan"),
    },
    // Learn.
    Tool {
        name: "learn_reach",
        title: "Learn: mark how far a lesson is read",
        description: "The steps of a lesson the owner has got through.",
        kind: Kind::Write,
        takes: |_| json!({"lesson": text("The lesson's id."), "steps": whole("Steps reached."), "today": today()}),
        required: &["lesson", "steps"],
        run: |a, on| pass_today(a, on, "learn_reach"),
    },
    Tool {
        name: "learn_answer",
        title: "Learn: record an answer",
        description: "Whether the owner answered a lesson's or review's question right; it sets when the question comes back.",
        kind: Kind::Write,
        takes: |_| json!({"question": text("The question's id, from learn_lesson or learn_due."), "correct": flag("Answered right."), "today": today()}),
        required: &["question", "correct"],
        run: |a, on| pass_today(a, on, "learn_answer"),
    },
    Tool {
        name: "learn_practice_answer",
        title: "Learn: record a practice answer",
        description: "Whether a practice question (learn_practice) was answered right, by its place in the list.",
        kind: Kind::Write,
        takes: |_| json!({"lesson": text("The lesson's id."), "index": whole("The question's place, from 0."), "correct": flag("Answered right."), "today": today()}),
        required: &["lesson", "index", "correct"],
        run: |a, on| pass_today(a, on, "learn_practice_answer"),
    },
    Tool {
        name: "learn_decide_gap",
        title: "Learn: decide on a gap",
        description: "What to do about a gap learn_progress shows: accepted (the owner will read up, or wants that lesson written), dismissed, or open again.",
        kind: Kind::Write,
        takes: |g| json!({"lesson": text("The gap's lesson id."), "decision": schema_of::<learn_types::tutor::Decision>(g, ""), "today": today()}),
        required: &["lesson", "decision"],
        run: |a, on| pass_today(a, on, "learn_decide_gap"),
    },
    Tool {
        name: "learn_set_milestone",
        title: "Learn: tick a build's milestone",
        description: "Mark a build's milestone reached or not.",
        kind: Kind::Write,
        takes: |_| json!({"build": text("The build's id."), "milestone": text("The milestone's id, from learn_build."), "done": flag("Reached."), "today": today()}),
        required: &["build", "milestone", "done"],
        run: |a, on| pass_today(a, on, "learn_set_milestone"),
    },
    Tool {
        name: "learn_add_measurement",
        title: "Learn: record a build's measurement",
        description: "One figure measured on a build, against one of its measures (learn_build).",
        kind: Kind::Write,
        takes: |_| {
            json!({
                "build": text("The build's id."),
                "measure": text("The measure's id."),
                "value": {"type": "number"},
                "note": text("A note; empty for none."),
                "today": today(),
            })
        },
        required: &["build", "measure", "value", "note"],
        run: |a, on| pass_today(a, on, "learn_add_measurement"),
    },
    Tool {
        name: "learn_delete_measurement",
        title: "Learn: delete a build's measurement",
        description: "By its id, from learn_build.",
        kind: Kind::Delete,
        takes: |_| json!({"id": text("The measurement's id.")}),
        required: &["id"],
        run: |a, on| pass(a, on, "learn_delete_measurement"),
    },
];
