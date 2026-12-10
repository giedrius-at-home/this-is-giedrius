//! Milestone 6: the multifactor priority and fair share.
//!
//! A job's priority is the weighted sum of `priority_multifactor.html`
//! (Slurm 26.11), with the factors this simulator models:
//!
//! ```text
//! priority = PriorityWeightAge       × age
//!          + PriorityWeightFairshare × fair share
//!          + PriorityWeightJobSize   × job size
//!          + PriorityWeightPartition × partition
//! ```
//!
//! each factor from 0.0 to 1.0, the sum cut to a whole number and raised
//! to 1 if below it ("Priority 0 is reserved for held jobs", in the
//! source). The association, QOS, TRES, site and nice terms are 0.
//!
//! - age: the time waited since submission over `PriorityMaxAge`, at most
//!   1 (1 when `PriorityMaxAge` is 0);
//! - job size, with `PriorityFavorSmall=NO`: the mean of the job's share of
//!   the cluster's nodes and its share of the cluster's cores, as the
//!   lesson read it in the source;
//! - partition: its `PriorityJobFactor` over the largest of the cluster's
//!   (0 if that is 0);
//! - fair share: per user association, by [`classic`] or [`fair_tree`],
//!   from usage decayed by [`decay`].
//!
//! Usage is in core-seconds, keyed by (account, user).

use std::collections::BTreeMap;

use crate::Time;
use crate::config::{Account, Weights};

/// (account, user): a user association.
pub type Assoc = (String, String);

/// A job's four factors, each from 0.0 to 1.0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Factors {
    pub age: f64,
    pub fairshare: f64,
    pub job_size: f64,
    pub partition: f64,
}

/// The age factor of a job that has waited `waited`.
pub fn age_factor(waited: Time, max_age: Time) -> f64 {
    if max_age == 0 {
        return 1.0;
    }
    (waited as f64 / max_age as f64).min(1.0)
}

/// The job size factor of a job of `nodes` nodes and `cores` cores in all,
/// on a cluster of `total_nodes` nodes and `total_cores` cores.
pub fn size_factor(nodes: u64, cores: u64, total_nodes: u64, total_cores: u64) -> f64 {
    let share = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f64 / b as f64 };
    (share(nodes, total_nodes) + share(cores, total_cores)) / 2.0
}

/// The partition factor of a partition whose `PriorityJobFactor` is
/// `factor`, when the largest of the cluster's is `max`.
pub fn partition_factor(factor: u32, max: u32) -> f64 {
    if max == 0 {
        0.0
    } else {
        f64::from(factor) / f64::from(max)
    }
}

/// The priority: the weighted sum, cut to a whole number, at least 1.
pub fn priority(factors: &Factors, weights: &Weights) -> u32 {
    let sum = f64::from(weights.age) * factors.age
        + f64::from(weights.fairshare) * factors.fairshare
        + f64::from(weights.job_size) * factors.job_size
        + f64::from(weights.partition) * factors.partition;
    // `as` saturates: a sum over u32::MAX becomes u32::MAX.
    (sum.floor() as u32).max(1)
}

/// `usage` after `elapsed` seconds of decay with a half-life of
/// `half_life`: half of it is gone after one half-life,
/// `usage × 0.5^(elapsed / half_life)`, by elapsed time and nothing else.
/// A half-life of 0 means no decay.
pub fn decay(usage: f64, elapsed: Time, half_life: Time) -> f64 {
    if half_life == 0 {
        return usage;
    }
    usage * 0.5_f64.powf(elapsed as f64 / half_life as f64)
}

/// `a` over `b`, or 0 when `b` is 0.
fn ratio(a: f64, b: f64) -> f64 {
    if b == 0.0 { 0.0 } else { a / b }
}

/// An association's usage (0 if it has none).
fn used(usage: &BTreeMap<Assoc, f64>, account: &str, user: &str) -> f64 {
    usage
        .get(&(account.to_owned(), user.to_owned()))
        .copied()
        .unwrap_or(0.0)
}

/// An account's usage: its users' together.
fn account_usage(account: &Account, usage: &BTreeMap<Assoc, f64>) -> f64 {
    account
        .users
        .iter()
        .map(|(user, _)| used(usage, &account.name, user))
        .sum()
}

/// Classic fair share (`PriorityFlags=NO_FAIR_TREE`), as
/// `classic_fair_share.html` gives it, for a tree of two levels:
///
/// - normalized shares: S(account) = its shares / all accounts' shares;
///   S(user) = (its shares / its siblings' shares, itself included) ×
///   S(account);
/// - normalized usage: an association's usage over the whole tree's;
/// - effective usage: UE(account) = its normalized usage (it is under the
///   root); UE(user) = UA + (UE(account) − UA) × its shares / its
///   siblings' shares, with UA the user's normalized usage;
/// - F = 2^(−UE / S), with `FairShareDampeningFactor` 1; 0 when S is 0.
///   With no usage anywhere every UE is 0 and F is 1.
///
/// Returns every user association's factor.
pub fn classic(accounts: &[Account], usage: &BTreeMap<Assoc, f64>) -> BTreeMap<Assoc, f64> {
    let total: f64 = accounts.iter().map(|a| account_usage(a, usage)).sum();
    let all_shares: f64 = accounts.iter().map(|a| f64::from(a.shares)).sum();
    let mut out = BTreeMap::new();
    for account in accounts {
        let s_account = ratio(f64::from(account.shares), all_shares);
        let ue_account = ratio(account_usage(account, usage), total);
        let siblings: f64 = account.users.iter().map(|(_, s)| f64::from(*s)).sum();
        for (user, shares) in &account.users {
            let part = ratio(f64::from(*shares), siblings);
            let s = part * s_account;
            let ua = ratio(used(usage, &account.name, user), total);
            let ue = ua + (ue_account - ua) * part;
            let f = if s == 0.0 { 0.0 } else { 2f64.powf(-ue / s) };
            out.insert((account.name.clone(), user.clone()), f);
        }
    }
    out
}

/// Level Fairshare: S / U, with S and U normalized among siblings. 0 when
/// S is 0; infinite when U is 0 and S is not.
fn level_fs(shares: f64, all_shares: f64, used: f64, all_used: f64) -> f64 {
    let s = ratio(shares, all_shares);
    let u = ratio(used, all_used);
    if s == 0.0 {
        0.0
    } else if u == 0.0 {
        f64::INFINITY
    } else {
        s / u
    }
}

/// Fair Tree, as `fair_tree.html` gives it, for a tree of two levels:
///
/// - every account and every user gets a Level Fairshare, LF = S / U, with
///   S its shares over its siblings' (itself included) and U its usage
///   over its siblings' (0 when theirs is 0);
/// - the accounts are sorted by LF, highest first; accounts with equal LF
///   are merged, their users sorted together. That is the documentation's
///   rule ("Sibling accounts with the same Level Fairshare have their
///   children lists merged before descending"); the source at tag
///   `slurm-26-11-0-1` does not merge, since `_count_tied_accounts` in
///   `fair_tree.c` stops at the first account, and a tied account's first
///   user there shares the rank of the previous account's last user;
/// - users are ranked in that order, the users of each account (or merged
///   accounts) sorted by their own LF, highest first. Ranks count down
///   from the number of user associations in the tree; a user whose LF
///   equals the previous user's (in the same account or merged accounts)
///   gets that user's rank, and the next user that is not tied gets the
///   rank it would have had without ties (so 3, 3, 1);
/// - a user's factor is its rank over the number of user associations.
///
/// Returns every user association's factor.
pub fn fair_tree(accounts: &[Account], usage: &BTreeMap<Assoc, f64>) -> BTreeMap<Assoc, f64> {
    let total_users: usize = accounts.iter().map(|a| a.users.len()).sum();
    let all_shares: f64 = accounts.iter().map(|a| f64::from(a.shares)).sum();
    let all_used: f64 = accounts.iter().map(|a| account_usage(a, usage)).sum();
    let mut levels: Vec<(f64, &Account)> = accounts
        .iter()
        .map(|a| {
            let lf = level_fs(
                f64::from(a.shares),
                all_shares,
                account_usage(a, usage),
                all_used,
            );
            (lf, a)
        })
        .collect();
    levels.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = BTreeMap::new();
    let (mut rank, mut rnt) = (total_users, total_users);
    let mut i = 0;
    while i < levels.len() {
        // The accounts tied with this one, merged.
        let tied = levels[i..]
            .iter()
            .take_while(|(lf, _)| *lf == levels[i].0)
            .count();
        let mut users: Vec<(f64, Assoc)> = Vec::new();
        for (_, account) in &levels[i..i + tied] {
            let siblings: f64 = account.users.iter().map(|(_, s)| f64::from(*s)).sum();
            let account_used = account_usage(account, usage);
            for (user, shares) in &account.users {
                let lf = level_fs(
                    f64::from(*shares),
                    siblings,
                    used(usage, &account.name, user),
                    account_used,
                );
                users.push((lf, (account.name.clone(), user.clone())));
            }
        }
        users.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut previous = None;
        for (lf, assoc) in users {
            if previous != Some(lf) {
                rank = rnt;
            }
            out.insert(assoc, rank as f64 / total_users as f64);
            rnt -= 1;
            previous = Some(lf);
        }
        i += tied;
    }
    out
}
