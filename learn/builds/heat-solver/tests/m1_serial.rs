//! Milestone 1: the serial solver.
//!
//! Run with `cargo test --test m1_serial`.
//!
//! The plate, its edges, one Jacobi step by the formula and the order of
//! `src/grid.rs`, the residual, a run of k steps and a run to a
//! tolerance. The values after k steps are stated, worked out by hand on
//! a 5 × 5 plate where every one is exact in binary; the run to a
//! tolerance is checked against a plate whose steady state is known in
//! closed form: a linear gradient from a hot edge to a cold one.

mod common;

use common::{assert_same_bits, plates, random_plate};
use heat_solver::{Edges, Grid, run, solve, step};

/// The inner 3 × 3 cells of a 5 × 5 plate, row by row.
fn inner(grid: &Grid) -> Vec<Vec<f64>> {
    (1..4)
        .map(|i| (1..4).map(|j| grid.get(i, j)).collect())
        .collect()
}

#[test]
fn a_new_plate_holds_one_value_everywhere() {
    let grid = Grid::new(4, 6, 2.5);
    assert_eq!((grid.rows(), grid.cols()), (4, 6));
    assert_eq!(grid.cells(), &[2.5; 24][..]);
}

#[test]
#[should_panic(expected = "at least 3")]
fn a_plate_needs_an_inner_cell() {
    Grid::new(2, 5, 0.0);
}

#[test]
#[should_panic(expected = "at least 3")]
fn a_plate_needs_three_columns_too() {
    Grid::new(5, 2, 0.0);
}

#[test]
fn the_edges_go_where_the_documentation_says() {
    let edges = Edges {
        top: 1.0,
        bottom: 2.0,
        left: 3.0,
        right: 4.0,
    };
    let grid = Grid::plate(4, 5, edges, 9.0);
    #[rustfmt::skip]
    let want = [
        1.0, 1.0, 1.0, 1.0, 1.0,
        3.0, 9.0, 9.0, 9.0, 4.0,
        3.0, 9.0, 9.0, 9.0, 4.0,
        2.0, 2.0, 2.0, 2.0, 2.0,
    ];
    assert_eq!(
        grid.cells(),
        &want[..],
        "top and bottom take the corners, left and right the rows between"
    );
}

#[test]
fn the_lessons_plate_is_hot_on_top() {
    let grid = Grid::hot_top(4, 4);
    #[rustfmt::skip]
    let want = [
        100.0, 100.0, 100.0, 100.0,
        0.0, 50.0, 50.0, 0.0,
        0.0, 50.0, 50.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
    ];
    assert_eq!(grid.cells(), &want[..]);
}

#[test]
fn cells_are_in_row_major_order() {
    let cells: Vec<f64> = (0..12).map(f64::from).collect();
    let mut grid = Grid::from_cells(3, 4, cells);
    assert_eq!(
        grid.get(1, 2),
        6.0,
        "cell (1, 2) of a plate 4 wide is cell 6"
    );
    assert_eq!(grid.row(2), &[8.0, 9.0, 10.0, 11.0]);
    grid.set(2, 3, -1.0);
    assert_eq!(grid.cells()[11], -1.0);
    grid.cells_mut()[0] = 7.0;
    assert_eq!(grid.get(0, 0), 7.0);
}

#[test]
#[should_panic(expected = "cells")]
fn a_plate_of_the_wrong_number_of_cells_is_refused() {
    Grid::from_cells(3, 4, vec![0.0; 11]);
}

#[test]
fn one_step_of_a_five_by_five_plate() {
    let old = Grid::hot_top(5, 5);
    // Whatever `new` holds before, the step sets every cell of it.
    let mut new = Grid::new(5, 5, f64::NAN);
    let change = step(&old, &mut new);
    // (1, 2): 0.25 × (100 + 50 + 50 + 50) = 62.5.
    // (3, 1): 0.25 × (50 + 0 + 0 + 50) = 25.
    assert_eq!(
        inner(&new),
        [[50.0, 62.5, 50.0], [37.5, 50.0, 37.5], [25.0, 37.5, 25.0]]
    );
    assert_eq!(change, 25.0, "the largest change is (3, 1)'s, 50 to 25");
    for j in 0..5 {
        assert_eq!(new.get(0, j), 100.0, "the top edge is copied");
        assert_eq!(new.get(4, j), 0.0, "the bottom edge is copied");
    }
    for i in 1..4 {
        assert_eq!(new.get(i, 0), 0.0, "the left edge is copied");
        assert_eq!(new.get(i, 4), 0.0, "the right edge is copied");
    }
    assert_eq!(old, Grid::hot_top(5, 5), "the old plate is only read");
}

#[test]
fn three_steps_of_a_five_by_five_plate() {
    let mut old = Grid::hot_top(5, 5);
    let mut new = old.clone();
    let want = [
        (
            [[50.0, 62.5, 50.0], [37.5, 50.0, 37.5], [25.0, 37.5, 25.0]],
            25.0,
        ),
        (
            [
                [50.0, 62.5, 50.0],
                [31.25, 43.75, 31.25],
                [18.75, 25.0, 18.75],
            ],
            12.5,
        ),
        (
            [
                [48.4375, 60.9375, 48.4375],
                [28.125, 37.5, 28.125],
                [14.0625, 20.3125, 14.0625],
            ],
            6.25,
        ),
    ];
    for (k, (cells, residual)) in want.iter().enumerate() {
        let change = step(&old, &mut new);
        assert_eq!(&inner(&new), cells, "after step {}", k + 1);
        assert_eq!(change, *residual, "the residual of step {}", k + 1);
        std::mem::swap(&mut old, &mut new);
    }
    assert_same_bits(&run(&Grid::hot_top(5, 5), 3), &old, "run of 3 steps");
}

#[test]
fn the_four_neighbours_are_added_up_down_left_right() {
    // up + down = 1 + 1e16 rounds to 1e16; + left (1) rounds to 1e16
    // again; + right (−1e16) gives 0. Added in any other grouping the
    // same four numbers give 2 or 1: the order is part of the
    // specification, and the later milestones need it.
    let mut grid = Grid::new(3, 3, 0.0);
    grid.set(0, 1, 1.0);
    grid.set(2, 1, 1e16);
    grid.set(1, 0, 1.0);
    grid.set(1, 2, -1e16);
    let mut new = grid.clone();
    step(&grid, &mut new);
    assert_eq!(
        new.get(1, 1),
        0.0,
        "0.25 * (((up + down) + left) + right) of 1, 1e16, 1 and -1e16 is 0"
    );
}

#[test]
#[should_panic(expected = "shape")]
fn a_step_between_plates_of_two_shapes_is_refused() {
    let old = Grid::new(4, 4, 0.0);
    let mut new = Grid::new(4, 5, 0.0);
    step(&old, &mut new);
}

#[test]
fn the_lessons_plate_after_100_steps() {
    // The lesson on halo exchange printed this cell of the same run.
    let grid = run(&Grid::hot_top(20, 12), 100);
    assert_eq!(grid.get(10, 6).to_bits(), 11.118851293085484_f64.to_bits());
}

#[test]
fn a_run_is_its_steps_one_after_another() {
    for (name, plate) in plates() {
        assert_same_bits(&run(&plate, 0), &plate, &format!("{name}, 0 steps"));
        let mut old = plate.clone();
        let mut new = plate.clone();
        for k in 1..=9 {
            step(&old, &mut new);
            std::mem::swap(&mut old, &mut new);
            assert_same_bits(&run(&plate, k), &old, &format!("{name}, {k} steps"));
        }
    }
}

#[test]
fn a_hot_edge_and_a_cold_one_settle_into_a_straight_line() {
    // Left edge 100, right edge 0, top and bottom falling evenly between
    // them: the steady state is u(i, j) = 100 × (10 − j) / 10, a straight
    // line in j, whatever the inside starts at.
    let (rows, cols) = (9, 11);
    let line = |j: usize| 100.0 * (10 - j) as f64 / 10.0;
    let mut grid = Grid::new(rows, cols, 50.0);
    for i in 0..rows {
        grid.set(i, 0, 100.0);
        grid.set(i, cols - 1, 0.0);
    }
    for j in 0..cols {
        grid.set(0, j, line(j));
        grid.set(rows - 1, j, line(j));
    }
    let solved = solve(&grid, 1e-10, 100_000);
    assert!(solved.converged, "it did not converge in 100 000 steps");
    assert!(solved.change < 1e-10);
    for i in 0..rows {
        for j in 0..cols {
            let have = solved.grid.get(i, j);
            assert!(
                (have - line(j)).abs() < 1e-6,
                "cell ({i}, {j}) settled at {have}, the line is at {}",
                line(j)
            );
        }
    }
}

#[test]
fn a_run_to_a_tolerance_stops_at_the_first_step_below_it() {
    let plate = Grid::hot_top(20, 12);
    let solved = solve(&plate, 1e-3, 10_000);
    assert!(solved.converged);
    assert!(solved.change < 1e-3);
    assert_same_bits(
        &solved.grid,
        &run(&plate, solved.steps),
        "the plate after the steps it reports",
    );
    // The step before had not reached the tolerance.
    let before = run(&plate, solved.steps - 1);
    let mut after = before.clone();
    let change = step(&before, &mut after);
    assert_eq!(change.to_bits(), solved.change.to_bits());
    let earlier = run(&plate, solved.steps - 2);
    let mut last_but_one = earlier.clone();
    assert!(
        step(&earlier, &mut last_but_one) >= 1e-3,
        "it went on past the first step below the tolerance"
    );
}

#[test]
fn a_run_that_reaches_its_limit_has_not_converged() {
    let plate = Grid::hot_top(20, 12);
    let solved = solve(&plate, 1e-3, 5);
    assert_eq!(solved.steps, 5);
    assert!(!solved.converged);
    assert!(solved.change >= 1e-3);
    assert_same_bits(&solved.grid, &run(&plate, 5), "5 steps");

    let none = solve(&plate, 1e-3, 0);
    assert_eq!(none.steps, 0);
    assert!(!none.converged);
    assert_eq!(none.change, f64::INFINITY, "no step, no residual");
    assert_same_bits(&none.grid, &plate, "no steps");
}

#[test]
fn a_run_that_reaches_the_tolerance_on_its_last_step_has_converged() {
    let plate = Grid::hot_top(20, 12);
    let steps = solve(&plate, 1e-3, 10_000).steps;
    let solved = solve(&plate, 1e-3, steps);
    assert_eq!(solved.steps, steps);
    assert!(solved.converged);
}

#[test]
fn a_plate_at_rest_converges_in_one_step() {
    let edges = Edges {
        top: 25.0,
        bottom: 25.0,
        left: 25.0,
        right: 25.0,
    };
    let solved = solve(&Grid::plate(6, 6, edges, 25.0), 1e-12, 100);
    assert_eq!((solved.steps, solved.change), (1, 0.0));
    assert!(solved.converged);
}

#[test]
fn the_total_keeps_its_rule() {
    // The 5 × 5 plate after one step: 50 + 62.5 + 50 + 37.5 + 50 + 37.5
    // + 25 + 37.5 + 25.
    let one = run(&Grid::hot_top(5, 5), 1);
    assert_eq!(one.total(), 375.0);

    for seed in 1..=5 {
        let grid = random_plate(17, 23, seed);
        let mut want = 0.0;
        for i in 1..16 {
            let mut row = 0.0;
            for j in 1..22 {
                row += grid.get(i, j);
            }
            want += row;
        }
        assert_eq!(
            grid.total().to_bits(),
            want.to_bits(),
            "each row from the left, then the rows from the top"
        );
    }
}
