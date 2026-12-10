//! Milestone 5: the registry and the gate, arrows (5) and (6).
//!
//! A model is published with its version, its checksum and its lineage, and
//! publication is atomic: write, then point. The model and its record are
//! written and read back first; only then is a pointer created, if absent,
//! that names the version and the checksum. Until the pointer exists the
//! model is invisible; once it exists the model is whole. A rollback is one
//! more pointer, naming an old version: nothing is ever overwritten, so the
//! pointers are the record of what was served when.
//!
//! Before publication, the gate: the new model must beat the naive baseline
//! on the held-out week, and be no worse than the model in service beyond a
//! stated tolerance, or it is refused and the old model stays.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::checksum::sha256_hex;
use crate::error::Error;
use crate::record::{HOURS_OF_WEEK, Lineage, Model, Published, STATIONS};

/// Where models are published and found.
///
/// The contract, which [`crate::contract::registry`] checks:
///
/// - versions are numbered 1, 2, … in the order of publication, and so are
///   pointers; publishing makes one of each, the pointer naming the new
///   version;
/// - [`ModelRegistry::newest`] is the version the highest pointer names, or
///   `None` before the first publication; [`ModelRegistry::get`] gives any
///   version, its model and lineage exactly as published, and its checksum,
///   the [`sha256_hex`] of [`Model::encode`];
/// - a rollback adds a pointer naming an older version, which becomes the
///   newest; a version that does not exist is [`Error::NoVersion`] and adds
///   nothing;
/// - nothing published is changed or removed by a later call.
pub trait ModelRegistry {
    /// Publish `model` with `lineage` as the next version, and point to it.
    /// Returns the version.
    fn publish(&mut self, model: &Model, lineage: &Lineage) -> Result<u32, Error>;

    /// The model the highest pointer names, or `None` if there is none.
    fn newest(&self) -> Result<Option<Published>, Error>;

    /// Version `version`, or [`Error::NoVersion`].
    fn get(&self, version: u32) -> Result<Published, Error>;

    /// Point to `version` again. Returns the new pointer's number.
    fn rollback(&mut self, version: u32) -> Result<u32, Error>;

    /// Every pointer, as (pointer, version it names), in order.
    fn pointers(&self) -> Result<Vec<(u32, u32)>, Error>;
}

/// The registry in one directory, as an object store would hold it:
///
/// ```text
/// <dir>/models/v000124/model.bin       Model::encode
/// <dir>/models/v000124/lineage.txt     Lineage::encode
/// <dir>/models/v000124/sha256          the model's checksum
/// <dir>/pointers/000124.ptr            "version=124\nchecksum=…\n"
/// ```
///
/// A version's folder is claimed with `create_dir`, which fails if it
/// exists, so two publishers never write one version; a folder left without
/// a pointer by a crash is skipped by the next publication, never reused.
/// Its files are written, synced and read back and checked before the
/// pointer is created; the pointer is created whole, only if absent, as the
/// table's commits are (a temporary file and `std::fs::hard_link`). A
/// publisher that loses the race for a pointer number gets
/// [`Error::Conflict`] and stops. Reading a version checks its checksum:
/// bytes that do not match are [`Error::Corrupt`], never a model.
#[derive(Debug)]
pub struct DirRegistry {
    // Your fields.
}

impl DirRegistry {
    /// The registry in `dir`, which must exist; its two folders are made if
    /// they are missing.
    pub fn open(dir: &Path) -> Result<DirRegistry, Error> {
        todo!()
    }
}

impl ModelRegistry for DirRegistry {
    fn publish(&mut self, model: &Model, lineage: &Lineage) -> Result<u32, Error> {
        todo!()
    }

    fn newest(&self) -> Result<Option<Published>, Error> {
        todo!()
    }

    fn get(&self, version: u32) -> Result<Published, Error> {
        todo!()
    }

    fn rollback(&mut self, version: u32) -> Result<u32, Error> {
        todo!()
    }

    fn pointers(&self) -> Result<Vec<(u32, u32)>, Error> {
        todo!()
    }
}

/// The mean absolute error of `forecast` against `actual`, over every key
/// of the network: the mean over all 400 × 168 stations and hours of the
/// week of |forecast − actual| of [`Model::forecast`]. Keys neither model
/// counted are errors of 0, and count in the mean.
pub fn mae(forecast: &Model, actual: &Model) -> f64 {
    todo!()
}

/// What the gate decided.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Publish,
    /// Refused, and why, in words for the run's record.
    Refuse(String),
}

/// The gate, on mean absolute errors over one held-out week: publish only a
/// model whose error `new` is below the baseline's (strictly), and, if a
/// model is in service, not above its error by more than `tolerance`.
/// Compare as `new <= in_service + tolerance`: in floating point,
/// `new - in_service <= tolerance` refuses 7.8 against 7.6 and 0.2.
/// With the training lesson's numbers, a baseline of 9.8, a model in
/// service at 7.6 and a tolerance of 0.2 (this build's choice), 7.4 is
/// published and 8.3 is refused, though it beats the baseline.
pub fn gate(new: f64, in_service: Option<f64>, baseline: f64, tolerance: f64) -> Verdict {
    todo!()
}

/// What [`release`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum Release {
    Published { version: u32 },
    Refused { reason: String },
}

/// Evaluate `candidate` and publish it if the gate lets it through.
///
/// `heldout` is the model fitted on the held-out week alone (its forecasts
/// are that week's check-ins), and `baseline` the model fitted on the week
/// before it (the same hour of the week before). Compute the three errors
/// against `heldout` with [`mae`]: the candidate's, the baseline's, and that
/// of the registry's newest model if there is one. Record them in the
/// lineage, then publish if [`gate`] says so. An error from the registry,
/// reading the newest or publishing, is returned, and the model in service
/// stays as it was. Call the registry twice: [`ModelRegistry::newest`]
/// once, then [`ModelRegistry::publish`].
pub fn release<R: ModelRegistry + ?Sized>(
    registry: &mut R,
    candidate: &Model,
    lineage: &Lineage,
    heldout: &Model,
    baseline: &Model,
    tolerance: f64,
) -> Result<Release, Error> {
    todo!()
}
