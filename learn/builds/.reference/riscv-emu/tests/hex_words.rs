//! Every instruction word in the starter's tests and bench is the
//! assembly written beside it.
//!
//! The starter writes its programs as `0x00500093, // addi x1, x0, 5`.
//! This test assembles each comment with the small assembler below,
//! written separately from the decoder in `src/lib.rs`, and compares. A
//! line whose comment starts with `illegal:` holds a word that is meant
//! not to be an instruction and is skipped. Text after `#` is a remark.
//!
//! Adding a program to the starter: write the assembly comments, put any
//! word beside them, run `cargo test --test hex_words`, and copy the
//! words the failure prints.

use std::fs;
use std::path::Path;

use riscv_emu::decode;

/// A register's number, by either of its names.
fn reg(name: &str) -> u32 {
    const ABI: [&str; 32] = [
        "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
        "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
        "t5", "t6",
    ];
    if let Some(at) = ABI.iter().position(|abi| *abi == name) {
        return at as u32;
    }
    name.strip_prefix('x')
        .and_then(|n| n.parse().ok())
        .filter(|n| *n < 32)
        .unwrap_or_else(|| panic!("no register {name}"))
}

/// A number: `8`, `+8`, `-4`, `0x678`.
fn number(text: &str) -> i64 {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => digits.parse(),
    };
    sign * value.unwrap_or_else(|_| panic!("no number {text}"))
}

/// `number`, checked to lie in `low..=high`.
fn within(text: &str, low: i64, high: i64) -> u32 {
    let value = number(text);
    assert!((low..=high).contains(&value), "{text} is out of range");
    value as u32
}

/// `8(x2)` as its offset and its register.
fn offset_base(text: &str) -> (u32, u32) {
    let (offset, base) = text
        .strip_suffix(')')
        .and_then(|t| t.split_once('('))
        .unwrap_or_else(|| panic!("no offset(register) in {text}"));
    (within(offset, -2048, 2047), reg(base))
}

/// One line of assembly as its instruction word.
fn assemble(asm: &str) -> u32 {
    let (mnemonic, rest) = asm.split_once(' ').unwrap_or((asm, ""));
    let args: Vec<&str> = rest.split(',').map(str::trim).collect();
    let arg = |i: usize| -> &str {
        args.get(i)
            .copied()
            .unwrap_or_else(|| panic!("{asm}: an operand is missing"))
    };
    match mnemonic {
        "add" | "sub" | "sll" | "slt" | "sltu" | "xor" | "srl" | "sra" | "or" | "and" => {
            let (funct3, funct7) = match mnemonic {
                "add" => (0, 0),
                "sub" => (0, 0x20),
                "sll" => (1, 0),
                "slt" => (2, 0),
                "sltu" => (3, 0),
                "xor" => (4, 0),
                "srl" => (5, 0),
                "sra" => (5, 0x20),
                "or" => (6, 0),
                _ => (7, 0),
            };
            funct7 << 25
                | reg(arg(2)) << 20
                | reg(arg(1)) << 15
                | funct3 << 12
                | reg(arg(0)) << 7
                | 0x33
        }
        "addi" | "slti" | "sltiu" | "xori" | "ori" | "andi" => {
            let funct3 = match mnemonic {
                "addi" => 0,
                "slti" => 2,
                "sltiu" => 3,
                "xori" => 4,
                "ori" => 6,
                _ => 7,
            };
            let imm = within(arg(2), -2048, 2047) & 0xfff;
            imm << 20 | reg(arg(1)) << 15 | funct3 << 12 | reg(arg(0)) << 7 | 0x13
        }
        "slli" | "srli" | "srai" => {
            let (funct3, funct7) = match mnemonic {
                "slli" => (1, 0),
                "srli" => (5, 0),
                _ => (5, 0x20),
            };
            let amount = within(arg(2), 0, 31);
            funct7 << 25 | amount << 20 | reg(arg(1)) << 15 | funct3 << 12 | reg(arg(0)) << 7 | 0x13
        }
        "lb" | "lh" | "lw" | "lbu" | "lhu" => {
            let funct3 = match mnemonic {
                "lb" => 0,
                "lh" => 1,
                "lw" => 2,
                "lbu" => 4,
                _ => 5,
            };
            let (offset, base) = offset_base(arg(1));
            (offset & 0xfff) << 20 | base << 15 | funct3 << 12 | reg(arg(0)) << 7 | 0x03
        }
        "sb" | "sh" | "sw" => {
            let funct3 = match mnemonic {
                "sb" => 0,
                "sh" => 1,
                _ => 2,
            };
            let (offset, base) = offset_base(arg(1));
            (offset >> 5 & 0x7f) << 25
                | reg(arg(0)) << 20
                | base << 15
                | funct3 << 12
                | (offset & 0x1f) << 7
                | 0x23
        }
        "beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu" => {
            let funct3 = match mnemonic {
                "beq" => 0,
                "bne" => 1,
                "blt" => 4,
                "bge" => 5,
                "bltu" => 6,
                _ => 7,
            };
            let offset = within(arg(2), -4096, 4094);
            assert!(offset.is_multiple_of(2), "{asm}: an odd offset");
            (offset >> 12 & 1) << 31
                | (offset >> 5 & 0x3f) << 25
                | reg(arg(1)) << 20
                | reg(arg(0)) << 15
                | funct3 << 12
                | (offset >> 1 & 0xf) << 8
                | (offset >> 11 & 1) << 7
                | 0x63
        }
        "lui" | "auipc" => {
            let opcode = if mnemonic == "lui" { 0x37 } else { 0x17 };
            within(arg(1), 0, 0xf_ffff) << 12 | reg(arg(0)) << 7 | opcode
        }
        "jal" => {
            let offset = within(arg(1), -1_048_576, 1_048_574);
            assert!(offset.is_multiple_of(2), "{asm}: an odd offset");
            (offset >> 20 & 1) << 31
                | (offset >> 1 & 0x3ff) << 21
                | (offset >> 11 & 1) << 20
                | (offset >> 12 & 0xff) << 12
                | reg(arg(0)) << 7
                | 0x6f
        }
        "jalr" => {
            let (offset, base) = offset_base(arg(1));
            (offset & 0xfff) << 20 | base << 15 | reg(arg(0)) << 7 | 0x67
        }
        "fence" => 0x0ff0_000f,
        "ecall" => 0x0000_0073,
        "ebreak" => 0x0010_0073,
        _ => panic!("{asm}: no such instruction in RV32I"),
    }
}

/// The instruction word a line of Rust source holds and the assembly in
/// the comment beside it, if it holds such a pair.
fn word_and_assembly(line: &str) -> Option<(u32, &str)> {
    let (code, comment) = line.split_once("//")?;
    let comment = comment.trim();
    if comment.starts_with("illegal:") {
        return None;
    }
    // The first `0x` followed by exactly eight hex digits.
    let word = code.match_indices("0x").find_map(|(at, _)| {
        let digits = &code[at + 2..];
        let end = digits
            .find(|c: char| !c.is_ascii_hexdigit() && c != '_')
            .unwrap_or(digits.len());
        (end == 8 && !digits[..8].contains('_'))
            .then(|| u32::from_str_radix(&digits[..8], 16).ok())
            .flatten()
    })?;
    let assembly = comment.split('#').next().unwrap_or(comment).trim();
    Some((word, assembly))
}

#[test]
fn the_assembler_knows_some_encodings_by_heart() {
    // Checked against other assemblers and the specification's tables.
    let known = [
        (0x00500093, "addi x1, x0, 5"),
        (0x002081b3, "add x3, x1, x2"),
        (0x402081b3, "sub x3, x1, x2"),
        (0x00208463, "beq x1, x2, +8"),
        (0x00812283, "lw x5, 8(x2)"),
        (0x00512423, "sw x5, 8(x2)"),
        (0x00000013, "addi x0, x0, 0"),
        (0x00008067, "jalr x0, 0(ra)"),
        (0xff010113, "addi sp, sp, -16"),
        (0x00112623, "sw ra, 12(sp)"),
        (0x00c12083, "lw ra, 12(sp)"),
        (0x05d00893, "addi a7, x0, 93"),
        (0xfff00513, "addi a0, x0, -1"),
        (0x00078513, "addi a0, a5, 0"),
        (0x12345537, "lui a0, 0x12345"),
        (0x00002197, "auipc gp, 0x2"),
        (0x0000006f, "jal x0, 0"),
        (0xffdff06f, "jal x0, -4"),
        (0x008000ef, "jal ra, +8"),
        (0xfe051ee3, "bne a0, x0, -4"),
        (0x00251513, "slli a0, a0, 2"),
        (0x40155513, "srai a0, a0, 1"),
        (0x40b50533, "sub a0, a0, a1"),
        (0x00b54533, "xor a0, a0, a1"),
        (0x00054783, "lbu a5, 0(a0)"),
        (0x00f50023, "sb a5, 0(a0)"),
    ];
    for (word, asm) in known {
        assert_eq!(assemble(asm), word, "{asm}");
    }
}

#[test]
fn every_word_in_the_starter_is_its_comment() {
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../riscv-emu");
    // The file, and at least how many instruction words it should hold: a
    // guard against this test quietly ceasing to recognise them.
    let files = [
        ("tests/m1_decode.rs", 100),
        ("tests/m2_arithmetic.rs", 50),
        ("tests/m3_memory.rs", 30),
        ("tests/m4_control.rs", 70),
        ("tests/m5_programs.rs", 110),
        ("tests/m6_elf.rs", 15),
        ("tests/m7_cache.rs", 45),
        ("examples/bench.rs", 7),
    ];
    let mut wrong = Vec::new();
    for (file, at_least) in files {
        let text = fs::read_to_string(starter.join(file)).expect("the starter's file");
        let mut found = 0;
        for (number, line) in text.lines().enumerate() {
            let Some((word, asm)) = word_and_assembly(line) else {
                continue;
            };
            found += 1;
            let right = assemble(asm);
            if word != right {
                wrong.push(format!(
                    "{file}:{}: `{asm}` is {right:#010x}, not {word:#010x}",
                    number + 1
                ));
            }
            assert!(decode(word).is_some(), "{file}:{}: {asm}", number + 1);
        }
        assert!(
            found >= at_least,
            "{file}: only {found} instruction words found"
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_illegal_word_in_the_starter_is_illegal() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../riscv-emu/tests/m1_decode.rs");
    let text = fs::read_to_string(file).expect("the starter's file");
    let illegal: Vec<u32> = text
        .lines()
        .filter(|line| line.contains("// illegal:"))
        .filter_map(|line| {
            let at = line.find("0x")?;
            u32::from_str_radix(line.get(at + 2..at + 10)?, 16).ok()
        })
        .collect();
    assert!(illegal.len() >= 20, "only {} found", illegal.len());
    for word in illegal {
        assert_eq!(decode(word), None, "{word:#010x}");
    }
}
