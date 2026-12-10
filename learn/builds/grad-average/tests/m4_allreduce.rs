//! Milestone 4: all-reduce through one rank, by a tree and by a ring,
//! over channels and over TCP. `cargo test --test m4_allreduce`

mod common;

use std::io;
use std::time::Duration;

use common::{bits, on_ranks, sent, values, within};
use grad_average::transport::LINK_LIMIT;
use grad_average::{
    Algorithm, Counters, Transport, Wire, all_reduce, chunk, in_memory, tcp_mesh,
    tcp_mesh_with_limit,
};

const ALL: [Algorithm; 3] = [Algorithm::OneRank, Algorithm::Tree, Algorithm::Ring];

/// Every rank of `p` all-reduces its `values(seed, r, n)`: what each ends
/// with, and its counters.
fn reduce<T: Transport + 'static>(
    transports: Vec<T>,
    n: usize,
    seed: u64,
    algorithm: Algorithm,
) -> Vec<(Vec<f32>, Counters)> {
    on_ranks(transports, move |mut t| {
        let mut v = values(seed, t.rank(), n);
        all_reduce(&mut t, &mut v, algorithm, Wire::F32).expect("the all-reduce");
        (v, t.counters())
    })
}

fn on_channels(p: usize, n: usize, seed: u64, algorithm: Algorithm) -> Vec<(Vec<f32>, Counters)> {
    within("an all-reduce over channels", move || {
        reduce(in_memory(p), n, seed, algorithm)
    })
}

fn on_tcp(p: usize, n: usize, seed: u64, algorithm: Algorithm) -> Vec<(Vec<f32>, Counters)> {
    within("an all-reduce over TCP", move || {
        reduce(
            tcp_mesh(p).expect("a mesh on 127.0.0.1"),
            n,
            seed,
            algorithm,
        )
    })
}

/// The sum through one rank: rank order.
fn one_rank_sum(p: usize, n: usize, seed: u64) -> Vec<f32> {
    let mut sum = values(seed, 0, n);
    for r in 1..p {
        for (a, b) in sum.iter_mut().zip(values(seed, r, n)) {
            *a += b;
        }
    }
    sum
}

/// The sum down the binomial tree: in the round of s, rank r − s adds
/// rank r's vector to its own, for s ≤ r < 2s.
fn tree_sum(p: usize, n: usize, seed: u64) -> Vec<f32> {
    let mut v: Vec<Vec<f32>> = (0..p).map(|r| values(seed, r, n)).collect();
    let mut s = p.next_power_of_two() / 2;
    while s >= 1 {
        for r in s..(2 * s).min(p) {
            let from = v[r].clone();
            for (a, b) in v[r - s].iter_mut().zip(from) {
                *a += b;
            }
        }
        s /= 2;
    }
    v.swap_remove(0)
}

/// The sum round the ring: chunk c added in the order c, c + 1, …,
/// c + P − 1 (mod P).
fn ring_sum(p: usize, n: usize, seed: u64) -> Vec<f32> {
    let v: Vec<Vec<f32>> = (0..p).map(|r| values(seed, r, n)).collect();
    let mut sum = vec![0.0; n];
    for c in 0..p {
        for i in c * n / p..(c + 1) * n / p {
            let mut s = v[c][i];
            for k in 1..p {
                s += v[(c + k) % p][i];
            }
            sum[i] = s;
        }
    }
    sum
}

#[test]
fn chunks_are_floor_of_c_n_over_p() {
    assert_eq!(
        (0..3).map(|c| chunk(c, 3, 10)).collect::<Vec<_>>(),
        [0..3, 3..6, 6..10]
    );
    assert_eq!(
        (0..4).map(|c| chunk(c, 4, 2)).collect::<Vec<_>>(),
        [0..0, 0..1, 1..1, 1..2]
    );
    assert_eq!(chunk(7, 8, 9352), 8183..9352);
}

#[test]
fn a_group_of_one_sends_nothing() {
    for algorithm in ALL {
        let out = on_channels(1, 5, 1, algorithm);
        assert_eq!(out[0].0, values(1, 0, 5));
        assert_eq!(out[0].1, Counters::default());
    }
}

#[test]
fn a_group_of_one_still_rounds_to_the_wire() {
    // Every rank rounds its own vector to the wire first, a group of one
    // too: one rank in half precision trains on what many would round.
    for algorithm in ALL {
        let (v, counters) = within("a group of one in half precision", move || {
            let mut t = in_memory(1).pop().expect("a rank");
            let mut v = vec![1.0, 2049.0, 1e-9, 70_000.0];
            all_reduce(&mut t, &mut v, algorithm, Wire::Half).expect("the all-reduce");
            (v, t.counters())
        });
        assert_eq!(
            bits(&v),
            bits(&[1.0, 2048.0, 0.0, f32::INFINITY]),
            "{algorithm:?}: each value rounded to the nearest half"
        );
        assert_eq!(counters, Counters::default(), "{algorithm:?}: nothing sent");
    }
}

#[test]
fn through_one_rank_the_sum_is_in_rank_order() {
    for p in 2..=6 {
        let n = 10;
        let out = on_channels(p, n, 2, Algorithm::OneRank);
        let want = bits(&one_rank_sum(p, n, 2));
        for (r, (v, c)) in out.iter().enumerate() {
            assert_eq!(bits(v), want, "P = {p}, rank {r}");
            let (messages, received) = if r == 0 { (p - 1, p - 1) } else { (1, 1) };
            assert_eq!(
                c.sent_messages, messages as u64,
                "P = {p}, rank {r}'s messages"
            );
            assert_eq!(
                c.sent_bytes,
                messages as u64 * 40,
                "P = {p}, rank {r}'s bytes"
            );
            assert_eq!(c.received_messages, received as u64);
        }
    }
}

/// What each rank of a binomial tree of p sends: one vector up, and one
/// down for every s with r < s and r + s < p.
fn tree_messages(p: usize) -> Vec<u64> {
    (0..p)
        .map(|r| {
            let up = u64::from(r > 0);
            let mut down = 0;
            let mut s = 1;
            while s < p {
                down += u64::from(r < s && r + s < p);
                s *= 2;
            }
            up + down
        })
        .collect()
}

#[test]
fn the_tree_is_binomial() {
    assert_eq!(tree_messages(8), [3, 3, 2, 2, 1, 1, 1, 1]);
    assert_eq!(tree_messages(6), [3, 3, 1, 1, 1, 1]);
    for p in 2..=9 {
        let n = 12;
        let out = on_channels(p, n, 3, Algorithm::Tree);
        let want = bits(&tree_sum(p, n, 3));
        let counts = tree_messages(p);
        for (r, (v, c)) in out.iter().enumerate() {
            assert_eq!(
                bits(v),
                want,
                "P = {p}, rank {r}: the tree's order of additions"
            );
            assert_eq!(
                (c.sent_messages, c.sent_bytes),
                (counts[r], counts[r] * 48),
                "P = {p}, rank {r}: whole vectors, up once and down the tree"
            );
        }
        let rounds = p.next_power_of_two().trailing_zeros() as u64;
        assert_eq!(out[0].1.sent_messages, rounds, "the root sends ⌈log₂ P⌉");
        let total: u64 = out.iter().map(|(_, c)| c.sent_messages).sum();
        assert_eq!(total, 2 * (p as u64 - 1), "2(P − 1) vectors in all");
    }
}

/// The bytes rank r of a ring sends: the chunks (r − s) and (r + 1 − s)
/// for s = 0 to P − 2, 4 bytes a value.
fn ring_bytes(p: usize, n: usize, r: usize) -> u64 {
    let len = |c: usize| ((c + 1) * n / p - c * n / p) as u64;
    (0..p - 1)
        .map(|s| len((r + p - s) % p) + len((r + 1 + p - s) % p))
        .sum::<u64>()
        * 4
}

#[test]
fn the_ring_sends_chunks_and_sums_each_in_its_own_order() {
    for p in 2..=8 {
        for n in [840, 10, 3, 0] {
            let out = on_channels(p, n, 4, Algorithm::Ring);
            let want = bits(&ring_sum(p, n, 4));
            for (r, (v, c)) in out.iter().enumerate() {
                assert_eq!(bits(v), want, "P = {p}, n = {n}, rank {r}");
                assert_eq!(
                    c.sent_messages,
                    2 * (p as u64 - 1),
                    "P = {p}, n = {n}: 2(P − 1) messages, empty ones too"
                );
                assert_eq!(
                    c.sent_bytes,
                    ring_bytes(p, n, r),
                    "P = {p}, n = {n}, rank {r}: chunks, not vectors"
                );
                assert_eq!(
                    c.received_bytes,
                    ring_bytes(p, n, (r + p - 1) % p),
                    "what rank r − 1 sent"
                );
            }
            if n == 840 {
                let each = 2 * (p as u64 - 1) * (840 / p as u64) * 4;
                assert!(
                    out.iter().all(|(_, c)| c.sent_bytes == each),
                    "2(P − 1)·n/P when P divides n"
                );
            }
        }
    }
}

#[test]
fn every_algorithm_leaves_the_same_bits_on_every_rank() {
    for algorithm in ALL {
        for p in [3, 5, 7] {
            let out = on_channels(p, 101, 5, algorithm);
            for (r, (v, _)) in out.iter().enumerate() {
                assert_eq!(bits(v), bits(&out[0].0), "{algorithm:?}, P = {p}, rank {r}");
            }
        }
    }
}

#[test]
fn the_lessons_megabyte_on_four_and_eight_ranks() {
    // 262 144 floats, 1 MiB: the busiest rank of the ring sends 1.5 MiB at
    // P = 4 and 1.75 at 8; the tree's root 2 and 3; the one rank 3 and 7.
    const MIB: u64 = 1 << 20;
    let n = 262_144;
    for (p, ring, tree, one) in [
        (4, 3 * MIB / 2, 2 * MIB, 3 * MIB),
        (8, 7 * MIB / 4, 3 * MIB, 7 * MIB),
    ] {
        let busiest = |a: Algorithm| {
            let out = on_channels(p, n, 6, a);
            let all: u64 = out.iter().map(|(_, c)| c.sent_bytes).sum();
            assert_eq!(all, 2 * (p as u64 - 1) * MIB, "{a:?}: 2(P − 1)·n in all");
            out.iter().map(|(_, c)| c.sent_bytes).max().unwrap()
        };
        assert_eq!(busiest(Algorithm::Ring), ring, "ring, P = {p}");
        assert_eq!(busiest(Algorithm::Tree), tree, "tree, P = {p}");
        assert_eq!(busiest(Algorithm::OneRank), one, "one rank, P = {p}");
    }
}

#[test]
fn tcp_gives_the_bits_and_the_counts_of_the_channels() {
    for algorithm in ALL {
        for p in 1..=5 {
            let tcp = on_tcp(p, 37, 7, algorithm);
            let mem = on_channels(p, 37, 7, algorithm);
            for r in 0..p {
                assert_eq!(
                    bits(&tcp[r].0),
                    bits(&mem[r].0),
                    "{algorithm:?}, P = {p}, rank {r}"
                );
                assert_eq!(
                    tcp[r].1, mem[r].1,
                    "{algorithm:?}, P = {p}, rank {r}: payload only is counted"
                );
            }
        }
    }
}

#[test]
fn a_ring_of_large_messages_over_tcp_does_not_deadlock() {
    // Every rank sends 1 MB before it receives: far more than a socket's
    // buffer holds, so a send that waits for the reader never returns.
    let n = 3 * 262_144;
    let out = on_tcp(3, n, 8, Algorithm::Ring);
    let want = bits(&ring_sum(3, n, 8));
    for (v, _) in &out {
        assert!(bits(v) == want, "the sum of 3 MB vectors");
    }
    assert_eq!(sent(&[out[0].1]), [(4, 4 * 262_144 * 4)]);
}

#[test]
fn a_transport_refuses_itself_and_strangers() {
    within("refusals", || {
        let mut mesh = tcp_mesh(2).expect("a mesh");
        let mut a = mesh.swap_remove(0);
        assert_eq!(
            a.send(0, &[1]).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            a.send(2, &[1]).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(a.recv(5).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            a.counters(),
            Counters::default(),
            "a refused send is not counted"
        );
        assert_eq!((a.rank(), a.size()), (0, 2));
    });
}

#[test]
fn a_send_never_waits_for_its_reader() {
    // Both ranks send 32 MB before either receives: more than the two
    // sockets' buffers hold, so a send that writes to the socket itself
    // waits for a reader that is waiting too.
    let big = 32 << 20;
    let got = within("two large sends", move || {
        on_ranks(tcp_mesh(2).expect("a mesh"), move |mut t| {
            let other = 1 - t.rank();
            t.send(other, &vec![t.rank() as u8 + 1; big]).unwrap();
            let got = t.recv(other).unwrap();
            (got.len(), got.iter().all(|&b| b as usize == other + 1))
        })
    });
    assert_eq!(got, [(big, true), (big, true)]);
}

#[test]
fn every_tcp_link_has_nodelay_and_both_timeouts() {
    within("the options of a mesh", || {
        let mesh = tcp_mesh(3).expect("a mesh");
        for t in &mesh {
            let r = t.rank();
            assert!(t.stream(r).is_none(), "rank {r} has no link to itself");
            assert!(t.stream(3).is_none(), "nor to a rank that does not exist");
            for peer in (0..3).filter(|&p| p != r) {
                let s = t
                    .stream(peer)
                    .unwrap_or_else(|| panic!("rank {r} has no link to {peer}"));
                assert!(
                    s.nodelay().expect("TCP_NODELAY"),
                    "rank {r} to {peer}: TCP_NODELAY, or Nagle holds back small messages"
                );
                assert_eq!(
                    s.read_timeout().expect("a read timeout"),
                    Some(LINK_LIMIT),
                    "rank {r} to {peer}: a read gives up after LINK_LIMIT"
                );
                assert_eq!(
                    s.write_timeout().expect("a write timeout"),
                    Some(LINK_LIMIT),
                    "rank {r} to {peer}: a write gives up after LINK_LIMIT"
                );
            }
        }
        let limit = Duration::from_millis(250);
        let short = tcp_mesh_with_limit(2, limit).expect("a mesh");
        let s = short[1].stream(0).expect("a link");
        assert_eq!(
            s.read_timeout().unwrap(),
            Some(limit),
            "the mesh's own limit"
        );
        assert_eq!(s.write_timeout().unwrap(), Some(limit));
    });
}

#[test]
fn a_tcp_partner_that_stays_and_sends_nothing_is_a_timeout_not_a_hang() {
    // Rank 1 keeps its connections open and sends nothing: only a read
    // timeout on the socket brings rank 0 back. A limit of 300 ms keeps the
    // test short; without any timeout the guard fails it after 30 s.
    let (alone, reduced) = within("a rank waiting for a silent partner", || {
        let mut mesh = tcp_mesh_with_limit(2, Duration::from_millis(300)).expect("a mesh");
        let silent = mesh.pop().expect("rank 1");
        let mut zero = mesh.pop().expect("rank 0");
        let alone = zero.recv(1).expect_err("nothing came").kind();
        let mut v = vec![1.0; 8];
        let reduced = all_reduce(&mut zero, &mut v, Algorithm::Ring, Wire::F32)
            .expect_err("half a ring")
            .kind();
        drop(silent);
        (alone, reduced)
    });
    assert_eq!(
        alone,
        io::ErrorKind::TimedOut,
        "a recv with nothing to read"
    );
    assert_eq!(reduced, io::ErrorKind::TimedOut, "an all-reduce alone");
}

#[test]
fn tcp_carries_empty_and_ordered_messages() {
    within("messages over TCP", || {
        let mut mesh = tcp_mesh(3).expect("a mesh");
        let mut c = mesh.pop().unwrap();
        let mut b = mesh.pop().unwrap();
        let mut a = mesh.pop().unwrap();
        a.send(2, &[1, 2, 3]).unwrap();
        a.send(2, &[]).unwrap();
        a.send(2, &[4]).unwrap();
        b.send(2, &[9; 70_000]).unwrap();
        assert_eq!(c.recv(1).unwrap(), vec![9; 70_000]);
        assert_eq!(c.recv(0).unwrap(), [1, 2, 3]);
        assert_eq!(c.recv(0).unwrap(), Vec::<u8>::new());
        assert_eq!(c.recv(0).unwrap(), [4]);
        assert_eq!(sent(&[a.counters()]), [(3, 4)]);
        let got = c.counters();
        assert_eq!((got.received_messages, got.received_bytes), (4, 70_004));
    });
}

#[test]
fn a_message_of_the_wrong_length_is_invalid_data() {
    for (bytes, what) in [
        (vec![1u8, 2, 3], "3 bytes are no f32s"),
        (vec![0u8; 8], "2 values where 4 were due"),
    ] {
        let err = within("a bad message", move || {
            let mut ranks = in_memory(2);
            let mut one = ranks.pop().unwrap();
            let mut zero = ranks.pop().unwrap();
            one.send(0, &bytes).unwrap();
            let mut v = vec![1.0; 4];
            all_reduce(&mut zero, &mut v, Algorithm::OneRank, Wire::F32).unwrap_err()
        });
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{what}");
    }
}

#[test]
fn a_rank_that_never_sends_is_an_error_not_a_hang() {
    // Rank 1 is gone: rank 0's all-reduce must come back with an error.
    let err = within("a lonely rank", || {
        let mut ranks = in_memory(2);
        drop(ranks.pop());
        let mut zero = ranks.pop().unwrap();
        let mut v = vec![1.0; 4];
        all_reduce(&mut zero, &mut v, Algorithm::Ring, Wire::F32).unwrap_err()
    });
    assert!(matches!(
        err.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::UnexpectedEof
    ));
}
