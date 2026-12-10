//! Lesson 5: vectorisation: what the compiler does and what stops it.
//!
//! Its figures: a register cut into lanes over an array with its
//! remainder, the dependences between a loop's iterations with the verdict
//! they force, a branch done as a mask and a select on four lanes, and a
//! timeline of adds on several accumulators.
//!
//! Every line of assembly and every compiler message here was read from
//! rustc 1.99.1 or gcc 15.2 on an AArch64 Linux server (a Neoverse N1:
//! NEON, no SVE). What is said about x86 comes from documentation and from
//! `rustc --print cfg` for the x86 targets; no x86 code was compiled.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![simd()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "simd-lanes" => Box::new(Lanes::new(spec)),
        "simd-blockers" => Box::new(Blockers::new(spec)),
        "simd-mask" => Box::new(Mask::new(spec)),
        "simd-accum" => Box::new(Accum::new(spec)),
        _ => return None,
    })
}

/// The lanes of a register of `register` bits holding elements of
/// `element` bits.
const fn lanes(register: usize, element: usize) -> usize {
    register / element
}

/// The vector iterations a loop over `n` elements makes at `lanes` lanes,
/// and the elements left for the scalar remainder loop.
const fn split(n: usize, lanes: usize) -> (usize, usize) {
    (n / lanes, n % lanes)
}

/// The adds a cycle a loop reaches, as a fraction: `k` accumulators whose
/// add takes `latency` cycles, on a core that starts at most `ports` adds
/// a cycle. It is the smaller of k ÷ latency and ports.
const fn adds_a_cycle(k: usize, latency: usize, ports: usize) -> (usize, usize) {
    if k >= latency * ports {
        (ports, 1)
    } else {
        (k, latency)
    }
}

/// Cycles for each element, when every add handles `lanes` elements.
fn cycles_an_element(k: usize, latency: usize, ports: usize, lanes: usize) -> f64 {
    let (adds, cycles) = adds_a_cycle(k, latency, ports);
    cycles as f64 / (adds * lanes) as f64
}

/// Amdahl's law: the whole job's gain when `fraction` of its time becomes
/// `gain` times faster.
fn amdahl(fraction: f64, gain: f64) -> f64 {
    1.0 / ((1.0 - fraction) + fraction / gain)
}

fn simd() -> Lesson {
    Lesson::new(
        "performance",
        "simd",
        "Vectorisation: what the compiler does and what stops it",
        24,
    )
    .summary("Read from the assembly whether a loop was vectorised, name what stopped it and repair it, and predict its speed from lanes, latency and accumulators.")
    .text(
        "
In *Many at once* you met SIMD: one instruction, several lanes, and lanes = register bits ÷ element bits. You also met the promise that goes with it: write a simple loop and the compiler **vectorises** it for you. This lesson is about when that promise holds. You will read the compiler's output to see whether a loop was vectorised, name what stopped it when it was not, repair it, and predict how fast the result can run.

First the registers you will meet:

- **NEON** (Arm's own name is Advanced SIMD): 32 registers of **128 bits**, `v0` to `v31`. This lesson's ARM server, a Neoverse N1, has it, and so does every Apple silicon Mac. For ordinary code neither has anything wider.
- **SSE2**: 128 bits, the `xmm` registers. Every 64-bit x86 processor has it.
- **AVX2**: 256 bits, `ymm`. Most x86 laptops and servers since about 2015.
- **AVX-512**: 512 bits, `zmm`. Intel's server processors since 2017, AMD's since Zen 4.

On Snellius, the Dutch national supercomputer, both x86 kinds stand side by side: the older nodes (AMD Rome) stop at AVX2 and the newer ones (AMD Genoa) have AVX-512.

A vector loop takes `lanes` elements on every trip. When the length n is not a multiple of the lanes, the last n mod lanes elements are left over, and the compiler adds a second, scalar loop for them: the **remainder loop**.
",
    )
    .figure(
        fig("simd-lanes"),
        "A register cut into lanes, and an array cut into the groups that one vector iteration takes. Change the register, the element type and the length, and watch what is left over.",
    )
    .goal(
        "tail",
        "The array has 100 elements. Leave it at 100, and choose a register and an element type so that the vector loop runs exactly 6 times and 4 elements are left for the remainder loop.",
        fig("simd-lanes"),
        "n=100&iters=6&rest=4",
        "Six trips and 4 left over means 100 = 6 × lanes + 4, so there are 16 lanes. Sixteen lanes are 512 ÷ 32, 256 ÷ 16 or 128 ÷ 8: `f32` in AVX-512, `i16` in AVX2 and bytes in NEON all give this picture. The remainder is never more than lanes − 1 elements, which is nothing for a long array and everything for a short one: at 64 lanes of bytes, a string of 40 bytes is all remainder and no vector work is done at all.",
    )
    .hint("100 = 6 × lanes + 4. Which lane count is that, and which register and element type give it?")
    .number(
        "rest",
        "A loop goes over 1 000 bytes (`u8`) with AVX-512. How many bytes are left for the scalar remainder loop?",
        split(1000, lanes(512, 8)).1 as f64,
        "bytes",
        "A 512-bit register holds 512 ÷ 8 = 64 bytes. 1 000 = 15 × 64 + 40: fifteen vector iterations cover 960 bytes and 40 are left. Those 40 take 40 trips of the scalar loop, more than twice the 15 trips that did the other 960. (AVX-512 and Arm's SVE can also switch off part of a vector with a mask and do the tail in one more vector iteration; NEON cannot.)",
    )
    .hint("First the lanes: 512 ÷ 8. Then divide 1 000 by that and keep what is left.")
    .text(
        "
You do not have to guess whether a loop was vectorised: ask for the assembly. Put this in a file `sums.rs` (the attribute keeps the function's name as its label in the output):

```rust
#[unsafe(no_mangle)]
pub fn sum_i32(v: &[i32]) -> i32 {
    let mut sum = 0;
    for &x in v {
        sum += x;
    }
    sum
}
```

```bash
rustc -O --crate-type lib --emit asm sums.rs
```

That writes `sums.s`. On this lesson's ARM server, rustc 1.99 makes this the hot loop of `sum_i32`:

```
.LBB1_7:
    ldp   q4, q5, [x8, #-32]      // load two registers: 8 values
    subs  x14, x14, #16           // 16 fewer to go
    ldp   q6, q7, [x8], #64       // 8 more, and move on 64 bytes
    add   v0.4s, v4.4s, v0.4s     // four adds in one instruction
    add   v1.4s, v5.4s, v1.4s
    add   v2.4s, v6.4s, v2.4s
    add   v3.4s, v7.4s, v3.4s
    b.ne  .LBB1_7
```

How to read it:

- `v0.4s` is register `v0` seen as **4** lanes of 32 bits. The letter gives the lane's width: `b` is 8 bits, `h` 16, `s` 32 and `d` 64. So `v0.16b` is sixteen bytes and `v0.2d` is two 64-bit lanes, two `f64` or two `i64`.
- `q4` is the same kind of register named as one 128-bit quantity, which is how loads and stores move it.
- A name such as `s0`, `d0` or `w8` is a single value. An `add w8, w10, w8` is scalar.

The compiler did more than vectorise: it keeps **four** running sums, `v0` to `v3`, sixteen partial sums in all, and takes 16 elements a trip. After the loop it adds the four registers together and then the four lanes across (`addv s0, v0.4s`). Then come two smaller loops: one that takes 4 elements at a time, and the scalar remainder loop, `add w8, w10, w8`, for the last 0 to 3. Why four registers and not one is the last part of this lesson.

Sixteen partial sums give the same total as adding in order only because integer addition is **associative**: (a + b) + c = a + (b + c), also when it wraps round.
",
    )
    .choice(
        "fsum",
        "Change `i32` to `f32` in that function, and `0` to `0.0`, and compile again. What do you expect in the hot loop?",
        &[
            "The same loop with `fadd v0.4s, …`: four float adds in one instruction.",
            "A scalar loop, `fadd s0, s0, s1`: one add for each element, each waiting for the one before.",
            "A scalar loop, because NEON can add integers but not floats.",
            "A vector loop, but only when compiled with `-C target-cpu=native`.",
        ],
        1,
        "The loop stays scalar. The four-lane float add exists (it is `fadd v0.4s, v0.4s, v1.4s`, and you are about to see it), so the instruction set is not the reason, and no flag about the processor changes it. The reason is arithmetic: every float add rounds, so floating-point addition is **not associative**, and sixteen partial sums would add the numbers in another order. Take `[1.0e8, 1.0, -1.0e8, 1.0]` as `f32`. Near 10⁸ neighbouring `f32` values are 8 apart, so 10⁸ + 1 rounds back to 10⁸. In order: ((10⁸ + 1) − 10⁸) + 1 = 1. In four lanes, joined as (lane 0 + lane 1) + (lane 2 + lane 3): (10⁸ + 1) + (−10⁸ + 1) = 0. In two lanes, the even elements and the odd ones: (10⁸ − 10⁸) + (1 + 1) = 2, which is the exact answer. Three orders, three results; a Rust program prints exactly `1`, `0` and `2` for them. The source says \"in order\", and a compiler may make a program faster but never change what it computes.",
    )
    .hint("Sixteen partial sums add the numbers in a different order. For which kind of number can the order change the result?")
    .text(
        "
Here is what rustc makes of the `f32` sum:

```
.LBB0_3:
    ldp   s1, s2, [x12, #-8]
    subs  x13, x13, #4
    fadd  s0, s0, s1
    fadd  s0, s0, s2
    ldp   s1, s2, [x12], #16
    fadd  s0, s0, s1
    fadd  s0, s0, s2
    b.ne  .LBB0_3
```

Four elements a trip and still scalar: `s0` is one `f32`, and every `fadd` takes the `s0` that the one before it made. C has the same rule. For this loop `gcc -O3 -fopt-info-vec-missed` reports `missed: couldn't vectorize loop`, and gcc vectorises it once `-ffast-math` gives the rule up for the whole program. How large the difference between two orders can get, and which order is the more accurate, is the subject of *Floating-point error and when it grows* later in this course.

Rust has no fast-math switch. You give permission in the code, in one of two ways.

**Say the grouping yourself.** Keep one accumulator for each lane and feed them from chunks of the slice:

```rust
#[unsafe(no_mangle)]
pub fn sum_lanes(v: &[f32]) -> f32 {
    let mut acc = [0.0f32; 4];
    let chunks = v.chunks_exact(4);
    let rest = chunks.remainder();
    for c in chunks {
        for i in 0..4 {
            acc[i] += c[i];
        }
    }
    let mut sum = (acc[0] + acc[1]) + (acc[2] + acc[3]);
    for &x in rest {
        sum += x;
    }
    sum
}
```

Now the order is yours: element i goes to accumulator i mod 4, and nothing has to be regrouped. `chunks_exact(4)` hands out slices whose length the compiler knows, so `c[i]` needs no bounds check, and the four adds of the inner loop become one instruction:

```
.LBB2_3:
    ldp   q1, q2, [x13, #-16]
    subs  x14, x14, #2
    add   x13, x13, #32
    fadd  v0.4s, v0.4s, v1.4s
    fadd  v0.4s, v0.4s, v2.4s
    b.ne  .LBB2_3
```

The remainder loop is the one you wrote. The result is the same on every machine, and it is not the result of the plain loop.

**Allow regrouping, add by add.** On rustc 1.99, `f32` and `f64` have the methods `algebraic_add`, `algebraic_mul` and their relatives. They stand for `+` and `*`, and allow the compiler to treat this one operation as arithmetic on real numbers: to regroup and combine it with others, to multiply by a reciprocal in place of a division, and to ignore the sign of zero:

```rust
sum = sum.algebraic_add(x);
```

With that one change the plain loop compiles to four `fadd` on `.4s` registers a trip, the shape of the integer sum. The price is that the result is no longer pinned down. The documentation promises only some valid float: the rounding may differ between compiler versions, flags and machines, and even between two calls in one run.

What still needs a nightly compiler is `std::simd`, vectors as ordinary Rust types such as `f32x4`. On stable, `use std::simd::f32x4;` is refused:

```
error[E0658]: use of unstable library feature `portable_simd`
```
",
    )
    .task(
        "
On your Mac or on the server, put `sum_i32`, `sum_f32` (the same function with `f32` and `0.0`) and `sum_lanes` into `sums.rs`, and look for yourself:

```bash
rustc -O --crate-type lib --emit asm sums.rs
```

```bash
grep -n 'fadd' sums.s
```

A line with `s0, s0, s1` is one add; a line with `.4s` is four at once. Find the labels `sum_f32:` and `sum_lanes:` in the file (on macOS they carry a leading underscore, `_sum_f32:`) and check which kind of `fadd` sits in the loop of each. The labels inside the functions and the amount of unrolling may differ from what is printed in this lesson. The register names tell you what you need.
",
    )
    .figure(
        fig("simd-blockers"),
        "Sixteen iterations of a loop. An arrow from one iteration to another means the second needs something the first produced. The boxes underneath are the iterations that one vector instruction would do together. Try each loop body, and for the fourth one move the distance d.",
    )
    .goal(
        "dist8",
        "The loop is `a[i] = a[i − d] + b[i]`. Set 8 lanes, and find the smallest distance d at which the loop may be vectorised.",
        fig("simd-blockers").set("body", "carry"),
        "body=carry&lanes=8&d=8",
        "With 8 lanes, one instruction loads `a[i − d]` for eight neighbouring iterations and only afterwards stores their eight results. That is right only if none of the eight needs a result of the same instruction: every arrow must start in an earlier box, which takes d ≥ 8. At d = 7 the last lane would read what the first lane has not stored yet. The rule is d ≥ lanes, so a prefix sum, `a[i] += a[i − 1]` with d = 1, cannot be vectorised as written at any width. The rule says what is allowed; whether the compiler then does it is its own choice. On this server rustc used 2 lanes for d = 2 (`fadd v0.2s, v0.2s, v1.2s`) and 4 lanes for d = 4 and for d = 8 (NEON has no more for `f32`), and stayed scalar for d = 3, where 2 lanes would have been correct.",
    )
    .hint("An arrow that starts and ends inside one box is the problem. How long must the arrows be so that none fits inside a box of 8?")
    .text(
        "
A dependence between iterations is one blocker. Here are the others, each from a compile on this server.

**An exit in the middle.** A vector iteration is all or nothing, so a loop that may leave at any element is hard to regroup. A bounds check is such an exit: `out[i] = a[i] * b[n - 1 - i]` may panic at any i. For that loop rustc kept three checks and one multiplication for each element:

```
.LBB14_2:
    cmp   x1, x8
    b.eq  .LBB14_7                // i reached a.len(): panic
    cmp   x9, x3
    b.hs  .LBB14_9                // the index into b: panic
    cmp   x5, x8
    b.eq  .LBB14_8                // i reached out.len(): panic
    ldr   s0, [x0, x8, lsl #2]
    ldr   s1, [x10], #-4
    add   x11, x8, #1
    fmul  s0, s0, s1
```

The fix is to let iterators carry the proof that no index is out of range:

```rust
for ((o, x), y) in out.iter_mut().zip(a).zip(b.iter().rev()) {
    *o = x * y;
}
```

`zip` stops at the shorter side, so nothing can panic, and the loop becomes `fmul v0.4s, v2.4s, v0.4s` with a `rev64` to turn each vector round. Slicing first does the same for a loop you want to keep indexed: `let a = &a[..n];` checks once, before the loop. For the plain `out[i] = a[i] + b[i]` rustc 1.99 manages by itself: it works out how many iterations are surely safe, vectorises those, and keeps the checks in the remainder loop, at 61 instructions where the `zip` version has 38.

A `return` or `break` that depends on the data is the same blocker: `v.iter().any(|x| x.is_nan())` compiles to a compare and a branch for each element. If you do not need to stop early, do not: `v.iter().fold(false, |found, x| found | x.is_nan())` looks at every element and vectorises.

**Possible aliasing.** If `out` might overlap `a`, storing `out[i]` could change an `a` that a later iteration reads: a dependence again. In C any two pointers to the same type may overlap. For `void add(float *out, const float *a, const float *b, size_t n)` gcc says `loop versioned for vectorization because of possible aliasing`: it emits a vector loop, a scalar loop, and a test of the addresses that picks one of them each time the function runs. Declaring the pointers `restrict` is your promise that they do not overlap, and the test goes away. In Rust the promise is in the types: a `&mut [f32]` cannot overlap any other reference, by the rule of the ownership lesson, so the test is never needed.

**A call the compiler cannot see into.** `*x = x.sqrt()` vectorises, because NEON has a square root, `fsqrt v0.4s, v0.4s`. `*x = x.exp()` does not: there is no such instruction, so every element is a call, `bl expf`, into the C library. A function of your own is no obstacle as long as it is inlined, which a call through `dyn` never is. Libraries such as NumPy and PyTorch carry vector versions of `exp` and `log` that they wrote themselves, for exactly this reason.

**An index that comes from memory.** `out[i] = table[idx[i]]` is a **gather**: the addresses are data. NEON has no instruction for it, so the loop stays scalar here; AVX2 and AVX-512 have one (`vgatherdps`), though it gains less than a plain vector load. The opposite direction, `hist[k[i]] += 1`, is a **scatter**, and worse: two iterations may hit the same bin, a dependence that only the data knows about.

The naive matrix product of the loop-order lesson meets two of these at once. In `ijk` order the inner loop is a float dot product that walks down a column of `b`: a reduction over a strided access, and it stays scalar. In `ikj` order the inner loop is `c[i*n + j] += aik * b[k*n + j]`, no reduction and unit stride, and it compiles to `fmul` and `fadd` on `.4s` registers.
",
    )
    .multi(
        "stops",
        "Each of these was compiled with `rustc -O` on the ARM server. Tick every one whose hot loop came out as vector instructions.",
        &[
            "`for (o, x) in out.iter_mut().zip(a) { *o = x.sqrt(); }`",
            "`for x in v.iter_mut() { *x = x.exp(); }`",
            "`v.iter().any(|x| x.is_nan())`",
            "`for &k in keys { hist[k as usize] += 1; }`",
            "`for x in v.iter_mut() { *x = if *x > 0.0 { *x } else { 0.0 }; }`",
        ],
        &[0, 4],
        "The first became `fsqrt v0.4s, v0.4s`: independent iterations, no possible panic, and an instruction that exists. The second calls `expf` once for each element. The third leaves at the first NaN, an exit that depends on the data. The fourth loads, increments and stores one bin at a time, because two keys in one vector might be equal. The last one has an `if` in it and still vectorised, as `fcmgt` followed by `and`. Both of its outcomes are plain values, and the next step shows what the compiler does with that.",
    )
    .hint("For each loop ask: can an iteration need something from another one, can the loop leave early, and is there an instruction for the work?")
    .text(
        "
Lanes cannot branch: one instruction does the same thing to all of them. So the compiler removes the branch. It computes **both** outcomes for every lane and then picks, lane by lane, with a **mask**.

A vector compare makes the mask: a lane becomes all ones (`0xFFFFFFFF`) where the condition holds and all zeros where it does not. Bitwise instructions then do the picking. For ReLU, `if x > 0.0 { x } else { 0.0 }`, an AND is enough:

```
    fcmgt v2.4s, v0.4s, #0.0      // the mask: x > 0, lane by lane
    and   v0.16b, v2.16b, v0.16b  // x where the mask is ones, 0 elsewhere
```

When the other side is not zero, as in a leaky ReLU, `if x > 0.0 { x } else { 0.01 * x }`, both sides are computed and a **select** merges them:

```
    fcmgt v3.4s, v1.4s, #0.0      // the mask
    fmul  v4.4s, v1.4s, v0.4s     // 0.01 * x for every lane, wanted or not
    bif   v1.16b, v4.16b, v3.16b  // where the mask is zeros, take the product
```

`bif` is \"bitwise insert if false\". Counting uses the mask as a number: all ones is −1 as an integer, so `if x > t { count += 1 }` becomes `cmgt` followed by `sub v1.4s, v1.4s, v5.4s`, and subtracting −1 adds one.

NumPy's `x[x > t]` and a data-frame engine's `WHERE x > t` work the same way one level up: first a mask for the whole column, then the selection.

Two things follow. The time no longer depends on the data: there is no branch for the predictor of the pipeline lesson to get wrong, which makes masked code the fast way through unpredictable values. And both sides are always computed, so the side that is not taken must be harmless to compute. A side that **stores** is not: `if *x < 0.0 { *x = 0.0; }` asks for a store that happens in some lanes only, which NEON does not have, and on this server the loop stayed scalar, a compare and a branch for each element. Written as a value that is stored every time, `*x = if *x < 0.0 { 0.0 } else { *x };`, it computes the same and vectorises (`fcmlt`, then `bic`). AVX-512 and SVE have stores that take a mask, and registers that hold nothing but masks (`k0` to `k7` on x86, of which `k1` to `k7` can mask an instruction).
",
    )
    .figure(
        fig("simd-mask"),
        "Four lanes of a loop with `if x > t` in it. Press a value to change it, move t, and choose what the loop does with the lanes that pass. Read the mask row first.",
    )
    .goal(
        "mask",
        "Set t to 2. Then make the comparison produce the mask `FFFFFFFF 00000000 00000000 FFFFFFFF`: lanes 0 and 3 pass, lanes 1 and 2 do not.",
        fig("simd-mask"),
        "t=2&mask=1001",
        "The compare asks every lane the same question, x > 2, and answers with all ones or all zeros; 32 one-bits are `0xFFFFFFFF`. A value equal to t does not pass, because the comparison is strict: the 2 that lane 0 starts with fails once t is 2. Nothing after the compare looks at the values to decide what to do. The AND, the select and the subtraction do the same work whatever the mask holds, and only their results differ.",
    )
    .hint("A lane passes when its value is greater than t, not equal to it. Press a value to step it through −6, −3, 0, 2, 5 and 9.")
    .text(
        "
**What you would see on x86.** No x86 code was compiled for this lesson, because this server has no x86 toolchain; what follows is from Intel's and the compilers' documentation, and Compiler Explorer (godbolt.org) will show it to you for any loop. The registers are `xmm` (128 bits), `ymm` (256) and `zmm` (512). The ending of an instruction tells vector from scalar: `vaddps ymm0, ymm0, ymm1` adds **p**acked **s**ingles, eight `f32`, and `vaddss xmm0, xmm0, xmm1` adds one **s**calar **s**ingle. Scalar float code uses the `xmm` registers too, so an `xmm` in a listing proves nothing: read the ending, `ps` and `pd` for packed, `ss` and `sd` for scalar.

**Which instructions the compiler may use.** A compiler emits only what every processor of its target is sure to have, the **baseline**. `rustc --print cfg` lists it. For `aarch64-unknown-linux-gnu` the list has `target_feature=\"neon\"`, so a plain build already uses all of NEON. For `x86_64-unknown-linux-gnu` it has `sse` and `sse2` and no AVX: a plain x86 build never uses a `ymm` register, however new the machine. You widen it with a flag, for the machine you are on or for named features:

```bash
rustc -O -C target-cpu=native --crate-type lib --emit asm sums.rs
```

```bash
rustc -O -C target-feature=+avx2,+fma --crate-type lib --emit asm sums.rs
```

`native` means the processor you are compiling on; `rustc --print target-cpus` says which one it found (here: `currently neoverse-n1`). The second command is for an x86 machine.

The catch: a binary built for more than the baseline dies with an illegal-instruction signal, SIGILL, on a processor that lacks the instructions. A wheel from PyPI must run on every x86 machine, so it cannot be built that way. Instead NumPy, PyTorch and the BLAS libraries under them compile their hot loops several times, once for each instruction set, and choose **at run time**: at start-up the library asks the processor what it has and points each function at the best version. (`numpy.show_runtime()` prints what it found.) That is why one wheel is fast on a laptop with AVX2 and faster on a server with AVX-512.

Rust gives you the same tool:

```rust
use std::arch::is_aarch64_feature_detected;

#[target_feature(enable = \"dotprod\")]
fn dot_dotprod(a: &[i8], b: &[i8]) -> i32 {
    dot_body(a, b)
}

pub fn dot(a: &[i8], b: &[i8]) -> i32 {
    if is_aarch64_feature_detected!(\"dotprod\") {
        // SAFETY: the check above found the instructions on this processor.
        unsafe { dot_dotprod(a, b) }
    } else {
        dot_body(a, b)
    }
}
```

`#[target_feature(enable = …)]` compiles that one function for more than the baseline. `dot_body` is the ordinary loop, marked `#[inline(always)]`, so it is inlined into `dot_dotprod` and vectorised there with the wider set. Calling such a function is `unsafe`, because only you can know that the check was made. On x86 the macro is `is_x86_feature_detected!(\"avx2\")`.
",
    )
    .text(
        "
**Beyond lanes: the chain.** Look again at the scalar float sum: `fadd s0, s0, s1`, then `fadd s0, s0, s2`. Each add needs the result of the one before. An out-of-order core, as the pipeline lesson showed, starts several instructions every cycle, but it cannot start an add before its input exists. If an add takes L cycles from input to result, its **latency**, a chain of adds runs at one add every L cycles however wide the core is. The loop is bound by its **dependency chain** and not by the number of its instructions.

Typical latencies of a float add, from the makers' tables: about 2 cycles on this server's Neoverse N1, about 3 on the large cores of an Apple M1, about 4 on Intel cores of the Skylake family. A vector add takes as long as a scalar one.

The way out is more chains. With k accumulators there are k chains that do not wait for each other, and the core overlaps them: k adds every L cycles. That holds until the core runs out of adders. If it can start at most P float adds a cycle (about two on the N1 and on Skylake, four on an M1's large core), then

adds a cycle = the smaller of k ÷ L and P

Each add is a whole register, so elements a cycle = lanes × adds a cycle, and the fewest accumulators that reach the limit are L × P. This is what the four registers `v0` to `v3` of the integer sum were for, and why a hand-written dot product in a BLAS library keeps several accumulator registers and not one.

It is the same reordering as before, so for floats the compiler will not do it unasked: `sum_lanes` has one register, hence one chain. An `acc` of 16 values gives four registers and four chains.

A dot product puts a multiply into every step: `sum += a[i] * b[i]`. A **fused multiply-add** (FMA) computes a × b + c in one instruction: `fmla v0.4s, v1.4s, v2.4s` on NEON, `vfmadd231ps` on x86. It rounds once where a multiply and an add round twice, so its result can differ, and Rust uses it only when you ask, with `x.mul_add(y, acc)`. Plain `*y += a * x` compiled here to `fmul` then `fadd`, and with `mul_add` to one `fmla`. (gcc decides differently for C: it fused the same loop without being asked.) One warning: in an x86 build without `+fma` there is no instruction for `mul_add` to become, and it turns into a slow library call.
",
    )
    .figure(
        fig("simd-accum"),
        "A timeline of adds, one row for each accumulator. An add fills its row for as many cycles as its latency, and the next add of that row has to wait for it. Add accumulators and watch the adds a cycle; then change the latency and the number of adds the core can start.",
    )
    .goal(
        "limit",
        "This core's add has a latency of 4 cycles, and the core can start 2 adds a cycle (an Intel core of the Skylake family). Leave those two as they are, and bring the loop to the core's limit with the fewest accumulators.",
        fig("simd-accum").set("lat", 4).set("ports", 2),
        "lat=4&ports=2&full=1&spare=0",
        "One accumulator gives one add every 4 cycles: 0.25 adds a cycle on a core that could do 2, an eighth of what it can. Every further accumulator adds 0.25, until 8 ÷ 4 = 2, the limit. A ninth changes nothing: its adds queue for an adder. L × P = 4 × 2 = 8 is the well-known count for a dot product on those processors. On this server's N1 the same sum is 2 × 2 = 4. One run of a float sum here, over 4 096 values that stay in the L1 cache, took 0.68 ns an element with 1 accumulator, 0.17 with 4 (one register), 0.086 with 8 (two registers) and 0.059 with 16 and with 32. The server is shared, so take the shape and not the digits: four times from the lanes, twice from the second chain, and then the gain fades at four chains, where L × P says it must. Your Mac will give other numbers and a later plateau.",
    )
    .hint("Each accumulator adds 1 ÷ L adds a cycle. How many does it take to make P?")
    .number(
        "cpe",
        "A float add has a latency of 4 cycles. A sum over `f32` uses 2 accumulators, each a NEON register of 4 lanes, and the core could start more adds than that. How many cycles does the loop take for each element?",
        cycles_an_element(2, 4, 4, 4),
        "cycles",
        "Two chains at one add every 4 cycles are 2 ÷ 4 = 0.5 adds a cycle. Each add handles 4 elements, so the loop does 2 elements a cycle: 0.5 cycles for each. The scalar loop with one accumulator needs 4 cycles an element, eight times as many: a factor of 4 from the lanes and a factor of 2 from the second chain.",
    )
    .hint("First the adds a cycle, k ÷ L. Then the elements a cycle, with 4 in every add.")
    .number(
        "rate",
        "That loop takes 0.5 cycles for each element on a core that runs at 3 GHz, and its data is in the L1 cache. How many billion elements does it sum in a second?",
        3.0 / cycles_an_element(2, 4, 4, 4),
        "billion",
        "3 × 10⁹ cycles a second ÷ 0.5 cycles an element = 6 × 10⁹ elements a second. As `f32` that is 24 GB of data every second. On most servers one core gets something like 10 to 20 GB a second out of main memory, so for an array that does not fit in the caches this loop is no longer bound by its adds at all: memory is the limit, and more lanes or more accumulators buy nothing. Telling which of the two limits a loop is at is the next lesson.",
    )
    .hint("Elements a second = cycles a second ÷ cycles an element.")
    .text(
        "
**What to expect.** The lanes are the ceiling: 4 for `f32` on NEON, 8 on AVX2, 16 on AVX-512. You get less when the vector loop is only part of the run time, when the arrays are short and the remainder counts, and above all when the loop was waiting for memory and not for arithmetic. You can get more than the lanes when vectorising also breaks a dependency chain, as it did for the float sum.

**Narrower elements, more lanes.** A model quantised to 8-bit integers has 16 lanes in a NEON register where `f32` has 4, and a quarter of the memory traffic. Its inner loop is a dot product of `i8` summed into an `i32`. Built for the baseline, rustc widens the bytes first: four multiplies (`smull`) and eight widening adds (`saddw`) for every 32 elements. Built with `-C target-cpu=native`, or inside the `dot_dotprod` function above, the same source becomes

```
    sdot  v1.4s, v4.16b, v2.16b
    sdot  v0.4s, v5.16b, v3.16b
```

`sdot` multiplies sixteen pairs of bytes and adds every four products into one 32-bit lane. Arm added it with neural-network inference in mind, x86 has VNNI for the same job, and for Apple silicon it is part of rustc's baseline.

**Writing the vectors yourself.** When no rewording of a loop gets the compiler there, `std::arch` has a function for each vector instruction, the **intrinsics**:

```rust
use std::arch::aarch64::{vaddq_f32, vaddvq_f32, vdupq_n_f32, vld1q_f32};

#[target_feature(enable = \"neon\")]
fn sum_neon(v: &[f32]) -> f32 {
    let chunks = v.chunks_exact(4);
    let rest = chunks.remainder();
    let mut acc = vdupq_n_f32(0.0);
    for c in chunks {
        // SAFETY: `c` is exactly four `f32` long, which is what the load reads.
        let x = unsafe { vld1q_f32(c.as_ptr()) };
        acc = vaddq_f32(acc, x);
    }
    vaddvq_f32(acc) + rest.iter().sum::<f32>()
}
```

The load takes a raw pointer, so it is `unsafe` in the sense of the unsafe lesson: you promise that the four values are there. The function must carry `#[target_feature]`, and calling it from ordinary code is `unsafe` as well, even for NEON. The code is tied to one instruction set: an x86 version is a second function with other names, such as `_mm256_add_ps`. So reach for intrinsics last, for the one loop that deserves them.

**Scalable vectors.** Arm's newer SVE does not fix the width of a register in the instruction set: a processor chooses anything from 128 to 2 048 bits, the program asks at run time, and a mask register covers the last partial vector, so there is no remainder loop. The A64FX of the Fugaku supercomputer has 512-bit SVE; this server has none, and `is_aarch64_feature_detected!(\"sve\")` is false here.
",
    )
    .about(
        "amdahl",
        "A job spends 70% of its time in one loop and 30% elsewhere. You vectorise the loop and it runs 8 times faster; the rest is untouched. How many times faster is the whole job?",
        amdahl(0.7, 8.0),
        0.05,
        "times",
        "This is Amdahl's law from *Many at once*. The new time is 0.3 + 0.7 ÷ 8 = 0.3875 of the old one, so the job is 1 ÷ 0.3875 ≈ 2.58 times faster. With lanes without end it could not pass 1 ÷ 0.3 ≈ 3.3. Eight lanes on 70% of the time buy 2.6 times: measure which fraction the loop is, with the tools of the profiling lesson, before you promise anyone the 8.",
    )
    .hint("The 30% stays as it is; the 70% shrinks to an eighth. Add the two parts, then divide 1 by the sum.")
    .text(
        "
**What you can do now**

- Work out the lanes, the vector iterations and the remainder for any register and element type.
- Tell from the assembly whether a loop was vectorised: `v0.4s` against `s0` on ARM, `ps` against `ss` on x86.
- Name what stopped it (a float reduction, a carried dependence with d < lanes, an exit in the middle, possible aliasing, a call, a gather or scatter, a branch that stores) and apply the fix that belongs to each.
- Say what a mask is, and how a compare and a select replace a branch.
- Choose between the baseline, `-C target-cpu=native` and run-time detection, and explain why wheels dispatch at run time.
- Predict cycles for each element from latency, accumulators and lanes, and elements a second from that and the clock.

Next: the roofline model, which tells you whether a loop is bound by its arithmetic or by memory.
",
    )
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_finite() {
        (value.round().max(0.0) as usize).clamp(min, max)
    } else {
        min
    }
}

/// The parameter `name` as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: usize, (min, max): (usize, usize)) -> usize {
    usize::try_from(spec.whole(name, i64::try_from(default).unwrap_or(0)))
        .unwrap_or(default)
        .clamp(min, max)
}

/// The place of the parameter `name` among `choices`, or `default`.
fn chosen(spec: &FigureSpec, name: &str, choices: &[usize], default: usize) -> usize {
    usize::try_from(spec.whole(name, -1))
        .ok()
        .and_then(|value| choices.iter().position(|c| *c == value))
        .unwrap_or(default)
}

/// A number as it is read: at most four decimals, no zeros at the end,
/// and a true minus sign.
fn short(value: f64) -> String {
    let mut text = format!("{value:.4}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    if text == "-0" {
        text = "0".to_owned();
    }
    text.replace('-', "−")
}

// Lanes: a register, an array and its remainder.

/// The registers: their bits and the instruction sets that have them.
const REGISTERS: [(usize, &str); 3] = [(128, "NEON, SSE"), (256, "AVX2"), (512, "AVX-512")];
/// The element types: their bits and what they are called.
const ELEMENTS: [(usize, &str); 4] = [(8, "i8"), (16, "i16"), (32, "f32"), (64, "f64")];
/// The longest array the figure draws.
const LONGEST: usize = 100;
/// Elements drawn in one row of the array.
const ROW: usize = 16;

/// A register cut into lanes, and an array cut into the groups that one
/// vector iteration takes, with what is left for the scalar loop.
#[derive(Clone, Debug)]
pub struct Lanes {
    /// Which of [`REGISTERS`].
    register: usize,
    /// Which of [`ELEMENTS`].
    element: usize,
    n: usize,
}

impl Lanes {
    /// `bits` is the register's width (128, 256 or 512), `elem` the
    /// element's (8, 16, 32 or 64), and `n` the length of the array.
    pub fn new(spec: &FigureSpec) -> Self {
        let registers = REGISTERS.map(|(bits, _)| bits);
        let elements = ELEMENTS.map(|(bits, _)| bits);
        Self {
            register: chosen(spec, "bits", &registers, 0),
            element: chosen(spec, "elem", &elements, 2),
            n: whole(spec, "n", LONGEST, (1, LONGEST)),
        }
    }

    fn bits(&self) -> usize {
        REGISTERS[self.register].0
    }

    fn element_bits(&self) -> usize {
        ELEMENTS[self.element].0
    }

    fn lanes(&self) -> usize {
        lanes(self.bits(), self.element_bits())
    }

    /// Trips of the vector loop.
    fn iterations(&self) -> usize {
        split(self.n, self.lanes()).0
    }

    /// Elements left for the scalar loop.
    fn rest(&self) -> usize {
        split(self.n, self.lanes()).1
    }

    /// Trips through either loop body.
    fn trips(&self) -> usize {
        self.iterations() + self.rest()
    }
}

impl Figure for Lanes {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (bits, element, lanes) = (self.bits(), self.element_bits(), self.lanes());
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "one {bits}-bit register ({}), cut into lanes of {element} bits",
                REGISTERS[self.register].1
            ),
        );
        let wide = 384.0 / lanes as f64;
        for lane in 0..lanes {
            let x = 8.0 + lane as f64 * wide;
            svg.rect((x + 0.5, 22.0, wide - 1.0, 24.0), 2.0, "lf-c1");
            if lanes <= 16 {
                svg.text((x + wide / 2.0, 38.0), "lf-mid lf-small", &lane.to_string());
            }
        }
        svg.text(
            (200.0, 64.0),
            "lf-mid lf-bold",
            &format!("lanes = {bits} ÷ {element} = {lanes}"),
        );
        svg.text(
            (8.0, 84.0),
            "lf-small lf-muted",
            &format!(
                "the array, {} of {}:",
                counted(self.n, "element", "elements"),
                ELEMENTS[self.element].1
            ),
        );
        let (iterations, rest) = (self.iterations(), self.rest());
        let vector = iterations * lanes;
        for i in 0..self.n {
            let x = 8.0 + (i % ROW) as f64 * 24.0;
            let y = 92.0 + (i / ROW) as f64 * 20.0;
            let (class, label) = if i < vector {
                let group = i / lanes;
                (
                    if group.is_multiple_of(2) {
                        "lf-c1"
                    } else {
                        "lf-c3"
                    },
                    i.is_multiple_of(lanes).then(|| (group + 1).to_string()),
                )
            } else {
                ("lf-fill-warn", Some("r".to_owned()))
            };
            svg.rect((x + 1.0, y, 22.0, 18.0), 3.0, class);
            if let Some(label) = label {
                svg.text((x + 12.0, y + 13.0), "lf-mid lf-small", &label);
            }
        }
        svg.text(
            (200.0, 252.0),
            "lf-mid lf-big",
            &format!("{} = {iterations} × {lanes} + {rest}", self.n),
        );
        let groups = counted(iterations, "vector iteration", "vector iterations");
        let line = if iterations == 0 {
            format!(
                "too short for one vector: all {} go one at a time (r)",
                self.n
            )
        } else if rest == 0 {
            format!("{groups} (numbered), and nothing is left over")
        } else {
            format!(
                "{groups} (numbered), then {} one at a time (r)",
                counted(rest, "element", "elements")
            )
        };
        svg.text((200.0, 272.0), "lf-mid lf-small", &line);
        svg.text(
            (200.0, 289.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} through a loop body; a scalar loop makes {}",
                counted(self.trips(), "trip", "trips"),
                self.n
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "reg",
                "Register",
                &["128: NEON", "256: AVX2", "512: AVX-512"],
                self.register,
            ),
            pick(
                "elem",
                "Element type",
                &ELEMENTS.map(|(_, name)| name),
                self.element,
            ),
            slider(
                "n",
                "Length of the array",
                (1.0, LONGEST as f64, 1.0),
                self.n as f64,
                counted(self.n, "element", "elements"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(register) = action.picked("reg") {
            self.register = register.min(REGISTERS.len() - 1);
        }
        if let Some(element) = action.picked("elem") {
            self.element = element.min(ELEMENTS.len() - 1);
        }
        if let Some(n) = action.set("n") {
            self.n = stop(n, 1, LONGEST);
        }
    }

    fn readout(&self) -> String {
        let (iterations, rest) = (self.iterations(), self.rest());
        format!(
            "A {}-bit register holds {} lanes of {} bits, so an array of {} takes {} and leaves {} for the scalar remainder loop: {} where a scalar loop makes {}.",
            self.bits(),
            self.lanes(),
            self.element_bits(),
            counted(self.n, "element", "elements"),
            counted(iterations, "vector iteration", "vector iterations"),
            if rest == 0 {
                "nothing".to_owned()
            } else {
                rest.to_string()
            },
            counted(self.trips(), "trip", "trips"),
            self.n
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            want.parse()
                == Ok(match key {
                    "lanes" => self.lanes(),
                    "iters" => self.iterations(),
                    "rest" => self.rest(),
                    "n" => self.n,
                    "bits" => self.bits(),
                    "elem" => self.element_bits(),
                    _ => return false,
                })
        })
    }
}

// Blockers: what one iteration needs from another.

/// A loop body the blockers figure can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    /// `out[i] = a[i] + b[i]`.
    Plain,
    /// `sum += a[i]` over integers.
    IntSum,
    /// `sum += a[i]` over floats.
    FloatSum,
    /// `a[i] = a[i − d] + b[i]`.
    Carried,
    /// `hist[k[i]] += 1`.
    Scatter,
    /// `if a[i].is_nan() { return true; }`.
    Exit,
}

/// The bodies: what a goal calls each, and its name on the control.
const BODIES: [(Body, &str, &str); 6] = [
    (Body::Plain, "plain", "a[i] + b[i]"),
    (Body::IntSum, "isum", "sum of i32"),
    (Body::FloatSum, "fsum", "sum of f32"),
    (Body::Carried, "carry", "a[i − d] + b[i]"),
    (Body::Scatter, "hist", "hist[k[i]] += 1"),
    (Body::Exit, "exit", "stop at a NaN"),
];
/// The keys `k[i]` of the sixteen iterations of the histogram loop.
const KEYS: [usize; 16] = [3, 1, 3, 0, 2, 1, 3, 2, 0, 1, 2, 3, 0, 3, 1, 2];
/// The lanes a vector may have in the blockers figure.
const WIDTHS: [usize; 3] = [2, 4, 8];
/// Iterations drawn.
const SHOWN: usize = 16;
/// The longest distance of the carried dependence.
const FARTHEST: usize = 12;

/// Whether a loop may be done `lanes` iterations at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// It may, at the lanes asked for.
    Yes,
    /// Not at the lanes asked for, but at this many.
    Fewer(usize),
    /// Only if the source allows its operations to be regrouped.
    Reorder,
    /// Not as it is written.
    No,
}

/// Sixteen iterations of a loop, the dependences between them, and the
/// verdict they force for a vector of some lanes.
#[derive(Clone, Debug)]
pub struct Blockers {
    /// Which of [`BODIES`].
    body: usize,
    /// The distance of the carried dependence.
    d: usize,
    /// Which of [`WIDTHS`].
    width: usize,
}

impl Blockers {
    /// `body` is one of plain, isum, fsum, carry, hist and exit; `d` the
    /// distance of `a[i − d]`; `lanes` 2, 4 or 8.
    pub fn new(spec: &FigureSpec) -> Self {
        let body = spec.text("body", "plain");
        Self {
            body: BODIES
                .iter()
                .position(|(_, key, _)| *key == body)
                .unwrap_or(0),
            d: whole(spec, "d", 1, (1, FARTHEST)),
            width: chosen(spec, "lanes", &WIDTHS, 1),
        }
    }

    fn body(&self) -> Body {
        BODIES[self.body].0
    }

    fn lanes(&self) -> usize {
        WIDTHS[self.width]
    }

    /// The statement inside the loop.
    fn code(&self) -> String {
        match self.body() {
            Body::Plain => "out[i] = a[i] + b[i];".to_owned(),
            Body::IntSum => "sum += a[i]; // sum: i32".to_owned(),
            Body::FloatSum => "sum += a[i]; // sum: f32".to_owned(),
            Body::Carried => format!("a[i] = a[i - {}] + b[i];", self.d),
            Body::Scatter => "hist[k[i]] += 1;".to_owned(),
            Body::Exit => "if a[i].is_nan() { return true; }".to_owned(),
        }
    }

    /// Which iteration each iteration needs something from: (from, to).
    fn edges(&self) -> Vec<(usize, usize)> {
        match self.body() {
            Body::Plain => Vec::new(),
            Body::IntSum | Body::FloatSum | Body::Exit => (1..SHOWN).map(|i| (i - 1, i)).collect(),
            Body::Carried => (self.d..SHOWN).map(|i| (i - self.d, i)).collect(),
            Body::Scatter => (0..SHOWN)
                .filter_map(|i| {
                    (0..i)
                        .rev()
                        .find(|j| KEYS[*j] == KEYS[i])
                        .map(|from| (from, i))
                })
                .collect(),
        }
    }

    /// Whether two iterations would be done by one vector instruction.
    fn together(&self, from: usize, to: usize) -> bool {
        from / self.lanes() == to / self.lanes()
    }

    /// The arrows that start and end inside one vector.
    fn clashes(&self) -> usize {
        self.edges()
            .iter()
            .filter(|(from, to)| self.together(*from, *to))
            .count()
    }

    /// The most lanes the carried dependence allows: the largest power of
    /// two that is not above its distance.
    fn most(&self) -> usize {
        1 << self.d.ilog2()
    }

    fn verdict(&self) -> Verdict {
        match self.body() {
            Body::Plain | Body::IntSum => Verdict::Yes,
            Body::FloatSum => Verdict::Reorder,
            Body::Carried if self.d >= self.lanes() => Verdict::Yes,
            Body::Carried if self.most() >= 2 => Verdict::Fewer(self.most()),
            Body::Carried | Body::Scatter | Body::Exit => Verdict::No,
        }
    }

    /// The verdict in a few words, and its reason in two short lines.
    fn told(&self) -> (String, [String; 2]) {
        let lanes = self.lanes();
        let headline = match self.verdict() {
            Verdict::Yes => format!("Vectorises with {lanes} lanes"),
            Verdict::Fewer(most) => format!("Not with {lanes} lanes: at most {most}"),
            Verdict::Reorder => "Needs your leave to regroup".to_owned(),
            Verdict::No => "Cannot be vectorised as written".to_owned(),
        };
        let reason = match (self.body(), self.verdict()) {
            (Body::Plain, _) => [
                "No iteration needs anything from another,".to_owned(),
                "so any group of them can be done at once.".to_owned(),
            ],
            (Body::IntSum, _) => [
                "Every add needs the sum before it, but integer adds may be".to_owned(),
                format!("regrouped: {lanes} partial sums give the same total."),
            ],
            (Body::FloatSum, _) => [
                "Every add needs the sum before it, and regrouping float adds".to_owned(),
                "changes the rounding: the source has to allow it.".to_owned(),
            ],
            (Body::Carried, Verdict::Yes) => [
                "Every arrow starts in an earlier box: a vector reads only".to_owned(),
                format!("what an earlier one has stored (d = {} ≥ {lanes}).", self.d),
            ],
            (Body::Carried, Verdict::Fewer(most)) => [
                "Some arrows start and end in one box: a lane would read what".to_owned(),
                format!(
                    "its own vector has not stored yet. d = {} allows {most} lanes.",
                    self.d
                ),
            ],
            (Body::Carried, _) => [
                "Each iteration reads what the one before it stored,".to_owned(),
                "so no two of them can share a vector.".to_owned(),
            ],
            (Body::Scatter, _) => [
                "Two iterations with the same key update the same bin, and".to_owned(),
                "the keys are known only when the program runs.".to_owned(),
            ],
            (Body::Exit, _) => [
                "Whether an iteration runs at all depends on every one before".to_owned(),
                "it: the loop may leave at any element.".to_owned(),
            ],
        };
        (headline, reason)
    }

    /// The loop as a sentence names it.
    fn name(&self) -> String {
        match self.body() {
            Body::Plain => "out[i] = a[i] + b[i]".to_owned(),
            Body::IntSum => "sum += a[i] over i32".to_owned(),
            Body::FloatSum => "sum += a[i] over f32".to_owned(),
            Body::Carried => format!("a[i] = a[i − {}] + b[i]", self.d),
            Body::Scatter => "hist[k[i]] += 1".to_owned(),
            Body::Exit => "that returns at the first NaN".to_owned(),
        }
    }

    /// How an arrow is drawn: by what it means for a vector.
    fn line(&self, from: usize, to: usize) -> &'static str {
        match self.body() {
            Body::IntSum => "lf-line lf-dash",
            Body::FloatSum => "lf-accent-line",
            Body::Exit => "lf-bad-line",
            Body::Carried if self.together(from, to) => "lf-bad-line",
            Body::Carried => "lf-good-line lf-thin",
            Body::Scatter if self.together(from, to) => "lf-bad-line",
            Body::Scatter | Body::Plain => "lf-line",
        }
    }
}

impl Figure for Blockers {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let middle = |i: usize| 19.0 + i as f64 * 24.0;
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-mono lf-small",
            &format!("for i in 0..n {{ {} }}", self.code()),
        );
        for (from, to) in self.edges() {
            let (x1, x2) = (middle(from) + 4.0, middle(to) - 4.0);
            let rise = 14.0 + 8.0 * (to - from) as f64;
            let class = self.line(from, to);
            svg.path(
                &format!(
                    "M{x1} 102 Q{} {} {x2} 102",
                    f64::midpoint(x1, x2),
                    102.0 - rise
                ),
                &format!("lf-none {class}"),
            );
            svg.arrow((x2, 101.0), (x2, 111.0), class);
        }
        for (i, key) in KEYS.iter().enumerate() {
            let x = 8.0 + i as f64 * 24.0;
            svg.rect((x, 112.0, 22.0, 24.0), 3.0, "lf-box");
            svg.text((x + 11.0, 128.0), "lf-mid lf-small", &i.to_string());
            if self.body() == Body::Scatter {
                svg.text(
                    (x + 11.0, 149.0),
                    "lf-mid lf-small lf-muted",
                    &key.to_string(),
                );
            }
        }
        let lanes = self.lanes();
        for group in 0..SHOWN / lanes {
            let x = 8.0 + (group * lanes) as f64 * 24.0;
            let wide = lanes as f64 * 24.0 - 2.0;
            svg.rect((x, 156.0, wide, 20.0), 4.0, "lf-soft");
            let name = if lanes >= 4 {
                format!("vector {}", group + 1)
            } else {
                (group + 1).to_string()
            };
            svg.text((x + wide / 2.0, 170.0), "lf-mid lf-small", &name);
        }
        svg.text(
            (200.0, 192.0),
            "lf-mid lf-small lf-muted",
            if self.body() == Body::Scatter {
                "under each iteration: its key k[i]. A box: one vector instruction"
            } else {
                "a box: the iterations one vector instruction would do together"
            },
        );
        let (headline, reason) = self.told();
        let colour = match self.verdict() {
            Verdict::Yes => "lf-good",
            Verdict::Fewer(_) | Verdict::Reorder => "lf-warn",
            Verdict::No => "lf-bad",
        };
        svg.text(
            (200.0, 220.0),
            &format!("lf-mid lf-big {colour}"),
            &headline,
        );
        svg.text((200.0, 242.0), "lf-mid lf-small", &reason[0]);
        svg.text((200.0, 258.0), "lf-mid lf-small", &reason[1]);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "body",
                "Loop body",
                &BODIES.map(|(_, _, name)| name),
                self.body,
            ),
            slider(
                "d",
                "Distance d of a[i − d]",
                (1.0, FARTHEST as f64, 1.0),
                self.d as f64,
                format!("d = {}", self.d),
            ),
            pick("lanes", "Lanes in a vector", &["2", "4", "8"], self.width),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(body) = action.picked("body") {
            self.body = body.min(BODIES.len() - 1);
        }
        if let Some(d) = action.set("d") {
            self.d = stop(d, 1, FARTHEST);
        }
        if let Some(width) = action.picked("lanes") {
            self.width = width.min(WIDTHS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (headline, reason) = self.told();
        let arrows = self.edges().len();
        let drawn = if arrows == 0 {
            "no arrows".to_owned()
        } else {
            format!(
                "{}, {} inside one vector",
                counted(arrows, "arrow", "arrows"),
                self.clashes()
            )
        };
        format!(
            "The loop {}, with {} lanes to a vector and {drawn}: {}. {} {}",
            self.name(),
            self.lanes(),
            headline.to_lowercase(),
            reason[0],
            reason[1]
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "body" => want == BODIES[self.body].1,
            "d" => want.parse() == Ok(self.d),
            "lanes" => want.parse() == Ok(self.lanes()),
            "clashes" => want.parse() == Ok(self.clashes()),
            "verdict" => {
                want == match self.verdict() {
                    Verdict::Yes => "yes",
                    Verdict::Fewer(_) => "fewer",
                    Verdict::Reorder => "reorder",
                    Verdict::No => "no",
                }
            }
            _ => false,
        })
    }
}

// The mask: a branch done on four lanes.

/// The values a lane steps through when it is pressed.
const VALUES: [i16; 6] = [-6, -3, 0, 2, 5, 9];
/// The slope of the leaky side: 0.25, to keep the numbers short.
const SLOPE: f32 = 0.25;

/// What the loop does with the lanes that pass the comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// `if x > t { x } else { 0.0 }`: the mask and an AND.
    Zero,
    /// `if x > t { x } else { 0.25 * x }`: both sides and a select.
    Leaky,
    /// `if x > t { count += 1 }`: the mask subtracted.
    Count,
}

/// The uses: what a goal calls each, and its name on the control.
const USES: [(Use, &str, &str); 3] = [
    (Use::Zero, "zero", "x or 0"),
    (Use::Leaky, "leaky", "x or 0.25 x"),
    (Use::Count, "count", "count them"),
];

/// A row of the mask figure: its name, its instruction, and what each
/// lane holds with whether that lane is the side taken.
type Row = (&'static str, &'static str, Vec<(String, bool)>);

/// Four lanes of a loop with `if x > t` in it: the comparison's mask, and
/// the bitwise instruction that uses it.
#[derive(Clone, Debug)]
pub struct Mask {
    /// Each lane's place in [`VALUES`].
    x: [usize; 4],
    t: i16,
    /// Which of [`USES`].
    usage: usize,
}

impl Mask {
    /// `x` is four digits, each lane's place among −6, −3, 0, 2, 5 and 9
    /// ("3152" is 2, −3, 9, 0); `t` the threshold; `use` one of zero,
    /// leaky and count.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut x = [3, 1, 5, 2];
        for (lane, digit) in x.iter_mut().zip(spec.text("x", "").chars()) {
            if let Some(place) = digit.to_digit(10).map(|d| d as usize)
                && place < VALUES.len()
            {
                *lane = place;
            }
        }
        let usage = spec.text("use", "zero");
        Self {
            x,
            t: i16::try_from(spec.whole("t", 0).clamp(-4, 4)).unwrap_or(0),
            usage: USES
                .iter()
                .position(|(_, key, _)| *key == usage)
                .unwrap_or(0),
        }
    }

    fn usage(&self) -> Use {
        USES[self.usage].0
    }

    fn value(&self, lane: usize) -> f32 {
        f32::from(VALUES[self.x[lane]])
    }

    /// What the vector compare leaves in a lane: all ones or all zeros.
    fn mask(&self, lane: usize) -> u32 {
        if self.value(lane) > f32::from(self.t) {
            u32::MAX
        } else {
            0
        }
    }

    /// The mask as one character for each lane, lane 0 first.
    fn bits(&self) -> String {
        (0..4)
            .map(|lane| if self.mask(lane) == 0 { '0' } else { '1' })
            .collect()
    }

    /// The lanes that pass.
    fn passing(&self) -> usize {
        (0..4).filter(|lane| self.mask(*lane) != 0).count()
    }

    /// The side computed for the lanes that do not pass.
    fn other(&self, lane: usize) -> f32 {
        match self.usage() {
            Use::Leaky => SLOPE * self.value(lane),
            Use::Zero | Use::Count => 0.0,
        }
    }

    /// A lane of the result, made the way the instructions make it: with
    /// the bits of the mask and no branch.
    fn out(&self, lane: usize) -> f32 {
        let mask = self.mask(lane);
        match self.usage() {
            // and: the bits of x where the mask is ones.
            Use::Zero => f32::from_bits(self.value(lane).to_bits() & mask),
            // bif: the bits of x where the mask is ones, of the other
            // side where it is zeros.
            Use::Leaky => f32::from_bits(
                (self.value(lane).to_bits() & mask) | (self.other(lane).to_bits() & !mask),
            ),
            // sub: all ones is −1, so 0 − mask is 1 for a lane that passes.
            Use::Count => f32::from(u8::from(0_u32.wrapping_sub(mask) == 1)),
        }
    }

    /// The four lanes of the result, as they are read.
    fn result(&self) -> String {
        let lanes: Vec<String> = (0..4)
            .map(|lane| short(f64::from(self.out(lane))))
            .collect();
        format!("[{}]", lanes.join(", "))
    }

    /// The loop's statement.
    fn code(&self) -> String {
        let t = self.t;
        match self.usage() {
            Use::Zero => format!("out[i] = if x[i] > {t}.0 {{ x[i] }} else {{ 0.0 }}"),
            Use::Leaky => format!("out[i] = if x[i] > {t}.0 {{ x[i] }} else {{ 0.25 * x[i] }}"),
            Use::Count => format!("if x[i] > {t}.0 {{ count += 1 }}"),
        }
    }

    /// The four rows: each one's name, its instruction, and its lanes
    /// with whether a lane is the side taken.
    fn rows(&self) -> [Row; 4] {
        let hex = |lane: usize| format!("{:08X}", self.mask(lane));
        let taken = |lane: usize| self.mask(lane) != 0;
        let values = (0..4)
            .map(|lane| (short(f64::from(self.value(lane))), taken(lane)))
            .collect();
        let masks = (0..4).map(|lane| (hex(lane), taken(lane))).collect();
        let outs = (0..4)
            .map(|lane| (short(f64::from(self.out(lane))), true))
            .collect();
        let (third, fourth) = match self.usage() {
            Use::Zero => (
                (
                    "other side",
                    "zero",
                    (0..4).map(|lane| ("0".to_owned(), !taken(lane))).collect(),
                ),
                ("out", "and", outs),
            ),
            Use::Leaky => (
                (
                    "other side",
                    "fmul",
                    (0..4)
                        .map(|lane| (short(f64::from(self.other(lane))), !taken(lane)))
                        .collect(),
                ),
                ("out", "bif", outs),
            ),
            Use::Count => (
                (
                    "mask as i32",
                    "all ones is −1",
                    (0..4)
                        .map(|lane| {
                            let number = if taken(lane) { "−1" } else { "0" };
                            (number.to_owned(), true)
                        })
                        .collect(),
                ),
                ("count − mask", "sub", outs),
            ),
        };
        [
            ("x", "press to change", values),
            ("mask: x > t", "fcmgt", masks),
            third,
            fourth,
        ]
    }
}

impl Figure for Mask {
    fn size(&self) -> (u32, u32) {
        (400, 272)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((200.0, 16.0), "lf-mid lf-mono lf-small", &self.code());
        let left = |lane: usize| 100.0 + lane as f64 * 74.0;
        for lane in 0..4 {
            svg.text(
                (left(lane) + 35.0, 36.0),
                "lf-mid lf-small lf-muted",
                &format!("lane {lane}"),
            );
        }
        for (row, (name, instruction, cells)) in self.rows().into_iter().enumerate() {
            let y = 42.0 + row as f64 * 42.0;
            svg.text((8.0, y + 13.0), "lf-small lf-bold", name);
            svg.text(
                (8.0, y + 26.0),
                if row == 0 {
                    "lf-small lf-muted"
                } else {
                    "lf-small lf-mono lf-muted"
                },
                instruction,
            );
            for (lane, (text, taken)) in cells.into_iter().enumerate() {
                let place = (left(lane), y, 70.0, 30.0);
                let middle = (left(lane) + 35.0, y + 20.0);
                match row {
                    0 => {
                        let label = format!("Lane {lane}: x is {text}. Press to change it.");
                        svg.hit(&format!("lane:{lane}"), &label, |s| {
                            s.rect(place, 5.0, "lf-bit");
                            s.text(
                                middle,
                                if taken {
                                    "lf-mid lf-mono"
                                } else {
                                    "lf-mid lf-mono lf-muted"
                                },
                                &text,
                            );
                        });
                    }
                    1 => {
                        svg.rect(place, 5.0, if taken { "lf-on" } else { "lf-box" });
                        svg.text(
                            middle,
                            if taken {
                                "lf-mid lf-mono lf-small lf-on-ink"
                            } else {
                                "lf-mid lf-mono lf-small"
                            },
                            &text,
                        );
                    }
                    _ => {
                        svg.rect(place, 5.0, if row == 3 { "lf-c1" } else { "lf-box" });
                        svg.text(
                            middle,
                            if taken {
                                "lf-mid lf-mono"
                            } else {
                                "lf-mid lf-mono lf-muted"
                            },
                            &text,
                        );
                    }
                }
            }
        }
        let (total, how) = match self.usage() {
            Use::Zero => (
                format!("out = {}", self.result()),
                "and: x where the mask is ones, 0 where it is zeros",
            ),
            Use::Leaky => (
                format!("out = {}", self.result()),
                "bif: x where the mask is ones, the product elsewhere",
            ),
            Use::Count => (
                format!("count = {}", self.passing()),
                "sub: all ones is −1, so count − mask adds 1 for each pass",
            ),
        };
        svg.text((200.0, 228.0), "lf-mid lf-big", &total);
        svg.text((200.0, 248.0), "lf-mid lf-small", how);
        svg.text(
            (200.0, 264.0),
            "lf-mid lf-small lf-muted",
            "every lane does the same work: there is no branch",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "t",
                "Threshold t",
                (-4.0, 4.0, 1.0),
                f64::from(self.t),
                format!("t = {}", short(f64::from(self.t))),
            ),
            pick(
                "use",
                "With the lanes that pass",
                &USES.map(|(_, _, name)| name),
                self.usage,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(lane) = action.hit("lane:").and_then(|l| l.parse::<usize>().ok())
            && let Some(place) = self.x.get_mut(lane)
        {
            *place = (*place + 1) % VALUES.len();
        }
        if let Some(t) = action.set("t")
            && t.is_finite()
        {
            #[allow(clippy::cast_possible_truncation)]
            let whole = t.round().clamp(-4.0, 4.0) as i16;
            self.t = whole;
        }
        if let Some(usage) = action.picked("use") {
            self.usage = usage.min(USES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let masks: Vec<String> = (0..4)
            .map(|lane| format!("{:08X}", self.mask(lane)))
            .collect();
        let passing = counted(self.passing(), "lane passes", "lanes pass");
        let then = match self.usage() {
            Use::Zero => format!(
                "the AND keeps x there and leaves 0 elsewhere, so out is {}",
                self.result()
            ),
            Use::Leaky => format!(
                "the select takes x there and 0.25 × x elsewhere, so out is {}",
                self.result()
            ),
            Use::Count => format!(
                "subtracting the mask adds 1 for each, so the count is {}",
                self.passing()
            ),
        };
        format!(
            "With t = {} the compare gives the mask {}, lane 0 first: {passing}, and {then}.",
            short(f64::from(self.t)),
            masks.join(" ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mask" => want == self.bits(),
            "t" => want.parse() == Ok(self.t),
            "use" => want == USES[self.usage].1,
            "count" => want.parse() == Ok(self.passing()),
            _ => false,
        })
    }
}

// Accumulators: adds on a timeline of cycles.

/// Cycles drawn.
const CYCLES: usize = 24;
/// The most accumulators.
const MOST: usize = 12;
/// The lanes one add may have, and what such an add is.
const ADDS: [(usize, &str); 4] = [
    (1, "one f32, no SIMD"),
    (4, "a NEON register of f32"),
    (8, "an AVX2 register of f32"),
    (16, "an AVX-512 register of f32"),
];

/// A reduction on several accumulators: each one's adds on a timeline,
/// held apart by the add's latency and by the adds the core can start.
#[derive(Clone, Debug)]
pub struct Accum {
    /// Accumulators: chains that do not wait for each other.
    k: usize,
    /// Cycles from an add's input to its result.
    latency: usize,
    /// Adds the core can start in one cycle.
    ports: usize,
    /// Which of [`ADDS`].
    width: usize,
}

impl Accum {
    /// `acc` accumulators (1 to 12), `lat` cycles of latency (1 to 5),
    /// `ports` adds started a cycle (1 to 4), `lanes` in one add (1, 4, 8
    /// or 16).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            k: whole(spec, "acc", 1, (1, MOST)),
            latency: whole(spec, "lat", 2, (1, 5)),
            ports: whole(spec, "ports", 2, (1, 4)),
            width: chosen(spec, "lanes", &ADDS.map(|(lanes, _)| lanes), 1),
        }
    }

    fn lanes(&self) -> usize {
        ADDS[self.width].0
    }

    /// The accumulators that bring the core to its limit.
    fn needed(&self) -> usize {
        self.latency * self.ports
    }

    /// Whether the core starts as many adds as it can.
    fn full(&self) -> bool {
        self.k >= self.needed()
    }

    /// Adds a cycle, once the loop is under way.
    fn rate(&self) -> f64 {
        let (adds, cycles) = adds_a_cycle(self.k, self.latency, self.ports);
        adds as f64 / cycles as f64
    }

    fn cycles_an_element(&self) -> f64 {
        cycles_an_element(self.k, self.latency, self.ports, self.lanes())
    }

    /// The cycle in which each add of each accumulator starts, over the
    /// cycles drawn. In every cycle the accumulators whose last add is
    /// done may start the next one, the longest-waiting first, until the
    /// core has started all it can.
    fn schedule(&self) -> Vec<Vec<usize>> {
        let mut starts = vec![Vec::new(); self.k];
        let mut ready = vec![0; self.k];
        for cycle in 0..CYCLES {
            let mut waiting: Vec<usize> = (0..self.k).filter(|c| ready[*c] <= cycle).collect();
            waiting.sort_by_key(|c| (ready[*c], *c));
            for chain in waiting.into_iter().take(self.ports) {
                starts[chain].push(cycle);
                ready[chain] = cycle + self.latency;
            }
        }
        starts
    }

    /// The adds started in each cycle drawn.
    fn started(&self) -> [usize; CYCLES] {
        let mut count = [0; CYCLES];
        for cycle in self.schedule().into_iter().flatten() {
            count[cycle] += 1;
        }
        count
    }
}

impl Figure for Accum {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let column = |cycle: usize| 58.0 + cycle as f64 * 14.0;
        svg.text((8.0, 13.0), "lf-small lf-muted", "cycle");
        for cycle in (0..CYCLES).step_by(4) {
            svg.text(
                (column(cycle) + 7.0, 13.0),
                "lf-mid lf-small lf-muted",
                &cycle.to_string(),
            );
        }
        svg.text((8.0, 29.0), "lf-small lf-muted", "starts");
        for (cycle, count) in self.started().into_iter().enumerate() {
            svg.text(
                (column(cycle) + 7.0, 29.0),
                if count == self.ports {
                    "lf-mid lf-small lf-mono lf-bold"
                } else {
                    "lf-mid lf-small lf-mono lf-muted"
                },
                &count.to_string(),
            );
        }
        for (chain, starts) in self.schedule().into_iter().enumerate() {
            let y = 36.0 + chain as f64 * 16.0;
            svg.text((8.0, y + 11.0), "lf-small", &format!("acc {}", chain + 1));
            svg.line((58.0, y + 15.0), (394.0, y + 15.0), "lf-rule");
            for (nth, start) in starts.into_iter().enumerate() {
                let cycles = self.latency.min(CYCLES - start);
                svg.rect(
                    (
                        column(start) + 0.5,
                        y + 1.0,
                        cycles as f64 * 14.0 - 1.0,
                        13.0,
                    ),
                    3.0,
                    if nth.is_multiple_of(2) {
                        "lf-c1"
                    } else {
                        "lf-c3"
                    },
                );
            }
        }
        let rate = short(self.rate());
        svg.text(
            (200.0, 252.0),
            "lf-mid lf-big",
            &if self.full() {
                format!("{rate} adds a cycle: the core's limit")
            } else {
                format!("{rate} adds a cycle")
            },
        );
        svg.text(
            (200.0, 272.0),
            "lf-mid lf-small",
            &format!(
                "the chains allow {} ÷ {} = {}; the core can start {}",
                self.k,
                self.latency,
                short(self.k as f64 / self.latency as f64),
                self.ports
            ),
        );
        svg.text(
            (200.0, 288.0),
            "lf-mid lf-small",
            &format!(
                "× {} = {} a cycle, {} cycles for each element",
                counted(self.lanes(), "lane", "lanes"),
                counted_text(&short(self.rate() * self.lanes() as f64), "element"),
                short(self.cycles_an_element())
            ),
        );
        svg.text(
            (200.0, 304.0),
            "lf-mid lf-small lf-muted",
            &format!("one add: {}", ADDS[self.width].1),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "acc",
                "Accumulators",
                (1.0, MOST as f64, 1.0),
                self.k as f64,
                counted(self.k, "accumulator", "accumulators"),
            ),
            slider(
                "lat",
                "Latency of one add",
                (1.0, 5.0, 1.0),
                self.latency as f64,
                counted(self.latency, "cycle", "cycles"),
            ),
            pick(
                "ports",
                "Adds the core can start a cycle",
                &["1", "2", "3", "4"],
                self.ports - 1,
            ),
            pick(
                "lanes",
                "Lanes in one add",
                &["1", "4", "8", "16"],
                self.width,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.set("acc") {
            self.k = stop(k, 1, MOST);
        }
        if let Some(latency) = action.set("lat") {
            self.latency = stop(latency, 1, 5);
        }
        if let Some(ports) = action.picked("ports") {
            self.ports = (ports + 1).min(4);
        }
        if let Some(width) = action.picked("lanes") {
            self.width = width.min(ADDS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let limit = if self.full() {
            "which is the core's limit".to_owned()
        } else {
            format!(
                "short of the {} the core could start, which would take {}",
                self.ports,
                counted(self.needed(), "accumulator", "accumulators")
            )
        };
        format!(
            "{} with an add of latency {} on a core that starts up to {} a cycle: {} adds a cycle, {limit}. At {} an add that is {} cycles for each element.",
            counted(self.k, "accumulator", "accumulators"),
            self.latency,
            counted(self.ports, "add", "adds"),
            short(self.rate()),
            counted(self.lanes(), "lane", "lanes"),
            short(self.cycles_an_element())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "acc" => want.parse() == Ok(self.k),
            "lat" => want.parse() == Ok(self.latency),
            "ports" => want.parse() == Ok(self.ports),
            "lanes" => want.parse() == Ok(self.lanes()),
            "full" => (want == "1") == self.full(),
            "spare" => want.parse() == Ok(self.k as i64 - self.needed() as i64),
            _ => false,
        })
    }
}

/// A count that may have a fraction, with its noun: "1 element", "0.5
/// elements", "8 elements".
fn counted_text(count: &str, noun: &str) -> String {
    if count == "1" {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("performance.simd.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("performance.simd.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn the_lesson_has_the_shape_the_rules_ask() {
        let lesson = simd();
        assert_eq!(lesson.id, "performance.simd");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        let mut texts = 0;
        let mut figures = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                    assert!(!body.contains('—'), "an em dash at step {at}");
                }
                Step::Figure { figure: spec, .. } => {
                    texts = 0;
                    figures.insert(spec.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "the figure at step {at} has nothing to do after it"
                    );
                }
                Step::Do { body } => {
                    texts = 0;
                    assert!(!body.contains('—'), "an em dash at step {at}");
                }
                Step::Question(_) => texts = 0,
            }
        }
        for question in &questions {
            if let Some(spec) = &question.figure {
                figures.insert(spec.id.clone());
            }
            assert!(!question.explain.contains('—') && !question.prompt.contains('—'));
            assert!(
                question.id.starts_with("performance.simd."),
                "{}",
                question.id
            );
        }
        assert_eq!(figures.len(), 4);
        assert!(figures.iter().all(|id| id.starts_with("simd-")));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: the roofline model"));
    }

    /// Code blocks open and close, in every step that has them.
    #[test]
    fn every_code_block_is_closed() {
        let lesson = simd();
        for (at, step) in lesson.steps.iter().enumerate() {
            let body = match step {
                Step::Text { body } | Step::Do { body } => body.as_str(),
                Step::Question(q) => q.prompt.as_str(),
                Step::Figure { .. } => continue,
            };
            let fences = body.lines().filter(|l| l.starts_with("```")).count();
            assert!(fences.is_multiple_of(2), "an open code block at step {at}");
        }
    }

    #[test]
    fn the_numbers_asked_are_the_numbers_computed() {
        let lesson = simd();
        // 512 ÷ 8 = 64 lanes; 1 000 = 15 × 64 + 40.
        assert_eq!(lanes(512, 8), 64);
        assert_eq!(split(1000, 64), (15, 40));
        assert_eq!(15 * 64 + 40, 1000);
        assert_eq!(asked(&lesson, "rest"), 40.0);
        // Two chains of latency 4 are 0.5 adds a cycle; at 4 lanes that is
        // 2 elements a cycle. One scalar chain needs 4 cycles an element.
        assert_eq!(adds_a_cycle(2, 4, 4), (2, 4));
        assert_eq!(asked(&lesson, "cpe"), 0.5);
        assert_eq!(cycles_an_element(1, 4, 4, 1), 4.0);
        assert_eq!(cycles_an_element(1, 4, 4, 1) / asked(&lesson, "cpe"), 8.0);
        // 3 × 10⁹ cycles a second at 0.5 cycles an element; 4 bytes each.
        assert_eq!(asked(&lesson, "rate"), 6.0);
        assert_eq!(asked(&lesson, "rate") * 4.0, 24.0);
        // 0.3 + 0.7 ÷ 8 = 0.3875 of the time is left.
        let gain = asked(&lesson, "amdahl");
        assert!((gain - 1.0 / 0.3875).abs() < 1e-12, "{gain}");
        assert!((gain - 2.58).abs() < 0.01);
        assert!((amdahl(0.7, f64::INFINITY) - 1.0 / 0.3).abs() < 1e-12);
        assert_eq!(amdahl(1.0, 8.0), 8.0);
        // The limit of the goal: latency 4 and 2 adds a cycle need 8
        // accumulators, each of which adds a quarter of an add a cycle;
        // this server's 2 and 2 need 4.
        assert_eq!(adds_a_cycle(1, 4, 2), (1, 4));
        assert_eq!(adds_a_cycle(8, 4, 2), (2, 1));
        assert_eq!(adds_a_cycle(7, 4, 2), (7, 4));
        assert_eq!(adds_a_cycle(4, 2, 2), (2, 1));
        // The lanes the text names.
        assert_eq!(
            (
                lanes(128, 32),
                lanes(256, 32),
                lanes(512, 32),
                lanes(128, 8)
            ),
            (4, 8, 16, 16)
        );
        // A 40-byte string at 64 lanes is all remainder.
        assert_eq!(split(40, 64), (0, 40));
        // The three orders of the sum in the explanation of `fsum`.
        let v = [1.0e8_f32, 1.0, -1.0e8, 1.0];
        assert_eq!(((v[0] + v[1]) + v[2]) + v[3], 1.0);
        assert_eq!((v[0] + v[1]) + (v[2] + v[3]), 0.0);
        assert_eq!((v[0] + v[2]) + (v[1] + v[3]), 2.0);
        // Neighbouring f32 values near 10⁸ are 8 apart.
        let next = f32::from_bits(1.0e8_f32.to_bits() + 1);
        assert_eq!(f64::from(next) - 1.0e8, 8.0);
    }

    #[test]
    fn the_right_options_are_the_ones_the_compiler_gave() {
        let lesson = simd();
        let answer = |key: &str| {
            let id = format!("performance.simd.{key}");
            lesson
                .questions()
                .find(|q| q.id == id)
                .map(|q| q.answer.clone())
                .unwrap_or_else(|| panic!("no question {key}"))
        };
        // rustc 1.99.1 on AArch64: the f32 sum is `fadd s0, s0, s1`.
        let Answer::Choice { options, correct } = answer("fsum") else {
            panic!("fsum is not a choice");
        };
        assert!(options[correct].contains("fadd s0, s0, s1"));
        // And of the five loops, the square root (`fsqrt v0.4s`) and the
        // select (`fcmgt`, `and`) came out as vector instructions.
        let Answer::Multi { options, correct } = answer("stops") else {
            panic!("stops is not a multi");
        };
        assert_eq!(correct, [0, 4]);
        assert!(options[0].contains("sqrt") && options[4].contains("else { 0.0 }"));
    }

    #[test]
    fn lanes_iterations_and_the_remainder() {
        let mut figure = Lanes::new(&fig("simd-lanes"));
        assert_eq!(
            (figure.lanes(), figure.iterations(), figure.rest()),
            (4, 25, 0)
        );
        assert!(figure.readout().contains("leaves nothing"));
        figure.act(&set("n", 43.0));
        assert_eq!((figure.iterations(), figure.rest()), (10, 3));
        assert_eq!(figure.trips(), 13);
        let drawing = figure.draw();
        assert!(drawing.contains("43 = 10 × 4 + 3"));
        assert!(drawing.contains("lanes = 128 ÷ 32 = 4"));
        assert_eq!(drawing.matches(">r</text>").count(), 3);
        assert_eq!(drawing.matches("lf-fill-warn").count(), 3);
        // One number for each vector iteration.
        assert!(drawing.contains(">10</text>") && !drawing.contains(">11</text>"));
        assert!(
            figure
                .readout()
                .contains("43 elements takes 10 vector iterations and leaves 3")
        );
        // Every register and element type: lanes × element bits is the
        // register, and nothing is lost in the split.
        for register in 0..REGISTERS.len() {
            for element in 0..ELEMENTS.len() {
                for n in 1..=LONGEST {
                    let mut figure = Lanes::new(&fig("simd-lanes"));
                    figure.act(&choose("reg", register));
                    figure.act(&choose("elem", element));
                    figure.act(&set("n", n as f64));
                    assert_eq!(figure.lanes() * figure.element_bits(), figure.bits());
                    assert_eq!(figure.iterations() * figure.lanes() + figure.rest(), n);
                    assert!(figure.rest() < figure.lanes());
                    assert_eq!(figure.draw().matches("<rect").count(), figure.lanes() + n);
                }
            }
        }
        // Too short for one vector.
        let short = Lanes::new(
            &fig("simd-lanes")
                .set("bits", 512)
                .set("elem", 8)
                .set("n", 40),
        );
        assert_eq!(
            (short.lanes(), short.iterations(), short.rest()),
            (64, 0, 40)
        );
        assert!(short.draw().contains("too short for one vector"));
        // A slider out of range, and parameters that are not there.
        figure.act(&set("n", 1e9));
        assert_eq!(figure.n, LONGEST);
        figure.act(&set("n", f64::NAN));
        assert_eq!(figure.n, 1);
        assert!(
            figure
                .readout()
                .contains("an array of 1 element takes 0 vector iterations and leaves 1")
        );
        let odd = Lanes::new(&fig("simd-lanes").set("bits", 100).set("elem", 7));
        assert_eq!((odd.bits(), odd.element_bits()), (128, 32));
    }

    #[test]
    fn sixteen_lanes_leave_four_of_a_hundred() {
        let lesson = simd();
        let (mut figure, goal) = goal(&lesson, "tail");
        assert!(!figure.reached(&goal));
        // f32 in AVX-512.
        figure.act(&choose("reg", 2));
        assert!(figure.reached(&goal) && figure.reached("lanes=16"));
        // i16 in AVX2 and bytes in NEON are the same picture.
        figure.act(&choose("reg", 1));
        assert!(!figure.reached(&goal));
        figure.act(&choose("elem", 1));
        assert!(figure.reached(&goal));
        figure.act(&choose("reg", 0));
        figure.act(&choose("elem", 0));
        assert!(figure.reached(&goal));
        // Another length with 6 trips and 4 over is not what was asked.
        figure.act(&choose("elem", 1));
        figure.act(&set("n", 52.0));
        assert!(figure.reached("iters=6&rest=4") && !figure.reached(&goal));
    }

    #[test]
    fn a_dependence_decides_the_verdict() {
        let at = |body: &str, d: usize, lanes: usize| {
            Blockers::new(
                &fig("simd-blockers")
                    .set("body", body)
                    .set("d", d)
                    .set("lanes", lanes),
            )
        };
        for lanes in WIDTHS {
            assert_eq!(at("plain", 1, lanes).verdict(), Verdict::Yes);
            assert_eq!(at("isum", 1, lanes).verdict(), Verdict::Yes);
            assert_eq!(at("fsum", 1, lanes).verdict(), Verdict::Reorder);
            assert_eq!(at("hist", 1, lanes).verdict(), Verdict::No);
            assert_eq!(at("exit", 1, lanes).verdict(), Verdict::No);
            for d in 1..=FARTHEST {
                let figure = at("carry", d, lanes);
                // Allowed exactly when no arrow stays inside one vector,
                // and that is when d ≥ lanes.
                assert_eq!(figure.verdict() == Verdict::Yes, figure.clashes() == 0);
                assert_eq!(figure.verdict() == Verdict::Yes, d >= lanes);
                assert_eq!(figure.edges().len(), SHOWN.saturating_sub(d));
                if let Verdict::Fewer(most) = figure.verdict() {
                    // Fewer lanes are a real way out: with that many the
                    // same loop is allowed.
                    assert!(most.is_power_of_two() && most <= d && most < lanes);
                    assert_eq!(at("carry", d, most).verdict(), Verdict::Yes);
                }
            }
            // A prefix sum cannot share a vector at all.
            assert_eq!(at("carry", 1, lanes).verdict(), Verdict::No);
        }
        // What rustc did on the server: 2 lanes for d = 2, 4 lanes for
        // d = 4 and d = 8 (all allowed); d = 3 would allow 2.
        assert_eq!(at("carry", 2, 2).verdict(), Verdict::Yes);
        assert_eq!(at("carry", 4, 4).verdict(), Verdict::Yes);
        assert_eq!(at("carry", 8, 4).verdict(), Verdict::Yes);
        assert_eq!(at("carry", 3, 4).verdict(), Verdict::Fewer(2));
        assert_eq!(at("carry", 7, 8).verdict(), Verdict::Fewer(4));
        // The chains: fifteen arrows between neighbours.
        assert_eq!(at("isum", 1, 4).edges().len(), 15);
        assert_eq!(at("isum", 1, 4).clashes(), 12);
        assert!(at("plain", 1, 4).edges().is_empty());
        // The histogram: an arrow from the last iteration with the same
        // key, and some of them inside one vector.
        let hist = at("hist", 1, 4);
        assert_eq!(hist.edges().len(), SHOWN - 4);
        for (from, to) in hist.edges() {
            assert!(from < to && KEYS[from] == KEYS[to]);
            assert!((from + 1..to).all(|between| KEYS[between] != KEYS[to]));
        }
        assert!(hist.clashes() > 0);
    }

    #[test]
    fn the_blockers_figure_draws_its_arrows_and_its_verdict() {
        let mut figure = Blockers::new(&fig("simd-blockers").set("body", "carry").set("d", 3));
        let drawing = figure.draw();
        assert!(drawing.contains("for i in 0..n { a[i] = a[i - 3] + b[i]; }"));
        assert_eq!(drawing.matches("<path").count(), 13);
        assert_eq!(drawing.matches("lf-none lf-bad-line").count(), 4);
        assert_eq!(drawing.matches("lf-none lf-good-line").count(), 9);
        assert!(drawing.contains("Not with 4 lanes: at most 2"));
        assert!(drawing.contains("vector 4") && !drawing.contains("vector 5"));
        assert!(figure.reached("verdict=fewer&clashes=4&d=3&lanes=4"));
        assert!(figure.readout().contains("13 arrows, 4 inside one vector"));
        figure.act(&set("d", 4.0));
        assert!(figure.reached("verdict=yes&clashes=0"));
        assert!(figure.draw().contains("Vectorises with 4 lanes"));
        assert!(!figure.draw().contains("lf-bad-line"));
        figure.act(&choose("body", 2));
        assert!(figure.reached("body=fsum&verdict=reorder"));
        assert!(figure.draw().contains("Needs your leave to regroup"));
        assert!(figure.draw().contains("lf-accent-line"));
        figure.act(&choose("body", 4));
        assert!(figure.draw().contains("its key k[i]"));
        assert!(figure.reached("body=hist&verdict=no"));
        figure.act(&choose("body", 0));
        assert!(figure.readout().contains("no arrows"));
        assert!(!figure.draw().contains("<path"));
        figure.act(&choose("lanes", 0));
        assert!(figure.draw().contains(">8</text>"));
        // Controls past their ends.
        figure.act(&choose("body", 99));
        figure.act(&choose("lanes", 99));
        figure.act(&set("d", 99.0));
        assert!(figure.reached("body=exit&lanes=8&d=12&verdict=no"));
    }

    #[test]
    fn eight_lanes_need_a_distance_of_eight() {
        let lesson = simd();
        let (mut figure, goal) = goal(&lesson, "dist8");
        assert!(!figure.reached(&goal));
        assert!(figure.reached("body=carry&d=1&lanes=4&verdict=no"));
        figure.act(&choose("lanes", 2));
        for d in 1..8 {
            figure.act(&set("d", f64::from(d)));
            assert!(!figure.reached(&goal) && !figure.reached("verdict=yes"));
        }
        figure.act(&set("d", 8.0));
        assert!(figure.reached(&goal) && figure.reached("verdict=yes"));
        // A longer distance is allowed too, but it is not the smallest.
        figure.act(&set("d", 9.0));
        assert!(figure.reached("verdict=yes") && !figure.reached(&goal));
    }

    #[test]
    fn the_mask_does_what_the_branch_does() {
        // Every lane value, threshold and use: the bitwise result is the
        // result of the `if`.
        for (place, value) in VALUES.into_iter().enumerate() {
            for t in -4_i16..=4 {
                for (usage, key, _) in USES {
                    let spec = fig("simd-mask")
                        .set("x", format!("{place}{place}{place}{place}"))
                        .set("t", t)
                        .set("use", key);
                    let figure = Mask::new(&spec);
                    let x = f32::from(value);
                    let passes = x > f32::from(t);
                    let branchy = match usage {
                        Use::Zero => {
                            if passes {
                                x
                            } else {
                                0.0
                            }
                        }
                        Use::Leaky => {
                            if passes {
                                x
                            } else {
                                0.25 * x
                            }
                        }
                        Use::Count => f32::from(u8::from(passes)),
                    };
                    assert_eq!(figure.out(0), branchy, "{x} > {t} {key}");
                    assert_eq!(figure.mask(0), if passes { 0xFFFF_FFFF } else { 0 });
                    assert_eq!(figure.passing(), if passes { 4 } else { 0 });
                }
            }
        }
        // All ones is −1 as an integer.
        assert_eq!(u32::MAX.cast_signed(), -1);
    }

    #[test]
    fn the_mask_figure_shows_its_rows() {
        let mut figure = Mask::new(&fig("simd-mask"));
        assert_eq!(figure.bits(), "1010");
        assert_eq!(figure.result(), "[2, 0, 9, 0]");
        let drawing = figure.draw();
        assert_eq!(drawing.matches("FFFFFFFF").count(), 2);
        assert_eq!(drawing.matches("00000000").count(), 2);
        assert_eq!(drawing.matches("data-hit=\"lane:").count(), 4);
        assert!(drawing.contains("out[i] = if x[i] &gt; 0.0 { x[i] } else { 0.0 }"));
        assert!(drawing.contains("out = [2, 0, 9, 0]") && drawing.contains("fcmgt"));
        assert!(
            figure.readout().contains(
                "the mask FFFFFFFF 00000000 FFFFFFFF 00000000, lane 0 first: 2 lanes pass"
            )
        );
        // The leaky side is computed for every lane and taken where the
        // mask is zeros.
        figure.act(&choose("use", 1));
        assert_eq!(figure.result(), "[2, −0.75, 9, 0]");
        assert!(figure.draw().contains("bif") && figure.draw().contains("2.25"));
        // Counting subtracts the mask.
        figure.act(&choose("use", 2));
        assert!(figure.draw().contains("count = 2") && figure.draw().contains("−1"));
        assert!(figure.reached("use=count&count=2"));
        // A strict comparison: 2 does not pass t = 2.
        figure.act(&set("t", 2.0));
        assert_eq!(figure.bits(), "0010");
        assert!(figure.readout().contains("1 lane passes"));
        // Pressing a lane steps its value, and the last wraps to the first.
        figure.act(&hit("lane:2"));
        assert_eq!(figure.value(2), -6.0);
        assert_eq!(figure.bits(), "0000");
        figure.act(&hit("lane:9"));
        figure.act(&set("t", -40.0));
        assert!(figure.reached("t=-4&mask=1101&count=3"));
        figure.act(&set("t", f64::NAN));
        assert!(figure.reached("t=-4"));
        // Parameters.
        let spec = fig("simd-mask")
            .set("x", "0459")
            .set("t", 3)
            .set("use", "leaky");
        let figure = Mask::new(&spec);
        assert_eq!(
            [
                figure.value(0),
                figure.value(1),
                figure.value(2),
                figure.value(3)
            ],
            [-6.0, 5.0, 9.0, 0.0]
        );
        assert!(figure.reached("mask=0110&t=3&use=leaky"));
        assert_eq!(figure.result(), "[−1.5, 5, 9, 0]");
    }

    #[test]
    fn lanes_zero_and_three_can_be_made_to_pass() {
        let lesson = simd();
        let (mut figure, goal) = goal(&lesson, "mask");
        assert!(!figure.reached(&goal) && figure.reached("mask=1010&t=0"));
        figure.act(&set("t", 2.0));
        assert!(figure.reached("mask=0010"));
        // Lane 0: 2 → 5. Lane 2: 9 → −6. Lane 3: 0 → 2 → 5.
        figure.act(&hit("lane:0"));
        figure.act(&hit("lane:2"));
        figure.act(&hit("lane:3"));
        assert!(!figure.reached(&goal));
        figure.act(&hit("lane:3"));
        assert!(figure.reached(&goal));
        assert!(
            figure
                .readout()
                .contains("FFFFFFFF 00000000 00000000 FFFFFFFF")
        );
    }

    #[test]
    fn the_timeline_keeps_the_latency_and_the_ports() {
        for k in 1..=MOST {
            for latency in 1..=5 {
                for ports in 1..=4 {
                    let spec = fig("simd-accum")
                        .set("acc", k)
                        .set("lat", latency)
                        .set("ports", ports);
                    let figure = Accum::new(&spec);
                    let schedule = figure.schedule();
                    assert_eq!(schedule.len(), k);
                    // An accumulator's adds are at least a latency apart.
                    for starts in &schedule {
                        assert!(starts.windows(2).all(|w| w[1] - w[0] >= latency));
                    }
                    // The core never starts more than it can.
                    let started = figure.started();
                    assert!(started.iter().all(|count| *count <= ports));
                    // Under way, a stretch of `latency` cycles holds what
                    // the formula says: the smaller of k and L × P adds.
                    let window: usize =
                        started[CYCLES - 2 * latency..CYCLES - latency].iter().sum();
                    assert_eq!(window, k.min(latency * ports), "{k} {latency} {ports}");
                    let (adds, cycles) = adds_a_cycle(k, latency, ports);
                    assert_eq!(window * cycles, adds * latency);
                    assert_eq!(figure.full(), window == latency * ports);
                    // No accumulator is left out for long.
                    assert!(schedule.iter().all(|starts| starts.len() >= 2));
                }
            }
        }
    }

    #[test]
    fn the_accumulator_figure_counts_adds_a_cycle() {
        let mut figure = Accum::new(&fig("simd-accum"));
        // This server: latency 2, two adds a cycle, a NEON register.
        assert_eq!((figure.k, figure.latency, figure.ports), (1, 2, 2));
        assert_eq!(figure.rate(), 0.5);
        assert_eq!(figure.cycles_an_element(), 0.5);
        let drawing = figure.draw();
        assert!(drawing.contains("0.5 adds a cycle"));
        assert!(drawing.contains("the chains allow 1 ÷ 2 = 0.5; the core can start 2"));
        assert!(drawing.contains("× 4 lanes = 2 elements a cycle, 0.5 cycles for each element"));
        // One row of adds end to end: twelve of two cycles each.
        assert_eq!(drawing.matches("<rect").count(), 12);
        assert!(figure.reached("full=0&spare=-3"));
        assert!(figure.readout().contains("would take 4 accumulators"));
        figure.act(&set("acc", 4.0));
        assert!(figure.reached("full=1&spare=0"));
        assert_eq!(figure.cycles_an_element(), 0.125);
        assert!(figure.draw().contains("2 adds a cycle: the core's limit"));
        assert_eq!(figure.draw().matches("<rect").count(), 48);
        // A fifth changes nothing.
        figure.act(&set("acc", 5.0));
        assert_eq!(figure.rate(), 2.0);
        assert!(figure.reached("full=1&spare=1"));
        // Scalar adds: every add is one element.
        figure.act(&choose("lanes", 0));
        assert_eq!(figure.cycles_an_element(), 0.5);
        assert!(figure.draw().contains("× 1 lane = 2 elements a cycle"));
        assert!(figure.readout().contains("At 1 lane an add"));
        // A third of an add a cycle is written with three decimals.
        figure.act(&set("acc", 1.0));
        figure.act(&set("lat", 3.0));
        assert!(figure.draw().contains("0.3333 adds a cycle"));
        figure.act(&choose("ports", 3));
        figure.act(&choose("lanes", 3));
        assert!(figure.reached("ports=4&lanes=16&lat=3&acc=1"));
        assert_eq!(figure.needed(), 12);
        figure.act(&set("acc", 99.0));
        assert!(figure.reached("acc=12&full=1&spare=0"));
        assert_eq!(short(0.0625), "0.0625");
        assert_eq!(short(1.0 / 64.0), "0.0156");
        assert_eq!(short(-0.75), "−0.75");
        assert_eq!(short(8.0), "8");
        assert_eq!(counted_text("1", "element"), "1 element");
        assert_eq!(counted_text("0.5", "element"), "0.5 elements");
    }

    #[test]
    fn eight_accumulators_reach_the_limit() {
        let lesson = simd();
        let (mut figure, goal) = goal(&lesson, "limit");
        assert!(!figure.reached(&goal));
        assert!(figure.reached("acc=1&lat=4&ports=2"));
        for k in 2..8 {
            figure.act(&set("acc", f64::from(k)));
            assert!(!figure.reached(&goal), "{k}");
        }
        figure.act(&set("acc", 8.0));
        assert!(figure.reached(&goal));
        figure.act(&set("acc", 9.0));
        assert!(!figure.reached(&goal) && figure.reached("full=1"));
        // Changing the core is not an answer.
        figure.act(&set("lat", 1.0));
        figure.act(&set("acc", 2.0));
        assert!(figure.reached("full=1&spare=0") && !figure.reached(&goal));
    }

    /// The figures in every state worth looking at, each with its name.
    fn states() -> Vec<(String, Box<dyn Figure>)> {
        let mut all: Vec<(String, Box<dyn Figure>)> = Vec::new();
        for (bits, _) in REGISTERS {
            for (element, _) in ELEMENTS {
                for n in [1, 3, 16, 17, 40, 63, 64, 96, 99, 100] {
                    let spec = fig("simd-lanes")
                        .set("bits", bits)
                        .set("elem", element)
                        .set("n", n);
                    all.push((
                        format!("lanes {bits} {element} {n}"),
                        Box::new(Lanes::new(&spec)),
                    ));
                }
            }
        }
        for (_, body, _) in BODIES {
            for d in 1..=FARTHEST {
                for lanes in WIDTHS {
                    let spec = fig("simd-blockers")
                        .set("body", body)
                        .set("d", d)
                        .set("lanes", lanes);
                    all.push((
                        format!("blockers {body} {d} {lanes}"),
                        Box::new(Blockers::new(&spec)),
                    ));
                }
            }
        }
        for x in ["3152", "0000", "5555", "0123", "4501", "1111"] {
            for t in [-4, -3, 0, 2, 4] {
                for (_, usage, _) in USES {
                    let spec = fig("simd-mask").set("x", x).set("t", t).set("use", usage);
                    all.push((format!("mask {x} {t} {usage}"), Box::new(Mask::new(&spec))));
                }
            }
        }
        for k in 1..=MOST {
            for latency in 1..=5 {
                for ports in 1..=4 {
                    for (lanes, _) in ADDS {
                        let spec = fig("simd-accum")
                            .set("acc", k)
                            .set("lat", latency)
                            .set("ports", ports)
                            .set("lanes", lanes);
                        all.push((
                            format!("accum {k} {latency} {ports} {lanes}"),
                            Box::new(Accum::new(&spec)),
                        ));
                    }
                }
            }
        }
        all
    }

    /// A value of `name="…"` in a tag.
    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let rest = tag.split_once(&format!("{name}=\""))?.1;
        rest.split_once('"').map(|(value, _)| value)
    }

    /// The texts of a drawing: where each starts and ends by a generous
    /// guess at its glyphs' widths, its baseline, its size and its words.
    fn texts(drawing: &str) -> Vec<(f64, f64, f64, f64, String)> {
        drawing
            .split("<text ")
            .skip(1)
            .filter_map(|rest| {
                let (tag, rest) = rest.split_once('>')?;
                let body = rest
                    .split_once("</text>")?
                    .0
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"");
                let x: f64 = attribute(tag, "x")?.parse().ok()?;
                let y: f64 = attribute(tag, "y")?.parse().ok()?;
                let class = attribute(tag, "class")?;
                let size = if class.contains("lf-small") {
                    11.0
                } else if class.contains("lf-big") {
                    17.0
                } else {
                    13.0
                };
                let glyph = if class.contains("lf-mono") {
                    0.6
                } else if class.contains("lf-big") || class.contains("lf-bold") {
                    0.56
                } else {
                    0.52
                };
                let width = body.chars().count() as f64 * size * glyph;
                let (left, right) = if class.contains("lf-mid") {
                    (x - width / 2.0, x + width / 2.0)
                } else if class.contains("lf-end") {
                    (x - width, x)
                } else {
                    (x, x + width)
                };
                Some((left, right, y, size, body))
            })
            .collect()
    }

    /// The boxes of a drawing: left, top, width, height.
    fn boxes(drawing: &str) -> Vec<(f64, f64, f64, f64)> {
        drawing
            .split("<rect ")
            .skip(1)
            .filter_map(|rest| {
                let tag = rest.split_once("/>")?.0;
                let number = |name| attribute(tag, name)?.parse::<f64>().ok();
                Some((
                    number("x")?,
                    number("y")?,
                    number("width")?,
                    number("height")?,
                ))
            })
            .collect()
    }

    /// Nothing the tests can see of a drawing's looks is wrong: no text
    /// leaves the figure, runs out of the box it is in, or lies over
    /// another, in any state; and nothing is smaller than `lf-small`.
    #[test]
    fn no_text_leaves_its_place() {
        let mut wrong = std::collections::BTreeSet::new();
        for (name, figure) in states() {
            let (width, height) = figure.size();
            assert!(width <= 400 && height <= 340, "{name}");
            let drawing = figure.draw();
            assert!(!drawing.contains("lf-tiny"), "{name}");
            assert!(figure.readout().ends_with('.'), "{name}");
            assert!(!figure.readout().contains('—'), "{name}");
            let texts = texts(&drawing);
            let boxes = boxes(&drawing);
            for (at, (left, right, y, size, body)) in texts.iter().enumerate() {
                if *left < 0.0 || *right > f64::from(width) || *y > f64::from(height) - 4.0 {
                    wrong.insert(format!(
                        "{body:?} leaves the figure ({left:.0}..{right:.0}, y {y}) [{name}]"
                    ));
                }
                let middle = (left + right) / 2.0;
                for (x, top, wide, high) in &boxes {
                    let inside = (*top..=top + high).contains(&(y - size * 0.3))
                        && (*x..=x + wide).contains(&middle);
                    if inside && (*left < *x || *right > x + wide) {
                        wrong.insert(format!(
                            "{body:?} runs out of its box ({left:.0}..{right:.0} in {x:.0}..{:.0}) [{name}]",
                            x + wide
                        ));
                    }
                }
                for (other_left, other_right, other_y, _, other) in &texts[at + 1..] {
                    if (y - other_y).abs() < 10.0 && *right > *other_left && *other_right > *left {
                        wrong.insert(format!("{body:?} lies over {other:?} [{name}]"));
                    }
                }
            }
            // Every shape stays inside the figure as well.
            for (x, top, wide, high) in &boxes {
                assert!(
                    *x >= 0.0
                        && x + wide <= f64::from(width)
                        && *top >= 0.0
                        && top + high <= f64::from(height),
                    "a box leaves the figure [{name}]"
                );
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
