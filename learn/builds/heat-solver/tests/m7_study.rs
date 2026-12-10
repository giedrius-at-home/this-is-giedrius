//! Milestone 7: the scaling study's arithmetic.
//!
//! Run with `cargo test --test m7_study`.
//!
//! The tests give times and check what is made of them: the minimum and
//! the median, the speed-up, the efficiency and the Karp-Flatt fraction
//! of a strong-scaling row, the weak efficiency, and the CSV, character
//! for character. Only `time_reps` reads a clock, and its test checks
//! how often it calls, never how long a call took.

use heat_solver::{
    CSV_HEADER, Row, Sample, Scaling, csv, efficiency, karp_flatt, median, min, speedup, time_reps,
};

fn sample(mode: &str, p: usize, times: &[f64]) -> Sample {
    Sample {
        mode: mode.to_owned(),
        p,
        rows: 1_026,
        cols: 1_026,
        steps: 100,
        times: times.to_vec(),
    }
}

fn close(have: f64, want: f64) -> bool {
    (have - want).abs() <= 1e-12 * want.abs().max(1.0)
}

#[test]
fn the_minimum_and_the_median() {
    assert_eq!(min(&[0.3, 0.1, 0.2]), 0.1);
    assert_eq!(median(&[0.3, 0.1, 0.2]), 0.2, "the middle of three, sorted");
    assert_eq!(
        median(&[4.0, 1.0, 3.0, 2.0]),
        2.5,
        "the mean of the middle two"
    );
    assert_eq!(median(&[7.0]), 7.0);
    assert_eq!(min(&[7.0]), 7.0);
}

#[test]
#[should_panic(expected = "no times")]
fn no_times_have_no_minimum() {
    min(&[]);
}

#[test]
#[should_panic(expected = "no times")]
fn no_times_have_no_median() {
    median(&[]);
}

#[test]
fn speed_up_efficiency_and_the_serial_fraction() {
    // 100 s on one core, 30 s on four: S = 3.33..., E = 0.833...,
    // e = (0.3 − 0.25) / 0.75 = 0.0666....
    assert!(close(speedup(100.0, 30.0), 100.0 / 30.0));
    assert!(close(efficiency(100.0, 30.0, 4), 100.0 / 30.0 / 4.0));
    let e = karp_flatt(100.0, 30.0, 4).unwrap();
    assert!(close(e, 0.05 / 0.75), "e = {e}");
    // Perfect scaling has no serial fraction; no scaling at all, all.
    assert!(close(karp_flatt(64.0, 8.0, 8).unwrap(), 0.0));
    assert!(close(karp_flatt(64.0, 64.0, 8).unwrap(), 1.0));
    // e is a fraction of the time on one core: none on one core.
    assert_eq!(karp_flatt(10.0, 10.0, 1), None);
    assert_eq!(karp_flatt(10.0, 10.0, 0), None);
}

#[test]
fn a_strong_row_takes_the_minimum_against_the_serial_time() {
    let row = Row::new(
        Scaling::Strong,
        8.0,
        &sample("threads", 4, &[2.6, 2.5, 3.0, 2.5, 4.0]),
    );
    assert_eq!(row.scaling, Scaling::Strong);
    assert_eq!((row.mode.as_str(), row.p, row.reps), ("threads", 4, 5));
    assert_eq!((row.rows, row.cols, row.steps), (1_026, 1_026, 100));
    assert_eq!((row.min, row.median, row.max), (2.5, 2.6, 4.0));
    assert!(close(row.speedup, 3.2), "8 ÷ 2.5");
    assert!(close(row.efficiency, 0.8), "3.2 ÷ 4");
    // (1/3.2 − 1/4) ÷ (1 − 1/4) = 0.0625 ÷ 0.75.
    assert!(close(row.karp_flatt.unwrap(), 0.0625 / 0.75));
}

#[test]
fn the_baseline_row_is_one_in_everything() {
    let row = Row::new(Scaling::Strong, 2.0, &sample("serial", 1, &[2.0, 2.2]));
    assert_eq!(
        (row.speedup, row.efficiency, row.karp_flatt),
        (1.0, 1.0, None)
    );
}

#[test]
fn a_weak_row_has_no_serial_fraction() {
    // One rank's plate in 1.0 s; eight ranks with eight times the plate
    // in 1.25 s: a weak efficiency of 0.8, a scaled speed-up of 6.4.
    let row = Row::new(Scaling::Weak, 1.0, &sample("tcp", 8, &[1.25, 1.5, 1.3]));
    assert!(close(row.efficiency, 0.8));
    assert!(close(row.speedup, 6.4));
    assert_eq!(row.karp_flatt, None);
    assert_eq!(row.median, 1.3);
}

#[test]
fn the_csv_character_for_character() {
    let rows = [
        Row::new(Scaling::Strong, 8.0, &sample("serial", 1, &[8.0, 8.5, 9.0])),
        Row::new(
            Scaling::Strong,
            8.0,
            &sample("threads", 4, &[2.5, 2.6, 3.0]),
        ),
        Row::new(Scaling::Weak, 0.25, &sample("tcp", 2, &[0.3125, 0.4])),
    ];
    let want = "\
scaling,mode,p,rows,cols,steps,reps,min_s,median_s,max_s,speedup,efficiency,karp_flatt
strong,serial,1,1026,1026,100,3,8.000000,8.500000,9.000000,1.000,1.000,
strong,threads,4,1026,1026,100,3,2.500000,2.600000,3.000000,3.200,0.800,0.083
weak,tcp,2,1026,1026,100,2,0.312500,0.356250,0.400000,1.600,0.800,
";
    assert_eq!(csv(&rows), want);
    assert!(want.starts_with(CSV_HEADER));
    assert_eq!(
        csv(&[]),
        format!("{CSV_HEADER}\n"),
        "an empty table is its header"
    );
}

#[test]
fn time_reps_calls_exactly_as_often_as_asked() {
    let mut calls = 0;
    let times = time_reps(5, || calls += 1);
    assert_eq!(calls, 5);
    assert_eq!(times.len(), 5);
    assert!(times.iter().all(|&t| t >= 0.0 && t.is_finite()));
}

#[test]
#[should_panic(expected = "at least one")]
fn no_repetitions_are_refused() {
    time_reps(0, || {});
}
