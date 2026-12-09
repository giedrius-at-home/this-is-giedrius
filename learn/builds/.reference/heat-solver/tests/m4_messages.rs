//! Milestone 4: the message layer.
//!
//! Run with `cargo test --test m4_messages`.
//!
//! First the bytes: values as bytes and frames, read back from streams
//! that end in every wrong place. Then `Comm` over the given channels:
//! matching by source and tag, the queue of unexpected messages, the
//! non-overtaking rule, a send to itself, and the errors. On the
//! blocking transport, a send must wait for the other side, so that two
//! ranks that both send first hang, and one that receives first lets the
//! other through. Then the same over TCP on 127.0.0.1.
//!
//! With the buffered transport a single test thread can play every rank,
//! one call after another, so the order in which messages arrive is the
//! order the test sends them in, and every test here gives the same
//! result on every run.
//!
//! Every test that reads a stream, receives, or makes a world over TCP
//! runs on a thread of its own under the time limit (`within`), the
//! making of the world included: a receive that waits for a message
//! nobody will send, or a `world` that waits in `accept`, fails its test
//! after the limit instead of hanging the run.

mod common;

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;

use common::{LIMIT, WATCH, on_ranks, within};
use heat_solver::{
    Comm, Error, HEADER, MemTransport, Message, Mode, TcpTransport, encode_frame, from_bytes,
    read_frame, to_bytes, world,
};

fn comms(size: usize, mode: Mode) -> Vec<Comm<MemTransport>> {
    world(size, mode).into_iter().map(Comm::new).collect()
}

fn message(source: usize, tag: u32, data: &[u8]) -> Message {
    Message {
        source,
        tag,
        data: data.to_vec(),
    }
}

/// Runs `test` under the time limit, and fails saying what hung when it
/// does not finish.
fn limited(what: &str, test: impl FnOnce() + Send + 'static) {
    assert!(
        within(LIMIT, test).is_some(),
        "{what} did not finish in {} s: a receive waits for a message that is already \
         here or never comes",
        LIMIT.as_secs()
    );
}

/// Makes a world of `size` ranks over TCP and runs `work` on a thread for
/// each, all under the time limit: a `world` that waits for ever (one that
/// joins rank 0, 1, 2, … one after another on one thread waits in rank
/// 0's `accept`) fails the test as a hang in the exchange does.
fn over_tcp<R: Send + 'static>(
    size: usize,
    work: impl Fn(Comm<TcpTransport>) -> R + Send + Sync + 'static,
) -> Option<Vec<R>> {
    within(LIMIT, move || {
        let world = TcpTransport::world(size).unwrap();
        on_ranks(world, LIMIT, move |t| work(Comm::new(t)))
    })
    .flatten()
}

// Bytes.

#[test]
fn values_cross_as_their_bits() {
    let values = [
        0.0,
        -0.0,
        1.5,
        -11.118851293085484,
        f64::INFINITY,
        f64::MIN_POSITIVE / 2.0,
        f64::from_bits(0x7ff8_0000_dead_beef),
    ];
    let bytes = to_bytes(&values);
    assert_eq!(bytes.len(), 56);
    assert_eq!(
        &bytes[16..24],
        &1.5_f64.to_le_bytes(),
        "little-endian, in order"
    );
    let back = from_bytes(&bytes).unwrap();
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&back), bits(&values), "every bit, NaN and −0 included");
    assert!(from_bytes(&[]).unwrap().is_empty());
}

#[test]
fn bytes_that_are_not_whole_values_are_refused() {
    assert!(matches!(from_bytes(&[0; 12]), Err(Error::Frame(_))));
}

#[test]
fn a_frame_is_length_source_tag_and_data() {
    let frame = encode_frame(&message(3, 7, &[1, 2, 3]));
    assert_eq!(frame, [11, 0, 0, 0, 3, 0, 0, 0, 7, 0, 0, 0, 1, 2, 3]);
    assert_eq!(HEADER, 12);
    // The lesson's question: 1 000 f64 are 8 000 bytes, a frame of 8 012
    // whose length field holds 8 008, what follows it.
    let values = vec![0.5; 1_000];
    let frame = encode_frame(&message(1, 2, &to_bytes(&values)));
    assert_eq!(frame.len(), 8_012);
    assert_eq!(&frame[..4], &8_008_u32.to_le_bytes());
    assert_eq!(encode_frame(&message(0, u32::MAX, &[])), {
        let mut want = vec![8, 0, 0, 0, 0, 0, 0, 0];
        want.extend_from_slice(&u32::MAX.to_le_bytes());
        want
    });
}

/// A stream that hands out one byte a read, as TCP may.
struct Trickle(Vec<u8>, usize);

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1 == self.0.len() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.0[self.1];
        self.1 += 1;
        Ok(1)
    }
}

#[test]
fn frames_are_read_back_one_after_another() {
    limited("reading three frames", || {
        let sent = [
            message(0, 1, b"first"),
            message(5, 0, b""),
            message(2, 99, &[7; 300]),
        ];
        let bytes: Vec<u8> = sent.iter().flat_map(encode_frame).collect();
        for name in ["a slice", "a trickle"] {
            let mut stream: Box<dyn Read> = if name == "a slice" {
                Box::new(&bytes[..])
            } else {
                Box::new(Trickle(bytes.clone(), 0))
            };
            for want in &sent {
                let have = read_frame(&mut stream).unwrap();
                assert_eq!(have.as_ref(), Some(want), "from {name}");
            }
            assert!(
                read_frame(&mut stream).unwrap().is_none(),
                "{name}: the end of the stream after a whole frame is no frame, not an error"
            );
        }
    });
}

#[test]
fn a_stream_that_ends_inside_a_frame_is_an_error() {
    limited("reading a cut frame", || {
        let frame = encode_frame(&message(1, 2, b"halo"));
        for cut in 1..frame.len() {
            let mut stream = Trickle(frame[..cut].to_vec(), 0);
            assert!(
                matches!(read_frame(&mut stream), Err(Error::Frame(_))),
                "a frame cut after {cut} of {} bytes",
                frame.len()
            );
        }
    });
}

#[test]
fn a_length_shorter_than_source_and_tag_is_an_error() {
    limited("reading a frame of length 7", || {
        let mut bytes = 7_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0; 7]);
        assert!(matches!(read_frame(&mut &bytes[..]), Err(Error::Frame(_))));
    });
}

// Comm over channels.

#[test]
fn a_message_goes_from_one_rank_to_another() {
    limited("one message", || {
        let mut c = comms(3, Mode::Buffered);
        assert_eq!((c[2].rank(), c[2].size()), (2, 3));
        c[2].send(0, 4, b"hello").unwrap();
        let m = c[0].recv(Some(2), Some(4)).unwrap();
        assert_eq!(m, message(2, 4, b"hello"));
        assert_eq!(c[0].pending(), 0);
    });
}

#[test]
fn a_receive_takes_the_earliest_message_that_fits() {
    limited("taking the lesson's four messages", || {
        // The lesson's four messages at rank 0, in the order A, B, C, D.
        let mut c = comms(3, Mode::Buffered);
        c[1].send(0, 7, b"A").unwrap();
        c[2].send(0, 5, b"B").unwrap();
        c[1].send(0, 5, b"C").unwrap();
        c[2].send(0, 7, b"D").unwrap();
        // Source 1, tag 5 takes C: A came first but has tag 7.
        assert_eq!(c[0].recv(Some(1), Some(5)).unwrap().data, b"C");
        assert_eq!(c[0].pending(), 2, "A and B wait in the queue");
        assert_eq!(c[0].recv(None, Some(5)).unwrap().data, b"B");
        assert_eq!(c[0].recv(Some(1), None).unwrap().data, b"A");
        assert_eq!(c[0].recv(None, None).unwrap().data, b"D");
        assert_eq!(c[0].pending(), 0);
    });
}

#[test]
fn a_wildcard_takes_the_queue_before_the_transport() {
    limited("four receives with wildcards", || {
        let mut c = comms(3, Mode::Buffered);
        c[1].send(0, 1, b"first").unwrap();
        c[1].send(0, 2, b"second").unwrap();
        c[2].send(0, 3, b"third").unwrap();
        // Waiting for the third puts the first two in the queue.
        assert_eq!(c[0].recv(Some(2), None).unwrap().data, b"third");
        c[2].send(0, 4, b"fourth").unwrap();
        let order: Vec<Vec<u8>> = (0..3)
            .map(|_| c[0].recv(None, None).unwrap().data)
            .collect();
        assert_eq!(order, [&b"first"[..], b"second", b"fourth"]);
    });
}

#[test]
fn one_senders_messages_never_overtake_each_other() {
    limited("two hundred messages", || {
        let mut c = comms(3, Mode::Buffered);
        for k in 0..100_u32 {
            let tag = k % 3;
            c[1].send(0, tag, &k.to_le_bytes()).unwrap();
            c[2].send(0, tag, &(1_000 + k).to_le_bytes()).unwrap();
        }
        let number = |m: Message| u32::from_le_bytes(m.data.try_into().unwrap());
        // Take rank 2's tag 1 first, then everything else by tag, then by
        // source: within each sender and tag, in the order sent.
        let mut last = None;
        for _ in 0..33 {
            let k = number(c[0].recv(Some(2), Some(1)).unwrap());
            assert!(last.is_none_or(|l| l < k), "{k} after {last:?}");
            last = Some(k);
        }
        // Left: tag 0, 34 from each; tag 2, 33 from each; tag 1, rank 1's 33.
        for (tag, count) in [(0, 68), (2, 66), (1, 33)] {
            let mut last = [None, None, None];
            for _ in 0..count {
                let m = c[0].recv(None, Some(tag)).unwrap();
                let source = m.source;
                let k = number(m);
                assert_eq!(k % 1_000 % 3, tag);
                assert!(
                    last[source].is_none_or(|l| l < k),
                    "from rank {source}, tag {tag}: {k} overtook {:?}",
                    last[source]
                );
                last[source] = Some(k);
            }
        }
        assert_eq!(c[0].pending(), 0, "every message was taken once");
    });
}

#[test]
fn a_rank_can_send_to_itself() {
    limited("a send to itself", || {
        let mut c = comms(2, Mode::Blocking);
        // Even on the blocking transport: it never reaches the transport.
        c[1].send(1, 9, b"note").unwrap();
        assert_eq!(c[1].pending(), 1);
        assert_eq!(c[1].recv(Some(1), Some(9)).unwrap(), message(1, 9, b"note"));
    });
}

#[test]
fn a_rank_that_does_not_exist_is_an_error() {
    limited("a send and a receive to no rank", || {
        let mut c = comms(2, Mode::Buffered);
        assert!(matches!(
            c[0].send(2, 0, b""),
            Err(Error::NoRank { rank: 2, size: 2 })
        ));
        assert!(matches!(
            c[0].recv(Some(5), None),
            Err(Error::NoRank { rank: 5, size: 2 })
        ));
    });
}

#[test]
fn a_receive_when_everyone_else_has_gone_is_an_error() {
    limited("a receive after the others left", || {
        let mut c = comms(3, Mode::Buffered);
        c[1].send(0, 1, b"last words").unwrap();
        let mut zero = c.remove(0);
        drop(c);
        // What was sent before is still there.
        assert_eq!(zero.recv(None, None).unwrap().data, b"last words");
        assert!(matches!(zero.recv(None, None), Err(Error::Closed)));
    });
}

// The blocking transport.

#[test]
fn two_ranks_that_both_send_first_hang_on_the_blocking_transport() {
    // Each send waits until the other rank takes the message, and the
    // other rank is waiting in its own send: the deadlock of the lesson,
    // every time. Your Comm must hand the send to the transport and not
    // keep a copy of its own to return early.
    let hung = on_ranks(world(2, Mode::Blocking), WATCH, |t| {
        let mut c = Comm::new(t);
        let other = 1 - c.rank();
        c.send(other, 0, &[0; 8]).unwrap();
        c.recv(Some(other), Some(0)).unwrap()
    });
    assert!(
        hung.is_none(),
        "both ranks sent first and both finished: the send did not wait for the receiver"
    );
}

#[test]
fn one_rank_receiving_first_lets_both_through() {
    let done = on_ranks(world(2, Mode::Blocking), LIMIT, |t| {
        let mut c = Comm::new(t);
        let other = 1 - c.rank();
        if c.rank() == 0 {
            c.send(other, 0, b"from 0").unwrap();
            c.recv(Some(other), Some(0)).unwrap().data
        } else {
            let m = c.recv(Some(other), Some(0)).unwrap().data;
            c.send(other, 0, b"from 1").unwrap();
            m
        }
    });
    let done = done.expect("rank 1 received first, and still the exchange hung");
    assert_eq!(done, [b"from 1".to_vec(), b"from 0".to_vec()]);
}

#[test]
fn a_receive_for_another_message_still_takes_a_waiting_send() {
    // Rank 1 sends to rank 0 and waits until rank 0 takes it. Rank 0 is
    // waiting for rank 2, which sends only after rank 1's send returned.
    // Rank 0 must take rank 1's message off the transport into its queue
    // while it waits, or all three wait for ever.
    let done = on_ranks(world(3, Mode::Blocking), LIMIT, |t| {
        let mut c = Comm::new(t);
        match c.rank() {
            0 => {
                let two = c.recv(Some(2), None).unwrap().data;
                let one = c.recv(Some(1), None).unwrap().data;
                [two, one].concat()
            }
            1 => {
                c.send(0, 0, b"1").unwrap();
                c.send(2, 0, b"go").unwrap();
                Vec::new()
            }
            _ => {
                c.recv(Some(1), None).unwrap();
                c.send(0, 0, b"2").unwrap();
                Vec::new()
            }
        }
    });
    let done = done.expect("rank 0 waited for rank 2 without taking rank 1's message");
    assert_eq!(done[0], b"21");
}

// TCP.

#[test]
fn a_world_over_tcp_passes_a_token_round_a_ring() {
    let laps = over_tcp(4, |mut c| {
        let (rank, size) = (c.rank(), c.size());
        let (next, prev) = ((rank + 1) % size, (rank + size - 1) % size);
        let mut seen = Vec::new();
        for lap in 0..3_u32 {
            if rank == 0 {
                c.send(next, lap, &[0]).unwrap();
                let m = c.recv(Some(prev), Some(lap)).unwrap();
                seen.push(m.data.len());
            } else {
                let mut m = c.recv(Some(prev), Some(lap)).unwrap();
                m.data.push(rank as u8);
                seen.push(m.data.len());
                c.send(next, lap, &m.data).unwrap();
            }
        }
        seen
    });
    let laps = laps.expect("the ring over TCP did not finish");
    assert_eq!(
        laps[0],
        [4, 4, 4],
        "the token came back with a byte from each rank"
    );
    assert_eq!(laps[3], [4, 4, 4]);
}

#[test]
fn over_tcp_two_ranks_that_both_send_16_mib_first_finish() {
    // On a blocking socket this is the hang of the lesson on deadlock:
    // 16 MiB is more than the kernel's buffers for a connection on
    // 127.0.0.1 hold while nobody reads (1 MiB fits in them on Linux, and
    // two peers that both write it first both finish; from 4 MiB both
    // wait), so each rank's write waits until the other side reads. The
    // reader threads take every frame off the socket as it comes, and
    // both sends finish.
    const SIZE: usize = 16 << 20;
    let done = over_tcp(2, |mut c| {
        let other = 1 - c.rank();
        c.send(other, 3, &vec![0x5a; SIZE]).unwrap();
        c.recv(Some(other), Some(3)).unwrap().data.len()
    });
    assert_eq!(
        done.expect(
            "both ranks sent 16 MiB first and the exchange hung: a rank writes only while \
             the other reads, so a thread must read every stream all the time"
        ),
        [SIZE, SIZE]
    );
}

#[test]
fn over_tcp_one_senders_messages_keep_their_order() {
    let done = over_tcp(3, |mut c| {
        if c.rank() == 0 {
            // Tag 1 first, from rank 2: rank 1's frames wait in the queue.
            let mut got = Vec::new();
            for _ in 0..50 {
                got.push(c.recv(Some(2), Some(1)).unwrap().data[0]);
            }
            for _ in 0..100 {
                got.push(c.recv(Some(1), None).unwrap().data[0]);
            }
            got
        } else {
            for k in 0..100_u8 {
                if c.rank() == 1 {
                    c.send(0, u32::from(k % 2), &[k]).unwrap();
                } else if k % 2 == 1 {
                    c.send(0, 1, &[k]).unwrap();
                }
            }
            Vec::new()
        }
    });
    let got = done.expect("the messages over TCP did not all arrive");
    let from_two: Vec<u8> = (0..100).filter(|k| k % 2 == 1).collect();
    let from_one: Vec<u8> = (0..100).collect();
    assert_eq!(&got[0][..50], &from_two[..]);
    assert_eq!(
        &got[0][50..],
        &from_one[..],
        "rank 1's messages in the order sent"
    );
}

#[test]
fn joining_by_hand_and_a_frame_from_the_wrong_rank() {
    // The test plays rank 1 with a bare socket: it connects to rank 0,
    // says it is rank 1, sends one good frame and then one that claims
    // to come from rank 0.
    // The join is under the time limit too: rank 0 accepts rank 1 and
    // connects to no one.
    let got = within(LIMIT, || {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let nowhere: SocketAddr = "127.0.0.1:9".parse().unwrap();
        let addrs = [addr, nowhere];
        let joining = thread::spawn(move || TcpTransport::join(0, listener, &addrs));
        let mut one = TcpStream::connect(addr).unwrap();
        one.write_all(&1_u32.to_le_bytes()).unwrap();
        one.write_all(&encode_frame(&message(1, 6, b"good")))
            .unwrap();
        one.write_all(&encode_frame(&message(0, 6, b"forged")))
            .unwrap();
        let zero = joining.join().unwrap().unwrap();
        let mut c = Comm::new(zero);
        let good = c.recv(Some(1), Some(6)).map(|m| m.data);
        let forged = c.recv(None, None).map(|m| m.data);
        (
            good.ok(),
            forged.err().map(|e| matches!(e, Error::Frame(_))),
        )
    });
    let (good, forged) = got.expect("rank 0 waited for ever, in its join or a receive");
    assert_eq!(good.as_deref(), Some(&b"good"[..]));
    assert_eq!(
        forged,
        Some(true),
        "a frame whose source is not the rank at the other end"
    );
}

#[test]
fn over_tcp_a_receive_when_everyone_else_has_gone_is_an_error() {
    let got = within(LIMIT, || {
        let mut world = TcpTransport::world(3).unwrap();
        let zero = world.remove(0);
        drop(world);
        let mut c = Comm::new(zero);
        matches!(c.recv(None, None), Err(Error::Closed))
    });
    assert_eq!(
        got,
        Some(true),
        "the other ranks closed their streams when dropped"
    );
}
