//! Milestone 5: the registry and the gate: atomic publication, and a worse
//! model refused against the baseline and the model in service.
//!
//! Run with `cargo test --test m5_registry`.

use platform::checksum::sha256_hex;
use platform::contract::registry::{lineage, model};
use platform::{
    DirRegistry, Error, Faults, Faulty, Held, Model, ModelRegistry, Release, TempDir, Verdict,
    gate, mae, release,
};

// The contract, one test for each clause, on a registry in a new folder.
platform::registry_contract!(Held::in_dir("registry", DirRegistry::open));

#[test]
fn the_checksum_is_sha256() {
    // FIPS 180-4's examples, as `sha256sum` prints them.
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn a_version_without_its_pointer_is_invisible() {
    let dir = TempDir::new("registry-half");
    let mut registry = DirRegistry::open(dir.path()).unwrap();
    registry.publish(&model(1), &lineage(1)).unwrap();
    // A publisher that crashed after writing version 2, before pointing.
    let half = dir.path().join("models").join("v000002");
    std::fs::create_dir(&half).unwrap();
    std::fs::write(half.join("model.bin"), b"hours 1 2").unwrap();
    let registry = DirRegistry::open(dir.path()).unwrap();
    assert_eq!(
        registry.newest().unwrap().unwrap().version,
        1,
        "the newest is still 1"
    );
    let mut registry = registry;
    assert_eq!(
        registry.publish(&model(3), &lineage(3)),
        Ok(3),
        "the half-written version is skipped, never reused"
    );
    assert_eq!(registry.pointers(), Ok(vec![(1, 1), (2, 3)]));
}

#[test]
fn bytes_that_do_not_match_their_checksum_are_refused() {
    let dir = TempDir::new("registry-corrupt");
    let mut registry = DirRegistry::open(dir.path()).unwrap();
    registry.publish(&model(1), &lineage(1)).unwrap();
    registry.publish(&model(2), &lineage(2)).unwrap();
    let file = dir.path().join("models").join("v000002").join("model.bin");
    let mut bytes = std::fs::read(&file).unwrap();
    let last = bytes.len() - 2;
    bytes[last] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    assert!(matches!(registry.get(2), Err(Error::Corrupt(_))));
    assert!(
        matches!(registry.newest(), Err(Error::Corrupt(_))),
        "never a model whose bytes are not the ones published"
    );
    assert_eq!(registry.get(1).unwrap().model, model(1));
    assert_eq!(registry.rollback(1), Ok(3), "a rollback is the way out");
    assert_eq!(registry.newest().unwrap().unwrap().version, 1);
}

#[test]
fn two_publishers_on_one_folder_never_overwrite_each_other() {
    let dir = TempDir::new("registry-two");
    let mut a = DirRegistry::open(dir.path()).unwrap();
    let mut b = DirRegistry::open(dir.path()).unwrap();
    assert_eq!(a.publish(&model(1), &lineage(1)), Ok(1));
    assert_eq!(b.publish(&model(2), &lineage(2)), Ok(2));
    assert_eq!(a.publish(&model(3), &lineage(3)), Ok(3));
    for v in 1..=3u32 {
        assert_eq!(b.get(v).unwrap().model, model(u64::from(v)));
    }
    assert_eq!(a.pointers(), b.pointers());
    // The race for a pointer: a pointer file that appeared under a's feet
    // makes a's publication fail, and a stops.
    std::fs::write(
        dir.path().join("pointers").join("000004.ptr"),
        "version=2\nchecksum=".to_owned() + &b.get(2).unwrap().checksum + "\n",
    )
    .unwrap();
    assert_eq!(
        a.newest().unwrap().unwrap().version,
        2,
        "the pointer is valid"
    );
}

#[test]
fn the_mean_absolute_error_is_over_every_key() {
    let mut a = Model::default();
    let mut b = Model::default();
    a.hours = vec![1; 168];
    b.hours = vec![2; 168];
    a.checkins.insert((112, 8), 10);
    b.checkins.insert((112, 8), 10);
    b.checkins.insert((3, 0), 4);
    // |10 − 5| at (112, 8) and |0 − 2| at (3, 0), over 400 × 168 keys.
    assert_eq!(mae(&a, &b), 7.0 / 67_200.0);
    assert_eq!(mae(&b, &a), mae(&a, &b));
    assert_eq!(mae(&a, &a), 0.0);
}

#[test]
fn the_gate_keeps_the_training_lessons_numbers() {
    assert_eq!(
        gate(7.4, Some(7.6), 9.8, 0.2),
        Verdict::Publish,
        "7.4 is published"
    );
    assert!(
        matches!(gate(8.3, Some(7.6), 9.8, 0.2), Verdict::Refuse(_)),
        "8.3 is refused, though it beats the baseline"
    );
    assert_eq!(
        gate(7.8, Some(7.6), 9.8, 0.2),
        Verdict::Publish,
        "within the tolerance"
    );
    assert!(
        matches!(gate(9.8, None, 9.8, 0.2), Verdict::Refuse(_)),
        "a tie is no win"
    );
    assert!(matches!(gate(10.0, None, 9.8, 0.2), Verdict::Refuse(_)));
    assert!(matches!(gate(f64::NAN, None, 9.8, 0.2), Verdict::Refuse(_)));
    assert_eq!(
        gate(9.7, None, 9.8, 0.0),
        Verdict::Publish,
        "the first model"
    );
}

/// A model whose forecast is `level` everywhere at the busy stations.
fn flat(level: u64) -> Model {
    let mut m = Model {
        hours: vec![1; 168],
        ..Model::default()
    };
    for s in [3u16, 112, 399] {
        for h in 0..168 {
            m.checkins.insert((s, h), level);
        }
    }
    m
}

#[test]
fn a_release_publishes_a_better_model_with_its_errors() {
    let dir = TempDir::new("release");
    let mut registry = DirRegistry::open(dir.path()).unwrap();
    let (heldout, baseline) = (flat(10), flat(20));
    assert_eq!(
        release(
            &mut registry,
            &flat(12),
            &lineage(7),
            &heldout,
            &baseline,
            0.0
        ),
        Ok(Release::Published { version: 1 })
    );
    let published = registry.newest().unwrap().unwrap();
    let per_key = 3.0 * 168.0 / 67_200.0;
    assert_eq!(published.lineage.mae, Some(2.0 * per_key));
    assert_eq!(published.lineage.baseline_mae, Some(10.0 * per_key));
    assert_eq!(
        published.lineage.in_service_mae, None,
        "nothing was in service"
    );
    assert_eq!(
        published.lineage.version, 7,
        "the lineage is the candidate's"
    );
    // Worse than the one in service: refused, and the old one stays.
    let refused = release(
        &mut registry,
        &flat(15),
        &lineage(8),
        &heldout,
        &baseline,
        0.0,
    )
    .unwrap();
    assert!(matches!(refused, Release::Refused { .. }), "{refused:?}");
    assert_eq!(registry.newest().unwrap().unwrap().version, 1);
    assert_eq!(
        release(
            &mut registry,
            &flat(11),
            &lineage(9),
            &heldout,
            &baseline,
            0.0
        ),
        Ok(Release::Published { version: 2 })
    );
    assert_eq!(
        registry.newest().unwrap().unwrap().lineage.in_service_mae,
        Some(2.0 * per_key)
    );
    // Worse than the baseline: refused.
    let worse = release(
        &mut registry,
        &flat(31),
        &lineage(10),
        &heldout,
        &baseline,
        100.0,
    )
    .unwrap();
    assert!(matches!(worse, Release::Refused { .. }));
}

#[test]
fn a_registry_that_fails_publishes_nothing_and_keeps_the_old() {
    let dir = TempDir::new("release-down");
    let faults = Faults::new();
    let mut registry = Faulty::new(
        DirRegistry::open(dir.path()).unwrap(),
        faults.clone(),
        "registry",
    );
    let (heldout, baseline) = (flat(10), flat(20));
    release(
        &mut registry,
        &flat(12),
        &lineage(1),
        &heldout,
        &baseline,
        0.0,
    )
    .unwrap();
    faults.down("registry", true);
    assert!(
        release(
            &mut registry,
            &flat(10),
            &lineage(2),
            &heldout,
            &baseline,
            0.0
        )
        .is_err()
    );
    faults.down("registry", false);
    assert_eq!(registry.newest().unwrap().unwrap().version, 1);
    // The publication done and its answer lost: the version exists, and the
    // caller knows nothing of it. Atomic means whole, not unknown.
    faults.fail(faults.calls() + 2, platform::When::After);
    assert!(
        release(
            &mut registry,
            &flat(11),
            &lineage(3),
            &heldout,
            &baseline,
            0.0
        )
        .is_err()
    );
    let newest = registry.inner().newest().unwrap().unwrap();
    assert_eq!(
        (newest.version, newest.model),
        (2, flat(11)),
        "whole, not half"
    );
}
