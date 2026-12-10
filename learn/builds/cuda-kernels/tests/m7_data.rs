//! Milestone 7: the reference data the CUDA programs check against.
//! `cargo test --test m7_data`

mod common;

use std::process::Command;

use common::{bits, fresh_dir};
use cuda_kernels::data::{HEADER, MAGIC, U};
use cuda_kernels::rng::Rng;
use cuda_kernels::{
    Border, Case, Conv2d, Conv2dTiled, DataError, Device, check, conv_case, conv2d, conv2d_tiled,
    decode, encode, matmul_case, matmul_naive, matmul_tiled, read_array, saxpy, saxpy_case,
    write_array, write_case,
};

#[test]
fn an_array_file_is_a_header_and_little_endian_floats() {
    let bytes = encode(2, 3, &[1.0, -2.0, 0.5, 0.0, -0.0, 3.25]);
    assert_eq!(bytes.len(), HEADER + 24);
    assert_eq!(&bytes[..4], b"CKF1");
    assert_eq!(MAGIC, *b"CKF1");
    assert_eq!(&bytes[4..16], [2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        &bytes[16..24],
        [0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x00, 0xc0]
    );
    assert_eq!(&bytes[36..40], [0x00, 0x00, 0x50, 0x40]);
    let (rows, cols, values) = decode(&bytes).expect("decodes");
    assert_eq!((rows, cols), (2, 3));
    assert_eq!(bits(&values), bits(&[1.0, -2.0, 0.5, 0.0, -0.0, 3.25]));
    // Any float survives, a NaN's payload too.
    let odd = [
        f32::from_bits(0x7fc0_1234),
        f32::INFINITY,
        f32::MIN_POSITIVE / 8.0,
    ];
    assert_eq!(
        bits(&decode(&encode(1, 3, &odd)).expect("decodes").2),
        bits(&odd)
    );
    assert_eq!(decode(&encode(0, 7, &[])), Ok((0, 7, vec![])));
}

#[test]
fn a_damaged_file_is_refused_in_the_stated_order() {
    let good = encode(1, 2, &[1.0, 2.0]);
    assert_eq!(decode(&good[..15]), Err(DataError::TooShort { len: 15 }));
    assert_eq!(decode(&[]), Err(DataError::TooShort { len: 0 }));
    let mut magic = good.clone();
    magic[3] = b'2';
    assert_eq!(decode(&magic), Err(DataError::BadMagic));
    magic.truncate(17);
    assert_eq!(
        decode(&magic),
        Err(DataError::BadMagic),
        "the magic before the length"
    );
    let mut reserved = good.clone();
    reserved[15] = 1;
    assert_eq!(decode(&reserved), Err(DataError::Reserved));
    reserved.push(0);
    assert_eq!(
        decode(&reserved),
        Err(DataError::Reserved),
        "the reserved word before the length"
    );
    assert_eq!(
        decode(&good[..23]),
        Err(DataError::WrongLength {
            expected: 24,
            got: 23
        })
    );
    let mut long = good.clone();
    long.extend_from_slice(&[0; 4]);
    assert_eq!(
        decode(&long),
        Err(DataError::WrongLength {
            expected: 24,
            got: 28
        })
    );
    let dir = fresh_dir("missing");
    assert!(matches!(
        read_array(&dir.join("none.f32")),
        Err(DataError::Io(_))
    ));
}

#[test]
fn inputs_come_from_the_generator_in_the_stated_order() {
    let s = saxpy_case(5, 1.5, 7);
    let drawn = Rng::new(7).signed_vec(10);
    assert_eq!(s.array("x"), &drawn[..5]);
    assert_eq!(s.array("y"), &drawn[5..]);
    let m = matmul_case(3, 8);
    let drawn = Rng::new(8).signed_vec(18);
    assert_eq!(m.array("a"), &drawn[..9]);
    assert_eq!(m.array("b"), &drawn[9..]);
    let c = conv_case(4, 3, 1, 9);
    let drawn = Rng::new(9).signed_vec(21);
    assert_eq!(c.array("input"), &drawn[..12]);
    assert_eq!(c.array("filter"), &drawn[12..]);
    let names = |case: &Case| {
        case.arrays
            .iter()
            .map(|a| (a.name.clone(), a.rows, a.cols))
            .collect::<Vec<_>>()
    };
    let s = |n: &str, r, c| (n.to_owned(), r, c);
    assert_eq!(
        names(&saxpy_case(5, 1.5, 7)),
        [
            s("x", 1, 5),
            s("y", 1, 5),
            s("want", 1, 5),
            s("scale", 1, 5)
        ]
    );
    assert_eq!(
        names(&m),
        [
            s("a", 3, 3),
            s("b", 3, 3),
            s("want", 3, 3),
            s("scale", 3, 3)
        ]
    );
    assert_eq!(
        names(&c),
        [
            s("input", 3, 4),
            s("filter", 3, 3),
            s("want", 3, 4),
            s("scale", 3, 4)
        ]
    );
}

#[test]
fn expected_outputs_are_the_sums_in_f64_rounded_once() {
    let s = saxpy_case(100, 1.5, 3);
    for i in 0..100 {
        let (x, y) = (f64::from(s.array("x")[i]), f64::from(s.array("y")[i]));
        assert_eq!(s.array("want")[i], (1.5 * x + y) as f32);
        assert_eq!(s.array("scale")[i], ((1.5 * x).abs() + y.abs()) as f32);
    }
    let n = 24;
    let m = matmul_case(n, 4);
    let (a, b) = (m.array("a"), m.array("b"));
    let mut differs = 0;
    for row in 0..n {
        for col in 0..n {
            let (mut sum, mut abs, mut single) = (0.0_f64, 0.0_f64, 0.0_f32);
            for k in 0..n {
                let term = f64::from(a[row * n + k]) * f64::from(b[k * n + col]);
                sum += term;
                abs += term.abs();
                single += a[row * n + k] * b[k * n + col];
            }
            assert_eq!(m.array("want")[row * n + col], sum as f32, "({row}, {col})");
            assert_eq!(
                m.array("scale")[row * n + col],
                abs as f32,
                "({row}, {col})"
            );
            differs += usize::from(single != sum as f32);
        }
    }
    assert!(
        differs > 100,
        "f32 sums differ from these in {differs} of 576 elements"
    );
    // The convolution's border is zero: a 3 × 3 image of ones with a 3 × 3
    // filter of ones would be 4, 6, 9; here, its terms from the case.
    let c = conv_case(6, 5, 1, 5);
    let (input, filter) = (c.array("input"), c.array("filter"));
    let corner = f64::from(filter[4]) * f64::from(input[0])
        + f64::from(filter[5]) * f64::from(input[1])
        + f64::from(filter[7]) * f64::from(input[6])
        + f64::from(filter[8]) * f64::from(input[7]);
    assert_eq!(c.array("want")[0], corner as f32);
}

#[test]
fn a_case_is_a_folder_of_params_and_arrays() {
    let dir = fresh_dir("case");
    for case in [
        saxpy_case(5, 1.5, 7),
        matmul_case(4, 2),
        conv_case(6, 5, 2, 3),
    ] {
        write_case(&dir, &case).expect("writes");
        for a in &case.arrays {
            let (rows, cols, values) =
                read_array(&dir.join(&case.name).join(format!("{}.f32", a.name))).expect("reads");
            assert_eq!((rows, cols), (a.rows, a.cols));
            assert_eq!(bits(&values), bits(&a.values));
        }
    }
    let params =
        |name: &str| std::fs::read_to_string(dir.join(name).join("params.txt")).expect("params");
    assert_eq!(params("saxpy"), "kernel saxpy\nn 5\na 1.5\ntol 2\nseed 7\n");
    assert_eq!(params("matmul"), "kernel matmul\nn 4\ntol 6\nseed 2\n");
    assert_eq!(
        params("conv2d"),
        "kernel conv2d\nwidth 6\nheight 5\nradius 2\nborder zero\ntol 27\nseed 3\n"
    );
    let one = dir.join("one.f32");
    write_array(&one, 1, 1, &[42.0]).expect("writes");
    assert_eq!(std::fs::read(&one).expect("reads"), encode(1, 1, &[42.0]));
}

#[test]
fn the_check_allows_the_bound_and_no_more() {
    let want = [1.0_f32, -2.0, 4.0];
    let scale = [1.0_f32, 2.0, 4.0];
    let at = |units: f64, i: usize| {
        let mut got = want;
        got[i] = (f64::from(want[i]) + units * U * f64::from(scale[i])) as f32;
        got
    };
    let exact = check(&want, &want, &scale, 2.0);
    assert!(exact.passed());
    assert_eq!((exact.bad, exact.first_bad, exact.worst), (0, None, 0.0));
    // 2 units at element 2 (8 u, a step of 4.0's spacing) pass with tol 2.
    let edge = check(&at(2.0, 2), &want, &scale, 2.0);
    assert!(edge.passed());
    assert_eq!(edge.worst, 2.0);
    let over = check(&at(4.0, 1), &want, &scale, 2.0);
    assert_eq!((over.bad, over.first_bad, over.worst), (1, Some(1), 4.0));
    let mut nan = want;
    nan[0] = f32::NAN;
    let nan = check(&nan, &want, &scale, 1e9);
    assert_eq!((nan.bad, nan.first_bad), (1, Some(0)));
    assert!(nan.worst.is_infinite());
    let zero = check(&[0.5], &[0.0], &[0.0], 1e9);
    assert_eq!(zero.bad, 1, "where every term is zero only zero passes");
}

#[test]
fn your_kernels_pass_the_check_and_a_wrong_answer_does_not() {
    // SAXPY.
    let s = saxpy_case(3000, 1.5, 11);
    let mut dev = Device::new();
    let (x, y) = (dev.upload(s.array("x")), dev.upload(s.array("y")));
    saxpy(&mut dev, 3000, 1.5, x, y, 256).expect("saxpy");
    let got = dev.download(y);
    assert!(check(&got, s.array("want"), s.array("scale"), 2.0).passed());
    // The products.
    let n = 48;
    let m = matmul_case(n, 12);
    let tol: f64 = m.param("tol").parse().expect("a number");
    assert_eq!(tol, 50.0);
    let (a, b, c) = (
        dev.upload(m.array("a")),
        dev.upload(m.array("b")),
        dev.alloc(n * n),
    );
    matmul_naive(&mut dev, n, a, b, c).expect("naive");
    let naive = check(&dev.download(c), m.array("want"), m.array("scale"), tol);
    assert!(naive.passed(), "{naive:?}");
    matmul_tiled(&mut dev, n, 16, a, b, c).expect("tiled");
    assert!(check(&dev.download(c), m.array("want"), m.array("scale"), tol).passed());
    // A product with A's rows read one row off fails.
    let (ma, mb) = (m.array("a"), m.array("b"));
    let mut off = vec![0.0_f32; n * n];
    for row in 0..n {
        for col in 0..n {
            off[row * n + col] = (0..n)
                .map(|k| ma[((row + 1) % n) * n + k] * mb[k * n + col])
                .sum();
        }
    }
    assert!(check(&off, m.array("want"), m.array("scale"), tol).bad > n * n / 2);
    // TF32 keeps 10 of float32's 23 stored mantissa bits: a product of
    // inputs cut to TF32, even summed exactly, is far outside the bound.
    let cut = |v: &[f32]| {
        v.iter()
            .map(|x| f32::from_bits(x.to_bits() & 0xffff_e000))
            .collect::<Vec<_>>()
    };
    let (ta, tb) = (cut(ma), cut(mb));
    let mut tf32 = vec![0.0_f32; n * n];
    for row in 0..n {
        for col in 0..n {
            let exact: f64 = (0..n)
                .map(|k| f64::from(ta[row * n + k]) * f64::from(tb[k * n + col]))
                .sum();
            tf32[row * n + col] = exact as f32;
        }
    }
    let t = check(&tf32, m.array("want"), m.array("scale"), tol);
    assert!(t.bad > n * n / 2 && t.worst > 20.0 * tol, "{t:?}");
    // The convolutions, against the case's zero border.
    let (w, h, r) = (40, 30, 2);
    let cv = conv_case(w, h, r, 13);
    assert_eq!(cv.param("tol"), "27");
    let input = dev.upload(cv.array("input"));
    let filter = dev.upload(cv.array("filter"));
    let output = dev.alloc(w * h);
    let direct = Conv2d {
        width: w,
        height: h,
        radius: r,
        border: Border::Zero,
        input,
        filter,
        output,
    };
    conv2d(&mut dev, direct).expect("direct");
    assert!(
        check(
            &dev.download(output),
            cv.array("want"),
            cv.array("scale"),
            27.0
        )
        .passed()
    );
    let tiled = Conv2dTiled {
        width: w,
        height: h,
        radius: r,
        border: Border::Zero,
        tile: 16,
        input,
        filter,
        output,
    };
    conv2d_tiled(&mut dev, tiled).expect("tiled");
    let got = dev.download(output);
    assert!(check(&got, cv.array("want"), cv.array("scale"), 27.0).passed());
    // The clamped border is another answer at the edges only.
    conv2d(
        &mut dev,
        Conv2d {
            border: Border::Clamp,
            ..direct
        },
    )
    .expect("clamped");
    let clamped = check(
        &dev.download(output),
        cv.array("want"),
        cv.array("scale"),
        27.0,
    );
    let edge = 2 * r * (w + h) - 4 * r * r;
    assert!(clamped.bad > edge / 2 && clamped.bad <= edge, "{clamped:?}");
}

#[test]
fn the_program_writes_the_three_cases() {
    let dir = fresh_dir("program");
    let out = Command::new(env!("CARGO_BIN_EXE_cuda-kernels"))
        .args(["data", "--out"])
        .arg(&dir)
        .args([
            "--saxpy", "1000", "--matmul", "16", "--conv", "20,10,1", "--seed", "5",
        ])
        .output()
        .expect("the program runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("/saxpy: kernel saxpy, n 1000, a 1.5, tol 2, seed 5; 4 arrays, 16064 bytes"),
        "{text}"
    );
    assert!(
        text.contains("/matmul: kernel matmul, n 16, tol 18, seed 5; 4 arrays, 4160 bytes"),
        "{text}"
    );
    assert!(
        text.contains("/conv2d: kernel conv2d, width 20, height 10, radius 1, border zero, tol 11, seed 5; 4 arrays, 2500 bytes"),
        "{text}"
    );
    let (rows, cols, want) = read_array(&dir.join("matmul/want.f32")).expect("reads");
    assert_eq!((rows, cols), (16, 16));
    assert_eq!(bits(&want), bits(matmul_case(16, 5).array("want")));
}
