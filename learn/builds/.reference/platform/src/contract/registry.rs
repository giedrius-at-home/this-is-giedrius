//! The registry's contract ([`crate::ModelRegistry`]). Each function takes
//! an empty registry and panics, with a message saying what was expected,
//! where the registry breaks a clause.

use std::collections::BTreeMap;

use crate::checksum::sha256_hex;
use crate::error::Error;
use crate::record::{Lineage, Model};
use crate::registry::ModelRegistry;

/// A model whose every count is `n`, and a lineage naming table version
/// `version`.
pub fn model(n: u64) -> Model {
    let mut checkins = BTreeMap::new();
    for station in [0u16, 112, 399] {
        for hour in [0u8, 8, 145, 167] {
            checkins.insert((station, hour), n * (u64::from(station) + 1));
        }
    }
    Model {
        checkins,
        hours: vec![n; 168],
    }
}

pub fn lineage(version: u64) -> Lineage {
    Lineage {
        table: "trips_events".to_owned(),
        version,
        snapshot_ms: 1_796_688_000_000,
        from: 1_765_314_000,
        to: 1_796_677_200,
        files: 1095,
        rows: 2_400_000,
        code: "3f9c2e1".to_owned(),
        config: "train.toml sha256:0".to_owned(),
        seed: 20_261_209,
        mae: Some(7.4),
        in_service_mae: Some(7.6),
        baseline_mae: Some(9.8),
    }
}

pub fn an_empty_registry_has_no_newest<R: ModelRegistry + ?Sized>(registry: &mut R) {
    assert_eq!(registry.newest(), Ok(None), "nothing published yet");
    assert_eq!(registry.pointers(), Ok(Vec::new()));
    assert_eq!(registry.get(1), Err(Error::NoVersion(1)));
}

pub fn versions_count_up_and_the_newest_is_the_last<R: ModelRegistry + ?Sized>(registry: &mut R) {
    for v in 1..=3u32 {
        assert_eq!(
            registry.publish(&model(u64::from(v)), &lineage(u64::from(v) * 10)),
            Ok(v),
            "publication number {v} is version {v}"
        );
        let newest = registry.newest().unwrap().expect("a newest model");
        assert_eq!(newest.version, v);
        assert_eq!(newest.model, model(u64::from(v)));
    }
    assert_eq!(registry.pointers(), Ok(vec![(1, 1), (2, 2), (3, 3)]));
}

pub fn a_version_reads_back_as_published<R: ModelRegistry + ?Sized>(registry: &mut R) {
    registry.publish(&model(5), &lineage(1_577_895)).unwrap();
    registry.publish(&model(6), &lineage(1_577_896)).unwrap();
    let one = registry.get(1).expect("version 1");
    assert_eq!(one.version, 1);
    assert_eq!(one.model, model(5), "the model, as published");
    assert_eq!(one.lineage, lineage(1_577_895), "the lineage, as published");
    assert_eq!(
        one.checksum,
        sha256_hex(&model(5).encode()),
        "the checksum is the SHA-256 of the model's bytes"
    );
    assert_eq!(registry.get(3), Err(Error::NoVersion(3)));
}

pub fn a_rollback_points_to_an_old_version<R: ModelRegistry + ?Sized>(registry: &mut R) {
    for v in 1..=3u64 {
        registry.publish(&model(v), &lineage(v)).unwrap();
    }
    assert_eq!(registry.rollback(2), Ok(4), "the rollback is pointer 4");
    let newest = registry.newest().unwrap().unwrap();
    assert_eq!((newest.version, newest.model), (2, model(2)));
    assert_eq!(
        registry.pointers(),
        Ok(vec![(1, 1), (2, 2), (3, 3), (4, 2)]),
        "the record of what was served when"
    );
    assert_eq!(
        registry.get(3).unwrap().model,
        model(3),
        "version 3 is kept"
    );
    assert_eq!(
        registry.publish(&model(9), &lineage(9)),
        Ok(4),
        "the next version after a rollback is 4"
    );
    assert_eq!(registry.newest().unwrap().unwrap().version, 4);
}

pub fn a_rollback_to_nothing_changes_nothing<R: ModelRegistry + ?Sized>(registry: &mut R) {
    assert_eq!(registry.rollback(1), Err(Error::NoVersion(1)));
    registry.publish(&model(1), &lineage(1)).unwrap();
    assert_eq!(registry.rollback(7), Err(Error::NoVersion(7)));
    assert_eq!(registry.pointers(), Ok(vec![(1, 1)]));
    assert_eq!(registry.newest().unwrap().unwrap().version, 1);
}
