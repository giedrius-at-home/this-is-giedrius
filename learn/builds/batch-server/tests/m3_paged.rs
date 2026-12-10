//! Milestone 3: a paged cache.
//!
//! Run with `cargo test --test m3_paged`.
//!
//! The tests follow the blocks: which a table gets and when, what happens
//! when the pool runs out, which come back and are reused, the reference
//! counts of a fork, and the copy a write into a shared block makes, with
//! the lesson's two examples. Then generation through the pool, token for
//! token the model's own.

mod common;

use batch_server::model::{Macs, Model, SplitMix64};
use batch_server::{
    BlockPool, BlockTable, OutOfBlocks, decode_paged, generate, greedy, prefill_paged,
};
use common::{prompt, solo};

/// Appends `n` positions to `table`, each must succeed.
fn grow(pool: &mut BlockPool, table: &mut BlockTable, n: usize) {
    for _ in 0..n {
        let before = table.len();
        assert_eq!(pool.append(table), Ok(before), "the position appended");
    }
}

/// Generates through the pool: a prefill, then decodes, freeing nothing.
fn generate_paged(
    model: &Model,
    pool: &mut BlockPool,
    table: &mut BlockTable,
    p: &[u32],
    n: usize,
    macs: &mut Macs,
) -> Vec<u32> {
    let mut out = vec![greedy(&prefill_paged(model, pool, table, p, macs).unwrap())];
    while out.len() < n {
        let last = *out.last().unwrap();
        out.push(greedy(
            &decode_paged(model, pool, table, last, macs).unwrap(),
        ));
    }
    out
}

#[test]
fn a_new_pool_is_all_free() {
    let pool = BlockPool::new(8, 4);
    assert_eq!((pool.capacity(), pool.block_size()), (8, 4));
    assert_eq!((pool.free_blocks(), pool.used_blocks()), (8, 0));
    assert!((0..8).all(|b| pool.refs(b) == 0));
    assert_eq!(pool.copies(), 0);
    assert_eq!(
        [0, 1, 4, 5, 8, 9].map(|t| pool.blocks_for(t)),
        [0, 1, 1, 2, 2, 3]
    );
    let table = BlockTable::new();
    assert!(table.is_empty() && table.blocks().is_empty());
}

#[test]
fn a_block_is_taken_only_when_the_last_is_full() {
    let mut pool = BlockPool::new(8, 4);
    let mut table = BlockTable::new();
    grow(&mut pool, &mut table, 1);
    assert_eq!(table.blocks(), [0]);
    grow(&mut pool, &mut table, 3);
    assert_eq!(table.blocks(), [0], "4 positions fit one block of 4");
    grow(&mut pool, &mut table, 5);
    assert_eq!(table.blocks(), [0, 1, 2]);
    assert_eq!(table.len(), 9);
    assert_eq!((pool.used_blocks(), pool.free_blocks()), (3, 5));
    assert!([0, 1, 2].iter().all(|b| pool.refs(*b) == 1));
}

#[test]
fn sequences_take_the_lowest_free_block_in_turn() {
    let mut pool = BlockPool::new(8, 4);
    let (mut a, mut b) = (BlockTable::new(), BlockTable::new());
    for t in [&mut a, &mut b] {
        grow(&mut pool, t, 1);
    }
    for _ in 0..2 {
        grow(&mut pool, &mut a, 1);
        grow(&mut pool, &mut b, 1);
    }
    grow(&mut pool, &mut a, 2);
    assert_eq!((a.blocks(), a.len()), (&[0, 2][..], 5));
    assert_eq!((b.blocks(), b.len()), (&[1][..], 3));
}

#[test]
fn an_exhausted_pool_refuses_and_changes_nothing() {
    let mut pool = BlockPool::new(3, 4);
    let mut table = BlockTable::new();
    grow(&mut pool, &mut table, 12);
    assert_eq!(pool.free_blocks(), 0);
    assert_eq!(pool.append(&mut table), Err(OutOfBlocks));
    assert_eq!(table.len(), 12, "a refused append adds no position");
    assert_eq!(table.blocks(), [0, 1, 2]);
    let mut other = BlockTable::new();
    assert_eq!(pool.append(&mut other), Err(OutOfBlocks));
    assert!(other.is_empty() && other.blocks().is_empty());
    // Freed, every block comes back, and is used again from the lowest.
    pool.free(&mut table);
    assert!(table.is_empty() && table.blocks().is_empty());
    assert_eq!(pool.free_blocks(), 3);
    assert!((0..3).all(|b| pool.refs(b) == 0));
    grow(&mut pool, &mut other, 5);
    assert_eq!(other.blocks(), [0, 1]);
}

#[test]
fn a_freed_block_in_the_middle_is_reused_first() {
    let mut pool = BlockPool::new(4, 2);
    let mut tables: Vec<BlockTable> = (0..3).map(|_| BlockTable::new()).collect();
    for t in &mut tables {
        grow(&mut pool, t, 2);
    }
    pool.free(&mut tables[1]);
    let mut w = BlockTable::new();
    grow(&mut pool, &mut w, 3);
    assert_eq!(w.blocks(), [1, 3], "block 1 is the lowest free, then 3");
    assert_eq!(pool.free_blocks(), 0);
}

#[test]
fn growing_counts_the_blocks_a_copy_takes() {
    let mut pool = BlockPool::new(16, 4);
    let mut a = BlockTable::new();
    grow(&mut pool, &mut a, 6);
    assert_eq!(pool.blocks_to_grow(&a, 0), 0);
    assert_eq!(pool.blocks_to_grow(&a, 2), 0, "6 + 2 fit two blocks");
    assert_eq!(pool.blocks_to_grow(&a, 3), 1);
    assert_eq!(pool.blocks_to_grow(&a, 11), 3);
    let c = pool.fork(&a);
    assert_eq!(
        pool.blocks_to_grow(&c, 1),
        1,
        "a copy of the shared last block"
    );
    assert_eq!(pool.blocks_to_grow(&c, 3), 2, "a copy, then a new block");
    assert_eq!(pool.blocks_to_grow(&BlockTable::new(), 4), 1);
}

#[test]
fn a_fork_shares_and_the_first_writer_copies() {
    // The lesson's figure: A holds 6 tokens in blocks of 4, block 0 full
    // and block 1 holding 2. Its copy C shares both.
    let model = Model::new();
    let mut pool = BlockPool::new(24, 4);
    let mut a = BlockTable::new();
    prefill_paged(
        &model,
        &mut pool,
        &mut a,
        &[1, 2, 3, 4, 5, 6],
        &mut Macs::default(),
    )
    .unwrap();
    assert_eq!(a.blocks(), [0, 1]);
    let mut c = pool.fork(&a);
    assert_eq!((c.blocks(), c.len()), (&[0, 1][..], 6));
    assert_eq!((pool.refs(0), pool.refs(1)), (2, 2));
    assert_eq!(
        (pool.used_blocks(), pool.copies()),
        (2, 0),
        "nothing is copied by a fork"
    );
    // C's next token goes into block 1, which A still needs: a copy.
    assert_eq!(pool.append(&mut c), Ok(6));
    assert_eq!(c.blocks(), [0, 2]);
    assert_eq!((pool.refs(1), pool.refs(2), pool.copies()), (1, 1, 1));
    for layer in 0..2 {
        for pos in 0..6 {
            assert_eq!(
                pool.kv(&c, pos, layer),
                pool.kv(&a, pos, layer),
                "position {pos} of layer {layer} was copied"
            );
        }
    }
    // A writes into block 1, which is its own now: no copy.
    assert_eq!(pool.append(&mut a), Ok(6));
    assert_eq!(a.blocks(), [0, 1]);
    assert_eq!(pool.copies(), 1);
    assert_eq!(pool.refs(0), 2, "a full block stays shared for good");
}

#[test]
fn a_fork_at_a_block_boundary_copies_nothing() {
    let mut pool = BlockPool::new(8, 4);
    let mut a = BlockTable::new();
    grow(&mut pool, &mut a, 8);
    let mut c = pool.fork(&a);
    grow(&mut pool, &mut c, 1);
    assert_eq!(c.blocks(), [0, 1, 2]);
    assert_eq!(pool.copies(), 0);
}

#[test]
fn four_samples_of_one_prompt_hold_eleven_blocks() {
    // The lesson's question: a prompt of 200 tokens, four samples of 100
    // more each, blocks of 64. Three full blocks are shared by all four;
    // the fourth, partly full, is copied by every sample but the last to
    // write; and each needs ⌈300 ÷ 64⌉ − 3 = 2 blocks of its own.
    let mut pool = BlockPool::new(32, 64);
    let mut first = BlockTable::new();
    grow(&mut pool, &mut first, 200);
    let mut samples = vec![first];
    for _ in 0..3 {
        let fork = pool.fork(&samples[0]);
        samples.push(fork);
    }
    assert_eq!(pool.refs(3), 4);
    for _ in 0..100 {
        for s in &mut samples {
            grow(&mut pool, s, 1);
        }
    }
    assert_eq!(pool.used_blocks(), 3 + 4 * 2);
    assert_eq!(pool.copies(), 3);
    assert!((0..3).all(|b| pool.refs(b) == 4));
    for s in &samples {
        assert_eq!(&s.blocks()[..3], [0, 1, 2]);
        assert_eq!(s.len(), 300);
    }
    // Free them one by one: the shared blocks go back with the last.
    for (left, s) in (0..4).rev().zip(&mut samples) {
        pool.free(s);
        assert_eq!(pool.refs(0), left);
    }
    assert_eq!(pool.free_blocks(), 32);
}

#[test]
#[should_panic(expected = "shared")]
fn a_write_into_a_shared_block_is_refused() {
    let mut pool = BlockPool::new(4, 4);
    let mut a = BlockTable::new();
    grow(&mut pool, &mut a, 2);
    let _c = pool.fork(&a);
    pool.write(&a, 1, 0, &[1.0; 16], &[2.0; 16]);
}

#[test]
fn generation_through_the_pool_is_the_models() {
    let model = Model::new();
    let mut rng = SplitMix64::new(5);
    for block_size in [1, 3, 16] {
        for _ in 0..6 {
            let len = rng.range(1, 10) as usize;
            let p = prompt(&mut rng, len);
            let n = rng.range(1, 20) as usize;
            let mut pool = BlockPool::new(64, block_size);
            let mut table = BlockTable::new();
            let (mut paged, mut contiguous) = (Macs::default(), Macs::default());
            let out = generate_paged(&model, &mut pool, &mut table, &p, n, &mut paged);
            assert_eq!(
                out,
                solo(&model, &p, n),
                "blocks of {block_size}, prompt {p:?}"
            );
            assert_eq!(paged, {
                generate(&model, &p, n, &mut contiguous);
                contiguous
            });
            assert_eq!(table.len(), p.len() + n - 1);
            assert_eq!(table.blocks().len(), pool.blocks_for(table.len()));
        }
    }
}

#[test]
fn interleaved_sequences_keep_to_their_own_blocks() {
    let model = Model::new();
    // 14, 12 and 13 positions in blocks of 2: 7 + 6 + 7 blocks.
    let mut pool = BlockPool::new(20, 2);
    let prompts = [vec![3, 1, 4, 1, 5], vec![2, 7, 1], vec![8, 8, 8, 8]];
    let mut tables: Vec<BlockTable> = prompts.iter().map(|_| BlockTable::new()).collect();
    let mut outs: Vec<Vec<u32>> = Vec::new();
    for (p, t) in prompts.iter().zip(&mut tables) {
        let logits = prefill_paged(&model, &mut pool, t, p, &mut Macs::default()).unwrap();
        outs.push(vec![greedy(&logits)]);
    }
    for _ in 0..9 {
        for (out, t) in outs.iter_mut().zip(&mut tables) {
            let last = *out.last().unwrap();
            let logits = decode_paged(&model, &mut pool, t, last, &mut Macs::default()).unwrap();
            out.push(greedy(&logits));
        }
    }
    for (p, out) in prompts.iter().zip(&outs) {
        assert_eq!(out, &solo(&model, p, 10), "prompt {p:?}");
    }
    assert_eq!(pool.free_blocks(), 0);
}

#[test]
fn forks_go_their_own_ways() {
    let model = Model::new();
    let mut pool = BlockPool::new(16, 4);
    let mut a = BlockTable::new();
    let p = [11, 12, 13, 14, 15, 16, 17];
    prefill_paged(&model, &mut pool, &mut a, &p, &mut Macs::default()).unwrap();
    let mut b = pool.fork(&a);
    let la = decode_paged(&model, &mut pool, &mut a, 20, &mut Macs::default()).unwrap();
    let lb = decode_paged(&model, &mut pool, &mut b, 21, &mut Macs::default()).unwrap();
    let mut with = p.to_vec();
    with.push(20);
    assert_eq!(la, model.forward(&with, &mut Macs::default()));
    with[7] = 21;
    assert_eq!(lb, model.forward(&with, &mut Macs::default()));
    assert_eq!(pool.copies(), 1);
}

#[test]
fn a_prefill_in_pieces_near_exhaustion_fills_the_last_block_first() {
    // Two blocks of 4. A prefill of 3 positions takes block 0 and leaves
    // one slot in it; a prefill of 5 more needs one new block, not
    // ⌈5 ÷ 4⌉ = 2, because its first position goes into block 0's last
    // slot. With one block free, it fits.
    let model = Model::new();
    let mut pool = BlockPool::new(2, 4);
    let mut table = BlockTable::new();
    let p = [3, 1, 4, 1, 5, 9, 2, 6];
    prefill_paged(&model, &mut pool, &mut table, &p[..3], &mut Macs::default()).unwrap();
    assert_eq!((table.blocks(), pool.free_blocks()), (&[0][..], 1));
    let logits = prefill_paged(&model, &mut pool, &mut table, &p[3..], &mut Macs::default())
        .expect("5 more positions need one block, and one is free");
    assert_eq!(logits, model.forward(&p, &mut Macs::default()));
    assert_eq!((table.blocks(), table.len()), (&[0, 1][..], 8));
    assert_eq!(pool.free_blocks(), 0);
    assert_eq!(
        decode_paged(&model, &mut pool, &mut table, 1, &mut Macs::default()),
        Err(OutOfBlocks),
        "both blocks are full now"
    );
}

#[test]
fn a_prefill_into_a_shared_block_counts_its_copy() {
    // Three blocks of 4. A holds 6 positions in blocks 0 and 1, and C is
    // its fork, so block 1, partly full, is shared, and one block is
    // free. Two more positions for C need that block for the copy of
    // block 1, and fit; three more would need the copy and a new block,
    // and are refused before anything changes.
    let model = Model::new();
    let p = [1, 2, 3, 4, 5, 6];
    let mut pool = BlockPool::new(3, 4);
    let mut a = BlockTable::new();
    prefill_paged(&model, &mut pool, &mut a, &p, &mut Macs::default()).unwrap();
    let mut c = pool.fork(&a);
    assert_eq!(pool.free_blocks(), 1);
    assert_eq!(
        prefill_paged(&model, &mut pool, &mut c, &[7, 8, 9], &mut Macs::default()),
        Err(OutOfBlocks),
        "a copy and a new block, with one free"
    );
    assert_eq!(
        (c.blocks(), c.len()),
        (&[0, 1][..], 6),
        "a refused prefill changes nothing"
    );
    assert_eq!((pool.refs(1), pool.free_blocks(), pool.copies()), (2, 1, 0));
    let logits = prefill_paged(&model, &mut pool, &mut c, &[7, 8], &mut Macs::default())
        .expect("the copy of block 1 fits in the free block");
    assert_eq!(c.blocks(), [0, 2]);
    assert_eq!((pool.refs(1), pool.copies(), pool.free_blocks()), (1, 1, 0));
    assert_eq!(
        logits,
        model.forward(&[1, 2, 3, 4, 5, 6, 7, 8], &mut Macs::default())
    );
}

#[test]
fn a_prefill_that_does_not_fit_takes_nothing() {
    let model = Model::new();
    let mut pool = BlockPool::new(2, 4);
    let mut table = BlockTable::new();
    let nine = [1; 9];
    assert_eq!(
        prefill_paged(&model, &mut pool, &mut table, &nine, &mut Macs::default()),
        Err(OutOfBlocks)
    );
    assert!(table.is_empty() && table.blocks().is_empty());
    assert_eq!(pool.free_blocks(), 2);
    assert!(
        prefill_paged(
            &model,
            &mut pool,
            &mut table,
            &nine[..8],
            &mut Macs::default()
        )
        .is_ok()
    );
    assert_eq!(
        decode_paged(&model, &mut pool, &mut table, 1, &mut Macs::default()),
        Err(OutOfBlocks)
    );
    assert_eq!(table.len(), 8);
}
