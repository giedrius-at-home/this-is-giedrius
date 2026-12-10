//! Milestone 2: each rank its own share. `cargo test --test m2_sampler`

use grad_average::{DistributedSampler, epoch_order};

/// The list PyTorch's `DistributedSampler.__iter__` (v2.15.0) deals out,
/// as `src/shard.rs` states it, written as what it is rather than how it
/// is made: without `drop_last`, the epoch's order read round and round
/// until it is R × ⌈len / R⌉ long (padding that is no longer than the list
/// takes its head, longer padding repeats it whole, and both come to
/// this); with `drop_last`, the order cut to R × ⌊len / R⌋. Rank r's share
/// is every R-th of it from r, so the shares, read back in turn (rank 0's
/// first, rank 1's first, …, rank 0's second, …), must give it again.
fn dealt(s: &DistributedSampler, epoch: u64) -> Vec<usize> {
    let order: Vec<usize> = if s.shuffle {
        epoch_order(s.len, s.seed, epoch)
    } else {
        (0..s.len).collect()
    };
    let total = if s.drop_last {
        s.len / s.ranks * s.ranks
    } else {
        s.len.div_ceil(s.ranks) * s.ranks
    };
    (0..total).map(|k| order[k % s.len]).collect()
}

fn sampler(
    len: usize,
    ranks: usize,
    rank: usize,
    shuffle: bool,
    drop_last: bool,
) -> DistributedSampler {
    DistributedSampler::new(len, ranks, rank, 0, shuffle, drop_last)
}

#[test]
fn the_lessons_ten_tickets_on_four_ranks() {
    // 12 slots for 10 tickets: the first two of the order are padding,
    // each seen by two ranks.
    let order = epoch_order(10, 0, 0);
    let shares: Vec<Vec<usize>> = (0..4)
        .map(|r| sampler(10, 4, r, true, false).indices(0))
        .collect();
    let mut padded = order.clone();
    padded.extend_from_slice(&order[..2]);
    for (r, share) in shares.iter().enumerate() {
        let want: Vec<usize> = padded.iter().skip(r).step_by(4).copied().collect();
        assert_eq!(share, &want, "rank {r}");
        assert_eq!(share.len(), 3);
    }
    assert_eq!(shares[2][2], order[0], "rank 2's last is the first padding");
    assert_eq!(shares[3][2], order[1], "rank 3's last is the second");
    let s = sampler(10, 4, 0, true, false);
    assert_eq!((s.num_samples(), s.total_size()), (3, 12));
}

#[test]
fn without_shuffle_rank_r_takes_every_rth_from_r() {
    let shares: Vec<Vec<usize>> = (0..3)
        .map(|r| sampler(8, 3, r, false, false).indices(0))
        .collect();
    assert_eq!(shares, [vec![0, 3, 6], vec![1, 4, 7], vec![2, 5, 0]]);
    let cut: Vec<Vec<usize>> = (0..3)
        .map(|r| sampler(8, 3, r, false, true).indices(0))
        .collect();
    assert_eq!(
        cut,
        [vec![0, 3], vec![1, 4], vec![2, 5]],
        "drop_last cuts 6 and 7"
    );
}

#[test]
fn fewer_tickets_than_ranks_repeat_the_list() {
    // 3 tickets on 8 ranks: padding 5 is longer than the list, so the list
    // is repeated and cut: 0 1 2 0 1 2 0 1.
    let shares: Vec<Vec<usize>> = (0..8)
        .map(|r| sampler(3, 8, r, false, false).indices(0))
        .collect();
    let want: Vec<Vec<usize>> = [0, 1, 2, 0, 1, 2, 0, 1].iter().map(|&i| vec![i]).collect();
    assert_eq!(shares, want);
    // With drop_last, ⌊3 / 8⌋ = 0 each.
    let s = sampler(3, 8, 5, false, true);
    assert_eq!((s.num_samples(), s.total_size()), (0, 0));
    assert!(s.indices(0).is_empty());
}

#[test]
fn every_rank_gets_pytorchs_share_for_many_sizes_and_ranks() {
    for len in 1..=40 {
        for ranks in 1..=9 {
            for (shuffle, drop_last) in [(true, false), (true, true), (false, false), (false, true)]
            {
                for epoch in 0..2 {
                    let what = format!(
                        "len {len}, {ranks} ranks, shuffle {shuffle}, drop_last {drop_last}, epoch {epoch}"
                    );
                    let samplers: Vec<DistributedSampler> = (0..ranks)
                        .map(|rank| {
                            DistributedSampler::new(len, ranks, rank, 3, shuffle, drop_last)
                        })
                        .collect();
                    let shares: Vec<Vec<usize>> =
                        samplers.iter().map(|s| s.indices(epoch)).collect();
                    let count = dealt(&samplers[0], epoch).len() / ranks;
                    for (rank, (s, share)) in samplers.iter().zip(&shares).enumerate() {
                        assert_eq!(share.len(), count, "{what}, rank {rank}: the count");
                        assert_eq!(s.num_samples(), count, "{what}: num_samples");
                        assert_eq!(s.total_size(), count * ranks, "{what}: total_size");
                    }
                    let read_back: Vec<usize> = (0..count)
                        .flat_map(|i| shares.iter().map(move |share| share[i]))
                        .collect();
                    assert_eq!(
                        read_back,
                        dealt(&samplers[0], epoch),
                        "{what}: the shares read back in turn"
                    );
                    let all: Vec<usize> = shares.concat();
                    let mut distinct = all.clone();
                    distinct.sort_unstable();
                    distinct.dedup();
                    if drop_last {
                        assert_eq!(
                            distinct.len(),
                            all.len(),
                            "drop_last: nobody twice ({len}, {ranks})"
                        );
                        assert!(len - all.len() < ranks, "drop_last leaves out fewer than R");
                    } else {
                        assert_eq!(
                            distinct,
                            (0..len).collect::<Vec<_>>(),
                            "every ticket ({len}, {ranks})"
                        );
                        assert_eq!(all.len(), len.div_ceil(ranks) * ranks);
                    }
                }
            }
        }
    }
}

#[test]
fn a_new_epoch_is_a_new_order_and_the_same_epoch_the_same() {
    let s = sampler(1000, 4, 1, true, false);
    assert_eq!(s.indices(3), s.indices(3));
    assert_ne!(
        s.indices(0),
        s.indices(1),
        "forgetting set_epoch repeats epoch 0's order"
    );
    let mut a = s.indices(0);
    let mut b = s.indices(1);
    a.sort_unstable();
    b.sort_unstable();
    assert_ne!(
        a, b,
        "a rank's share is new each epoch, not the same tickets reordered"
    );
    let fixed = sampler(1000, 4, 1, false, false);
    assert_eq!(
        fixed.indices(0),
        fixed.indices(5),
        "without shuffle every epoch is the same"
    );
    let other = DistributedSampler::new(1000, 4, 1, 1, true, false);
    assert_ne!(
        other.indices(0),
        s.indices(0),
        "another seed, another order"
    );
}

#[test]
#[should_panic]
fn a_rank_outside_the_group_is_refused() {
    sampler(10, 4, 4, true, false);
}

#[test]
#[should_panic]
fn an_empty_data_set_is_refused() {
    sampler(0, 4, 0, true, false);
}
