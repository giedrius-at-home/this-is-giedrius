//! Milestone 2: the same step on threads.
//!
//! Run with `cargo test --test m2_threads`.
//!
//! Every step on 1, 2, 3 and 7 threads (and 8 on a plate of 2 inner
//! rows) is compared with the serial step, every cell to the bit, and so
//! is the residual. The sum of the plate must give the serial rule's bits
//! on any number of threads, on a plate made so that another grouping of
//! the same additions gives another answer.
//!
//! The tests pass on a machine of one core: they ask for the same
//! answer, never for a speed-up.

mod common;

use common::{assert_same_bits, plates, random_plate};
use heat_solver::{
    Grid, run, run_threads, solve, solve_threads, step, step_threads, total_threads,
};

const THREADS: [usize; 4] = [1, 2, 3, 7];

#[test]
fn every_step_on_threads_is_the_serial_step_to_the_bit() {
    for (name, plate) in plates() {
        for threads in THREADS {
            let (mut old, mut serial) = (plate.clone(), plate.clone());
            // Whatever the new plate holds before, the step sets it all.
            let mut new = Grid::new(plate.rows(), plate.cols(), f64::NAN);
            for k in 1..=12 {
                let have = step_threads(&old, &mut new, threads);
                let want = step(&old, &mut serial);
                let what = format!("{name}, step {k} on {threads} threads");
                assert_same_bits(&new, &serial, &what);
                assert_eq!(have.to_bits(), want.to_bits(), "{what}: the residual");
                old = new.clone();
            }
        }
    }
}

#[test]
fn more_threads_than_rows_is_fine() {
    // 2 inner rows on 8 threads: six threads get no rows at all.
    let plate = random_plate(4, 9, 11);
    let mut new = plate.clone();
    let mut serial = plate.clone();
    let have = step_threads(&plate, &mut new, 8);
    let want = step(&plate, &mut serial);
    assert_same_bits(&new, &serial, "8 threads on 2 inner rows");
    assert_eq!(have, want);
    // And one inner row on 7.
    let tiny = random_plate(3, 3, 12);
    assert_same_bits(
        &run_threads(&tiny, 5, 7),
        &run(&tiny, 5),
        "7 threads, 1 row",
    );
}

#[test]
#[should_panic(expected = "at least one thread")]
fn no_threads_is_refused() {
    let plate = Grid::hot_top(5, 5);
    let mut new = plate.clone();
    step_threads(&plate, &mut new, 0);
}

#[test]
#[should_panic(expected = "shape")]
fn plates_of_two_shapes_are_refused() {
    let plate = Grid::hot_top(5, 5);
    let mut new = Grid::hot_top(6, 5);
    step_threads(&plate, &mut new, 2);
}

#[test]
fn a_run_on_threads_is_the_serial_run() {
    let plate = Grid::hot_top(20, 12);
    for threads in THREADS {
        let grid = run_threads(&plate, 100, threads);
        assert_same_bits(&grid, &run(&plate, 100), &format!("100 steps on {threads}"));
        // The lesson's cell again.
        assert_eq!(grid.get(10, 6), 11.118851293085484);
    }
}

#[test]
fn a_solve_on_threads_stops_where_the_serial_one_does() {
    for (name, plate) in plates() {
        let want = solve(&plate, 1e-4, 2_000);
        for threads in THREADS {
            let have = solve_threads(&plate, 1e-4, 2_000, threads);
            let what = format!("{name} on {threads} threads");
            assert_eq!(have.steps, want.steps, "{what}: the steps");
            assert_eq!(
                have.change.to_bits(),
                want.change.to_bits(),
                "{what}: the residual"
            );
            assert_eq!(have.converged, want.converged, "{what}");
            assert_same_bits(&have.grid, &want.grid, &what);
        }
    }
}

#[test]
fn the_sum_on_threads_keeps_the_serial_grouping() {
    // A plate 3 wide has one inner cell a row. Its rows hold 1, 1e16,
    // −1e16, 1, 1e16, −1e16, 1 and 1. By the rule, row after row from the
    // top: 1 + 1e16 rounds to 1e16, − 1e16 gives 0, and so on, 2 in the
    // end. Grouped as two threads would group them if each added its own
    // four rows and the two partial sums were added after, the same
    // numbers give 1e16 − 1e16 + ... = 3: another answer, and both are
    // "right".
    let rows = [1.0, 1e16, -1e16, 1.0, 1e16, -1e16, 1.0, 1.0];
    let mut grid = Grid::new(rows.len() + 2, 3, 0.0);
    for (k, value) in rows.iter().enumerate() {
        grid.set(k + 1, 1, *value);
    }
    let by_rule = grid.total();
    assert_eq!(by_rule, 2.0);
    let halves = rows[..4].iter().sum::<f64>() + rows[4..].iter().sum::<f64>();
    assert_ne!(halves, by_rule, "the grouping changes this sum");
    for threads in 1..=8 {
        assert_eq!(
            total_threads(&grid, threads).to_bits(),
            by_rule.to_bits(),
            "{threads} threads: the row sums must be added in the order of the rows"
        );
    }
    for seed in 1..=4 {
        let grid = random_plate(29, 31, seed);
        for threads in 1..=8 {
            assert_eq!(
                total_threads(&grid, threads).to_bits(),
                grid.total().to_bits(),
                "a random plate on {threads} threads"
            );
        }
    }
}

#[test]
#[should_panic(expected = "at least one thread")]
fn a_sum_on_no_threads_is_refused() {
    total_threads(&Grid::hot_top(5, 5), 0);
}
