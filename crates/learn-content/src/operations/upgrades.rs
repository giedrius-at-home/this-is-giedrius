//! Lesson 6: upgrades without stopping the cluster.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    Vec::new()
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}
