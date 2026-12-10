//! Milestone 7: a half-precision exchange with a loss scale, and
//! accumulation. `cargo test --test m7_precision`

mod common;

use common::{bits, fresh_dir, on_ranks, values, within};
use grad_average::half::half;
use grad_average::{
    Algorithm, Config, DataSet, Rank, State, Trainer, Transport, Wire, all_reduce, exchange,
    fingerprint, in_memory, largest_difference, load, train_resumable, update_scale,
};

/// Every rank exchanges `grads(rank)`: what each ends with and whether it
/// found the sum finite, with its counters' sent bytes.
fn exchanged(
    p: usize,
    algorithm: Algorithm,
    wire: Wire,
    scale: f32,
    grads: fn(usize) -> Vec<f32>,
) -> Vec<(Vec<f32>, bool, u64)> {
    within("an exchange", move || {
        on_ranks(in_memory(p), move |mut t| {
            let mut g = grads(t.rank());
            let finite = exchange(&mut t, &mut g, algorithm, wire, scale).expect("the exchange");
            (g, finite, t.counters().sent_bytes)
        })
    })
}

/// Gradients from 10⁻³ down to 2 × 10⁻⁸, the same on every rank.
fn small(_: usize) -> Vec<f32> {
    vec![1e-3, 1e-5, 1e-7, 2e-8]
}

#[test]
fn without_a_scale_small_gradients_vanish_in_half_precision() {
    let out = exchanged(2, Algorithm::OneRank, Wire::Half, 1.0, small);
    for (g, finite, _) in &out {
        assert!(*finite);
        // Each rank's value rounded to half, the two added, the sum rounded.
        let want: Vec<f32> = small(0).iter().map(|&x| half(half(x) + half(x))).collect();
        assert_eq!(bits(g), bits(&want));
        assert_eq!(g[3], 0.0, "2 × 10⁻⁸ is below half of 2⁻²⁴: zero");
        assert!(
            (g[2] / 2e-7 - 1.0).abs() > 0.1,
            "10⁻⁷ is a subnormal, far off"
        );
    }
}

#[test]
fn a_scale_applied_before_the_conversion_rescues_them() {
    let s = 65_536.0_f32;
    let out = exchanged(2, Algorithm::OneRank, Wire::Half, s, small);
    for (g, finite, bytes) in &out {
        assert!(*finite);
        let want: Vec<f32> = small(0)
            .iter()
            .map(|&x| half(half(x * s) + half(x * s)) / s)
            .collect();
        assert_eq!(
            bits(g),
            bits(&want),
            "×S in f32, rounded to half, summed, ÷S in f32"
        );
        for (got, x) in g.iter().zip(small(0)) {
            assert!(
                (got / (2.0 * x) - 1.0).abs() < 1e-3,
                "{x}: {got} is the sum within 0.1%"
            );
        }
        assert_eq!(*bytes, 8, "4 values of 2 bytes, sent once");
    }
}

#[test]
fn a_scale_of_one_in_f32_is_exactly_the_all_reduce() {
    for algorithm in [Algorithm::Ring, Algorithm::Tree] {
        let ex = exchanged(3, algorithm, Wire::F32, 1.0, |r| values(9, r, 50));
        let plain = within("an all-reduce", move || {
            on_ranks(in_memory(3), move |mut t| {
                let mut v = values(9, t.rank(), 50);
                all_reduce(&mut t, &mut v, algorithm, Wire::F32).unwrap();
                v
            })
        });
        for r in 0..3 {
            assert_eq!(bits(&ex[r].0), bits(&plain[r]), "{algorithm:?}, rank {r}");
        }
    }
}

#[test]
fn half_precision_sends_half_the_bytes_and_every_rank_the_same_bits() {
    for algorithm in [Algorithm::Ring, Algorithm::Tree, Algorithm::OneRank] {
        // Values up to 2¹⁰ times a scale of 8: every partial sum stays
        // under 65 504.
        let half_out = exchanged(4, algorithm, Wire::Half, 8.0, |r| values(3, r, 400));
        let full = exchanged(4, algorithm, Wire::F32, 8.0, |r| values(3, r, 400));
        // Each of at most 4 roundings is off by at most 2⁻¹¹ of a partial
        // sum, which is at most the sum of the magnitudes.
        let bound: Vec<f32> = (0..400)
            .map(|i| (0..4).map(|r| values(3, r, 400)[i].abs()).sum::<f32>() * 2f32.powi(-9))
            .collect();
        for r in 0..4 {
            assert_eq!(
                bits(&half_out[r].0),
                bits(&half_out[0].0),
                "{algorithm:?}: rank {r} holds rank 0's bits"
            );
            assert_eq!(
                half_out[r].2 * 2,
                full[r].2,
                "{algorithm:?}, rank {r}: 2 bytes a value, not 4"
            );
            for (i, limit) in bound.iter().enumerate() {
                let off = (half_out[r].0[i] - full[r].0[i]).abs();
                assert!(
                    off <= *limit,
                    "{algorithm:?}, value {i}: half is {off} from the sum"
                );
            }
        }
    }
}

#[test]
fn an_overflow_anywhere_is_seen_by_every_rank() {
    // Only rank 1's gradient overflows when scaled: 2 × 65 536 > 65 504.
    let out = exchanged(3, Algorithm::Ring, Wire::Half, 65_536.0, |r| {
        vec![1e-4, if r == 1 { 2.0 } else { 1e-3 }, 1e-5]
    });
    for (r, (_, finite, _)) in out.iter().enumerate() {
        assert!(!finite, "rank {r} must see the infinity");
    }
    // +2 on rank 0 and −2 on rank 2 become +inf and −inf in half, and
    // their sum is NaN, not an infinity: a check for infinities alone
    // misses it, though "not finite" covers both.
    let out = exchanged(3, Algorithm::Ring, Wire::Half, 65_536.0, |r| {
        vec![1e-4, [2.0, 1e-3, -2.0][r], 1e-5]
    });
    for (r, (g, finite, _)) in out.iter().enumerate() {
        assert!(g[1].is_nan(), "rank {r}: +inf + −inf is NaN, left as it is");
        assert!(!finite, "rank {r} must see the NaN");
    }
}

#[test]
fn the_scale_follows_gradscalers_rule() {
    let mut s = State::new(&Config {
        scale: 8.0,
        ..Config::DEFAULT
    });
    for _ in 0..2 {
        update_scale(&mut s, false, 3);
    }
    assert_eq!((s.scale, s.good_steps), (8.0, 2));
    update_scale(&mut s, false, 3);
    assert_eq!(
        (s.scale, s.good_steps),
        (16.0, 0),
        "the third good step in a row doubles it"
    );
    update_scale(&mut s, false, 3);
    update_scale(&mut s, true, 3);
    assert_eq!(
        (s.scale, s.good_steps),
        (8.0, 0),
        "an infinity halves it and starts the count again"
    );
    update_scale(&mut s, true, 0);
    update_scale(&mut s, false, 0);
    assert_eq!(
        (s.scale, s.good_steps),
        (8.0, 0),
        "an interval of 0: a fixed scale"
    );
    s.scale = f32::MAX;
    update_scale(&mut s, false, 1);
    assert_eq!(
        (s.scale, s.good_steps),
        (f32::MAX, 0),
        "never grown to infinity"
    );
}

fn run_ranks(
    p: usize,
    tickets: usize,
    config: Config,
    steps: usize,
) -> Vec<(State, Vec<f32>, u64, u64)> {
    within("ranks", move || {
        on_ranks(in_memory(p), move |t| {
            let data = DataSet::new(tickets);
            let mut rank = Rank::new(t, tickets, config, State::new(&config));
            let losses: Vec<f32> = (0..steps).map(|_| rank.step(&data).unwrap()).collect();
            let c = rank.transport.counters();
            (rank.state, losses, c.sent_messages, c.sent_bytes)
        })
    })
}

#[test]
fn a_step_with_an_infinity_changes_no_weight_and_halves_the_scale() {
    // A scale of 2³⁰ overflows every half: the steps are skipped, the
    // scale halves each time, and the data moves on.
    let c = Config {
        half: true,
        scale: 1_073_741_824.0,
        growth_interval: 1000,
        batch: 8,
        ..Config::DEFAULT
    };
    let out = run_ranks(2, 64, c, 3);
    let start = State::new(&c);
    for (state, _, _, _) in &out {
        assert_eq!(
            bits(&state.params),
            bits(&start.params),
            "no update from an infinite gradient"
        );
        assert_eq!(
            bits(&state.velocity),
            bits(&start.velocity),
            "nor any momentum"
        );
        assert_eq!(
            (state.scale, state.step, state.next),
            (134_217_728.0, 3, 3),
            "2³⁰ halved three times"
        );
    }
}

#[test]
fn a_skipped_step_keeps_the_weights_and_the_momentum_as_they_were() {
    // A scale that doubles after every good step overflows within a few
    // steps, and then on every other step.
    let c = Config {
        half: true,
        scale: 1.0,
        growth_interval: 1,
        batch: 8,
        ..Config::DEFAULT
    };
    let skipped = within("ranks", move || {
        on_ranks(in_memory(2), move |t| {
            let data = DataSet::new(64);
            let mut rank = Rank::new(t, 64, c, State::new(&c));
            let mut skipped = 0;
            for _ in 0..40 {
                let before = rank.state.clone();
                rank.step(&data).unwrap();
                let after = &rank.state;
                if after.scale < before.scale {
                    skipped += 1;
                    assert_eq!(
                        bits(&after.params),
                        bits(&before.params),
                        "a skipped step moves no weight"
                    );
                    assert_eq!(
                        bits(&after.velocity),
                        bits(&before.velocity),
                        "nor the momentum"
                    );
                    assert!(
                        before.velocity.iter().any(|&v| v != 0.0),
                        "there was momentum to keep"
                    );
                } else {
                    assert_ne!(after.params, before.params, "a good step moves the weights");
                }
                assert_eq!(
                    after.step,
                    before.step + 1,
                    "every step counts, skipped or not"
                );
            }
            skipped
        })
    });
    assert!(
        skipped.iter().all(|&k| k >= 5 && k == skipped[0]),
        "{skipped:?} steps skipped"
    );
}

#[test]
fn ranks_train_in_half_precision_and_agree() {
    let c = Config {
        half: true,
        scale: 64.0,
        growth_interval: 5,
        batch: 8,
        algorithm: Algorithm::Ring,
        ..Config::DEFAULT
    };
    let out = run_ranks(3, 192, c, 24);
    let full = run_ranks(
        3,
        192,
        Config {
            half: false,
            scale: 1.0,
            growth_interval: 0,
            ..c
        },
        24,
    );
    for (r, (state, _, _, bytes)) in out.iter().enumerate() {
        assert_eq!(state, &out[0].0, "rank {r}");
        assert_eq!(bytes * 2, full[r].3, "half the bytes of f32");
    }
    assert!(largest_difference(&out[0].0.params, &full[0].0.params) < 1e-2);
    assert_eq!(
        out[0].0.scale,
        64.0 * 16.0,
        "24 good steps double 64 four times"
    );
    let losses = &out[0].1;
    assert!(
        losses[16..].iter().sum::<f32>() < losses[..8].iter().sum::<f32>(),
        "the loss falls"
    );
}

#[test]
fn accumulating_k_micro_batches_is_one_batch_k_times_larger() {
    // 160 tickets: 5 batches of 32 an epoch, or 20 of 8.
    let data = DataSet::new(160);
    let mut big = Trainer::new(Config {
        batch: 32,
        ..Config::DEFAULT
    });
    let mut micro = Trainer::new(Config {
        batch: 8,
        accumulate: 4,
        ..Config::DEFAULT
    });
    for step in 0..12 {
        let want = big.step(&data);
        let loss = micro.step(&data);
        assert_eq!(
            loss.to_bits(),
            want.to_bits(),
            "the loss of step {step}: the mean over all 32"
        );
        assert_eq!(
            fingerprint(&micro.state.params),
            fingerprint(&big.state.params),
            "step {step}: 4 micro-batches of 8, summed and divided by 32"
        );
    }
    assert_eq!(
        micro.state.step, 12,
        "a step is an optimiser step, not a micro-batch"
    );
    assert_eq!((micro.state.epoch, micro.state.next), (2, 8));
}

#[test]
fn ranks_accumulate_and_exchange_once_a_step() {
    let c = Config {
        batch: 4,
        accumulate: 3,
        algorithm: Algorithm::OneRank,
        ..Config::DEFAULT
    };
    let out = run_ranks(2, 96, c, 5);
    for (state, _, messages, bytes) in &out {
        assert_eq!(*messages, 5, "one exchange a step, not one a micro-batch");
        assert_eq!(*bytes, 5 * 37_408, "one gradient a step");
        assert_eq!(state.step, 5);
    }
    // Two ranks of 3 micro-batches of 4: one process taking 3 batches of 8
    // a step, in 2 parts.
    let data = DataSet::new(96);
    let mut one = Trainer::new(Config {
        batch: 8,
        accumulate: 3,
        parts: 2,
        ..c
    });
    one.run(&data, 5);
    assert_eq!(
        fingerprint(&out[1].0.params),
        fingerprint(&one.state.params)
    );
}

#[test]
fn the_scale_is_saved_and_a_half_precision_run_resumes_exactly() {
    let c = Config {
        half: true,
        scale: 16.0,
        growth_interval: 3,
        batch: 8,
        ..Config::DEFAULT
    };
    let run = |dir: std::path::PathBuf, stop: Option<u64>| {
        within("a resumable run", move || {
            train_resumable(in_memory(2), &DataSet::new(128), c, &dir, 2, 12, stop).unwrap()
        })
    };
    let whole = run(fresh_dir("half-whole"), None);
    assert_eq!(
        whole[0].state.scale, 256.0,
        "16 doubled after every 3 good steps"
    );
    // Doubled after steps 3, 6, 9 and 12; saved every 2 steps. The save at
    // step 4 holds 1 good step and the one at 8 holds 2: a resume that
    // starts the count again doubles late and ends elsewhere.
    for (stop, want) in [(5, (4, 32.0, 1)), (7, (6, 64.0, 0)), (9, (8, 64.0, 2))] {
        let dir = fresh_dir("half");
        run(dir.clone(), Some(stop));
        let saved = load(&dir).unwrap().unwrap();
        assert_eq!(
            (saved.step, saved.scale, saved.good_steps),
            want,
            "stopped after step {stop}: the scaler's state is saved"
        );
        let resumed = run(dir, None);
        for r in 0..2 {
            assert_eq!(
                resumed[r].state, whole[r].state,
                "rank {r}, stopped after step {stop} and resumed from step {}",
                want.0
            );
        }
    }
}

const PROGRAM: &str = env!("CARGO_BIN_EXE_grad-average");

/// Runs the program with `args`, which must succeed, and answers what it
/// printed.
fn program(args: &[&str]) -> String {
    let out = std::process::Command::new(PROGRAM)
        .args(args)
        .output()
        .expect("the program runs");
    assert!(
        out.status.success(),
        "grad-average {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn every_command_of_the_program_takes_its_documented_flags() {
    // Every subcommand with every flag the comment at the top of
    // src/main.rs gives it, at values small enough for a few seconds.
    let dir = fresh_dir("program");
    let dir = dir.to_str().expect("a folder name").to_owned();
    within("the program", move || {
        let train = [
            "train",
            "--ranks",
            "2",
            "--tickets",
            "64",
            "--batch",
            "4",
            "--steps",
            "6",
            "--lr",
            "0.05",
            "--seed",
            "1",
            "--algorithm",
            "tree",
            "--transport",
            "tcp",
            "--accumulate",
            "2",
            "--half",
            "--scale",
            "256",
            "--growth",
            "2",
            "--checkpoint",
            &dir,
            "--every",
            "2",
            "--stop-after",
            "3",
        ];
        let first = program(&train);
        assert!(first.contains("step 3: rank 0's loss"), "{first}");
        let resumed = program(&train[..train.len() - 2]);
        assert!(resumed.contains("resumed at step 2"), "{resumed}");
        let whole = program(&[
            "train",
            "--ranks",
            "2",
            "--tickets",
            "64",
            "--batch",
            "4",
            "--steps",
            "6",
            "--seed",
            "1",
            "--algorithm",
            "tree",
            "--accumulate",
            "2",
            "--half",
            "--scale",
            "256",
            "--growth",
            "2",
        ]);
        let weights = |out: &str| -> Vec<String> {
            out.lines()
                .filter(|l| l.starts_with("rank "))
                .map(|l| l.split(',').next().unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            weights(&resumed),
            weights(&whole),
            "resumed:\n{resumed}\nwhole:\n{whole}"
        );
        assert_eq!(weights(&whole).len(), 2);
        let one = program(&[
            "train",
            "--steps",
            "2",
            "--algorithm",
            "one",
            "--transport",
            "memory",
        ]);
        assert!(one.contains("4096 tickets, 1 rank of batch 32"), "{one}");
        let bytes = program(&["bytes", "--ranks", "2,3", "--floats", "12"]);
        assert_eq!(
            bytes.lines().count(),
            2 + 6 + 1,
            "two headers, 3 algorithms × 2, the formulas:\n{bytes}"
        );
        assert!(bytes.lines().all(|l| !l.ends_with("false")), "{bytes}");
        let link = program(&[
            "link",
            "--ranks",
            "2",
            "--tickets",
            "64",
            "--batch",
            "8",
            "--steps",
            "3",
            "--delay-per-mb",
            "0,1",
        ]);
        assert_eq!(
            link.lines().filter(|l| l.starts_with("delay ")).count(),
            2,
            "{link}"
        );
        let tickets = program(&["tickets", "--tickets", "16"]);
        assert!(tickets.starts_with("16 tickets in 8 classes"), "{tickets}");
    });
}
