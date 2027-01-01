//! The money plan as data fields: what each account holds and keeps, the
//! transfers to make, and what the savings account must hold. Shared by the
//! closure, Overview and Plan screens.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use rust_decimal::Decimal;
use serde::Serialize;
use this_is_giedrius_types::report::allocation::spare_split;
use this_is_giedrius_types::report::closure::{
    AccountRoleKind, KeepOverride, MoneyPlan, PlanAccount, PlanMove,
};

use super::{
    Button, Input, Metric, Size, Stat, TABLE_CONTAINER, TCELL, TH, TROW, Table, Tone, Variant, cn,
    money,
};

/// `(label, value, warns)` of an account's standing column.
pub fn standing(account: &PlanAccount, salary: bool) -> (&'static str, Decimal, bool) {
    if account.role == AccountRoleKind::Savings {
        return ("", Decimal::ZERO, false);
    }
    if salary && account.short > Decimal::ZERO {
        ("Short", account.short, true)
    } else if account.needs > Decimal::ZERO {
        ("Needs", account.needs, true)
    } else if salary {
        ("To send on", account.spare, false)
    } else {
        ("Spare", account.spare, false)
    }
}

/// What was typed as an amount to keep: `12,50` or `12.50`, not negative.
pub fn typed_amount(text: &str) -> Option<Decimal> {
    let amount: Decimal = text.trim().replace(',', ".").parse().ok()?;
    (!amount.is_sign_negative() && amount.scale() <= 2).then_some(amount)
}

#[derive(Serialize)]
struct KeepArgs {
    keep: KeepOverride,
}

/// An account's "keep": the amount, opening into a field for the owner's
/// own; their own shows the suggestion under it, with the way back.
#[component]
pub fn KeepAmount(
    /// The amount in force, as shown.
    shown: String,
    /// What the field starts with.
    start: String,
    /// The suggestion, while the owner's own amount replaces it.
    suggested: Option<String>,
    /// For the field's and buttons' names.
    account: String,
    /// `None` goes back to the suggestion.
    on_save: Callback<Option<Decimal>>,
) -> impl IntoView {
    let editing = RwSignal::new(false);
    let text = RwSignal::new(start.clone());
    let label = StoredValue::new(format!("Amount to keep on {account}"));
    let shown = StoredValue::new(shown);
    let start = StoredValue::new(start);
    view! {
        {move || {
            if editing.get() {
                view! {
                    <span class="flex justify-end gap-1">
                        <Input value=text kind="text" label=label.get_value() class="w-24 text-right" />
                        <Button
                            size=Size::Sm
                            disabled=Signal::derive(move || typed_amount(&text.get()).is_none())
                            on_click=Callback::new(move |_| {
                                if let Some(amount) = typed_amount(&text.get_untracked()) {
                                    editing.set(false);
                                    on_save.run(Some(amount));
                                }
                            })
                        >
                            "Save"
                        </Button>
                        <Button size=Size::Sm variant=Variant::Ghost on_click=Callback::new(move |_| editing.set(false))>
                            "Cancel"
                        </Button>
                    </span>
                }
                .into_any()
            } else {
                view! {
                    <Button
                        size=Size::Sm
                        variant=Variant::Ghost
                        title="Set your own amount"
                        on_click=Callback::new(move |_| {
                            text.set(start.get_value());
                            editing.set(true);
                        })
                    >
                        {shown.get_value()}
                    </Button>
                }
                .into_any()
            }
        }}
        {suggested.map(|suggested| view! {
            <small class="block font-normal text-fg-muted">
                "Suggested " {suggested} " "
                <Button size=Size::Sm variant=Variant::Ghost on_click=Callback::new(move |_| on_save.run(None))>
                    "Use it"
                </Button>
            </small>
        })}
    }
}

/// The salary account: the source of the moves, else the spending account
/// that is short.
pub fn salary_account(plan: &MoneyPlan) -> Option<String> {
    plan.moves
        .iter()
        .find(|m| !m.cover)
        .map(|m| m.from_account_id.clone())
        .or_else(|| {
            plan.accounts
                .iter()
                .find(|a| a.role == AccountRoleKind::Spending && a.short > Decimal::ZERO)
                .map(|a| a.account_id.clone())
        })
}

/// Transfer rows: `(label, amount)`, one per move (`To <name>` with
/// ` via <hub>` when routed), then one total per hub (`Transfer to <hub>`)
/// when several moves share it.
pub fn transfer_rows(plan: &MoneyPlan, names: &HashMap<String, String>) -> Vec<(String, Decimal)> {
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let mut rows: Vec<(String, Decimal)> = plan
        .moves
        .iter()
        .map(|m: &PlanMove| {
            // Money covering a short account says where it comes from.
            let label = if m.cover {
                format!(
                    "From {} to {}",
                    name(&m.from_account_id),
                    name(&m.to_account_id)
                )
            } else {
                match &m.via_account_id {
                    Some(hub) => format!("To {} via {}", name(&m.to_account_id), name(hub)),
                    None => format!("To {}", name(&m.to_account_id)),
                }
            };
            (label, m.amount)
        })
        .collect();
    let mut hubs: Vec<&str> = Vec::new();
    for m in &plan.moves {
        if let Some(hub) = m.via_account_id.as_deref()
            && !hubs.contains(&hub)
        {
            hubs.push(hub);
        }
    }
    for hub in hubs {
        let through: Vec<&PlanMove> = plan
            .moves
            .iter()
            .filter(|m| !m.cover && m.via_account_id.as_deref() == Some(hub))
            .collect();
        if through.len() > 1 {
            rows.push((
                format!("Transfer to {}", name(hub)),
                through.iter().map(|m| m.amount).sum(),
            ));
        }
    }
    rows
}

/// The accounts table, the transfer rows and the savings fields.
#[component]
pub fn MoneyPlanFields(
    plan: MoneyPlan,
    names: HashMap<String, String>,
    /// Leave out the accounts table (Overview shows balances already).
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let unit = plan.currency.clone();
    let salary = salary_account(&plan);
    let app = crate::state();
    let error = RwSignal::new(String::new());
    let month = plan.month.clone();
    let cell = cn([TCELL, "text-right tabular-nums whitespace-nowrap"]);
    let rows = plan
        .accounts
        .iter()
        .map(|account| {
            let is_salary = salary.as_deref() == Some(account.account_id.as_str());
            let (label, value, warn) = standing(account, is_salary);
            let keep = account
                .keep_parts
                .iter()
                .map(|(part, _)| part.to_lowercase())
                .collect::<Vec<_>>()
                .join(", ");
            let (id, month) = (account.account_id.clone(), month.clone());
            let on_save = Callback::new(move |amount: Option<Decimal>| {
                let keep = KeepOverride {
                    account_id: id.clone(),
                    month: month.clone(),
                    amount,
                };
                error.set(String::new());
                spawn_local(async move {
                    match crate::api::invoke::<()>("save_keep_override", &KeepArgs { keep }).await {
                        Ok(()) => app.refresh(),
                        Err(e) => error.set(e),
                    }
                });
            });
            let keep_cell = (account.role == AccountRoleKind::Spending).then(|| {
                view! {
                    <KeepAmount
                        shown=money(account.keep, &unit)
                        start=account.keep.round_dp(2).to_string()
                        suggested=account.suggested_keep.map(|v| money(v, &unit))
                        account=account.name.clone()
                        on_save=on_save
                    />
                }
            });
            view! {
                <tr class=TROW>
                    <th scope="row" class=cn([TCELL, "text-left font-medium"])>
                        {account.name.clone()}
                        {(!keep.is_empty()).then(|| view! { <small class="block font-normal text-fg-muted">{keep}</small> })}
                    </th>
                    <td class=cell.clone()>{money(account.balance, &unit)}</td>
                    <td class=cell.clone()>{keep_cell}</td>
                    <td class=cn([cell.as_str(), if warn { "text-over-fg" } else { "" }])>
                        {(!label.is_empty()).then(|| view! {
                            <small class="mr-1 font-normal text-fg-muted">{label}</small>
                            {money(value, &unit)}
                        })}
                    </td>
                </tr>
            }
        })
        .collect_view();
    let table = (!compact).then(|| {
        view! {
            <div class=TABLE_CONTAINER tabindex="0">
                <Table density="sm">
                    <thead>
                        <tr>
                            <th class=cn([TH, "text-left"])>"Account"</th>
                            <th class=cn([TH, "text-right"])>"Balance"</th>
                            <th class=cn([TH, "text-right"])>"Keep"</th>
                            <th class=cn([TH, "text-right"])></th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </Table>
            </div>
        }
    });
    let transfers = transfer_rows(&plan, &names);
    let transfer_rows_view = if transfers.is_empty() {
        view! {
            <div class="flex justify-between gap-4 text-sm"><span class="text-fg-muted">"Transfer"</span><span class="tabular-nums">{money(Decimal::ZERO, &unit)}</span></div>
        }
        .into_any()
    } else {
        transfers
            .into_iter()
            .map(|(label, amount)| {
                let total = label.starts_with("Transfer to ");
                view! {
                    <div class=cn(["flex justify-between gap-4 text-sm", if total { "border-t border-line pt-1 font-semibold" } else { "" }])>
                        <span class=if total { "" } else { "text-fg-muted" }>{label}</span>
                        <span class="tabular-nums">{money(amount, &unit)}</span>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };
    let savings = plan.savings.as_ref().map(|s| {
        // Wiggle room as Overview counts it: what the open wishes take
        // comes off first. shortcut: no next-month gap here (MoneyPlan lacks
        // the allocation); move the split into core if the two still differ.
        let set_aside: Decimal = s.expected.iter().map(|(_, v)| *v).sum();
        let (_, to_wishes, before_estimate) =
            spare_split(s.wiggle_room + set_aside, Decimal::ZERO, s.wishes_open);
        let negative = before_estimate < Decimal::ZERO;
        let after_estimate = money(s.wiggle_room - to_wishes, &unit);
        let (name, balance, incoming, must_keep, room) = (
            s.name.clone(),
            money(s.balance, &unit),
            money(s.incoming, &unit),
            money(s.must_keep, &unit),
            money(before_estimate, &unit),
        );
        let wishes: Vec<(String, String)> = s
            .wishes
            .iter()
            .map(|(name, saved)| (name.clone(), money(*saved, &unit)))
            .collect();
        let wish_rows = wishes
            .into_iter()
            .map(|(name, saved)| {
                view! {
                    <div class="flex justify-between gap-4 text-xs text-fg-muted">
                        <span>{name}</span>
                        <span class="tabular-nums">{saved}</span>
                    </div>
                }
            })
            .collect_view();
        let has_wishes = !s.wishes.is_empty();
        let estimate_rows = s
            .expected
            .iter()
            .map(|(label, amount)| {
                let (label, amount) = (label.clone(), money(*amount, &unit));
                view! {
                    <div class="flex justify-between gap-4 text-xs text-fg-muted">
                        <span>{label}</span>
                        <span class="tabular-nums">{"−"}{amount}</span>
                    </div>
                }
            })
            .collect_view();
        let has_estimates = !s.expected.is_empty();
        view! {
            <div class="grid gap-2">
                <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
                    <Stat label=name>{balance}</Stat>
                    <Stat label="Incoming">{incoming}</Stat>
                    <Stat label="Saved for wishes">{must_keep}</Stat>
                    <Stat label="Wiggle room" tone=if negative { Tone::Negative } else { Tone::Neutral }>{room}</Stat>
                </div>
                {has_wishes.then(|| view! { <div class="grid gap-0.5">{wish_rows}</div> })}
                {has_estimates.then(|| view! {
                    <div class="grid gap-0.5">
                        {estimate_rows}
                        <div class="flex justify-between gap-4 text-xs text-fg-muted">
                            <span>"Left after that"</span>
                            <span class="tabular-nums">{after_estimate}</span>
                        </div>
                    </div>
                })}
            </div>
        }
    });
    let predicted = (!plan.predicted_bills.is_empty()).then(|| {
        let rows = plan
            .predicted_bills
            .iter()
            .map(|b| {
                let due = crate::format::day_month(&b.due_on);
                let amount = money(b.amount, &unit);
                view! {
                    <div class="flex justify-between gap-4 text-sm">
                        <span class="flex flex-wrap gap-x-2 text-fg-muted">
                            <span>{b.category.clone()}</span>
                            <span class="tabular-nums">{due}</span>
                        </span>
                        <span class="tabular-nums">{"≈ "}{amount}</span>
                    </div>
                }
            })
            .collect_view();
        view! {
            <div class="grid gap-1">
                <div class="text-xs font-medium tracking-wide text-fg-muted">"Bills that change, estimated"</div>
                {rows}
            </div>
        }
    });
    // Why an account holds less than it must keep, and what is still open
    // after the savings covered what they could.
    let short_total: Decimal = plan
        .accounts
        .iter()
        .filter(|a| a.role == AccountRoleKind::Spending)
        .map(|a| a.short)
        .sum();
    let covered: Decimal = plan.savings.as_ref().map_or(Decimal::ZERO, |s| s.outgoing);
    let from_spare: Decimal = plan
        .moves
        .iter()
        .filter(|m| m.cover)
        .map(|m| m.amount)
        .sum::<Decimal>()
        - covered;
    let why = (short_total > Decimal::ZERO).then(|| {
        let mut rows: Vec<(String, String)> = plan
            .overspent
            .iter()
            .map(|(group, by)| (format!("{group}, over budget"), money(*by, &unit)))
            .collect();
        if from_spare > Decimal::ZERO {
            rows.push(("Move from other accounts".to_owned(), money(from_spare, &unit)));
        }
        if covered > Decimal::ZERO {
            rows.push(("Move back from savings".to_owned(), money(covered, &unit)));
        }
        let open = short_total - from_spare - covered;
        if open > Decimal::ZERO {
            rows.push(("Still uncovered".to_owned(), money(open, &unit)));
        }
        let short = money(short_total, &unit);
        view! { <Metric label="Short for bills and budgets" size="text-xl" facts=rows>{short}</Metric> }
    });
    view! {
        <div class="grid gap-4">
            {table}
            {move || {
                let e = error.get();
                (!e.is_empty()).then(|| view! { <p role="alert" class="text-sm text-over-fg">{e}</p> })
            }}
            {why}
            <div class="grid gap-1">{transfer_rows_view}</div>
            {savings}
            {predicted}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use this_is_giedrius_types::report::Currency;
    use this_is_giedrius_types::report::closure::SavingsStanding;

    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn mv(to: &str, via: Option<&str>, amount: &str) -> PlanMove {
        PlanMove {
            from_account_id: "a".into(),
            to_account_id: to.into(),
            via_account_id: via.map(str::to_owned),
            amount: d(amount),
            reason: String::new(),
            cover: false,
        }
    }

    fn account(id: &str, role: AccountRoleKind, balance: &str, keep: &str) -> PlanAccount {
        let (balance, keep) = (d(balance), d(keep));
        PlanAccount {
            account_id: id.into(),
            name: id.into(),
            role,
            balance,
            keep,
            keep_parts: Vec::new(),
            needs: (keep - balance).max(Decimal::ZERO),
            spare: (balance - keep).max(Decimal::ZERO),
            short: (keep - balance).max(Decimal::ZERO),
            suggested_keep: None,
        }
    }

    fn plan(moves: Vec<PlanMove>) -> MoneyPlan {
        MoneyPlan {
            as_of: "2026-11-01".into(),
            month: "2026-11-01".into(),
            currency: Currency::eur(),
            accounts: vec![
                account("a", AccountRoleKind::Spending, "2000", "1020"),
                account("g", AccountRoleKind::Spending, "120", "300"),
                account("s", AccountRoleKind::Savings, "1200", "0"),
            ],
            moves,
            savings: Some(SavingsStanding {
                account_id: "s".into(),
                name: "Savings".into(),
                balance: d("1200"),
                incoming: d("800"),
                outgoing: Decimal::ZERO,
                must_keep: d("624"),
                wishes: Vec::new(),
                wishes_open: Decimal::ZERO,
                wishes_needs: Vec::new(),
                expected: Vec::new(),
                wiggle_room: d("1376"),
            }),
            predicted_bills: Vec::new(),
            overspent: Vec::new(),
        }
    }

    #[test]
    fn transfer_rows_list_each_move_and_total_per_hub() {
        let names: HashMap<String, String> = [
            ("a", "ABN"),
            ("r", "Revolut"),
            ("g", "Groceries"),
            ("s", "Savings"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let routed = plan(vec![mv("g", Some("r"), "180"), mv("s", Some("r"), "800")]);
        assert_eq!(
            transfer_rows(&routed, &names),
            vec![
                ("To Groceries via Revolut".to_owned(), d("180")),
                ("To Savings via Revolut".to_owned(), d("800")),
                ("Transfer to Revolut".to_owned(), d("980")),
            ]
        );
        let direct = plan(vec![mv("s", None, "50")]);
        assert_eq!(
            transfer_rows(&direct, &names),
            vec![("To Savings".to_owned(), d("50"))]
        );
    }

    #[test]
    fn typed_amounts_take_a_comma_and_refuse_negatives() {
        assert_eq!(typed_amount(" 12,50 "), Some(d("12.50")));
        assert_eq!(typed_amount("0"), Some(Decimal::ZERO));
        assert_eq!(typed_amount("-1"), None);
        assert_eq!(typed_amount("1.234"), None);
        assert_eq!(typed_amount("a lot"), None);
    }

    #[test]
    fn standing_names_short_needs_spare_and_to_send_on() {
        let p = plan(vec![mv("g", Some("r"), "180")]);
        assert_eq!(salary_account(&p).as_deref(), Some("a"));
        assert_eq!(
            standing(&p.accounts[0], true),
            ("To send on", d("980"), false)
        );
        assert_eq!(standing(&p.accounts[1], false), ("Needs", d("180"), true));
        assert_eq!(standing(&p.accounts[2], false), ("", Decimal::ZERO, false));
        let short = account("a", AccountRoleKind::Spending, "1000", "1020");
        assert_eq!(standing(&short, true), ("Short", d("20"), true));
        let swedbank = account("w", AccountRoleKind::Spending, "7", "0");
        assert_eq!(standing(&swedbank, false), ("Spare", d("7"), false));
    }
}
