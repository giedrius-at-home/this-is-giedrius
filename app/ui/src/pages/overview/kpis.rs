//! The top of the Overview: first one answer (how the month stands, in
//! words, with the two numbers it rests on), then the other figures as
//! boxes, before any detail.

use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use this_is_giedrius_types::report::Dashboard;
use this_is_giedrius_types::report::allocation::CurrencyAllocation;

use crate::ds::{Icon, Lucide, Metric, Tone, cn, money};
use crate::format;
use crate::pages::with_report;

use super::outlook::score_reasons;
use super::visuals::{gap as plan_gap, month_end_label, verdict};

#[component]
pub fn OverviewKpis() -> impl IntoView {
    with_report(strip)
}

/// A bank shortfall split into what the savings above the wishes cover
/// and what would eat into the next salary: `(from_savings, at_risk)`.
pub(super) fn bank_gap(spendable: Decimal, savings_room: Decimal) -> (Decimal, Decimal) {
    let gap = (-spendable).max(Decimal::ZERO);
    let from_savings = gap.min(savings_room.max(Decimal::ZERO));
    (from_savings, gap - from_savings)
}

/// The currency the strip shows; without one it draws nothing.
pub(super) fn first_allocation(report: &Dashboard) -> Option<&CurrencyAllocation> {
    report.monthly_allocation.as_ref()?.currencies.first()
}

fn strip(report: &Dashboard) -> Option<AnyView> {
    let a = first_allocation(report)?;
    let unit = a.currency.clone();
    let m = |v: Decimal| money(v, &unit);
    let zero = Decimal::ZERO;
    let month = super::budget::current_month(report);

    let next_short = a.next_planned_funds > zero && a.next_shortfall > zero;
    let savings_room = report
        .money_plan
        .as_ref()
        .and_then(|p| p.savings.as_ref())
        .map_or(zero, |s| s.balance - s.must_keep);
    let (from_savings, at_risk) = bank_gap(a.current_wiggle_room, savings_room);
    // Never a negative headline: a gap shows as what is short and who pays.
    let gap = (-a.current_wiggle_room).max(zero);
    let (spend_tone, spend_word, spend_facts) = if at_risk > zero {
        let mut facts = vec![
            ("Short".to_owned(), m(gap)),
            ("Of next month\u{2019}s salary".to_owned(), m(at_risk)),
        ];
        if from_savings > zero {
            facts.insert(1, ("Take from savings".to_owned(), m(from_savings)));
        }
        (Tone::Negative, "Salary at risk", facts)
    } else if from_savings > zero {
        (
            Tone::Warning,
            "Savings cover it",
            vec![
                ("Short".to_owned(), m(gap)),
                ("Take from savings".to_owned(), m(from_savings)),
            ],
        )
    } else if next_short {
        (
            Tone::Warning,
            "Next month short",
            vec![("Missing next month".to_owned(), m(a.next_shortfall))],
        )
    } else {
        (Tone::Positive, "Covered", Vec::new())
    };
    // Money from elsewhere can hide a month the salary alone does not pay for.
    let mut spend_facts = spend_facts;
    if a.current_extra_income > zero {
        let alone = a.current_wiggle_room - a.current_extra_income;
        let value = if alone < zero {
            format!("\u{2212}{}", m(-alone))
        } else {
            m(alone)
        };
        spend_facts.push(("Extra income in it".to_owned(), m(a.current_extra_income)));
        spend_facts.push(("Salary alone".to_owned(), value));
    }
    // The one answer: the worst thing that is true, or that all is well.
    let bank = (at_risk > zero || from_savings > zero || next_short).then(|| {
        let (title, amount) = if at_risk > zero {
            ("Next salary is at risk", at_risk)
        } else if from_savings > zero {
            ("Savings cover a gap", gap)
        } else {
            ("Next month is short", a.next_shortfall)
        };
        (spend_tone, format!("{title}: {}", m(amount)))
    });
    let spend_value = m(a.current_wiggle_room.max(zero));
    let spendable = view! {
        <Metric label="Spendable now" chip=(spend_tone, spend_word.to_owned()) facts=spend_facts>
            {spend_value}
        </Metric>
    }
    .into_any();

    let budget = report
        .monthly_budgets
        .iter()
        .find(|b| b.plan.month == month && b.plan.currency.code == unit.code);
    // What the month's plan says, when the bank has nothing worse to say.
    let pace = budget.map(|budget| {
        let v = verdict(budget, format::days_in_month(&budget.plan.month) as usize);
        let title = match v.ahead {
            _ if v.net < zero => format!("Over plan by {}", m(-v.net)),
            Some(ahead) if ahead > zero => format!("On pace to end {} over", m(ahead)),
            _ => "On track this month".to_owned(),
        };
        (v.tone, title)
    });
    // A plan already overspent outranks a warning from the bank.
    let answer = match (bank, pace) {
        (Some(b), Some(p)) if p.0 == Tone::Negative && b.0 != Tone::Negative => p,
        (Some(b), _) => b,
        (None, Some(p)) => p,
        (None, None) => (spend_tone, "Covered".to_owned()),
    };

    let mut month_end = None;
    let plan = budget.map(|budget| {
        let days = format::days_in_month(&budget.plan.month) as usize;
        let v = verdict(budget, days);
        month_end = v.ahead.map(|ahead| {
            let class = if ahead > zero {
                "text-over-fg"
            } else {
                "text-positive-fg"
            };
            let (side, text) = plan_gap(ahead, &unit);
            view! {
                <Metric label=month_end_label(side)>
                    <span class=class>{text}</span>
                </Metric>
            }
        });
        let facts = vec![
            ("Planned".to_owned(), m(budget.planned)),
            ("Spent".to_owned(), m(budget.spent)),
        ];
        let class = if v.net < zero { "text-over-fg" } else { "" };
        let value = m(v.net.abs());
        view! {
            <Metric label=if v.net < zero { "Over plan" } else { "Left in plan" } facts=facts>
                <span class=class>{value}</span>
            </Metric>
        }
        .into_any()
    });

    // Spending outside every group: what the month is expected to cost,
    // what came so far, and what is still expected.
    let unplanned = budget
        .filter(|b| !b.unplanned.expected.is_empty())
        .map(|b| {
            let u = &b.unplanned;
            let value = format!("\u{2248}\u{a0}{}", m(u.planned));
            let facts = vec![
                ("So far".to_owned(), m(u.spent)),
                (
                    "Still expected".to_owned(),
                    m((u.planned - u.spent).max(zero)),
                ),
            ];
            view! { <Metric label="Unplanned this month" facts=facts>{value}</Metric> }.into_any()
        });

    let saved = m(a.savings_balance);
    let saved_facts = vec![(
        "By month end".to_owned(),
        m((a.current_wiggle_room + a.savings_balance).max(zero)),
    )];
    let savings =
        view! { <Metric label="In savings" facts=saved_facts>{saved}</Metric> }.into_any();

    let score = report
        .savings_outlooks
        .iter()
        .find(|o| o.currency.code == unit.code)
        .map(|o| {
            let value = o
                .behavior_score
                .map_or("Paused".to_owned(), |s| format!("{s}/100"));
            // What costs points, heaviest first; the way back is in the
            // outlook card.
            let facts: Vec<(String, String)> = score_reasons(o)
                .into_iter()
                .map(|r| (r.why.to_owned(), format!("\u{2212}{}", r.points)))
                .collect();
            let chip = o
                .signal
                .alert
                .then(|| (Tone::Warning, "Needs attention".to_owned()));
            match chip {
                Some(chip) => {
                    view! { <Metric label="Habit score" chip=chip facts=facts>{value}</Metric> }
                        .into_any()
                }
                None => {
                    view! { <Metric label="Habit score" facts=facts>{value}</Metric> }.into_any()
                }
            }
        });

    let (look, icon) = match answer.0 {
        Tone::Negative => (
            "hero hero-bad bg-negative/10 text-negative-fg",
            Icon::CircleAlert,
        ),
        Tone::Warning => (
            "hero hero-warn bg-warning/10 text-warning-fg",
            Icon::TriangleAlert,
        ),
        _ => ("hero bg-positive/10 text-positive-fg", Icon::CircleCheck),
    };
    let curve = budget.and_then(|b| {
        let rows = [&b.fixed, &b.unplanned, &b.extras];
        let rows = rows.into_iter().chain(&b.groups).chain(&b.events);
        spending_curve(
            &rows
                .map(|r| r.daily_spending.as_slice())
                .collect::<Vec<_>>(),
        )
    });

    Some(
        view! {
            <section aria-label="This month at a glance" class="grid min-w-0 gap-3">
                <div class=cn(["grid min-w-0 gap-5 rounded-lg p-5 sm:p-6", look])>
                    <p class="flex items-center gap-3 text-xl font-semibold leading-tight sm:text-2xl">
                        <span aria-hidden="true" class="shrink-0"><Lucide icon=icon size=26 /></span>
                        {answer.1}
                    </p>
                    <div class="grid min-w-0 gap-5 text-fg sm:grid-cols-2">{spendable} {plan}</div>
                    {curve.map(curve_view)}
                </div>
                <div class="metric-strip grid grid-cols-2 gap-3 2xl:grid-cols-4">
                    {month_end}
                    {unplanned}
                    {savings}
                    {score}
                </div>
            </section>
        }
        .into_any(),
    )
}

/// The running total of the month's spending, day by day, as a smooth SVG
/// path in a 600 by 100 box. None until two days have something to join.
fn spending_curve(rows: &[&[Decimal]]) -> Option<String> {
    let days = rows.iter().map(|r| r.len()).max()?;
    let mut total = 0.0_f64;
    let totals: Vec<f64> = (0..days)
        .map(|day| {
            total += rows
                .iter()
                .filter_map(|r| r.get(day))
                .filter_map(|v| v.to_f64())
                .sum::<f64>();
            total
        })
        .collect();
    let top = totals.iter().copied().fold(0.0, f64::max);
    if days < 2 || top <= 0.0 {
        return None;
    }
    let step = 600.0 / (days - 1) as f64;
    let y = |v: f64| 96.0 - 88.0 * (v / top);
    let mut path = format!("M0,{:.1}", y(totals[0]));
    for (i, pair) in totals.windows(2).enumerate() {
        let (from, to) = (i as f64 * step, (i + 1) as f64 * step);
        let mid = (from + to) / 2.0;
        path += &format!(
            " C{mid:.1},{:.1} {mid:.1},{:.1} {to:.1},{:.1}",
            y(pair[0]),
            y(pair[1]),
            y(pair[1])
        );
    }
    Some(path)
}

fn curve_view(path: String) -> impl IntoView {
    let area = format!("{path} L600,100 L0,100 Z");
    view! {
        <figure class="m-0 grid gap-1.5 text-fg">
            <figcaption class="text-eyebrow font-semibold text-fg-muted">"Spent this month, day by day"</figcaption>
            <svg viewBox="0 0 600 100" preserveAspectRatio="none" aria-hidden="true" class="block h-20 w-full">
                <path d=area fill="currentColor" opacity="0.12" />
                <path d=path fill="none" stroke="currentColor" stroke-width="2.5" vector-effect="non-scaling-stroke" />
            </svg>
        </figure>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_climbs_across_the_box() {
        let d = |t: &str| t.parse::<Decimal>().unwrap();
        let (a, b) = ([d("10"), d("0")], [d("0"), d("10")]);
        let path = spending_curve(&[&a, &b]).unwrap();
        assert_eq!(path, "M0,52.0 C300.0,52.0 300.0,8.0 600.0,8.0");
        assert_eq!(spending_curve(&[&[d("5")]]), None);
        assert_eq!(spending_curve(&[]), None);
    }

    #[test]
    fn savings_take_a_bank_gap_before_the_salary_does() {
        let d = |t: &str| t.parse::<Decimal>().unwrap();
        assert_eq!(bank_gap(d("-11.74"), d("611.36")), (d("11.74"), d("0")));
        assert_eq!(bank_gap(d("-50"), d("20")), (d("20"), d("30")));
        assert_eq!(bank_gap(d("-50"), d("-5")), (d("0"), d("50")));
        assert_eq!(bank_gap(d("10"), d("100")), (d("0"), d("0")));
    }
}
