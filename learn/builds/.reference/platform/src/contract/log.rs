//! The event log's contract ([`crate::EventLog`]). Each function takes an
//! empty log of at least two partitions and panics, with a message saying
//! what was expected, where the log breaks a clause.

use crate::error::Error;
use crate::log::EventLog;

fn two_or_more<L: EventLog + ?Sized>(log: &L) {
    assert!(
        log.partitions() >= 2,
        "the contract tests need a log of at least two partitions, not {}",
        log.partitions()
    );
}

pub fn offsets_count_up_from_zero_in_each_partition<L: EventLog + ?Sized>(log: &mut L) {
    two_or_more(log);
    for p in 0..log.partitions() {
        assert_eq!(log.end_offset(p), Ok(0), "an empty partition {p} ends at 0");
    }
    for i in 0..5u64 {
        assert_eq!(
            log.append(0, b"a"),
            Ok(i),
            "the append number {i} to partition 0"
        );
    }
    assert_eq!(
        log.append(1, b"b"),
        Ok(0),
        "partition 1 counts from 0 on its own"
    );
    assert_eq!(log.append(0, b"a"), Ok(5));
    assert_eq!(log.end_offset(0), Ok(6));
    assert_eq!(log.end_offset(1), Ok(1));
}

pub fn records_read_back_byte_for_byte<L: EventLog + ?Sized>(log: &mut L) {
    two_or_more(log);
    let values: Vec<Vec<u8>> = vec![
        b"1,77,112,1797231600,in".to_vec(),
        Vec::new(),
        vec![0, 255, b'\n', b',', 0],
        (0..100_000u32).map(|i| (i % 251) as u8).collect(),
    ];
    for v in &values {
        log.append(1, v).expect("an append");
    }
    let read = log.read(1, 0, 10).expect("a read");
    assert_eq!(read.len(), values.len(), "every record comes back");
    for (i, (entry, value)) in read.iter().zip(&values).enumerate() {
        assert_eq!(entry.offset, i as u64, "the offsets of a read");
        assert!(
            entry.value == *value,
            "record {i} reads back other bytes than were appended ({} bytes, not {})",
            entry.value.len(),
            value.len()
        );
    }
    let one = log.read(1, 2, 1).expect("a read from the middle");
    assert_eq!(one.len(), 1);
    assert_eq!((one[0].offset, &one[0].value), (2, &values[2]));
}

pub fn a_read_stops_at_max_and_at_the_end<L: EventLog + ?Sized>(log: &mut L) {
    two_or_more(log);
    for i in 0..10u8 {
        log.append(0, &[i]).expect("an append");
    }
    let offsets = |entries: Vec<crate::log::Entry>| -> Vec<u64> {
        entries.into_iter().map(|e| e.offset).collect()
    };
    assert_eq!(
        offsets(log.read(0, 0, 3).unwrap()),
        [0, 1, 2],
        "max 3 from 0"
    );
    assert_eq!(
        offsets(log.read(0, 7, 3).unwrap()),
        [7, 8, 9],
        "max 3 from 7"
    );
    assert_eq!(
        offsets(log.read(0, 8, 5).unwrap()),
        [8, 9],
        "fewer where it ends"
    );
    assert!(log.read(0, 4, 0).unwrap().is_empty(), "max 0 reads nothing");
    assert!(
        log.read(0, 10, 5).unwrap().is_empty(),
        "a read from the end offset is empty, not an error"
    );
    assert!(log.read(1, 0, 5).unwrap().is_empty(), "an empty partition");
}

pub fn reading_past_the_end_is_an_error<L: EventLog + ?Sized>(log: &mut L) {
    two_or_more(log);
    log.append(0, b"x").expect("an append");
    assert_eq!(
        log.read(0, 2, 1),
        Err(Error::OutOfRange {
            partition: 0,
            offset: 2,
            end: 1
        }),
        "a read from past the end"
    );
    assert!(matches!(
        log.read(1, 1, 1),
        Err(Error::OutOfRange { partition: 1, .. })
    ));
}

pub fn an_unknown_partition_is_an_error<L: EventLog + ?Sized>(log: &mut L) {
    let n = log.partitions();
    assert_eq!(log.append(n, b"x"), Err(Error::NoPartition(n)));
    assert_eq!(log.read(n, 0, 1), Err(Error::NoPartition(n)));
    assert_eq!(log.end_offset(n), Err(Error::NoPartition(n)));
    assert_eq!(log.end_offset(u32::MAX), Err(Error::NoPartition(u32::MAX)));
    for p in 0..n {
        assert_eq!(log.end_offset(p), Ok(0), "a failed append adds nothing");
    }
}

pub fn partitions_keep_their_own_order<L: EventLog + ?Sized>(log: &mut L) {
    two_or_more(log);
    // Interleave appends to two partitions; each reads back in its own
    // order, untouched by the other.
    for i in 0..50u32 {
        let p = u32::from(i.is_multiple_of(3));
        log.append(p, &i.to_le_bytes()).expect("an append");
    }
    for p in 0..2 {
        let want: Vec<u32> = (0..50u32)
            .filter(|i| u32::from(i.is_multiple_of(3)) == p)
            .collect();
        let got: Vec<u32> = log
            .read(p, 0, 100)
            .unwrap()
            .into_iter()
            .map(|e| u32::from_le_bytes(e.value.try_into().expect("four bytes")))
            .collect();
        assert_eq!(got, want, "partition {p} in the order of its appends");
    }
}
