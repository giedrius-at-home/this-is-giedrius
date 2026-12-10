//! An emulator for RV32I, the 32-bit base integer instruction set of
//! RISC-V, and a cache simulator fed by the memory accesses of the programs
//! it runs.
//!
//! This file is the whole public interface, and the tests in `tests/` are
//! its specification. Every body is a `todo!` naming the milestone that
//! fills it in. Work through the milestones in order (see `README.md`):
//!
//! 1. [`decode`]: a 32-bit word becomes an [`Instr`].
//! 2. [`alu`] and [`Cpu::execute`] for the integer operations.
//! 3. [`Memory`], and the loads and stores.
//! 4. [`Cpu::step`]: fetch, decode, execute; branches and jumps.
//! 5. [`Cpu::run`] and the `ecall` convention: whole programs.
//! 6. [`parse_elf`] and [`Cpu::load_elf`]: real executables.
//! 7. [`Cache`], fed by [`Cpu::take_trace`].
//!
//! The reference is *The RISC-V Instruction Set Manual, Volume I:
//! Unprivileged ISA*, chapter "RV32I Base Integer Instruction Set".
//!
//! # The six instruction formats
//!
//! Every instruction is one 32-bit word. Bit 0 is the least significant.
//!
//! ```text
//!  31        25 24  20 19  15 14 12 11         7 6      0
//! +------------+------+------+-----+------------+--------+
//! |   funct7   | rs2  | rs1  | f3  |     rd     | opcode |  R
//! |     imm[11:0]     | rs1  | f3  |     rd     | opcode |  I
//! | imm[11:5]  | rs2  | rs1  | f3  |  imm[4:0]  | opcode |  S
//! |imm[12|10:5]| rs2  | rs1  | f3  |imm[4:1|11] | opcode |  B
//! |          imm[31:12]            |     rd     | opcode |  U
//! |     imm[20|10:1|11|19:12]      |     rd     | opcode |  J
//! +--------------------------------+------------+--------+
//! ```
//!
//! `imm[12|10:5]` reads: bit 12 of the immediate, then its bits 10 to 5.
//! In every format bit 31 of the word is the sign of the immediate.
//!
//! # The `ecall` convention
//!
//! A program asks the emulator for a service by putting a number in `a7`
//! (x17) and executing `ecall`. The numbers are the ones Linux uses on
//! RISC-V, so a program written for this emulator makes sense elsewhere.
//!
//! - `a7` = 93 ([`SYS_EXIT`]): the program ends. Its exit code is `a0`
//!   (x10).
//! - `a7` = 64 ([`SYS_WRITE`]): the `a2` (x12) bytes at the address in
//!   `a1` (x11) are appended to the output buffer ([`Cpu::output`]). `a0`,
//!   the file descriptor, is ignored. The call answers in `a0` with the
//!   number of bytes written.
//! - Anything else is [`Error::UnknownEcall`].

#![forbid(unsafe_code)]
// A parameter of a `todo!()` body is unused until you write the body.
// Delete this line when the last `todo!` is gone.
#![allow(unused_variables)]

// ---------------------------------------------------------------------
// Milestone 1: decoding
// ---------------------------------------------------------------------

/// The opcode of an instruction word: its bits 6 to 0.
pub fn opcode(word: u32) -> u32 {
    todo!("milestone 1: bits 6:0 of the word")
}

/// The destination register: bits 11 to 7.
pub fn rd(word: u32) -> u8 {
    todo!("milestone 1: bits 11:7 of the word")
}

/// `funct3`: bits 14 to 12.
pub fn funct3(word: u32) -> u32 {
    todo!("milestone 1: bits 14:12 of the word")
}

/// The first source register: bits 19 to 15.
pub fn rs1(word: u32) -> u8 {
    todo!("milestone 1: bits 19:15 of the word")
}

/// The second source register: bits 24 to 20.
pub fn rs2(word: u32) -> u8 {
    todo!("milestone 1: bits 24:20 of the word")
}

/// `funct7`: bits 31 to 25.
pub fn funct7(word: u32) -> u32 {
    todo!("milestone 1: bits 31:25 of the word")
}

/// The immediate of an I-type word: bits 31 to 20, sign-extended from
/// 12 bits. Its range is −2048 to 2047.
pub fn imm_i(word: u32) -> i32 {
    todo!("milestone 1: the I immediate")
}

/// The immediate of an S-type word: bits 31 to 25 are its bits 11 to 5,
/// bits 11 to 7 are its bits 4 to 0. Sign-extended from 12 bits.
pub fn imm_s(word: u32) -> i32 {
    todo!("milestone 1: the S immediate")
}

/// The immediate of a B-type word, a branch offset in bytes. From the top
/// of the word down, its bits are 12, 10 to 5 (word bits 31 to 25), then
/// 4 to 1, 11 (word bits 11 to 7). Bit 0 is always zero, so the offset is
/// even. Sign-extended from 13 bits: −4096 to 4094.
pub fn imm_b(word: u32) -> i32 {
    todo!("milestone 1: the B immediate")
}

/// The immediate of a U-type word: bits 31 to 12 kept where they are, the
/// low 12 bits zero. `lui x5, 0x12345` has the immediate `0x12345000`.
pub fn imm_u(word: u32) -> i32 {
    todo!("milestone 1: the U immediate")
}

/// The immediate of a J-type word, a jump offset in bytes. Word bits 31
/// to 12 hold its bits 20, 10 to 1, 11, 19 to 12, in that order. Bit 0 is
/// always zero. Sign-extended from 21 bits: −1 048 576 to 1 048 574.
pub fn imm_j(word: u32) -> i32 {
    todo!("milestone 1: the J immediate")
}

/// What the arithmetic and logic unit can compute from two 32-bit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    /// `a + b`, wrapping.
    Add,
    /// `a − b`, wrapping.
    Sub,
    /// `a` shifted left by the low five bits of `b`.
    Sll,
    /// 1 if `a < b` as signed numbers, otherwise 0.
    Slt,
    /// 1 if `a < b` as unsigned numbers, otherwise 0.
    Sltu,
    /// Bitwise exclusive or.
    Xor,
    /// `a` shifted right by the low five bits of `b`, zeros coming in.
    Srl,
    /// `a` shifted right by the low five bits of `b`, copies of the sign
    /// bit coming in.
    Sra,
    /// Bitwise or.
    Or,
    /// Bitwise and.
    And,
}

/// The condition of a branch, on `rs1` and `rs2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchOp {
    /// Taken if equal.
    Beq,
    /// Taken if not equal.
    Bne,
    /// Taken if `rs1 < rs2`, signed.
    Blt,
    /// Taken if `rs1 ≥ rs2`, signed.
    Bge,
    /// Taken if `rs1 < rs2`, unsigned.
    Bltu,
    /// Taken if `rs1 ≥ rs2`, unsigned.
    Bgeu,
}

/// The width and extension of a load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOp {
    /// One byte, sign-extended to 32 bits.
    Lb,
    /// Two bytes, sign-extended.
    Lh,
    /// Four bytes.
    Lw,
    /// One byte, zero-extended.
    Lbu,
    /// Two bytes, zero-extended.
    Lhu,
}

/// The width of a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOp {
    /// The low byte of `rs2`.
    Sb,
    /// The low two bytes of `rs2`.
    Sh,
    /// All four bytes of `rs2`.
    Sw,
}

/// A decoded instruction: what to do, with its registers and its
/// immediate already pulled out of the word.
///
/// Registers are numbers 0 to 31. Immediates are sign-extended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instr {
    /// R-type, opcode `0110011`: `rd = alu(op, rs1, rs2)`.
    /// `add`, `sub`, `sll`, `slt`, `sltu`, `xor`, `srl`, `sra`, `or`, `and`.
    Op { op: AluOp, rd: u8, rs1: u8, rs2: u8 },
    /// I-type, opcode `0010011`: `rd = alu(op, rs1, imm)`.
    /// `addi`, `slti`, `sltiu`, `xori`, `ori`, `andi`, and the shifts
    /// `slli`, `srli`, `srai`, whose `imm` is the shift amount 0 to 31
    /// (word bits 24 to 20). `op` is never [`AluOp::Sub`]: there is no
    /// `subi`, because `addi` with a negative immediate does it.
    OpImm {
        op: AluOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    /// I-type, opcode `0000011`: `rd` = the memory at `rs1 + imm`.
    Load {
        op: LoadOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    /// S-type, opcode `0100011`: the memory at `rs1 + imm` = `rs2`.
    Store {
        op: StoreOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    /// B-type, opcode `1100011`: if the condition holds, continue at
    /// `pc + imm`.
    Branch {
        op: BranchOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    /// U-type, opcode `0110111`: `rd = imm` (see [`imm_u`]).
    Lui { rd: u8, imm: i32 },
    /// U-type, opcode `0010111`: `rd = pc + imm`.
    Auipc { rd: u8, imm: i32 },
    /// J-type, opcode `1101111`: `rd = pc + 4`, then continue at
    /// `pc + imm`.
    Jal { rd: u8, imm: i32 },
    /// I-type, opcode `1100111`, `funct3` 0: `rd = pc + 4`, then continue
    /// at `rs1 + imm` with its lowest bit cleared.
    Jalr { rd: u8, rs1: u8, imm: i32 },
    /// Opcode `0001111`, `funct3` 0: `fence`. It orders memory accesses
    /// between processors; with one processor it does nothing. The other
    /// fields are ignored.
    Fence,
    /// The word `0x00000073`: a call to the environment.
    Ecall,
    /// The word `0x00100073`: a breakpoint.
    Ebreak,
}

/// Decode one instruction word, or `None` if it is not an RV32I
/// instruction.
///
/// Be strict: a word is legal only if its opcode, its `funct3` and (for
/// the R-type and the immediate shifts) its `funct7` are all ones RV32I
/// defines. The words `0x00000000` and `0xffffffff` are illegal by
/// design, so that a jump into empty memory is caught.
pub fn decode(word: u32) -> Option<Instr> {
    todo!("milestone 1: match on the opcode, then funct3 and funct7")
}

// ---------------------------------------------------------------------
// Milestone 2: registers and arithmetic
// ---------------------------------------------------------------------

/// The arithmetic and logic unit: `op` applied to `a` and `b`.
///
/// It never fails and never panics: addition and subtraction wrap around
/// at 2³², and a shift uses only the low five bits of `b`.
pub fn alu(op: AluOp, a: u32, b: u32) -> u32 {
    todo!("milestone 2: one arm for each AluOp")
}

/// What an instruction left the processor doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// It goes on with the instruction at the PC.
    Running,
    /// The program asked to exit, with this code.
    Exited(u32),
}

/// Why the emulator stopped when the program did not ask it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The word fetched at `pc` is not an RV32I instruction.
    IllegalInstruction { pc: u32, word: u32 },
    /// An access to the `len` bytes starting at `addr` does not lie
    /// wholly inside memory.
    BadAccess { addr: u32, len: u32 },
    /// The jump or taken branch at `pc` goes to `target`, which is not a
    /// multiple of four.
    MisalignedJump { pc: u32, target: u32 },
    /// An `ecall` at `pc` with a number in `a7` the emulator does not
    /// know.
    UnknownEcall { pc: u32, number: u32 },
    /// An `ebreak` at `pc`.
    Breakpoint { pc: u32 },
    /// [`Cpu::run`] executed as many instructions as it was allowed and
    /// the program had not exited.
    StepLimit,
    /// The file given to [`Cpu::load_elf`] cannot be loaded.
    Elf(ElfError),
}

/// `ecall` number for exit: the value of `a7` (x17).
pub const SYS_EXIT: u32 = 93;
/// `ecall` number for write: the value of `a7` (x17).
pub const SYS_WRITE: u32 = 64;

/// The processor: 32 registers, a program counter, and its memory.
///
/// Register 0 is hard-wired to zero: it reads as 0 and a write to it is
/// discarded.
#[derive(Debug)]
pub struct Cpu {
    // Milestone 2: your fields. You will need the 32 registers, the PC
    // and a `Memory`; later the output buffer, a count of executed
    // instructions, and the trace.
}

impl Cpu {
    /// A processor with `mem_size` bytes of zeroed memory, every register
    /// 0, the PC at 0, no output, nothing executed and tracing off.
    pub fn new(mem_size: usize) -> Cpu {
        todo!("milestone 2: a zeroed processor")
    }

    /// The value of register `r`. Register 0 is always 0.
    ///
    /// # Panics
    ///
    /// If `r` is above 31.
    pub fn reg(&self, r: u8) -> u32 {
        todo!("milestone 2: read a register")
    }

    /// Set register `r`. A write to register 0 is discarded.
    ///
    /// # Panics
    ///
    /// If `r` is above 31.
    pub fn set_reg(&mut self, r: u8, value: u32) {
        todo!("milestone 2: write a register, except x0")
    }

    /// The program counter: the address of the next instruction.
    pub fn pc(&self) -> u32 {
        todo!("milestone 2: the PC")
    }

    /// Move the program counter.
    pub fn set_pc(&mut self, pc: u32) {
        todo!("milestone 2: set the PC")
    }

    /// The memory, to look at.
    pub fn mem(&self) -> &Memory {
        todo!("milestone 2: the memory")
    }

    /// The memory, to change from outside the program. Accesses made
    /// this way are not instructions: they are never traced.
    pub fn mem_mut(&mut self) -> &mut Memory {
        todo!("milestone 2: the memory, mutably")
    }

    /// Execute one decoded instruction, as if it had been fetched at the
    /// PC.
    ///
    /// On success the PC is the address of the next instruction (`pc + 4`
    /// unless the instruction jumped) and the count of executed
    /// instructions is one higher. On an error **nothing** has changed:
    /// not the PC, not a register, not memory.
    ///
    /// - Milestone 2: [`Instr::Op`] and [`Instr::OpImm`] through [`alu`].
    /// - Milestone 3: [`Instr::Load`] and [`Instr::Store`]. The address
    ///   is `rs1 + imm`, wrapping. It need not be aligned. Outside
    ///   memory it is [`Error::BadAccess`].
    /// - Milestone 4: [`Instr::Lui`], [`Instr::Auipc`], [`Instr::Jal`],
    ///   [`Instr::Jalr`], [`Instr::Branch`]. Address arithmetic wraps. A
    ///   jump, or a branch that is taken, to an address that is not a
    ///   multiple of four is [`Error::MisalignedJump`]. A branch that is
    ///   not taken never fails. [`Instr::Fence`] does nothing.
    /// - Milestone 5: [`Instr::Ecall`] by the convention at the top of
    ///   this file, and [`Instr::Ebreak`], which is
    ///   [`Error::Breakpoint`]. An exit answers [`Status::Exited`] and
    ///   leaves the PC on the `ecall`, so the processor stays halted
    ///   there; it still counts as an executed instruction.
    /// - Milestone 7: while tracing is on, every load and store that
    ///   succeeds is appended to the trace.
    pub fn execute(&mut self, instr: Instr) -> Result<Status, Error> {
        todo!("milestone 2, then 3, 4, 5 and 7: one arm for each Instr")
    }

    // -----------------------------------------------------------------
    // Milestone 4: the fetch-decode-execute loop
    // -----------------------------------------------------------------

    /// Write `words` into memory from `addr` on, each as four
    /// little-endian bytes, and set the PC to `addr`.
    pub fn load_program(&mut self, addr: u32, words: &[u32]) -> Result<(), Error> {
        todo!("milestone 4: copy the words in and point the PC at them")
    }

    /// One turn of the loop: fetch the word at the PC, decode it, execute
    /// it.
    ///
    /// A PC outside memory is [`Error::BadAccess`] with the PC as its
    /// address and a length of 4. A word that does not decode is
    /// [`Error::IllegalInstruction`].
    pub fn step(&mut self) -> Result<Status, Error> {
        todo!("milestone 4: fetch, decode, execute")
    }

    /// How many instructions have executed without an error since the
    /// processor was made.
    pub fn executed(&self) -> u64 {
        todo!("milestone 4: the count of executed instructions")
    }

    // -----------------------------------------------------------------
    // Milestone 5: whole programs
    // -----------------------------------------------------------------

    /// Step until the program exits, and answer its exit code.
    ///
    /// At most `max_steps` instructions are executed; if the program has
    /// not exited by then, the answer is [`Error::StepLimit`]. Any error
    /// from [`Cpu::step`] ends the run and is passed on.
    pub fn run(&mut self, max_steps: u64) -> Result<u32, Error> {
        todo!("milestone 5: step until Exited, an error, or the limit")
    }

    /// Everything the program has written with the write `ecall`, in
    /// order.
    pub fn output(&self) -> &[u8] {
        todo!("milestone 5: the output buffer")
    }

    // -----------------------------------------------------------------
    // Milestone 6: ELF
    // -----------------------------------------------------------------

    /// Load an ELF executable: parse it with [`parse_elf`], copy each
    /// segment's bytes to its address, fill the rest of the segment (up
    /// to its `mem_size`) with zeros, and set the PC to the entry point.
    ///
    /// A file [`parse_elf`] rejects is [`Error::Elf`]. A segment that
    /// does not fit in memory is [`Error::BadAccess`].
    pub fn load_elf(&mut self, image: &[u8]) -> Result<(), Error> {
        todo!("milestone 6: place the segments and set the PC")
    }

    // -----------------------------------------------------------------
    // Milestone 7: the trace
    // -----------------------------------------------------------------

    /// Turn the recording of memory accesses on or off. It starts off.
    pub fn set_tracing(&mut self, on: bool) {
        todo!("milestone 7: switch the trace")
    }

    /// The accesses recorded since the last call, oldest first. The
    /// record is emptied.
    ///
    /// Only the loads and stores of executed instructions are recorded:
    /// not instruction fetches, not what an `ecall` reads, not what the
    /// outside does through [`Cpu::mem_mut`].
    pub fn take_trace(&mut self) -> Vec<Access> {
        todo!("milestone 7: hand over the trace and start a new one")
    }
}

// ---------------------------------------------------------------------
// Milestone 3: memory
// ---------------------------------------------------------------------

/// Byte-addressed memory. Its addresses run from 0 to `size − 1`.
///
/// Values wider than a byte are **little-endian**: the least significant
/// byte is at the lowest address. Any address may hold a value of any
/// width; nothing needs to be aligned.
///
/// An access fails with [`Error::BadAccess`] unless every one of its
/// bytes is inside memory, and a write that fails changes nothing. The
/// error carries the address the access started at and its length in
/// bytes. Mind the top of the address space: `addr + len` can pass 2³².
#[derive(Debug)]
pub struct Memory {
    // Milestone 2: your fields. A `Vec<u8>` is enough.
}

impl Memory {
    /// `size` bytes, all zero.
    pub fn new(size: usize) -> Memory {
        todo!("milestone 2: zeroed memory (the processor needs one)")
    }

    /// How many bytes there are.
    pub fn size(&self) -> usize {
        todo!("milestone 3: the size in bytes")
    }

    /// The byte at `addr`.
    pub fn read8(&self, addr: u32) -> Result<u8, Error> {
        todo!("milestone 3: read one byte")
    }

    /// The two bytes at `addr`, as a little-endian number.
    pub fn read16(&self, addr: u32) -> Result<u16, Error> {
        todo!("milestone 3: read two bytes, little-endian")
    }

    /// The four bytes at `addr`, as a little-endian number.
    pub fn read32(&self, addr: u32) -> Result<u32, Error> {
        todo!("milestone 3: read four bytes, little-endian")
    }

    /// Set the byte at `addr`.
    pub fn write8(&mut self, addr: u32, value: u8) -> Result<(), Error> {
        todo!("milestone 3: write one byte")
    }

    /// Write `value` to the two bytes at `addr`, little-endian.
    pub fn write16(&mut self, addr: u32, value: u16) -> Result<(), Error> {
        todo!("milestone 3: write two bytes, little-endian")
    }

    /// Write `value` to the four bytes at `addr`, little-endian.
    pub fn write32(&mut self, addr: u32, value: u32) -> Result<(), Error> {
        todo!("milestone 3: write four bytes, little-endian")
    }

    /// The `len` bytes starting at `addr`.
    pub fn read_bytes(&self, addr: u32, len: u32) -> Result<&[u8], Error> {
        todo!("milestone 3: a slice of memory")
    }

    /// Copy `bytes` into memory starting at `addr`.
    pub fn write_bytes(&mut self, addr: u32, bytes: &[u8]) -> Result<(), Error> {
        todo!("milestone 3: copy a slice into memory")
    }
}

// ---------------------------------------------------------------------
// Milestone 6: ELF
// ---------------------------------------------------------------------

/// Why a file is not an ELF executable this emulator can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfError {
    /// The file ends before something its headers say it contains: the
    /// 52-byte header itself, the program header table, or a segment's
    /// bytes.
    Truncated,
    /// The first four bytes are not `0x7f`, `E`, `L`, `F`.
    BadMagic,
    /// It is not a 32-bit file (`EI_CLASS`, byte 4, is not 1).
    NotElf32,
    /// It is not little-endian (`EI_DATA`, byte 5, is not 1).
    NotLittleEndian,
    /// It is not an executable (`e_type` is not 2, `ET_EXEC`).
    NotExecutable,
    /// It is not for RISC-V (`e_machine` is not 243, `EM_RISCV`).
    NotRiscV,
}

/// One loadable piece of an executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Where its first byte goes in memory (`p_vaddr`).
    pub addr: u32,
    /// Its bytes from the file (`p_filesz` of them, from `p_offset`).
    pub data: Vec<u8>,
    /// Its size in memory (`p_memsz`). Where this is more than
    /// `data.len()`, the bytes after the data are zero: that is how a
    /// program's zero-initialised variables take no room in the file.
    pub mem_size: u32,
}

/// What an ELF executable says about how to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elf {
    /// The address of the first instruction (`e_entry`).
    pub entry: u32,
    /// The segments of type `PT_LOAD` (1), in the file's order. Program
    /// headers of every other type are skipped.
    pub segments: Vec<Segment>,
}

/// Read an ELF32 little-endian RISC-V executable.
///
/// The header is 52 bytes; every field is little-endian:
///
/// ```text
/// offset size field
///      0    4 magic: 0x7f 'E' 'L' 'F'
///      4    1 EI_CLASS: 1 = 32-bit
///      5    1 EI_DATA: 1 = little-endian
///     16    2 e_type: 2 = executable
///     18    2 e_machine: 243 = RISC-V
///     24    4 e_entry
///     28    4 e_phoff: where the program header table starts
///     42    2 e_phentsize: the size of one program header (32)
///     44    2 e_phnum: how many there are
/// ```
///
/// Program header `i` is at `e_phoff + i × e_phentsize`:
///
/// ```text
/// offset size field
///      0    4 p_type: 1 = PT_LOAD
///      4    4 p_offset: where the segment's bytes are in the file
///      8    4 p_vaddr: where they go in memory
///     16    4 p_filesz: how many bytes are in the file
///     20    4 p_memsz: how many bytes it takes in memory
/// ```
///
/// Check in this order: the length of the header
/// ([`ElfError::Truncated`]), the magic, the class, the byte order, the
/// type, the machine, then the program headers and the segments' bytes
/// ([`ElfError::Truncated`] again when any of them passes the end of the
/// file).
pub fn parse_elf(image: &[u8]) -> Result<Elf, ElfError> {
    todo!("milestone 6: check the header, then collect the PT_LOAD segments")
}

// ---------------------------------------------------------------------
// Milestone 7: the cache simulator
// ---------------------------------------------------------------------

/// Whether an access read memory or wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKind {
    /// `lb`, `lbu`, `lh`, `lhu`, `lw`.
    Load,
    /// `sb`, `sh`, `sw`.
    Store,
}

/// One memory access made by an executed instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    pub kind: AccessKind,
    /// The address of its first byte.
    pub addr: u32,
    /// Its length in bytes: 1, 2 or 4.
    pub size: u8,
}

/// The shape of a cache.
///
/// The cache holds `size / line` lines, grouped into sets of `ways` lines
/// each. A fully associative cache is one set; a direct-mapped cache has
/// `ways` = 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheConfig {
    /// Its capacity in bytes.
    pub size: u32,
    /// The bytes in one line.
    pub line: u32,
    /// The lines in one set (the associativity).
    pub ways: u32,
}

/// What a cache has counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    /// Look-ups that found their line.
    pub hits: u64,
    /// Look-ups that did not, and brought it in.
    pub misses: u64,
}

impl CacheStats {
    /// Misses as a fraction of all look-ups, from 0.0 to 1.0; 0.0 when
    /// there has been no look-up.
    pub fn miss_rate(&self) -> f64 {
        todo!("milestone 7: misses over hits plus misses")
    }
}

/// A model of a set-associative cache with least-recently-used
/// replacement. It tracks which lines are present, not their contents.
///
/// An address belongs to line number `addr / line`. That line lives in
/// set `line number mod sets`, and the rest of the line number is its
/// tag. A look-up hits if the set holds the line. On a miss the line is
/// brought in, and if the set is full, the line in it that was used
/// longest ago makes room. A hit counts as a use.
#[derive(Debug)]
pub struct Cache {
    // Milestone 7: your fields.
}

impl Cache {
    /// An empty cache of this shape, or `None` if the shape is
    /// impossible. A shape is possible when `line` is a power of two,
    /// `ways` is at least 1, `size` is a multiple of `line × ways`, and
    /// the number of sets, `size / (line × ways)`, is a power of two.
    pub fn new(config: CacheConfig) -> Option<Cache> {
        todo!("milestone 7: check the shape and build the empty sets")
    }

    /// The number of sets.
    pub fn sets(&self) -> u32 {
        todo!("milestone 7: the number of sets")
    }

    /// Look up the line holding the byte at `addr`: `true` for a hit,
    /// `false` for a miss. Either way the line is in the cache afterwards
    /// and is its set's most recently used, and the look-up is counted.
    pub fn access(&mut self, addr: u32) -> bool {
        todo!("milestone 7: find the set, look for the tag, update the order")
    }

    /// Feed a trace through the cache, oldest access first.
    ///
    /// Loads and stores are treated alike. An access that lies in one
    /// line is one look-up. An access that crosses into the next line
    /// looks up both, the lower first, so it counts twice.
    pub fn replay(&mut self, trace: &[Access]) {
        todo!("milestone 7: one look-up for each line an access touches")
    }

    /// The hits and misses so far.
    pub fn stats(&self) -> CacheStats {
        todo!("milestone 7: the counts")
    }
}
