//! The calendar reconcile's ledger side: the wishes as the plan leaves
//! them (`calendar_events::applied`), written in the Service's one write.

use std::collections::HashMap;

use this_is_giedrius_types::gateway::Wish;

use super::Writer;
use super::wishes::{delete_wish, store};
use crate::Result;

/// Store the wishes of `after` that differ from `before`, and delete the
/// rows of `before` missing from `after` (with their dropped parts).
pub fn apply(w: &Writer<'_>, before: &[Wish], after: &[Wish]) -> Result<()> {
    let kept: HashMap<&str, &Wish> = after.iter().map(|x| (x.wish_id.as_str(), x)).collect();
    for gone in before
        .iter()
        .filter(|x| !kept.contains_key(x.wish_id.as_str()))
    {
        delete_wish(w, &gone.wish_id)?;
    }
    let old: HashMap<&str, &Wish> = before.iter().map(|x| (x.wish_id.as_str(), x)).collect();
    for wish in after {
        if old.get(wish.wish_id.as_str()) != Some(&wish) {
            store(w, wish)?;
        }
    }
    Ok(())
}
