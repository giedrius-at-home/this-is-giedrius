//! Records the old Python service stored as JSON payloads in the gateway
//! tables. Field names match the stored JSON exactly, so rows written by
//! either implementation stay readable by the other.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::report::{Currency, UnitMoney};

fn default_true() -> bool {
    true
}

/// `owner_settings.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OwnerSettings {
    #[serde(default = "OwnerSettings::policy")]
    pub policy_version: String,
    #[serde(default = "OwnerSettings::zone")]
    pub timezone: String,
    #[serde(default = "OwnerSettings::hour")]
    pub evaluation_hour: u8,
    #[serde(default)]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub savings_goal_contributions_enabled: bool,
    #[serde(default)]
    pub payday_day: Option<u8>,
    #[serde(default)]
    pub monthly_salary_eur: Option<Decimal>,
    #[serde(default)]
    pub salary_account_id: Option<String>,
    /// Gross pay for one hour, as the payslip states it; overtime is paid
    /// at this rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hourly_rate_eur: Option<Decimal>,
    /// The contract's hours a week.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_hours_week: Option<Decimal>,
    /// Wage tax withheld from pay on top of the salary, in percent: the
    /// payslip's special rate ("Variant BT"), its parts added up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overtime_tax_percent: Option<Decimal>,
    #[serde(default = "OwnerSettings::buffer")]
    pub safety_buffer_eur: Decimal,
    #[serde(default = "OwnerSettings::spent_ratio")]
    pub heads_up_spent_ratio: Decimal,
    #[serde(default = "OwnerSettings::pace_ratio")]
    pub heads_up_pace_ratio: Decimal,
    #[serde(default = "OwnerSettings::heads_up_hours")]
    pub heads_up_cooldown_hours: u16,
    #[serde(default = "OwnerSettings::warning_hours")]
    pub warning_cooldown_hours: u16,
    #[serde(default = "OwnerSettings::critical_hours")]
    pub critical_cooldown_hours: u16,
    #[serde(default)]
    pub forecast_excluded_categories: Vec<String>,
    /// Categories paid like a bill whose amount varies (an NS invoice): the
    /// next payment is predicted from the past months and set aside.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub predicted_bill_categories: Vec<String>,
}

impl OwnerSettings {
    fn policy() -> String {
        "2026-09-v1".into()
    }
    fn zone() -> String {
        "Europe/Amsterdam".into()
    }
    fn hour() -> u8 {
        18
    }
    fn buffer() -> Decimal {
        Decimal::from(300)
    }
    fn spent_ratio() -> Decimal {
        Decimal::new(65, 2)
    }
    fn pace_ratio() -> Decimal {
        Decimal::new(125, 2)
    }
    fn heads_up_hours() -> u16 {
        168
    }
    fn warning_hours() -> u16 {
        72
    }
    fn critical_hours() -> u16 {
        24
    }
}

impl Default for OwnerSettings {
    fn default() -> Self {
        serde_json::from_str("{}").expect("defaults are valid")
    }
}

/// One group in a month's budget plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BudgetGroup {
    pub id: String,
    pub name: String,
    pub amount: Decimal,
    #[serde(default)]
    pub source_groups: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub transaction_ids: Vec<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    /// How much the group matters (for ranking cuts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<u8>,
    /// The least the group may be cut to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<Decimal>,
}

/// `monthly_budget_plans.payload_json`; `month` is the first day (`YYYY-MM-01`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BudgetPlan {
    pub month: String,
    pub currency: Currency,
    #[serde(default)]
    pub revision: u32,
    #[serde(default)]
    pub groups: Vec<BudgetGroup>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Outflow,
    Inflow,
}

/// `planned_payments.payload_json`: a one-off payment the owner expects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PlannedPayment {
    pub plan_id: String,
    pub name: String,
    pub match_category: String,
    #[serde(default)]
    pub direction: Direction,
    pub amount: UnitMoney,
    pub due_on: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reimbursement_for: Option<String>,
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub match_description: Option<String>,
    /// The payment the owner tied to this plan by hand: it paid the plan,
    /// whatever its category, amount or date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_by: Option<String>,
}

/// `spending_group_history`: the reviewed group of one category.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GroupMapping {
    pub category: String,
    pub group: Option<String>,
    pub revision: u32,
}

/// `spending_group_limits.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SpendingLimit {
    pub group: String,
    pub amount: UnitMoney,
    #[serde(default)]
    pub revision: u32,
    pub updated_at: String,
}

/// `subscription_category_rules.payload_json`: categories that count as a bill's payment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubscriptionCategoryRule {
    pub bill_id: String,
    #[serde(default)]
    pub categories: Vec<String>,
    pub revision: u32,
    pub updated_at: String,
}

/// How often a bill (recurring plan) repeats, with Firefly III's names.
pub const BILL_FREQUENCIES: [&str; 5] = ["weekly", "monthly", "quarterly", "half-year", "yearly"];

/// A new recurring plan (Python `/subscriptions/create`): the bill plus the
/// one category whose payments mark it paid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BillCreateRequest {
    pub name: String,
    pub match_category: String,
    pub amount_min: Decimal,
    pub amount_max: Decimal,
    pub currency_code: String,
    /// First pay date, `YYYY-MM-DD`.
    pub date: String,
    /// One of [`BILL_FREQUENCIES`].
    pub repeat_freq: String,
    /// Periods skipped between payments: 1 with `weekly` is every two weeks.
    #[serde(default)]
    pub skip: u32,
    /// Last pay date, `YYYY-MM-DD`; none repeats for ever.
    #[serde(default)]
    pub end_date: Option<String>,
}

/// New settings for a bill (Python `/subscriptions/edit`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BillEditRequest {
    pub bill_id: String,
    pub name: String,
    pub amount_min: Decimal,
    pub amount_max: Decimal,
    pub repeat_freq: String,
    /// A new schedule start; `None` keeps the current schedule.
    #[serde(default)]
    pub date: Option<String>,
}

/// One bill (Python `/subscriptions/archive`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BillRef {
    pub bill_id: String,
}

/// The categories whose payments count as a bill's (Python
/// `/subscriptions/categories`); `expected_revision` is the rule's revision
/// the owner edited (0 when the bill had none).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubscriptionCategoriesRequest {
    pub bill_id: String,
    pub categories: Vec<String>,
    pub expected_revision: u32,
}

/// A suggested bill payment the owner confirms or declines (Python
/// `/subscriptions/link` and `/subscriptions/decline`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BillMatchRequest {
    pub bill_id: String,
    /// The ledger transaction id, as in `BillLinkCandidate::transaction_id`.
    pub transaction_id: String,
}

/// The id of a bill just created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BillSaved {
    pub bill_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OwnerTag {
    pub label: String,
    #[serde(default)]
    pub parent: String,
}

/// `transaction_details.payload_json`: the owner's notes on one transaction.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OwnerDetails {
    #[serde(default)]
    pub tags: Vec<OwnerTag>,
    #[serde(default)]
    pub merchant_name: String,
    #[serde(default)]
    pub merchant_location: String,
    #[serde(default)]
    pub payment_method: String,
    #[serde(default)]
    pub from_country: String,
    #[serde(default)]
    pub to_country: String,
    #[serde(default)]
    pub notes: String,
    /// "", "component" or "settlement".
    #[serde(default)]
    pub bulk_payment_role: String,
    #[serde(default)]
    pub bulk_payment_name: String,
    /// "", "return", "payment" or "ignore".
    #[serde(default)]
    pub personal_expense_role: String,
    #[serde(default)]
    pub personal_expense_category: String,
    /// The ledger id of the purchase a "return" pays back (a Tikkie for one
    /// dinner): the money back then counts where that purchase counts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub personal_expense_link: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SavedDetails {
    #[serde(default)]
    pub revision: u32,
    #[serde(default)]
    pub values: OwnerDetails,
}

/// `daily_review_policy.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DailyReviewPolicy {
    pub activated_at: String,
    pub timezone: String,
    pub auto_threshold: Decimal,
    pub missed_after_days: u32,
}

/// `daily_review_entries.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DailyReviewEntry {
    pub transaction_id: String,
    pub batch_date: String,
    pub first_seen: String,
    pub due_at: String,
    #[serde(default)]
    pub resolved_at: Option<String>,
    /// "manual", "automatic" or "source".
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub missed_at: Option<String>,
    #[serde(default)]
    pub auto_error: Option<String>,
    #[serde(default)]
    pub auto_proposal_id: Option<String>,
    #[serde(default)]
    pub auto_category: Option<String>,
    #[serde(default)]
    pub audited_at: Option<String>,
}

/// `account_roles.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccountRole {
    pub account_id: String,
    /// "spending", "savings" or "ignored".
    pub role: String,
    #[serde(default)]
    pub goal_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_account_id: Option<String>,
    pub confirmed_at: String,
}

/// `pots.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PotRecord {
    pub pot_id: String,
    pub name: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
    pub created_at: String,
}

/// `pot_entries.payload_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PotEntryRecord {
    pub entry_id: String,
    pub pot_id: String,
    pub month: String,
    pub amount: Decimal,
    pub currency: Currency,
    #[serde(default)]
    pub line_id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    pub created_at: String,
}

/// `canonical_goals.payload_json` (a former Firefly piggy bank).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SavingsGoalRecord {
    pub goal: SavingsGoal,
    pub priority: u32,
    pub protected_amount: UnitMoney,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SavingsGoal {
    pub goal_id: String,
    pub name: String,
    pub target: UnitMoney,
    pub current: UnitMoney,
    pub started_on: String,
    pub target_date: String,
}

/// A new one-off planned payment or expected income, as the site's
/// `/api/finance/plans` "create" payload carried it (Python
/// `/planned-payments/create`). `amount` stays text so its format can be
/// checked exactly; empty optional strings count as absent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PlannedPaymentRequest {
    pub name: String,
    pub match_category: String,
    #[serde(default)]
    pub direction: Direction,
    /// A positive decimal like `12.50`.
    pub amount: String,
    /// ISO currency code (`EUR`).
    pub currency: String,
    /// `YYYY-MM-DD`.
    pub due_on: String,
    pub account_id: String,
    /// The purchase (`firefly:<id>`) this income reimburses.
    #[serde(default)]
    pub reimbursement_for: Option<String>,
    /// Text the matching bank description must contain.
    #[serde(default)]
    pub match_description: Option<String>,
}

/// Where a wish is paid from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WishSource {
    Card,
    Account { account_id: String },
}

/// Where a wish stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WishStatus {
    #[default]
    Planned,
    Bought,
    Dropped,
    /// A recurring wish or bill change that has begun.
    Started,
}

/// How often a recurring wish or bill repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
}

/// What a wish is: a one-off purchase, a repeating cost, or a change to a bill.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WishKind {
    #[default]
    OneOff,
    /// Costs `amount` on every occurrence from `due_on`, through `ends_on`.
    Recurring {
        every: Repeat,
        #[serde(default)]
        ends_on: Option<String>,
    },
    /// Moves an existing bill to `amount` from `due_on`, through `ends_on`.
    BillChange {
        bill_id: String,
        #[serde(default)]
        ends_on: Option<String>,
    },
}

/// What a wish actually cost, once bought.
/// What makes a wish an event: the days it runs and the payments the
/// owner put in or took out by hand. All day-to-day spending inside the
/// dates belongs to the event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EventDetails {
    /// `YYYY-MM-DD`.
    pub starts_on: String,
    /// `YYYY-MM-DD`, the last day.
    pub ends_on: String,
    /// Transactions picked in by hand, whatever their date or group.
    #[serde(default)]
    pub transaction_ids: Vec<String>,
    /// Transactions inside the dates that are not part of the event.
    #[serde(default)]
    pub excluded_ids: Vec<String>,
    /// The amount is for the days alone, on top of the event's parts;
    /// otherwise it is the whole event and the parts come out of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_top: bool,
    /// `YYYY-MM-DD`: the last day the event owns, when the owner closed it
    /// by hand. Nothing dated after it follows the event; it reads as past.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_on: Option<String>,
    /// What it was about, in the owner's words ("my mom visited, I paid
    /// for nearly everything"); empty when the name says enough.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The calendar entry it was made from or written to; `None` for an
    /// event never on a calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
    /// How it stands with its calendar entry.
    #[serde(default, skip_serializing_if = "EventLink::is_app")]
    pub link: EventLink,
    /// Made from the calendar with no amount yet. Not the same as €0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unpriced: bool,
    /// Owns no days by its dates, only what is picked in: a timed or
    /// repeating entry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picked_only: bool,
    /// Linked to its calendar entry by the owner ("same event"): it keeps
    /// the owner's name while its days follow the calendar. Set by the
    /// server only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_name: bool,
    /// The owner is away from home on its days: the usual days at home say
    /// nothing about them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    /// There is no gym on its days, so the gym plan rests.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_gym: bool,
}

/// How an event stands with the calendar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventLink {
    /// Made in the app.
    #[default]
    App,
    /// Made from a Google entry; its name and dates follow Google.
    Google,
    /// Its Google entry was deleted while it held the owner's things: the
    /// owner keeps or drops it.
    Removed,
    /// Kept after `Removed`: in the app only, never written to Google.
    Kept,
}

impl EventLink {
    pub fn is_app(&self) -> bool {
        *self == Self::App
    }
}

/// The longest note on an event, in characters.
pub const MAX_EVENT_NOTE: usize = 300;

/// What to do with a payment on an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventPick {
    /// Count it, whatever its date or group.
    Pick,
    /// Not part of the event, though it falls inside the dates.
    Exclude,
    /// Neither: its date decides.
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WishPurchase {
    pub amount: Decimal,
    /// `YYYY-MM-DD`.
    pub on: String,
    pub source: WishSource,
    /// What went on each credit card.
    #[serde(default)]
    pub cards: Vec<CardCharge>,
    /// The ledger transaction that is this purchase, when the owner named
    /// one: an event then counts the money here and not a second time.
    #[serde(default)]
    pub transaction_id: Option<String>,
    /// Bought during the wish's cooling-off hold, on purpose. Not stored.
    #[serde(default, skip_serializing)]
    pub skip_hold: bool,
}

/// An amount charged to one credit card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CardCharge {
    pub card_id: String,
    pub amount: Decimal,
}

/// `wishes.payload_json`: a planned purchase. A parent wish is a cap over
/// its sub-wishes (`parent_id`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Wish {
    pub wish_id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub name: String,
    /// A parent's cap.
    pub amount: Decimal,
    pub currency: Currency,
    /// `YYYY-MM-DD`.
    pub due_on: String,
    pub source: WishSource,
    #[serde(default)]
    pub saved: Decimal,
    /// The budget month (`YYYY-MM-01`) `saved` was last recorded in.
    #[serde(default)]
    pub saved_month: Option<String>,
    #[serde(default)]
    pub status: WishStatus,
    #[serde(default)]
    pub bought: Option<WishPurchase>,
    #[serde(default)]
    pub kind: WishKind,
    /// A must-have: it is paid for before anything else is.
    #[serde(default)]
    pub must: bool,
    /// Set on an event: it shows on Events, not on Wishes.
    #[serde(default)]
    pub event: Option<EventDetails>,
    pub created_at: String,
}

impl Wish {
    /// An event with amount 0 that is not unpriced: it owns no spending.
    pub fn is_plain_event(&self) -> bool {
        self.amount.is_zero() && self.event.as_ref().is_some_and(|e| !e.unpriced)
    }
}

/// What the owner submits to create or edit a wish (`wish_id` set: edit).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WishDraft {
    #[serde(default)]
    pub wish_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub name: String,
    pub amount: Decimal,
    pub currency: Currency,
    /// `YYYY-MM-DD`.
    pub due_on: String,
    pub source: WishSource,
    #[serde(default)]
    pub kind: WishKind,
    #[serde(default)]
    pub must: bool,
    /// The event's dates; the id lists are kept as stored.
    #[serde(default)]
    pub event: Option<EventDetails>,
    /// The owner typed 0 on purpose: an event with no budget yet becomes a
    /// €0 event.
    #[serde(default)]
    pub zero_typed: bool,
}

/// One credit card the wishes may lean on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CardSettings {
    pub card_id: String,
    pub name: String,
    pub limit: Decimal,
    /// Used so far on the statement `used_month` names.
    pub used: Decimal,
    /// `YYYY-MM-01` of the statement the usage was entered for: the one
    /// ending on the 25th of that month (it starts on the 26th of the month
    /// before). Stale once that 25th has passed.
    pub used_month: String,
    pub bill_id: Option<String>,
}

impl CardSettings {
    fn default_card() -> Self {
        Self {
            card_id: "card-1".into(),
            name: "Credit card".into(),
            limit: Decimal::from(2500),
            used: Decimal::ZERO,
            used_month: String::new(),
            bill_id: None,
        }
    }
}

/// `wish_settings.payload_json`: the credit cards the wishes may lean on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(from = "WishSettingsJson")]
pub struct WishSettings {
    pub cards: Vec<CardSettings>,
    /// The emergency fund: this many months of bare living costs; 0 is off.
    pub emergency_months: u32,
    /// The spending groups that are bare living costs (never advised to cut).
    pub essential_groups: Vec<String>,
}

impl WishSettings {
    pub const EMERGENCY_MONTHS: u32 = 6;
    pub const MAX_EMERGENCY_MONTHS: u32 = 36;

    pub fn default_essentials() -> Vec<String> {
        [
            "Groceries",
            "Transport",
            "Health & personal care",
            "Housing & utilities",
        ]
        .map(str::to_owned)
        .to_vec()
    }
}

/// The stored shape: `cards`, or the single-card fields older rows have.
#[derive(Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
struct WishSettingsJson {
    cards: Vec<CardSettings>,
    card_limit: Option<Decimal>,
    card_used: Option<Decimal>,
    card_used_month: Option<String>,
    card_bill_id: Option<String>,
    emergency_months: Option<u32>,
    essential_groups: Option<Vec<String>>,
}

impl From<WishSettingsJson> for WishSettings {
    fn from(json: WishSettingsJson) -> Self {
        let cards = if !json.cards.is_empty() {
            json.cards
        } else if let Some(limit) = json.card_limit {
            vec![CardSettings {
                limit,
                used: json.card_used.unwrap_or_default(),
                used_month: json.card_used_month.unwrap_or_default(),
                bill_id: json.card_bill_id,
                ..CardSettings::default_card()
            }]
        } else {
            vec![CardSettings::default_card()]
        };
        Self {
            cards,
            emergency_months: json.emergency_months.unwrap_or(Self::EMERGENCY_MONTHS),
            essential_groups: json
                .essential_groups
                .unwrap_or_else(Self::default_essentials),
        }
    }
}

impl Default for WishSettings {
    fn default() -> Self {
        Self {
            cards: vec![CardSettings::default_card()],
            emergency_months: Self::EMERGENCY_MONTHS,
            essential_groups: Self::default_essentials(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_group_without_importance_parses() {
        let json = r#"{"id":"g","name":"Going out","amount":"100"}"#;
        let group: BudgetGroup = serde_json::from_str(json).unwrap();
        assert_eq!(group.importance, None);
        assert_eq!(group.floor, None);
        let back = serde_json::to_string(&group).unwrap();
        assert!(!back.contains("importance") && !back.contains("floor"));
    }

    #[test]
    fn old_wish_json_without_kind_is_one_off() {
        let json = r#"{"wish_id":"w","name":"Bike","amount":"900","currency":{"code":"EUR","minor_unit":2},"due_on":"2026-12-01","source":{"kind":"card"},"created_at":"x"}"#;
        let wish: Wish = serde_json::from_str(json).unwrap();
        assert_eq!(wish.kind, WishKind::OneOff);
        assert_eq!(wish.event, None);
        let json = json.replace(
            r#""created_at""#,
            r#""event":{"starts_on":"2026-11-30","ends_on":"2026-12-05"},"created_at""#,
        );
        let wish: Wish = serde_json::from_str(&json).unwrap();
        assert_eq!(
            wish.event,
            Some(EventDetails {
                starts_on: "2026-11-30".into(),
                ends_on: "2026-12-05".into(),
                transaction_ids: Vec::new(),
                excluded_ids: Vec::new(),
                on_top: false,
                closed_on: None,
                note: String::new(),
                entry_id: None,
                link: EventLink::App,
                unpriced: false,
                picked_only: false,
                own_name: false,
                away: false,
                no_gym: false,
            })
        );
        let kind: WishKind =
            serde_json::from_str(r#"{"type":"recurring","every":"biweekly"}"#).unwrap();
        assert_eq!(
            kind,
            WishKind::Recurring {
                every: Repeat::Biweekly,
                ends_on: None
            }
        );
    }

    #[test]
    fn a_stored_event_reads_without_the_new_fields() {
        let json = r#"{"starts_on":"2026-11-30","ends_on":"2026-12-05"}"#;
        let event: EventDetails = serde_json::from_str(json).unwrap();
        assert_eq!(event.entry_id, None);
        assert_eq!(event.link, EventLink::App);
        assert!(!event.unpriced && !event.picked_only && !event.own_name);
        let back = serde_json::to_string(&EventDetails::default()).unwrap();
        for field in [
            "entry_id",
            "link",
            "unpriced",
            "picked_only",
            "own_name",
            "away",
            "no_gym",
        ] {
            assert!(!back.contains(field), "{field} in {back}");
        }
        // A whole stored event wish, as finance.sqlite3 holds it today.
        let stored = r#"{"wish_id":"e","name":"Parents in NL","amount":"400","currency":{"code":"EUR","minor_unit":2},"due_on":"2026-11-30","source":{"kind":"card"},"event":{"starts_on":"2026-11-30","ends_on":"2026-12-05","transaction_ids":["t1"],"excluded_ids":["t2"],"on_top":true,"closed_on":"2026-12-04","note":"My mom visited"},"created_at":"x"}"#;
        let wish: Wish = serde_json::from_str(stored).unwrap();
        let event = wish.event.as_ref().unwrap();
        assert_eq!(
            (event.entry_id.as_deref(), event.link),
            (None, EventLink::App)
        );
        assert!(!event.unpriced && !event.picked_only);
        assert!(!wish.is_plain_event());
        let again: Wish = serde_json::from_str(&serde_json::to_string(&wish).unwrap()).unwrap();
        assert_eq!(again, wish);
        // The new fields go out only when set, and come back.
        let linked = EventDetails {
            entry_id: Some("g1".into()),
            link: EventLink::Google,
            unpriced: true,
            picked_only: true,
            own_name: true,
            away: true,
            no_gym: true,
            ..EventDetails::default()
        };
        let text = serde_json::to_string(&linked).unwrap();
        assert!(text.contains(r#""link":"google""#), "{text}");
        assert!(text.contains(r#""own_name":true"#), "{text}");
        assert_eq!(serde_json::from_str::<EventDetails>(&text).unwrap(), linked);
    }

    #[test]
    fn a_plain_event_is_zero_and_priced() {
        let json = r#"{"wish_id":"w","name":"Birthday","amount":"0","currency":{"code":"EUR","minor_unit":2},"due_on":"2026-12-01","source":{"kind":"card"},"created_at":"x"}"#;
        let plain: Wish = serde_json::from_str(json).unwrap();
        assert!(!plain.is_plain_event(), "a wish without an event");
        let with = |amount: i64, unpriced: bool| Wish {
            amount: Decimal::from(amount),
            event: Some(EventDetails {
                starts_on: "2026-12-01".into(),
                ends_on: "2026-12-01".into(),
                unpriced,
                ..EventDetails::default()
            }),
            ..plain.clone()
        };
        assert!(with(0, false).is_plain_event());
        assert!(!with(0, true).is_plain_event());
        assert!(!with(5, false).is_plain_event());
        assert!(!with(5, true).is_plain_event());
    }

    #[test]
    fn old_settings_json_becomes_one_card() {
        let json = r#"{"card_limit":"3000","card_used":"120","card_used_month":"2026-10-01","card_bill_id":"b1"}"#;
        let s: WishSettings = serde_json::from_str(json).unwrap();
        assert_eq!(s.cards.len(), 1);
        assert_eq!(s.cards[0].name, "Credit card");
        assert_eq!(s.cards[0].limit, Decimal::from(3000));
        assert_eq!(s.cards[0].used, Decimal::from(120));
        assert_eq!(s.cards[0].bill_id.as_deref(), Some("b1"));
        let back = serde_json::to_string(&s).unwrap();
        assert!(back.contains("\"cards\"") && !back.contains("card_limit"));
    }

    #[test]
    fn old_wish_json_is_not_must_and_purchase_has_no_cards() {
        let json = r#"{"wish_id":"w","name":"Bike","amount":"900","currency":{"code":"EUR","minor_unit":2},"due_on":"2026-12-01","source":{"kind":"card"},"created_at":"x"}"#;
        let wish: Wish = serde_json::from_str(json).unwrap();
        assert!(!wish.must);
        let p: WishPurchase =
            serde_json::from_str(r#"{"amount":"10","on":"2026-10-01","source":{"kind":"card"}}"#)
                .unwrap();
        assert!(p.cards.is_empty());
        assert_eq!(WishSettings::default().cards[0].limit, Decimal::from(2500));
    }

    #[test]
    fn wish_settings_without_a_fund_get_the_defaults() {
        for json in [
            r#"{"cards":[{"card_id":"c","name":"Card","limit":"2500","used":"0","used_month":"2026-11-01","bill_id":null}]}"#,
            r#"{"card_limit":"3000","card_used":"120","card_used_month":"2026-10-01","card_bill_id":"b1"}"#,
            "{}",
        ] {
            let settings: WishSettings = serde_json::from_str(json).unwrap();
            assert_eq!(settings.emergency_months, 6);
            assert_eq!(
                settings.essential_groups,
                [
                    "Groceries",
                    "Transport",
                    "Health & personal care",
                    "Housing & utilities"
                ]
            );
        }
    }

    #[test]
    fn wish_settings_keep_a_stored_fund() {
        let json = r#"{"cards":[],"emergency_months":3,"essential_groups":["Groceries"]}"#;
        let settings: WishSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.emergency_months, 3);
        assert_eq!(settings.essential_groups, ["Groceries"]);
        let back: WishSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(back, settings);
        // Switched off stays off.
        let off: WishSettings = serde_json::from_str(r#"{"emergency_months":0}"#).unwrap();
        assert_eq!(off.emergency_months, 0);
    }
}
