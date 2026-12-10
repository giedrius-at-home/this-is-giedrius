//! Milestone 3: a tar archive, read and written by hand.
//!
//! Run with `cargo test --test m3_tar`.
//!
//! The last tests compare with the `tar` command of the machine. Where
//! there is none they print one line saying they were skipped, and pass.

mod common;

use std::fs;
use std::process::{Command, Stdio};

use common::{Scratch, say, text};
use container_runtime::tar::{
    BLOCK, Entry, Kind, TarError, checksum, header_block, parse_header, parse_octal, read_archive,
    write_archive,
};

/// The header of `entry`; it must be writable.
fn block_of(entry: &Entry) -> [u8; BLOCK] {
    header_block(entry).unwrap_or_else(|e| panic!("{entry:?} should have a header, but: {e:?}"))
}

/// A header changed by `change`, with its checksum made right again.
fn changed(entry: &Entry, change: impl FnOnce(&mut [u8; BLOCK])) -> [u8; BLOCK] {
    let mut block = block_of(entry);
    change(&mut block);
    let sum = format!("{:06o}\0 ", checksum(&block));
    block[148..156].copy_from_slice(sum.as_bytes());
    block
}

/// What `parse_header` makes of a block that must be a member.
fn parsed(block: &[u8; BLOCK]) -> (Entry, u64) {
    match parse_header(block) {
        Ok(Some(found)) => found,
        other => panic!("the block should be a member, but is {other:?}"),
    }
}

// Numbers.

#[test]
fn octal_fields_are_digits_ended_by_a_zero_byte_or_a_space() {
    assert_eq!(parse_octal(b"0000644\0"), Ok(0o644));
    assert_eq!(parse_octal(b"0000644 "), Ok(0o644));
    assert_eq!(parse_octal(b"00000001750\0"), Ok(1000));
    assert_eq!(parse_octal(b"644\0\0\0\0\0"), Ok(0o644));
    assert_eq!(parse_octal(b"   644 \0"), Ok(0o644), "leading spaces");
    assert_eq!(
        parse_octal(b"77777777777\0"),
        Ok(8_589_934_591),
        "the largest size"
    );
    assert_eq!(
        parse_octal(b"12345670"),
        Ok(0o12345670),
        "no end mark at all"
    );
    assert_eq!(parse_octal(b"7"), Ok(7));
}

#[test]
fn an_octal_field_without_digits_is_zero() {
    assert_eq!(parse_octal(b"\0\0\0\0\0\0\0\0"), Ok(0));
    assert_eq!(parse_octal(b"        "), Ok(0));
    assert_eq!(parse_octal(b"   \0    "), Ok(0));
    assert_eq!(parse_octal(b""), Ok(0));
}

#[test]
fn what_follows_the_end_mark_is_not_read() {
    assert_eq!(parse_octal(b"12\0junk9"), Ok(0o12));
    assert_eq!(parse_octal(b"12 999\0"), Ok(0o12));
}

#[test]
fn an_octal_field_takes_octal_digits_only() {
    assert_eq!(parse_octal(b"0000648\0"), Err(TarError::BadNumber));
    assert_eq!(parse_octal(b"0000649\0"), Err(TarError::BadNumber));
    assert_eq!(parse_octal(b"00x0644\0"), Err(TarError::BadNumber));
    assert_eq!(parse_octal(b"-000644\0"), Err(TarError::BadNumber));
    assert_eq!(parse_octal(b"+000644\0"), Err(TarError::BadNumber));
    // GNU tar's binary form for huge sizes: the top bit of the first
    // byte is set.
    assert_eq!(
        parse_octal(&[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]),
        Err(TarError::BadNumber)
    );
    // 23 digits of 7 are 2⁶⁹ − 1.
    assert_eq!(
        parse_octal(b"77777777777777777777777"),
        Err(TarError::BadNumber),
        "a number that does not fit is refused, not cut"
    );
    assert_eq!(
        parse_octal(b"1777777777777777777777"),
        Ok(u64::MAX),
        "2⁶⁴ − 1 still fits"
    );
}

// The header, byte by byte.

#[test]
fn a_files_header_has_every_field_in_its_place() {
    let entry = Entry {
        path: "etc/hostname".to_owned(),
        kind: Kind::File,
        mode: 0o644,
        uid: 1000,
        gid: 50,
        mtime: 1_700_000_000,
        link: String::new(),
        data: b"box\n".to_vec(),
    };
    let block = block_of(&entry);

    let mut name = [0u8; 100];
    name[..12].copy_from_slice(b"etc/hostname");
    assert_eq!(&block[0..100], &name, "the name, then zero bytes");
    assert_eq!(&block[100..108], b"0000644\0", "mode");
    assert_eq!(&block[108..116], b"0001750\0", "uid 1000");
    assert_eq!(&block[116..124], b"0000062\0", "gid 50");
    assert_eq!(
        &block[124..136],
        b"00000000004\0",
        "size: four bytes of data"
    );
    assert_eq!(&block[136..148], b"14524770400\0", "mtime");
    assert_eq!(block[156], b'0', "typeflag of a file");
    assert_eq!(&block[157..257], &[0u8; 100], "no link name");
    assert_eq!(&block[257..263], b"ustar\0", "magic");
    assert_eq!(&block[263..265], b"00", "version");
    assert_eq!(&block[265..500], &[0u8; 235], "names, devices and prefix");
    assert_eq!(&block[500..512], &[0u8; 12], "the unused end");
}

#[test]
fn the_checksum_counts_its_own_field_as_spaces() {
    let mut block = [0u8; BLOCK];
    assert_eq!(
        checksum(&block),
        8 * 32,
        "512 zero bytes, eight read as spaces"
    );
    block[0] = b'a';
    assert_eq!(checksum(&block), 8 * 32 + 97);
    block[148..156].copy_from_slice(b"7777777\0");
    assert_eq!(
        checksum(&block),
        8 * 32 + 97,
        "whatever is in the field itself does not count"
    );
    block[147] = 1;
    block[156] = 2;
    assert_eq!(checksum(&block), 8 * 32 + 97 + 3, "its neighbours do");
    assert_eq!(
        checksum(&[0xff; BLOCK]),
        504 * 255 + 8 * 32,
        "bytes are unsigned"
    );
}

#[test]
fn a_header_stores_its_checksum_as_six_digits_a_zero_byte_and_a_space() {
    let block = block_of(&Entry::file("a", 0o644, b""));
    // 'a' 97; mode 7×48 + 6 + 4 + 4; uid, gid 7×48 each; size, mtime
    // 11×48 each; the checksum's spaces 8×32; typeflag 48; magic
    // 117 + 115 + 116 + 97 + 114; version 2×48.
    let expected: u32 = 97 + (7 * 48 + 14) + 2 * 7 * 48 + 2 * 11 * 48 + 8 * 32 + 48 + 559 + 96;
    assert_eq!(checksum(&block), expected);
    assert_eq!(&block[148..156], format!("{expected:06o}\0 ").as_bytes());
}

#[test]
fn each_kind_has_its_typeflag() {
    assert_eq!(block_of(&Entry::file("f", 0o644, b"x"))[156], b'0');
    assert_eq!(block_of(&Entry::hardlink("h", "f"))[156], b'1');
    assert_eq!(block_of(&Entry::symlink("s", "f"))[156], b'2');
    assert_eq!(block_of(&Entry::dir("d", 0o755))[156], b'5');
    let fifo = Entry {
        kind: Kind::Other(b'6'),
        ..Entry::file("p", 0o600, b"")
    };
    assert_eq!(block_of(&fifo)[156], b'6');
}

#[test]
fn the_constructors_fill_in_the_rest() {
    let file = Entry::file("bin/tool", 0o755, b"#!/bin/sh\n");
    assert_eq!(
        file,
        Entry {
            path: "bin/tool".to_owned(),
            kind: Kind::File,
            mode: 0o755,
            uid: 0,
            gid: 0,
            mtime: 0,
            link: String::new(),
            data: b"#!/bin/sh\n".to_vec(),
        }
    );
    let dir = Entry::dir("var/log", 0o750);
    assert_eq!(
        (dir.kind, dir.mode, dir.data.len()),
        (Kind::Directory, 0o750, 0)
    );
    let symlink = Entry::symlink("bin/sh", "busybox");
    assert_eq!(
        (symlink.kind, symlink.mode, symlink.link.as_str()),
        (Kind::SymLink, 0o777, "busybox")
    );
    let hardlink = Entry::hardlink("bin/ls", "bin/busybox");
    assert_eq!(
        (hardlink.kind, hardlink.mode, hardlink.link.as_str()),
        (Kind::HardLink, 0o644, "bin/busybox")
    );
    assert_eq!(hardlink.path, "bin/ls");
}

#[test]
fn a_link_stores_its_target_and_no_size() {
    let block = block_of(&Entry::symlink("bin/sh", "/bin/busybox"));
    assert_eq!(&block[157..169], b"/bin/busybox");
    assert_eq!(block[169], 0);
    assert_eq!(&block[124..136], b"00000000000\0");
    assert_eq!(&block[100..108], b"0000777\0");

    // Whatever data an entry that is not a file carries is not written.
    let odd = Entry {
        data: b"ignored".to_vec(),
        ..Entry::dir("d", 0o755)
    };
    assert_eq!(&block_of(&odd)[124..136], b"00000000000\0");
    let bytes = write_archive(&[odd]).expect("the archive is written");
    assert_eq!(
        bytes.len(),
        3 * BLOCK,
        "a header and the two blocks of the end"
    );
}

// Reading a header.

#[test]
fn a_header_reads_back_as_it_was_written() {
    let entry = Entry {
        path: "usr/share/doc/readme".to_owned(),
        kind: Kind::File,
        mode: 0o4755,
        uid: 2_097_151,
        gid: 7,
        mtime: 8_589_934_591,
        link: String::new(),
        data: vec![1; 1300],
    };
    let (read, size) = parsed(&block_of(&entry));
    assert_eq!(size, 1300, "the data that follows");
    assert_eq!(
        read,
        Entry {
            data: Vec::new(),
            ..entry
        },
        "everything but the data, which is not in the header"
    );

    for entry in [
        Entry::dir("usr/share", 0o755),
        Entry::symlink("lib64", "usr/lib64"),
        Entry::hardlink("usr/bin/gunzip", "usr/bin/gzip"),
    ] {
        assert_eq!(parsed(&block_of(&entry)), (entry, 0));
    }
}

#[test]
fn a_block_of_zeros_is_the_end() {
    assert_eq!(parse_header(&[0u8; BLOCK]), Ok(None));
}

#[test]
fn a_header_must_say_ustar() {
    let entry = Entry::file("a", 0o644, b"");
    let block = changed(&entry, |block| {
        block[257..263].copy_from_slice(b"tar\0\0\0")
    });
    assert_eq!(parse_header(&block), Err(TarError::NotUstar));
    // A block that is neither zeros nor a header.
    assert_eq!(parse_header(&[b'x'; BLOCK]), Err(TarError::NotUstar));
    let mut nearly = [0u8; BLOCK];
    nearly[511] = 1;
    assert_eq!(parse_header(&nearly), Err(TarError::NotUstar));
}

#[test]
fn gnu_tars_magic_is_accepted() {
    // GNU tar's own format writes "ustar" and two spaces and a zero
    // byte where POSIX has a zero byte and "00".
    let entry = Entry::file("a", 0o644, b"");
    let block = changed(&entry, |block| {
        block[257..265].copy_from_slice(b"ustar  \0")
    });
    assert_eq!(parsed(&block), (entry, 0));
}

#[test]
fn a_header_with_a_wrong_checksum_is_refused() {
    let entry = Entry::file("etc/passwd", 0o644, b"root");
    let mut block = block_of(&entry);
    block[0] ^= 1;
    assert_eq!(parse_header(&block), Err(TarError::BadChecksum));

    let mut block = block_of(&entry);
    block[150] = if block[150] == b'7' { b'6' } else { b'7' };
    assert_eq!(parse_header(&block), Err(TarError::BadChecksum));
}

#[test]
fn the_magic_is_checked_before_the_checksum_and_that_before_the_numbers() {
    let entry = Entry::file("a", 0o644, b"");
    let mut block = block_of(&entry);
    block[257] = b'U';
    assert_eq!(
        parse_header(&block),
        Err(TarError::NotUstar),
        "the checksum is wrong as well now, but the magic comes first"
    );

    let mut block = block_of(&entry);
    block[100..108].copy_from_slice(b"00006z4\0");
    assert_eq!(parse_header(&block), Err(TarError::BadChecksum));
    let block = changed(&entry, |block| {
        block[100..108].copy_from_slice(b"00006z4\0")
    });
    assert_eq!(parse_header(&block), Err(TarError::BadNumber));
    let block = changed(&entry, |block| {
        block[124..136].copy_from_slice(b"0000000000k\0")
    });
    assert_eq!(parse_header(&block), Err(TarError::BadNumber));
}

#[test]
fn an_old_archives_zero_typeflag_is_a_file() {
    let entry = Entry::file("old", 0o600, b"abc");
    let block = changed(&entry, |block| block[156] = 0);
    assert_eq!(parsed(&block).0.kind, Kind::File);
    assert_eq!(parsed(&block).1, 3);
}

#[test]
fn an_unknown_typeflag_is_kept_for_the_caller() {
    let entry = Entry::file("pax", 0o644, b"19 path=longname\n");
    for flag in *b"xgL7" {
        let block = changed(&entry, |block| block[156] = flag);
        let (read, size) = parsed(&block);
        assert_eq!(read.kind, Kind::Other(flag));
        assert_eq!(size, 17, "its data follows like a file's");
    }
}

#[test]
fn links_directories_and_devices_have_no_data_whatever_their_size_says() {
    // Some writers store a size for a directory or a hard link. No
    // data follows it, and a reader that believed the field would take
    // the next headers for data.
    let size = b"00000001000\0";
    for (entry, flag) in [
        (Entry::hardlink("h", "f"), b'1'),
        (Entry::symlink("s", "f"), b'2'),
        (Entry::dir("d", 0o755), b'5'),
        (Entry::dir("chardev", 0o600), b'3'),
        (Entry::dir("blockdev", 0o600), b'4'),
        (Entry::dir("fifo", 0o600), b'6'),
    ] {
        let block = changed(&entry, |block| {
            block[124..136].copy_from_slice(size);
            block[156] = flag;
        });
        assert_eq!(parsed(&block).1, 0, "typeflag {}", flag as char);
    }
}

#[test]
fn a_name_may_fill_its_field_with_no_zero_byte_after_it() {
    let path = "d/".repeat(49) + "ab";
    assert_eq!(path.len(), 100);
    let block = block_of(&Entry::file(&path, 0o644, b""));
    assert_eq!(&block[0..100], path.as_bytes());
    assert_eq!(&block[345..500], &[0u8; 155], "100 bytes need no prefix");
    assert_eq!(
        parsed(&block).0.path,
        path,
        "the name ends where the field ends"
    );

    let target = "t".repeat(100);
    let block = block_of(&Entry::symlink("link", &target));
    assert_eq!(&block[157..257], target.as_bytes());
    assert_eq!(parsed(&block).0.link, target);
}

#[test]
fn a_long_path_is_cut_at_a_slash_into_prefix_and_name() {
    let dir = "layers/".to_owned() + &"x".repeat(80);
    let path = format!("{dir}/data/file.bin");
    assert_eq!(path.len(), 101, "one byte too long for the name");
    let block = block_of(&Entry::file(&path, 0o644, b""));

    let end_of = |field: &[u8]| field.iter().position(|b| *b == 0).unwrap_or(field.len());
    let name = &block[0..100];
    let name = std::str::from_utf8(&name[..end_of(name)]).unwrap();
    let prefix = &block[345..500];
    let prefix = std::str::from_utf8(&prefix[..end_of(prefix)]).unwrap();
    assert!(!prefix.is_empty(), "a path of 101 bytes needs the prefix");
    assert!(!name.is_empty() && !name.starts_with('/') && !prefix.ends_with('/'));
    assert_eq!(
        format!("{prefix}/{name}"),
        path,
        "the slash at the cut is not stored"
    );
    assert_eq!(parsed(&block).0.path, path);
}

#[test]
fn the_longest_path_is_155_and_100_bytes_around_a_slash() {
    let prefix = "p".repeat(155);
    let name = "n".repeat(100);
    let path = format!("{prefix}/{name}");
    let block = block_of(&Entry::file(&path, 0o644, b""));
    assert_eq!(&block[345..500], prefix.as_bytes());
    assert_eq!(&block[0..100], name.as_bytes());
    assert_eq!(parsed(&block).0.path, path);
}

#[test]
fn a_path_that_cannot_be_cut_is_too_long() {
    let too_long = |path: String| {
        assert_eq!(
            header_block(&Entry::file(&path, 0o644, b"")),
            Err(TarError::TooLong(path.clone())),
            "a path of {} bytes",
            path.len()
        );
    };
    too_long("n".repeat(101));
    too_long(format!("{}/{}", "p".repeat(156), "n".repeat(100)));
    too_long(format!("{}/{}", "p".repeat(155), "n".repeat(101)));
    too_long(format!(
        "{}/{}/{}",
        "a".repeat(100),
        "b".repeat(100),
        "c".repeat(101)
    ));
    // The only slash is the last byte: nothing would be left as name.
    too_long("d".repeat(120) + "/");

    let target = "t".repeat(101);
    assert_eq!(
        header_block(&Entry::symlink("link", &target)),
        Err(TarError::TooLong(target))
    );
}

#[test]
fn a_cut_is_found_among_several_slashes() {
    // Cutting at the first slash leaves a name of 152 bytes, cutting at
    // the last a prefix of 212: only the middle one works.
    let path = format!(
        "{}/{}/{}/{}",
        "a".repeat(90),
        "b".repeat(60),
        "c".repeat(60),
        "d".repeat(30)
    );
    let block = block_of(&Entry::file(&path, 0o644, b""));
    assert_eq!(parsed(&block).0.path, path);
}

#[test]
fn a_number_too_large_for_its_field_is_refused() {
    let big = Entry {
        uid: 2_097_152,
        ..Entry::file("a", 0o644, b"")
    };
    assert_eq!(header_block(&big), Err(TarError::TooBig(2_097_152)));
    let big = Entry {
        mtime: 8_589_934_592,
        ..Entry::file("a", 0o644, b"")
    };
    assert_eq!(header_block(&big), Err(TarError::TooBig(8_589_934_592)));
    let big = Entry {
        mode: 0o10000000,
        ..Entry::file("a", 0o644, b"")
    };
    assert_eq!(header_block(&big), Err(TarError::TooBig(0o10000000)));
}

#[test]
fn a_name_must_be_utf8() {
    let entry = Entry::file("abc", 0o644, b"");
    let block = changed(&entry, |block| block[1] = 0xff);
    assert_eq!(parse_header(&block), Err(TarError::NotUtf8));
    let block = changed(&Entry::symlink("s", "abc"), |block| block[158] = 0xff);
    assert_eq!(parse_header(&block), Err(TarError::NotUtf8));
}

// Whole archives.

#[test]
fn an_empty_archive_is_two_blocks_of_zeros() {
    let bytes = write_archive(&[]).expect("an empty archive is written");
    assert_eq!(bytes, vec![0u8; 2 * BLOCK]);
    assert_eq!(read_archive(&bytes), Ok(Vec::new()));
    assert_eq!(
        read_archive(&[]),
        Ok(Vec::new()),
        "no bytes at all is empty too"
    );
}

#[test]
fn data_is_padded_to_whole_blocks() {
    for (length, blocks) in [
        (0, 0),
        (1, 1),
        (511, 1),
        (512, 1),
        (513, 2),
        (1024, 2),
        (1025, 3),
    ] {
        let data = vec![0xa5u8; length];
        let bytes = write_archive(&[Entry::file("f", 0o644, &data)]).unwrap();
        assert_eq!(
            bytes.len(),
            (1 + blocks + 2) * BLOCK,
            "{length} bytes of data take {blocks} blocks"
        );
        assert_eq!(&bytes[BLOCK..BLOCK + length], &data[..]);
        assert!(
            bytes[BLOCK + length..].iter().all(|byte| *byte == 0),
            "the padding and the end are zero bytes"
        );
        assert_eq!(
            read_archive(&bytes),
            Ok(vec![Entry::file("f", 0o644, &data)])
        );
    }
}

/// A small image layer with one of everything.
fn sample() -> Vec<Entry> {
    vec![
        Entry::dir("etc", 0o755),
        Entry::file("etc/hostname", 0o644, b"box\n"),
        Entry::file("etc/empty", 0o600, b""),
        Entry::dir("bin", 0o755),
        Entry::file("bin/tool", 0o755, &[7u8; 1000]),
        Entry::symlink("bin/sh", "tool"),
        Entry::hardlink("bin/also-tool", "bin/tool"),
        Entry::file("etc/blocks", 0o644, &[9u8; 1024]),
    ]
}

#[test]
fn an_archive_reads_back_as_it_was_written() {
    let entries = sample();
    let bytes = write_archive(&entries).expect("the archive is written");
    assert_eq!(bytes.len() % BLOCK, 0);
    // Eight headers, 1 + 2 + 2 blocks of data, two blocks of the end.
    assert_eq!(bytes.len(), (8 + 5 + 2) * BLOCK);
    assert_eq!(read_archive(&bytes), Ok(entries));
}

#[test]
fn reading_stops_at_the_first_block_of_zeros() {
    let mut bytes = write_archive(&sample()[..2]).unwrap();
    // What comes after the end is not looked at, whatever it is.
    bytes.extend_from_slice(&[b'x'; 700]);
    assert_eq!(read_archive(&bytes), Ok(sample()[..2].to_vec()));
}

#[test]
fn an_archive_without_its_end_is_still_read() {
    let bytes = write_archive(&sample()).unwrap();
    let cut = &bytes[..bytes.len() - 2 * BLOCK];
    assert_eq!(
        read_archive(cut),
        Ok(sample()),
        "cut exactly after a member"
    );
    let cut = &bytes[..bytes.len() - BLOCK];
    assert_eq!(
        read_archive(cut),
        Ok(sample()),
        "one block of zeros is enough"
    );
}

#[test]
fn an_archive_cut_inside_a_block_or_a_members_data_is_truncated() {
    let bytes = write_archive(&sample()).unwrap();
    assert_eq!(
        read_archive(&bytes[..100]),
        Err(TarError::Truncated),
        "in the first header"
    );
    assert_eq!(
        read_archive(&bytes[..BLOCK + 17]),
        Err(TarError::Truncated),
        "in the second header"
    );
    // etc/hostname is the second member: its header is block 1 and its
    // four bytes of data, with padding, are block 2.
    assert_eq!(
        read_archive(&bytes[..2 * BLOCK]),
        Err(TarError::Truncated),
        "the header says four bytes follow, and nothing does"
    );
    assert_eq!(
        read_archive(&bytes[..2 * BLOCK + 4]),
        Err(TarError::Truncated),
        "the data is there but its padding is not"
    );
    assert_eq!(
        read_archive(&bytes[..3 * BLOCK]),
        Ok(sample()[..2].to_vec()),
        "cut after the padding, it is whole"
    );
}

#[test]
fn a_size_larger_than_the_archive_is_truncated_not_a_panic() {
    let entry = Entry::file("big", 0o644, b"");
    let block = changed(&entry, |block| {
        block[124..136].copy_from_slice(b"77777777777\0")
    });
    let mut bytes = block.to_vec();
    bytes.extend_from_slice(&[0u8; 2 * BLOCK]);
    assert_eq!(read_archive(&bytes), Err(TarError::Truncated));
}

#[test]
fn a_broken_member_stops_the_reading() {
    let mut bytes = write_archive(&sample()).unwrap();
    // The third header is block 3 (after two headers and one block of
    // data).
    bytes[3 * BLOCK] ^= 0x20;
    assert_eq!(read_archive(&bytes), Err(TarError::BadChecksum));
    let mut bytes = write_archive(&sample()).unwrap();
    bytes[3 * BLOCK + 257] = b'x';
    assert_eq!(read_archive(&bytes), Err(TarError::NotUstar));
}

#[test]
fn a_member_that_cannot_be_written_fails_the_archive() {
    let entries = [
        Entry::file("ok", 0o644, b""),
        Entry::file(&"n".repeat(101), 0o644, b""),
    ];
    assert_eq!(
        write_archive(&entries),
        Err(TarError::TooLong("n".repeat(101)))
    );
}

// Beside the real thing.

/// Whether the machine has a `tar` command that knows the ustar format.
fn tar_or_skip(test: &str) -> bool {
    let found = Command::new("tar")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !found {
        say(&format!("{test}: skipped: this machine has no tar command"));
    }
    found
}

#[test]
fn the_tar_command_reads_what_this_writer_writes() {
    if !tar_or_skip("the_tar_command_reads_what_this_writer_writes") {
        return;
    }
    let scratch = Scratch::new("m3-ours");
    let long = format!("{}/{}/deep.txt", "a".repeat(90), "b".repeat(90));
    let mut entries = sample();
    entries.push(Entry::dir(&"a".repeat(90), 0o755));
    entries.push(Entry::dir(
        &format!("{}/{}", "a".repeat(90), "b".repeat(90)),
        0o755,
    ));
    entries.push(Entry::file(&long, 0o640, b"deep\n"));
    let archive = scratch.join("ours.tar");
    fs::write(&archive, write_archive(&entries).unwrap()).unwrap();

    let out = scratch.join("out");
    fs::create_dir(&out).unwrap();
    let extracted = Command::new("tar")
        .arg("-xpf")
        .arg(&archive)
        .arg("-C")
        .arg(&out)
        .output()
        .expect("tar runs");
    assert!(
        extracted.status.success() && extracted.stderr.is_empty(),
        "tar should take the archive without a word, but said: {}",
        String::from_utf8_lossy(&extracted.stderr)
    );
    assert_eq!(text(&out.join("etc/hostname")), "box\n");
    assert_eq!(fs::read(out.join("bin/tool")).unwrap(), vec![7u8; 1000]);
    assert_eq!(fs::read(out.join("etc/blocks")).unwrap(), vec![9u8; 1024]);
    assert_eq!(fs::read(out.join("etc/empty")).unwrap(), b"");
    assert_eq!(common::mode(&out.join("bin/tool")), 0o755);
    assert_eq!(common::mode(&out.join("etc/empty")), 0o600);
    assert_eq!(
        fs::read_link(out.join("bin/sh")).unwrap().to_str(),
        Some("tool")
    );
    assert_eq!(
        fs::read(out.join("bin/also-tool")).unwrap(),
        vec![7u8; 1000]
    );
    assert_eq!(text(&out.join(&long)), "deep\n");
}

#[test]
fn this_reader_reads_what_the_tar_command_writes() {
    if !tar_or_skip("this_reader_reads_what_the_tar_command_writes") {
        return;
    }
    let scratch = Scratch::new("m3-theirs");
    let tree = scratch.join("tree");
    let deep = format!("{}/{}", "a".repeat(90), "b".repeat(90));
    fs::create_dir_all(tree.join("etc")).unwrap();
    fs::create_dir_all(tree.join(&deep)).unwrap();
    fs::write(tree.join("etc/hostname"), "box\n").unwrap();
    fs::write(tree.join("etc/big"), vec![3u8; 5000]).unwrap();
    fs::write(tree.join(&deep).join("deep.txt"), "deep\n").unwrap();
    std::os::unix::fs::symlink("hostname", tree.join("etc/name")).unwrap();
    fs::hard_link(tree.join("etc/hostname"), tree.join("etc/twin")).unwrap();

    let archive = scratch.join("theirs.tar");
    // Named in this order, so that the hard link comes second.
    let made = Command::new("tar")
        .arg("--format=ustar")
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&tree)
        .args(["etc/hostname", "etc/twin", "etc/name", "etc/big"])
        .arg(format!("{deep}/deep.txt"))
        .output()
        .expect("tar runs");
    assert!(
        made.status.success(),
        "tar should write the archive, but said: {}",
        String::from_utf8_lossy(&made.stderr)
    );

    let entries = read_archive(&fs::read(&archive).unwrap()).expect("tar's archive is read");
    let seen: Vec<(&str, Kind, &str, usize)> = entries
        .iter()
        .map(|e| (e.path.as_str(), e.kind, e.link.as_str(), e.data.len()))
        .collect();
    let long = format!("{deep}/deep.txt");
    assert_eq!(
        seen,
        [
            ("etc/hostname", Kind::File, "", 4),
            ("etc/twin", Kind::HardLink, "etc/hostname", 0),
            ("etc/name", Kind::SymLink, "hostname", 0),
            ("etc/big", Kind::File, "", 5000),
            (long.as_str(), Kind::File, "", 5),
        ]
    );
    assert_eq!(entries[0].data, b"box\n");
    assert_eq!(entries[3].data, vec![3u8; 5000]);
    assert_eq!(entries[0].mode, common::mode(&tree.join("etc/hostname")));
    assert_eq!(entries[0].uid, common::euid());
    assert!(entries[0].mtime > 1_600_000_000, "a time of this decade");
}
