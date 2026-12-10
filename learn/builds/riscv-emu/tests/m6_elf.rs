//! Milestone 6: loading an ELF executable.
//!
//! Run with `cargo test --test m6_elf`.
//!
//! No toolchain is needed: `elf` below builds a small but valid ELF32
//! file in memory, the same way a linker lays one out. Read it beside
//! the layout in the documentation of `parse_elf`.

use riscv_emu::{Cpu, Elf, ElfError, Error, Segment, parse_elf};

const MEMORY: usize = 64 * 1024;

const PT_LOAD: u32 = 1;
const PT_NOTE: u32 = 4;
const PT_RISCV_ATTRIBUTES: u32 = 0x7000_0003;

// Where some header fields are in the file.
const EI_CLASS: usize = 4;
const EI_DATA: usize = 5;
const E_TYPE: usize = 16;
const E_MACHINE: usize = 18;
const E_PHOFF: usize = 28;
const E_PHNUM: usize = 44;

/// One program header and the bytes it describes.
struct Piece {
    kind: u32,
    addr: u32,
    data: Vec<u8>,
    mem_size: u32,
}

/// A loadable segment that is as large in memory as in the file.
fn load(addr: u32, data: &[u8]) -> Piece {
    Piece {
        kind: PT_LOAD,
        addr,
        data: data.to_vec(),
        mem_size: data.len() as u32,
    }
}

fn put16(image: &mut Vec<u8>, value: u16) {
    image.extend_from_slice(&value.to_le_bytes());
}

fn put32(image: &mut Vec<u8>, value: u32) {
    image.extend_from_slice(&value.to_le_bytes());
}

/// An ELF32 little-endian RISC-V executable: the 52-byte header, one
/// 32-byte program header for each piece, then the pieces' bytes.
fn elf(entry: u32, pieces: &[Piece]) -> Vec<u8> {
    let mut image = Vec::new();
    // e_ident: the magic, 32-bit, little-endian, version 1, then padding.
    image.extend_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1, 1, 0]);
    image.extend_from_slice(&[0; 8]);
    put16(&mut image, 2); // e_type: an executable
    put16(&mut image, 243); // e_machine: RISC-V
    put32(&mut image, 1); // e_version
    put32(&mut image, entry); // e_entry
    put32(&mut image, 52); // e_phoff: the program headers follow at once
    put32(&mut image, 0); // e_shoff: no section headers
    put32(&mut image, 0); // e_flags
    put16(&mut image, 52); // e_ehsize
    put16(&mut image, 32); // e_phentsize
    put16(&mut image, pieces.len() as u16); // e_phnum
    put16(&mut image, 40); // e_shentsize
    put16(&mut image, 0); // e_shnum
    put16(&mut image, 0); // e_shstrndx
    assert_eq!(image.len(), 52);

    let mut offset = 52 + 32 * pieces.len() as u32;
    for piece in pieces {
        put32(&mut image, piece.kind); // p_type
        put32(&mut image, offset); // p_offset
        put32(&mut image, piece.addr); // p_vaddr
        put32(&mut image, piece.addr); // p_paddr
        put32(&mut image, piece.data.len() as u32); // p_filesz
        put32(&mut image, piece.mem_size); // p_memsz
        put32(&mut image, 7); // p_flags: read, write, execute
        put32(&mut image, 4); // p_align
        offset += piece.data.len() as u32;
    }
    for piece in pieces {
        image.extend_from_slice(&piece.data);
    }
    image
}

/// Instruction words as the bytes they are in a file.
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

const EXIT_42: [u32; 3] = [
    0x02a00513, // addi a0, x0, 42
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

/// The smallest executable these tests use: `EXIT_42` at 0x1000.
fn exit_42() -> Vec<u8> {
    elf(0x1000, &[load(0x1000, &bytes(&EXIT_42))])
}

// Reading the file.

#[test]
fn parses_the_entry_and_the_segment() {
    assert_eq!(
        parse_elf(&exit_42()),
        Ok(Elf {
            entry: 0x1000,
            segments: vec![Segment {
                addr: 0x1000,
                data: bytes(&EXIT_42),
                mem_size: 12,
            }],
        })
    );
}

#[test]
fn parses_segments_in_the_order_of_the_file() {
    let image = elf(
        0x2000,
        &[
            load(0x2000, &[1, 2, 3, 4]),
            load(0x1000, &[5, 6]),
            load(0x3000, &[]),
        ],
    );
    let elf = parse_elf(&image).expect("a valid file");
    assert_eq!(elf.entry, 0x2000);
    let found: Vec<(u32, &[u8])> = elf
        .segments
        .iter()
        .map(|s| (s.addr, s.data.as_slice()))
        .collect();
    assert_eq!(
        found,
        [
            (0x2000, &[1, 2, 3, 4][..]),
            (0x1000, &[5, 6][..]),
            (0x3000, &[][..])
        ]
    );
}

#[test]
fn a_segment_may_be_larger_in_memory_than_in_the_file() {
    let piece = Piece {
        kind: PT_LOAD,
        addr: 0x2000,
        data: vec![1, 2, 3, 4],
        mem_size: 16,
    };
    let elf = parse_elf(&elf(0x1000, &[piece])).expect("a valid file");
    assert_eq!(
        elf.segments,
        [Segment {
            addr: 0x2000,
            data: vec![1, 2, 3, 4],
            mem_size: 16,
        }]
    );
}

#[test]
fn program_headers_that_are_not_pt_load_are_skipped() {
    let attributes = Piece {
        kind: PT_RISCV_ATTRIBUTES,
        addr: 0,
        data: b"Ariscv".to_vec(),
        mem_size: 0,
    };
    let note = Piece {
        kind: PT_NOTE,
        addr: 0xffff_0000,
        data: vec![0xee; 20],
        mem_size: 20,
    };
    let image = elf(0x1000, &[attributes, load(0x1000, &bytes(&EXIT_42)), note]);
    let elf = parse_elf(&image).expect("a valid file");
    assert_eq!(elf.segments.len(), 1);
    assert_eq!(elf.segments[0].addr, 0x1000);
    assert_eq!(elf.segments[0].data, bytes(&EXIT_42));

    // Loading skips them too: nothing lands at address 0, and the note's
    // address, far outside memory, is no error.
    let mut cpu = Cpu::new(MEMORY);
    assert_eq!(cpu.load_elf(&image), Ok(()));
    assert_eq!(cpu.mem().read_bytes(0, 8), Ok(&[0u8; 8][..]));
    assert_eq!(cpu.run(100), Ok(42));
}

// Loading and running.

#[test]
fn loads_an_executable_and_runs_it() {
    let mut cpu = Cpu::new(MEMORY);
    assert_eq!(cpu.load_elf(&exit_42()), Ok(()));
    assert_eq!(cpu.pc(), 0x1000, "the PC is at the entry point");
    assert_eq!(cpu.mem().read32(0x1000), Ok(EXIT_42[0]));
    assert_eq!(cpu.mem().read32(0x1008), Ok(EXIT_42[2]));
    assert_eq!(cpu.run(100), Ok(42));
}

#[test]
fn the_entry_point_need_not_be_the_first_instruction() {
    let program = [
        0x00100513, // addi a0, x0, 1
        0x05d00893, // addi a7, x0, 93        # exit:
        0x00000073, // ecall
        0x00700513, // addi a0, x0, 7         # the entry point
        0xff5ff06f, // jal x0, -12            # to exit
    ];
    let mut cpu = Cpu::new(MEMORY);
    assert_eq!(
        cpu.load_elf(&elf(0x100c, &[load(0x1000, &bytes(&program))])),
        Ok(())
    );
    assert_eq!(cpu.pc(), 0x100c);
    assert_eq!(cpu.run(100), Ok(7));
}

#[test]
fn code_and_data_come_in_separate_segments() {
    let code = [
        0x00100513, // addi a0, x0, 1
        0x000025b7, // lui a1, 0x2            # the text, at 0x2000
        0x00e00613, // addi a2, x0, 14
        0x04000893, // addi a7, x0, 64
        0x00000073, // ecall
        0x00000513, // addi a0, x0, 0
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ];
    let image = elf(
        0x1000,
        &[
            load(0x1000, &bytes(&code)),
            load(0x2000, b"loaded by ELF\n"),
        ],
    );
    let mut cpu = Cpu::new(MEMORY);
    assert_eq!(cpu.load_elf(&image), Ok(()));
    assert_eq!(cpu.run(100), Ok(0));
    assert_eq!(cpu.output(), b"loaded by ELF\n");
}

#[test]
fn memory_past_the_file_bytes_of_a_segment_is_zeroed() {
    // What a program's zero-initialised variables rely on. Fill the
    // memory with something else first, as if it had been used before.
    let mut cpu = Cpu::new(MEMORY);
    cpu.mem_mut()
        .write_bytes(0x2000, &[0xaa; 32])
        .expect("inside memory");
    let data = Piece {
        kind: PT_LOAD,
        addr: 0x2004,
        data: vec![1, 2, 3, 4],
        mem_size: 16,
    };
    let image = elf(0x1000, &[load(0x1000, &bytes(&EXIT_42)), data]);
    assert_eq!(cpu.load_elf(&image), Ok(()));
    let mut expected = [0xaa; 32];
    expected[4..8].copy_from_slice(&[1, 2, 3, 4]);
    expected[8..20].fill(0);
    assert_eq!(cpu.mem().read_bytes(0x2000, 32), Ok(&expected[..]));
}

#[test]
fn a_segment_with_no_file_bytes_is_all_zeros() {
    let mut cpu = Cpu::new(MEMORY);
    cpu.mem_mut()
        .write_bytes(0x3000, &[0xaa; 16])
        .expect("inside memory");
    let zeros = Piece {
        kind: PT_LOAD,
        addr: 0x3004,
        data: Vec::new(),
        mem_size: 8,
    };
    assert_eq!(cpu.load_elf(&elf(0x1000, &[zeros])), Ok(()));
    let mut expected = [0xaa; 16];
    expected[4..12].fill(0);
    assert_eq!(cpu.mem().read_bytes(0x3000, 16), Ok(&expected[..]));
}

#[test]
fn a_segment_that_does_not_fit_in_memory_is_a_bad_access() {
    let mut cpu = Cpu::new(0x1000);
    assert!(matches!(
        cpu.load_elf(&exit_42()),
        Err(Error::BadAccess { .. })
    ));

    // Its file bytes fit, its zeros do not.
    let tail = Piece {
        kind: PT_LOAD,
        addr: 0x0ff0,
        data: vec![1; 8],
        mem_size: 32,
    };
    let mut cpu = Cpu::new(0x1000);
    assert!(matches!(
        cpu.load_elf(&elf(0, &[tail])),
        Err(Error::BadAccess { .. })
    ));
}

// Files that are not what they should be.

#[test]
fn a_file_shorter_than_the_header_is_truncated() {
    let image = exit_42();
    assert_eq!(parse_elf(&[]), Err(ElfError::Truncated));
    assert_eq!(parse_elf(&image[..4]), Err(ElfError::Truncated));
    assert_eq!(parse_elf(&image[..51]), Err(ElfError::Truncated));
}

#[test]
fn a_file_without_the_magic_is_not_elf() {
    let mut image = exit_42();
    image[0] = 0x7e;
    assert_eq!(parse_elf(&image), Err(ElfError::BadMagic));

    let mut image = exit_42();
    image[1..4].copy_from_slice(b"elf");
    assert_eq!(parse_elf(&image), Err(ElfError::BadMagic));

    let text = b"#!/bin/sh\necho this is a script, not an executable file\n";
    assert!(text.len() >= 52);
    assert_eq!(parse_elf(text), Err(ElfError::BadMagic));
}

#[test]
fn a_64_bit_file_is_refused() {
    let mut image = exit_42();
    image[EI_CLASS] = 2;
    assert_eq!(parse_elf(&image), Err(ElfError::NotElf32));
}

#[test]
fn a_big_endian_file_is_refused() {
    let mut image = exit_42();
    image[EI_DATA] = 2;
    assert_eq!(parse_elf(&image), Err(ElfError::NotLittleEndian));
}

#[test]
fn a_file_that_is_not_an_executable_is_refused() {
    // 1 is an object file (before linking), 3 a shared object.
    for kind in [1, 3] {
        let mut image = exit_42();
        image[E_TYPE] = kind;
        assert_eq!(parse_elf(&image), Err(ElfError::NotExecutable));
    }
}

#[test]
fn a_file_for_another_machine_is_refused() {
    // 62 is x86-64, 183 is 64-bit Arm, 0x1f3 only shares its low byte
    // with RISC-V's 243 (0xf3).
    for machine in [62u16, 183, 0x1f3] {
        let mut image = exit_42();
        image[E_MACHINE..E_MACHINE + 2].copy_from_slice(&machine.to_le_bytes());
        assert_eq!(parse_elf(&image), Err(ElfError::NotRiscV));
    }
}

#[test]
fn program_headers_past_the_end_are_truncated() {
    let mut image = exit_42();
    image[E_PHOFF..E_PHOFF + 4].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    assert_eq!(parse_elf(&image), Err(ElfError::Truncated));

    // The file claims two program headers and has one.
    let mut image = exit_42();
    image[E_PHNUM] = 2;
    assert_eq!(parse_elf(&image), Err(ElfError::Truncated));
}

#[test]
fn segment_bytes_past_the_end_are_truncated() {
    let image = exit_42();
    let cut = &image[..image.len() - 1];
    assert_eq!(parse_elf(cut), Err(ElfError::Truncated));
}

#[test]
fn load_elf_passes_the_reason_on_and_leaves_the_processor_alone() {
    let mut image = exit_42();
    image[0] = 0;
    let mut cpu = Cpu::new(MEMORY);
    cpu.set_pc(0x40);
    assert_eq!(cpu.load_elf(&image), Err(Error::Elf(ElfError::BadMagic)));
    assert_eq!(
        cpu.load_elf(&image[..10]),
        Err(Error::Elf(ElfError::Truncated))
    );
    assert_eq!(cpu.pc(), 0x40);
    assert_eq!(cpu.mem().read32(0x1000), Ok(0));
}
