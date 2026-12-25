//! The state: Money as it stands when a model is asked for feedback, in
//! plain lines under topics, so it judges from the whole picture and not a
//! few figures. Totals by group, category, week or month, plans and
//! forecasts only: a transaction, a shop's payment or an account never
//! goes in. Move writes its own (`move_core::state`).

use jiff::civil::Date;
use rust_decimal::Decimal;
use this_is_giedrius_types::gateway::{Wish, WishKind, WishStatus};
use this_is_giedrius_types::notify::StateTopic;
use this_is_giedrius_types::report::events::{EventPhase, Pace};
use this_is_giedrius_types::report::{Currency, Dashboard};

use crate::brief::{say_money, speakable};
use crate::load::Snapshot;

/// Categories named under a group, at most.
const CATEGORIES: usize = 4;
/// Wishes named, at most: the soonest.
const WISHES: usize = 10;

fn month_name(day: &str) -> String {
    day.parse::<Date>()
        .map_or_else(|_| day.to_owned(), |d| d.strftime("%B").to_string())
}

fn day_name(day: &str) -> String {
    day.parse::<Date>()
        .map_or_else(|_| day.to_owned(), |d| d.strftime("%-d %B").to_string())
}

/// ", usually €40" when there is a usual.
fn usually(usual: Option<Decimal>, currency: &Currency) -> String {
    usual.map_or_else(String::new, |u| {
        format!(", {} in a usual month", say_money(u, currency))
    })
}

/// Money's state from the day's `report`, the goals in `snap` and the
/// `wishes`. While the owner is `away` the forecasts are left out: they are
/// made of days at home.
pub fn money(report: &Dashboard, snap: &Snapshot, wishes: &[Wish], away: bool) -> Vec<StateTopic> {
    let mut out: Vec<StateTopic> = Vec::new();
    let mut topic = |name: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push(StateTopic {
                topic: name.to_owned(),
                lines,
            });
        }
    };
    topic("Overall", overall(report));
    topic("This month", this_month(report));
    topic("Spending groups this month", groups(report, away));
    topic("Plans missed month after month", overruns(report));
    topic("Months before", months(report));
    topic("How often, this week", visits(report));
    topic("Coming up", coming(report, away));
    topic("Savings", savings(report, away));
    topic("Goals", goals(report, snap));
    topic("Events", events(report));
    topic("Wishes", wish_lines(wishes));
    out
}

fn overall(report: &Dashboard) -> Vec<String> {
    let mut lines = Vec::new();
    if let (Some(total), Some(c)) = (
        report.net_worth.total,
        report.net_worth.total_currency.as_ref(),
    ) {
        lines.push(format!("Net worth {}.", say_money(total, c)));
    }
    for row in report.monthly_allocation.iter().flat_map(|a| &a.currencies) {
        let m = |v| say_money(v, &row.currency);
        lines.push(format!(
            "Savings set aside {}; free after this month's plans {}.",
            m(row.savings_balance),
            m(row.current_wiggle_room)
        ));
        if row.next_shortfall > Decimal::ZERO {
            lines.push(format!("Next month is {} short.", m(row.next_shortfall)));
        }
        if row.salary_at_risk > Decimal::ZERO {
            lines.push(format!(
                "{} of next month's salary is at risk.",
                m(row.salary_at_risk)
            ));
        }
    }
    if let Some(days) = report.cash_overview.days_until_payday {
        lines.push(format!("{days} days until payday."));
    }
    lines
}

fn this_month(report: &Dashboard) -> Vec<String> {
    let mut lines = Vec::new();
    for c in &report.monthly_spending.currencies {
        let m = |v| say_money(v, &c.currency);
        let before = c.previous_spending.map_or_else(String::new, |p| {
            format!(
                "; {} by the same day last month, against {} now",
                m(p),
                m(c.comparison_spending)
            )
        });
        lines.push(format!(
            "Spent in all, bills and events included: {}{before}.",
            m(c.spending)
        ));
    }
    for t in &report.time_trends.currencies {
        if t.income > Decimal::ZERO {
            lines.push(format!("Came in: {}.", say_money(t.income, &t.currency)));
        }
    }
    let month = report
        .monthly_allocation
        .iter()
        .flat_map(|a| &a.currencies)
        .map(|c| c.current_month.get(..7).unwrap_or_default().to_owned())
        .next();
    for b in report.monthly_budgets.iter().filter(|b| {
        month
            .as_deref()
            .is_some_and(|m| b.plan.month.starts_with(m))
    }) {
        let m = |v| say_money(v, &b.plan.currency);
        lines.push(format!("Budget: {} of {} spent.", m(b.spent), m(b.planned)));
        for (what, row) in [
            ("Fixed costs", &b.fixed),
            ("Unplanned", &b.unplanned),
            ("One-offs", &b.extras),
        ] {
            if row.spent > Decimal::ZERO || row.planned > Decimal::ZERO {
                lines.push(format!(
                    "{what}: {} spent, {} planned.",
                    m(row.spent),
                    m(row.planned)
                ));
            }
        }
    }
    for w in &report.weekly.currencies {
        let m = |v| say_money(v, &w.currency);
        lines.push(format!(
            "This week: {} out, {} in.",
            m(w.spending),
            m(w.income)
        ));
    }
    lines
}

/// Each group's month: spent with its largest categories, the limit, where
/// it ends, and its usual month.
fn groups(report: &Dashboard, away: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for c in &report.monthly_spending.currencies {
        let m = |v| say_money(v, &c.currency);
        for g in &c.groups {
            let Some(name) = g.group.as_deref() else {
                if g.spending > Decimal::ZERO {
                    lines.push(format!("Not sorted into a group: {}.", m(g.spending)));
                }
                continue;
            };
            let mut categories: Vec<_> = g
                .stores
                .iter()
                .filter(|s| s.spending > Decimal::ZERO)
                .filter_map(|s| Some((s.category.as_deref()?, s.spending)))
                .collect();
            categories.sort_by_key(|(_, spent)| std::cmp::Reverse(*spent));
            let top: Vec<String> = categories
                .iter()
                .take(CATEGORIES)
                .map(|(name, spent)| format!("{} {}", speakable(name), m(*spent)))
                .collect();
            let mut line = format!("{}: {}", speakable(name), m(g.spending));
            if !top.is_empty() {
                line.push_str(&format!(" ({})", top.join(", ")));
            }
            if let Some(l) = report
                .monthly_allocation
                .iter()
                .flat_map(|a| &a.currencies)
                .filter(|row| row.currency == c.currency)
                .flat_map(|row| &row.groups)
                .find(|l| l.group == name)
            {
                line.push_str(&format!(
                    "; {} of its {} limit used",
                    m(l.spent),
                    m(l.limit)
                ));
            }
            if let Some(f) = report
                .spending_forecasts
                .iter()
                .find(|f| !away && f.group == name && f.currency == c.currency)
            {
                line.push_str(&format!("; {} expected by month end", m(f.expected)));
            }
            let usual = report
                .time_trends
                .currencies
                .iter()
                .filter(|t| t.currency == c.currency)
                .flat_map(|t| &t.groups)
                .find(|t| t.group.as_deref() == Some(name))
                .and_then(|t| t.historical_median);
            line.push_str(&usually(usual, &c.currency));
            lines.push(line + ".");
        }
    }
    lines
}

fn overruns(report: &Dashboard) -> Vec<String> {
    report
        .monthly_budgets
        .iter()
        .flat_map(|b| b.overruns.iter().map(move |o| (o, &b.plan.currency)))
        .map(|(o, c)| {
            format!(
                "{}: over its plan {} months in a row, {} on average against {} planned.",
                speakable(&o.name),
                o.months_over,
                say_money(o.average, c),
                say_money(o.planned, c)
            )
        })
        .collect()
}

fn months(report: &Dashboard) -> Vec<String> {
    report
        .time_trends
        .currencies
        .iter()
        .filter_map(|t| {
            let before: Vec<String> = t
                .months
                .iter()
                .filter(|m| !m.partial_month)
                .filter_map(|m| {
                    Some(format!(
                        "{} {}",
                        month_name(&m.start),
                        say_money(m.spending?, &t.currency)
                    ))
                })
                .collect();
            (!before.is_empty()).then(|| format!("Spent in all: {}.", before.join(", ")))
        })
        .collect()
}

fn visits(report: &Dashboard) -> Vec<String> {
    report
        .adjustments
        .iter()
        .flat_map(|a| &a.rows)
        .filter(|r| r.habit.visits_this_week > 0 || r.habit.typical_week_visits > Decimal::ZERO)
        .map(|r| {
            format!(
                "{}: {} payments this week, {} in a usual week.",
                speakable(&r.row.name),
                r.habit.visits_this_week,
                r.habit.typical_week_visits.normalize()
            )
        })
        .collect()
}

fn coming(report: &Dashboard, away: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for f in &report.daily_forecasts {
        let m = |v| say_money(v, &f.currency);
        if away {
            lines.push(format!(
                "Next seven days: {} planned. Until month end: {} still planned, {} still to \
                 come in.",
                m(f.next_week_planned),
                m(f.month_remaining_planned),
                m(f.month_remaining_income)
            ));
            continue;
        }
        lines.push(format!(
            "Next seven days: about {} of everyday spending and {} planned.",
            m(f.next_week_habit),
            m(f.next_week_planned)
        ));
        lines.push(format!(
            "Until month end: {} still planned, {} still to come in; everyday spending ends at \
             about {}.",
            m(f.month_remaining_planned),
            m(f.month_remaining_income),
            m(f.month_end_habit)
        ));
        if let Some(h) = crate::spending_email::heaviest(f) {
            lines.push(format!(
                "Most is spent on a {}: about {}.",
                h.weekday,
                m(h.average)
            ));
        }
    }
    for cost in &report.subscriptions.remaining_costs {
        lines.push(format!(
            "Bills still to pay this month: {}.",
            say_money(cost.amount, &cost.currency)
        ));
    }
    lines
}

fn savings(report: &Dashboard, away: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for o in &report.savings_outlooks {
        let m = |v| say_money(v, &o.currency);
        lines.push(if away {
            format!(
                "By {}: {} saved if the plan is kept.",
                day_name(&o.through),
                m(o.planned_savings)
            )
        } else {
            format!(
                "By {}: {} saved if the habits stay, {} if the plan is kept.",
                day_name(&o.through),
                m(o.expected_savings),
                m(o.planned_savings)
            )
        });
        if let Some(score) = o.behavior_score {
            let why: Vec<&str> = o.deductions.iter().map(|d| d.reason.as_str()).collect();
            lines.push(if why.is_empty() {
                format!("Spending behaviour: {score} of 100.")
            } else {
                format!("Spending behaviour: {score} of 100 ({}).", why.join("; "))
            });
        }
    }
    lines
}

fn goals(report: &Dashboard, snap: &Snapshot) -> Vec<String> {
    report
        .weekly
        .goals
        .iter()
        .filter_map(|g| {
            let name = &snap
                .goals
                .iter()
                .find(|s| s.goal.goal_id == g.goal_id)?
                .goal
                .name;
            let m = |v| say_money(v, &g.currency);
            let name = speakable(name);
            Some(if g.completed {
                format!("{name}: reached.")
            } else {
                format!(
                    "{name}: {} to go, {}, {} a week needed.",
                    m(g.remaining),
                    if g.overdue {
                        "overdue"
                    } else if g.on_track {
                        "on track"
                    } else {
                        "behind"
                    },
                    m(g.required_weekly_contribution)
                )
            })
        })
        .collect()
}

/// The events. One without a budget (none yet, or €0) has no plan to tell,
/// so only one that is on now is told, as what it is.
fn events(report: &Dashboard) -> Vec<String> {
    report
        .events
        .iter()
        .filter(|e| !unbudgeted(&e.row.wish) || e.phase == EventPhase::Running)
        .map(|e| {
            let w = &e.row.wish;
            let m = |v| say_money(v, &w.currency);
            let dates = w.event.as_ref().map_or_else(String::new, |d| {
                format!(", {} to {}", day_name(&d.starts_on), day_name(&d.ends_on))
            });
            let note = w
                .event
                .as_ref()
                .map(|d| speakable(&d.note))
                .filter(|n| !n.is_empty())
                .map_or_else(String::new, |n| format!(" ({n})"));
            let how = match (e.phase, e.pace) {
                (EventPhase::Running, _) if unbudgeted(w) => {
                    format!("on now, {} spent, no budget set for it", m(e.spent))
                }
                (EventPhase::Upcoming, _) => format!("still to come, {} planned", m(w.amount)),
                (EventPhase::Past, _) => format!("over, {} spent", m(e.spent)),
                (EventPhase::Running, Pace::Over) => {
                    format!("on now, {} spent, more than planned", m(e.spent))
                }
                (EventPhase::Running, _) => {
                    format!("on now, {} spent, {} left", m(e.spent), m(e.left))
                }
            };
            format!("{}{note}{dates}: {how}.", speakable(&w.name))
        })
        .collect()
}

fn unbudgeted(wish: &Wish) -> bool {
    wish.is_plain_event() || wish.event.as_ref().is_some_and(|d| d.unpriced)
}

fn wish_lines(wishes: &[Wish]) -> Vec<String> {
    let mut open: Vec<&Wish> = wishes
        .iter()
        .filter(|w| {
            w.status == WishStatus::Planned
                && w.kind == WishKind::OneOff
                && w.parent_id.is_none()
                && w.event.is_none()
        })
        .collect();
    open.sort_by(|a, b| a.due_on.cmp(&b.due_on));
    open.into_iter()
        .take(WISHES)
        .map(|w| {
            let m = |v| say_money(v, &w.currency);
            format!(
                "{}: {} by {}, {} saved{}.",
                speakable(&w.name),
                m(w.amount),
                day_name(&w.due_on),
                m(w.saved),
                if w.must { ", a must" } else { "" }
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use this_is_giedrius_types::gateway::{EventDetails, WishDraft, WishSource};

    use super::*;
    use crate::writes::fixture::{db, now};
    use crate::writes::wishes::save_wish;

    #[test]
    fn the_state_sums_up_money_and_holds_no_transaction() {
        let mut db = db();
        let draft = |name: &str, event: Option<EventDetails>| WishDraft {
            wish_id: None,
            parent_id: None,
            name: name.into(),
            amount: Decimal::from(900),
            currency: Currency::eur(),
            due_on: "2026-12-01".into(),
            source: WishSource::Card,
            kind: WishKind::OneOff,
            must: false,
            event,
            zero_typed: false,
        };
        let parents = EventDetails {
            starts_on: "2026-10-20".into(),
            ends_on: "2026-10-30".into(),
            note: "My mom visited".into(),
            ..EventDetails::default()
        };
        db.write(|w, s| save_wish(w, s, draft("Parents in NL", Some(parents))))
            .unwrap();
        db.write(|w, s| save_wish(w, s, draft("Bike", None)))
            .unwrap();
        let snap = db.snap();
        let report = crate::dashboard::dashboard(&db.store, &snap, &now(), None).unwrap();
        let wishes = crate::wishes::store::load_wishes(db.store.connection()).unwrap();
        let state = money(&report, &snap, &wishes, false);
        let text = serde_json::to_string(&state).unwrap();
        assert!(
            text.contains("Parents in NL (My mom visited), 20 October to 30 October: on now"),
            "{text}"
        );
        assert!(
            text.contains("Bike: €900 by 1 December, €0 saved."),
            "{text}"
        );
        assert!(state.iter().any(|t| t.topic == "This month"), "{text}");
        // No payment's own description, and no account.
        for tx in &snap.transactions {
            if let Some(description) = tx.description.as_deref().filter(|d| !d.is_empty()) {
                assert!(
                    !text.contains(description) || tx.category.as_deref() == Some(description),
                    "{description}: {text}"
                );
            }
        }
        for account in &snap.accounts {
            assert!(!text.contains(&account.account_id), "{text}");
        }
    }

    #[test]
    fn an_unpriced_event_is_told_only_while_it_is_on() {
        let db = db();
        let snap = db.snap();
        let mut report = crate::dashboard::dashboard(&db.store, &snap, &now(), None).unwrap();
        let event = |id: &str, name: &str, unpriced: bool| Wish {
            wish_id: id.into(),
            parent_id: None,
            name: name.into(),
            amount: if unpriced {
                Decimal::ZERO
            } else {
                Decimal::from(400)
            },
            currency: Currency::eur(),
            due_on: "2026-10-20".into(),
            source: WishSource::Card,
            saved: Decimal::ZERO,
            saved_month: None,
            status: WishStatus::Planned,
            bought: None,
            kind: WishKind::OneOff,
            must: false,
            event: Some(EventDetails {
                starts_on: "2026-10-20".into(),
                ends_on: "2026-10-30".into(),
                unpriced,
                ..EventDetails::default()
            }),
            created_at: "x".into(),
        };
        let wishes = [
            event("t", "In Lithuania", true),
            event("p", "Parents in NL", false),
        ];
        report.events = crate::wishes::events_view(
            &report,
            &snap.budget_plans,
            &snap.bills,
            &wishes,
            &crate::wishes::store::load_wish_settings(db.store.connection()).unwrap(),
            &Default::default(),
            &Default::default(),
        )
        .events;
        assert_eq!(report.events.len(), 2);
        for e in &mut report.events {
            e.phase = EventPhase::Running;
        }
        let lines = events(&report);
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("In Lithuania") && l.ends_with("no budget set for it.")),
            "{lines:?}"
        );
        for e in &mut report.events {
            e.phase = EventPhase::Upcoming;
        }
        let lines = events(&report);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("Parents in NL"), "{lines:?}");
    }
}
