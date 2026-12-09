//! Milestone 7: circuits as data, read from OpenQASM 3, and the program.
//!
//! Run with `cargo test --test m7_qasm`.
//!
//! The last tests run the program `qsim` itself, which Cargo builds for
//! them, on files written to a folder of the system's temporary
//! directory.

mod common;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::process::Command;

use common::{Scratch, assert_amps, same_bits};
use statevector::{Circuit, ErrorKind, Gate, Op, SplitMix64, State, Threads, angle, known, parse};

/// The program of the lesson *Gates and circuits*.
const LESSON: &str = r#"OPENQASM 3.1;
include "stdgates.inc";
qubit[3] q;
bit[3] c;
reset q;
h q[0];
h q[1];
t q[1];
cx q[1], q[2];
c = measure q;
"#;

const BELL: &str = r#"OPENQASM 3.1;
include "stdgates.inc";
qubit[2] q;
bit[2] c;
h q[0];
cx q[0], q[1];
c = measure q;
"#;

fn gate(gate: Gate, target: usize) -> Op {
    Op::Gate {
        gate,
        controls: Vec::new(),
        target,
    }
}

fn controlled(gate: Gate, controls: &[usize], target: usize) -> Op {
    Op::Gate {
        gate,
        controls: controls.to_vec(),
        target,
    }
}

/// The circuit of `body`, after a register of `n` qubits.
fn ops(n: usize, body: &str) -> Vec<Op> {
    parse(&format!("qubit[{n}] q;\n{body}"))
        .unwrap_or_else(|e| panic!("{body:?}: {e}"))
        .ops
}

#[test]
fn the_lessons_program() {
    let circuit = parse(LESSON).unwrap();
    assert_eq!(
        circuit,
        Circuit {
            qubits: 3,
            bits: 3,
            ops: vec![
                gate(Gate::H, 0),
                gate(Gate::H, 1),
                gate(Gate::T, 1),
                controlled(Gate::X, &[1], 2),
            ],
            measures: vec![(0, 0), (1, 1), (2, 2)],
        }
    );
}

#[test]
fn angles() {
    let cases = [
        ("pi", PI),
        ("π", PI),
        ("pi/4", PI / 4.0),
        ("-pi/2", -PI / 2.0),
        ("3*pi/4", 3.0 * PI / 4.0),
        ("pi*0.25", PI * 0.25),
        ("0.5", 0.5),
        ("2", 2.0),
        ("1e-3", 1e-3),
        ("2.5E+1", 25.0),
        (" pi / 8 ", PI / 8.0),
        ("--1", 1.0),
        ("pi/-2", -PI / 2.0),
    ];
    for (text, want) in cases {
        assert_eq!(angle(text), Some(want), "{text:?}");
    }
    for text in [
        "", "pi/", "*pi", "tau", "pi pi", "1.2.3", "pi+1", "(pi)", "e", "inf", "nan",
    ] {
        assert_eq!(angle(text), None, "{text:?} is not an angle");
    }
}

#[test]
fn every_gate_of_the_subset() {
    let body = "x q[0]; y q[1]; z q[2];
h q[0]; s q[1]; sdg q[2];
t q[0]; tdg q[1];
p(pi/8) q[2]; phase(0.5) q[0]; rz(-pi/4) q[1];
cx q[0], q[1]; CX q[2], q[0]; cz q[1], q[2];
cp(pi/2) q[2], q[1]; cphase(0.25) q[0], q[2];
swap q[0], q[2]; ccx q[2], q[0], q[1];
";
    assert_eq!(
        ops(3, body),
        vec![
            gate(Gate::X, 0),
            gate(Gate::Y, 1),
            gate(Gate::Z, 2),
            gate(Gate::H, 0),
            gate(Gate::S, 1),
            gate(Gate::Sdg, 2),
            gate(Gate::T, 0),
            gate(Gate::Tdg, 1),
            gate(Gate::P(PI / 8.0), 2),
            gate(Gate::P(0.5), 0),
            gate(Gate::Rz(-PI / 4.0), 1),
            controlled(Gate::X, &[0], 1),
            controlled(Gate::X, &[2], 0),
            controlled(Gate::Z, &[1], 2),
            controlled(Gate::P(PI / 2.0), &[2], 1),
            controlled(Gate::P(0.25), &[0], 2),
            Op::Swap(0, 2),
            controlled(Gate::X, &[2, 0], 1),
        ]
    );
}

#[test]
fn a_one_qubit_gate_on_a_register_is_one_gate_on_each_qubit() {
    assert_eq!(
        ops(3, "h q;"),
        vec![gate(Gate::H, 0), gate(Gate::H, 1), gate(Gate::H, 2)]
    );
    assert_eq!(ops(1, "x q;"), vec![gate(Gate::X, 0)]);
}

#[test]
fn the_ctrl_modifier_puts_its_controls_first() {
    assert_eq!(
        ops(3, "ctrl @ x q[2], q[0];"),
        vec![controlled(Gate::X, &[2], 0)]
    );
    assert_eq!(
        ops(4, "ctrl(2) @ x q[0], q[3], q[1];"),
        vec![controlled(Gate::X, &[0, 3], 1)]
    );
    assert_eq!(
        ops(4, "ctrl(3) @ rz(pi/2) q[3], q[1], q[0], q[2];"),
        vec![controlled(Gate::Rz(PI / 2.0), &[3, 1, 0], 2)]
    );
    assert_eq!(
        ops(2, "ctrl @ h q[0], q[1];"),
        vec![controlled(Gate::H, &[0], 1)]
    );
}

#[test]
fn comments_blank_lines_and_the_header_are_skipped() {
    let text = "// a Bell pair\n\nOPENQASM 3;   // the version\ninclude \"stdgates.inc\";\nqubit[2] q; bit[2] c;\nh q[0]; // first\n  cx q[0], q[1];\n";
    let circuit = parse(text).unwrap();
    assert_eq!(circuit.qubits, 2);
    assert_eq!(circuit.bits, 2);
    assert_eq!(circuit.ops.len(), 2);
    assert_eq!(parse("OPENQASM 3.0;\nqubit q;\nx q;").unwrap().qubits, 1);
    let measured =
        parse("qubit[2] q;\nbit[3] c;\nc[2] = measure q[0];\nmeasure q[1] -> c[0];").unwrap();
    assert_eq!(measured.measures, vec![(0, 2), (1, 0)]);
    assert_eq!(
        parse("qubit[2] q;\nbit[2] c;\nmeasure q -> c;")
            .unwrap()
            .measures,
        vec![(0, 0), (1, 1)]
    );
}

#[test]
fn errors_name_their_line() {
    let q2 = "qubit[2] q;\n";
    let cases: Vec<(String, usize, ErrorKind)> = vec![
        ("h q[0];".into(), 1, ErrorKind::NoRegister),
        (
            format!("{q2}h q[2];"),
            2,
            ErrorKind::OutOfRange { index: 2, size: 2 },
        ),
        (
            format!("{q2}foo q[0];"),
            2,
            ErrorKind::UnknownGate("foo".into()),
        ),
        (
            format!("{q2}U(0, 0, 0) q[0];"),
            2,
            ErrorKind::UnknownGate("U".into()),
        ),
        (
            format!("{q2}cx q[0];"),
            2,
            ErrorKind::Arity {
                gate: "cx".into(),
                expected: 2,
                found: 1,
            },
        ),
        (
            format!("{q2}h q[0], q[1];"),
            2,
            ErrorKind::Arity {
                gate: "h".into(),
                expected: 1,
                found: 2,
            },
        ),
        (
            format!("{q2}rz q[0];"),
            2,
            ErrorKind::Parameters {
                gate: "rz".into(),
                expected: 1,
                found: 0,
            },
        ),
        (
            format!("{q2}h(pi) q[0];"),
            2,
            ErrorKind::Parameters {
                gate: "h".into(),
                expected: 0,
                found: 1,
            },
        ),
        (
            "qubit[3] q;\nctrl(2) @ x q[0], q[1];".into(),
            2,
            ErrorKind::Arity {
                gate: "ctrl(2) @ x".into(),
                expected: 3,
                found: 2,
            },
        ),
        (format!("{q2}cx q[1], q[1];"), 2, ErrorKind::SameQubit(1)),
        (
            "qubit[3] q;\nccx q[0], q[2], q[0];".into(),
            2,
            ErrorKind::SameQubit(0),
        ),
        (
            format!("{q2}h r[0];"),
            2,
            ErrorKind::UnknownRegister("r".into()),
        ),
        (
            format!("{q2}qubit[2] r;"),
            2,
            ErrorKind::Redeclared("r".into()),
        ),
        (
            format!("{q2}bit[2] q;"),
            2,
            ErrorKind::Redeclared("q".into()),
        ),
        ("qubit[33] q;".into(), 1, ErrorKind::Size(33)),
        ("qubit[0] q;".into(), 1, ErrorKind::Size(0)),
        (format!("{q2}bit[65] c;"), 2, ErrorKind::Size(65)),
        (
            format!("{q2}bit[2] c;\nc = measure q;\nh q[0];"),
            4,
            ErrorKind::AfterMeasure,
        ),
        (
            format!("{q2}bit[2] c;\nc = measure q;\nreset q;"),
            4,
            ErrorKind::AfterMeasure,
        ),
        (format!("{q2}c = measure q;"), 2, ErrorKind::NoRegister),
        (
            format!("{q2}bit[2] c;\nc[2] = measure q[0];"),
            3,
            ErrorKind::OutOfRange { index: 2, size: 2 },
        ),
        (
            "// one\n\nqubit[1] q;\n\nx q[3]; // two".into(),
            5,
            ErrorKind::OutOfRange { index: 3, size: 1 },
        ),
    ];
    for (text, line, kind) in cases {
        let err = parse(&text).expect_err(&text);
        assert_eq!((err.line, &err.kind), (line, &kind), "{text:?}");
        assert!(
            err.to_string().starts_with(&format!("line {line}: ")),
            "{err}"
        );
    }
}

#[test]
fn syntax_and_what_the_subset_leaves_out() {
    let syntax = [
        ("qubit[2] q\nh q[0];", 1),
        ("qubit[2] q;\nrz(pi/) q[0];", 2),
        ("qubit[2] q;\nh q[0]", 2),
        ("qubit[2] q;\nh q[x];", 2),
        ("qubit[2] q;\ncx q, q[1];", 2),
        ("qubit[two] q;", 1),
        ("qubit[2] q;\nbit[1] c;\nc = measure q;", 3),
        ("qubit[2] q;\nOPENQASM 3;", 2),
        ("qubit[2] q;\nctrl(0) @ x q[0], q[1];", 2),
    ];
    for (text, line) in syntax {
        let err = parse(text).expect_err(text);
        assert_eq!(err.line, line, "{text:?}");
        assert!(
            matches!(err.kind, ErrorKind::Syntax(_)),
            "{text:?}: {:?}",
            err.kind
        );
    }
    let left_out = [
        ("OPENQASM 2.0;", 1),
        ("qreg q[2];", 1),
        ("include \"qelib1.inc\";", 1),
        ("qubit[2] q;\ngate g a { h a; }", 2),
        ("qubit[2] q;\nbarrier q;", 2),
        ("qubit[2] q;\ninv @ s q[0];", 2),
        ("qubit[2] q;\nctrl @ ctrl @ x q[0], q[1];", 2),
        ("qubit[3] q;\nctrl @ cx q[0], q[1], q[2];", 2),
        ("qubit[2] q;\nh q[0];\nreset q;", 3),
    ];
    for (text, line) in left_out {
        let err = parse(text).expect_err(text);
        assert_eq!(err.line, line, "{text:?}");
        assert!(
            matches!(err.kind, ErrorKind::Unsupported(_)),
            "{text:?}: {:?}",
            err.kind
        );
    }
}

#[test]
fn a_bell_program_runs_and_counts_as_the_lab_did() {
    let circuit = parse(BELL).unwrap();
    let state = circuit.run(&Threads::new(1)).unwrap();
    assert_eq!(state, known::bell());
    let counts = circuit.counts(&state, 1000, &mut SplitMix64::new(1));
    assert_eq!(
        counts,
        BTreeMap::from([("00".to_owned(), 537), ("11".to_owned(), 463)])
    );
}

#[test]
fn a_bit_string_has_bit_0_on_the_right() {
    // Qubit 1 is set and read into bit 2; bits 0 and 1 are never measured.
    let circuit = parse("qubit[2] q;\nbit[3] c;\nx q[1];\nc[2] = measure q[1];").unwrap();
    let state = circuit.run(&Threads::new(1)).unwrap();
    let counts = circuit.counts(&state, 10, &mut SplitMix64::new(1));
    assert_eq!(counts, BTreeMap::from([("100".to_owned(), 10)]));
    // A later measurement of the same bit wins.
    let circuit =
        parse("qubit[2] q;\nbit[1] c;\nx q[0];\nc[0] = measure q[0];\nc[0] = measure q[1];")
            .unwrap();
    let state = circuit.run(&Threads::new(1)).unwrap();
    let counts = circuit.counts(&state, 10, &mut SplitMix64::new(1));
    assert_eq!(counts, BTreeMap::from([("0".to_owned(), 10)]));
    // No bit register: every shot is the empty string.
    let circuit = parse("qubit[1] q;\nh q[0];").unwrap();
    let state = circuit.run(&Threads::new(1)).unwrap();
    let counts = circuit.counts(&state, 7, &mut SplitMix64::new(1));
    assert_eq!(counts, BTreeMap::from([(String::new(), 7)]));
}

#[test]
fn the_fourier_transform_written_out() {
    // The QFT of 3 qubits as a program, on |101⟩, against the state's own.
    let text = "qubit[3] q;
x q[0]; x q[2];
h q[2]; cp(pi/2) q[1], q[2]; cp(pi/4) q[0], q[2];
h q[1]; cp(pi/2) q[0], q[1];
h q[0];
swap q[0], q[2];
";
    let state = parse(text).unwrap().run(&Threads::new(1)).unwrap();
    let mut want = State::basis(3, 5).unwrap();
    want.qft();
    assert_amps(&state, want.amplitudes(), 1e-12, "the QFT of |101⟩");
}

#[test]
fn a_circuit_runs_the_same_on_threads() {
    let mut text = String::from("qubit[9] q;\nh q;\n");
    for q in 0..8 {
        text.push_str(&format!(
            "cp(pi/{}) q[{q}], q[{}];\nrz(0.{q}) q[{}];\n",
            q + 2,
            q + 1,
            8 - q
        ));
    }
    text.push_str("ctrl(3) @ y q[8], q[0], q[4], q[2];\nswap q[1], q[7];\n");
    let circuit = parse(&text).unwrap();
    let one = circuit.run(&Threads::always(1)).unwrap();
    for count in 2..=6 {
        let many = circuit.run(&Threads::always(count)).unwrap();
        assert!(
            same_bits(one.amplitudes(), many.amplitudes()),
            "{count} threads"
        );
    }
}

#[test]
fn a_register_too_large_to_hold_is_refused_before_it_is_run() {
    let err = parse("qubit[40] q;\nh q[39];").unwrap_err();
    assert_eq!((err.line, err.kind), (1, ErrorKind::Size(40)));
}

/// The program, built by Cargo for the integration tests.
fn qsim(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qsim"))
        .args(args)
        .output()
        .expect("qsim runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_program_prints_counts() {
    let dir = Scratch::new("counts");
    let file = dir.file("bell.qasm", BELL);
    let (ok, out, err) = qsim(&[
        "run",
        file.to_str().unwrap(),
        "--shots",
        "1000",
        "--seed",
        "1",
    ]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        "2 qubits, 2 gates, 64 bytes of amplitudes\n1000 shots from seed 1\n00  537\n11  463\n"
    );
    let (ok, out, _) = qsim(&["run", file.to_str().unwrap(), "--threads", "4"]);
    assert!(ok);
    assert!(
        out.contains("00  537\n11  463\n"),
        "the same shots on 4 threads"
    );
}

#[test]
fn the_program_prints_amplitudes() {
    let dir = Scratch::new("amplitudes");
    let file = dir.file(
        "ghz.qasm",
        "qubit[3] q;\nh q[0];\ncx q[0], q[1];\ncx q[1], q[2];\n",
    );
    let (ok, out, err) = qsim(&["run", file.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        "3 qubits, 3 gates, 128 bytes of amplitudes\n|000⟩  +0.707107 +0.000000i  p = 0.500000\n|111⟩  +0.707107 +0.000000i  p = 0.500000\n"
    );
}

#[test]
fn the_program_names_the_line_of_an_error() {
    let dir = Scratch::new("errors");
    let file = dir.file("bad.qasm", "qubit[2] q;\nh q[5];\n");
    let (ok, out, err) = qsim(&["run", file.to_str().unwrap()]);
    assert!(!ok, "a bad file fails: {out}");
    assert!(err.contains("bad.qasm: line 2: "), "{err}");
    let (ok, _, err) = qsim(&[]);
    assert!(!ok && err.contains("usage"), "{err}");
}
