//! Milestone 2: sensor data records and the system event log.
//!
//! Run: `cargo test --test m2_ipmi`

use hwdoc::fleet::{Factors, Fleet, full_sensor};
use hwdoc::ipmi::{self, AnalogFormat, IpmiError, Level, SelRecord};
use hwdoc::model;

fn one(record: Vec<u8>) -> ipmi::Sensor {
    let mut sensors = ipmi::parse_sdr(&record).unwrap();
    assert_eq!(sensors.len(), 1);
    sensors.remove(0)
}

fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

#[test]
fn the_model_repository_has_its_nine_sensors() {
    let fleet = Fleet::generate(1);
    let sensors = ipmi::parse_sdr(&fleet.servers[0].sdr).unwrap();
    let names: Vec<&str> = sensors.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Inlet Temp",
            "Exhaust Temp",
            "Fan1",
            "Fan2",
            "Fan3",
            "Fan4",
            "Fan5",
            "Fan6",
            "12V"
        ],
        "full records only; the BMC's locator record is skipped"
    );
    let numbers: Vec<u8> = sensors.iter().map(|s| s.number).collect();
    assert_eq!(
        numbers,
        [0x30, 0x31, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x60]
    );
    let ids: Vec<u16> = sensors.iter().map(|s| s.record_id).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn the_lessons_inlet_sensor_converts() {
    let fleet = Fleet::generate(1);
    let sensors = ipmi::parse_sdr(&fleet.servers[0].sdr).unwrap();
    let inlet = &sensors[0];
    assert_eq!(
        (inlet.m, inlet.b, inlet.b_exp, inlet.r_exp),
        (5, -200, -1, -1)
    );
    assert_eq!(inlet.format, AnalogFormat::Unsigned);
    assert_eq!(inlet.sensor_type, 0x01);
    assert_eq!(inlet.unit, 0x01);
    // (5 × 74 − 200 × 10^−1) × 10^−1 = 35 degrees.
    assert!(close(inlet.convert(74), 35.0));
    assert!(close(inlet.convert(4), 0.0));
    assert!(close(inlet.convert(255), 125.5));
    let t = inlet.thresholds;
    assert_eq!(
        (
            t.upper_non_critical,
            t.upper_critical,
            t.upper_non_recoverable
        ),
        (Some(74), Some(84), Some(94))
    );
    assert_eq!(
        (
            t.lower_non_critical,
            t.lower_critical,
            t.lower_non_recoverable
        ),
        (None, None, None),
        "the readable mask says which thresholds exist"
    );
    let fan = &sensors[5];
    assert_eq!(fan.number, model::fan_sensor(4));
    assert_eq!((fan.sensor_type, fan.unit), (0x04, 0x12), "a fan, in RPM");
    assert!(close(fan.convert(55), 5_500.0));
    assert_eq!(
        (
            fan.thresholds.lower_non_critical,
            fan.thresholds.lower_critical,
            fan.thresholds.lower_non_recoverable
        ),
        (Some(8), Some(5), Some(3))
    );
    let rail = &sensors[8];
    assert!(close(rail.convert(200), 12.0));
}

#[test]
fn levels_are_reached_at_the_threshold() {
    let fleet = Fleet::generate(1);
    let sensors = ipmi::parse_sdr(&fleet.servers[0].sdr).unwrap();
    let (inlet, fan) = (&sensors[0], &sensors[2]);
    assert_eq!(inlet.level(73), Level::Ok);
    assert_eq!(inlet.level(74), Level::NonCritical);
    assert_eq!(inlet.level(83), Level::NonCritical);
    assert_eq!(inlet.level(84), Level::Critical);
    assert_eq!(inlet.level(94), Level::NonRecoverable);
    assert_eq!(fan.level(9), Level::Ok);
    assert_eq!(fan.level(8), Level::NonCritical);
    assert_eq!(fan.level(5), Level::Critical);
    assert_eq!(fan.level(3), Level::NonRecoverable);
    assert_eq!(fan.level(0), Level::NonRecoverable);
}

#[test]
fn m_and_b_are_ten_bit_twos_complement() {
    for (m, b) in [(-2, 500), (300, -300), (-512, 511), (511, -1), (1, -512)] {
        let s = one(full_sensor(
            1,
            0x02,
            0x04,
            Factors {
                m,
                b,
                b_exp: 0,
                r_exp: 0,
            },
            [None; 6],
            "x",
        ));
        assert_eq!((s.m, s.b), (m, b));
        assert!(close(s.convert(10), f64::from(m) * 10.0 + f64::from(b)));
    }
}

#[test]
fn the_exponents_are_signed_and_in_their_own_nibbles() {
    let s = one(full_sensor(
        1,
        0x02,
        0x04,
        Factors {
            m: 3,
            b: 7,
            b_exp: 2,
            r_exp: -3,
        },
        [None; 6],
        "x",
    ));
    assert_eq!((s.b_exp, s.r_exp), (2, -3));
    // (3 × 100 + 7 × 10^2) × 10^−3 = 1.0
    assert!(close(s.convert(100), 1.0));
    let s = one(full_sensor(
        1,
        0x02,
        0x04,
        Factors {
            m: 1,
            b: 0,
            b_exp: -8,
            r_exp: 7,
        },
        [None; 6],
        "x",
    ));
    assert_eq!((s.b_exp, s.r_exp), (-8, 7));
}

#[test]
fn a_negative_m_compares_converted_values_not_raw_bytes() {
    // y = 500 − 2x: a higher raw byte is a lower reading. Upper critical
    // at raw 50, which is 400.
    let s = one(full_sensor(
        1,
        0x01,
        0x01,
        Factors {
            m: -2,
            b: 500,
            b_exp: 0,
            r_exp: 0,
        },
        [None, Some(50), None, None, None, None],
        "Reversed",
    ));
    assert!(close(s.convert(40), 420.0));
    assert_eq!(s.level(40), Level::Critical, "420 is above 400");
    assert_eq!(s.level(50), Level::Critical, "400 reaches 400");
    assert_eq!(s.level(60), Level::Ok, "380 is below 400");
}

#[test]
fn the_analog_format_says_how_to_read_the_byte() {
    let make = |format: u8| {
        let mut r = full_sensor(
            1,
            0x01,
            0x01,
            Factors {
                m: 1,
                b: 0,
                b_exp: 0,
                r_exp: 0,
            },
            [None; 6],
            "t",
        );
        r[20] = format << 6;
        one(r)
    };
    let unsigned = make(0);
    assert_eq!(unsigned.raw_value(0xF6), Some(246));
    let ones = make(1);
    assert_eq!(ones.format, AnalogFormat::OnesComplement);
    assert_eq!(ones.raw_value(0xF5), Some(-10));
    assert_eq!(ones.raw_value(0xFF), Some(0), "one's complement has a −0");
    assert_eq!(ones.raw_value(0x80), Some(-127));
    assert_eq!(ones.raw_value(0x05), Some(5));
    let twos = make(2);
    assert_eq!(twos.raw_value(0xF6), Some(-10));
    assert_eq!(twos.raw_value(0x80), Some(-128));
    assert!(close(twos.convert(0xF6), -10.0));
    let none = make(3);
    assert_eq!(none.format, AnalogFormat::None);
    assert_eq!(none.convert(10), None);
    assert_eq!(none.level(10), Level::Ok);
    // Not linear: this build does not convert it.
    let mut r = full_sensor(
        1,
        0x01,
        0x01,
        Factors {
            m: 1,
            b: 0,
            b_exp: 0,
            r_exp: 0,
        },
        [None; 6],
        "t",
    );
    r[23] = 0x01;
    assert_eq!(one(r).convert(10), None);
}

#[test]
fn a_cut_repository_is_an_error() {
    let fleet = Fleet::generate(1);
    let sdr = &fleet.servers[0].sdr;
    assert!(matches!(
        ipmi::parse_sdr(&sdr[..sdr.len() - 1]),
        Err(IpmiError::Truncated { .. })
    ));
    assert!(matches!(
        ipmi::parse_sdr(&sdr[..3]),
        Err(IpmiError::Truncated { offset: 0 })
    ));
    assert_eq!(ipmi::parse_sdr(&[]), Ok(Vec::new()));
}

#[test]
fn a_full_record_too_short_for_its_fields_is_truncated_not_skipped() {
    let mut r = full_sensor(
        1,
        0x01,
        0x01,
        Factors {
            m: 1,
            b: 0,
            b_exp: 0,
            r_exp: 0,
        },
        [None; 6],
        "t",
    );
    // A type 01h record whose length says 40 bytes after the header:
    // whole as a record, too short for a full sensor record's fields.
    r.truncate(45);
    r[4] = 40;
    assert_eq!(ipmi::parse_sdr(&r), Err(IpmiError::Truncated { offset: 0 }));
}

fn plain() -> Factors {
    Factors {
        m: 1,
        b: 0,
        b_exp: 0,
        r_exp: 0,
    }
}

#[test]
fn each_readable_mask_bit_is_its_own_threshold() {
    // Bit 0 alone: lower non-critical, and no other.
    let s = one(full_sensor(
        1,
        0x04,
        0x12,
        plain(),
        [None, None, None, None, None, Some(9)],
        "Fan",
    ));
    let t = s.thresholds;
    assert_eq!(t.lower_non_critical, Some(9));
    assert_eq!(
        (
            t.lower_critical,
            t.lower_non_recoverable,
            t.upper_non_critical,
            t.upper_critical,
            t.upper_non_recoverable
        ),
        (None, None, None, None, None)
    );
    // Bit 5 alone: upper non-recoverable.
    let s = one(full_sensor(
        1,
        0x01,
        0x01,
        plain(),
        [Some(90), None, None, None, None, None],
        "Temp",
    ));
    assert_eq!(s.thresholds.upper_non_recoverable, Some(90));
    assert_eq!(s.thresholds.lower_non_critical, None);
}

#[test]
fn the_readable_mask_is_byte_18_not_the_settable_one() {
    let fleet = Fleet::generate(1);
    let sdr = &fleet.servers[0].sdr;
    // The model's BMC lets only the non-critical thresholds be set, so its
    // first record's settable mask (byte 19) holds fewer bits than its
    // readable one (byte 18).
    assert_ne!(sdr[18], sdr[19]);
    let inlet = &ipmi::parse_sdr(sdr).unwrap()[0];
    assert_eq!(inlet.thresholds.upper_critical, Some(84));
    assert_eq!(inlet.thresholds.upper_non_recoverable, Some(94));
    assert_eq!(inlet.thresholds.upper_non_critical, Some(74));
}

fn record(bytes: [u8; 16]) -> SelRecord {
    let mut all = ipmi::parse_sel(&bytes).unwrap();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn the_lessons_timestamp_is_little_endian() {
    let r = record([
        0x07, 0x01, 0x02, 0x10, 0x6A, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x08, 0x53, 0x6F, 0x03, 0xFF,
        0xFF,
    ]);
    let SelRecord::System(e) = r else {
        panic!("a type 02h record is a system event")
    };
    assert_eq!(e.id, 0x0107);
    assert_eq!(e.timestamp, 0x6B1A_6A10, "2026-12-10 09:00:00 UTC");
    assert!(!e.pre_init());
    assert_eq!(e.generator, 0x0020);
    assert_eq!((e.sensor_type, e.sensor), (0x08, 0x53));
    assert_eq!((e.event_type, e.deasserted, e.offset), (0x6F, false, 3));
    assert_eq!(e.data, [0x03, 0xFF, 0xFF]);
    assert_eq!(e.description(), Some("Power Supply AC lost"));
}

#[test]
fn the_direction_bit_is_not_part_of_the_event_type() {
    let r = record([
        0x08, 0x01, 0x02, 0x10, 0x6A, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x08, 0x53, 0xEF, 0x03, 0xFF,
        0xFF,
    ]);
    let SelRecord::System(e) = r else { panic!() };
    assert_eq!((e.event_type, e.deasserted), (0x6F, true));
    assert_eq!(e.description(), Some("Power Supply AC lost"));
    // A threshold event: offset from the low nibble of data 1.
    let r = record([
        0x09, 0x01, 0x02, 0x10, 0x6A, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x01, 0x30, 0x01, 0x57, 0x4C,
        0x4A,
    ]);
    let SelRecord::System(e) = r else { panic!() };
    assert_eq!(e.offset, 7);
    assert_eq!(e.description(), Some("Upper Non-critical going high"));
    let mut memory = [0u8; 16];
    memory[2] = 0x02;
    memory[10] = 0x0C;
    memory[12] = 0x6F;
    memory[13] = 0x21;
    let SelRecord::System(e) = record(memory) else {
        panic!()
    };
    assert_eq!(e.description(), Some("Uncorrectable ECC"));
    memory[13] = 0x27;
    let SelRecord::System(e) = record(memory) else {
        panic!()
    };
    assert_eq!(e.description(), None);
    // Offset 3 of a sensor-specific event means "AC lost" only on a power
    // supply (sensor type 08h); on memory (0Ch) it is something else.
    memory[13] = 0x03;
    let SelRecord::System(e) = record(memory) else {
        panic!()
    };
    assert_eq!((e.event_type, e.offset), (0x6F, 3));
    assert_ne!(e.description(), Some("Power Supply AC lost"));
}

#[test]
fn oem_records_are_not_system_events() {
    let r = record([
        0x0A, 0x01, 0xC1, 0x10, 0x6A, 0x1A, 0x6B, 0x57, 0x01, 0x00, 0x11, 0x22, 0x6F, 0x44, 0x55,
        0x66,
    ]);
    assert_eq!(
        r,
        SelRecord::OemTimestamped {
            id: 0x010A,
            kind: 0xC1,
            timestamp: 0x6B1A_6A10,
            manufacturer: [0x57, 0x01, 0x00],
            data: [0x11, 0x22, 0x6F, 0x44, 0x55, 0x66],
        }
    );
    let r = record([0x0B, 0x01, 0xE0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]);
    assert_eq!(
        r,
        SelRecord::OemRaw {
            id: 0x010B,
            kind: 0xE0,
            data: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
        }
    );
    let r = record([0x0C, 0x01, 0xDF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert!(matches!(r, SelRecord::OemTimestamped { kind: 0xDF, .. }));
}

#[test]
fn a_record_before_the_clock_was_set_is_pre_init() {
    let r = record([
        0x0D, 0x01, 0x02, 0x2C, 0x01, 0x00, 0x00, 0x20, 0x00, 0x04, 0x12, 0x01, 0x6F, 0x01, 0xFF,
        0xFF,
    ]);
    let SelRecord::System(e) = r else { panic!() };
    assert_eq!(e.timestamp, 300);
    assert!(e.pre_init());
    let mut late = [0u8; 16];
    late[2] = 0x02;
    late[3..7].copy_from_slice(&0x2000_0000u32.to_le_bytes());
    let SelRecord::System(e) = record(late) else {
        panic!()
    };
    assert!(!e.pre_init());
}

#[test]
fn the_model_log_parses_whole() {
    let fleet = Fleet::generate(4);
    for s in &fleet.servers {
        let records = ipmi::parse_sel(&s.sel).unwrap();
        assert_eq!(records.len(), s.sel.len() / 16);
        assert!(
            records
                .iter()
                .any(|r| matches!(r, SelRecord::OemTimestamped { kind: 0xC1, .. }))
        );
    }
    let s = &fleet.servers[0].sel;
    assert!(matches!(
        ipmi::parse_sel(&s[..s.len() - 3]),
        Err(IpmiError::Ragged { .. })
    ));
}
