//! Milestone 7: a cache model, fed with the emulator's memory accesses.
//!
//! Run with `cargo test --test m7_cache`.
//!
//! The first half checks the cache by itself on traces small enough to
//! follow by hand. The second half runs programs on the emulator and
//! feeds what they touched to the cache.

use riscv_emu::{Access, AccessKind, Cache, CacheConfig, CacheStats, Cpu, Error};

const A0: u8 = 10;
const A1: u8 = 11;
const A2: u8 = 12;

fn cache(size: u32, line: u32, ways: u32) -> Cache {
    Cache::new(CacheConfig { size, line, ways }).expect("a possible shape")
}

/// Look up each address in turn: `h` for a hit, `m` for a miss.
fn pattern(cache: &mut Cache, addrs: &[u32]) -> String {
    addrs
        .iter()
        .map(|addr| if cache.access(*addr) { 'h' } else { 'm' })
        .collect()
}

fn load(addr: u32, size: u8) -> Access {
    Access {
        kind: AccessKind::Load,
        addr,
        size,
    }
}

fn store(addr: u32, size: u8) -> Access {
    Access {
        kind: AccessKind::Store,
        addr,
        size,
    }
}

// The shape.

#[test]
fn the_number_of_sets_follows_from_the_shape() {
    assert_eq!(cache(1024, 64, 1).sets(), 16, "direct-mapped");
    assert_eq!(cache(256, 64, 4).sets(), 1, "fully associative");
    assert_eq!(cache(64, 16, 2).sets(), 2);
    assert_eq!(cache(32 * 1024, 64, 8).sets(), 64);
    // The ways need not be a power of two; the sets must be.
    assert_eq!(cache(48 * 1024, 64, 12).sets(), 64);
    assert_eq!(cache(1, 1, 1).sets(), 1);
}

#[test]
fn an_impossible_shape_is_refused() {
    let new = |size, line, ways| Cache::new(CacheConfig { size, line, ways });
    assert!(new(1024, 0, 1).is_none(), "no bytes in a line");
    assert!(new(1024, 64, 0).is_none(), "no lines in a set");
    assert!(new(0, 64, 1).is_none(), "no room at all");
    assert!(new(1024, 48, 1).is_none(), "a line of 48 bytes");
    assert!(new(192, 64, 1).is_none(), "three sets");
    assert!(new(1000, 64, 1).is_none(), "a part of a line left over");
    assert!(new(64, 64, 2).is_none(), "half a set");
    assert!(new(32, 64, 1).is_none(), "smaller than one line");
}

// Hits and misses.

#[test]
fn the_first_touch_misses_and_the_second_hits() {
    let mut cache = cache(1024, 64, 1);
    assert_eq!(cache.stats(), CacheStats { hits: 0, misses: 0 });
    assert!(!cache.access(0x1000));
    assert!(cache.access(0x1000));
    assert_eq!(cache.stats(), CacheStats { hits: 1, misses: 1 });
}

#[test]
fn every_byte_of_a_line_is_in_the_same_line() {
    // Lines of 64 bytes: 0x1000 to 0x103f is one, 0x1040 starts the next.
    let mut cache = cache(1024, 64, 1);
    let addrs = [0x1000, 0x1001, 0x103f, 0x1040, 0x107f, 0x0fff];
    assert_eq!(pattern(&mut cache, &addrs), "mhhmhm");
}

#[test]
fn two_lines_fight_over_one_place_when_direct_mapped() {
    // Four lines of 16 bytes, one to a set. Addresses 0 and 64 are lines
    // 0 and 4, and 4 mod 4 = 0: the same set.
    let mut cache = cache(64, 16, 1);
    assert_eq!(pattern(&mut cache, &[0, 64, 0, 64, 0, 64]), "mmmmmm");
    assert_eq!(cache.stats(), CacheStats { hits: 0, misses: 6 });
}

#[test]
fn two_ways_end_the_fight() {
    // The same four lines as two sets of two. Lines 0 and 4 still share
    // set 0, and now it has room for both.
    let mut cache = cache(64, 16, 2);
    assert_eq!(pattern(&mut cache, &[0, 64, 0, 64, 0, 64]), "mmhhhh");
}

#[test]
fn sets_do_not_disturb_each_other() {
    // Lines 0 to 3 fill the four sets; line 4 pushes out only line 0.
    let mut cache = cache(64, 16, 1);
    let addrs = [0, 16, 32, 48, 64, 16, 32, 48, 0];
    assert_eq!(pattern(&mut cache, &addrs), "mmmmmhhhm");
}

#[test]
fn lines_of_one_set_are_told_apart_by_their_tag() {
    // Eight sets of two lines: a set comes round every 512 bytes, so
    // 0, 512 and 1024 are three lines of set 0.
    let mut cache = cache(1024, 64, 2);
    let addrs = [0, 512, 0, 512, 1024, 0, 512];
    assert_eq!(pattern(&mut cache, &addrs), "mmhhmmm");
    // The top of the address space is like anywhere else.
    assert_eq!(pattern(&mut cache, &[0xffff_ffc0, 0xffff_ffff]), "mh");
}

// Which line makes room.

#[test]
fn the_least_recently_used_line_makes_room() {
    // One set of two lines. A, B and C are three lines.
    let (a, b, c) = (0, 16, 32);
    let mut cache = cache(32, 16, 2);
    //            A  B  A  C  A  B  C  A
    let addrs = [a, b, a, c, a, b, c, a];
    // C pushes out B, not A: A was used more recently, though it came
    // first. Then B pushes out C, C pushes out A, and A pushes out B.
    assert_eq!(pattern(&mut cache, &addrs), "mmhmhmmm");
}

#[test]
fn a_hit_counts_as_a_use() {
    // One set of four lines, numbered by line.
    let mut cache = cache(256, 64, 4);
    let lines = [0, 1, 2, 3, 0, 4, 1, 0, 3, 2, 4];
    let addrs: Vec<u32> = lines.iter().map(|line| line * 64).collect();
    // 0 1 2 3 fill the set. The hit on 0 makes 1 the oldest, so 4 pushes
    // out 1; 1 pushes out 2; 0 and 3 are still there; 2 pushes out 4;
    // 4 pushes out 1.
    assert_eq!(pattern(&mut cache, &addrs), "mmmmhmmhhmm");
}

// Counting.

#[test]
fn the_miss_rate_is_misses_over_lookups() {
    let mut cache = cache(1024, 64, 1);
    assert_eq!(cache.stats().miss_rate(), 0.0, "nothing looked up yet");
    // 64 words in a row: four lines of sixteen.
    for addr in (0..256).step_by(4) {
        cache.access(addr);
    }
    assert_eq!(
        cache.stats(),
        CacheStats {
            hits: 60,
            misses: 4
        }
    );
    assert_eq!(cache.stats().miss_rate(), 0.0625);
    assert_eq!(CacheStats { hits: 3, misses: 1 }.miss_rate(), 0.25);
    assert_eq!(CacheStats { hits: 0, misses: 3 }.miss_rate(), 1.0);
}

// Traces.

#[test]
fn replay_looks_up_every_access() {
    let mut cache = cache(1024, 64, 1);
    cache.replay(&[
        load(0, 4),   // miss: line 0
        store(4, 4),  // hit: a store is looked up like a load
        load(64, 1),  // miss: line 1
        store(0, 2),  // hit
        load(124, 4), // hit: the last word of line 1
    ]);
    assert_eq!(cache.stats(), CacheStats { hits: 3, misses: 2 });
}

#[test]
fn an_access_across_two_lines_looks_up_both() {
    let mut cache = cache(1024, 64, 1);
    // Bytes 62 to 65: the end of line 0 and the start of line 1.
    cache.replay(&[load(62, 4)]);
    assert_eq!(cache.stats(), CacheStats { hits: 0, misses: 2 });
    // Two look-ups, two, one and one.
    cache.replay(&[store(62, 4), load(63, 2), load(63, 1), load(60, 4)]);
    assert_eq!(cache.stats(), CacheStats { hits: 6, misses: 2 });
}

#[test]
fn the_lower_line_is_looked_up_first() {
    // A cache of a single line: whichever line was looked up last is
    // the one it holds.
    let mut cache = cache(64, 64, 1);
    cache.replay(&[load(62, 4)]);
    assert!(cache.access(64), "line 1 was the second look-up");
    assert_eq!(cache.stats(), CacheStats { hits: 1, misses: 2 });
}

// What the emulator records.

fn boot(words: &[u32]) -> Cpu {
    let mut cpu = Cpu::new(64 * 1024);
    cpu.load_program(0, words).expect("the program fits");
    cpu
}

const LOADS_AND_STORES: [u32; 9] = [
    0x10000293, // addi t0, x0, 256
    0x00a2a023, // sw a0, 0(t0)
    0x00128303, // lb t1, 1(t0)
    0x0022d383, // lhu t2, 2(t0)
    0x00629323, // sh t1, 6(t0)
    0xfe628fa3, // sb t1, -1(t0)
    0x0042a503, // lw a0, 4(t0)
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

#[test]
fn nothing_is_recorded_until_tracing_is_turned_on() {
    let mut cpu = boot(&LOADS_AND_STORES);
    assert!(cpu.run(100).is_ok());
    assert_eq!(cpu.take_trace(), []);
}

#[test]
fn loads_and_stores_are_recorded_in_order() {
    let mut cpu = boot(&LOADS_AND_STORES);
    cpu.set_tracing(true);
    assert!(cpu.run(100).is_ok());
    assert_eq!(
        cpu.take_trace(),
        [
            store(256, 4),
            load(257, 1),
            load(258, 2),
            store(262, 2),
            store(255, 1),
            load(260, 4)
        ]
    );
}

#[test]
fn taking_the_trace_empties_it() {
    let mut cpu = boot(&LOADS_AND_STORES);
    cpu.set_tracing(true);
    for _ in 0..3 {
        cpu.step().expect("a good instruction");
    }
    assert_eq!(cpu.take_trace(), [store(256, 4), load(257, 1)]);
    assert_eq!(cpu.take_trace(), []);
    cpu.step().expect("a good instruction");
    assert_eq!(cpu.take_trace(), [load(258, 2)]);
    cpu.set_tracing(false);
    assert!(cpu.run(100).is_ok());
    assert_eq!(cpu.take_trace(), [], "tracing was off for the rest");
}

#[test]
fn only_the_data_of_instructions_is_recorded() {
    // Not the fetches, not what the write call reads, and not what the
    // test itself does to memory.
    let mut cpu = boot(&[
        0x10000593, // addi a1, x0, 256
        0x00400613, // addi a2, x0, 4
        0x04000893, // addi a7, x0, 64
        0x00000073, // ecall
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    cpu.set_tracing(true);
    cpu.mem_mut()
        .write_bytes(256, b"text")
        .expect("inside memory");
    assert!(cpu.run(100).is_ok());
    assert_eq!(cpu.output(), b"text");
    assert_eq!(cpu.take_trace(), []);
}

#[test]
fn an_access_that_fails_is_not_recorded() {
    let mut cpu = boot(&[
        0x00002283, // lw t0, 0(x0)
        0xffc02283, // lw t0, -4(x0)
    ]);
    cpu.set_tracing(true);
    assert_eq!(
        cpu.run(100),
        Err(Error::BadAccess {
            addr: 0xffff_fffc,
            len: 4
        })
    );
    assert_eq!(cpu.take_trace(), [load(0, 4)]);
}

// A matrix, walked two ways.
//
// The matrix is ROWS × COLS 32-bit words, row after row, from MATRIX on.
// Both programs add up every word; they differ only in the order. They
// take the matrix's address in a0, its rows in a1 and its columns in a2,
// and exit with the sum. `t3` to `t5` are x28 to x30.

const MATRIX: u32 = 0x1000;
const ROWS: u32 = 64;
const COLS: u32 = 64;

/// Row by row: each word is the next one in memory.
const BY_ROWS: [u32; 13] = [
    0x00000293, // addi t0, x0, 0         # sum = 0
    0x00058313, // addi t1, a1, 0         # rows left
    0x00060393, // addi t2, a2, 0         # row: words left in it
    0x00052e03, // lw t3, 0(a0)           # word:
    0x01c282b3, // add t0, t0, t3
    0x00450513, // addi a0, a0, 4         # on to the next word in memory
    0xfff38393, // addi t2, t2, -1
    0xfe0398e3, // bne t2, x0, -16        # to 12
    0xfff30313, // addi t1, t1, -1
    0xfe0312e3, // bne t1, x0, -28        # to 8
    0x00028513, // addi a0, t0, 0
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

/// Column by column: each word is a whole row further on in memory.
const BY_COLUMNS: [u32; 16] = [
    0x00000293, // addi t0, x0, 0         # sum = 0
    0x00261e93, // slli t4, a2, 2         # the bytes in a row
    0x00060393, // addi t2, a2, 0         # columns left
    0x00050f13, // addi t5, a0, 0         # column: p = its top word
    0x00058313, // addi t1, a1, 0         # words left in it
    0x000f2e03, // lw t3, 0(t5)           # word:
    0x01c282b3, // add t0, t0, t3
    0x01df0f33, // add t5, t5, t4         # down one row
    0xfff30313, // addi t1, t1, -1
    0xfe0318e3, // bne t1, x0, -16        # to 20
    0x00450513, // addi a0, a0, 4         # the top of the next column
    0xfff38393, // addi t2, t2, -1
    0xfc039ee3, // bne t2, x0, -36        # to 12
    0x00028513, // addi a0, t0, 0
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

/// Run `program` over the matrix and answer what it touched.
fn walk(program: &[u32]) -> Vec<Access> {
    let mut cpu = boot(program);
    for i in 0..ROWS * COLS {
        cpu.mem_mut()
            .write32(MATRIX + 4 * i, i)
            .expect("inside memory");
    }
    cpu.set_reg(A0, MATRIX);
    cpu.set_reg(A1, ROWS);
    cpu.set_reg(A2, COLS);
    cpu.set_tracing(true);
    // The words are 0, 1, …, 4095, and their sum is 4095 × 4096 / 2.
    assert_eq!(cpu.run(1_000_000), Ok(8_386_560));
    cpu.take_trace()
}

/// The misses of `trace` in a cache of this shape.
fn misses(trace: &[Access], size: u32, line: u32, ways: u32) -> u64 {
    let mut cache = cache(size, line, ways);
    cache.replay(trace);
    let stats = cache.stats();
    assert_eq!(stats.hits + stats.misses, trace.len() as u64);
    stats.misses
}

#[test]
fn both_walks_read_every_word_once() {
    let by_rows = walk(&BY_ROWS);
    let by_columns = walk(&BY_COLUMNS);
    assert_eq!(by_rows.len(), 4096);
    assert_eq!(by_columns.len(), 4096);
    for (k, access) in by_rows.iter().enumerate() {
        assert_eq!(*access, load(MATRIX + 4 * k as u32, 4));
    }
    for (k, access) in by_columns.iter().enumerate() {
        let (column, row) = (k as u32 / ROWS, k as u32 % ROWS);
        assert_eq!(*access, load(MATRIX + 4 * (row * COLS + column), 4));
    }
}

#[test]
fn by_rows_a_word_in_sixteen_misses() {
    // A line of 64 bytes holds sixteen words. Walking in memory order,
    // the first word of each line misses and brings in the next fifteen:
    // 4096 / 16 = 256 misses, however small or simple the cache.
    let trace = walk(&BY_ROWS);
    assert_eq!(misses(&trace, 4 * 1024, 64, 1), 256);
    assert_eq!(misses(&trace, 4 * 1024, 64, 4), 256);
    assert_eq!(misses(&trace, 32 * 1024, 64, 8), 256);
    assert_eq!(misses(&trace, 64, 64, 1), 256, "even one line is enough");
}

#[test]
fn by_rows_shorter_lines_miss_more() {
    // Lines of 16 bytes hold four words: one word in four misses.
    let trace = walk(&BY_ROWS);
    assert_eq!(misses(&trace, 4 * 1024, 16, 1), 1024);
}

#[test]
fn by_columns_every_word_misses_when_its_lines_crowd_into_a_few_sets() {
    // A row is 256 bytes, four lines, so each step down a column lands
    // four lines further on: a column touches 64 lines, every fourth
    // one. Direct-mapped, 4 KiB is 64 sets, and lines four apart fall
    // into only 16 of them, four lines to a set with room for one. By
    // the time the walk is back at the top for the next column, the line
    // it wants has been pushed out. Four ways do not help: then there
    // are 16 sets, the column uses 4 of them, and 16 lines want the 4
    // places of each.
    let trace = walk(&BY_COLUMNS);
    assert_eq!(misses(&trace, 4 * 1024, 64, 1), 4096);
    assert_eq!(misses(&trace, 4 * 1024, 64, 4), 4096);
}

#[test]
fn by_columns_every_word_misses_when_a_column_is_larger_than_the_cache() {
    // 2 KiB is 32 lines and a column touches 64: no arrangement can keep
    // them, not even one set where any line may go anywhere.
    let trace = walk(&BY_COLUMNS);
    assert_eq!(misses(&trace, 2 * 1024, 64, 32), 4096);
}

#[test]
fn by_columns_one_set_of_64_lines_keeps_a_whole_column() {
    // 4 KiB again, as a single set. The 64 lines of a column all stay,
    // and the next fifteen columns run through the same lines: only one
    // column in sixteen misses. Same size as above, a sixteenth of the
    // misses: the trouble there was the crowding, not the room.
    let trace = walk(&BY_COLUMNS);
    assert_eq!(misses(&trace, 4 * 1024, 64, 64), 256);
}

#[test]
fn by_columns_is_as_good_as_by_rows_when_the_matrix_fits() {
    // 32 KiB holds all 256 lines: each misses once, the first time.
    let trace = walk(&BY_COLUMNS);
    assert_eq!(misses(&trace, 32 * 1024, 64, 8), 256);
    assert_eq!(misses(&trace, 16 * 1024, 64, 1), 256);
}

#[test]
fn the_order_changes_the_miss_rate_and_not_the_work() {
    let mut by_rows = cache(4 * 1024, 64, 4);
    by_rows.replay(&walk(&BY_ROWS));
    let mut by_columns = cache(4 * 1024, 64, 4);
    by_columns.replay(&walk(&BY_COLUMNS));
    assert_eq!(by_rows.stats().miss_rate(), 0.0625);
    assert_eq!(by_columns.stats().miss_rate(), 1.0);
}
