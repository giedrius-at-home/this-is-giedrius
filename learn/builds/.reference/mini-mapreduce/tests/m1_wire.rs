//! Milestone 1: records, and the framed messages between the driver and
//! the workers.
//!
//! Run with `cargo test --test m1_wire`.
//!
//! The byte layouts are fixed by the documentation of `src/record.rs` and
//! `src/wire.rs`, and some tests compare with bytes worked out by hand:
//! a driver and a worker built by two people must understand each other.

mod common;

use std::io::{self, Cursor, Read};

use mini_mapreduce::{
    BlockLocation, MAX_FRAME, MapTask, Message, Record, ReduceTask, Split, TaskConf, WireError,
    read_message, read_record, write_message, write_record,
};

fn record_bytes(record: &Record) -> Vec<u8> {
    let mut out = Vec::new();
    write_record(&mut out, record).expect("a record is written to a Vec");
    out
}

fn frame(message: &Message) -> Vec<u8> {
    let mut out = Vec::new();
    write_message(&mut out, message).expect("a message is written to a Vec");
    out
}

/// A frame with this body, its length in front.
fn framed(body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(body);
    out
}

fn conf() -> TaskConf {
    TaskConf {
        shuffle: 3,
        partitions: 8,
        budget: 1 << 40,
        args: vec![
            ("salts".to_owned(), "16".to_owned()),
            (String::new(), "é".to_owned()),
        ],
        side: vec![Record::new("0", "Utrecht Centraal"), Record::new("", "")],
    }
}

/// One of every message, with fields that are empty, long, and not
/// ASCII.
fn every_message() -> Vec<Message> {
    let big: Vec<u8> = (0..70_000_u32).map(|i| (i % 251) as u8).collect();
    vec![
        Message::Register {
            addr: "127.0.0.1:40001".to_owned(),
        },
        Message::Register {
            addr: String::new(),
        },
        Message::Registered { worker: 0 },
        Message::Registered { worker: u32::MAX },
        Message::RunMap(MapTask {
            conf: conf(),
            map: 7,
            split: Split {
                map: "words".to_owned(),
                records: vec![
                    Record::new("1", "the cat"),
                    Record::new(vec![0, 255], big.clone()),
                ],
            },
            combiner: Some("sum".to_owned()),
        }),
        Message::RunMap(MapTask {
            conf: TaskConf::default(),
            map: 0,
            split: Split::default(),
            combiner: None,
        }),
        Message::MapDone {
            sizes: vec![0, 412, 0, u64::MAX],
        },
        Message::MapDone { sizes: vec![] },
        Message::RunReduce(ReduceTask {
            conf: conf(),
            partition: 5,
            reduce: "join".to_owned(),
            blocks: vec![
                BlockLocation {
                    map: 0,
                    addr: "127.0.0.1:1".to_owned(),
                },
                BlockLocation {
                    map: 9,
                    addr: "[::1]:65535".to_owned(),
                },
            ],
            deadline_ms: 30_000,
        }),
        Message::RunReduce(ReduceTask::default()),
        Message::ReduceDone {
            records: vec![Record::new("Zwolle", "3"), Record::default()],
        },
        Message::ReduceDone { records: vec![] },
        Message::FetchFailed {
            map: 4,
            addr: "127.0.0.1:2".to_owned(),
            reason: "connection refused".to_owned(),
        },
        Message::TaskFailed {
            reason: "sum: \"x\" is not a whole number".to_owned(),
        },
        Message::Fetch {
            shuffle: 1,
            map: 2,
            partition: 3,
        },
        Message::Block { bytes: big },
        Message::Block { bytes: vec![] },
        Message::NoBlock {
            reason: "no such file".to_owned(),
        },
    ]
}

// Records.

#[test]
fn a_record_is_its_key_and_value_each_after_a_big_endian_length() {
    let record = Record::new("ab", "xyz");
    assert_eq!(
        record_bytes(&record),
        [0, 0, 0, 2, b'a', b'b', 0, 0, 0, 3, b'x', b'y', b'z'],
        "Record::new(\"ab\", \"xyz\")"
    );
    assert_eq!(
        record.size(),
        13,
        "the size of a record is the bytes it takes"
    );
    assert_eq!(record_bytes(&Record::default()), [0; 8]);
    assert_eq!(Record::default().size(), 8);
    let long = Record::new(vec![7; 300], vec![]);
    assert_eq!(&record_bytes(&long)[..4], [0, 0, 1, 44], "300 is 0x012c");
    assert_eq!(long.size(), 308);
}

#[test]
fn records_are_read_back_one_after_the_other_and_then_none() {
    let records = [
        Record::new("the", "1"),
        Record::default(),
        Record::new(vec![0, 1, 2, 255], vec![9; 1000]),
        Record::new("", "a value with no key"),
    ];
    let mut bytes = Vec::new();
    for record in &records {
        write_record(&mut bytes, record).expect("written");
    }
    let mut input = Cursor::new(bytes);
    for want in &records {
        let got = read_record(&mut input)
            .expect("readable")
            .expect("a record");
        assert_eq!(&got, want);
    }
    assert!(
        read_record(&mut input).expect("a clean end").is_none(),
        "after the last record comes None"
    );
    assert!(
        read_record(&mut Cursor::new(Vec::new()))
            .expect("a clean end")
            .is_none()
    );
}

#[test]
fn a_record_cut_anywhere_inside_is_truncated() {
    let bytes = record_bytes(&Record::new("key", "value"));
    for cut in 1..bytes.len() {
        let result = read_record(&mut Cursor::new(&bytes[..cut]));
        assert!(
            matches!(result, Err(WireError::Truncated)),
            "the first {cut} of {} bytes: expected Truncated, got {result:?}",
            bytes.len()
        );
    }
}

/// A reader that hands out its bytes and then fails the test if asked
/// for more.
struct Exactly(Cursor<Vec<u8>>);

impl Read for Exactly {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        assert!(
            n > 0 || buf.is_empty(),
            "read past a length that was over the limit"
        );
        Ok(n)
    }
}

#[test]
fn a_length_over_the_limit_is_refused_before_it_is_read() {
    let over = (MAX_FRAME + 1) as u32;
    let result = read_record(&mut Exactly(Cursor::new(over.to_be_bytes().to_vec())));
    assert!(
        matches!(result, Err(WireError::Oversized { len, max }) if len == u64::from(over) && max == MAX_FRAME as u64),
        "a key of MAX_FRAME + 1 bytes: expected Oversized, got {result:?}"
    );
    // The value's length is checked as well as the key's.
    let mut bytes = record_bytes(&Record::new("k", ""));
    bytes.truncate(5);
    bytes.extend_from_slice(&u32::MAX.to_be_bytes());
    let result = read_record(&mut Exactly(Cursor::new(bytes)));
    assert!(
        matches!(result, Err(WireError::Oversized { .. })),
        "a value of 4 GiB: expected Oversized, got {result:?}"
    );
    // At the limit itself, the length is allowed: the bytes are missing.
    let at = (MAX_FRAME as u32).to_be_bytes().to_vec();
    let result = read_record(&mut Cursor::new(at));
    assert!(
        matches!(result, Err(WireError::Truncated)),
        "a key of MAX_FRAME bytes that is not there: expected Truncated, got {result:?}"
    );
}

#[test]
fn a_record_too_large_to_read_back_is_not_written() {
    let mut out = Vec::new();
    let result = write_record(&mut out, &Record::new(vec![1; MAX_FRAME + 1], "v"));
    assert!(
        matches!(result, Err(WireError::Oversized { .. })),
        "got {result:?}"
    );
    assert!(
        out.is_empty(),
        "nothing is written when the record is refused"
    );
}

// Messages.

#[test]
fn three_frames_worked_by_hand() {
    assert_eq!(
        frame(&Message::Registered { worker: 7 }),
        [0, 0, 0, 5, 2, 0, 0, 0, 7],
        "Registered: length 5, tag 2, the worker"
    );
    assert_eq!(
        frame(&Message::Fetch {
            shuffle: 1,
            map: 2,
            partition: 3
        }),
        [0, 0, 0, 13, 9, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3],
        "Fetch: length 13, tag 9, then shuffle, map and partition"
    );
    let mut register = vec![0, 0, 0, 10, 1, 0, 0, 0, 5];
    register.extend_from_slice(b"a:123");
    assert_eq!(
        frame(&Message::Register {
            addr: "a:123".to_owned()
        }),
        register
    );
    assert_eq!(
        frame(&Message::MapDone { sizes: vec![412] }),
        [0, 0, 0, 13, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0x9c]
    );
}

#[test]
fn a_reduce_task_is_framed_field_after_field() {
    let task = ReduceTask {
        conf: TaskConf {
            shuffle: 1,
            partitions: 2,
            budget: 3,
            args: vec![("n".to_owned(), "4".to_owned())],
            side: vec![Record::new("k", "v")],
        },
        partition: 5,
        reduce: "id".to_owned(),
        blocks: vec![BlockLocation {
            map: 6,
            addr: "h".to_owned(),
        }],
        deadline_ms: 7,
    };
    let body: Vec<u8> = [
        &[5][..],
        &[0, 0, 0, 1],
        &[0, 0, 0, 2],
        &[0, 0, 0, 0, 0, 0, 0, 3],
        &[0, 0, 0, 1, 0, 0, 0, 1, b'n', 0, 0, 0, 1, b'4'],
        &[0, 0, 0, 1, 0, 0, 0, 1, b'k', 0, 0, 0, 1, b'v'],
        &[0, 0, 0, 5],
        &[0, 0, 0, 2, b'i', b'd'],
        &[0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0, 1, b'h'],
        &[0, 0, 0, 0, 0, 0, 0, 7],
    ]
    .concat();
    assert_eq!(frame(&Message::RunReduce(task.clone())), framed(&body));
    let read = read_message(&mut Cursor::new(framed(&body))).expect("readable");
    assert_eq!(read, Message::RunReduce(task));
}

#[test]
fn a_map_task_is_framed_field_after_field() {
    let task = MapTask {
        conf: TaskConf {
            shuffle: 9,
            partitions: 1,
            budget: 0,
            args: vec![],
            side: vec![],
        },
        map: 2,
        split: Split {
            map: "w".to_owned(),
            records: vec![Record::new("", "x")],
        },
        combiner: Some("s".to_owned()),
    };
    let body: Vec<u8> = [
        &[3][..],
        &[
            0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        &[0, 0, 0, 2],
        &[0, 0, 0, 1, b'w'],
        &[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, b'x'],
        &[1, 0, 0, 0, 1, b's'],
    ]
    .concat();
    assert_eq!(frame(&Message::RunMap(task.clone())), framed(&body));
    let without = MapTask {
        combiner: None,
        ..task
    };
    let mut body = body;
    body.truncate(body.len() - 6);
    body.push(0);
    assert_eq!(
        frame(&Message::RunMap(without)),
        framed(&body),
        "no combiner is one byte 0"
    );
}

#[test]
fn every_message_comes_back_as_it_went() {
    for message in every_message() {
        let bytes = frame(&message);
        let len = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(
            len,
            bytes.len() - 4,
            "{message:?}: the length counts the body"
        );
        let read = read_message(&mut Cursor::new(&bytes)).expect("readable");
        assert_eq!(read, message);
    }
}

#[test]
fn messages_follow_each_other_on_one_stream_and_then_it_is_closed() {
    let messages = every_message();
    let mut bytes = Vec::new();
    for message in &messages {
        write_message(&mut bytes, message).expect("written");
    }
    let mut stream = Cursor::new(bytes);
    for message in &messages {
        assert_eq!(&read_message(&mut stream).expect("readable"), message);
    }
    let end = read_message(&mut stream);
    assert!(
        matches!(end, Err(WireError::Closed)),
        "after the last frame: expected Closed, got {end:?}"
    );
}

/// A reader that hands out one byte at a time, as a slow connection may.
struct Dribble(Cursor<Vec<u8>>);

impl Read for Dribble {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(1);
        self.0.read(&mut buf[..n])
    }
}

#[test]
fn a_frame_that_arrives_a_byte_at_a_time_is_read_whole() {
    for message in every_message() {
        let read = read_message(&mut Dribble(Cursor::new(frame(&message)))).expect("readable");
        assert_eq!(read, message);
    }
}

#[test]
fn a_frame_cut_anywhere_is_truncated() {
    let bytes = frame(&Message::FetchFailed {
        map: 1,
        addr: "127.0.0.1:9".to_owned(),
        reason: "gone".to_owned(),
    });
    let empty = read_message(&mut Cursor::new(Vec::new()));
    assert!(
        matches!(empty, Err(WireError::Closed)),
        "no bytes at all: expected Closed, got {empty:?}"
    );
    for cut in 1..bytes.len() {
        let result = read_message(&mut Cursor::new(&bytes[..cut]));
        assert!(
            matches!(result, Err(WireError::Truncated)),
            "the first {cut} of {} bytes: expected Truncated, got {result:?}",
            bytes.len()
        );
    }
}

#[test]
fn a_frame_over_the_limit_is_refused_before_its_body_is_read() {
    for len in [MAX_FRAME as u32 + 1, u32::MAX] {
        let result = read_message(&mut Exactly(Cursor::new(len.to_be_bytes().to_vec())));
        assert!(
            matches!(result, Err(WireError::Oversized { len: l, max }) if l == u64::from(len) && max == MAX_FRAME as u64),
            "a frame of {len} bytes: expected Oversized, got {result:?}"
        );
    }
    let at = read_message(&mut Cursor::new((MAX_FRAME as u32).to_be_bytes().to_vec()));
    assert!(
        matches!(at, Err(WireError::Truncated)),
        "a frame of exactly MAX_FRAME bytes is allowed, and this one is cut short: got {at:?}"
    );
}

#[test]
fn the_largest_frame_goes_through_and_one_byte_more_is_not_written() {
    // A Block's body is its tag, its length and its bytes: 5 bytes more
    // than the block.
    let largest = Message::Block {
        bytes: vec![0xab; MAX_FRAME - 5],
    };
    let bytes = frame(&largest);
    assert_eq!(bytes.len(), MAX_FRAME + 4);
    assert_eq!(
        read_message(&mut Cursor::new(bytes)).expect("readable"),
        largest
    );

    let mut out = Vec::new();
    let result = write_message(
        &mut out,
        &Message::Block {
            bytes: vec![0xab; MAX_FRAME - 4],
        },
    );
    assert!(
        matches!(result, Err(WireError::Oversized { len, max }) if len == MAX_FRAME as u64 + 1 && max == MAX_FRAME as u64),
        "a body of MAX_FRAME + 1 bytes: expected Oversized, got {result:?}"
    );
    assert!(
        out.is_empty(),
        "nothing is written when the frame is refused"
    );
}

#[track_caller]
fn assert_malformed(body: &[u8], what: &str) {
    let result = read_message(&mut Cursor::new(framed(body)));
    assert!(
        matches!(result, Err(WireError::Malformed(_))),
        "{what}: expected Malformed, got {result:?}"
    );
}

#[test]
fn bodies_that_are_not_messages_are_malformed() {
    assert_malformed(&[], "an empty body");
    assert_malformed(&[0], "the tag 0");
    assert_malformed(&[12], "the tag 12");
    assert_malformed(&[255, 0, 0, 0, 0], "the tag 255");
    assert_malformed(&[2, 0, 0, 7], "a u32 cut short");
    assert_malformed(&[2, 0, 0, 0, 7, 0], "a byte left over");
    assert_malformed(&[1, 0, 0, 0, 9, b'a'], "a string that runs past the end");
    assert_malformed(&[8, 0, 0, 0, 2, 0xc3, 0x28], "a string that is not UTF-8");
    assert_malformed(
        &[10, 0xff, 0xff, 0xff, 0xff],
        "a block of 4 GiB in a frame of 5 bytes",
    );
    // MapDone counting four billion sizes: a reader that reserves room for
    // the count before it checks it asks for 32 GiB here.
    assert_malformed(
        &[4, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 1],
        "a count far over the frame",
    );
    assert_malformed(
        &[6, 0xff, 0xff, 0xff, 0xff],
        "a list of records far over the frame",
    );

    let mut map = frame(&Message::RunMap(MapTask::default()));
    map.drain(..4);
    let last = map.len() - 1;
    map[last] = 2;
    assert_malformed(&map, "an option byte of 2");
    map[last] = 1;
    assert_malformed(&map, "an option of 1 with no value after it");
}
