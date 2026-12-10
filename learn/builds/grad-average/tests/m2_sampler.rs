//! Milestone 2: each rank its own share. `cargo test --test m2_sampler`

use grad_average::{DistributedSampler, epoch_order};

/// PyTorch's `DistributedSampler.__iter__` at v2.15.0, line for line,
/// with this crate's permutation: the specification the tests hold your
/// sampler to.
fn pytorch(s: &DistributedSampler, epoch: u64) -> Vec<usize> {
    let mut indices: Vec<usize> = if s.shuffle {
        epoch_order(s.len, s.seed, epoch)
    } else {
        (0..s.len).collect()
    };
    let num_samples = if s.drop_last && s.len % s.ranks != 0 {
        // math.ceil((len - R) / R), which is ⌊len / R⌋ (0 when len < R)
        s.len / s.ranks
    } else {
        s.len.div_ceil(s.ranks)
    };
    let total_size = num_samples * s.ranks;
    if !s.drop_last {
        let padding_size = total_size - indices.len();
        if padding_size <= indices.len() {
            let head = indices[..padding_size].to_vec();
            indices.extend(head);
        } else {
            let times = padding_size.div_ceil(indices.len());
            let repeated = indices.repeat(times);
            indices.extend_from_slice(&repeated[..padding_size]);
        }
    } else {
        indices.truncate(total_size);
    }
    // indices[rank : total_size : num_replicas]
    indices
        .iter()
        .take(total_size)
        .skip(s.rank)
        .step_by(s.ranks)
        .copied()
        .collect()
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
                    let mut all = Vec::new();
                    for rank in 0..ranks {
                        let s = DistributedSampler::new(len, ranks, rank, 3, shuffle, drop_last);
                        let share = s.indices(epoch);
                        let what = format!(
                            "len {len}, {ranks} ranks, rank {rank}, shuffle {shuffle}, drop_last {drop_last}, epoch {epoch}"
                        );
                        assert_eq!(share, pytorch(&s, epoch), "{what}");
                        assert_eq!(share.len(), s.num_samples(), "{what}: the count");
                        all.extend(share);
                    }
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
