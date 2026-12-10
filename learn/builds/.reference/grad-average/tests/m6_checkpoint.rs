//! Milestone 6: checkpoints and an exact resume.
//! `cargo test --test m6_checkpoint`

mod common;

use std::fs;
use std::io::Read;

use common::{bits, fresh_dir, within};
use grad_average::checkpoint::{FILE, TEMP, checksum};
use grad_average::{
    Algorithm, CheckpointError, Config, DataSet, Finished, PARAMS, State, decode, encode,
    in_memory, load, save, train_resumable,
};

/// A state with something in every field.
fn odd_state(k: u64) -> State {
    let mut s = State::new(&Config::DEFAULT);
    s.epoch = 3 + k;
    s.next = 5;
    s.step = 99 + k;
    s.scale = 0.25;
    s.good_steps = 7;
    s.velocity[0] = -0.0;
    s.velocity[1] = 1.5e-30;
    s.velocity[PARAMS - 1] = k as f32;
    s
}

fn same(a: &State, b: &State) {
    assert_eq!(bits(&a.params), bits(&b.params), "the weights");
    assert_eq!(bits(&a.velocity), bits(&b.velocity), "the momentum");
    assert_eq!(
        (a.epoch, a.next, a.step),
        (b.epoch, b.next, b.step),
        "epoch, next, step"
    );
    assert_eq!(
        (a.scale.to_bits(), a.good_steps),
        (b.scale.to_bits(), b.good_steps),
        "the scale"
    );
}

const LEN: usize = 16 + 40 + 8 * PARAMS + 8;

#[test]
fn fnv1a_is_the_checksum() {
    assert_eq!(checksum(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(checksum(b"a"), 0xaf63_dc4c_8601_ec8c);
}

#[test]
fn a_checkpoint_is_laid_out_as_documented() {
    let s = odd_state(0);
    let b = encode(&s);
    assert_eq!(b.len(), LEN, "16 + 40 + 8 × 9 352 + 8 = 74 880 bytes");
    assert_eq!(&b[..4], b"GAVG");
    assert_eq!(&b[4..8], &1u32.to_le_bytes(), "version 1");
    assert_eq!(
        &b[8..16],
        &((40 + 8 * PARAMS) as u64).to_le_bytes(),
        "the payload's length"
    );
    let p = &b[16..LEN - 8];
    assert_eq!(&p[..8], &3u64.to_le_bytes(), "epoch");
    assert_eq!(&p[8..16], &5u64.to_le_bytes(), "next");
    assert_eq!(&p[16..24], &99u64.to_le_bytes(), "step");
    assert_eq!(&p[24..28], &0.25f32.to_bits().to_le_bytes(), "scale");
    assert_eq!(&p[28..32], &7u32.to_le_bytes(), "good steps");
    assert_eq!(&p[32..40], &(PARAMS as u64).to_le_bytes(), "n");
    assert_eq!(&p[40..44], &s.params[0].to_le_bytes(), "the first weight");
    let v = 40 + 4 * PARAMS;
    assert_eq!(&p[v..v + 4], &(-0.0f32).to_le_bytes(), "the first velocity");
    assert_eq!(
        &b[LEN - 8..],
        &checksum(p).to_le_bytes(),
        "FNV-1a of the payload"
    );
}

#[test]
fn a_checkpoint_decodes_to_its_state_bit_for_bit() {
    for k in 0..3 {
        same(
            &decode(&encode(&odd_state(k))).expect("a whole checkpoint"),
            &odd_state(k),
        );
    }
}

/// A checkpoint with a payload of our choosing and a right checksum.
fn with_payload(payload: &[u8]) -> Vec<u8> {
    let mut b = b"GAVG".to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    b.extend_from_slice(payload);
    b.extend_from_slice(&checksum(payload).to_le_bytes());
    b
}

#[test]
fn every_kind_of_damage_is_refused_in_order() {
    let good = encode(&odd_state(0));
    let n = LEN as u64;
    let refuse = |b: &[u8]| decode(b).expect_err("damage must be refused");

    assert!(
        matches!(refuse(b""), CheckpointError::NotACheckpoint),
        "empty"
    );
    assert!(
        matches!(refuse(b"GAV"), CheckpointError::NotACheckpoint),
        "3 bytes"
    );
    let mut other = good.clone();
    other[0] = b'X';
    assert!(
        matches!(refuse(&other), CheckpointError::NotACheckpoint),
        "another magic"
    );
    assert!(
        matches!(
            refuse(&good[..10]),
            CheckpointError::Truncated {
                len: 10,
                expected: None
            }
        ),
        "shorter than the header"
    );
    let mut v2 = good.clone();
    v2[4] = 2;
    assert!(matches!(refuse(&v2), CheckpointError::Version(2)));
    assert!(
        matches!(refuse(&v2[..100]), CheckpointError::Version(2)),
        "the version is checked before the length"
    );
    let half = LEN as u64 / 2;
    match refuse(&good[..LEN / 2]) {
        CheckpointError::Truncated { len, expected } => {
            assert_eq!((len, expected), (half, Some(n)))
        }
        e => panic!("half a file: {e:?}"),
    }
    match refuse(&good[..LEN - 1]) {
        CheckpointError::Truncated { len, expected } => {
            assert_eq!((len, expected), (n - 1, Some(n)))
        }
        e => panic!("one byte short: {e:?}"),
    }
    let mut long = good.clone();
    long.push(0);
    assert!(
        matches!(refuse(&long), CheckpointError::TooLong { len, expected } if len == n + 1 && expected == n)
    );
    let mut torn = good[..LEN - 1].to_vec();
    torn[20] ^= 1;
    assert!(
        matches!(refuse(&torn), CheckpointError::Truncated { .. }),
        "the length is checked before the checksum"
    );
    for at in [16, 40, 1000, LEN - 9, LEN - 1] {
        let mut flipped = good.clone();
        flipped[at] ^= 0x10;
        assert!(
            matches!(refuse(&flipped), CheckpointError::Checksum),
            "one bit flipped at {at}"
        );
    }
    assert!(
        matches!(
            refuse(&with_payload(&[0; 39])),
            CheckpointError::Malformed(_)
        ),
        "39 bytes"
    );
    let mut three = good[16..16 + 40].to_vec();
    three[32..40].copy_from_slice(&3u64.to_le_bytes());
    three.extend_from_slice(&[0; 24]);
    assert!(
        matches!(refuse(&with_payload(&three)), CheckpointError::Malformed(_)),
        "3 weights"
    );
    let mut extra = good[16..LEN - 8].to_vec();
    extra.extend_from_slice(&[0; 4]);
    assert!(
        matches!(refuse(&with_payload(&extra)), CheckpointError::Malformed(_)),
        "a payload too long for n"
    );
}

#[test]
fn a_save_replaces_the_file_in_one_step() {
    let dir = fresh_dir("replace");
    assert!(load(&dir).expect("no file is no error").is_none());
    save(&dir, &odd_state(1)).expect("the first save");
    // A reader that opened the checkpoint before the next save...
    let mut before = fs::File::open(dir.join(FILE)).expect("the checkpoint");
    save(&dir, &odd_state(2)).expect("the second save");
    // ...still reads the whole old one: the new one came by a rename, not
    // by writing into the file it holds open.
    let mut old = Vec::new();
    before.read_to_end(&mut old).unwrap();
    same(
        &decode(&old).expect("the old checkpoint, whole"),
        &odd_state(1),
    );
    same(&load(&dir).unwrap().expect("the new one"), &odd_state(2));
    assert!(
        !dir.join(TEMP).exists(),
        "the temporary file was renamed away"
    );
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [FILE], "nothing else is left in the folder");
}

#[test]
fn a_half_written_temporary_file_is_ignored_and_replaced() {
    let dir = fresh_dir("leftover");
    fs::write(dir.join(TEMP), &encode(&odd_state(1))[..1000]).unwrap();
    assert!(
        load(&dir).unwrap().is_none(),
        "a crash before the rename: no checkpoint"
    );
    save(&dir, &odd_state(0)).unwrap();
    same(&load(&dir).unwrap().unwrap(), &odd_state(0));
    fs::write(dir.join(FILE), &encode(&odd_state(1))[..1000]).unwrap();
    assert!(
        matches!(load(&dir), Err(CheckpointError::Truncated { .. })),
        "a torn checkpoint is refused"
    );
}

fn small(algorithm: Algorithm) -> Config {
    Config {
        batch: 16,
        seed: 5,
        algorithm,
        ..Config::DEFAULT
    }
}

/// Runs `ranks` ranks on `tickets` tickets with a checkpoint every
/// `every` steps until `until`, stopping first after `stop` if given.
fn resumable(
    ranks: usize,
    tickets: usize,
    config: Config,
    dir: &std::path::Path,
    every: u64,
    until: u64,
    stop: Option<u64>,
) -> Vec<Finished> {
    let dir = dir.to_path_buf();
    within("a resumable run", move || {
        train_resumable(
            in_memory(ranks),
            &DataSet::new(tickets),
            config,
            &dir,
            every,
            until,
            stop,
        )
        .expect("the run")
    })
}

#[test]
fn a_run_stopped_at_any_step_and_resumed_is_the_run_that_was_not() {
    // 200 tickets in batches of 16: 13 an epoch, the last of 8; 30 steps
    // cross two epochs' ends. A checkpoint every 4 steps.
    let c = small(Algorithm::Ring);
    let whole = resumable(1, 200, c, &fresh_dir("whole"), 4, 30, None).swap_remove(0);
    assert_eq!(
        (whole.state.step, whole.state.epoch, whole.state.next),
        (30, 2, 4)
    );
    for stop in [1, 3, 4, 5, 12, 13, 14, 26, 29] {
        let dir = fresh_dir("stopped");
        let first = resumable(1, 200, c, &dir, 4, 30, Some(stop)).swap_remove(0);
        assert_eq!(first.state.step, stop, "it stopped after step {stop}");
        let saved = load(&dir).unwrap().map_or(0, |s| s.step);
        assert_eq!(
            saved,
            stop / 4 * 4,
            "the last checkpoint before stopping after {stop}"
        );
        let resumed = resumable(1, 200, c, &dir, 4, 30, None).swap_remove(0);
        assert_eq!(
            resumed.losses.len() as u64,
            30 - saved,
            "it went on from step {saved}"
        );
        same(&resumed.state, &whole.state);
        assert_eq!(
            resumed.losses[..],
            whole.losses[saved as usize..],
            "the same losses, from {saved}"
        );
    }
}

#[test]
fn ranks_resume_exactly_too() {
    for algorithm in [Algorithm::Ring, Algorithm::Tree] {
        let c = small(algorithm);
        let whole = resumable(3, 150, c, &fresh_dir("ranks-whole"), 5, 15, None);
        let dir = fresh_dir("ranks");
        resumable(3, 150, c, &dir, 5, 15, Some(7));
        let resumed = resumable(3, 150, c, &dir, 5, 15, None);
        for r in 0..3 {
            same(&resumed[r].state, &whole[r].state);
            same(&resumed[r].state, &resumed[0].state);
        }
    }
}

#[test]
fn a_run_that_has_reached_its_end_takes_no_step() {
    let c = small(Algorithm::Ring);
    let dir = fresh_dir("done");
    resumable(1, 64, c, &dir, 2, 6, None);
    let again = resumable(1, 64, c, &dir, 2, 6, None).swap_remove(0);
    assert!(again.losses.is_empty());
    assert_eq!(again.state.step, 6);
}

#[test]
fn a_damaged_checkpoint_stops_the_run_instead_of_starting_it_over() {
    let dir = fresh_dir("damaged");
    let mut bytes = encode(&State::new(&Config::DEFAULT));
    bytes[500] ^= 1;
    fs::write(dir.join(FILE), bytes).unwrap();
    let err = within("a damaged run", move || {
        train_resumable(
            in_memory(1),
            &DataSet::new(64),
            small(Algorithm::Ring),
            &dir,
            2,
            6,
            None,
        )
        .unwrap_err()
    });
    assert!(matches!(err, CheckpointError::Checksum), "{err:?}");
}
