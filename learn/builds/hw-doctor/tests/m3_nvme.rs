//! Milestone 3: the NVMe SMART / Health Information log page.
//!
//! Run: `cargo test --test m3_nvme`

mod common;

use hwdoc::faults::Fault;
use hwdoc::nvme::{self, NvmeError};

fn page() -> Vec<u8> {
    vec![0u8; 512]
}

fn put(p: &mut [u8], at: usize, value: u128) {
    p[at..at + 16].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn the_first_bytes_decode() {
    let mut p = page();
    p[0] = 0x05;
    p[1..3].copy_from_slice(&323u16.to_le_bytes());
    p[3] = 97;
    p[4] = 10;
    p[5] = 42;
    let log = nvme::parse(&p).unwrap();
    assert_eq!(log.critical_warning, 0x05);
    assert_eq!(log.temperature_kelvin, 323);
    assert_eq!(log.temperature_celsius(), 50);
    assert_eq!(log.available_spare, 97);
    assert_eq!(log.spare_threshold, 10);
    assert_eq!(log.percentage_used, 42);
    assert_eq!(log.warnings(), ["spare", "reliability"]);
}

#[test]
fn every_counter_is_at_its_offset() {
    let offsets = [32, 48, 64, 80, 96, 112, 128, 144, 160, 176];
    let mut p = page();
    for (i, at) in offsets.iter().enumerate() {
        put(&mut p, *at, 1_000 + i as u128);
    }
    let log = nvme::parse(&p).unwrap();
    let got = [
        log.data_units_read,
        log.data_units_written,
        log.host_read_commands,
        log.host_write_commands,
        log.controller_busy_minutes,
        log.power_cycles,
        log.power_on_hours,
        log.unsafe_shutdowns,
        log.media_errors,
        log.error_log_entries,
    ];
    assert_eq!(
        got,
        [
            1_000, 1_001, 1_002, 1_003, 1_004, 1_005, 1_006, 1_007, 1_008, 1_009
        ]
    );
}

#[test]
fn counters_keep_all_128_bits() {
    let mut p = page();
    let big = (1u128 << 64) + 5;
    put(&mut p, 48, big);
    put(&mut p, 160, u128::MAX);
    let log = nvme::parse(&p).unwrap();
    assert_eq!(log.data_units_written, big);
    assert_eq!(log.media_errors, u128::MAX);
}

#[test]
fn a_data_unit_is_512_000_bytes() {
    let mut p = page();
    put(&mut p, 32, 3);
    put(&mut p, 48, 1_000);
    let log = nvme::parse(&p).unwrap();
    assert_eq!(log.bytes_read(), 1_536_000);
    assert_eq!(log.bytes_written(), 512_000_000);
}

#[test]
fn percentage_used_may_pass_100() {
    let mut p = page();
    p[5] = 255;
    assert_eq!(nvme::parse(&p).unwrap().percentage_used, 255);
}

#[test]
fn the_spare_is_low_only_below_its_threshold() {
    let mut p = page();
    p[4] = 10;
    p[3] = 10;
    assert!(!nvme::parse(&p).unwrap().spare_low());
    p[3] = 9;
    assert!(nvme::parse(&p).unwrap().spare_low());
    p[3] = 100;
    assert!(!nvme::parse(&p).unwrap().spare_low());
}

#[test]
fn every_warning_bit_has_its_name() {
    let mut p = page();
    p[0] = 0x1F;
    assert_eq!(
        nvme::parse(&p).unwrap().warnings(),
        [
            "spare",
            "temperature",
            "reliability",
            "read-only",
            "volatile backup"
        ]
    );
    p[0] = 0x0A;
    assert_eq!(
        nvme::parse(&p).unwrap().warnings(),
        ["temperature", "read-only"]
    );
    p[0] = 0xE0;
    assert!(nvme::parse(&p).unwrap().warnings().is_empty());
}

#[test]
fn a_page_of_the_wrong_length_is_refused() {
    assert_eq!(nvme::parse(&[0; 511]), Err(NvmeError::WrongLength(511)));
    assert_eq!(nvme::parse(&[0; 513]), Err(NvmeError::WrongLength(513)));
    assert_eq!(nvme::parse(&[]), Err(NvmeError::WrongLength(0)));
}

#[test]
fn the_planted_worn_drive_shows_in_its_page() {
    let (fleet, server, fault) =
        common::find_fault(1..50, |f| matches!(f, Fault::WornDrive { .. })).unwrap();
    let Fault::WornDrive { bay } = fault else {
        unreachable!()
    };
    let s = &fleet.servers[server];
    let d = &s.nvme[usize::from(bay - 1)];
    let log = nvme::parse(&d.page).unwrap();
    assert!(log.warnings().contains(&"spare"));
    assert!(log.spare_low());
    assert!(log.media_errors >= 20);
    for other in s.nvme.iter().filter(|o| o.address != d.address) {
        let log = nvme::parse(&other.page).unwrap();
        assert_eq!(log.critical_warning, 0);
        assert!((35..=49).contains(&log.temperature_celsius()));
    }
}
