//! Milestone 5: halo exchange and the distributed solver.
//!
//! Run with `cargo test --test m5_halo`.
//!
//! A rank's array with its halos as it starts, the halos after one
//! exchange, and then the whole solver: the gathered plate after k steps
//! equal to the serial one to the bit, on 1 to 8 ranks, more ranks than
//! rows included, over channels and over TCP. On the blocking transport
//! an exchange in which every rank sends first never finishes: those
//! tests stop waiting after a generous limit and say so.

mod common;

use common::{LIMIT, assert_same_bits, on_ranks, plates, random_plate, within};
use heat_solver::{Comm, Grid, Mode, Rank, TcpTransport, run, run_ranks, step, world};

/// The rank solver on the blocking transport, with the time limit.
fn blocking_run(plate: &Grid, ranks: usize, steps: usize) -> Grid {
    let copy = plate.clone();
    within(LIMIT, move || {
        run_ranks(world(ranks, Mode::Blocking), &copy, steps)
    })
    .unwrap_or_else(|| {
        panic!(
            "{ranks} ranks did not finish {steps} steps in {} s on the blocking transport: \
                 the exchange hangs. If every rank sends before it receives, every rank waits \
                 in a send; see the lesson on deadlock for orders that cannot hang",
            LIMIT.as_secs()
        )
    })
    .unwrap()
}

/// The rank solver on the buffered transport, with the time limit: it
/// cannot deadlock there, but a receive for a message nobody sends waits
/// for ever.
fn buffered_run(plate: &Grid, ranks: usize, steps: usize) -> Grid {
    let copy = plate.clone();
    within(LIMIT, move || {
        run_ranks(world(ranks, Mode::Buffered), &copy, steps)
    })
    .unwrap_or_else(|| {
        panic!("{ranks} ranks did not finish {steps} steps on the buffered transport: a receive waits for a message that is never sent")
    })
    .unwrap()
}

#[test]
fn a_rank_starts_with_its_rows_and_fresh_halos() {
    // One thread makes all four ranks, one after another: a `Rank::new`
    // that waits for a message fails here after the time limit.
    let made = within(LIMIT, || {
        let plate = random_plate(20, 12, 5);
        let ranks: Vec<Rank<_>> = world(4, Mode::Buffered)
            .into_iter()
            .map(|t| Rank::new(Comm::new(t), &plate))
            .collect();
        // Rows 5, 5, 4 and 4: rank 1 owns plate rows 6 to 10.
        let one = &ranks[1];
        assert_eq!(one.strip().rows, 6..11);
        assert_eq!(one.local().len(), 7 * 12);
        assert_eq!(one.owned(), &plate.cells()[6 * 12..11 * 12]);
        assert_eq!(&one.local()[12..6 * 12], one.owned());
        assert!(
            one.local()[..12]
                .iter()
                .chain(&one.local()[6 * 12..])
                .all(|&x| x == 0.0),
            "the halos another rank fills start at 0.0"
        );
        // On an edge, the halo is the plate's edge row.
        assert_eq!(&ranks[0].local()[..12], plate.row(0), "rank 0's halo above");
        assert!(ranks[0].local()[6 * 12..].iter().all(|&x| x == 0.0));
        assert_eq!(
            &ranks[3].local()[5 * 12..],
            plate.row(19),
            "rank 3's halo below"
        );
    });
    assert!(
        made.is_some(),
        "making four ranks on one thread did not finish: `Rank::new` only sets up the rank's \
         array and sends and receives nothing"
    );
}

#[test]
fn one_exchange_fills_every_halo() {
    let plate = random_plate(15, 9, 6);
    let p = 4;
    let copy = plate.clone();
    let locals = on_ranks(world(p, Mode::Buffered), LIMIT, move |t| {
        let mut rank = Rank::new(Comm::new(t), &copy);
        rank.exchange().unwrap();
        (rank.strip().rows.clone(), rank.local().to_vec())
    })
    .expect("one exchange on the buffered transport did not finish");
    for (r, (rows, local)) in locals.iter().enumerate() {
        let cols = plate.cols();
        let want = &plate.cells()[(rows.start - 1) * cols..(rows.end + 1) * cols];
        assert_eq!(
            local.as_slice(),
            want,
            "rank {r}: after one exchange its array is plate rows {} to {}",
            rows.start - 1,
            rows.end
        );
    }
}

#[test]
fn the_gathered_plate_is_the_serial_plate_after_every_step() {
    for (name, plate) in plates() {
        for p in [1, 2, 3, 4, 5, 8] {
            for steps in [0, 1, 2, 7] {
                let have = buffered_run(&plate, p, steps);
                let what = format!("{name} on {p} ranks, {steps} steps");
                assert_same_bits(&have, &run(&plate, steps), &what);
            }
        }
    }
}

#[test]
fn the_lessons_run_on_two_and_four_ranks() {
    let plate = Grid::hot_top(20, 12);
    let serial = run(&plate, 100);
    for p in [2, 4] {
        let have = buffered_run(&plate, p, 100);
        assert_same_bits(&have, &serial, &format!("100 steps on {p} ranks"));
        assert_eq!(have.get(10, 6), 11.118851293085484);
    }
}

#[test]
fn more_ranks_than_rows() {
    // 3 inner rows on 5 and on 8 ranks: the last ranks own nothing, do
    // nothing, and still finish.
    let plate = random_plate(5, 6, 7);
    for p in [5, 8] {
        let have = blocking_run(&plate, p, 6);
        assert_same_bits(&have, &run(&plate, 6), &format!("3 rows on {p} ranks"));
    }
}

#[test]
fn the_exchange_completes_on_the_blocking_transport() {
    let plate = Grid::hot_top(20, 12);
    for p in [2, 3, 4, 8] {
        let have = blocking_run(&plate, p, 25);
        assert_same_bits(&have, &run(&plate, 25), &format!("{p} blocking ranks"));
    }
}

#[test]
fn each_ranks_residual_is_its_own_cells_largest_change() {
    let plate = random_plate(17, 8, 8);
    let p = 3;
    let copy = plate.clone();
    let per_rank = on_ranks(world(p, Mode::Blocking), LIMIT, move |t| {
        let mut rank = Rank::new(Comm::new(t), &copy);
        let changes: Vec<f64> = (0..6).map(|_| rank.step().unwrap()).collect();
        rank.gather().unwrap();
        (rank.strip().rows.clone(), changes)
    })
    .expect("6 steps on 3 blocking ranks did not finish");
    let (mut old, mut new) = (plate.clone(), plate.clone());
    for k in 0..6 {
        let serial = step(&old, &mut new);
        for (r, (rows, changes)) in per_rank.iter().enumerate() {
            let mut want: f64 = 0.0;
            for i in rows.clone() {
                for j in 1..plate.cols() - 1 {
                    want = want.max((new.get(i, j) - old.get(i, j)).abs());
                }
            }
            assert_eq!(changes[k], want, "rank {r}, step {}", k + 1);
        }
        let largest = per_rank.iter().map(|(_, c)| c[k]).fold(0.0, f64::max);
        assert_eq!(
            largest, serial,
            "the largest of the ranks' residuals is the plate's"
        );
        std::mem::swap(&mut old, &mut new);
    }
}

#[test]
fn only_rank_0_gathers_and_the_world_is_left_tidy() {
    let plate = random_plate(11, 7, 9);
    let copy = plate.clone();
    let results = on_ranks(world(3, Mode::Buffered), LIMIT, move |t| {
        let mut rank = Rank::new(Comm::new(t), &copy);
        rank.step().unwrap();
        let gathered = rank.gather().unwrap();
        let comm = rank.into_comm();
        (gathered, comm.pending())
    })
    .expect("a step and a gather did not finish");
    assert_same_bits(
        results[0].0.as_ref().unwrap(),
        &run(&plate, 1),
        "rank 0's plate",
    );
    assert!(
        results[1].0.is_none() && results[2].0.is_none(),
        "only rank 0 gathers"
    );
    for (r, (_, pending)) in results.iter().enumerate() {
        assert_eq!(*pending, 0, "rank {r} has messages left over");
    }
}

#[test]
fn the_solver_over_tcp() {
    let plate = Grid::hot_top(20, 12);
    let copy = plate.clone();
    let have = within(LIMIT, move || {
        run_ranks(TcpTransport::world(4).unwrap(), &copy, 30)
    })
    .expect("4 ranks over TCP did not finish 30 steps")
    .unwrap();
    assert_same_bits(&have, &run(&plate, 30), "4 ranks over TCP");
}
