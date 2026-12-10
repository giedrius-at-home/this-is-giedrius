//! Milestone 2: each rank its own share of an epoch.
//!
//! *Data loading as the usual bottleneck* read `DistributedSampler` from
//! PyTorch's source at v2.15.0. This is the same partition, with this
//! crate's own permutation in place of `torch.randperm`'s:
//!
//! 1. **The order.** With `shuffle`, `train::epoch_order(len, seed,
//!    epoch)`; without, 0..len.
//! 2. **The count.** Without `drop_last`, every rank gets ⌈len / R⌉
//!    (`num_samples`) and the list is made `total_size` = R × ⌈len / R⌉
//!    long by **padding** it with its own first indices: when the padding
//!    is no longer than the list, its first `padding` entries are appended;
//!    when it is longer (fewer tickets than ranks), the whole list is
//!    repeated as often as needed and cut, PyTorch's
//!    `(indices * math.ceil(padding_size / len(indices)))[:padding_size]`.
//!    With `drop_last` and R not dividing len, every rank gets ⌊len / R⌋
//!    and the list is cut to R × ⌊len / R⌋.
//! 3. **The stride.** Rank r takes every R-th index from position r:
//!    positions r, r + R, r + 2R, … of that list.
//!
//! So every rank has the same count, every ticket goes to some rank (or,
//! with `drop_last`, at most R − 1 are left out), and a new epoch is a new
//! order only because `epoch` changed: forgetting `set_epoch` is passing
//! the same epoch every time.

use crate::train::epoch_order;

/// One rank's sampler: PyTorch's `DistributedSampler(dataset,
/// num_replicas=ranks, rank=rank, shuffle, seed, drop_last)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistributedSampler {
    /// Tickets in the data set, at least 1.
    pub len: usize,
    /// Ranks, at least 1.
    pub ranks: usize,
    /// This rank, 0..ranks.
    pub rank: usize,
    pub seed: u64,
    pub shuffle: bool,
    pub drop_last: bool,
}

impl DistributedSampler {
    /// Panics unless len ≥ 1, ranks ≥ 1 and rank < ranks.
    pub fn new(
        len: usize,
        ranks: usize,
        rank: usize,
        seed: u64,
        shuffle: bool,
        drop_last: bool,
    ) -> DistributedSampler {
        assert!(len > 0, "no tickets to share");
        assert!(ranks > 0 && rank < ranks, "rank {rank} of {ranks}");
        DistributedSampler {
            len,
            ranks,
            rank,
            seed,
            shuffle,
            drop_last,
        }
    }

    /// The tickets each rank gets an epoch: ⌈len / R⌉, or with
    /// `drop_last` and R not dividing len, ⌊len / R⌋.
    pub fn num_samples(&self) -> usize {
        if self.drop_last && self.len % self.ranks != 0 {
            self.len / self.ranks
        } else {
            self.len.div_ceil(self.ranks)
        }
    }

    /// The length of the padded (or cut) list: R × `num_samples`.
    pub fn total_size(&self) -> usize {
        self.num_samples() * self.ranks
    }

    /// This rank's tickets in epoch `epoch`, in order.
    pub fn indices(&self, epoch: u64) -> Vec<usize> {
        let mut all = if self.shuffle {
            epoch_order(self.len, self.seed, epoch)
        } else {
            (0..self.len).collect()
        };
        let total = self.total_size();
        if total > all.len() {
            let padding = total - all.len();
            if padding <= all.len() {
                all.extend_from_within(..padding);
            } else {
                let copies = padding.div_ceil(all.len());
                let repeated: Vec<usize> = all.repeat(copies);
                all.extend_from_slice(&repeated[..padding]);
            }
        } else {
            all.truncate(total);
        }
        all.into_iter()
            .skip(self.rank)
            .step_by(self.ranks)
            .collect()
    }
}
