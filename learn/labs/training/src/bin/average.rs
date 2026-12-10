//! `average [--ranks 4] [--batch 64] [--steps 10] [--seed 7]
//!          [--shards 128,64,32,32] [--weighted]`
//!
//! One process trains on batches of ranks × batch tickets. Beside it, RANKS
//! ranks (threads of this process, joined by TCP on 127.0.0.1) each take
//! their share of the same batch, compute the mean gradient of their share,
//! and all-reduce it with the ring; every rank then takes the same SGD step
//! on its own copy of the weights. Equal shares are strided, as PyTorch's
//! DistributedSampler strides them. `--shards` cuts the batch into
//! consecutive pieces of the sizes given instead; then each rank's mean
//! counts 1/RANKS in the sum, or its share of the batch with `--weighted`.

use std::thread;
use training_lab::*;

const TICKETS: usize = 4096;
const LR: f32 = 0.5;

fn main() {
    let args = Args::read();
    let seed: u64 = args.get("seed", 7);
    let steps: usize = args.get("steps", 10);
    let weighted = args.has("weighted");
    let (ranks, shards): (usize, Option<Vec<usize>>) = match args.has("shards") {
        true => {
            let s: String = args.get("shards", String::new());
            let v: Vec<usize> = s.split(',').map(|x| x.parse().expect("--shards")).collect();
            (v.len(), Some(v))
        }
        false => (args.get("ranks", 4), None),
    };
    let global = match &shards {
        Some(v) => v.iter().sum(),
        None => ranks * args.get::<usize>("batch", 64),
    };
    let order = Rng(seed).shuffle(TICKETS);
    let t = teacher();
    let batch_ids = |k: usize| -> Vec<u64> {
        (0..global)
            .map(|i| order[(k * global + i) % TICKETS] as u64)
            .collect()
    };
    // Rank r's share of a batch.
    let share = |ids: &[u64], r: usize| -> Vec<u64> {
        match &shards {
            None => ids.iter().skip(r).step_by(ranks).copied().collect(),
            Some(v) => {
                let from: usize = v[..r].iter().sum();
                ids[from..from + v[r]].to_vec()
            }
        }
    };

    // One process, the whole batch.
    let mut one = init(seed);
    let mut g1 = vec![0.0; PARAMS];
    let mut first_one = Vec::new();
    for k in 0..steps {
        gradient(&one, &batch(&batch_ids(k), &t), &mut g1);
        if k == 0 {
            first_one = g1.clone();
        }
        sgd(&mut one, &g1, LR);
    }

    // The ranks.
    let results: Vec<(Vec<f32>, Vec<f32>)> = thread::scope(|s| {
        let handles: Vec<_> = meshes(ranks)
            .into_iter()
            .map(|mut m| {
                let (t, batch_ids, share) = (&t, &batch_ids, &share);
                s.spawn(move || {
                    let mut w = init(seed);
                    let mut g = vec![0.0; PARAMS];
                    let mut first = Vec::new();
                    for k in 0..steps {
                        let mine = share(&batch_ids(k), m.rank);
                        gradient(&w, &batch(&mine, t), &mut g);
                        let part = if weighted {
                            mine.len() as f32 / global as f32
                        } else {
                            1.0 / ranks as f32
                        };
                        for v in g.iter_mut() {
                            *v *= part;
                        }
                        ring(&mut m, &mut g); // now every rank holds the sum
                        if k == 0 {
                            first = g.clone();
                        }
                        sgd(&mut w, &g, LR);
                    }
                    (w, first)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let sizes: Vec<usize> = (0..ranks).map(|r| share(&batch_ids(0), r).len()).collect();
    println!(
        "seed {seed}: {TICKETS} tickets, batch {global} a step, lr {LR}, {steps} steps; one process against {ranks} ranks over TCP on 127.0.0.1"
    );
    println!(
        "shards {:?} ({}), {}",
        sizes,
        if shards.is_some() {
            "consecutive"
        } else {
            "strided"
        },
        if weighted {
            "each mean weighted by its share"
        } else {
            "the plain mean of the ranks' means"
        }
    );
    let (w0, first) = &results[0];
    println!(
        "  step 1: gradients differ by at most {:e}",
        largest_difference(&first_one, first)
    );
    println!(
        "  after {steps} steps: weights differ by at most {:e}; bits equal: {}",
        largest_difference(&one, w0),
        fingerprint(&one) == fingerprint(w0)
    );
    let same = results
        .iter()
        .all(|(w, _)| fingerprint(w) == fingerprint(w0));
    println!("  every rank holds the same bits: {same}");
}
