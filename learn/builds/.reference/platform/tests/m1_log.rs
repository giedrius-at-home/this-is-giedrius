//! Milestone 1: the event log's contract, on the log in memory.
//!
//! Run with `cargo test --test m1_log`.

mod common;

use platform::{
    CheckIn, Error, EventLog, Faults, Faulty, Held, Kind, MemLog, When, partition_for, produce,
};

// The contract, one test for each clause, on a log of four partitions.
platform::log_contract!(Held::new(MemLog::new(4)));

#[test]
fn a_new_log_has_the_partitions_it_was_given() {
    assert_eq!(MemLog::new(4).partitions(), 4);
    assert_eq!(MemLog::new(1).partitions(), 1);
    assert_eq!(
        MemLog::new(0).partitions(),
        1,
        "0 partitions are taken as 1"
    );
}

#[test]
fn a_station_always_lands_in_one_partition() {
    for station in 0..400u16 {
        let p = partition_for(station, 4);
        assert_eq!(p, u32::from(station) % 4, "station {station}");
        assert_eq!(
            partition_for(station, 4),
            p,
            "the same partition every time"
        );
    }
    assert_eq!(partition_for(112, 1), 0);
    assert_eq!(partition_for(399, 0), 0, "0 partitions are taken as 1");
}

#[test]
fn a_gate_appends_the_encoded_check_in_to_its_stations_partition() {
    let mut log = MemLog::new(4);
    let event = CheckIn {
        trip_id: 1,
        card_id: Some(77),
        station_id: 113,
        event_time: 1_797_231_600,
        kind: Kind::In,
    };
    assert_eq!(
        produce(&mut log, &event),
        Ok((1, 0)),
        "station 113 is partition 1"
    );
    assert_eq!(produce(&mut log, &event), Ok((1, 1)), "the next offset");
    let read = log.read(1, 0, 10).unwrap();
    assert_eq!(read[0].value, b"1,77,113,1797231600,in");
    assert_eq!(CheckIn::decode(&read[1].value), Ok(event));
    for p in [0, 2, 3] {
        assert_eq!(log.end_offset(p), Ok(0), "partition {p} got nothing");
    }
}

#[test]
fn an_append_whose_answer_is_lost_and_sent_again_is_there_twice() {
    // At least once: the log did the append, the gate never heard, and
    // sent it again. Nothing in the log can tell the two apart.
    let faults = Faults::new();
    let mut log = Faulty::new(MemLog::new(2), faults.clone(), "log");
    faults.fail(1, When::After);
    assert_eq!(
        log.append(0, b"check-in"),
        Err(Error::Injected {
            call: 1,
            after: true
        })
    );
    assert_eq!(log.append(0, b"check-in"), Ok(1), "the retry is offset 1");
    let values: Vec<Vec<u8>> = log
        .read(0, 0, 10)
        .unwrap()
        .into_iter()
        .map(|e| e.value)
        .collect();
    assert_eq!(values, [b"check-in".to_vec(), b"check-in".to_vec()]);
    faults.fail(4, When::Before);
    assert!(log.append(0, b"lost").is_err());
    assert_eq!(
        log.end_offset(0),
        Ok(2),
        "a failure before the effect appends nothing"
    );
}

#[test]
fn a_week_of_one_station_reads_back_in_its_order() {
    let mut log = MemLog::new(4);
    let events: Vec<CheckIn> = common::checkins(1, common::start(), 168, 0)
        .into_iter()
        .filter(|e| e.station_id == 112)
        .collect();
    assert!(events.len() > 100, "a week of a busy station");
    for e in &events {
        produce(&mut log, e).unwrap();
    }
    let p = partition_for(112, 4);
    let back: Vec<CheckIn> = log
        .read(p, 0, usize::MAX)
        .unwrap()
        .iter()
        .map(|e| CheckIn::decode(&e.value).unwrap())
        .collect();
    assert_eq!(back, events, "in the order the gate produced them");
}
