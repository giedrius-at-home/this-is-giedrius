//! Milestone 1: the SMBIOS entry point and structure table.
//!
//! Run: `cargo test --test m1_smbios`

mod common;

use common::{end_of_table, entry_point, formatted};
use hwdoc::fleet::{Fleet, structure};
use hwdoc::smbios::{self, MemorySize, SmbiosError};

// The model server's entry point, worked by hand (DSP0134 3.10.0, Table 2):
//
//   00h  5F 53 4D 33 5F   "_SM3_"
//   05h  xx               checksum: makes the 18h bytes sum to 00h
//   06h  18               Entry Point Length
//   07h  03 0A 00         SMBIOS 3.10.0
//   0Ah  01               entry point revision: the 3.0 layout
//   0Bh  00               reserved
//   0Ch  nn nn 00 00      structure table maximum size, little-endian
//   10h  00 F0 BA 7F 00 00 00 00   table address 7FBAF000h
//
// And a structure (Table 3), the first type 17, of length 64h with handle
// 0006h:
//
//   11 64 06 00 ...formatted area to 63h... 43 50 55 31 5F ... 00 ... 00 00
//
// The strings start at 64h, right after the formatted area; the first is
// "CPU1_DIMM_A1" (43 50 55 31 5F ...), each ends in 00, and one more 00
// ends the set.

#[test]
fn the_bytes_in_the_comment_above() {
    let fleet = Fleet::generate(1);
    let s = &fleet.servers[0];
    let e = &s.smbios_entry_point;
    assert_eq!(&e[0..5], &[0x5F, 0x53, 0x4D, 0x33, 0x5F]);
    assert_eq!(&e[6..12], &[0x18, 0x03, 0x0A, 0x00, 0x01, 0x00]);
    assert_eq!(&e[0x10..0x18], &[0x00, 0xF0, 0xBA, 0x7F, 0, 0, 0, 0]);
    let all = smbios::structures(&s.dmi_table).unwrap();
    let first = all.iter().find(|x| x.kind == 17).unwrap();
    let at = first.offset;
    assert_eq!(&s.dmi_table[at..at + 4], &[0x11, 0x64, 0x06, 0x00]);
    assert_eq!(
        &s.dmi_table[at + 0x64..at + 0x69],
        &[0x43, 0x50, 0x55, 0x31, 0x5F]
    );
}

#[test]
fn the_model_entry_point_decodes() {
    let fleet = Fleet::generate(1);
    let s = &fleet.servers[0];
    let e = smbios::parse_entry_point(&s.smbios_entry_point).unwrap();
    assert_eq!((e.major, e.minor, e.docrev), (3, 10, 0));
    assert_eq!(e.length, 0x18);
    assert_eq!(e.revision, 1);
    assert_eq!(e.table_max_size as usize, s.dmi_table.len());
    assert_eq!(e.table_address, 0x7FBA_F000);
}

#[test]
fn the_checksum_covers_entry_point_length_bytes() {
    // A longer entry point, its checksum over all 20h bytes: valid.
    let e = entry_point(0x20, 100);
    assert_eq!(smbios::parse_entry_point(&e).unwrap().length, 0x20);
    // One byte past 18h changed: the sum is no longer zero.
    let mut bad = e.clone();
    bad[0x1C] ^= 0x01;
    assert!(matches!(
        smbios::parse_entry_point(&bad),
        Err(SmbiosError::BadChecksum { sum: 0x01 })
    ));
    // A byte past the length does not count.
    let mut longer = entry_point(0x18, 100);
    longer.extend_from_slice(&[0x77, 0x01]);
    assert!(smbios::parse_entry_point(&longer).is_ok());
}

#[test]
fn a_bad_entry_point_is_an_error_not_a_panic() {
    let good = entry_point(0x18, 100);
    assert_eq!(
        smbios::parse_entry_point(&good[..0x17]),
        Err(SmbiosError::NoEntryPoint)
    );
    let mut anchor = good.clone();
    anchor[0] = b'X';
    assert_eq!(
        smbios::parse_entry_point(&anchor),
        Err(SmbiosError::NoEntryPoint)
    );
    let mut short = good.clone();
    short[6] = 0x10;
    assert_eq!(
        smbios::parse_entry_point(&short),
        Err(SmbiosError::BadEntryLength(0x10))
    );
    let mut long = good;
    long[6] = 0x40;
    assert_eq!(
        smbios::parse_entry_point(&long),
        Err(SmbiosError::BadEntryLength(0x40))
    );
}

#[test]
fn the_search_skips_a_decoy_and_keeps_to_16_byte_boundaries() {
    let mut region = vec![0u8; 0x80];
    // A decoy anchor on a boundary whose checksum fails.
    let mut decoy = entry_point(0x18, 100);
    decoy[0x0C] ^= 0xFF;
    region[0x10..0x28].copy_from_slice(&decoy);
    // A valid entry point off the boundary: not where firmware puts one.
    let off = entry_point(0x18, 200);
    region[0x2C..0x44].copy_from_slice(&off);
    // The real one.
    let real = entry_point(0x18, 300);
    region[0x50..0x68].copy_from_slice(&real);
    let (at, e) = smbios::find_entry_point(&region).unwrap();
    assert_eq!(at, 0x50);
    assert_eq!(e.table_max_size, 300);
    assert_eq!(
        smbios::find_entry_point(&region[..0x50]),
        Err(SmbiosError::NoEntryPoint)
    );
}

#[test]
fn strings_are_numbered_from_one() {
    let mut table = structure(
        1,
        0x10,
        &formatted(
            0x1B,
            &[(0x04, &[2]), (0x05, &[1]), (0x06, &[0]), (0x07, &[3])],
        ),
        &["first", "second"],
    );
    table.extend(end_of_table(0x11));
    let all = smbios::structures(&table).unwrap();
    assert_eq!(all.len(), 2);
    let s = &all[0];
    assert_eq!(s.string(0x04), Some("second"));
    assert_eq!(s.string(0x05), Some("first"));
    assert_eq!(s.string(0x06), None, "0 means no string");
    assert_eq!(s.string(0x07), None, "there is no third string");
    assert_eq!(s.string(0x40), None, "past the formatted area");
    let sys = smbios::system(s);
    assert_eq!(sys.manufacturer.as_deref(), Some("second"));
    assert_eq!(sys.version, None);
}

#[test]
fn the_double_null_is_found_after_the_formatted_area() {
    // A formatted area full of zeros, then strings: a walker that looks
    // for 00 00 from the start of the structure stops inside it.
    let mut table = structure(16, 0x20, &[0u8; 0x13], &[]);
    table.extend(structure(
        17,
        0x21,
        &formatted(0x28, &[(0x10, &[1])]),
        &["DIMM_A1"],
    ));
    table.extend(end_of_table(0x22));
    let all = smbios::structures(&table).unwrap();
    let kinds: Vec<u8> = all.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [16, 17, 127]);
    assert_eq!(all[0].strings.len(), 0);
    assert_eq!(all[1].strings, ["DIMM_A1"]);
    assert_eq!(all[1].offset, 0x17 + 2);
    assert_eq!(all[2].handle, 0x22);
}

#[test]
fn the_model_table_walks_to_its_end() {
    let fleet = Fleet::generate(3);
    for s in &fleet.servers {
        let all = smbios::structures(&s.dmi_table).unwrap();
        // 0, 1, two 4s, per socket 16 + 24 × 17 + 19, and 127.
        assert_eq!(all.len(), 1 + 1 + 2 + 2 * 26 + 1);
        assert_eq!(all.last().unwrap().kind, 127);
        let handles: std::collections::BTreeSet<u16> = all.iter().map(|s| s.handle).collect();
        assert_eq!(handles.len(), all.len(), "handles are distinct");
    }
}

fn memory_with(size: u16, extended: Option<u32>) -> smbios::MemoryDevice {
    let mut fields: Vec<(usize, &[u8])> = Vec::new();
    let size_bytes = size.to_le_bytes();
    fields.push((0x0C, &size_bytes));
    let ext_bytes = extended.unwrap_or(0).to_le_bytes();
    let length = if extended.is_some() {
        fields.push((0x1C, &ext_bytes));
        0x22
    } else {
        0x1B
    };
    let s = structure(17, 1, &formatted(length, &fields), &[]);
    let mut table = s;
    table.extend(end_of_table(2));
    smbios::memory_device(&smbios::structures(&table).unwrap()[0])
}

#[test]
fn memory_sizes_follow_their_unit_bit_and_extended_size() {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * KIB;
    const GIB: u64 = 1024 * MIB;
    // DSP0134's own examples.
    assert_eq!(memory_with(0x8100, None).size, MemorySize::Bytes(256 * KIB));
    assert_eq!(memory_with(0x0100, None).size, MemorySize::Bytes(256 * MIB));
    assert_eq!(memory_with(0, None).size, MemorySize::NotInstalled);
    assert_eq!(memory_with(0xFFFF, None).size, MemorySize::Unknown);
    assert_eq!(
        memory_with(0x7FFF, Some(0x0000_8000)).size,
        MemorySize::Bytes(32 * GIB)
    );
    assert_eq!(
        memory_with(0x7FFF, Some(0x0002_0000)).size,
        MemorySize::Bytes(128 * GIB)
    );
    // Bit 31 is reserved: not part of the size.
    assert_eq!(
        memory_with(0x7FFF, Some(0x8001_0000)).size,
        MemorySize::Bytes(64 * GIB)
    );
    // 7FFFh says "look in Extended Size"; a structure too short to have
    // one does not know its size.
    assert_eq!(memory_with(0x7FFF, None).size, MemorySize::Unknown);
}

#[test]
fn a_short_structure_has_fewer_fields_not_an_error() {
    // A type 4 of an SMBIOS 2.0 length, 1Ah: no core or thread counts.
    let mut table = structure(
        4,
        1,
        &formatted(0x1A, &[(0x04, &[1]), (0x14, &3_000u16.to_le_bytes())]),
        &["CPU0"],
    );
    table.extend(end_of_table(2));
    let p = smbios::processor(&smbios::structures(&table).unwrap()[0]);
    assert_eq!(p.socket.as_deref(), Some("CPU0"));
    assert_eq!(p.max_speed_mhz, 3_000);
    assert_eq!(p.cores, None);
    assert_eq!(p.threads, None);
    assert!(!p.populated);
}

#[test]
fn core_count_ffh_means_core_count_2() {
    let mut table = structure(
        4,
        1,
        &formatted(
            0x33,
            &[
                (0x18, &[0x41]),
                (0x23, &[0xFF]),
                (0x25, &[0xFF]),
                (0x2A, &300u16.to_le_bytes()),
                (0x2E, &600u16.to_le_bytes()),
            ],
        ),
        &[],
    );
    table.extend(end_of_table(2));
    let p = smbios::processor(&smbios::structures(&table).unwrap()[0]);
    assert_eq!(p.cores, Some(300));
    assert_eq!(p.threads, Some(600));
    assert!(p.populated);
}

#[test]
fn a_broken_table_is_an_error_at_every_length() {
    let fleet = Fleet::generate(1);
    let table = &fleet.servers[0].dmi_table;
    // Every cut short of the end: an error, never a panic, never Ok.
    let end = smbios::structures(table).unwrap().last().unwrap().offset;
    for cut in (0..end).step_by(7) {
        assert!(smbios::structures(&table[..cut]).is_err(), "cut at {cut}");
    }
    assert_eq!(smbios::structures(&[]), Err(SmbiosError::NoEndOfTable));
    // A Length under the header's own 4 bytes.
    let mut bad = structure(1, 1, &[], &[]);
    bad[1] = 3;
    assert_eq!(
        smbios::structures(&bad),
        Err(SmbiosError::BadLength { offset: 0 })
    );
    // A string-set with no double null.
    let mut open = structure(1, 1, &[1, 0, 0, 0], &["x"]);
    open.pop();
    assert_eq!(
        smbios::structures(&open),
        Err(SmbiosError::Unterminated { offset: 0 })
    );
    let mut latin = structure(1, 1, &[1], &["x"]);
    latin[5] = 0xE9;
    latin.extend(end_of_table(2));
    assert_eq!(
        smbios::structures(&latin),
        Err(SmbiosError::NotUtf8 { offset: 0 })
    );
}

#[test]
fn the_model_server_inventory() {
    let fleet = Fleet::generate(2);
    let s = &fleet.servers[5];
    let inv = smbios::decode(&s.smbios_entry_point, &s.dmi_table).unwrap();
    let sys = inv.system.unwrap();
    assert_eq!(sys.product.as_deref(), Some("LM-4G model server"));
    assert_eq!(sys.serial.as_deref(), Some("MS004105"));
    assert_eq!(sys.family.as_deref(), Some("Model GPU nodes"));
    let fw = inv.firmware.unwrap();
    assert_eq!(fw.vendor.as_deref(), Some("Learn Model Firmware"));
    let version = fw.version.unwrap();
    let mut parts = version.split('.').map(|p| p.parse::<u8>().unwrap());
    assert_eq!(
        fw.release,
        Some((parts.next().unwrap(), parts.next().unwrap()))
    );
    assert_eq!(inv.processors.len(), 2);
    for p in &inv.processors {
        assert_eq!(p.max_speed_mhz, 3_700);
        assert_eq!(p.current_speed_mhz, 2_400);
        assert_eq!((p.cores, p.threads), (Some(64), Some(128)));
        assert!(p.populated);
    }
    assert_eq!(inv.memory.len(), 48);
    let first = &inv.memory[0];
    assert_eq!(first.device_locator.as_deref(), Some("CPU1_DIMM_A1"));
    assert_eq!(first.bank_locator.as_deref(), Some("P0_CHANNEL_A"));
    assert_eq!(first.size, MemorySize::Bytes(64 << 30));
    assert_eq!(first.speed_mts, Some(6_400));
    assert_eq!((first.total_width, first.data_width), (Some(80), Some(64)));
    assert_eq!(first.part_number.as_deref(), Some("M64G-6400R"));
    let last = inv.memory.last().unwrap();
    assert_eq!(last.device_locator.as_deref(), Some("CPU2_DIMM_L2"));
    let total: u64 = inv
        .memory
        .iter()
        .map(|m| match m.size {
            MemorySize::Bytes(b) => b,
            _ => 0,
        })
        .sum();
    assert_eq!(total, 3 << 40, "48 × 64 GiB = 3 TiB");
}

#[test]
fn a_table_longer_than_its_maximum_is_refused() {
    let fleet = Fleet::generate(1);
    let s = &fleet.servers[0];
    let mut table = s.dmi_table.clone();
    table.push(0);
    assert!(matches!(
        smbios::decode(&s.smbios_entry_point, &table),
        Err(SmbiosError::TableTooLong { .. })
    ));
}

#[test]
fn a_firmware_release_of_ffh_ffh_is_none() {
    // Type 0, 14h and 15h: 0FFh when the firmware does not use them.
    let release = |major: u8, minor: u8| {
        let mut table = structure(
            0,
            1,
            &formatted(0x18, &[(0x04, &[1]), (0x14, &[major, minor])]),
            &["Vendor"],
        );
        table.extend(end_of_table(2));
        smbios::firmware(&smbios::structures(&table).unwrap()[0]).release
    };
    assert_eq!(release(0xFF, 0xFF), None);
    assert_eq!(release(2, 9), Some((2, 9)));
}

#[test]
fn a_socket_is_populated_by_status_bit_6_alone() {
    let status = |byte: u8| {
        let mut table = structure(4, 1, &formatted(0x1A, &[(0x18, &[byte])]), &[]);
        table.extend(end_of_table(2));
        smbios::processor(&smbios::structures(&table).unwrap()[0]).populated
    };
    // 01h: "CPU Enabled" in bits 2:0, but bit 6 clear: an empty socket.
    assert!(!status(0x01));
    assert!(status(0x40));
    assert!(status(0x41));
}

#[test]
fn an_anchor_in_the_last_16_bytes_is_no_entry_point() {
    let mut region = vec![0u8; 0x40];
    region[0x30..0x35].copy_from_slice(b"_SM3_");
    assert_eq!(
        smbios::find_entry_point(&region),
        Err(SmbiosError::NoEntryPoint)
    );
    assert_eq!(
        smbios::parse_entry_point(&region[0x30..]),
        Err(SmbiosError::NoEntryPoint)
    );
}

#[test]
fn core_count_ffh_in_a_structure_too_short_for_core_count_2_is_none() {
    // Length 2Ah: Core Count (23h) is there, Core Count 2 (2Ah) is not.
    let mut table = structure(
        4,
        1,
        &formatted(0x2A, &[(0x23, &[0xFF]), (0x25, &[0xFF])]),
        &[],
    );
    table.extend(end_of_table(2));
    let p = smbios::processor(&smbios::structures(&table).unwrap()[0]);
    assert_eq!(p.cores, None);
    assert_eq!(p.threads, None);
}

#[test]
fn a_speed_of_ffffh_is_in_the_extended_speed() {
    // DSP0134 3.10.0, type 17: Speed at 15h, "FFFFh = the speed is 65,535
    // MT/s or greater, and the actual speed is stored in the Extended
    // Speed field"; Extended Speed at 54h, bits 30:0 (7.18.14).
    let speed = |word: u16, extended: u32| {
        let mut table = structure(
            17,
            1,
            &formatted(
                0x5C,
                &[(0x15, &word.to_le_bytes()), (0x54, &extended.to_le_bytes())],
            ),
            &[],
        );
        table.extend(end_of_table(2));
        smbios::memory_device(&smbios::structures(&table).unwrap()[0]).speed_mts
    };
    assert_eq!(speed(6_400, 0), Some(6_400));
    assert_eq!(speed(0, 0), None);
    assert_eq!(speed(0xFFFF, 70_000), Some(70_000));
    assert_eq!(
        speed(0xFFFF, 0x8000_0000 | 70_000),
        Some(70_000),
        "bit 31 is reserved"
    );
}
