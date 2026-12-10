//! Milestone 3: who owns what.
//!
//! Run with `cargo test --test m3_decomposition`, and the stretch, blocks,
//! with `cargo test --test m3_decomposition -- --ignored`.
//!
//! Pure functions, tried on every N up to 40 and every P up to 12,
//! including more ranks than rows: the remainder rule of the lesson on
//! halo exchange, the owner of a row, a rank's strip and its neighbours.

use heat_solver::{Strip, block, dims, owner, split, strip};

#[test]
fn the_lessons_remainder() {
    // 1 000 = 6 × 166 + 4: ranks 0 to 3 get 167 rows, 4 and 5 get 166,
    // and rank 4 starts at 4 × 166 + min(4, 4) = 668.
    let sizes: Vec<usize> = (0..6).map(|r| split(1_000, 6, r).len()).collect();
    assert_eq!(sizes, [167, 167, 167, 167, 166, 166]);
    assert_eq!(split(1_000, 6, 4), 668..834);
    assert_eq!(split(1_000, 6, 5), 834..1_000);
    // And the schedule(static) example: 10 among 4 is 3, 3, 2, 2.
    let ten: Vec<usize> = (0..4).map(|r| split(10, 4, r).len()).collect();
    assert_eq!(ten, [3, 3, 2, 2]);
}

#[test]
fn the_shares_cover_everything_once_in_rank_order() {
    for n in 0..=40 {
        for p in 1..=12 {
            let mut next = 0;
            for r in 0..p {
                let share = split(n, p, r);
                let what = format!("{n} among {p}, rank {r}");
                assert_eq!(share.start, next, "{what}: starts where the last ended");
                assert!(
                    share.len() == n / p + usize::from(r < n % p),
                    "{what}: the first n mod p ranks get one more, got {share:?}"
                );
                next = share.end;
            }
            assert_eq!(next, n, "{n} among {p}: everything is owned");
        }
    }
}

#[test]
fn more_ranks_than_rows_leaves_the_last_ranks_empty() {
    for r in 0..3 {
        assert_eq!(split(3, 5, r), r..r + 1);
    }
    assert!(split(3, 5, 3).is_empty() && split(3, 5, 4).is_empty());
    assert_eq!(split(3, 5, 4).start, 3, "an empty share starts at n");
    assert!(split(0, 4, 2).is_empty());
}

#[test]
#[should_panic(expected = "rank")]
fn no_ranks_is_refused() {
    split(10, 0, 0);
}

#[test]
#[should_panic(expected = "rank")]
fn a_rank_past_the_last_is_refused() {
    split(10, 4, 4);
}

#[test]
fn the_owner_of_every_row() {
    for n in 1..=40 {
        for p in 1..=12 {
            for i in 0..n {
                let r = owner(n, p, i);
                assert!(
                    split(n, p, r).contains(&i),
                    "{i} of {n} among {p}: rank {r} owns {:?}",
                    split(n, p, r)
                );
            }
        }
    }
    assert_eq!(owner(1_000, 6, 667), 3);
    assert_eq!(owner(1_000, 6, 668), 4);
}

#[test]
#[should_panic(expected = "owns")]
fn nobody_owns_a_row_past_the_end() {
    owner(10, 3, 10);
}

#[test]
fn the_lessons_plate_in_four_strips() {
    // 20 rows, 18 of them inner: 5, 5, 4 and 4, the lesson's run.
    let strips: Vec<Strip> = (0..4).map(|r| strip(20, 4, r)).collect();
    let rows: Vec<_> = strips.iter().map(|s| s.rows.clone()).collect();
    assert_eq!(rows, [1..6, 6..11, 11..15, 15..19]);
    let neighbours: Vec<_> = strips.iter().map(|s| (s.up, s.down)).collect();
    assert_eq!(
        neighbours,
        [
            (None, Some(1)),
            (Some(0), Some(2)),
            (Some(1), Some(3)),
            (Some(2), None)
        ]
    );
    assert_eq!(strips[1].rank, 1);
    assert_eq!(strips[1].ranks, 4);
    assert_eq!(strips[1].len(), 5);
    assert_eq!(
        strips[1].local_rows(),
        7,
        "5 rows and a halo row on each side"
    );
    assert_eq!(strips[1].cells_sent(12), 24, "a row of 12 up and one down");
    assert_eq!(
        strips[0].cells_sent(12),
        12,
        "the top strip sends only down"
    );
}

#[test]
fn one_rank_owns_the_whole_plate() {
    let s = strip(7, 1, 0);
    assert_eq!(s.rows, 1..6);
    assert_eq!((s.up, s.down), (None, None));
    assert_eq!(s.cells_sent(9), 0);
}

#[test]
fn every_strip_of_every_plate() {
    for plate_rows in 3..=42 {
        let inner = plate_rows - 2;
        for p in 1..=12 {
            let mut next = 1;
            for r in 0..p {
                let s = strip(plate_rows, p, r);
                let what = format!("{plate_rows} rows on {p}, rank {r}");
                assert_eq!((s.rank, s.ranks), (r, p), "{what}");
                assert_eq!(s.rows.start, next, "{what}: starts where the last ended");
                assert_eq!(s.len(), split(inner, p, r).len(), "{what}");
                next = s.rows.end;
                if s.is_empty() {
                    assert_eq!((s.up, s.down), (None, None), "{what}: owns nothing");
                    assert_eq!(s.local_rows(), 0, "{what}");
                    continue;
                }
                assert_eq!(s.local_rows(), s.len() + 2, "{what}");
                assert_eq!(s.up, r.checked_sub(1), "{what}: the rank above");
                let below = r + 1 < p && !split(inner, p, r + 1).is_empty();
                assert_eq!(s.down, below.then_some(r + 1), "{what}: the rank below");
                // Neighbours agree with each other.
                if let Some(d) = s.down {
                    let other = strip(plate_rows, p, d);
                    assert_eq!(other.up, Some(r), "{what}");
                    assert_eq!(other.rows.start, s.rows.end, "{what}: touching");
                }
            }
            assert_eq!(
                next,
                plate_rows - 1,
                "{plate_rows} rows on {p}: all inner rows"
            );
        }
    }
}

#[test]
fn three_inner_rows_on_five_ranks() {
    let strips: Vec<Strip> = (0..5).map(|r| strip(5, 5, r)).collect();
    assert_eq!(strips[2].rows, 3..4);
    assert_eq!((strips[2].up, strips[2].down), (Some(1), None));
    assert!(strips[3].is_empty() && strips[4].is_empty());
    assert_eq!((strips[3].up, strips[3].down), (None, None));
}

// The stretch: blocks. Not needed by the solver, which cuts strips; run
// them with `-- --ignored` once the strips pass.

#[test]
#[ignore = "the stretch: run with -- --ignored"]
fn the_grid_of_ranks_is_mpi_dims_creates() {
    // The MPI standard's own examples: 6 is 3 × 2 and 7 is 7 × 1.
    assert_eq!(dims(6), (3, 2));
    assert_eq!(dims(7), (7, 1));
    assert_eq!(dims(1), (1, 1));
    assert_eq!(dims(4), (2, 2));
    assert_eq!(dims(9), (3, 3));
    assert_eq!(dims(12), (4, 3));
    assert_eq!(dims(16), (4, 4));
    assert_eq!(dims(64), (8, 8));
    for p in 1..=200 {
        let (pr, pc) = dims(p);
        assert_eq!(pr * pc, p, "{p}");
        assert!(pr >= pc, "{p}: the larger first");
        // As square as p allows: pc is the largest divisor of p whose
        // square is at most p.
        let best = (1..=p).filter(|d| p.is_multiple_of(*d) && d * d <= p).max();
        assert_eq!(Some(pc), best, "{p}: not as square as it can be");
    }
}

#[test]
#[ignore = "the stretch: run with -- --ignored"]
fn the_lessons_block_with_four_neighbours() {
    // A 12 × 12 plate with 10 × 10 inner cells, on 9 ranks in a 3 × 3
    // grid: rank 4 is in the middle, owns rows and columns 5 to 7, and
    // has a neighbour on every side.
    let b = block(12, 12, 9, 4);
    assert_eq!(b.coords, (1, 1));
    assert_eq!((b.rows.clone(), b.cols.clone()), (5..8, 5..8));
    assert_eq!(
        (b.up, b.down, b.left, b.right),
        (Some(1), Some(7), Some(3), Some(5))
    );
    let corner = block(12, 12, 9, 0);
    assert_eq!((corner.rows.clone(), corner.cols.clone()), (1..5, 1..5));
    assert_eq!(
        (corner.up, corner.down, corner.left, corner.right),
        (None, Some(3), None, Some(1))
    );
}

#[test]
#[ignore = "the stretch: run with -- --ignored"]
fn the_blocks_cover_every_inner_cell_once() {
    for (rows, cols) in [(3, 3), (5, 9), (12, 12), (14, 7), (23, 31)] {
        for p in 1..=12 {
            let mut owners = vec![usize::MAX; rows * cols];
            let (pr, pc) = dims(p);
            for r in 0..p {
                let b = block(rows, cols, p, r);
                let what = format!("{rows} × {cols} on {p}, rank {r}");
                assert_eq!(
                    b.coords,
                    (r / pc, r % pc),
                    "{what}: numbered along the rows"
                );
                for i in b.rows.clone() {
                    for j in b.cols.clone() {
                        assert_eq!(owners[i * cols + j], usize::MAX, "{what}: ({i}, {j}) twice");
                        owners[i * cols + j] = r;
                    }
                }
                let empty = b.rows.is_empty() || b.cols.is_empty();
                for (side, n) in [
                    ("up", b.up),
                    ("down", b.down),
                    ("left", b.left),
                    ("right", b.right),
                ] {
                    let Some(n) = n else { continue };
                    assert!(!empty, "{what}: owns nothing but has a neighbour {side}");
                    let other = block(rows, cols, p, n);
                    assert!(
                        !other.rows.is_empty() && !other.cols.is_empty(),
                        "{what}: its neighbour {side} owns nothing"
                    );
                    let back = match side {
                        "up" => other.down,
                        "down" => other.up,
                        "left" => other.right,
                        _ => other.left,
                    };
                    assert_eq!(back, Some(r), "{what}: {side} and back");
                }
                let (gi, gj) = b.coords;
                if !empty {
                    assert_eq!(b.up.is_some(), gi > 0, "{what}: up");
                    assert_eq!(b.left.is_some(), gj > 0, "{what}: left");
                }
                assert!(gi < pr);
            }
            for i in 1..rows - 1 {
                for j in 1..cols - 1 {
                    assert_ne!(owners[i * cols + j], usize::MAX, "({i}, {j}) has no owner");
                }
            }
        }
    }
}
