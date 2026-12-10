//! Milestone 7: a parser for a small part of OpenQASM 3.
//!
//! The subset, as the OpenQASM 3.1 specification writes it
//! (openqasm.com), one statement or more on a line, each ending with
//! `;`, and a statement never running over two lines:
//!
//! ```text
//! OPENQASM 3.1;               // optional, 3, 3.0 or 3.1, and only first
//! include "stdgates.inc";     // the standard gates; no other include
//! qubit[3] q;                 // one qubit register (`qubit q;` is one qubit)
//! bit[3] c;                   // at most one bit register, 1 to 64 bits
//! reset q;                    // or `reset q[0];`, only before the first gate
//! h q[0];                     // a gate on qubits q[i]
//! h q;                        // a one-qubit gate on every qubit of q
//! rz(pi/4) q[1];              // an angle: see below
//! cx q[0], q[1];              // control first, then target
//! ctrl(2) @ x q[0], q[1], q[2];   // controls first, then the target
//! c[0] = measure q[0];        // or `c = measure q;` for the whole register,
//! measure q[1] -> c[1];       // or the older arrow form
//! ```
//!
//! The gates: `x`, `y`, `z`, `h`, `s`, `sdg`, `t`, `tdg`, `p(λ)` and its
//! alias `phase(λ)`, `rz(θ)` on one qubit; `cx` (and `CX`), `cz`,
//! `cp(λ)` (and `cphase(λ)`) and `swap` on two; `ccx` on three. The
//! modifier `ctrl @` or `ctrl(k) @` goes before a one-qubit gate and adds
//! one or k controls, which come first among its qubits.
//!
//! An angle is a number (`0.5`, `2`, `1e-3`) or `pi` (also `π`), or such
//! terms joined by `*` and `/`, read left to right, each term with an
//! optional `-` before it, or several, and spaces anywhere: `pi/4`,
//! `-pi/2`, `--1`, `3*pi/4`, `pi*0.25`. Nothing else is an angle: not
//! `inf`, not `nan`.
//!
//! Comments run from `//` to the end of the line. A measurement comes
//! after every gate: this subset does not measure in the middle of a
//! circuit.
//!
//! Everything else is an error, with the number of the line it is on,
//! counted from 1. Statements of OpenQASM that the subset leaves out
//! (`qreg`, `creg`, `gate`, `def`, `if`, `for`, `while`, `barrier`, other
//! modifiers, `ctrl @` twice or on a gate of two or more qubits, another
//! include, a reset after a gate, another version) are
//! [`ErrorKind::Unsupported`], so that a file that is good OpenQASM is not
//! called wrong. Two cases are [`ErrorKind::Syntax`] all the same, to keep
//! the subset small: a whole register as an operand of a gate of two or
//! more qubits, and a measurement between registers of different sizes.

use std::fmt;

use crate::circuit::{Circuit, Op};
use crate::gates::Gate;
use crate::state::MAX_QUBITS;

/// What is wrong with a program, and on which line, counted from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    /// The line of the statement, counted from 1.
    pub line: usize,
    /// What is wrong.
    pub kind: ErrorKind,
}

/// The kinds of [`ParseError`].
#[derive(Clone, Debug, PartialEq)]
pub enum ErrorKind {
    /// A statement that cannot be read; the text says what was expected.
    Syntax(String),
    /// Good OpenQASM that this subset leaves out; the text names it.
    Unsupported(String),
    /// A gate the subset does not know: any name not listed above, the
    /// built-in `U` and the other gates of `stdgates.inc` included.
    UnknownGate(String),
    /// A gate with the wrong number of qubits; `gate` is the gate as
    /// written with its modifier, for example `ctrl(2) @ x`.
    Arity {
        gate: String,
        expected: usize,
        found: usize,
    },
    /// A gate with the wrong number of angles.
    Parameters {
        gate: String,
        expected: usize,
        found: usize,
    },
    /// A qubit or a bit used before its register is declared.
    NoRegister,
    /// A register name that was not declared.
    UnknownRegister(String),
    /// A second qubit register, a second bit register, or a register
    /// named like the other.
    Redeclared(String),
    /// A register of this size: qubits 1 to MAX_QUBITS, bits 1 to 64.
    Size(usize),
    /// Index `index` of a register of `size`.
    OutOfRange { index: usize, size: usize },
    /// One qubit named twice in one gate.
    SameQubit(usize),
    /// A gate or a reset after a measurement.
    AfterMeasure,
}

impl fmt::Display for ParseError {
    /// `line 2: ` and then what is wrong.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ErrorKind::Syntax(what) => write!(f, "{what}"),
            ErrorKind::Unsupported(what) => write!(f, "{what} is not in this subset of OpenQASM"),
            ErrorKind::UnknownGate(name) => write!(f, "no gate {name:?}"),
            ErrorKind::Arity {
                gate,
                expected,
                found,
            } => write!(f, "{gate} takes {expected} qubits, not {found}"),
            ErrorKind::Parameters {
                gate,
                expected,
                found,
            } => write!(f, "{gate} takes {expected} angles, not {found}"),
            ErrorKind::NoRegister => write!(f, "no register is declared yet"),
            ErrorKind::UnknownRegister(name) => write!(f, "no register {name:?}"),
            ErrorKind::Redeclared(name) => write!(f, "a second register, {name:?}"),
            ErrorKind::Size(size) => write!(f, "a register of {size}"),
            ErrorKind::OutOfRange { index, size } => {
                write!(f, "index {index} of a register of {size}")
            }
            ErrorKind::SameQubit(q) => write!(f, "qubit {q} is named twice"),
            ErrorKind::AfterMeasure => write!(f, "a gate after a measurement"),
        }
    }
}

impl std::error::Error for ParseError {}

/// The angle that `text` writes, in the grammar of the module's
/// documentation, or `None` if it is not one.
pub fn angle(text: &str) -> Option<f64> {
    let mut tokens = tokens(text)?.into_iter().peekable();
    let mut value = term(&mut tokens)?;
    while let Some(op) = tokens.next() {
        let right = term(&mut tokens)?;
        match op {
            Token::Times => value *= right,
            Token::Over => value /= right,
            _ => return None,
        }
    }
    Some(value)
}

/// The circuit that `text` writes, or the first error in it.
pub fn parse(text: &str) -> Result<Circuit, ParseError> {
    let mut parser = Parser::default();
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        let code = raw.split("//").next().unwrap_or("");
        let mut pieces: Vec<&str> = code.split(';').collect();
        let rest = pieces.pop().unwrap_or("");
        for piece in pieces {
            let statement = piece.trim();
            if statement.is_empty() {
                continue;
            }
            parser
                .statement(statement)
                .map_err(|kind| ParseError { line, kind })?;
            parser.statements += 1;
        }
        if !rest.trim().is_empty() {
            return Err(ParseError {
                line,
                kind: ErrorKind::Syntax(format!(
                    "a statement ends with ; on its own line, after {:?}",
                    rest.trim()
                )),
            });
        }
    }
    Ok(parser.circuit)
}

/// A piece of an angle.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Minus,
    Times,
    Over,
}

/// The tokens of an angle, or `None` at a character that is in none.
fn tokens(text: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || matches!(chars[i], 'e' | 'E')
                    || (matches!(chars[i], '-' | '+') && matches!(chars[i - 1], 'e' | 'E')))
            {
                i += 1;
            }
            let number: String = chars[start..i].iter().collect();
            out.push(Token::Number(number.parse().ok()?));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match word.as_str() {
                "pi" | "π" => out.push(Token::Number(std::f64::consts::PI)),
                _ => return None,
            }
        } else {
            out.push(match c {
                '-' => Token::Minus,
                '*' => Token::Times,
                '/' => Token::Over,
                _ => return None,
            });
            i += 1;
        }
    }
    Some(out)
}

/// One term: a number, perhaps after minus signs.
fn term(tokens: &mut std::iter::Peekable<std::vec::IntoIter<Token>>) -> Option<f64> {
    match tokens.next()? {
        Token::Number(x) => Some(x),
        Token::Minus => term(tokens).map(|x| -x),
        _ => None,
    }
}

/// The parser's state between statements.
#[derive(Default)]
struct Parser {
    circuit: Circuit,
    /// The qubit register: its name and size.
    qreg: Option<(String, usize)>,
    /// The bit register: its name and size.
    creg: Option<(String, usize)>,
    /// Whether a gate has been read.
    gates: bool,
    /// Whether a measurement has been read.
    measured: bool,
    /// The statements read so far.
    statements: usize,
}

/// The words of OpenQASM that start a statement this subset leaves out.
const LEFT_OUT: &[&str] = &[
    "qreg", "creg", "gate", "def", "if", "for", "while", "barrier", "box", "let", "const", "input",
    "output", "extern", "delay", "negctrl", "inv", "pow", "defcal", "cal", "opaque",
];

/// One operand: a register, or one element of it.
enum Operand {
    Whole(String),
    One(String, usize),
}

fn syntax(what: &str) -> ErrorKind {
    ErrorKind::Syntax(what.to_owned())
}

/// The first word of `text`, and the rest.
fn first_word(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    (&text[..end], &text[end..])
}

fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn operand(text: &str) -> Result<Operand, ErrorKind> {
    let text = text.trim();
    match text.split_once('[') {
        None if is_name(text) => Ok(Operand::Whole(text.to_owned())),
        Some((name, rest)) if is_name(name.trim()) => {
            let index = rest
                .strip_suffix(']')
                .and_then(|i| i.trim().parse().ok())
                .ok_or_else(|| syntax("an operand is name[index]"))?;
            Ok(Operand::One(name.trim().to_owned(), index))
        }
        _ => Err(ErrorKind::Syntax(format!("{text:?} is not an operand"))),
    }
}

/// A one-qubit gate of the standard library, by name and angles.
fn one_qubit(name: &str, angles: &[f64]) -> Option<Gate> {
    Some(match (name, angles) {
        ("x", []) => Gate::X,
        ("y", []) => Gate::Y,
        ("z", []) => Gate::Z,
        ("h", []) => Gate::H,
        ("s", []) => Gate::S,
        ("sdg", []) => Gate::Sdg,
        ("t", []) => Gate::T,
        ("tdg", []) => Gate::Tdg,
        ("p" | "phase", [phi]) => Gate::P(*phi),
        ("rz", [theta]) => Gate::Rz(*theta),
        _ => return None,
    })
}

/// The angles and qubits a gate of the subset takes.
fn shape(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        "x" | "y" | "z" | "h" | "s" | "sdg" | "t" | "tdg" => (0, 1),
        "p" | "phase" | "rz" => (1, 1),
        "cx" | "CX" | "cz" | "swap" => (0, 2),
        "cp" | "cphase" => (1, 2),
        "ccx" => (0, 3),
        _ => return None,
    })
}

impl Parser {
    fn statement(&mut self, s: &str) -> Result<(), ErrorKind> {
        let (word, rest) = first_word(s);
        match word {
            "OPENQASM" => {
                if self.statements > 0 {
                    return Err(syntax("OPENQASM comes before every other statement"));
                }
                match rest.trim() {
                    "3" | "3.0" | "3.1" => Ok(()),
                    version => Err(ErrorKind::Unsupported(format!("OPENQASM {version}"))),
                }
            }
            "include" => match rest.trim() {
                "\"stdgates.inc\"" => Ok(()),
                other => Err(ErrorKind::Unsupported(format!("include {other}"))),
            },
            "qubit" | "bit" => self.declare(word, rest),
            "reset" => {
                if self.measured {
                    return Err(ErrorKind::AfterMeasure);
                }
                if self.gates {
                    return Err(ErrorKind::Unsupported("reset after a gate".to_owned()));
                }
                self.qubits(&operand(rest)?).map(|_| ())
            }
            _ if s.contains("measure") => self.measure(s),
            _ if LEFT_OUT.contains(&word) => Err(ErrorKind::Unsupported(word.to_owned())),
            _ => self.gate(s),
        }
    }

    fn declare(&mut self, kind: &str, rest: &str) -> Result<(), ErrorKind> {
        let rest = rest.trim_start();
        let (size, name) = match rest.strip_prefix('[') {
            Some(sized) => {
                let (size, name) = sized
                    .split_once(']')
                    .ok_or_else(|| syntax("a declaration is qubit[size] name"))?;
                let size: usize = size
                    .trim()
                    .parse()
                    .map_err(|_| syntax("a register's size is a whole number"))?;
                (size, name.trim())
            }
            None => (1, rest.trim()),
        };
        if !is_name(name) {
            return Err(ErrorKind::Syntax(format!(
                "{name:?} is not a register name"
            )));
        }
        let (most, slot) = if kind == "qubit" {
            (MAX_QUBITS, &self.qreg)
        } else {
            (64, &self.creg)
        };
        let other = if kind == "qubit" {
            &self.creg
        } else {
            &self.qreg
        };
        if slot.is_some() || other.as_ref().is_some_and(|(n, _)| n == name) {
            return Err(ErrorKind::Redeclared(name.to_owned()));
        }
        if size == 0 || size > most {
            return Err(ErrorKind::Size(size));
        }
        if kind == "qubit" {
            self.qreg = Some((name.to_owned(), size));
            self.circuit.qubits = size;
        } else {
            self.creg = Some((name.to_owned(), size));
            self.circuit.bits = size;
        }
        Ok(())
    }

    /// The qubits an operand names, in order.
    fn qubits(&self, op: &Operand) -> Result<Vec<usize>, ErrorKind> {
        Self::resolve(self.qreg.as_ref(), op)
    }

    fn resolve(reg: Option<&(String, usize)>, op: &Operand) -> Result<Vec<usize>, ErrorKind> {
        let (name, size) = reg.ok_or(ErrorKind::NoRegister)?;
        let (used, index) = match op {
            Operand::Whole(used) => (used, None),
            Operand::One(used, index) => (used, Some(*index)),
        };
        if used != name {
            return Err(ErrorKind::UnknownRegister(used.clone()));
        }
        match index {
            None => Ok((0..*size).collect()),
            Some(index) if index < *size => Ok(vec![index]),
            Some(index) => Err(ErrorKind::OutOfRange { index, size: *size }),
        }
    }

    fn measure(&mut self, s: &str) -> Result<(), ErrorKind> {
        let (bits, qubits) = if let Some((left, right)) = s.split_once('=') {
            let right = right
                .trim()
                .strip_prefix("measure")
                .ok_or_else(|| syntax("a measurement is c = measure q"))?;
            (left, right)
        } else if let Some(rest) = s.strip_prefix("measure") {
            rest.split_once("->")
                .map(|(q, c)| (c, q))
                .ok_or_else(|| syntax("a measurement is c = measure q, or measure q -> c"))?
        } else {
            return Err(syntax("a measurement is c = measure q"));
        };
        let qubits = self.qubits(&operand(qubits)?)?;
        let bits = Self::resolve(self.creg.as_ref(), &operand(bits)?)?;
        if qubits.len() != bits.len() {
            return Err(syntax("a measurement takes as many bits as qubits"));
        }
        self.circuit.measures.extend(qubits.into_iter().zip(bits));
        self.measured = true;
        Ok(())
    }

    fn gate(&mut self, s: &str) -> Result<(), ErrorKind> {
        // The modifier, if there is one.
        let (controls, s) = match s.strip_prefix("ctrl") {
            Some(rest) => {
                let rest = rest.trim_start();
                let (k, rest) = match rest.strip_prefix('(') {
                    Some(inner) => {
                        let (k, rest) = inner
                            .split_once(')')
                            .ok_or_else(|| syntax("ctrl(k) @ gate"))?;
                        let k: usize = k
                            .trim()
                            .parse()
                            .ok()
                            .filter(|&k| k > 0)
                            .ok_or_else(|| syntax("ctrl(k) takes a whole number from 1"))?;
                        (k, rest)
                    }
                    None => (1, rest),
                };
                let rest = rest
                    .trim_start()
                    .strip_prefix('@')
                    .ok_or_else(|| syntax("ctrl @ gate"))?
                    .trim_start();
                if LEFT_OUT.contains(&first_word(rest).0) || rest.starts_with("ctrl") {
                    return Err(ErrorKind::Unsupported("more than one modifier".to_owned()));
                }
                (k, rest)
            }
            None => (0, s),
        };
        let (name, rest) = first_word(s);
        if name.is_empty() {
            return Err(ErrorKind::Syntax(format!("{s:?} is not a statement")));
        }
        if self.measured {
            return Err(ErrorKind::AfterMeasure);
        }
        let (want_angles, want_qubits) =
            shape(name).ok_or_else(|| ErrorKind::UnknownGate(name.to_owned()))?;
        if controls > 0 && want_qubits != 1 {
            return Err(ErrorKind::Unsupported(format!("ctrl @ {name}")));
        }
        let gate_name = if controls > 0 {
            format!("ctrl({controls}) @ {name}")
        } else {
            name.to_owned()
        };

        // The angles.
        let rest = rest.trim_start();
        let (angles, rest) = match rest.strip_prefix('(') {
            Some(inner) => {
                let (list, rest) = inner
                    .split_once(')')
                    .ok_or_else(|| syntax("the angles end with )"))?;
                let angles = list
                    .split(',')
                    .map(|a| {
                        angle(a).ok_or_else(|| ErrorKind::Syntax(format!("{a:?} is not an angle")))
                    })
                    .collect::<Result<Vec<f64>, _>>()?;
                (angles, rest)
            }
            None => (Vec::new(), rest),
        };
        if angles.len() != want_angles {
            return Err(ErrorKind::Parameters {
                gate: gate_name,
                expected: want_angles,
                found: angles.len(),
            });
        }

        // The qubits.
        let operands = rest
            .split(',')
            .map(operand)
            .collect::<Result<Vec<Operand>, _>>()?;
        let want = want_qubits + controls;
        if want == 1 && operands.len() == 1 {
            // A one-qubit gate on one qubit, or on every qubit of the
            // register.
            let gate =
                one_qubit(name, &angles).ok_or_else(|| ErrorKind::UnknownGate(name.to_owned()))?;
            for target in self.qubits(&operands[0])? {
                self.circuit.ops.push(Op::Gate {
                    gate,
                    controls: Vec::new(),
                    target,
                });
            }
            self.gates = true;
            return Ok(());
        }
        if operands.len() != want {
            return Err(ErrorKind::Arity {
                gate: gate_name,
                expected: want,
                found: operands.len(),
            });
        }
        let mut qs = Vec::new();
        for op in &operands {
            if let Operand::Whole(_) = op {
                return Err(syntax("a gate on several qubits takes operands q[i]"));
            }
            let q = self.qubits(op)?[0];
            if qs.contains(&q) {
                return Err(ErrorKind::SameQubit(q));
            }
            qs.push(q);
        }
        let target = qs[qs.len() - 1];
        let op = if controls > 0 {
            let gate =
                one_qubit(name, &angles).ok_or_else(|| ErrorKind::UnknownGate(name.to_owned()))?;
            Op::Gate {
                gate,
                controls: qs[..controls].to_vec(),
                target,
            }
        } else {
            let (gate, controls) = match name {
                "cx" | "CX" => (Gate::X, 1),
                "cz" => (Gate::Z, 1),
                "cp" | "cphase" => (Gate::P(angles[0]), 1),
                "ccx" => (Gate::X, 2),
                _ => {
                    self.circuit.ops.push(Op::Swap(qs[0], qs[1]));
                    self.gates = true;
                    return Ok(());
                }
            };
            Op::Gate {
                gate,
                controls: qs[..controls].to_vec(),
                target,
            }
        };
        self.circuit.ops.push(op);
        self.gates = true;
        Ok(())
    }
}
