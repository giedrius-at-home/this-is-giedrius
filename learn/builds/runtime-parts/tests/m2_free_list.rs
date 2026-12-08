//! Milestone 2: a free-list allocator that splits blocks and joins them
//! again.
//!
//! Run with `cargo test --test m2_free_list`.
//!
//! The tests read the free list as pairs of (offset, size), in bytes from
//! the start of the heap. Follow the short ones on paper before you write
//! any code: the conventions at the top of `src/alloc.rs` decide every
//! number in them.

#[macro_use]
mod common;

use std::alloc::Layout;
use std::ptr::{self, NonNull};
use std::slice;

use common::{Region, Rng, times};
use runtime_parts::alloc::{BLOCK, Heap};

/// A heap over the whole of a fresh region of `len` bytes. The region
/// starts on a multiple of 4096.
fn heap_of(len: usize) -> (Heap, Region) {
    let region = Region::new(len);
    // SAFETY: the region is `len` bytes that only this heap uses, and the
    // caller keeps it for as long as the heap.
    let heap = unsafe { Heap::new(region.start(), region.len()) };
    (heap, region)
}

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).expect("a layout the test wrote by hand")
}

/// The free list: (offset, size) of every free block, as the heap
/// reports them.
fn free_list(heap: &Heap) -> Vec<(usize, usize)> {
    let mut list = Vec::new();
    heap.for_each_free(|offset, size| list.push((offset, size)));
    list
}

/// Allocate, and answer the block with its offset from the start of the
/// region. Panics when the heap refuses.
fn take(heap: &mut Heap, region: &Region, size: usize, align: usize) -> (NonNull<u8>, usize) {
    let block = heap
        .allocate(layout(size, align))
        .unwrap_or_else(|| panic!("the heap has room for {size} bytes aligned to {align}"));
    (block, block.addr().get() - region.start().addr())
}

/// Give back a block that `take` handed out with this size and alignment.
fn give(heap: &mut Heap, block: NonNull<u8>, size: usize, align: usize) {
    // SAFETY: every call in this file passes a block from `take` on the
    // same heap, with the layout it was taken with, once.
    unsafe { heap.deallocate(block, layout(size, align)) };
}

// The heap before anything is allocated.

#[test]
fn the_empty_heap_has_no_memory() {
    let mut heap = Heap::empty();
    assert_eq!(heap.capacity(), 0);
    assert_eq!(heap.free_bytes(), 0);
    assert_eq!(heap.used_bytes(), 0);
    assert_eq!(heap.free_blocks(), 0);
    assert_eq!(heap.largest_free(), 0);
    assert_eq!(free_list(&heap), []);
    assert_eq!(heap.allocate(layout(1, 1)), None);
    assert!(!heap.owns(ptr::null()));
    assert!(!heap.owns(ptr::from_ref(&heap).cast()));
}

#[test]
fn a_new_heap_is_one_free_block() {
    let (heap, region) = heap_of(4096);
    assert_eq!(heap.capacity(), 4096);
    assert_eq!(heap.free_bytes(), 4096);
    assert_eq!(heap.used_bytes(), 0);
    assert_eq!(heap.free_blocks(), 1);
    assert_eq!(heap.largest_free(), 4096);
    assert_eq!(free_list(&heap), [(0, 4096)]);
    drop(region);
}

#[test]
fn the_region_is_trimmed_to_whole_blocks() {
    let region = Region::new(256);
    let base = region.start();

    // 100 bytes from one byte in: the first multiple of 16 is 15 bytes
    // further, and the last one that the 100 bytes reach is at 96.
    // SAFETY: each heap below lies inside the region, and only one of
    // them is in use at a time.
    let mut heap = unsafe { Heap::new(base.wrapping_add(1), 100) };
    assert_eq!(heap.capacity(), 80);
    assert_eq!(free_list(&heap), [(0, 80)]);
    let block = heap.allocate(layout(8, 1)).expect("room");
    assert_eq!(
        block.addr().get(),
        base.addr() + 16,
        "offset 0 of the heap is the first multiple of 16 in the region"
    );

    // SAFETY: as above.
    let heap = unsafe { Heap::new(base, 16) };
    assert_eq!(heap.capacity(), 16, "one whole block is a heap");
    // SAFETY: as above.
    let heap = unsafe { Heap::new(base, 15) };
    assert_eq!(heap.capacity(), 0, "less than a block is none");
    assert_eq!(free_list(&heap), []);
    // Sixteen bytes that straddle two blocks hold no whole one.
    // SAFETY: as above.
    let mut heap = unsafe { Heap::new(base.wrapping_add(8), 16) };
    assert_eq!(heap.capacity(), 0);
    assert_eq!(heap.allocate(layout(1, 1)), None);
    // SAFETY: as above.
    let heap = unsafe { Heap::new(base.wrapping_add(8), 40) };
    assert_eq!(heap.capacity(), 32);
    // SAFETY: nothing is read or written through a region of no bytes.
    let heap = unsafe { Heap::new(ptr::null_mut(), 0) };
    assert_eq!(heap.capacity(), 0);
}

#[test]
fn a_request_takes_whole_blocks() {
    assert_eq!(BLOCK, 16);
    assert_eq!(Heap::block_size(layout(1, 1)), 16);
    assert_eq!(Heap::block_size(layout(15, 1)), 16);
    assert_eq!(Heap::block_size(layout(16, 8)), 16);
    assert_eq!(Heap::block_size(layout(17, 1)), 32);
    assert_eq!(Heap::block_size(layout(40, 8)), 48);
    assert_eq!(Heap::block_size(layout(4096, 4096)), 4096);
    assert_eq!(
        Heap::block_size(layout(0, 1)),
        16,
        "nothing still takes a block"
    );
    assert_eq!(
        Heap::block_size(layout(24, 1)),
        Heap::block_size(layout(24, 256)),
        "the alignment decides where a block goes, not how large it is"
    );
    assert_eq!(Heap::block_size(Layout::new::<[u64; 5]>()), 48);
}

// Splitting.

#[test]
fn blocks_are_cut_from_the_front_of_the_free_block() {
    let (mut heap, region) = heap_of(256);
    let (_, a) = take(&mut heap, &region, 16, 8);
    assert_eq!(a, 0);
    assert_eq!(free_list(&heap), [(16, 240)]);
    // 40 bytes take three blocks.
    let (_, b) = take(&mut heap, &region, 40, 8);
    assert_eq!(b, 16);
    assert_eq!(free_list(&heap), [(64, 192)]);
    // One byte takes one.
    let (_, c) = take(&mut heap, &region, 1, 1);
    assert_eq!(c, 64);
    assert_eq!(free_list(&heap), [(80, 176)]);

    assert_eq!(heap.used_bytes(), 80);
    assert_eq!(heap.free_bytes(), 176);
    assert_eq!(heap.free_blocks(), 1);
    assert_eq!(heap.largest_free(), 176);
}

#[test]
fn every_block_is_aligned_to_16_at_least() {
    let (mut heap, region) = heap_of(256);
    for expected in [0, 16, 32, 48] {
        let (block, offset) = take(&mut heap, &region, 1, 1);
        assert_eq!(offset, expected);
        assert_eq!(block.addr().get() % 16, 0);
    }
}

#[test]
fn a_request_of_no_bytes_gets_a_block_of_its_own() {
    let (mut heap, region) = heap_of(64);
    let (first, a) = take(&mut heap, &region, 0, 1);
    let (second, b) = take(&mut heap, &region, 0, 8);
    assert_eq!((a, b), (0, 16));
    assert_ne!(first, second);
    assert_eq!(heap.used_bytes(), 32);
    give(&mut heap, first, 0, 1);
    give(&mut heap, second, 0, 8);
    assert_eq!(free_list(&heap), [(0, 64)]);
}

#[test]
fn an_exact_fit_takes_the_whole_block_off_the_list() {
    let (mut heap, region) = heap_of(256);
    let (a, _) = take(&mut heap, &region, 48, 8);
    let (_b, _) = take(&mut heap, &region, 16, 8);
    give(&mut heap, a, 48, 8);
    assert_eq!(free_list(&heap), [(0, 48), (64, 192)]);

    let (_, again) = take(&mut heap, &region, 48, 8);
    assert_eq!(again, 0);
    assert_eq!(
        free_list(&heap),
        [(64, 192)],
        "no block of size 0 is left behind"
    );

    // And the last free block can be used up as well.
    let (_, last) = take(&mut heap, &region, 192, 8);
    assert_eq!(last, 64);
    assert_eq!(free_list(&heap), []);
    assert_eq!(
        (heap.free_bytes(), heap.free_blocks(), heap.largest_free()),
        (0, 0, 0)
    );
}

// Giving back, and joining neighbours.

/// A heap of 256 bytes with five blocks of 32 in use, at offsets 0, 32,
/// 64, 96 and 128, and the rest free: (160, 96).
fn five_blocks() -> (Heap, Region, [NonNull<u8>; 5]) {
    let (mut heap, region) = heap_of(256);
    let blocks = [0, 32, 64, 96, 128].map(|expected| {
        let (block, offset) = take(&mut heap, &region, 32, 8);
        assert_eq!(offset, expected);
        block
    });
    assert_eq!(free_list(&heap), [(160, 96)]);
    (heap, region, blocks)
}

#[test]
fn a_block_between_two_used_ones_becomes_a_block_of_the_list() {
    let (mut heap, _region, [_, b, _, d, _]) = five_blocks();
    give(&mut heap, d, 32, 8);
    assert_eq!(free_list(&heap), [(96, 32), (160, 96)]);
    // The list is kept in order of address, whatever the order of the
    // frees.
    give(&mut heap, b, 32, 8);
    assert_eq!(free_list(&heap), [(32, 32), (96, 32), (160, 96)]);
    assert_eq!(heap.free_bytes(), 160);
    assert_eq!(heap.free_blocks(), 3);
    assert_eq!(heap.largest_free(), 96);
}

#[test]
fn a_block_joins_the_free_block_after_it() {
    let (mut heap, _region, [_, b, c, _, _]) = five_blocks();
    give(&mut heap, c, 32, 8);
    give(&mut heap, b, 32, 8);
    assert_eq!(free_list(&heap), [(32, 64), (160, 96)]);
}

#[test]
fn a_block_joins_the_free_block_before_it() {
    let (mut heap, _region, [_, b, c, _, _]) = five_blocks();
    give(&mut heap, b, 32, 8);
    give(&mut heap, c, 32, 8);
    assert_eq!(free_list(&heap), [(32, 64), (160, 96)]);
}

#[test]
fn a_block_joins_both_its_neighbours() {
    let (mut heap, _region, [_, b, c, d, _]) = five_blocks();
    give(&mut heap, b, 32, 8);
    give(&mut heap, d, 32, 8);
    assert_eq!(free_list(&heap), [(32, 32), (96, 32), (160, 96)]);
    give(&mut heap, c, 32, 8);
    assert_eq!(
        free_list(&heap),
        [(32, 96), (160, 96)],
        "three blocks become one"
    );
}

#[test]
fn the_first_and_the_last_block_join_what_lies_beside_them() {
    let (mut heap, _region, [a, b, c, d, e]) = five_blocks();
    // The last block in use touches the free rest of the heap.
    give(&mut heap, e, 32, 8);
    assert_eq!(free_list(&heap), [(128, 128)]);
    // The first has nothing before it.
    give(&mut heap, a, 32, 8);
    assert_eq!(free_list(&heap), [(0, 32), (128, 128)]);
    give(&mut heap, b, 32, 8);
    assert_eq!(free_list(&heap), [(0, 64), (128, 128)]);
    give(&mut heap, d, 32, 8);
    assert_eq!(free_list(&heap), [(0, 64), (96, 160)]);
    give(&mut heap, c, 32, 8);
    assert_eq!(
        free_list(&heap),
        [(0, 256)],
        "nothing in use: one block again"
    );
    assert_eq!(heap.used_bytes(), 0);
}

#[test]
fn a_freed_block_is_handed_out_again() {
    let (mut heap, region) = heap_of(256);
    let (a, _) = take(&mut heap, &region, 24, 8);
    let (_b, _) = take(&mut heap, &region, 24, 8);
    give(&mut heap, a, 24, 8);
    let (again, offset) = take(&mut heap, &region, 24, 8);
    assert_eq!(offset, 0);
    assert_eq!(again, a, "the same request gets the same block back");
}

// First fit.

#[test]
fn a_request_goes_to_the_lowest_free_block_that_can_hold_it() {
    let (mut heap, region) = heap_of(256);
    // In use: a 0..16, b 16..32, c 32..80, d 80..96, e 96..128,
    // f 128..144. Free: 144..256.
    let (a, _) = take(&mut heap, &region, 16, 8);
    let (_b, _) = take(&mut heap, &region, 16, 8);
    let (c, _) = take(&mut heap, &region, 48, 8);
    let (_d, _) = take(&mut heap, &region, 16, 8);
    let (e, _) = take(&mut heap, &region, 32, 8);
    let (_f, _) = take(&mut heap, &region, 16, 8);
    give(&mut heap, a, 16, 8);
    give(&mut heap, c, 48, 8);
    give(&mut heap, e, 32, 8);
    assert_eq!(free_list(&heap), [(0, 16), (32, 48), (96, 32), (144, 112)]);

    // 32 bytes: the hole at 0 is too small. The one at 32 is the first
    // that fits, though the one at 96 would fit exactly.
    let (_, offset) = take(&mut heap, &region, 32, 8);
    assert_eq!(offset, 32, "first fit, not best fit");
    assert_eq!(free_list(&heap), [(0, 16), (64, 16), (96, 32), (144, 112)]);

    // 16 bytes: the very first hole.
    let (_, offset) = take(&mut heap, &region, 16, 8);
    assert_eq!(offset, 0);
    assert_eq!(free_list(&heap), [(64, 16), (96, 32), (144, 112)]);

    // 64 bytes: only the last block is large enough.
    let (_, offset) = take(&mut heap, &region, 64, 8);
    assert_eq!(offset, 144);
    assert_eq!(free_list(&heap), [(64, 16), (96, 32), (208, 48)]);
}

// Alignment.

#[test]
fn a_large_alignment_leaves_the_gap_in_front_free() {
    let (mut heap, region) = heap_of(4096);
    let (_, a) = take(&mut heap, &region, 16, 16);
    assert_eq!(a, 0);

    // The next multiple of 64 is at 64. The 48 bytes before it stay free.
    let (wide, offset) = take(&mut heap, &region, 32, 64);
    assert_eq!(offset, 64);
    assert_eq!(wide.addr().get() % 64, 0);
    assert_eq!(free_list(&heap), [(16, 48), (96, 4000)]);
    assert_eq!(heap.used_bytes(), 48, "the gap is not charged to anyone");

    // And the gap is an ordinary free block: 48 bytes fit it exactly.
    let (_, b) = take(&mut heap, &region, 48, 16);
    assert_eq!(b, 16);
    assert_eq!(free_list(&heap), [(96, 4000)]);

    // An alignment of 256 cuts the free block in two.
    let (_, c) = take(&mut heap, &region, 8, 256);
    assert_eq!(c, 256);
    assert_eq!(free_list(&heap), [(96, 160), (272, 3824)]);

    // The only multiple of 4096 in this heap is offset 0, and it is in
    // use.
    assert_eq!(heap.allocate(layout(16, 4096)), None);
    assert_eq!(
        free_list(&heap),
        [(96, 160), (272, 3824)],
        "a refusal changes nothing"
    );

    // Given back with the layout it was taken with, the aligned block
    // joins the free block behind it.
    give(&mut heap, wide, 32, 64);
    assert_eq!(free_list(&heap), [(64, 192), (272, 3824)]);
}

#[test]
fn a_block_that_is_already_aligned_is_used_from_its_start() {
    let (mut heap, region) = heap_of(8192);
    let (page, offset) = take(&mut heap, &region, 100, 4096);
    assert_eq!(offset, 0);
    assert_eq!(free_list(&heap), [(112, 8080)]);
    let (second, offset) = take(&mut heap, &region, 4096, 4096);
    assert_eq!(offset, 4096);
    assert_eq!(free_list(&heap), [(112, 3984)]);
    give(&mut heap, page, 100, 4096);
    give(&mut heap, second, 4096, 4096);
    assert_eq!(free_list(&heap), [(0, 8192)]);
}

#[test]
fn an_aligned_request_skips_blocks_that_have_no_aligned_place() {
    let (mut heap, region) = heap_of(1024);
    // In use: 0..16 and 48..272. Free: 16..48 and 272..1024.
    let (_a, _) = take(&mut heap, &region, 16, 8);
    let (gap, _) = take(&mut heap, &region, 32, 8);
    let (_b, _) = take(&mut heap, &region, 224, 8);
    give(&mut heap, gap, 32, 8);
    assert_eq!(free_list(&heap), [(16, 32), (272, 752)]);

    // 32 bytes fit the first hole, but not at a multiple of 32 inside
    // it: 32..64 runs past its end. So the request goes on to the next
    // block, where the first multiple of 32 is at 288.
    let (_, offset) = take(&mut heap, &region, 32, 32);
    assert_eq!(offset, 288);
    assert_eq!(free_list(&heap), [(16, 32), (272, 16), (320, 704)]);

    // 16 bytes at a multiple of 32 do fit the first hole, at 32.
    let (_, offset) = take(&mut heap, &region, 16, 32);
    assert_eq!(offset, 32);
    assert_eq!(free_list(&heap), [(16, 16), (272, 16), (320, 704)]);
}

// Running out.

#[test]
fn a_request_that_does_not_fit_is_refused_and_changes_nothing() {
    let (mut heap, region) = heap_of(64);
    let (_, a) = take(&mut heap, &region, 48, 8);
    assert_eq!(a, 0);
    assert_eq!(
        heap.allocate(layout(17, 1)),
        None,
        "32 bytes are wanted and 16 are free"
    );
    assert_eq!(free_list(&heap), [(48, 16)]);
    assert_eq!(heap.free_bytes(), 16);
    let (_, b) = take(&mut heap, &region, 16, 1);
    assert_eq!(b, 48);
    assert_eq!(heap.allocate(layout(1, 1)), None, "the heap is full");
    assert_eq!(
        heap.allocate(layout(0, 1)),
        None,
        "even for a request of no bytes"
    );
    assert_eq!(heap.free_bytes(), 0);
}

#[test]
fn a_request_too_large_to_count_is_refused_without_a_panic() {
    let (mut heap, _region) = heap_of(4096);
    assert_eq!(heap.allocate(layout(isize::MAX as usize - 15, 16)), None);
    assert_eq!(heap.allocate(layout(isize::MAX as usize, 1)), None);
    assert_eq!(heap.allocate(layout(4097, 1)), None);
    assert_eq!(heap.allocate(layout(16, 1 << 40)), None);
    assert_eq!(free_list(&heap), [(0, 4096)]);
}

#[test]
fn the_heap_fills_to_the_last_byte_and_fragments() {
    let (mut heap, region) = heap_of(1024);
    // No headers: 1024 bytes are 64 blocks of 16, to the last one.
    let blocks: Vec<NonNull<u8>> = (0..64)
        .map(|i| {
            let (block, offset) = take(&mut heap, &region, 16, 8);
            assert_eq!(offset, 16 * i);
            block
        })
        .collect();
    assert_eq!(heap.allocate(layout(16, 8)), None, "there is no 65th block");
    assert_eq!(
        (heap.free_bytes(), heap.free_blocks(), heap.largest_free()),
        (0, 0, 0)
    );

    // Give back every second block. Half the heap is free, and not two
    // blocks of it lie together.
    for block in blocks.iter().step_by(2) {
        give(&mut heap, *block, 16, 8);
    }
    assert_eq!(heap.free_bytes(), 512);
    assert_eq!(heap.free_blocks(), 32);
    assert_eq!(heap.largest_free(), 16);
    assert_eq!(
        heap.allocate(layout(32, 8)),
        None,
        "512 bytes are free and no 32 of them are in one piece: this is fragmentation"
    );

    // The other half closes every gap.
    for block in blocks.iter().skip(1).step_by(2) {
        give(&mut heap, *block, 16, 8);
    }
    assert_eq!(free_list(&heap), [(0, 1024)]);
    let (_, whole) = take(&mut heap, &region, 1024, 16);
    assert_eq!(whole, 0, "and the whole heap can be had as one block");
}

// Who owns a pointer.

#[test]
fn owns_says_whether_a_pointer_lies_in_the_region() {
    let (mut heap, region) = heap_of(256);
    let base = region.start().cast_const();
    assert!(heap.owns(base));
    assert!(heap.owns(base.wrapping_add(255)));
    assert!(!heap.owns(base.wrapping_add(256)), "the end is outside");
    assert!(!heap.owns(base.wrapping_sub(1)));
    assert!(!heap.owns(ptr::null()));
    let on_the_stack = 7_u8;
    assert!(!heap.owns(&raw const on_the_stack));
    let (block, _) = take(&mut heap, &region, 100, 8);
    assert!(heap.owns(block.as_ptr()));
    assert!(heap.owns(block.as_ptr().wrapping_add(99)));
}

#[test]
fn a_heap_may_move_to_another_thread() {
    // If this does not compile, your `Heap` holds raw pointers and the
    // compiler no longer takes it to be `Send`. It is: say so with
    // `unsafe impl Send for Heap {}` and write down why that is sound.
    assert_impl!(Heap: Send);

    let (mut heap, region) = heap_of(256);
    let (first, _) = take(&mut heap, &region, 16, 8);
    let first = first.addr();
    let base = region.start().addr();
    let (heap, second) = std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let block = heap.allocate(layout(16, 8)).expect("room");
                (heap, block.addr())
            })
            .join()
            .expect("the thread allocated")
    });
    assert_eq!(first.get() - base, 0);
    assert_eq!(second.get() - base, 16);
    assert_eq!(heap.used_bytes(), 32);
}

// Everything at once.

/// A block in use, and the byte it was filled with.
struct Live {
    block: NonNull<u8>,
    layout: Layout,
    fill: u8,
}

impl Live {
    /// Whether every byte of the block still holds its fill.
    fn is_intact(&self) -> bool {
        // SAFETY: the block is `layout.size()` bytes that the heap
        // handed out and that the test filled; nothing has freed it.
        let bytes = unsafe { slice::from_raw_parts(self.block.as_ptr(), self.layout.size()) };
        bytes.iter().all(|&byte| byte == self.fill)
    }
}

/// Check the heap against the blocks the test holds: the free blocks and
/// the blocks in use must tile the region, with no overlap and no gap,
/// and no two free blocks may touch.
fn check(heap: &Heap, region: &Region, live: &[Live]) {
    let free = free_list(heap);
    for pair in free.windows(2) {
        assert!(
            pair[0].0 + pair[0].1 < pair[1].0,
            "the free blocks {:?} and {:?} are out of order, overlap, or touch and were not joined",
            pair[0],
            pair[1]
        );
    }
    for &(offset, size) in &free {
        assert!(offset % BLOCK == 0, "a free block at offset {offset}");
        assert!(
            size % BLOCK == 0 && size > 0,
            "a free block of {size} bytes"
        );
    }
    assert_eq!(heap.free_blocks(), free.len());
    assert_eq!(
        heap.free_bytes(),
        free.iter().map(|&(_, size)| size).sum::<usize>()
    );
    assert_eq!(
        heap.largest_free(),
        free.iter().map(|&(_, size)| size).max().unwrap_or(0)
    );

    let mut pieces: Vec<(usize, usize, &str)> = free
        .iter()
        .map(|&(offset, size)| (offset, size, "free"))
        .collect();
    for block in live {
        let offset = block.block.addr().get() - region.start().addr();
        pieces.push((offset, Heap::block_size(block.layout), "in use"));
    }
    pieces.sort_unstable();
    let mut end = 0;
    for (offset, size, what) in pieces {
        assert_eq!(
            offset, end,
            "the block at {offset} ({what}, {size} bytes) does not begin where the one before it ends"
        );
        end = offset + size;
    }
    assert_eq!(end, heap.capacity(), "the blocks do not add up to the heap");
}

#[test]
fn blocks_keep_their_bytes_through_a_long_run() {
    let (mut heap, region) = heap_of(64 * 1024);
    let mut rng = Rng::new(0x5eed_1e55);
    let mut live: Vec<Live> = Vec::new();
    let mut refused = 0;

    for step in 0..times(6000, 250) {
        let give_back = !live.is_empty() && (live.len() >= 150 || rng.below(100) < 45);
        if give_back {
            let block = live.swap_remove(rng.below(live.len()));
            assert!(
                block.is_intact(),
                "step {step}: a block in use was written by someone else"
            );
            // SAFETY: the block came from `allocate` with this layout
            // and leaves `live` here, so it is given back once.
            unsafe { heap.deallocate(block.block, block.layout) };
        } else {
            // Mostly small, sometimes large, now and then very large.
            let size = match rng.below(20) {
                0 => 1 + rng.below(6000),
                1..=5 => 1 + rng.below(400),
                _ => 1 + rng.below(64),
            };
            let align = [1, 2, 4, 8, 8, 16, 16, 32, 64, 128, 256, 4096][rng.below(12)];
            let layout = layout(size, align);
            match heap.allocate(layout) {
                Some(block) => {
                    assert_eq!(
                        block.addr().get() % align.max(BLOCK),
                        0,
                        "step {step}: a block for {layout:?} at {block:p}"
                    );
                    assert!(heap.owns(block.as_ptr()));
                    let fill = step as u8;
                    // SAFETY: the heap handed out `size` bytes at `block`.
                    unsafe { block.as_ptr().write_bytes(fill, size) };
                    live.push(Live {
                        block,
                        layout,
                        fill,
                    });
                }
                None => {
                    // A free block this large has an aligned place
                    // for the request wherever the block begins, so the
                    // refusal is only right when there is none.
                    assert!(
                        heap.largest_free() < Heap::block_size(layout) + align.max(BLOCK) - BLOCK,
                        "step {step}: {layout:?} was refused with a free block of {} bytes",
                        heap.largest_free()
                    );
                    refused += 1;
                }
            }
        }
        if step % 25 == 0 {
            check(&heap, &region, &live);
        }
    }
    // The conventions decide where every block goes, so they decide how
    // often this run finds the heap too full or too fragmented as well.
    if !cfg!(miri) {
        assert_eq!(
            refused, 66,
            "a heap that keeps the conventions refuses 66 requests of this run"
        );
    }

    // Give everything back, in an order of its own.
    while !live.is_empty() {
        let block = live.swap_remove(rng.below(live.len()));
        assert!(block.is_intact());
        // SAFETY: as above.
        unsafe { heap.deallocate(block.block, block.layout) };
        if live.len().is_multiple_of(16) {
            check(&heap, &region, &live);
        }
    }
    assert_eq!(
        free_list(&heap),
        [(0, 64 * 1024)],
        "everything was given back"
    );
    let (_, whole) = take(&mut heap, &region, 64 * 1024, 4096);
    assert_eq!(whole, 0, "and all of it can be used again as one block");
}

#[test]
fn every_order_of_giving_back_ends_in_one_block() {
    let (mut heap, region) = heap_of(16 * 1024);
    let mut rng = Rng::new(7);
    for order in 0..3 {
        let mut blocks: Vec<(NonNull<u8>, usize)> = (0..100)
            .map(|_| {
                let size = 1 + rng.below(120);
                (take(&mut heap, &region, size, 8).0, size)
            })
            .collect();
        match order {
            // From the first to the last: each joins the one before it.
            0 => {}
            // From the last to the first: each joins the one after it.
            1 => blocks.reverse(),
            // Shuffled: every case in turn.
            _ => {
                for i in (1..blocks.len()).rev() {
                    blocks.swap(i, rng.below(i + 1));
                }
            }
        }
        for (block, size) in blocks {
            give(&mut heap, block, size, 8);
        }
        assert_eq!(free_list(&heap), [(0, 16 * 1024)], "order {order}");
    }
}
