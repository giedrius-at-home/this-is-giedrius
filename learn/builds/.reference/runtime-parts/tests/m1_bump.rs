//! Milestone 1: a bump allocator over a fixed buffer.
//!
//! Run with `cargo test --test m1_bump`.

mod common;

use std::alloc::Layout;
use std::cell::Cell;

use runtime_parts::alloc::{Bump, align_up};

/// A buffer that starts on a multiple of 64, so that the padding the
/// tests expect does not depend on where the buffer happens to be.
#[repr(C, align(64))]
struct Buffer<const N: usize>([u8; N]);

impl<const N: usize> Buffer<N> {
    fn new() -> Self {
        Buffer([0xaa; N])
    }
}

/// Put `value` in an arena that must have room for it.
#[allow(clippy::mut_from_ref)]
fn put<'a, T>(arena: &'a Bump<'_>, value: T) -> &'a mut T {
    match arena.alloc(value) {
        Ok(place) => place,
        Err(_) => panic!("the arena has room for this value"),
    }
}

/// The address a reference points to.
fn addr<T: ?Sized>(value: &T) -> usize {
    (value as *const T).addr()
}

// Rounding an address up.

#[test]
fn an_aligned_address_stays_where_it_is() {
    assert_eq!(align_up(0, 8), Some(0));
    assert_eq!(align_up(8, 8), Some(8));
    assert_eq!(align_up(0x1000, 4096), Some(0x1000));
    assert_eq!(align_up(12345, 1), Some(12345));
}

#[test]
fn an_address_is_rounded_up_to_the_next_multiple() {
    assert_eq!(align_up(1, 8), Some(8));
    assert_eq!(align_up(7, 8), Some(8));
    assert_eq!(align_up(9, 8), Some(16));
    // The example of the lesson on unsafe Rust: a u64 at 0x1005.
    assert_eq!(align_up(0x1005, 8), Some(0x1008));
    assert_eq!(align_up(0x1001, 4096), Some(0x2000));
    assert_eq!(align_up(17, 16), Some(32));
    assert_eq!(align_up(3, 2), Some(4));
}

#[test]
fn rounding_past_the_top_of_the_address_space_is_refused() {
    assert_eq!(align_up(usize::MAX, 8), None, "it must not wrap to 0");
    assert_eq!(align_up(usize::MAX - 6, 8), None);
    assert_eq!(align_up(usize::MAX - 7, 8), Some(usize::MAX - 7));
    assert_eq!(align_up(usize::MAX, 1), Some(usize::MAX));
}

// The arena.

#[test]
fn a_new_arena_is_empty() {
    let mut buffer = Buffer::<256>::new();
    let arena = Bump::new(&mut buffer.0);
    assert_eq!(arena.capacity(), 256);
    assert_eq!(arena.used(), 0);
    assert_eq!(arena.remaining(), 256);
}

#[test]
fn a_value_is_moved_into_the_buffer() {
    let mut buffer = Buffer::<64>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);
    let number = put(&arena, 0x1122_3344_5566_7788_u64);
    assert_eq!(*number, 0x1122_3344_5566_7788);
    assert_eq!(addr(number), start, "the first value starts the buffer");
    *number += 1;
    assert_eq!(*number, 0x1122_3344_5566_7789);
    assert_eq!(arena.used(), 8);
    assert_eq!(arena.remaining(), 56);
}

#[test]
fn each_value_is_padded_to_its_own_alignment() {
    let mut buffer = Buffer::<64>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);

    // Offset 0, one byte.
    let a = put(&arena, 1_u8);
    assert_eq!((addr(a) - start, arena.used()), (0, 1));
    // A u32 goes to the next multiple of 4: three bytes of padding.
    let b = put(&arena, 2_u32);
    assert_eq!((addr(b) - start, arena.used()), (4, 8));
    // Another byte needs no padding.
    let c = put(&arena, 3_u8);
    assert_eq!((addr(c) - start, arena.used()), (8, 9));
    // A u64 goes to the next multiple of 8: seven bytes of padding.
    let d = put(&arena, 4_u64);
    assert_eq!((addr(d) - start, arena.used()), (16, 24));
    // A u16 follows at once.
    let e = put(&arena, 5_u16);
    assert_eq!((addr(e) - start, arena.used()), (24, 26));
    // A u128 is aligned to 16 on ARM64 and x86-64.
    let f = put(&arena, 6_u128);
    assert_eq!(addr(f) % align_of::<u128>(), 0);
    assert_eq!((addr(f) - start, arena.used()), (32, 48));

    // All six are alive together and none has overwritten another.
    assert_eq!((*a, *b, *c, *d, *e, *f), (1, 2, 3, 4, 5, 6));
    assert_eq!(arena.remaining(), 16);
}

#[test]
fn the_address_is_aligned_not_the_offset() {
    // This buffer starts one byte after a multiple of 64. A u64 at
    // offset 0 or 8 of it would be misaligned: the first address that is
    // a multiple of 8 lies at offset 7.
    let mut buffer = Buffer::<64>::new();
    let odd = &mut buffer.0[1..];
    let start = addr(odd);
    assert_eq!(start % 8, 1);
    let arena = Bump::new(odd);
    assert_eq!(arena.capacity(), 63);

    let number = put(&arena, 7_u64);
    assert_eq!(addr(number) % 8, 0, "a u64 must lie at a multiple of 8");
    assert_eq!(addr(number) - start, 7);
    assert_eq!(arena.used(), 15);
    let word = put(&arena, 9_u32);
    assert_eq!(addr(word) % 4, 0);
    assert_eq!(
        addr(word) - start,
        15,
        "address 16 of the buffer is a multiple of 4"
    );
    assert_eq!(arena.used(), 19);
    assert_eq!((*number, *word), (7, 9));
}

#[test]
fn a_large_alignment_is_kept() {
    #[repr(align(32))]
    struct Wide(u8);

    let mut buffer = Buffer::<128>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);
    let _ = put(&arena, 1_u8);
    let wide = put(&arena, Wide(9));
    assert_eq!(addr(wide) - start, 32);
    assert_eq!(wide.0, 9);
    assert_eq!(
        arena.used(),
        64,
        "a Wide is 32 bytes: its size is a multiple of its alignment"
    );

    let line = arena
        .alloc_layout(Layout::from_size_align(10, 64).unwrap())
        .expect("room");
    assert_eq!(line.addr().get() - start, 64);
    assert_eq!(arena.used(), 74);
}

#[test]
fn a_full_arena_gives_the_value_back_and_changes_nothing() {
    let mut buffer = Buffer::<16>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(arena.alloc(1_u64).is_ok());
    assert!(arena.alloc(2_u64).is_ok());
    assert_eq!(arena.remaining(), 0);

    assert_eq!(
        arena.alloc(3_u64).err(),
        Some(3),
        "no room: the value comes back"
    );
    let text = String::from("kept");
    let Err(back) = arena.alloc(text) else {
        panic!("a String is 24 bytes and nothing is left");
    };
    assert_eq!(back, "kept", "the value is returned, not lost");
    assert_eq!(arena.used(), 16);
}

#[test]
fn a_request_that_fails_after_padding_uses_no_padding() {
    let mut buffer = Buffer::<16>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(arena.alloc(1_u8).is_ok());
    // Two u64 would go to offset 8 and end at 24: too far.
    assert!(arena.alloc([0_u64; 2]).is_err());
    assert_eq!(
        arena.used(),
        1,
        "a refusal must leave the mark where it was"
    );
    // So the 15 bytes are still there for something that fits.
    assert!(arena.alloc([7_u8; 15]).is_ok());
    assert_eq!(arena.remaining(), 0);
    assert!(arena.alloc(1_u8).is_err());
}

#[test]
fn a_request_fits_exactly_or_not_at_all() {
    let mut buffer = Buffer::<32>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(
        arena.alloc([0_u8; 33]).is_err(),
        "33 bytes do not fit in 32"
    );
    assert_eq!(arena.used(), 0);
    assert!(arena.alloc([0_u8; 32]).is_ok(), "32 bytes fit in 32");
    assert_eq!(arena.remaining(), 0);
}

#[test]
fn a_size_that_overflows_is_refused_without_a_panic() {
    let mut buffer = Buffer::<64>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(arena.alloc(1_u8).is_ok());
    // The largest layout there is: adding its size to any address of the
    // buffer passes the top of the address space.
    let huge = Layout::from_size_align(isize::MAX as usize - 7, 8).unwrap();
    assert_eq!(arena.alloc_layout(huge), None);
    let huge = Layout::from_size_align(isize::MAX as usize, 1).unwrap();
    assert_eq!(arena.alloc_layout(huge), None);
    assert_eq!(arena.used(), 1);
}

#[test]
fn a_request_of_no_bytes_always_succeeds_and_uses_nothing() {
    let mut buffer = Buffer::<8>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(arena.alloc([1_u8; 8]).is_ok());
    assert_eq!(arena.remaining(), 0);

    // The arena is full, and a value of no bytes still has a place.
    assert!(arena.alloc(()).is_ok());
    let empty = put(&arena, [0_u64; 0]);
    assert_eq!(addr(empty) % 8, 0, "even a reference to nothing is aligned");
    let nothing = arena
        .alloc_layout(Layout::from_size_align(0, 64).unwrap())
        .expect("no bytes always fit");
    assert_eq!(nothing.addr().get() % 64, 0);
    assert_eq!(arena.alloc_slice::<u32>(&[]).map(|s| s.len()), Some(0));
    assert_eq!(arena.used(), 8);

    // And in an arena that is not full, it moves nothing.
    let mut buffer = Buffer::<8>::new();
    let arena = Bump::new(&mut buffer.0);
    assert!(arena.alloc(1_u8).is_ok());
    assert!(arena.alloc([0_u64; 0]).is_ok());
    assert_eq!(arena.used(), 1, "no bytes, so no padding either");
}

#[test]
fn an_arena_over_no_buffer_refuses_everything_but_nothing() {
    let mut none: [u8; 0] = [];
    let arena = Bump::new(&mut none);
    assert_eq!(arena.capacity(), 0);
    assert!(arena.alloc(1_u8).is_err());
    assert!(arena.alloc(()).is_ok());
    assert_eq!(arena.used(), 0);
}

#[test]
fn a_slice_is_copied_into_the_arena() {
    let mut buffer = Buffer::<64>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);
    let _ = arena.alloc(1_u8);
    let source = [10_u32, 20, 30, 40, 50];
    let copy = arena.alloc_slice(&source).expect("room for five u32");
    assert_eq!(copy, &source);
    assert_eq!(addr(copy) - start, 4);
    assert_eq!(arena.used(), 24);
    copy[0] = 11;
    assert_eq!(source[0], 10, "the arena holds a copy");
    assert_eq!(copy, &[11, 20, 30, 40, 50]);
    // Eleven more u32 need 44 bytes and 40 are left.
    assert!(arena.alloc_slice(&[0_u32; 11]).is_none());
    assert_eq!(arena.used(), 24);
    assert!(arena.alloc_slice(&[0_u32; 10]).is_some());
}

#[test]
fn words_are_interned_one_after_another() {
    let text = "een arena geeft geheugen uit en neemt het in één keer terug";
    let mut buffer = Buffer::<128>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);

    let words: Vec<&str> = text
        .split(' ')
        .map(|word| arena.alloc_str(word).expect("room for a word"))
        .collect();
    assert_eq!(words.join(" "), text);

    // A str has an alignment of 1, so the words lie end to end from the
    // start of the buffer, and the bytes used are the bytes of the text
    // less its eleven spaces.
    let mut expected = start;
    for word in &words {
        assert_eq!(
            addr(*word),
            expected,
            "{word:?} is not where the last one ended"
        );
        expected += word.len();
    }
    assert_eq!(arena.used(), text.len() - 11);
    assert!(text.len() > text.chars().count(), "é takes two bytes");
}

#[test]
fn live_values_never_overlap() {
    let mut buffer = Buffer::<4096>::new();
    let start = addr(&buffer.0);
    let arena = Bump::new(&mut buffer.0);

    // Values of four types, each written with a pattern of its own.
    let mut bytes = Vec::new();
    let mut words = Vec::new();
    let mut longs = Vec::new();
    let mut slices = Vec::new();
    let mut ranges = Vec::new();
    for round in 0..40_usize {
        let byte = put(&arena, round as u8);
        ranges.push((addr(byte), 1));
        bytes.push(byte);
        let word = put(&arena, round as u32 * 1000);
        ranges.push((addr(word), 4));
        words.push(word);
        let long = put(&arena, round as u64 * 1_000_000);
        ranges.push((addr(long), 8));
        longs.push(long);
        let slice = arena
            .alloc_slice(&[round as u16; 5][..1 + round % 5])
            .expect("room");
        ranges.push((addr(slice), 2 * (1 + round % 5)));
        slices.push(slice);
    }

    // In the order they were made, each starts at or after the end of
    // the one before, and all of them lie inside the buffer.
    let mut end = start;
    for &(at, size) in &ranges {
        assert!(at >= end, "a value at {at:#x} overlaps the one before it");
        end = at + size;
    }
    assert!(end <= start + 4096);
    assert_eq!(end - start, arena.used());

    // And every value still holds what was written to it.
    for round in 0..40_usize {
        assert_eq!(*bytes[round], round as u8);
        assert_eq!(*words[round], round as u32 * 1000);
        assert_eq!(*longs[round], round as u64 * 1_000_000);
        assert_eq!(slices[round], &[round as u16; 5][..1 + round % 5]);
    }
}

#[test]
fn reset_frees_everything_at_once() {
    let mut buffer = Buffer::<64>::new();
    let start = addr(&buffer.0);
    let mut arena = Bump::new(&mut buffer.0);
    for round in 0..100_u64 {
        // Without the reset, the eighth round would find the arena full.
        for i in 0..8 {
            let value = put(&arena, round * 10 + i);
            assert_eq!(*value, round * 10 + i);
            assert_eq!(addr(value) - start, 8 * i as usize);
        }
        assert!(arena.alloc(0_u64).is_err());
        arena.reset();
        assert_eq!((arena.used(), arena.remaining()), (0, 64));
    }
}

#[test]
fn the_arena_runs_no_destructors() {
    /// Counts its own drops.
    struct Noisy<'a>(&'a Cell<usize>);

    impl Drop for Noisy<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    let drops = Cell::new(0);
    let mut buffer = Buffer::<256>::new();
    {
        let mut arena = Bump::new(&mut buffer.0);
        for _ in 0..5 {
            put(&arena, Noisy(&drops));
        }
        arena.reset();
        put(&arena, Noisy(&drops));
    }
    assert_eq!(
        drops.get(),
        0,
        "an arena forgets its values: it must never drop one"
    );

    // A value that does not fit is handed back, and dropping it then is
    // the caller's doing.
    let mut small = Buffer::<4>::new();
    let arena = Bump::new(&mut small.0);
    drop(arena.alloc(Noisy(&drops)));
    assert_eq!(drops.get(), 1);
}

#[test]
fn the_buffer_is_usable_again_when_the_arena_is_gone() {
    let mut buffer = Buffer::<16>::new();
    {
        let arena = Bump::new(&mut buffer.0);
        let value = put(&arena, 0x0102_0304_u32);
        *value = 0x0a0b_0c0d;
    }
    // The arena borrowed the buffer and wrote the value into it.
    assert_eq!(
        u32::from_ne_bytes(buffer.0[..4].try_into().unwrap()),
        0x0a0b_0c0d
    );
    assert_eq!(
        buffer.0[4], 0xaa,
        "and nothing beyond the value was written"
    );
}
