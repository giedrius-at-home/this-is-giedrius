//! The reference solution of the RISC-V emulator build. It exists to
//! prove that the starter's tests can pass. The interface is documented
//! in the starter, `../../riscv-emu/src/lib.rs`; this file only fills in
//! the bodies.

#![forbid(unsafe_code)]

// Milestone 1: decoding.

pub fn opcode(word: u32) -> u32 {
    word & 0x7f
}

pub fn rd(word: u32) -> u8 {
    ((word >> 7) & 0x1f) as u8
}

pub fn funct3(word: u32) -> u32 {
    (word >> 12) & 0x7
}

pub fn rs1(word: u32) -> u8 {
    ((word >> 15) & 0x1f) as u8
}

pub fn rs2(word: u32) -> u8 {
    ((word >> 20) & 0x1f) as u8
}

pub fn funct7(word: u32) -> u32 {
    word >> 25
}

pub fn imm_i(word: u32) -> i32 {
    (word as i32) >> 20
}

pub fn imm_s(word: u32) -> i32 {
    // Bits 31:25 are imm[11:5] (the arithmetic shift extends the sign),
    // bits 11:7 are imm[4:0].
    (((word & 0xfe00_0000) as i32) >> 20) | ((word >> 7) & 0x1f) as i32
}

pub fn imm_b(word: u32) -> i32 {
    (((word & 0x8000_0000) as i32) >> 19)   // bit 31 is imm[12], and the sign
        | ((word & 0x80) << 4) as i32       // bit 7 is imm[11]
        | ((word >> 20) & 0x7e0) as i32     // bits 30:25 are imm[10:5]
        | ((word >> 7) & 0x1e) as i32 // bits 11:8 are imm[4:1]
}

pub fn imm_u(word: u32) -> i32 {
    (word & 0xffff_f000) as i32
}

pub fn imm_j(word: u32) -> i32 {
    (((word & 0x8000_0000) as i32) >> 11)   // bit 31 is imm[20], and the sign
        | (word & 0x000f_f000) as i32       // bits 19:12 are imm[19:12]
        | ((word >> 9) & 0x800) as i32      // bit 20 is imm[11]
        | ((word >> 20) & 0x7fe) as i32 // bits 30:21 are imm[10:1]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchOp {
    Beq,
    Bne,
    Blt,
    Bge,
    Bltu,
    Bgeu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOp {
    Lb,
    Lh,
    Lw,
    Lbu,
    Lhu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOp {
    Sb,
    Sh,
    Sw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instr {
    Op {
        op: AluOp,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    OpImm {
        op: AluOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    Load {
        op: LoadOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    Store {
        op: StoreOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    Branch {
        op: BranchOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    Lui {
        rd: u8,
        imm: i32,
    },
    Auipc {
        rd: u8,
        imm: i32,
    },
    Jal {
        rd: u8,
        imm: i32,
    },
    Jalr {
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    Fence,
    Ecall,
    Ebreak,
}

pub fn decode(word: u32) -> Option<Instr> {
    let (rd, rs1, rs2) = (rd(word), rs1(word), rs2(word));
    let (f3, f7) = (funct3(word), funct7(word));
    Some(match opcode(word) {
        0b011_0111 => Instr::Lui {
            rd,
            imm: imm_u(word),
        },
        0b001_0111 => Instr::Auipc {
            rd,
            imm: imm_u(word),
        },
        0b110_1111 => Instr::Jal {
            rd,
            imm: imm_j(word),
        },
        0b110_0111 if f3 == 0 => Instr::Jalr {
            rd,
            rs1,
            imm: imm_i(word),
        },
        0b110_0011 => {
            let op = match f3 {
                0 => BranchOp::Beq,
                1 => BranchOp::Bne,
                4 => BranchOp::Blt,
                5 => BranchOp::Bge,
                6 => BranchOp::Bltu,
                7 => BranchOp::Bgeu,
                _ => return None,
            };
            Instr::Branch {
                op,
                rs1,
                rs2,
                imm: imm_b(word),
            }
        }
        0b000_0011 => {
            let op = match f3 {
                0 => LoadOp::Lb,
                1 => LoadOp::Lh,
                2 => LoadOp::Lw,
                4 => LoadOp::Lbu,
                5 => LoadOp::Lhu,
                _ => return None,
            };
            Instr::Load {
                op,
                rd,
                rs1,
                imm: imm_i(word),
            }
        }
        0b010_0011 => {
            let op = match f3 {
                0 => StoreOp::Sb,
                1 => StoreOp::Sh,
                2 => StoreOp::Sw,
                _ => return None,
            };
            Instr::Store {
                op,
                rs1,
                rs2,
                imm: imm_s(word),
            }
        }
        0b001_0011 => {
            // The shifts keep their amount where rs2 would be, and use
            // funct7 to tell srli from srai.
            let (op, imm) = match (f3, f7) {
                (0, _) => (AluOp::Add, imm_i(word)),
                (2, _) => (AluOp::Slt, imm_i(word)),
                (3, _) => (AluOp::Sltu, imm_i(word)),
                (4, _) => (AluOp::Xor, imm_i(word)),
                (6, _) => (AluOp::Or, imm_i(word)),
                (7, _) => (AluOp::And, imm_i(word)),
                (1, 0) => (AluOp::Sll, i32::from(rs2)),
                (5, 0) => (AluOp::Srl, i32::from(rs2)),
                (5, 0x20) => (AluOp::Sra, i32::from(rs2)),
                _ => return None,
            };
            Instr::OpImm { op, rd, rs1, imm }
        }
        0b011_0011 => {
            let op = match (f3, f7) {
                (0, 0) => AluOp::Add,
                (0, 0x20) => AluOp::Sub,
                (1, 0) => AluOp::Sll,
                (2, 0) => AluOp::Slt,
                (3, 0) => AluOp::Sltu,
                (4, 0) => AluOp::Xor,
                (5, 0) => AluOp::Srl,
                (5, 0x20) => AluOp::Sra,
                (6, 0) => AluOp::Or,
                (7, 0) => AluOp::And,
                _ => return None,
            };
            Instr::Op { op, rd, rs1, rs2 }
        }
        0b000_1111 if f3 == 0 => Instr::Fence,
        0b111_0011 => match word {
            0x0000_0073 => Instr::Ecall,
            0x0010_0073 => Instr::Ebreak,
            _ => return None,
        },
        _ => return None,
    })
}

// Milestone 2: registers and arithmetic.

pub fn alu(op: AluOp, a: u32, b: u32) -> u32 {
    let shift = b & 31;
    match op {
        AluOp::Add => a.wrapping_add(b),
        AluOp::Sub => a.wrapping_sub(b),
        AluOp::Sll => a << shift,
        AluOp::Slt => u32::from((a as i32) < (b as i32)),
        AluOp::Sltu => u32::from(a < b),
        AluOp::Xor => a ^ b,
        AluOp::Srl => a >> shift,
        AluOp::Sra => ((a as i32) >> shift) as u32,
        AluOp::Or => a | b,
        AluOp::And => a & b,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Exited(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    IllegalInstruction { pc: u32, word: u32 },
    BadAccess { addr: u32, len: u32 },
    MisalignedJump { pc: u32, target: u32 },
    UnknownEcall { pc: u32, number: u32 },
    Breakpoint { pc: u32 },
    StepLimit,
    Elf(ElfError),
}

pub const SYS_EXIT: u32 = 93;
pub const SYS_WRITE: u32 = 64;

#[derive(Debug)]
pub struct Cpu {
    regs: [u32; 32],
    pc: u32,
    mem: Memory,
    output: Vec<u8>,
    executed: u64,
    /// The accesses recorded so far, while tracing is on.
    trace: Option<Vec<Access>>,
}

impl Cpu {
    pub fn new(mem_size: usize) -> Cpu {
        Cpu {
            regs: [0; 32],
            pc: 0,
            mem: Memory::new(mem_size),
            output: Vec::new(),
            executed: 0,
            trace: None,
        }
    }

    pub fn reg(&self, r: u8) -> u32 {
        self.regs[usize::from(r)]
    }

    pub fn set_reg(&mut self, r: u8, value: u32) {
        assert!(r < 32, "there is no register x{r}");
        if r != 0 {
            self.regs[usize::from(r)] = value;
        }
    }

    pub fn pc(&self) -> u32 {
        self.pc
    }

    pub fn set_pc(&mut self, pc: u32) {
        self.pc = pc;
    }

    pub fn mem(&self) -> &Memory {
        &self.mem
    }

    pub fn mem_mut(&mut self) -> &mut Memory {
        &mut self.mem
    }

    pub fn execute(&mut self, instr: Instr) -> Result<Status, Error> {
        let pc = self.pc;
        let mut next = pc.wrapping_add(4);
        match instr {
            Instr::Op { op, rd, rs1, rs2 } => {
                self.set_reg(rd, alu(op, self.reg(rs1), self.reg(rs2)));
            }
            Instr::OpImm { op, rd, rs1, imm } => {
                self.set_reg(rd, alu(op, self.reg(rs1), imm as u32));
            }
            Instr::Load { op, rd, rs1, imm } => {
                let addr = self.reg(rs1).wrapping_add(imm as u32);
                let (value, size) = match op {
                    LoadOp::Lb => (self.mem.read8(addr)? as i8 as u32, 1),
                    LoadOp::Lbu => (u32::from(self.mem.read8(addr)?), 1),
                    LoadOp::Lh => (self.mem.read16(addr)? as i16 as u32, 2),
                    LoadOp::Lhu => (u32::from(self.mem.read16(addr)?), 2),
                    LoadOp::Lw => (self.mem.read32(addr)?, 4),
                };
                self.record(AccessKind::Load, addr, size);
                self.set_reg(rd, value);
            }
            Instr::Store { op, rs1, rs2, imm } => {
                let addr = self.reg(rs1).wrapping_add(imm as u32);
                let value = self.reg(rs2);
                let size = match op {
                    StoreOp::Sb => self.mem.write8(addr, value as u8).map(|()| 1)?,
                    StoreOp::Sh => self.mem.write16(addr, value as u16).map(|()| 2)?,
                    StoreOp::Sw => self.mem.write32(addr, value).map(|()| 4)?,
                };
                self.record(AccessKind::Store, addr, size);
            }
            Instr::Branch { op, rs1, rs2, imm } => {
                let (a, b) = (self.reg(rs1), self.reg(rs2));
                let taken = match op {
                    BranchOp::Beq => a == b,
                    BranchOp::Bne => a != b,
                    BranchOp::Blt => (a as i32) < (b as i32),
                    BranchOp::Bge => (a as i32) >= (b as i32),
                    BranchOp::Bltu => a < b,
                    BranchOp::Bgeu => a >= b,
                };
                if taken {
                    next = aligned(pc, pc.wrapping_add(imm as u32))?;
                }
            }
            Instr::Lui { rd, imm } => self.set_reg(rd, imm as u32),
            Instr::Auipc { rd, imm } => self.set_reg(rd, pc.wrapping_add(imm as u32)),
            Instr::Jal { rd, imm } => {
                let target = aligned(pc, pc.wrapping_add(imm as u32))?;
                self.set_reg(rd, next);
                next = target;
            }
            Instr::Jalr { rd, rs1, imm } => {
                // Read rs1 before writing rd: they may be one register.
                let target = aligned(pc, self.reg(rs1).wrapping_add(imm as u32) & !1)?;
                self.set_reg(rd, next);
                next = target;
            }
            Instr::Fence => {}
            Instr::Ecall => match self.reg(17) {
                SYS_EXIT => {
                    self.executed += 1;
                    return Ok(Status::Exited(self.reg(10)));
                }
                SYS_WRITE => {
                    let len = self.reg(12);
                    let bytes = self.mem.read_bytes(self.reg(11), len)?;
                    self.output.extend_from_slice(bytes);
                    self.set_reg(10, len);
                }
                number => return Err(Error::UnknownEcall { pc, number }),
            },
            Instr::Ebreak => return Err(Error::Breakpoint { pc }),
        }
        self.pc = next;
        self.executed += 1;
        Ok(Status::Running)
    }

    fn record(&mut self, kind: AccessKind, addr: u32, size: u8) {
        if let Some(trace) = &mut self.trace {
            trace.push(Access { kind, addr, size });
        }
    }

    // Milestone 4: the fetch-decode-execute loop.

    pub fn load_program(&mut self, addr: u32, words: &[u32]) -> Result<(), Error> {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.mem.write_bytes(addr, &bytes)?;
        self.pc = addr;
        Ok(())
    }

    pub fn step(&mut self) -> Result<Status, Error> {
        let pc = self.pc;
        let word = self.mem.read32(pc)?;
        let instr = decode(word).ok_or(Error::IllegalInstruction { pc, word })?;
        self.execute(instr)
    }

    pub fn executed(&self) -> u64 {
        self.executed
    }

    // Milestone 5: whole programs.

    pub fn run(&mut self, max_steps: u64) -> Result<u32, Error> {
        for _ in 0..max_steps {
            if let Status::Exited(code) = self.step()? {
                return Ok(code);
            }
        }
        Err(Error::StepLimit)
    }

    pub fn output(&self) -> &[u8] {
        &self.output
    }

    // Milestone 6: ELF.

    pub fn load_elf(&mut self, image: &[u8]) -> Result<(), Error> {
        let elf = parse_elf(image).map_err(Error::Elf)?;
        for segment in &elf.segments {
            self.mem.write_bytes(segment.addr, &segment.data)?;
            // What the segment has in memory beyond its bytes in the file
            // is zero (the program's .bss).
            let filled = u32::try_from(segment.data.len()).unwrap_or(u32::MAX);
            if let Some(rest) = segment.mem_size.checked_sub(filled) {
                let zeros = vec![0; rest as usize];
                self.mem
                    .write_bytes(segment.addr.wrapping_add(filled), &zeros)?;
            }
        }
        self.pc = elf.entry;
        Ok(())
    }

    // Milestone 7: the trace.

    pub fn set_tracing(&mut self, on: bool) {
        if !on {
            self.trace = None;
        } else if self.trace.is_none() {
            self.trace = Some(Vec::new());
        }
    }

    pub fn take_trace(&mut self) -> Vec<Access> {
        self.trace.as_mut().map(std::mem::take).unwrap_or_default()
    }
}

/// `target` if a jump from `pc` may land there.
fn aligned(pc: u32, target: u32) -> Result<u32, Error> {
    if target.is_multiple_of(4) {
        Ok(target)
    } else {
        Err(Error::MisalignedJump { pc, target })
    }
}

// Milestone 3: memory.

#[derive(Debug)]
pub struct Memory {
    bytes: Vec<u8>,
}

impl Memory {
    pub fn new(size: usize) -> Memory {
        Memory {
            bytes: vec![0; size],
        }
    }

    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// Where the `len` bytes at `addr` are in `bytes`, if all of them are
    /// inside. The sum is made in 64 bits, so it cannot wrap around.
    fn range(&self, addr: u32, len: usize) -> Result<std::ops::Range<usize>, Error> {
        let end = u64::from(addr) + len as u64;
        if end <= self.bytes.len() as u64 {
            Ok(addr as usize..end as usize)
        } else {
            let len = u32::try_from(len).unwrap_or(u32::MAX);
            Err(Error::BadAccess { addr, len })
        }
    }

    fn read<const N: usize>(&self, addr: u32) -> Result<[u8; N], Error> {
        let mut out = [0; N];
        out.copy_from_slice(&self.bytes[self.range(addr, N)?]);
        Ok(out)
    }

    pub fn read8(&self, addr: u32) -> Result<u8, Error> {
        self.read::<1>(addr).map(|b| b[0])
    }

    pub fn read16(&self, addr: u32) -> Result<u16, Error> {
        self.read(addr).map(u16::from_le_bytes)
    }

    pub fn read32(&self, addr: u32) -> Result<u32, Error> {
        self.read(addr).map(u32::from_le_bytes)
    }

    pub fn write8(&mut self, addr: u32, value: u8) -> Result<(), Error> {
        self.write_bytes(addr, &[value])
    }

    pub fn write16(&mut self, addr: u32, value: u16) -> Result<(), Error> {
        self.write_bytes(addr, &value.to_le_bytes())
    }

    pub fn write32(&mut self, addr: u32, value: u32) -> Result<(), Error> {
        self.write_bytes(addr, &value.to_le_bytes())
    }

    pub fn read_bytes(&self, addr: u32, len: u32) -> Result<&[u8], Error> {
        Ok(&self.bytes[self.range(addr, len as usize)?])
    }

    pub fn write_bytes(&mut self, addr: u32, bytes: &[u8]) -> Result<(), Error> {
        let range = self.range(addr, bytes.len())?;
        self.bytes[range].copy_from_slice(bytes);
        Ok(())
    }
}

// Milestone 6: ELF.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfError {
    Truncated,
    BadMagic,
    NotElf32,
    NotLittleEndian,
    NotExecutable,
    NotRiscV,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub addr: u32,
    pub data: Vec<u8>,
    pub mem_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elf {
    pub entry: u32,
    pub segments: Vec<Segment>,
}

const ELF_HEADER: usize = 52;
const PROGRAM_HEADER: usize = 32;
const PT_LOAD: u32 = 1;

/// The `len` bytes of `image` at `at`, if the file has them.
fn piece(image: &[u8], at: usize, len: usize) -> Result<&[u8], ElfError> {
    at.checked_add(len)
        .and_then(|end| image.get(at..end))
        .ok_or(ElfError::Truncated)
}

fn half(image: &[u8], at: usize) -> Result<u16, ElfError> {
    let bytes = piece(image, at, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn word(image: &[u8], at: usize) -> Result<u32, ElfError> {
    let bytes = piece(image, at, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub fn parse_elf(image: &[u8]) -> Result<Elf, ElfError> {
    let header = piece(image, 0, ELF_HEADER)?;
    if header[..4] != [0x7f, b'E', b'L', b'F'] {
        return Err(ElfError::BadMagic);
    }
    if header[4] != 1 {
        return Err(ElfError::NotElf32);
    }
    if header[5] != 1 {
        return Err(ElfError::NotLittleEndian);
    }
    if half(header, 16)? != 2 {
        return Err(ElfError::NotExecutable);
    }
    if half(header, 18)? != 243 {
        return Err(ElfError::NotRiscV);
    }
    let entry = word(header, 24)?;
    let table = word(header, 28)? as usize;
    let entry_size = usize::from(half(header, 42)?);
    let count = usize::from(half(header, 44)?);

    let mut segments = Vec::new();
    for i in 0..count {
        let at = table
            .checked_add(i * entry_size)
            .ok_or(ElfError::Truncated)?;
        let ph = piece(image, at, PROGRAM_HEADER)?;
        if word(ph, 0)? != PT_LOAD {
            continue;
        }
        let offset = word(ph, 4)? as usize;
        let file_size = word(ph, 16)? as usize;
        segments.push(Segment {
            addr: word(ph, 8)?,
            data: piece(image, offset, file_size)?.to_vec(),
            mem_size: word(ph, 20)?,
        });
    }
    Ok(Elf { entry, segments })
}

// Milestone 7: the cache simulator.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKind {
    Load,
    Store,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    pub kind: AccessKind,
    pub addr: u32,
    pub size: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheConfig {
    pub size: u32,
    pub line: u32,
    pub ways: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
}

impl CacheStats {
    pub fn miss_rate(&self) -> f64 {
        let all = self.hits + self.misses;
        if all == 0 {
            0.0
        } else {
            self.misses as f64 / all as f64
        }
    }
}

#[derive(Debug)]
pub struct Cache {
    config: CacheConfig,
    /// For each set, the tags it holds: the least recently used first,
    /// the most recently used last.
    sets: Vec<Vec<u32>>,
    stats: CacheStats,
}

impl Cache {
    pub fn new(config: CacheConfig) -> Option<Cache> {
        if !config.line.is_power_of_two() || config.ways == 0 {
            return None;
        }
        let set_bytes = config.line.checked_mul(config.ways)?;
        if !config.size.is_multiple_of(set_bytes) {
            return None;
        }
        let sets = config.size / set_bytes;
        sets.is_power_of_two().then(|| Cache {
            config,
            sets: vec![Vec::with_capacity(config.ways as usize); sets as usize],
            stats: CacheStats { hits: 0, misses: 0 },
        })
    }

    pub fn sets(&self) -> u32 {
        self.sets.len() as u32
    }

    pub fn access(&mut self, addr: u32) -> bool {
        self.touch(addr / self.config.line)
    }

    /// Look up the line with this number.
    fn touch(&mut self, line: u32) -> bool {
        let count = self.sets.len() as u32;
        let set = &mut self.sets[(line % count) as usize];
        let tag = line / count;
        let hit = match set.iter().position(|t| *t == tag) {
            Some(at) => {
                set.remove(at);
                true
            }
            None => {
                if set.len() == self.config.ways as usize {
                    set.remove(0);
                }
                false
            }
        };
        set.push(tag);
        if hit {
            self.stats.hits += 1;
        } else {
            self.stats.misses += 1;
        }
        hit
    }

    pub fn replay(&mut self, trace: &[Access]) {
        for access in trace {
            let first = access.addr / self.config.line;
            let last = access
                .addr
                .saturating_add(u32::from(access.size).saturating_sub(1))
                / self.config.line;
            for line in first..=last {
                self.touch(line);
            }
        }
    }

    pub fn stats(&self) -> CacheStats {
        self.stats
    }
}
