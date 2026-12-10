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
    dir: PathBuf,
}

impl DirRegistry {
    /// The registry in `dir`, which must exist; its two folders are made if
    /// they are missing.
    pub fn open(dir: &Path) -> Result<DirRegistry, Error> {
        if !dir.is_dir() {
            return Err(Error::NoFile(format!("{} is not a folder", dir.display())));
        }
        std::fs::create_dir_all(dir.join("models"))?;
        std::fs::create_dir_all(dir.join("pointers"))?;
        Ok(DirRegistry {
            dir: dir.to_path_buf(),
        })
    }

    fn version_dir(&self, version: u32) -> PathBuf {
        self.dir.join("models").join(format!("v{version:06}"))
    }

    fn pointer_path(&self, pointer: u32) -> PathBuf {
        self.dir.join("pointers").join(format!("{pointer:06}.ptr"))
    }

    /// The numbers in the names of a folder's entries, read with `parse`.
    fn numbers(&self, folder: &str, parse: fn(&str) -> Option<u32>) -> Result<Vec<u32>, Error> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(self.dir.join(folder))? {
            let name = entry?.file_name();
            if let Some(n) = name.to_str().and_then(parse) {
                found.push(n);
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    fn versions(&self) -> Result<Vec<u32>, Error> {
        self.numbers("models", |name| name.strip_prefix('v')?.parse().ok())
    }

    fn pointer_numbers(&self) -> Result<Vec<u32>, Error> {
        self.numbers("pointers", |name| name.strip_suffix(".ptr")?.parse().ok())
    }

    fn read_pointer(&self, pointer: u32) -> Result<(u32, String), Error> {
        let text = std::fs::read_to_string(self.pointer_path(pointer))?;
        let bad = || Error::Corrupt(format!("pointer {pointer}"));
        let mut version = None;
        let mut checksum = None;
        for line in text.lines() {
            match line.split_once('=') {
                Some(("version", v)) => version = v.parse::<u32>().ok(),
                Some(("checksum", c)) => checksum = Some(c.to_owned()),
                _ => return Err(bad()),
            }
        }
        Ok((version.ok_or_else(bad)?, checksum.ok_or_else(bad)?))
    }

    /// Write a file whole and synced; it must not exist.
    fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    }

    /// Create pointer `pointer` naming `version`, only if absent.
    fn point(&self, pointer: u32, version: u32, checksum: &str) -> Result<(), Error> {
        let temp = self
            .dir
            .join("pointers")
            .join(format!(".{pointer:06}-{}.tmp", std::process::id()));
        let _ = std::fs::remove_file(&temp);
        DirRegistry::write_new(
            &temp,
            format!("version={version}\nchecksum={checksum}\n").as_bytes(),
        )?;
        let made = std::fs::hard_link(&temp, self.pointer_path(pointer));
        let _ = std::fs::remove_file(&temp);
        match made {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Error::Conflict(
                format!("pointer {pointer} was created by another publisher"),
            )),
            Err(e) => Err(e.into()),
        }
    }
}

impl ModelRegistry for DirRegistry {
    fn publish(&mut self, model: &Model, lineage: &Lineage) -> Result<u32, Error> {
        let bytes = model.encode();
        let checksum = sha256_hex(&bytes);
        // Claim the next version's folder; a folder that exists, left by a
        // crash or made by another publisher, is skipped.
        let mut version = self.versions()?.last().copied().unwrap_or(0) + 1;
        loop {
            match std::fs::create_dir(self.version_dir(version)) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => version += 1,
                Err(e) => return Err(e.into()),
            }
        }
        let dir = self.version_dir(version);
        DirRegistry::write_new(&dir.join("model.bin"), &bytes)?;
        DirRegistry::write_new(&dir.join("lineage.txt"), &lineage.encode())?;
        DirRegistry::write_new(&dir.join("sha256"), checksum.as_bytes())?;
        // Read back before pointing.
        let back = self.get(version)?;
        if back.model != *model || back.checksum != checksum {
            return Err(Error::Corrupt(format!("version {version} read back wrong")));
        }
        let pointer = self.pointer_numbers()?.last().copied().unwrap_or(0) + 1;
        self.point(pointer, version, &checksum)?;
        Ok(version)
    }

    fn newest(&self) -> Result<Option<Published>, Error> {
        let Some(pointer) = self.pointer_numbers()?.last().copied() else {
            return Ok(None);
        };
        let (version, checksum) = self.read_pointer(pointer)?;
        let published = self.get(version)?;
        if published.checksum != checksum {
            return Err(Error::Corrupt(format!(
                "pointer {pointer} names a checksum version {version} does not have"
            )));
        }
        Ok(Some(published))
    }

    fn get(&self, version: u32) -> Result<Published, Error> {
        let dir = self.version_dir(version);
        let read = |name: &str| -> Result<Vec<u8>, Error> {
            std::fs::read(dir.join(name)).map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Error::NoVersion(u64::from(version))
                } else {
                    e.into()
                }
            })
        };
        let bytes = read("model.bin")?;
        let stored = String::from_utf8(read("sha256")?)
            .map_err(|_| Error::Corrupt(format!("the checksum of version {version}")))?;
        let checksum = sha256_hex(&bytes);
        if checksum != stored {
            return Err(Error::Corrupt(format!(
                "version {version}: the model's bytes do not match its checksum"
            )));
        }
        Ok(Published {
            version,
            checksum,
            model: Model::decode(&bytes)?,
            lineage: Lineage::decode(&read("lineage.txt")?)?,
        })
    }

    fn rollback(&mut self, version: u32) -> Result<u32, Error> {
        let published = self.get(version)?;
        let pointer = self.pointer_numbers()?.last().copied().unwrap_or(0) + 1;
        self.point(pointer, version, &published.checksum)?;
        Ok(pointer)
    }

    fn pointers(&self) -> Result<Vec<(u32, u32)>, Error> {
        self.pointer_numbers()?
            .into_iter()
            .map(|p| Ok((p, self.read_pointer(p)?.0)))
            .collect()
    }
}

/// The mean absolute error of `forecast` against `actual`, over every key
/// of the network: the mean over all 400 × 168 stations and hours of the
/// week of |forecast − actual| of [`Model::forecast`]. Keys neither model
/// counted are errors of 0, and count in the mean.
pub fn mae(forecast: &Model, actual: &Model) -> f64 {
    let mut total = 0.0;
    for station in 0..STATIONS {
        for hour in 0..HOURS_OF_WEEK {
            total += (forecast.forecast(station, hour) - actual.forecast(station, hour)).abs();
        }
    }
    total / (f64::from(STATIONS) * f64::from(HOURS_OF_WEEK))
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
    if new.is_nan() || new >= baseline {
        return Verdict::Refuse(format!(
            "its error {new} does not beat the baseline's {baseline}"
        ));
    }
    if let Some(old) = in_service
        && new > old + tolerance
    {
        return Verdict::Refuse(format!(
            "its error {new} is worse than the model in service's {old} by more than {tolerance}"
        ));
    }
    Verdict::Publish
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
    let new = mae(candidate, heldout);
    let base = mae(baseline, heldout);
    let in_service = registry.newest()?.map(|p| mae(&p.model, heldout));
    match gate(new, in_service, base, tolerance) {
        Verdict::Refuse(reason) => Ok(Release::Refused { reason }),
        Verdict::Publish => {
            let lineage = Lineage {
                mae: Some(new),
                in_service_mae: in_service,
                baseline_mae: Some(base),
                ..lineage.clone()
            };
            let version = registry.publish(candidate, &lineage)?;
            Ok(Release::Published { version })
        }
    }
}
