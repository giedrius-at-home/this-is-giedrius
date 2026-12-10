//! Lesson 9: floating-point error and when it grows.
//!
//! Its figures: one series of numbers added as `f32` in four ways, a
//! formula computed as first written and rewritten, a softmax that
//! overflows beside one that cannot, and a weight update that a 16-bit
//! format absorbs.
//!
//! Every value shown comes from real `f32` and `f64` arithmetic. Rust has
//! no stable `f16` or `bf16`, so those two are rounded by a model of the
//! format ([`Format::round`]); a test holds the same model, set to the
//! sizes of `f32`, against the real `f32`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::superscript;
use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![precision()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "fp-sum" => Box::new(SumOrder::new(spec)),
        "fp-cancel" => Box::new(Cancel::new(spec)),
        "fp-softmax" => Box::new(Softmax::new(spec)),
        "fp-update" => Box::new(Update::new(spec)),
        _ => return None,
    })
}

fn precision() -> Lesson {
    Lesson::new(
        "performance",
        "precision",
        "Floating-point error and when it grows",
        24,
    )
    .summary("Predict how rounding error grows in a sum, a subtraction and an exponential, repair each with its standard rewriting, and work out when a 16-bit weight stops learning.")
    .text(
        "*Numbers with a point*, in How bits move, gave you the format: a sign, an exponent and a mantissa, the gap between neighbouring floats, and the fact that a sum can absorb a small term. That was a number at rest. This lesson is about arithmetic: what one operation does to the error, and how a long calculation piles the errors up or, in the worst cases, multiplies them.

IEEE 754 promises one thing about `+`, `−`, `×`, `÷` and the square root: the result is the **exact** answer, **rounded** to the nearest float, a tie going to the neighbour whose last bit is 0. Two numbers measure that rounding.

- **Machine epsilon**, ε: the gap from 1.0 to the next float. It is 2⁻²³ ≈ 1.19 × 10⁻⁷ for `f32` and 2⁻⁵² ≈ 2.22 × 10⁻¹⁶ for `f64`: `f32::EPSILON` and `f64::EPSILON` in Rust, `np.finfo(np.float32).eps` in NumPy.
- The **unit roundoff**, u = ε ÷ 2: 2⁻²⁴ for `f32`, 2⁻⁵³ for `f64`. Rounding to the nearest float moves a result by at most half a gap, and next to 1 half a gap is u. The gap grows in step with the number, so at any size one operation has a **relative** error of at most u, as long as it neither overflows nor lands among the subnormals:

```
computed(a + b) = (a + b)·(1 + δ),   |δ| ≤ u
```

```rust
let eps = f32::EPSILON; // 2⁻²³
assert_eq!(1.0_f32 + eps, 1.000_000_1);
assert_eq!(1.0_f32 + eps / 2.0, 1.0); // a tie: back to the even neighbour
assert_eq!(1.0_f32 + 0.75 * eps, 1.0 + eps); // past the half: up
```

One part in 2²⁴ is 6 × 10⁻⁸: seven good digits from every single operation. The trouble is never one operation. It is what a calculation does with the errors of the operations before it.",
    )
    .text(
        "Because each operation rounds, the laws of arithmetic hold only in part.

**Still true.** `a + b` equals `b + a`, and `a × b` equals `b × a`: the exact result is the same, so its rounding is the same. One operation gives the same bits on every IEEE machine, in any lane of a vector register and on any thread. So does anything that never rounds: a comparison, a maximum, a change of sign.

**No longer true.** `(a + b) + c` and `a + (b + c)` round different intermediate results. In `f32`:

```rust
let (a, b, c) = (16_777_216.0_f32, 1.0_f32, 1.0_f32);
assert_eq!((a + b) + c, 16_777_216.0); // each 1 is absorbed
assert_eq!(a + (b + c), 16_777_218.0); // 2 is not
```

Addition is **not associative**. Neither is multiplication, and `a × (b + c)` need not equal `a × b + a × c`: with 0.1, 0.2 and 0.3 the first gives 0.05 and the second 0.050000004.

So a result made of *several* rounded operations depends on the order they are done in. That is why, in *Vectorisation: what the compiler does and what stops it*, the compiler would not turn a float sum into four lanes: four partial sums are another order. It is also why the same reduction gives different last digits with another number of threads, on a GPU, or with another BLAS. Nobody is wrong: they rounded different intermediate numbers. **Bitwise reproducible** results need the order fixed: the same grouping, the same lanes and the same threads on every run.",
    )
    .multi(
        "ordered",
        "The same `f32` data on two IEEE machines. Which of these can come out with different values, depending on how the work is ordered or grouped?",
        &[
            "`a + b` against `b + a`",
            "The sum of an array: one loop, against four threads that each sum a quarter",
            "`c[i] = a[i] * b[i]` for every i: one element at a time, against four lanes at a time",
            "The largest value of an array that holds no NaN: front to back, against back to front",
            "`(a * b) * c` against `a * (b * c)`",
        ],
        &[1, 4],
        "One operation is the exact result, correctly rounded, wherever and whenever it runs. So `a + b` and `b + a` agree, and an element-wise product is the same in a scalar loop, in vector lanes or on a GPU, as long as nothing fuses it with a neighbouring operation. A maximum never rounds at all.

The other two chain several rounded operations, and regrouping changes which intermediate results are rounded. Four threads make four partial sums and add those: another grouping than one loop, and usually another last digit. And multiplication is no more associative than addition: in `f32`, (0.1 × 0.2) × 0.9 is 0.018000001 and 0.1 × (0.2 × 0.9) is 0.018.

This is why \"the same model\" gives slightly different logits on two machines, and why a test that compares floats across them needs a tolerance.",
    )
    .hint("Ask of each: is it one rounded operation per result, or a chain of them?")
    .text(
        "How large can the damage get? Follow a plain loop, `sum += x`, over n numbers of one sign. Each of its n − 1 additions rounds the running total: a relative error of at most u *of the total so far*. The total only grows, so together they come to at most about

```
|error| ≤ (n − 1) · u · (|x₁| + |x₂| + … + |xₙ|)
```

The bound grows with n. Usually the roundings partly cancel and the result is far better than that. But when they all push the same way, as they do when one number is added again and again, a long sum loses digits in proportion to its length.

Two classic repairs change the *shape* of the sum, not its width.

**Pairwise summation.** Split the numbers in half, sum each half the same way, add the two results:

```rust
pub fn pairwise(values: &[f32]) -> f32 {
    match values {
        [] => 0.0,
        [x] => *x,
        _ => {
            let (left, right) = values.split_at(values.len() / 2);
            pairwise(left) + pairwise(right)
        }
    }
}
```

Each number now passes through only ⌈log₂ n⌉ additions, and the numbers that meet are of similar size. The bound falls from (n − 1)·u to about log₂ n · u: for a million terms, from a million roundings to 20. It costs no extra arithmetic. NumPy's documentation says that `sum` uses a partial pairwise summation of this kind: always when no `axis` is given, and with an `axis` only when the sum runs along the fast axis in memory.

**Compensated summation**, Kahan's algorithm. Keep a second variable that holds what the last addition lost, and give it back to the next term:

```rust
pub fn kahan(values: &[f32]) -> f32 {
    let mut sum = 0.0_f32;
    let mut c = 0.0_f32; // the error carried so far
    for &x in values {
        let y = x - c; // the term, corrected
        let t = sum + y; // rounds: the low bits of y fall off
        c = (t - sum) - y; // what went in, less what should have
        sum = t;
    }
    sum
}
```

`t - sum` is what the total really grew by. Taking `y` from it leaves the rounding error of that one addition, and the next term is corrected by it. That is four operations for each element in place of one, and an error bound of about 2u, however long the sum.",
    )
    .figure(
        fig("fp-sum"),
        "A thousand copies of 0.1 added as `f32` in four ways, each against the exact sum. An error is counted in ulps of the right answer, and the bar shows how many of the 24 bits it spoils. Raise the count to a million and watch which rows stay correctly rounded. Sorting cannot help numbers that are all alike; try the other series for that.",
    )
    .goal(
        "lose",
        "The numbers are 2²⁰ and then 1 000 ones, added in order, and every one arrives. Change the big value until the in-order sum has lost every single one of them.",
        fig("fp-sum").set("seq", "big").set("big", 20),
        "seq=big&method=order&absorbed=1",
        "At 2²⁴ = 16 777 216 neighbouring `f32` values are 2 apart, so 16 777 216 + 1 lies exactly half way between two floats, and the tie goes back to the even one. That happens 1 000 times over: the result is 16 777 216, which is 500 ulp short.

The other rows are the three ways out. **Sorted**, smallest first, adds the ones to each other while the total is still small: they reach 1 000 exactly, and one last addition rounds once. **Pairwise** does much the same by its shape. **Kahan** adds in the same bad order, but after each absorbed 1 its `c` holds −1, so the next term goes in as 2, and 2 is not absorbed.

Now choose the third series, where the big value is taken away again at the end, and raise it to 2³⁰. The exact answer is 1 000, the sum of the sizes is two million times that, and no row is right any more: Kahan and sorted return 1 024, pairwise 832, in order 0. The bounds are all relative to the sum of the *sizes*. When the terms cancel, even a good method has little left.",
    )
    .hint("Where does an `f32` stop telling x from x + 1? How bits move called it the largest safe whole number.")
    .about(
        "bound",
        "A plain loop adds 1 000 000 positive `f32` values. By the bound (n − 1)·u, how large can the relative error of the total be, in per cent?",
        6.0,
        0.3,
        "%",
        "(10⁶ − 1) × 2⁻²⁴ ≈ 1 000 000 ÷ 16 777 216 ≈ 0.0596, so 6 %. Not seven digits: not even two are guaranteed. In the figure, a million copies of 0.1 come to 100 958.34 in order: 0.96 % too large, inside the bound, and nothing an `f32` seems to promise.

Pairwise, the bound is 20 × 2⁻²⁴ ≈ 1.2 × 10⁻⁶, and the figure gives 99 999.99, one ulp off. Kahan's bound is 2u, and it returns 100 000, the correctly rounded sum.

The same loop in `f64` has u = 2⁻⁵³, so its bound is 10⁶ × 1.1 × 10⁻¹⁶ ≈ 10⁻¹⁰. That is why a metric accumulated in a Python `float` rarely shows any of this, and a sum kept in an `f32` tensor does.",
    )
    .hint("u for `f32` is 2⁻²⁴ = 1 ÷ 16 777 216.")
    .text(
        r#"Addition loses small terms. Subtraction does something that looks worse and is, strictly, no error at all.

Subtract two floats that lie within a factor of two of each other and the result is **exact**: nothing is rounded. But the leading digits, which agreed, are gone, and what remains is the *trailing* digits of the operands: the very digits their earlier rounding errors live in. The subtraction created no error. It promoted an old one from the eighth digit to the first. This is **catastrophic cancellation**, and a rule of thumb sizes it:

```
digits lost ≈ log₁₀( |a| ÷ |a − b| )
```

out of the 7.2 decimal digits an `f32` carries, or the 16 of an `f64`.

The textbook victim is the variance written as E[x²] − E[x]², "the mean of the squares minus the square of the mean". Take three readings: 1 000, 1 001 and 1 002. Their variance is ⅔. In `f32`:

```
mean of squares    1 002 001.7    (1 002 001.666… rounded to the gap, 0.0625)
square of mean     1 002 001
difference         0.6875
```

The subtraction was exact, and the answer is wrong in its second digit: the 0.02 of rounding in the first operand, harmless beside a million, is nearly all there is beside 0.67. Move the readings to 30 000 and the same formula returns −64: a negative variance, and a NaN as soon as you take its square root for a standard deviation.

The cure is to subtract *before* the numbers get large. Σ(x − mean)² ÷ n takes the mean away while the readings still have all their digits."#,
    )
    .about(
        "survive",
        "An `f32` carries about 7.2 decimal digits. In the variance above, the two operands are about 1 002 001 and their difference is about 0.69. By the rule, about how many correct digits can the difference have?",
        1.0,
        0.6,
        "digits",
        "log₁₀(1 002 001 ÷ 0.69) ≈ 6.2 digits cancel, and 7.2 − 6.2 leaves about 1. The computed 0.6875 against the true 0.6667 is 3 % off: one and a half digits, as predicted.

Each factor of ten in the size of the readings costs two more digits, because the squares grow a hundredfold while the variance stays ⅔. At 3 000 the rule gives 7.2 − 7.1, and the formula returns 0.

In `f64` the same formula keeps 16 − 6.2 ≈ 10 digits at this size, which is how the bug hides until a column of large, nearly equal values comes along. Unix timestamps are near 1.8 × 10⁹; with readings of 10⁸, 10⁸ + 1 and 10⁸ + 2 the naive formula in `f64` returns 2.0 for the same ⅔.",
    )
    .hint("Work out log₁₀ of the ratio first: 1 002 001 ÷ 0.69 is about 1.5 million.")
    .figure(
        fig("fp-cancel").set("f", "var").set("stop", 6),
        "Four small formulas, each computed two ways in `f32`: as you would first write it, and rewritten so that no nearly equal numbers are subtracted. The bars count the correct decimal digits against the true value. This is the variance of the three readings, at x = 1 000. Slide x and watch the naive bar drain while the rewritten one stays full.",
    )
    .goal(
        "nodigit",
        "This is √(x + 1) − √x at x = 100, where the naive form still has five of its seven digits. Find an x at which it has no correct digit at all, while the rewritten form keeps all of its digits.",
        fig("fp-cancel").set("f", "roots").set("stop", 4),
        "f=roots&none=1&fine=1",
        "From x = 30 000 000 on, the naive form returns 0. Above 2²⁴ = 16 777 216 neighbouring `f32` values are 2 apart, so x + 1 rounds back to x, the two roots are the same float and their difference is exactly 0, where the true value is 9.1 × 10⁻⁵.

Long before that the digits drain away at the rate the rule gives. At x = 1 000 000 the roots are near 1 000 and differ by 0.0005: six digits cancel, and the bar shows 1.6 left.

The rewriting multiplies by the conjugate. (√(x + 1) − √x) × (√(x + 1) + √x) is exactly 1, so the difference equals 1 ÷ (√(x + 1) + √x): two positive numbers added, one division, nothing that cancels. That x + 1 was rounded does not hurt it, because the sum of the roots hardly notices.",
    )
    .hint("The naive form is worst when √(x + 1) and √x are the same float. From which x on is x + 1 the same float as x?")
    .text(
        "The same repair, an algebraically equal form that subtracts no near-equals, has been made once and for all for the commonest cases, and it is in every maths library.

- `ln(1 + x)` for small x. The damage is done by `1 + x`, which keeps only the digits of x that fit beside the 1: the first formula of the figure. `ln_1p(x)` in Rust, `log1p` in Python, NumPy and PyTorch, never forms 1 + x.
- `exp(x) − 1` for small x: `exp_m1(x)` in Rust, `expm1` elsewhere.
- The roots of a·x² + b·x + c when b² is far larger than 4ac: one of −b ± √(b² − 4ac) cancels. Compute the root where the signs agree, and get the other from the product of the two roots, c ÷ a.
- A squared distance as ‖a‖² + ‖b‖² − 2a·b, the fourth formula of the figure. It is popular because the last term is one matrix product for all pairs at once, and it is wrong for points that are close together: it can even come out negative.

```rust
let x = 1e-10_f64;
println!(\"{:e}\", (1.0 + x).ln()); // 1.000000082690371e-10
println!(\"{:e}\", x.ln_1p()); // 9.999999999500001e-11
```

The true value is x − x²/2 + …: the second line has all of it, the first has 7 correct digits out of 16.

One thing no rewriting repairs. In the figure, take the variance up to x = 30 000 000. Now the *rewritten* form is wrong as well, because 30 000 001 is not an `f32`: the readings were damaged when they were stored, before any formula ran. A problem whose answer changes much when its input changes little is **ill-conditioned**, and its **condition number** says by how much: a relative error of u in the data becomes about (condition number) × u in the answer, with the best algorithm there is. For a difference a − b it is (|a| + |b|) ÷ |a − b|. For a sum it is the sum of the sizes divided by the size of the sum, the number the first figure prints.

An algorithm is **unstable** when it loses more than the conditioning forces it to, as the naive forms do, and that you can repair. Ill-conditioning you can only move: more bits (`f64`), or another question (store offsets from a reference time, not timestamps in an `f32`).",
    )
    .text(
        "Rounding is one way to lose a result. The other is to leave the format's range **in the middle** of a calculation whose final answer is perfectly ordinary.

`exp` is the usual culprit, because it grows so fast. The largest `f32` is about 3.4 × 10³⁸. `exp(88.0_f32)` is 1.65 × 10³⁸, and `exp(89.0_f32)` is infinite. From there IEEE arithmetic does the only thing it can: ∞ ÷ ∞ and ∞ − ∞ are NaN.

The **softmax** turns a vector of logits z into probabilities, pᵢ = exp(zᵢ) ÷ Σ exp(zⱼ). Every pᵢ lies between 0 and 1 whatever the logits are. Computed as the formula reads, one logit above 88.7 makes the numerator and the denominator infinite and that probability a NaN, and one NaN in a loss is a NaN in every gradient.

The repair uses a fact about the function, not about floats. Adding the same constant to every logit does not change the softmax, because exp(c) cancels between the numerator and the denominator. So take the largest logit away first:

```rust
pub fn softmax(z: &[f32]) -> Vec<f32> {
    let max = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();
    let sum: f32 = e.iter().sum();
    e.iter().map(|v| v / sum).collect()
}
```

Now the largest exponent is exactly 0, its `exp` is exactly 1, the sum is at least 1, and nothing can overflow. A small term may underflow to 0, which is right to within 10⁻⁴⁵.

A loss needs ln p, and `ln(softmax(z))` has a trap of its own: a probability that underflowed to 0 gives −∞. Compute the logarithm directly, the **log-sum-exp** trick:

```
ln pᵢ = (zᵢ − max) − ln Σ exp(zⱼ − max)
```

This is why PyTorch's `cross_entropy` takes logits and not probabilities, and why `BCEWithLogitsLoss` exists beside `BCELoss`. A function that is given the logits can rearrange like this inside. One that is given probabilities cannot undo an overflow that has already happened: in `f32` the sigmoid of 17 is exactly 1, and ln(1 − 1) is −∞.",
    )
    .number(
        "expmax",
        "The largest `f32` is about 3.4 × 10³⁸. What is the largest whole number x for which `exp(x)` is still finite in `f32`? (ln 10 ≈ 2.3026 and ln 3.4 ≈ 1.22.)",
        88.0,
        "",
        "exp(x) ≤ 3.4 × 10³⁸ means x ≤ ln(3.4 × 10³⁸) = ln 3.4 + 38 × ln 10 ≈ 1.22 + 87.50 = 88.72. So 88 is safe and 89 is not.

For `f64`, whose largest value is about 1.8 × 10³⁰⁸, the same sum gives 709.78: in Python `math.exp(709)` is 8.2 × 10³⁰⁷ and `math.exp(710)` raises `OverflowError`.

For `f16`, whose largest value is 65 504, it gives 11.09: `exp(12)` is already infinite. A logit of 12 is nothing unusual, which is one reason a softmax is kept in `f32` when the rest of a model runs in 16 bits.",
    )
    .hint("ln(3.4 × 10³⁸) = ln 3.4 + 38 × ln 10.")
    .figure(
        fig("fp-softmax"),
        "Three logits: 2s + c, s + c and c. The slider s pulls them apart and c moves all three together, which leaves the true probabilities as they are. Both softmaxes run in `f32`. Raise s slowly and watch the naive table. Then put s back to 1 and move c both ways.",
    )
    .goal(
        "nan",
        "Leave s at 1. Make the naive softmax return NaN while every cell of the stable one stays finite.",
        fig("fp-softmax"),
        "scale=1&naive=nan&stable=ok",
        "At c = 90 the logits are 92, 91 and 90. All three exponentials are ∞, and ∞ ÷ ∞ is NaN three times. At c = −110 the exponentials are all 0, and 0 ÷ 0 is NaN again: an underflow does the same harm as an overflow.

Stop at c = −100 as well. There is no NaN there, and something quieter: the exponentials are subnormal, about 10⁻⁴³, where an `f32` has only a few bits left, and the naive probabilities are right to between two and three digits at best, the smallest to fewer than two. Nothing warns you.

The stable table never changes. Once the largest logit is taken away, the three exponents are 0, −1 and −2, whatever c is.",
    )
    .hint("exp overflows above 88.7. And far below zero, what does exp return?")
    .text(
        "Now the application you will meet first: **mixed precision**. Two 16-bit formats halve a model's memory and its traffic through the memory bus, and they fail in two different ways.

- **`f16`** (IEEE half): 1 sign bit, 5 exponent bits and 10 mantissa bits, so **11 significant bits** with the implicit 1. ε = 2⁻¹⁰ ≈ 0.00098. Its largest value is (2 − 2⁻¹⁰) × 2¹⁵ = 65 504, its smallest normal one 2⁻¹⁴ ≈ 6.1 × 10⁻⁵, and its subnormals end at 2⁻²⁴ ≈ 6 × 10⁻⁸. Fair precision, a tiny range.
- **`bf16`** (bfloat16): 1, 8 and 7 bits, so **8 significant bits**. ε = 2⁻⁷ ≈ 0.0078. It is an `f32` with the low 16 bits cut off, so it keeps the range of `f32`: up to 3.4 × 10³⁸ and down to 2⁻¹²⁶ ≈ 1.2 × 10⁻³⁸. A huge range, two to three digits.

**Precision: the update that vanishes.** Gradient descent computes `w ← w − lr·g`. On a weight near 1 the update registers only if it is more than half the gap to the weight's neighbour: going up from 1, more than 2⁻⁸ ≈ 0.0039 in `bf16`, 2⁻¹¹ ≈ 0.00049 in `f16`, 2⁻²⁴ ≈ 6 × 10⁻⁸ in `f32`. (Going down it is half that, since the gap below 1 is half as wide.) A learning rate of 10⁻³ times a gradient of 10⁻² is 10⁻⁵: invisible to both 16-bit formats, at every step, for ever. So mixed-precision training keeps the **master weights in `f32`**. In PyTorch, `torch.autocast` runs the matrix products and convolutions of the forward pass in 16 bits, while the parameters and the optimiser's update of them stay `f32`.

**Range: the gradient that underflows.** `f16` has a second problem, which `bf16` does not have. In the backward pass the gradients themselves are computed in 16 bits, and gradients are often tiny. An `f16` rounds anything under 2⁻²⁵ ≈ 3 × 10⁻⁸ to 0, and under 2⁻¹⁴ it is subnormal, with fewer than 11 bits. A gradient of zero is not a small update: it stops everything upstream of it.

The fix is **loss scaling**. Multiply the loss by a large factor S before the backward pass. By the chain rule every gradient is S times larger, out of reach of the underflow. Then divide by S, in `f32`, before the optimiser uses them:

```python
scaler = torch.amp.GradScaler()
with torch.autocast(device_type=\"cuda\", dtype=torch.float16):
    loss = loss_fn(model(x), y)
scaler.scale(loss).backward()  # the gradients of S × loss
scaler.step(optimizer)  # unscales; skips the step if a gradient is inf or NaN
scaler.update()  # adapts S
```

S cannot simply be huge, because a scaled gradient above 65 504 overflows. So the scaler adapts: it starts at 65 536, halves S after a step that produced an infinity or a NaN, and doubles it again after a long run of clean steps.",
    )
    .figure(
        fig("fp-update"),
        "A weight, a format, and one update added to it 1 000 times over. The ruler shows the floats just above the weight and where weight + update falls among them. This is a weight of 1 in `bf16`. Make the update smaller, one power of two at a time, and watch the bar. Then try the other formats.",
    )
    .goal(
        "moves",
        "The weight is 1, stored in `bf16`, and an update of 2⁻¹² is lost on it. Find the smallest update on the slider that still changes the weight.",
        fig("fp-update").set("format", "bf16").set("u", -12),
        "format=bf16&w=0&smallest=1",
        "2⁻⁷ = 0.0078125, exactly one ulp of 1 in `bf16`. One stop lower, 2⁻⁸ is exactly half an ulp: a tie, which goes to the neighbour with the even mantissa, and that is 1 itself. Between the stops the line is sharp: 1 + 0.0039 stays 1, and 1 + 0.004 becomes 1.0078125, nearly twice what was asked for.

Now read the bar. Even at 2⁻⁷ only 128 of the 1 000 updates are applied. After 128 steps the weight is 2, where the ulp doubles to 2⁻⁶. The update is a tie again and the weight never moves after that: 872 updates are lost, and it ends at 2 where exact arithmetic ends at 8.8125. In `f32` all 1 000 arrive.",
    )
    .hint("One ulp of 1 in `bf16` is ε = 2⁻⁷. What happens to an update of exactly half an ulp?")
    .number(
        "scale",
        "A gradient is 2⁻³⁰, about 10⁻⁹. In `f16` it is stored as 0 (set the figure to `f16` and an update of 2⁻³⁰). The loss is scaled by S = 2ᵏ. What is the smallest k for which the scaled gradient is a normal `f16`, that is, at least 2⁻¹⁴?",
        16.0,
        "",
        "2⁻³⁰ × 2ᵏ ≥ 2⁻¹⁴ needs k ≥ 16, so S = 2¹⁶ = 65 536: the value PyTorch's scaler starts from. The scaled gradient 2⁻¹⁴ has all 11 bits, and dividing by S afterwards, in `f32`, gives back 2⁻³⁰ exactly, because `f32` reaches down to 2⁻¹²⁶.

Python's standard library can round to `f16` for you, with the `struct` format `e`:

```python
>>> import struct
>>> half = lambda x: struct.unpack('e', struct.pack('e', x))[0]
>>> half(1e-8), half(1e-8 * 65536)
(0.0, 0.0006551742553710938)
```

`bf16` needs none of this. Its smallest normal value is 2⁻¹²⁶, like that of `f32`, so a gradient of 2⁻³⁰ is stored as it is. What `bf16` cannot do is *add* it to a weight, and that is the other failure, the one the `f32` master weights are for.",
    )
    .hint("Powers of two multiply by adding exponents: −30 + k must reach −14.")
    .with(fig("fp-update").set("format", "f16").set("u", -30))
    .text(
        "Three things change floating-point results without a change to your source.

**FMA.** A fused multiply-add computes a × b + c with **one** rounding at the end, where separate instructions round twice. It is faster and usually more accurate, and it is a different result:

```rust
let x = 0.1_f32;
let p = x * x; // rounded once
assert_eq!(x * x - p, 0.0); // the same rounded product, twice
assert_eq!(x.mul_add(x, -p), -4.0978193e-10); // the exact product, less the rounded one
```

Rust fuses only where you write `mul_add`. A C compiler may fuse `a * b + c` by itself: on this course's ARM server, `gcc -O2` compiles that expression to a single `fmadd`. The same C source built for the x86-64 baseline, which has no FMA instruction, rounds twice. Neither is a bug, and the last bits of a dot product differ between the two.

**Fast math.** `-ffast-math`, in gcc and clang, lets the compiler treat floats as real numbers: regroup sums and products, turn x ÷ y into x × (1 ÷ y), assume that no NaN and no infinity ever occurs, and ignore the sign of zero. That is the leave a vectorised sum needs, and it is given to the whole program, including code that relied on the rules. Rust has no such switch. As *Vectorisation: what the compiler does and what stops it* showed, you regroup by hand, or mark single operations with `algebraic_add` and its relatives.

**Subnormals.** Below the smallest normal number, 2⁻¹²⁶ in `f32`, the format goes on with fewer and fewer bits. On some processors, Intel's x86 cores among them, an operation that produces or consumes a subnormal (a multiplication, above all) can leave the fast path and take on the order of a hundred cycles in place of a handful. Audio code and some ML libraries therefore switch the processor to flush subnormals to zero, which PyTorch offers as `torch.set_flush_denormal(True)`: faster, and once more other bits.",
    )
    .choice(
        "fastmath",
        "You write Kahan's loop in C and build it with `gcc -O2 -ffast-math`. What does the program compute?",
        &[
            "The compensated sum, only faster: fast math drops the checks for NaN and infinity and nothing else",
            "A plain sum: the compiler works out that `(t - sum) - y` is 0 and removes the compensation",
            "The compensated sum, with the terms spread over vector lanes",
            "Nothing that can be predicted: regrouping makes the program undefined behaviour",
        ],
        1,
        "With real numbers, t = sum + y, so (t − sum) − y is 0, always. Fast math allows exactly that reasoning. So `c` is the constant 0, `y` is `x`, and what is left is `sum += x`, which the compiler then vectorises.

On this course's server, adding ten million copies of `0.1f`: built with `gcc -O2`, the plain loop prints 1087937.00 and Kahan's 1000000.00. With `-ffast-math` added, both print 975599.12. The compensation is gone, and the plain sum has changed too, because it now runs in lanes. Other compilers and versions will print other wrong totals.

In Rust this happens only where you ask for it: Kahan's loop written with `algebraic_add` and `algebraic_sub` printed 1005958.56 here, in place of 1000000.

The result is still defined, a float sum in some order, so it is not undefined behaviour. But a compensated sum, and any code that tests `x != x` to find a NaN, must be built with the IEEE rules on.",
    )
    .text(
        r#"Two habits to finish with.

**NaN breaks ordering.** Every comparison with a NaN is false, except `!=`, which is true: a NaN is not less than, equal to or greater than anything, itself included, and code that assumes one of the three must hold goes quietly wrong.

```python
>>> sorted([3.0, float("nan"), 1.0, 2.0])
[3.0, nan, 1.0, 2.0]
>>> max(1.0, float("nan")), max(float("nan"), 1.0)
(1.0, nan)
```

Rust makes you decide. `f32` is `PartialOrd` and not `Ord`, so `v.sort()` does not compile, and `partial_cmp` returns `None` when a NaN is involved. `total_cmp` is the IEEE **total order**, which ranks every bit pattern: negative NaN, −∞, the negative numbers, −0, +0, the positive numbers, +∞, positive NaN.

```rust
let mut v = [3.0_f32, f32::NAN, -0.0, 1.0, f32::NEG_INFINITY, 0.0];
v.sort_by(f32::total_cmp);
// [-inf, -0.0, 0.0, 1.0, 3.0, NaN]
```

**Compare with a tolerance, and choose which.** After all of the above, `==` between computed floats is a test of luck. A **relative** tolerance, |a − b| ≤ rtol × max(|a|, |b|), scales with the numbers and fails next to zero, where nothing is relatively close to 0. An **absolute** one, |a − b| ≤ atol, works next to zero and means nothing for large values. A real test needs both, and the defaults differ:

- `math.isclose(a, b)` has `rel_tol=1e-09` and `abs_tol=0.0`, so `math.isclose(1e-9, 0.0)` is `False`.
- `np.isclose` and `torch.allclose` test |a − b| ≤ atol + rtol × |b|, with `rtol=1e-05` and `atol=1e-08`. So 10⁻⁹ and 0 are close, and so are 10⁻⁹ and 2 × 10⁻⁹, which differ by a factor of two. For small quantities, set `atol` yourself.

Compare an `f32` result with a relative tolerance near 10⁻⁵, not 10⁻⁹: the format holds seven digits, and your calculation kept fewer."#,
    )
    .text(
        "**What you can do now**

- Say what one operation guarantees (the exact result, rounded: a relative error of at most u = 2⁻²⁴ in `f32` and 2⁻⁵³ in `f64`) and which results depend on the order of evaluation.
- Bound the error of a sum, (n − 1)·u in order, log₂ n · u pairwise, 2u compensated, and choose among the three.
- Spot a subtraction of nearly equal numbers, size the damage with log₁₀(|a| ÷ |a − b|) and rewrite it away; tell an unstable algorithm from an ill-conditioned problem.
- Keep `exp` inside its range: softmax and log-sum-exp with the maximum taken away, losses computed from logits.
- Work out, for `f16`, `bf16` and `f32`, whether an update moves a weight, and say why mixed precision keeps `f32` master weights and why `f16` scales the loss.
- Name what FMA, fast math and flushed subnormals change, sort floats that may hold a NaN, and compare with a relative and an absolute tolerance.

Next: Amdahl, Gustafson and the algebra of scaling.",
    )
}

// How the figures write numbers.

/// 2ᵉ as an `f64`, for a normal exponent.
fn two(e: i32) -> f64 {
    f64::from_bits(u64::from((e.clamp(-1022, 1023) + 1023).unsigned_abs()) << 52)
}

/// ⌊log₂|x|⌋ of a normal `f64`.
fn exponent(x: f64) -> i32 {
    i32::try_from((x.to_bits() >> 52) & 0x7ff).unwrap_or(0) - 1023
}

/// A whole number as superscript digits, with its sign: "⁻⁸".
fn sup(n: i32) -> String {
    let digits = superscript(n.unsigned_abs());
    if n < 0 {
        format!("⁻{digits}")
    } else {
        digits
    }
}

/// "2⁻⁸".
fn pow2(e: i32) -> String {
    format!("2{}", sup(e))
}

/// A number written with a point, without the zeros at its end.
fn trimmed(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

/// `x` to `digits` significant digits: written out between 10⁻⁴ and 10⁶,
/// and as m × 10ⁿ outside.
fn sig(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "∞" } else { "−∞" }.to_owned();
    }
    if x == 0.0 {
        return "0".to_owned();
    }
    let text = format!("{:.*e}", digits.saturating_sub(1), x);
    let (mantissa, power) = text.split_once('e').unwrap_or((text.as_str(), "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let out = if (-4..6).contains(&power) {
        let places = i32::try_from(digits).unwrap_or(1) - 1 - power;
        let places = usize::try_from(places).unwrap_or(0);
        trimmed(&format!("{x:.places$}"))
    } else {
        format!("{} × 10{}", trimmed(mantissa), sup(power))
    };
    out.replace('-', "−")
}

/// Digits with thin spaces between the thousands of the whole part, and
/// a true minus sign: "−1 002 001.7".
fn spaced(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("−", rest),
        None => ("", text),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (rest, None),
    };
    let whole = whole
        .parse::<u128>()
        .map_or_else(|_| whole.to_owned(), grouped);
    match fraction {
        Some(fraction) => format!("{sign}{whole}.{fraction}"),
        None => format!("{sign}{whole}"),
    }
}

/// An `f32` as it is best read: every digit when it is a whole number,
/// and otherwise the shortest digits that name this float and no other.
fn show32(v: f32) -> String {
    if v.is_nan() {
        "NaN".to_owned()
    } else if v.is_infinite() {
        if v > 0.0 { "∞" } else { "−∞" }.to_owned()
    } else if v == 0.0 {
        "0".to_owned()
    } else if v.fract() == 0.0 {
        spaced(&format!("{v:.0}"))
    } else {
        spaced(&format!("{v}"))
    }
}

/// An `f64` in the same way.
fn show64(v: f64) -> String {
    if v.is_nan() {
        "NaN".to_owned()
    } else if v.is_infinite() {
        if v > 0.0 { "∞" } else { "−∞" }.to_owned()
    } else if v == 0.0 {
        "0".to_owned()
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        spaced(&format!("{v:.0}"))
    } else {
        spaced(&format!("{v}"))
    }
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: i32, max: i32) -> i32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as i32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: i32, (min, max): (i32, i32)) -> i32 {
    i32::try_from(spec.whole(name, i64::from(default))).map_or(default, |v| v.clamp(min, max))
}

/// The gap from |x| to the next larger `f32`: one unit in its last place.
fn ulp32(x: f32) -> f64 {
    let x = x.abs();
    f64::from(f32::from_bits(x.to_bits() + 1)) - f64::from(x)
}

/// The significant bits of an `f32`.
const BITS32: u32 = 24;
/// The decimal digits those bits are worth: 24 × log₁₀ 2.
const DIGITS32: f64 = 24.0 * std::f64::consts::LOG10_2;

// Adding a series up.

/// The numbers one after another, as a plain loop adds them.
pub fn in_order(values: &[f32]) -> f32 {
    let mut sum = 0.0_f32;
    for &x in values {
        sum += x;
    }
    sum
}

/// Half and half again: the two halves are summed the same way and then
/// added.
pub fn pairwise(values: &[f32]) -> f32 {
    match values {
        [] => 0.0,
        [x] => *x,
        _ => {
            let (left, right) = values.split_at(values.len() / 2);
            pairwise(left) + pairwise(right)
        }
    }
}

/// Kahan's compensated sum: what each addition loses is carried to the
/// next term.
pub fn kahan(values: &[f32]) -> f32 {
    let mut sum = 0.0_f32;
    let mut c = 0.0_f32; // the error carried so far
    for &x in values {
        let y = x - c; // the term, corrected
        let t = sum + y; // rounds: the low bits of y fall off
        c = (t - sum) - y; // what went in, less what should have
        sum = t;
    }
    sum
}

/// The same numbers with the smallest magnitude first. Equal magnitudes
/// keep their order.
fn by_size(values: &[f32]) -> Vec<f32> {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    sorted
}

/// How many numbers the first figure can add.
const COUNTS: [usize; 11] = [
    10, 30, 100, 300, 1_000, 3_000, 10_000, 30_000, 100_000, 300_000, 1_000_000,
];
/// The big value of the first figure is 2 to a power between these.
const BIG: (i32, i32) = (16, 30);

/// What is added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Series {
    /// n copies of 0.1.
    Tenth,
    /// A big value, then n ones.
    Big,
    /// A big value, n ones, and the big value taken away again.
    Cancel,
}

impl Series {
    const ALL: [Self; 3] = [Self::Tenth, Self::Big, Self::Cancel];

    fn key(self) -> &'static str {
        match self {
            Self::Tenth => "tenth",
            Self::Big => "big",
            Self::Cancel => "cancel",
        }
    }

    /// The numbers, in the order they are given.
    fn values(self, n: usize, big: f32) -> Vec<f32> {
        match self {
            Self::Tenth => vec![0.1; n],
            Self::Big => {
                let mut values = vec![1.0; n + 1];
                values[0] = big;
                values
            }
            Self::Cancel => {
                let mut values = vec![1.0; n + 2];
                values[0] = big;
                values[n + 1] = -big;
                values
            }
        }
    }

    /// Their sum in exact arithmetic. Every case is exact in an `f64`:
    /// whole numbers under 2⁵³, or n times the 24 bits of 0.1.
    fn exact(self, n: usize, big: f32) -> f64 {
        let n = n as f64;
        match self {
            Self::Tenth => n * f64::from(0.1_f32),
            Self::Big => f64::from(big) + n,
            Self::Cancel => n,
        }
    }

    /// The sum of their sizes, |x₁| + |x₂| + ….
    fn sizes(self, n: usize, big: f32) -> f64 {
        let n = n as f64;
        match self {
            Self::Tenth => n * f64::from(0.1_f32),
            Self::Big => f64::from(big) + n,
            Self::Cancel => 2.0 * f64::from(big) + n,
        }
    }
}

/// How it is added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    InOrder,
    Pairwise,
    Kahan,
    Sorted,
}

impl Method {
    const ALL: [Self; 4] = [Self::InOrder, Self::Pairwise, Self::Kahan, Self::Sorted];

    fn key(self) -> &'static str {
        match self {
            Self::InOrder => "order",
            Self::Pairwise => "pairwise",
            Self::Kahan => "kahan",
            Self::Sorted => "sorted",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::InOrder => "In order",
            Self::Pairwise => "Pairwise",
            Self::Kahan => "Kahan",
            Self::Sorted => "Sorted, small first",
        }
    }

    /// The method in a sentence: "added …".
    fn how(self) -> &'static str {
        match self {
            Self::InOrder => "in order",
            Self::Pairwise => "in pairs",
            Self::Kahan => "with Kahan's compensation",
            Self::Sorted => "smallest first",
        }
    }

    fn sum(self, values: &[f32]) -> f32 {
        match self {
            Self::InOrder => in_order(values),
            Self::Pairwise => pairwise(values),
            Self::Kahan => kahan(values),
            Self::Sorted => in_order(&by_size(values)),
        }
    }
}

/// How far `result` is from `rounded`, the float nearest the exact
/// answer, in units of that float's last place.
fn ulps_off(result: f32, rounded: f32) -> f64 {
    (f64::from(result) - f64::from(rounded)) / ulp32(rounded)
}

/// How many of the 24 significant bits an error of `ulps` spoils: an
/// error of 1 ulp the last bit, of 2 or 3 the last two, and so on.
fn bits_wrong(ulps: f64) -> u32 {
    let size = ulps.abs().ceil();
    if size < 1.0 {
        0
    } else if size >= 16_777_216.0 {
        BITS32
    } else {
        (u64::BITS - (size as u64).leading_zeros()).min(BITS32)
    }
}

/// One series of numbers added as `f32` in four ways.
#[derive(Clone, Debug)]
pub struct SumOrder {
    series: Series,
    method: Method,
    /// Which of [`COUNTS`].
    count: usize,
    /// The big value is 2 to this power.
    big: i32,
    /// What each of [`Method::ALL`] makes of the series: worked out when
    /// a control moves, since it is up to a million additions each.
    sums: [f32; 4],
}

impl SumOrder {
    /// `seq` is `tenth`, `big` or `cancel`; `method` is `order`,
    /// `pairwise`, `kahan` or `sorted`; `n` is how many numbers (10 to
    /// 1 000 000) and `big` the power of two of the big value (16 to 30).
    pub fn new(spec: &FigureSpec) -> Self {
        let series = Series::ALL
            .into_iter()
            .find(|s| s.key() == spec.text("seq", "tenth"))
            .unwrap_or(Series::Tenth);
        let method = Method::ALL
            .into_iter()
            .find(|m| m.key() == spec.text("method", "order"))
            .unwrap_or(Method::InOrder);
        let n = usize::try_from(spec.whole("n", 1000)).unwrap_or(1000);
        let count = COUNTS
            .iter()
            .position(|c| *c >= n)
            .unwrap_or(COUNTS.len() - 1);
        let mut figure = Self {
            series,
            method,
            count,
            big: whole(spec, "big", 24, BIG),
            sums: [0.0; 4],
        };
        figure.work_out();
        figure
    }

    fn work_out(&mut self) {
        let values = self.series.values(self.n(), self.big_value());
        self.sums = Method::ALL.map(|method| method.sum(&values));
    }

    fn n(&self) -> usize {
        COUNTS[self.count]
    }

    fn big_value(&self) -> f32 {
        two(self.big) as f32
    }

    fn exact(&self) -> f64 {
        self.series.exact(self.n(), self.big_value())
    }

    /// The float nearest the exact sum: the best any method can return.
    fn rounded(&self) -> f32 {
        self.exact() as f32
    }

    /// The sum of the sizes over the size of the sum: how much the
    /// series magnifies a relative error.
    fn condition(&self) -> f64 {
        self.series.sizes(self.n(), self.big_value()) / self.exact().abs()
    }

    fn sum_of(&self, method: Method) -> f32 {
        self.sums[Method::ALL.iter().position(|m| *m == method).unwrap_or(0)]
    }

    fn off(&self, method: Method) -> f64 {
        ulps_off(self.sum_of(method), self.rounded())
    }

    /// Whether the chosen method returned the big value alone: every
    /// one was absorbed.
    fn absorbed(&self) -> bool {
        self.series == Series::Big && self.sum_of(self.method) == self.big_value()
    }

    fn headline(&self) -> String {
        let n = grouped(self.n() as u128);
        let big = pow2(self.big);
        match self.series {
            Series::Tenth => format!("{n} copies of 0.1"),
            Series::Big => format!("{big} = {}, then {n} ones", show32(self.big_value())),
            Series::Cancel => format!("{big}, then {n} ones, then −{big}"),
        }
    }

    /// How far a method is off, in words.
    fn verdict(&self, method: Method) -> String {
        let off = self.off(method);
        if off == 0.0 {
            return "correctly rounded".to_owned();
        }
        format!(
            "{} ulp too {} · {}",
            spaced(&trimmed(&format!("{:.1}", off.abs()))),
            if off < 0.0 { "low" } else { "high" },
            counted(bits_wrong(off) as usize, "bit wrong", "bits wrong")
        )
    }
}

impl Figure for SumOrder {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 15.0),
            "lf-mid lf-small lf-muted",
            &format!("{}, added as f32", self.headline()),
        );
        let facts = [
            (
                "exact sum",
                spaced(&trimmed(&format!("{:.7}", self.exact()))),
            ),
            ("nearest f32 to it", show32(self.rounded())),
            ("sum of sizes ÷ size of sum", sig(self.condition(), 3)),
        ];
        for (row, (name, value)) in facts.iter().enumerate() {
            let y = 34.0 + 17.0 * row as f64;
            svg.text((10.0, y), "lf-small lf-muted", name);
            svg.text((390.0, y), "lf-end lf-small lf-mono", value);
        }
        for (row, method) in Method::ALL.into_iter().enumerate() {
            let top = 80.0 + 54.0 * row as f64;
            let chosen = method == self.method;
            svg.rect(
                (6.0, top, 388.0, 48.0),
                6.0,
                if chosen {
                    "lf-soft lf-chosen"
                } else {
                    "lf-box"
                },
            );
            svg.text(
                (16.0, top + 19.0),
                if chosen { "lf-bold" } else { "" },
                method.name(),
            );
            svg.text(
                (384.0, top + 19.0),
                "lf-end lf-mono",
                &show32(self.sum_of(method)),
            );
            let off = self.off(method);
            let bits = bits_wrong(off);
            svg.rect((16.0, top + 29.0, 120.0, 9.0), 3.0, "lf-box");
            if bits > 0 {
                svg.rect(
                    (
                        16.0,
                        top + 29.0,
                        120.0 * f64::from(bits) / f64::from(BITS32),
                        9.0,
                    ),
                    3.0,
                    if bits >= 12 {
                        "lf-fill-bad"
                    } else {
                        "lf-fill-warn"
                    },
                );
            }
            svg.text(
                (384.0, top + 38.0),
                if off == 0.0 {
                    "lf-end lf-small lf-good"
                } else if bits >= 12 {
                    "lf-end lf-small lf-bad"
                } else {
                    "lf-end lf-small lf-warn"
                },
                &self.verdict(method),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "seq",
                "Numbers",
                &["n × 0.1", "big, then ones", "big, ones, −big"],
                Series::ALL
                    .iter()
                    .position(|s| *s == self.series)
                    .unwrap_or(0),
            ),
            pick(
                "method",
                "Added",
                &["In order", "Pairwise", "Kahan", "Sorted"],
                Method::ALL
                    .iter()
                    .position(|m| *m == self.method)
                    .unwrap_or(0),
            ),
            slider(
                "n",
                "How many",
                (0.0, (COUNTS.len() - 1) as f64, 1.0),
                self.count as f64,
                grouped(self.n() as u128),
            ),
            slider(
                "big",
                "Big value",
                (f64::from(BIG.0), f64::from(BIG.1), 1.0),
                f64::from(self.big),
                format!("{} = {}", pow2(self.big), show32(self.big_value())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(series) = action.picked("seq") {
            self.series = Series::ALL[series.min(Series::ALL.len() - 1)];
        } else if let Some(method) = action.picked("method") {
            self.method = Method::ALL[method.min(Method::ALL.len() - 1)];
            return;
        } else if let Some(count) = action.set("n") {
            self.count = stop(count, 0, COUNTS.len() as i32 - 1).unsigned_abs() as usize;
        } else if let Some(big) = action.set("big") {
            self.big = stop(big, BIG.0, BIG.1);
        } else {
            return;
        }
        self.work_out();
    }

    fn readout(&self) -> String {
        let chosen = self.sum_of(self.method);
        let off = self.off(self.method);
        let judged = if off == 0.0 {
            "which is the correctly rounded sum".to_owned()
        } else {
            format!(
                "which is {} ulp {} the correctly rounded sum {}",
                spaced(&trimmed(&format!("{:.1}", off.abs()))),
                if off < 0.0 { "below" } else { "above" },
                show32(self.rounded())
            )
        };
        let others: Vec<String> = Method::ALL
            .into_iter()
            .filter(|m| *m != self.method)
            .map(|m| format!("{} gives {}", m.how(), show32(self.sum_of(m))))
            .collect();
        format!(
            "{}, added {} as f32, come to {}, {judged}{}; adding {}.",
            self.headline(),
            self.method.how(),
            show32(chosen),
            if self.absorbed() {
                ", so every one of the ones was absorbed"
            } else {
                ""
            },
            others.join(", "),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "seq" => want == self.series.key(),
            "method" => want == self.method.key(),
            "n" => want.parse() == Ok(self.n()),
            "big" => want.parse() == Ok(self.big),
            "absorbed" => (want == "1") == self.absorbed(),
            "rounded" => (want == "1") == (self.off(self.method) == 0.0),
            _ => false,
        })
    }
}

// One formula, two ways.

/// The stops of x in the second figure: half a decade each, from 10⁻⁹
/// to 10⁹.
const X_STOPS: (i32, i32) = (-18, 18);

/// The x at a stop: 1, 3, 10, 30, … upwards from stop 0, and 0.3, 0.1,
/// 0.03, … downwards. Each is the `f32` nearest the decimal number,
/// made by one exact conversion or one correctly rounded division.
fn x_at(stop: i32) -> f32 {
    let decade = stop.div_euclid(2);
    let lead: u64 = if stop.rem_euclid(2) == 0 { 1 } else { 3 };
    let power = 10_u64.pow(decade.unsigned_abs());
    if decade >= 0 {
        (lead * power) as f32
    } else {
        lead as f32 / power as f32
    }
}

/// A formula that subtracts nearly equal numbers, and its rewriting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Formula {
    /// (1 + x) − 1: what `ln(1 + x)` starts with.
    OnePlus,
    /// √(x + 1) − √x.
    Roots,
    /// The variance of x, x + 1 and x + 2.
    Variance,
    /// The squared distance between x and x + 1.
    Distance,
}

impl Formula {
    const ALL: [Self; 4] = [Self::OnePlus, Self::Roots, Self::Variance, Self::Distance];

    fn key(self) -> &'static str {
        match self {
            Self::OnePlus => "one",
            Self::Roots => "roots",
            Self::Variance => "var",
            Self::Distance => "dist",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::OnePlus => "the first step of ln(1 + x)",
            Self::Roots => "the difference of two square roots",
            Self::Variance => "the variance of v = x, x + 1, x + 2",
            Self::Distance => "the squared distance from x to x + 1",
        }
    }

    fn naive(self) -> &'static str {
        match self {
            Self::OnePlus => "(1 + x) − 1",
            Self::Roots => "√(x + 1) − √x",
            Self::Variance => "mean(v²) − mean(v)²",
            Self::Distance => "x² + (x + 1)² − 2·x·(x + 1)",
        }
    }

    fn stable(self) -> &'static str {
        match self {
            Self::OnePlus => "x",
            Self::Roots => "1 ÷ (√(x + 1) + √x)",
            Self::Variance => "mean((v − mean(v))²)",
            Self::Distance => "((x + 1) − x)²",
        }
    }
}

/// A formula worked out both ways at one x.
#[derive(Clone, Copy, Debug)]
struct Worked {
    /// As first written, in `f32`.
    naive: f32,
    /// Rewritten, in `f32`.
    stable: f32,
    /// The value of the formula for the real number x.
    truth: f64,
    /// The two numbers the naive form subtracts last.
    operands: (f32, f32),
    /// Whether the readings x, x + 1 (and x + 2 where it is used) are
    /// still one apart once they are stored as `f32`. Past 2²⁴ they are
    /// not: the data are rounded before any formula runs.
    stored: bool,
}

fn work(formula: Formula, x: f32) -> Worked {
    let wide = f64::from(x);
    let next = x + 1.0;
    let further = |reading: f32, by: f64| (f64::from(reading) - wide - by).abs() < 1e-6;
    let next_stored = further(next, 1.0);
    match formula {
        Formula::OnePlus => Worked {
            naive: next - 1.0,
            stable: x,
            truth: wide,
            operands: (next, 1.0),
            stored: true,
        },
        Formula::Roots => Worked {
            naive: next.sqrt() - x.sqrt(),
            stable: 1.0 / (next.sqrt() + x.sqrt()),
            truth: 1.0 / ((wide + 1.0).sqrt() + wide.sqrt()),
            operands: (next.sqrt(), x.sqrt()),
            stored: next_stored,
        },
        Formula::Variance => {
            let v = [x, next, x + 2.0];
            let mean = (v[0] + v[1] + v[2]) / 3.0;
            let squares = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) / 3.0;
            let apart = v.map(|value| (value - mean) * (value - mean));
            Worked {
                naive: squares - mean * mean,
                stable: (apart[0] + apart[1] + apart[2]) / 3.0,
                truth: 2.0 / 3.0,
                operands: (squares, mean * mean),
                stored: next_stored && further(v[2], 2.0),
            }
        }
        Formula::Distance => {
            let (a, b) = (x, next);
            Worked {
                naive: a * a + b * b - 2.0 * a * b,
                stable: (b - a) * (b - a),
                truth: 1.0,
                operands: (a * a + b * b, 2.0 * a * b),
                stored: next_stored,
            }
        }
    }
}

/// How many decimal digits of `got` agree with `truth`: 0 when the error
/// is as large as the value, 7.2 when `got` is the nearest `f32`.
fn correct_digits(got: f32, truth: f64) -> f64 {
    let error = (f64::from(got) - truth).abs();
    if !error.is_finite() {
        return 0.0;
    }
    if error == 0.0 {
        return DIGITS32;
    }
    (-(error / truth.abs()).log10()).clamp(0.0, DIGITS32)
}

/// How many leading decimal digits of a and b agree, and so cancel in
/// a − b: log₁₀(|a| ÷ |a − b|).
fn digits_cancelled(a: f32, b: f32) -> f64 {
    let (a, b) = (f64::from(a), f64::from(b));
    let apart = (a - b).abs();
    if apart == 0.0 {
        return DIGITS32;
    }
    (a.abs().max(b.abs()) / apart).log10().clamp(0.0, DIGITS32)
}

/// A formula computed as first written and rewritten, in `f32`.
#[derive(Clone, Debug)]
pub struct Cancel {
    formula: Formula,
    /// Which x: see [`x_at`].
    at: i32,
}

impl Cancel {
    /// `f` is `one`, `roots`, `var` or `dist`; `stop` is the x, in half
    /// decades from 1 (−18 to 18: 4 is 100, 6 is 1 000).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            formula: Formula::ALL
                .into_iter()
                .find(|f| f.key() == spec.text("f", "roots"))
                .unwrap_or(Formula::Roots),
            at: whole(spec, "stop", 4, X_STOPS),
        }
    }

    fn x(&self) -> f32 {
        x_at(self.at)
    }

    fn worked(&self) -> Worked {
        work(self.formula, self.x())
    }

    /// The correct digits of the naive and of the rewritten form.
    fn digits(&self) -> (f64, f64) {
        let worked = self.worked();
        (
            correct_digits(worked.naive, worked.truth),
            correct_digits(worked.stable, worked.truth),
        )
    }

    fn x_text(&self) -> String {
        let x = self.x();
        if x >= 0.001 {
            show32(x)
        } else {
            sig(f64::from(x), 1)
        }
    }

    fn draw_form(svg: &mut Svg, top: f64, (name, formula): (&str, &str), value: f32, digits: f64) {
        svg.rect((6.0, top, 388.0, 68.0), 6.0, "lf-box");
        svg.text((16.0, top + 19.0), "lf-bold", name);
        svg.text((384.0, top + 19.0), "lf-end lf-small lf-mono", formula);
        svg.text(
            (16.0, top + 39.0),
            "lf-mono",
            &format!("= {}", show32(value)),
        );
        svg.rect((16.0, top + 49.0, 190.0, 10.0), 3.0, "lf-soft");
        let (fill, text) = if digits >= 6.5 {
            ("lf-fill-good", "lf-end lf-small lf-good")
        } else if digits >= 3.0 {
            ("lf-fill-warn", "lf-end lf-small lf-warn")
        } else {
            ("lf-fill-bad", "lf-end lf-small lf-bad")
        };
        if digits > 0.0 {
            svg.rect(
                (16.0, top + 49.0, 190.0 * digits / DIGITS32, 10.0),
                3.0,
                fill,
            );
        }
        svg.text((384.0, top + 58.0), text, &digits_text(digits));
    }
}

/// "5.1 of 7.2 digits right".
fn digits_text(digits: f64) -> String {
    if digits <= 0.0 {
        "no digit right".to_owned()
    } else if digits >= DIGITS32 {
        format!("all {DIGITS32:.1} digits right")
    } else {
        format!("{digits:.1} of {DIGITS32:.1} digits right")
    }
}

impl Figure for Cancel {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let worked = self.worked();
        let (naive, stable) = self.digits();
        let mut svg = Svg::new();
        svg.text(
            (200.0, 15.0),
            "lf-mid lf-small lf-muted",
            &format!("{}, in f32", self.formula.about()),
        );
        svg.text(
            (200.0, 38.0),
            "lf-mid lf-big",
            &format!("x = {}", self.x_text()),
        );
        Self::draw_form(
            &mut svg,
            48.0,
            ("Naive", self.formula.naive()),
            worked.naive,
            naive,
        );
        Self::draw_form(
            &mut svg,
            122.0,
            ("Rewritten", self.formula.stable()),
            worked.stable,
            stable,
        );
        svg.text((10.0, 210.0), "lf-small lf-muted", "true value");
        svg.text(
            (390.0, 210.0),
            "lf-end lf-small lf-mono",
            &sig(worked.truth, 8),
        );
        let (a, b) = worked.operands;
        svg.text(
            (10.0, 228.0),
            "lf-small lf-muted",
            "the naive form subtracts last",
        );
        svg.text(
            (200.0, 245.0),
            "lf-mid lf-small lf-mono",
            &format!("{} − {}", show32(a), show32(b)),
        );
        let cancelled = digits_cancelled(a, b);
        svg.text(
            (200.0, 263.0),
            "lf-mid lf-small",
            &if a == b {
                "the two are the same float: every digit cancels".to_owned()
            } else {
                format!("their first {cancelled:.1} digits agree and cancel, of {DIGITS32:.1}")
            },
        );
        if !worked.stored {
            svg.text(
                (200.0, 281.0),
                "lf-mid lf-small lf-warn",
                "x + 1 is not an f32 here: the readings were rounded first",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "f",
                "Formula",
                &["(1+x)−1", "√ − √", "Variance", "Distance²"],
                Formula::ALL
                    .iter()
                    .position(|f| *f == self.formula)
                    .unwrap_or(0),
            ),
            slider(
                "x",
                "x",
                (f64::from(X_STOPS.0), f64::from(X_STOPS.1), 1.0),
                f64::from(self.at),
                self.x_text(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(formula) = action.picked("f") {
            self.formula = Formula::ALL[formula.min(Formula::ALL.len() - 1)];
        }
        if let Some(at) = action.set("x") {
            self.at = stop(at, X_STOPS.0, X_STOPS.1);
        }
    }

    fn readout(&self) -> String {
        let worked = self.worked();
        let (naive, stable) = self.digits();
        format!(
            "At x = {} the naive {} gives {} in f32, with {}, and the rewritten {} gives {}, with {}; the true value is {}{}.",
            self.x_text(),
            self.formula.naive(),
            show32(worked.naive),
            digits_text(naive),
            self.formula.stable(),
            show32(worked.stable),
            digits_text(stable),
            sig(worked.truth, 8),
            if worked.stored {
                ""
            } else {
                ", and x + 1 is not an f32 here, so the readings were rounded before any formula ran"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (naive, stable) = self.digits();
        all_wanted(goal, |key, want| match key {
            "f" => want == self.formula.key(),
            "stop" => want.parse() == Ok(self.at),
            "none" => (want == "1") == (naive <= 0.0),
            "fine" => (want == "1") == (stable >= 6.5),
            _ => false,
        })
    }
}

// Softmax, as the formula reads and with the maximum taken away.

/// A softmax of three logits: the exponentials, the probabilities and
/// the loss −ln p for each class.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Soft {
    exp: [f32; 3],
    p: [f32; 3],
    loss: [f32; 3],
}

/// As the formula reads: exp(z) ÷ Σ exp(z), and the loss as −ln of it.
fn naive_softmax(z: [f32; 3]) -> Soft {
    let exp = z.map(f32::exp);
    let sum = exp[0] + exp[1] + exp[2];
    let p = exp.map(|e| e / sum);
    Soft {
        exp,
        p,
        loss: p.map(|p| -p.ln()),
    }
}

/// With the largest logit taken away first, and the loss from the
/// logits: (max − z) + ln Σ exp(z − max).
fn stable_softmax(z: [f32; 3]) -> Soft {
    let max = z[0].max(z[1]).max(z[2]);
    let exp = z.map(|v| (v - max).exp());
    let sum = exp[0] + exp[1] + exp[2];
    Soft {
        exp,
        p: exp.map(|e| e / sum),
        loss: z.map(|v| (max - v) + sum.ln()),
    }
}

impl Soft {
    fn finite(&self) -> bool {
        self.p.iter().chain(&self.loss).all(|v| v.is_finite())
    }
}

/// The spread s and the shift c of the third figure's logits.
const SCALE: (i32, i32) = (1, 60);
const SHIFT: (i32, i32) = (-200, 200);

/// Three logits through both softmaxes, in `f32`.
#[derive(Clone, Debug)]
pub struct Softmax {
    /// s: the logits are 2s + c, s + c and c.
    scale: i32,
    /// c, a multiple of 10.
    shift: i32,
}

impl Softmax {
    /// `scale` is s (1 to 60) and `shift` is c (−200 to 200, in tens).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            scale: whole(spec, "scale", 1, SCALE),
            shift: whole(spec, "shift", 0, SHIFT) / 10 * 10,
        }
    }

    fn logits(&self) -> [f32; 3] {
        [
            2 * self.scale + self.shift,
            self.scale + self.shift,
            self.shift,
        ]
        .map(|z| z as f32)
    }

    fn naive(&self) -> Soft {
        naive_softmax(self.logits())
    }

    fn stable(&self) -> Soft {
        stable_softmax(self.logits())
    }

    /// `nan` when a naive probability is NaN, `inf` when only a loss is
    /// infinite, else `ok`.
    fn naive_state(&self) -> &'static str {
        let naive = self.naive();
        if naive.p.iter().any(|p| p.is_nan()) {
            "nan"
        } else if naive.loss.iter().any(|l| !l.is_finite()) {
            "inf"
        } else {
            "ok"
        }
    }

    /// What went wrong in the naive form, in a line.
    fn naive_story(&self) -> String {
        let z = self.logits();
        let naive = self.naive();
        if naive.exp.iter().any(|e| e.is_infinite()) {
            format!(
                "naive: exp({}) overflows to ∞, and ∞ ÷ ∞ is NaN",
                show32(z[0])
            )
        } else if naive.exp.iter().all(|e| *e == 0.0) {
            "naive: every exp underflows to 0, and 0 ÷ 0 is NaN".to_owned()
        } else if naive.loss.iter().any(|l| l.is_infinite()) {
            "naive: a probability underflowed to 0, and −ln 0 is ∞".to_owned()
        } else if naive.exp.iter().any(|e| *e > 0.0 && *e < f32::MIN_POSITIVE) {
            "naive: finite, but the exps are subnormal, with few bits left".to_owned()
        } else {
            "naive: every cell is finite here".to_owned()
        }
    }

    fn draw_table(svg: &mut Svg, top: f64, heads: [&str; 5], rows: [[String; 4]; 3]) {
        const ENDS: [f64; 4] = [64.0, 176.0, 284.0, 390.0];
        svg.text((10.0, top), "lf-bold", heads[0]);
        for (head, end) in heads[1..].iter().zip(ENDS) {
            svg.text((end, top + 17.0), "lf-end lf-tiny lf-muted", head);
        }
        for (row, cells) in rows.iter().enumerate() {
            let y = top + 34.0 + 17.0 * row as f64;
            for (cell, end) in cells.iter().zip(ENDS) {
                let class = if cell.contains("NaN") || cell.contains('∞') {
                    "lf-end lf-small lf-mono lf-bad lf-bold"
                } else {
                    "lf-end lf-small lf-mono"
                };
                svg.text((end, y), class, cell);
            }
        }
    }
}

impl Figure for Softmax {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let z = self.logits();
        let (naive, stable) = (self.naive(), self.stable());
        let max = z[0].max(z[1]).max(z[2]);
        let mut svg = Svg::new();
        svg.text(
            (200.0, 15.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "logits 2s + c, s + c and c, with s = {} and c = {}, in f32",
                self.scale,
                show32(self.shift as f32)
            ),
        );
        let row = |soft: &Soft, first: [f32; 3]| {
            [0, 1, 2].map(|i| {
                [
                    show32(first[i]),
                    sig(f64::from(soft.exp[i]), 3),
                    sig(f64::from(soft.p[i]), 3),
                    sig(f64::from(soft.loss[i]), 4),
                ]
            })
        };
        Self::draw_table(
            &mut svg,
            38.0,
            ["Naive", "z", "exp(z)", "p", "loss −ln p"],
            row(&naive, z),
        );
        Self::draw_table(
            &mut svg,
            130.0,
            ["Stable", "z − max", "exp(z − max)", "p", "loss from logits"],
            row(&stable, z.map(|v| v - max)),
        );
        svg.text(
            (200.0, 220.0),
            if self.naive_state() == "ok" {
                "lf-mid lf-small"
            } else {
                "lf-mid lf-small lf-bad"
            },
            &self.naive_story(),
        );
        svg.text(
            (200.0, 237.0),
            "lf-mid lf-small lf-good",
            "stable: the largest exp is exactly 1, so nothing overflows",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "scale",
                "Spread s",
                (f64::from(SCALE.0), f64::from(SCALE.1), 1.0),
                f64::from(self.scale),
                self.scale.to_string(),
            ),
            slider(
                "shift",
                "Shift c",
                (f64::from(SHIFT.0), f64::from(SHIFT.1), 10.0),
                f64::from(self.shift),
                show32(self.shift as f32),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(scale) = action.set("scale") {
            self.scale = stop(scale, SCALE.0, SCALE.1);
        }
        if let Some(shift) = action.set("shift") {
            self.shift = stop(shift / 10.0, SHIFT.0 / 10, SHIFT.1 / 10) * 10;
        }
    }

    fn readout(&self) -> String {
        let z = self.logits();
        let (naive, stable) = (self.naive(), self.stable());
        let list = |values: [f32; 3], digits: usize| {
            let [a, b, c] = values.map(|v| sig(f64::from(v), digits));
            format!("{a}, {b} and {c}")
        };
        format!(
            "With logits {}, {} and {}, the naive softmax in f32 gives the probabilities {} ({}), and the stable one gives {} with losses {}.",
            show32(z[0]),
            show32(z[1]),
            show32(z[2]),
            list(naive.p, 3),
            self.naive_story().trim_start_matches("naive: "),
            list(stable.p, 3),
            list(stable.loss, 4),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "naive" => want == self.naive_state(),
            "stable" => (want == "ok") == self.stable().finite(),
            "scale" => want.parse() == Ok(self.scale),
            "shift" => want.parse() == Ok(self.shift),
            _ => false,
        })
    }
}

// A weight, an update and a format.

/// A binary floating-point format, by its sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Format {
    name: &'static str,
    /// Its significant bits, the implicit leading 1 among them.
    bits: i32,
    /// The exponents of its smallest and its largest normal numbers.
    exponents: (i32, i32),
}

/// IEEE half precision: 5 exponent bits and 10 mantissa bits.
const F16: Format = Format {
    name: "f16",
    bits: 11,
    exponents: (-14, 15),
};
/// bfloat16: the 8 exponent bits of an `f32` and 7 mantissa bits.
const BF16: Format = Format {
    name: "bf16",
    bits: 8,
    exponents: (-126, 127),
};
const F32: Format = Format {
    name: "f32",
    bits: 24,
    exponents: (-126, 127),
};
const F64: Format = Format {
    name: "f64",
    bits: 53,
    exponents: (-1022, 1023),
};
const FORMATS: [Format; 4] = [F16, BF16, F32, F64];

impl Format {
    /// The gap between this format's numbers at the size of `x`.
    fn ulp(self, x: f64) -> f64 {
        two(exponent(x).max(self.exponents.0) - (self.bits - 1))
    }

    /// The gap from 1 to the next number.
    fn epsilon(self) -> f64 {
        two(1 - self.bits)
    }

    /// The largest finite number: (2 − ε) × 2 to the largest exponent.
    fn largest(self) -> f64 {
        (2.0 - self.epsilon()) * two(self.exponents.1)
    }

    /// The exponent of the smallest subnormal number: one unit in the
    /// last place of the smallest normal one.
    fn smallest_exponent(self) -> i32 {
        self.exponents.0 - (self.bits - 1)
    }

    /// `x` rounded to the nearest number of this format, a tie going to
    /// the even one: the format's own gap is found from the exponent,
    /// and x is rounded to a whole number of gaps. `x` must be zero or a
    /// normal `f64`.
    fn round(self, x: f64) -> f64 {
        if x == 0.0 || !x.is_finite() || self.bits >= F64.bits {
            return x;
        }
        let gap = self.ulp(x);
        let rounded = (x / gap).round_ties_even() * gap;
        if rounded.abs() > self.largest() {
            f64::INFINITY.copysign(x)
        } else {
            rounded
        }
    }

    /// a + b in this format. For `f32` and `f64` it is the processor's
    /// own addition; for the 16-bit formats the sum is taken in `f64`,
    /// where it is exact for numbers this close in size, and rounded.
    fn add(self, a: f64, b: f64) -> f64 {
        if self == F32 {
            f64::from(a as f32 + b as f32)
        } else if self == F64 {
            a + b
        } else {
            self.round(a + b)
        }
    }

    /// `x` as this format stores it.
    fn store(self, x: f64) -> f64 {
        if self == F32 {
            f64::from(x as f32)
        } else {
            self.round(x)
        }
    }
}

/// `update` added to `weight` `times` over in `format`: where the weight
/// ends, and how many of the additions left it as it was.
fn repeated(format: Format, weight: f64, update: f64, times: usize) -> (f64, usize) {
    let update = format.store(update);
    let mut weight = format.store(weight);
    let mut lost = 0;
    for _ in 0..times {
        let next = format.add(weight, update);
        if next == weight {
            lost += 1;
        }
        weight = next;
    }
    (weight, lost)
}

/// The powers of two of the last figure's weight and update.
const WEIGHTS: (i32, i32) = (-8, 8);
const UPDATES: (i32, i32) = (-60, 0);
/// How many times the update is added.
const STEPS: usize = 1000;

/// A power of two with what it is about: "2⁻⁸ ≈ 0.0039", "2³ = 8".
fn pow2_about(e: i32) -> String {
    if (-4..=20).contains(&e) {
        format!("{} = {}", pow2(e), show64(two(e)))
    } else {
        format!("{} ≈ {}", pow2(e), sig(two(e), 2))
    }
}

/// One update added to a weight in a chosen format.
#[derive(Clone, Debug)]
pub struct Update {
    /// Which of [`FORMATS`].
    format: usize,
    /// The weight is 2 to this power.
    weight: i32,
    /// The update is 2 to this power.
    update: i32,
}

impl Update {
    /// `format` is `f16`, `bf16`, `f32` or `f64`; `w` and `u` are the
    /// powers of two of the weight (−8 to 8) and the update (−60 to 0).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            format: FORMATS
                .iter()
                .position(|f| f.name == spec.text("format", "bf16"))
                .unwrap_or(1),
            weight: whole(spec, "w", 0, WEIGHTS),
            update: whole(spec, "u", -4, UPDATES),
        }
    }

    fn format(&self) -> Format {
        FORMATS[self.format]
    }

    fn w(&self) -> f64 {
        two(self.weight)
    }

    /// The update as the format stores it: zero when it is under the
    /// format's smallest number.
    fn stored(&self) -> f64 {
        self.format().store(two(self.update))
    }

    /// The weight after one update.
    fn after(&self) -> f64 {
        self.format().add(self.w(), self.stored())
    }

    fn moves(&self) -> bool {
        self.after() != self.w()
    }

    /// Whether this is the smallest update on the slider that moves the
    /// weight.
    fn smallest(&self) -> bool {
        let below = Self {
            update: self.update - 1,
            ..self.clone()
        };
        self.moves() && (self.update == UPDATES.0 || !below.moves())
    }

    /// Where 1 000 updates leave the weight, and how many were lost.
    fn run(&self) -> (f64, usize) {
        repeated(self.format(), self.w(), two(self.update), STEPS)
    }

    /// The update in gaps of the weight.
    fn in_ulps(&self) -> f64 {
        self.stored() / self.format().ulp(self.w())
    }

    fn verdict(&self) -> (String, &'static str) {
        let format = self.format();
        let steps = self.in_ulps();
        if self.stored() == 0.0 {
            (
                format!(
                    "{} is under {}'s smallest number, {}: stored as 0",
                    pow2(self.update),
                    format.name,
                    pow2(format.smallest_exponent())
                ),
                "lf-bad",
            )
        } else if steps < 0.5 {
            (
                format!(
                    "under half an ulp: the sum rounds back to {}",
                    show64(self.w())
                ),
                "lf-bad",
            )
        } else if steps == 0.5 {
            (
                format!(
                    "exactly half an ulp: the tie goes back to {}",
                    show64(self.w())
                ),
                "lf-bad",
            )
        } else {
            (
                format!("the weight moves to {}", show64(self.after())),
                "lf-good",
            )
        }
    }

    fn draw_ruler(&self, svg: &mut Svg) {
        let (left, step, y) = (40.0, 76.0, 62.0);
        svg.line((left - 16.0, y), (left + 4.0 * step + 16.0, y), "lf-line");
        for k in 0..=4 {
            let x = left + step * f64::from(k);
            svg.line((x, y - 8.0), (x, y + 8.0), "lf-line");
            svg.text(
                (x, y + 22.0),
                "lf-mid lf-tiny lf-muted",
                &if k == 0 {
                    "weight".to_owned()
                } else {
                    format!("+{k} ulp")
                },
            );
        }
        let half = left + step / 2.0;
        svg.line((half, y - 5.0), (half, y + 5.0), "lf-line lf-thin lf-dash");
        svg.text((half, y + 22.0), "lf-mid lf-tiny lf-muted", "half");
        // Where the exact sum falls, and the float it is rounded to.
        let steps = two(self.update) / self.format().ulp(self.w());
        let landed = (self.after() - self.w()) / self.format().ulp(self.w());
        if landed <= 4.0 {
            svg.circle((left + step * landed, y), 9.0, "lf-fill-good");
        }
        if steps <= 4.2 {
            let x = left + step * steps;
            svg.circle((x, y), 4.0, "lf-on");
            svg.text(
                (x.max(left + 30.0), y - 16.0),
                "lf-mid lf-tiny",
                "weight + update",
            );
        } else {
            svg.arrow(
                (left + 4.0 * step - 20.0, y - 16.0),
                (left + 4.0 * step + 14.0, y - 16.0),
                "lf-line",
            );
            svg.text(
                (left + 4.0 * step - 26.0, y - 12.0),
                "lf-end lf-tiny",
                &format!(
                    "weight + update is {} ulp away",
                    spaced(&format!("{steps:.0}"))
                ),
            );
        }
    }
}

impl Figure for Update {
    fn size(&self) -> (u32, u32) {
        (400, 232)
    }

    fn draw(&self) -> String {
        let format = self.format();
        let mut svg = Svg::new();
        svg.text(
            (200.0, 15.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "weight {} + update {}, in {} ({} significant bits)",
                show64(self.w()),
                pow2(self.update),
                format.name,
                format.bits
            ),
        );
        self.draw_ruler(&mut svg);
        let gap = exponent(format.ulp(self.w()));
        svg.text(
            (200.0, 106.0),
            "lf-mid lf-small",
            &format!("one ulp of the weight is {}", pow2_about(gap)),
        );
        svg.text(
            (200.0, 122.0),
            "lf-mid lf-small",
            &format!("the update is {}", pow2_about(self.update)),
        );
        let (verdict, class) = self.verdict();
        svg.text(
            (200.0, 143.0),
            &format!("lf-mid lf-small lf-bold {class}"),
            &verdict,
        );
        let (end, lost) = self.run();
        let applied = STEPS - lost;
        let (left, width) = (20.0, 360.0);
        let split = width * applied as f64 / STEPS as f64;
        if applied > 0 {
            svg.rect((left, 155.0, split, 14.0), 3.0, "lf-fill-good");
        }
        if lost > 0 {
            svg.rect(
                (left + split, 155.0, width - split, 14.0),
                3.0,
                "lf-fill-bad",
            );
        }
        svg.text(
            (200.0, 189.0),
            "lf-mid lf-small",
            &format!(
                "{} equal updates: {} applied, {} lost",
                grouped(STEPS as u128),
                grouped(applied as u128),
                grouped(lost as u128)
            ),
        );
        svg.text(
            (200.0, 207.0),
            "lf-mid lf-small",
            &format!("the weight ends at {}", show64(end)),
        );
        svg.text(
            (200.0, 223.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "exact arithmetic ends at {}",
                show64(self.w() + STEPS as f64 * two(self.update))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "format",
                "Format",
                &["f16", "bf16", "f32", "f64"],
                self.format,
            ),
            slider(
                "w",
                "Weight",
                (f64::from(WEIGHTS.0), f64::from(WEIGHTS.1), 1.0),
                f64::from(self.weight),
                pow2_about(self.weight),
            ),
            slider(
                "u",
                "Update",
                (f64::from(UPDATES.0), f64::from(UPDATES.1), 1.0),
                f64::from(self.update),
                pow2_about(self.update),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(format) = action.picked("format") {
            self.format = format.min(FORMATS.len() - 1);
        }
        if let Some(weight) = action.set("w") {
            self.weight = stop(weight, WEIGHTS.0, WEIGHTS.1);
        }
        if let Some(update) = action.set("u") {
            self.update = stop(update, UPDATES.0, UPDATES.1);
        }
    }

    fn readout(&self) -> String {
        let format = self.format();
        let (end, lost) = self.run();
        format!(
            "In {} one ulp of the weight {} is {}, and adding {} to it gives {} ({}); of {} such updates {} are applied and {} lost, and the weight ends at {} where exact arithmetic ends at {}.",
            format.name,
            show64(self.w()),
            pow2_about(exponent(format.ulp(self.w()))),
            pow2_about(self.update),
            show64(self.after()),
            self.verdict().0,
            grouped(STEPS as u128),
            grouped((STEPS - lost) as u128),
            grouped(lost as u128),
            show64(end),
            show64(self.w() + STEPS as f64 * two(self.update)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "format" => want == self.format().name,
            "w" => want.parse() == Ok(self.weight),
            "u" => want.parse() == Ok(self.update),
            "moves" => (want == "1") == self.moves(),
            "smallest" => (want == "1") == self.smallest(),
            "stored" => (want == "zero") == (self.stored() == 0.0),
            "lost" => want.parse() == Ok(self.run().1),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Question, Step};

    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a Question {
        let id = format!("performance.precision.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for, and how far off an
    /// answer may be.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every word of the lesson: its text, captions, prompts, options,
    /// hints and explanations.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|step| match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => {
                    let options = match &q.answer {
                        Answer::Choice { options, .. } | Answer::Multi { options, .. } => {
                            options.join(" ")
                        }
                        _ => String::new(),
                    };
                    format!("{} {options} {} {}", q.prompt, q.hint, q.explain)
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A drawing's words as the lesson's prose writes them: with plain
    /// spaces between the thousands.
    fn plain(text: &str) -> String {
        text.replace('\u{202f}', " ")
    }

    /// A small fixed generator: the tests need numbers that look random
    /// and are the same on every run.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        /// A number between 0 and 1.
        fn unit(&mut self) -> f64 {
            (self.roll() >> 11) as f64 / two(53)
        }

        /// An `f32` with a random mantissa and an exponent between
        /// `low` and `high`.
        fn float(&mut self, low: i32, high: i32) -> f32 {
            let e = low + (self.roll() % (high - low + 1).unsigned_abs() as u64) as i32;
            let sign = if self.roll().is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            (sign * (1.0 + self.unit()) * two(e)) as f32
        }
    }

    // The functions as the lesson prints them, where the figures use
    // another shape of the same code.

    fn softmax(z: &[f32]) -> Vec<f32> {
        let max = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();
        let sum: f32 = e.iter().sum();
        e.iter().map(|v| v / sum).collect()
    }

    /// Every text of a drawing: where it starts and ends (by a rough
    /// width for its size), its baseline, and its words.
    fn texts(drawing: &str) -> Vec<(f64, f64, f64, String)> {
        let attribute = |piece: &str, name: &str| -> String {
            let from = piece.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
            let rest = &piece[from..];
            rest[..rest.find('"').expect("a closing quote")].to_owned()
        };
        drawing
            .split("<text ")
            .skip(1)
            .map(|piece| {
                let x: f64 = attribute(piece, "x").parse().expect("x");
                let y: f64 = attribute(piece, "y").parse().expect("y");
                let class = attribute(piece, "class");
                let body =
                    &piece[piece.find('>').expect(">") + 1..piece.find("</text>").expect("end")];
                let body = body
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                let size = if class.contains("lf-tiny") {
                    9.5
                } else if class.contains("lf-small") {
                    11.0
                } else if class.contains("lf-big") {
                    17.0
                } else {
                    13.0
                };
                let each = if class.contains("lf-mono")
                    || class.contains("lf-bold")
                    || class.contains("lf-big")
                {
                    0.6
                } else {
                    0.56
                };
                let width = size * each * body.chars().count() as f64;
                let (left, right) = if class.contains("lf-mid") {
                    (x - width / 2.0, x + width / 2.0)
                } else if class.contains("lf-end") {
                    (x - width, x)
                } else {
                    (x, x + width)
                };
                (left, right, y, body)
            })
            .collect()
    }

    /// No text of the figure leaves the drawing or runs into another.
    fn assert_fits(figure: &dyn Figure, state: &str) {
        let (width, height) = figure.size();
        assert!(width <= 400 && height <= 340, "{state}");
        let texts = texts(&figure.draw());
        assert!(!texts.is_empty(), "{state}");
        for (at, (left, right, y, words)) in texts.iter().enumerate() {
            assert!(
                *left >= 0.0 && *right <= f64::from(width) && *y <= f64::from(height) - 2.0,
                "{state}: \"{words}\" spans {left:.0} to {right:.0} at {y}"
            );
            for (left2, right2, y2, words2) in &texts[at + 1..] {
                assert!(
                    (y - y2).abs() >= 9.0 || *left >= right2 - 1.0 || *left2 >= right - 1.0,
                    "{state}: \"{words}\" runs into \"{words2}\""
                );
            }
        }
        assert!(!figure.readout().is_empty() && figure.readout().ends_with('.'));
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = precision();
        assert_eq!(lesson.id, "performance.precision");
        assert_eq!(lesson.title, "Floating-point error and when it grows");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let keys: Vec<&str> = lesson
            .questions()
            .map(|q| q.id.trim_start_matches("performance.precision."))
            .collect();
        assert_eq!(
            keys,
            [
                "ordered", "lose", "bound", "survive", "nodigit", "expmax", "nan", "moves",
                "scale", "fastmath"
            ]
        );
        let count =
            |wanted: fn(&Answer) -> bool| lesson.questions().filter(|q| wanted(&q.answer)).count();
        assert_eq!(count(|a| matches!(a, Answer::Number { .. })), 4);
        assert_eq!(count(|a| matches!(a, Answer::Goal { .. })), 4);
        assert_eq!(count(|a| matches!(a, Answer::Multi { .. })), 1);
        assert_eq!(count(|a| matches!(a, Answer::Choice { .. })), 1);
        assert!(lesson.questions().all(|q| !q.explain.is_empty()));
        for key in [
            "ordered", "lose", "bound", "survive", "nodigit", "expmax", "nan", "moves", "scale",
        ] {
            assert!(!question(&lesson, key).hint.is_empty(), "{key} has no hint");
        }

        // Never more than two texts running, and a figure is followed by
        // a question.
        let mut running = 0;
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        for step in &lesson.steps {
            running = if matches!(step, Step::Text { .. }) {
                running + 1
            } else {
                0
            };
            assert!(running <= 2);
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: Amdahl, Gustafson and the algebra of scaling."));

        // Four figures, each shown once and all under this lesson's
        // prefix.
        let shown: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(shown, ["fp-sum", "fp-cancel", "fp-softmax", "fp-update"]);
        let used: BTreeSet<&str> = lesson
            .questions()
            .filter_map(|q| q.figure.as_ref().map(|f| f.id.as_str()))
            .collect();
        assert!(used.iter().all(|id| shown.contains(id)));
        assert!(figure(&fig("fp-nothing")).is_none());
        assert!(figure(&fig("float-sum")).is_none());

        // No em dash, no combining mark, and other lessons by name.
        let text = words(&lesson);
        assert!(!text.contains('\u{2014}'));
        assert!(!text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        assert!(text.contains("*Numbers with a point*"));
        assert!(text.contains("*Vectorisation: what the compiler does and what stops it*"));
        assert!(
            !text.to_lowercase().contains("lesson 5") && !text.to_lowercase().contains("lesson 9")
        );
        // The code the lesson prints is the code this file runs.
        for line in [
            "let y = x - c; // the term, corrected",
            "let t = sum + y; // rounds: the low bits of y fall off",
            "c = (t - sum) - y; // what went in, less what should have",
            "let (left, right) = values.split_at(values.len() / 2);",
            "pairwise(left) + pairwise(right)",
            "let e: Vec<f32> = z.iter().map(|v| (v - max).exp()).collect();",
        ] {
            assert!(text.contains(line), "{line}");
        }
    }

    #[test]
    fn one_operation_is_the_exact_result_rounded() {
        let text = words(&precision());
        // The two epsilons and the two unit roundoffs.
        assert_eq!(f64::from(f32::EPSILON), two(-23));
        assert_eq!(f64::EPSILON, two(-52));
        assert_eq!(sig(two(-23), 3), "1.19 × 10⁻⁷");
        assert_eq!(sig(two(-52), 3), "2.22 × 10⁻¹⁶");
        assert_eq!(sig(two(-24), 1), "6 × 10⁻⁸");
        assert_eq!(sig(two(-53), 2), "1.1 × 10⁻¹⁶");
        for part in [
            "2⁻²³ ≈ 1.19 × 10⁻⁷",
            "2⁻⁵² ≈ 2.22 × 10⁻¹⁶",
            "One part in 2²⁴ is 6 × 10⁻⁸",
            "10⁶ × 1.1 × 10⁻¹⁶",
        ] {
            assert!(text.contains(part), "{part}");
        }
        // The lines of the first step.
        let eps = f32::EPSILON;
        assert_eq!(1.0_f32 + eps, 1.000_000_1);
        assert_eq!(1.0_f32 + eps / 2.0, 1.0);
        assert_eq!(1.0_f32 + 0.75 * eps, 1.0 + eps);
        assert_eq!(ulp32(1.0), two(-23));
        assert_eq!(ulp32(16_777_216.0), 2.0);
        assert_eq!(ulp32(1_002_001.0), 0.0625);

        // One operation is within u of the exact result, relatively. The
        // sum and the product of two `f32` values are exact in an `f64`
        // when their exponents are this close; the quotient and the root
        // are right there to 2⁻⁵³, which is far inside the margin.
        let u = two(-24);
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let mut worst: f64 = 0.0;
        for _ in 0..20_000 {
            let (a, b) = (dice.float(-8, 8), dice.float(-8, 8));
            let (wide_a, wide_b) = (f64::from(a), f64::from(b));
            for (got, exact) in [
                (a + b, wide_a + wide_b),
                (a - b, wide_a - wide_b),
                (a * b, wide_a * wide_b),
                (a / b, wide_a / wide_b),
                (a.abs().sqrt(), wide_a.abs().sqrt()),
            ] {
                let off = ((f64::from(got) - exact) / exact).abs();
                assert!(off <= u * (1.0 + 1e-6), "{a} {b}: {off}");
                worst = worst.max(off);
            }
        }
        assert!(worst > 0.9 * u, "the bound is reached: {worst}");
    }

    #[test]
    #[allow(clippy::eq_op)]
    fn a_chain_depends_on_its_order_and_one_operation_does_not() {
        let lesson = precision();
        let text = words(&lesson);
        // The lines of the second step.
        let (a, b, c) = (16_777_216.0_f32, 1.0_f32, 1.0_f32);
        assert_eq!((a + b) + c, 16_777_216.0);
        assert_eq!(a + (b + c), 16_777_218.0);
        // Distribution, and the grouping of a product.
        let (a, b, c) = (0.1_f32, 0.2_f32, 0.3_f32);
        assert_eq!((a * (b + c)).to_string(), "0.05");
        assert_eq!((a * b + a * c).to_string(), "0.050000004");
        assert!(text.contains("the first gives 0.05 and the second 0.050000004"));
        let c = 0.9_f32;
        assert_eq!(((a * b) * c).to_string(), "0.018000001");
        assert_eq!((a * (b * c)).to_string(), "0.018");
        assert!(text.contains("(0.1 × 0.2) × 0.9 is 0.018000001 and 0.1 × (0.2 × 0.9) is 0.018"));

        // One operation does not care which operand comes first; chains
        // of two do care how they are grouped, often.
        let mut dice = Dice(42);
        let (mut sums, mut products) = (0, 0);
        for _ in 0..20_000 {
            let (a, b, c) = (dice.float(-4, 4), dice.float(-4, 4), dice.float(-4, 4));
            assert_eq!(a + b, b + a);
            assert_eq!(a * b, b * a);
            sums += usize::from((a + b) + c != a + (b + c));
            products += usize::from((a * b) * c != a * (b * c));
        }
        assert!(sums > 1000 && products > 1000, "{sums} {products}");

        // A maximum is the same from either end; a sum in four quarters
        // is not the sum in one loop.
        let values: Vec<f32> = (0..1000).map(|_| dice.float(-4, 4)).collect();
        let forwards = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let backwards = values
            .iter()
            .rev()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(forwards, backwards);
        let tenths = vec![0.1_f32; 1000];
        let quarters: Vec<f32> = tenths.chunks(250).map(in_order).collect();
        assert_ne!(in_order(&tenths), in_order(&quarters));
        // An element-wise product is one operation for each element.
        let lanes: Vec<f32> = values
            .chunks(4)
            .flat_map(|four| four.iter().map(|x| x * 0.3).collect::<Vec<_>>())
            .collect();
        let scalar: Vec<f32> = values.iter().map(|x| x * 0.3).collect();
        assert_eq!(lanes, scalar);

        let Answer::Multi { options, correct } = &question(&lesson, "ordered").answer else {
            panic!("ordered is not a multi");
        };
        assert_eq!(correct, &[1, 4]);
        assert!(options[1].contains("four threads") && options[4].contains("(a * b) * c"));
    }

    #[test]
    fn the_sums_of_the_lesson_are_right() {
        let lesson = precision();
        let text = words(&lesson);
        // A million copies of 0.1.
        let million = vec![0.1_f32; 1_000_000];
        let exact = 1e6 * f64::from(0.1_f32);
        let rounded = exact as f32;
        assert_eq!(rounded, 100_000.0);
        let (plain_sum, paired, compensated) =
            (in_order(&million), pairwise(&million), kahan(&million));
        assert_eq!(plain_sum, 100_958.34);
        assert_eq!(paired, 99_999.99);
        assert_eq!(compensated, 100_000.0);
        assert_eq!(ulps_off(paired, rounded), -1.0);
        assert_eq!(ulps_off(compensated, rounded), 0.0);
        let off = (f64::from(plain_sum) - exact) / exact;
        assert!((off * 100.0 - 0.96).abs() < 0.005, "{off}");
        for part in [
            "come to 100 958.34 in order: 0.96 % too large",
            "the figure gives 99 999.99, one ulp off",
            "it returns 100 000, the correctly rounded sum",
        ] {
            assert!(text.contains(part), "{part}");
        }
        // The bounds: (n − 1)·u, log₂ n · u and 2u.
        let u = two(-24);
        let bound = 999_999.0 * u;
        let (value, tolerance) = asked(&lesson, "bound");
        assert!((bound * 100.0 - value).abs() <= tolerance / 2.0, "{bound}");
        assert!((bound - 0.0596).abs() < 0.00005);
        assert!((1e6 / 16_777_216.0 - 0.0596_f64).abs() < 0.00005);
        assert!(text.contains("≈ 0.0596, so 6 %"));
        assert!(off.abs() < bound);
        assert_eq!(1_000_000_f64.log2().ceil(), 20.0);
        assert_eq!(sig(20.0 * u, 2), "1.2 × 10⁻⁶");
        assert!(text.contains("20 × 2⁻²⁴ ≈ 1.2 × 10⁻⁶"));
        assert!(((f64::from(paired) - exact) / exact).abs() < 20.0 * u);
        assert!(((f64::from(compensated) - exact) / exact).abs() < 2.0 * u);
        assert!((1e6 * two(-53) / 1e-10 - 1.11).abs() < 0.01);

        // The same three on numbers with nothing regular about them,
        // against the bounds. The exact sum is taken in `f64`, whose own
        // error is a billion times smaller.
        let mut dice = Dice(7);
        let values: Vec<f32> = (0..100_000).map(|_| dice.float(-6, 6).abs()).collect();
        let exact: f64 = values.iter().map(|x| f64::from(*x)).sum();
        let error = |sum: f32| ((f64::from(sum) - exact) / exact).abs();
        assert!(error(in_order(&values)) <= 99_999.0 * u);
        assert!(error(pairwise(&values)) <= 17.0 * u);
        assert!(error(kahan(&values)) <= 2.0 * u);
        assert!(error(kahan(&values)) <= error(in_order(&values)));
        assert!(error(pairwise(&values)) <= error(in_order(&values)));
        assert_eq!(in_order(&[]), 0.0);
        assert_eq!(pairwise(&[]), 0.0);
        assert_eq!(pairwise(&[1.5]), 1.5);
        assert_eq!(pairwise(&[1.5, 2.0, 4.0]), 7.5);
        assert_eq!(kahan(&[1.5, 2.0, 4.0]), 7.5);
        assert_eq!(by_size(&[4.0, -1.0, 2.0, -4.0]), [-1.0, 2.0, 4.0, -4.0]);

        // Kahan beside a big value: the absorbed 1 is carried in c, and
        // goes in with the next one.
        let (sum, y) = (16_777_216.0_f32, 1.0_f32);
        let t = sum + y;
        let c = (t - sum) - y;
        assert_eq!((t, c), (16_777_216.0, -1.0));
        let y = 1.0 - c;
        assert_eq!((y, t + y), (2.0, 16_777_218.0));
    }

    #[test]
    fn the_first_figure_adds_as_the_functions_do() {
        let lesson = precision();
        let text = words(&lesson);
        let mut sum = SumOrder::new(&fig("fp-sum"));
        assert_eq!(
            (sum.series, sum.method, sum.n(), sum.big),
            (Series::Tenth, Method::InOrder, 1000, 24)
        );
        let tenths = vec![0.1_f32; 1000];
        assert_eq!(
            sum.sums,
            [
                in_order(&tenths),
                pairwise(&tenths),
                kahan(&tenths),
                in_order(&tenths)
            ]
        );
        assert_eq!(sum.sum_of(Method::InOrder), 99.99905);
        assert_eq!(sum.rounded(), 100.0);
        assert_eq!(sum.off(Method::InOrder), -125.0);
        assert_eq!(sum.off(Method::Pairwise), 0.0);
        assert_eq!(sum.off(Method::Kahan), 0.0);
        assert_eq!(sum.condition(), 1.0);
        let drawn = plain(&sum.draw());
        for part in [
            "1 000 copies of 0.1, added as f32",
            "100.0000015",
            "99.99905",
            "125 ulp too low · 7 bits wrong",
            "correctly rounded",
            "Sorted, small first",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert_eq!(drawn.matches("lf-chosen").count(), 1);
        assert_eq!(drawn.matches("correctly rounded").count(), 2);
        assert!(plain(&sum.readout()).starts_with(
            "1 000 copies of 0.1, added in order as f32, come to 99.99905, which is 125 ulp below the correctly rounded sum 100; adding in pairs gives 100,"
        ));
        assert!(!sum.reached("rounded=1"));
        sum.act(&choose("method", 2));
        assert!(sum.reached("method=kahan&rounded=1&seq=tenth&n=1000"));
        // A million of them.
        sum.act(&set("n", 10.0));
        assert_eq!(sum.n(), 1_000_000);
        assert_eq!(sum.sums, [100_958.34, 99_999.99, 100_000.0, 100_958.34]);
        assert_eq!(
            sum.verdict(Method::InOrder),
            "122\u{202f}668 ulp too high · 17 bits wrong"
        );
        assert_eq!(sum.verdict(Method::Pairwise), "1 ulp too low · 1 bit wrong");

        assert_eq!(
            [0.0, 0.4, 1.0, 2.0, 3.0, 4.0, 125.0, -125.0, 1e9].map(bits_wrong),
            [0, 1, 1, 2, 2, 3, 7, 7, 24]
        );

        // The goal: the ones after a big value, lost one and all.
        let (mut sum, want) = goal(&lesson, "lose");
        assert!(!sum.reached(&want));
        assert!(plain(&sum.draw()).contains("2²⁰ = 1 048 576, then 1 000 ones, added as f32"));
        assert_eq!(plain(&sum.draw()).matches("correctly rounded").count(), 4);
        sum.act(&set("big", 23.0));
        assert!(!sum.reached(&want), "8 388 608 + 1 is still a float");
        sum.act(&set("big", 24.0));
        assert!(sum.reached(&want), "{}", sum.readout());
        let drawn = plain(&sum.draw());
        for part in [
            "2²⁴ = 16 777 216, then 1 000 ones",
            "16 778 216",
            "500 ulp too low · 9 bits wrong",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert_eq!(drawn.matches("correctly rounded").count(), 3);
        assert!(
            sum.readout()
                .contains("so every one of the ones was absorbed")
        );
        assert!(text.contains("the result is 16 777 216, which is 500 ulp short"));
        // Another method is not the in-order sum, and a larger big value
        // absorbs as well.
        sum.act(&choose("method", 2));
        assert!(!sum.reached(&want) && sum.reached("rounded=1"));
        sum.act(&choose("method", 0));
        for big in 24..=30 {
            sum.act(&set("big", f64::from(big)));
            assert!(sum.reached(&want), "{big}");
        }
        for big in 16..24 {
            sum.act(&set("big", f64::from(big)));
            assert!(!sum.reached(&want), "{big}");
        }

        // The explanation's last case: the big value taken away again.
        let cancel = SumOrder::new(&fig("fp-sum").set("seq", "cancel").set("big", 30));
        assert_eq!(cancel.exact(), 1000.0);
        assert_eq!(cancel.sums, [0.0, 832.0, 1024.0, 1024.0]);
        assert!((cancel.condition() / 2e6 - 1.07).abs() < 0.01);
        assert!(plain(&cancel.draw()).contains("2³⁰, then 1 000 ones, then −2³⁰"));
        assert!(text.contains("Kahan and sorted return 1 024, pairwise 832, in order 0"));
        assert!(!cancel.reached("absorbed=1"));

        // Every series, method and size, against the functions.
        for (at, series) in Series::ALL.into_iter().enumerate() {
            for count in [0, 3, 8, 10] {
                for big in [16, 24, 27, 30] {
                    let mut sum = SumOrder::new(&fig("fp-sum"));
                    sum.act(&choose("seq", at));
                    sum.act(&set("n", f64::from(count)));
                    sum.act(&set("big", f64::from(big)));
                    let n = COUNTS[count as usize];
                    let values = series.values(n, two(big) as f32);
                    assert_eq!(values.len(), n + at);
                    let wide: f64 = values.iter().map(|x| f64::from(*x)).sum();
                    assert_eq!(wide, sum.exact(), "{series:?} {n} {big}");
                    let sizes: f64 = values.iter().map(|x| f64::from(x.abs())).sum();
                    assert_eq!(sizes, series.sizes(n, two(big) as f32));
                    for (method, got) in Method::ALL.into_iter().zip(sum.sums) {
                        assert_eq!(method.sum(&values), got);
                    }
                    for method in 0..4 {
                        sum.act(&choose("method", method));
                        assert_fits(&sum, &format!("{series:?} {n} {big} {method}"));
                    }
                }
            }
        }
    }

    #[test]
    fn a_subtraction_keeps_the_error_and_loses_the_digits() {
        let lesson = precision();
        let text = words(&lesson);
        assert!((DIGITS32 - 7.22).abs() < 0.005);
        assert!((53.0 * std::f64::consts::LOG10_2 - 15.95).abs() < 0.005);
        // The variance of 1 000, 1 001 and 1 002.
        let worked = work(Formula::Variance, 1000.0);
        assert_eq!(worked.operands, (1_002_001.7, 1_002_001.0));
        assert_eq!(f64::from(worked.operands.0), 1_002_001.687_5);
        assert_eq!(worked.naive, 0.6875);
        // The subtraction itself is exact.
        assert_eq!(
            f64::from(worked.naive),
            f64::from(worked.operands.0) - f64::from(worked.operands.1)
        );
        assert_eq!(plain(&show32(worked.operands.0)), "1 002 001.7");
        for part in ["1 002 001.7", "rounded to the gap, 0.0625", "0.6875"] {
            assert!(text.contains(part), "{part}");
        }
        assert!((0.6875 - 2.0 / 3.0_f64 - 0.02).abs() < 0.001);
        assert!(((0.6875 - 2.0 / 3.0_f64) / (2.0 / 3.0) - 0.03).abs() < 0.002);
        let kept = correct_digits(worked.naive, worked.truth);
        assert!((kept - 1.5).abs() < 0.05, "{kept}");
        // The rule of thumb, and the question on it.
        let cancelled = digits_cancelled(worked.operands.0, worked.operands.1);
        assert!((cancelled - 6.2).abs() < 0.05, "{cancelled}");
        let (value, tolerance) = asked(&lesson, "survive");
        assert!((DIGITS32 - cancelled - value).abs() < tolerance / 2.0);
        assert!((1_002_001.0_f64 / 0.69 / 1.5e6 - 1.0).abs() < 0.05);
        // Larger readings.
        assert_eq!(work(Formula::Variance, 30_000.0).naive, -64.0);
        assert!(work(Formula::Variance, 30_000.0).naive.sqrt().is_nan());
        let at_3000 = work(Formula::Variance, 3000.0);
        assert_eq!(at_3000.naive, 0.0);
        assert!((digits_cancelled(at_3000.operands.0, 9_006_001.0) - 7.1).abs() < 0.3);
        assert!(((9_006_001.67_f64 / (2.0 / 3.0)).log10() - 7.1).abs() < 0.05);
        // And in `f64`, at readings of 10⁸.
        let v = [1e8_f64, 1e8 + 1.0, 1e8 + 2.0];
        let mean = (v[0] + v[1] + v[2]) / 3.0;
        assert_eq!(
            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) / 3.0 - mean * mean,
            2.0
        );
        assert!(text.contains("returns 2.0 for the same ⅔"));
        // The stable form is right as long as the readings are floats.
        for stop in X_STOPS.0..=X_STOPS.1 {
            for formula in Formula::ALL {
                let worked = work(formula, x_at(stop));
                let (naive, stable) = (
                    correct_digits(worked.naive, worked.truth),
                    correct_digits(worked.stable, worked.truth),
                );
                assert!((0.0..=DIGITS32).contains(&naive));
                if worked.stored {
                    assert!(stable >= 6.5, "{formula:?} {stop}: {stable}");
                    assert!(stable >= naive - 0.5, "{formula:?} {stop}");
                } else {
                    assert!(x_at(stop) > 16_777_216.0);
                }
            }
        }
        assert!(!work(Formula::Roots, 3e7).stored);
        assert!(
            correct_digits(
                work(Formula::Roots, 3e7).stable,
                work(Formula::Roots, 3e7).truth
            ) >= 6.5
        );
        let past = work(Formula::Variance, 3e7);
        assert!(!past.stored && correct_digits(past.stable, past.truth) < 1.0);
        // The stops of x.
        assert_eq!(
            [-18, -3, -2, -1, 0, 1, 2, 4, 6, 15, 18].map(x_at),
            [
                1e-9, 0.03, 0.1, 0.3, 1.0, 3.0, 10.0, 100.0, 1000.0, 3e7, 1e9
            ]
        );
        // The first formula: what is left of x beside a 1.
        let small = work(Formula::OnePlus, 1e-5);
        assert_eq!(small.naive, 1.001_358e-5);
        assert!((correct_digits(small.naive, small.truth) - 2.9).abs() < 0.05);
        assert_eq!(work(Formula::OnePlus, 3e-8).naive, 0.0);
        // The squared distance can come out negative.
        assert_eq!(work(Formula::Distance, 1e5).naive, -2048.0);
        assert_eq!(work(Formula::Distance, 1000.0).naive, 1.0);
    }

    #[test]
    fn the_second_figure_counts_the_digits() {
        let lesson = precision();
        let text = words(&lesson);
        // As the lesson first shows it: the variance at x = 1 000.
        let Some(Step::Figure { figure: spec, .. }) = lesson
            .steps
            .iter()
            .find(|s| matches!(s, Step::Figure { figure, .. } if figure.id == "fp-cancel"))
        else {
            panic!("the lesson does not show fp-cancel");
        };
        let shown = Cancel::new(spec);
        assert_eq!((shown.formula, shown.x()), (Formula::Variance, 1000.0));
        let drawn = plain(&shown.draw());
        for part in [
            "the variance of v = x, x + 1, x + 2, in f32",
            "x = 1 000",
            "mean(v²) − mean(v)²",
            "= 0.6875",
            "1.5 of 7.2 digits right",
            "= 0.6666667",
            "all 7.2 digits right",
            "0.66666667",
            "1 002 001.7 − 1 002 001",
            "their first 6.2 digits agree and cancel, of 7.2",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert!(!drawn.contains("not an f32"));

        // The goal: the two roots.
        let (mut roots, want) = goal(&lesson, "nodigit");
        assert!(!roots.reached(&want));
        assert!(plain(&roots.draw()).contains("x = 100"));
        assert!(roots.draw().contains("5.1 of 7.2 digits right"));
        assert!(text.contains("still has five of its seven digits"));
        for stop in X_STOPS.0..15 {
            roots.act(&set("x", f64::from(stop)));
            assert!(!roots.reached(&want), "{stop}");
        }
        roots.act(&set("x", 12.0));
        assert!(roots.draw().contains("1.6 of 7.2 digits right"));
        assert!(plain(&roots.draw()).contains("x = 1 000 000"));
        assert!(text.contains("At x = 1 000 000") && text.contains("the bar shows 1.6 left"));
        for stop in 15..=X_STOPS.1 {
            roots.act(&set("x", f64::from(stop)));
            assert!(roots.reached(&want), "{stop}");
        }
        roots.act(&set("x", 15.0));
        let drawn = plain(&roots.draw());
        for part in [
            "x = 30 000 000",
            "= 0",
            "no digit right",
            "= 0.00009128709",
            "9.1287092 × 10⁻⁵",
            "the two are the same float: every digit cancels",
            "x + 1 is not an f32 here",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert_eq!(sig(work(Formula::Roots, 3e7).truth, 2), "9.1 × 10⁻⁵");
        assert!(text.contains("From x = 30 000 000 on, the naive form returns 0"));
        assert!(text.contains("the true value is 9.1 × 10⁻⁵"));
        assert!(x_at(15) > 16_777_216.0 && x_at(14) < 16_777_216.0);
        // Another formula is not this goal.
        roots.act(&choose("f", 2));
        assert!(!roots.reached(&want) && roots.reached("f=var&none=1&fine=0&stop=15"));

        // Small x.
        let mut one = Cancel::new(&fig("fp-cancel").set("f", "one").set("stop", -10));
        assert!(one.draw().contains("x = 1 × 10⁻⁵"));
        assert!(one.draw().contains("2.9 of 7.2 digits right"));
        one.act(&set("x", -18.0));
        assert!(one.draw().contains("x = 1 × 10⁻⁹") && one.reached("none=1&fine=1"));

        for formula in 0..4 {
            for stop in X_STOPS.0..=X_STOPS.1 {
                let mut figure = Cancel::new(&fig("fp-cancel"));
                figure.act(&choose("f", formula));
                figure.act(&set("x", f64::from(stop)));
                assert_fits(&figure, &format!("{formula} {stop}"));
            }
        }
    }

    #[test]
    fn the_library_forms_keep_the_digits() {
        let text = words(&precision());
        let x = 1e-10_f64;
        let (naive, kept) = ((1.0 + x).ln(), x.ln_1p());
        let truth = x - x * x / 2.0;
        assert!(((kept - truth) / truth).abs() < 1e-15);
        let off = ((naive - truth) / truth).abs();
        assert!(off > 1e-8 && off < 1e-7, "seven digits: {off}");
        assert!(((naive - 1.000_000_082_690_371e-10) / naive).abs() < 1e-14);
        assert!(
            text.contains("// 1.000000082690371e-10") && text.contains("// 9.999999999500001e-11")
        );
        assert!((x.exp_m1() - (x + x * x / 2.0)).abs() / x < 1e-15);
        assert!(((x.exp() - 1.0 - x) / x).abs() > 1e-8);
        // The small root of x² − 10 000·x + 1, both ways, in `f32`.
        let (a, b, c) = (1.0_f32, -10_000.0_f32, 1.0_f32);
        let root = (b * b - 4.0 * a * c).sqrt();
        assert_eq!((-b - root) / (2.0 * a), 0.0, "every digit cancels");
        let large = (-b + root) / (2.0 * a);
        assert_eq!(c / (a * large), 1e-4);
        // The sigmoid of 17 is 1 in `f32`, so the loss on it is infinite.
        let sigmoid = |x: f32| 1.0 / (1.0 + (-x).exp());
        assert_eq!(sigmoid(17.0), 1.0);
        assert!(sigmoid(16.0) < 1.0);
        assert_eq!((1.0 - sigmoid(17.0)).ln(), f32::NEG_INFINITY);
        assert!(text.contains("the sigmoid of 17 is exactly 1"));
    }

    #[test]
    fn exp_leaves_the_range_and_the_stable_softmax_does_not() {
        let lesson = precision();
        let text = words(&lesson);
        // Where exp overflows.
        assert_eq!(sig(f64::from(f32::MAX), 2), "3.4 × 10³⁸");
        assert_eq!(sig(f64::from(88.0_f32.exp()), 3), "1.65 × 10³⁸");
        assert!(89.0_f32.exp().is_infinite());
        assert!((f32::INFINITY / f32::INFINITY).is_nan());
        assert!((f32::INFINITY - f32::INFINITY).is_nan());
        let limit = f64::from(f32::MAX).ln();
        assert!((limit - 88.72).abs() < 0.005);
        assert_eq!(asked(&lesson, "expmax"), (limit.floor(), 0.0));
        assert!((3.4_f64.ln() - 1.22).abs() < 0.005);
        assert!((38.0 * std::f64::consts::LN_10 - 87.50).abs() < 0.005);
        assert_eq!(format!("{:.4}", std::f64::consts::LN_10), "2.3026");
        assert!(text.contains("≈ 1.22 + 87.50 = 88.72"));
        assert_eq!(sig(f64::MAX, 2), "1.8 × 10³⁰⁸");
        assert!((f64::MAX.ln() - 709.78).abs() < 0.005);
        assert_eq!(sig(709.0_f64.exp(), 2), "8.2 × 10³⁰⁷");
        assert!(710.0_f64.exp().is_infinite());
        assert_eq!(F16.largest(), 65_504.0);
        assert!((F16.largest().ln() - 11.09).abs() < 0.005);
        assert!(11.0_f64.exp() < F16.largest() && 12.0_f64.exp() > F16.largest());
        assert_eq!(sig(f64::from(f32::from_bits(1)), 1), "1 × 10⁻⁴⁵");

        // The two forms on ordinary logits agree, and the printed
        // function is the figure's.
        for z in [[2.0_f32, 1.0, 0.0], [0.5, -3.0, 4.0], [-20.0, 30.0, 5.0]] {
            let (naive, stable) = (naive_softmax(z), stable_softmax(z));
            assert_eq!(softmax(&z), stable.p);
            for class in 0..3 {
                assert!((naive.p[class] - stable.p[class]).abs() < 1e-6);
                assert!(
                    (naive.loss[class] - stable.loss[class]).abs()
                        < 2e-6 * (1.0 + stable.loss[class])
                );
            }
            assert!((stable.p.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        }

        // The figure, as it starts.
        let mut figure = Softmax::new(&fig("fp-softmax"));
        assert_eq!(figure.logits(), [2.0, 1.0, 0.0]);
        assert_eq!(
            (figure.naive_state(), figure.stable().finite()),
            ("ok", true)
        );
        let drawn = figure.draw();
        for part in [
            "logits 2s + c, s + c and c, with s = 1 and c = 0, in f32",
            "Naive",
            "Stable",
            "0.665",
            "0.245",
            "0.09",
            "0.4076",
            "2.408",
            "naive: every cell is finite here",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert!(!drawn.contains("NaN") && !drawn.contains("lf-bad"));
        // Pulled apart: 88 is the last finite exponent.
        figure.act(&set("scale", 44.0));
        assert_eq!(figure.naive_state(), "ok");
        figure.act(&set("scale", 45.0));
        assert_eq!(figure.naive_state(), "nan");
        let naive = figure.naive();
        assert!(naive.exp[0].is_infinite() && naive.p[0].is_nan());
        assert_eq!((naive.p[1], naive.p[2]), (0.0, 0.0));
        assert!(naive.loss[0].is_nan() && naive.loss[1] == f32::INFINITY);
        let stable = figure.stable();
        assert!(stable.finite());
        assert_eq!((stable.p[0], stable.loss), (1.0, [0.0, 45.0, 90.0]));
        let drawn = figure.draw();
        for part in [
            "NaN",
            "∞",
            "lf-bad",
            "naive: exp(90) overflows to ∞, and ∞ ÷ ∞ is NaN",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert!(figure.readout().starts_with(
            "With logits 90, 45 and 0, the naive softmax in f32 gives the probabilities NaN, 0 and 0 (exp(90) overflows to ∞, and ∞ ÷ ∞ is NaN), and the stable one gives 1, "
        ));
        assert!(figure.readout().ends_with("with losses 0, 45 and 90."));
        // A probability under the smallest f32: no NaN, an infinite loss
        // the naive way, and the right loss from the logits.
        let under = Softmax::new(&fig("fp-softmax").set("scale", 55).set("shift", -110));
        assert_eq!(under.logits(), [0.0, -55.0, -110.0]);
        assert_eq!(under.naive_state(), "inf");
        assert_eq!(under.naive().p[2], 0.0);
        assert_eq!(under.stable().loss[2], 110.0);
        assert!(under.stable().finite());
        assert!(
            under
                .draw()
                .contains("naive: a probability underflowed to 0, and −ln 0 is ∞")
        );

        // The goal, with s left at 1.
        let (mut moved, want) = goal(&lesson, "nan");
        assert!(!moved.reached(&want));
        let still = stable_softmax([2.0, 1.0, 0.0]);
        for shift in (SHIFT.0..=SHIFT.1).step_by(10) {
            moved.act(&set("shift", f64::from(shift)));
            let figure = Softmax::new(&fig("fp-softmax").set("shift", shift));
            assert_eq!(figure.shift, shift);
            assert_eq!(figure.stable(), still, "the shift changes nothing: {shift}");
            assert_eq!(
                moved.reached(&want),
                !(-100..=80).contains(&shift),
                "{shift}"
            );
            assert_fits(&figure, &format!("shift {shift}"));
        }
        let over = Softmax::new(&fig("fp-softmax").set("shift", 90));
        assert_eq!(over.logits(), [92.0, 91.0, 90.0]);
        assert!(over.naive().exp.iter().all(|e| e.is_infinite()));
        assert!(over.naive().p.iter().all(|p| p.is_nan()));
        let zero = Softmax::new(&fig("fp-softmax").set("shift", -110));
        assert_eq!(zero.naive().exp, [0.0; 3]);
        assert!(zero.naive().p.iter().all(|p| p.is_nan()));
        assert!(
            zero.draw()
                .contains("naive: every exp underflows to 0, and 0 ÷ 0 is NaN")
        );
        // At −100 nothing is NaN, and little is right.
        let quiet = Softmax::new(&fig("fp-softmax").set("shift", -100));
        assert_eq!(quiet.naive_state(), "ok");
        assert!(
            quiet
                .naive()
                .exp
                .iter()
                .all(|e| *e > 0.0 && *e < f32::MIN_POSITIVE)
        );
        assert!(quiet.naive().exp[0] < 1e-42 && quiet.naive().exp[0] > 1e-44);
        let worst = (0..3)
            .map(|class| (quiet.naive().p[class] - still.p[class]).abs())
            .fold(0.0, f32::max);
        assert!(worst > 1e-4 && worst < 1e-2, "{worst}");
        assert!(
            quiet
                .draw()
                .contains("naive: finite, but the exps are subnormal")
        );
        // Changing s is not the goal.
        moved.act(&set("shift", 0.0));
        moved.act(&set("scale", 60.0));
        assert!(!moved.reached(&want) && moved.reached("naive=nan&stable=ok&scale=60&shift=0"));
        for scale in SCALE.0..=SCALE.1 {
            for shift in [-200, -110, -40, 0, 90, 200] {
                let mut figure = Softmax::new(&fig("fp-softmax"));
                figure.act(&set("scale", f64::from(scale)));
                figure.act(&set("shift", f64::from(shift)));
                assert!(figure.stable().p.iter().all(|p| p.is_finite()));
                assert!(figure.stable().finite(), "{scale} {shift}");
                assert_fits(&figure, &format!("{scale} {shift}"));
            }
        }
    }

    #[test]
    fn the_model_of_a_format_is_the_real_f32() {
        // The same rounding, set to the sizes of `f32`, against the
        // processor's own: on values across the whole range, and on sums.
        let model = Format {
            name: "model",
            ..F32
        };
        let mut dice = Dice(0xF00D);
        for _ in 0..200_000 {
            let e = -160 + (dice.roll() % 300) as i32;
            let x = (1.0 + dice.unit())
                * two(e)
                * if dice.roll().is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
            assert_eq!(model.round(x), f64::from(x as f32), "{x:e}");
        }
        for _ in 0..200_000 {
            let (a, b) = (dice.float(-12, 12), dice.float(-12, 12));
            assert_eq!(
                model.add(f64::from(a), f64::from(b)),
                f64::from(a + b),
                "{a} + {b}"
            );
            assert_eq!(F32.add(f64::from(a), f64::from(b)), f64::from(a + b));
        }
        // Its edges: the largest value, overflow, ties, the subnormals.
        assert_eq!(model.largest(), f64::from(f32::MAX));
        assert_eq!(model.epsilon(), f64::from(f32::EPSILON));
        assert_eq!(two(model.exponents.0), f64::from(f32::MIN_POSITIVE));
        assert_eq!(two(model.smallest_exponent()), f64::from(f32::from_bits(1)));
        for x in [
            3.5e38,
            3.402_823_5e38,
            3.402_823_6e38,
            1e-45,
            7e-46,
            2.1e-45,
            1.5 * two(-149),
            2.5 * two(-149),
            1.0 + two(-24),
            1.0 + 3.0 * two(-24),
            0.0,
        ] {
            assert_eq!(model.round(x), f64::from(x as f32), "{x:e}");
            assert_eq!(model.round(-x), f64::from(-x as f32), "{x:e}");
        }
        assert_eq!(model.ulp(1.0), ulp32(1.0));
        assert_eq!(model.ulp(1000.0), ulp32(1000.0));
        assert_eq!(F64.round(0.1), 0.1);
        assert_eq!(F64.add(1.0, two(-53)), 1.0);
        assert_eq!(F64.add(1.0, two(-52)), 1.0 + f64::EPSILON);
        assert_eq!(
            [two(0), two(-1), two(10), two(-1022), two(1023)],
            [1.0, 0.5, 1024.0, f64::MIN_POSITIVE, 8.98846567431158e307]
        );
        assert_eq!([1.0, 0.75, 1024.5, 1e-300].map(exponent), [0, -1, 10, -997]);
    }

    #[test]
    fn the_sixteen_bit_formats_are_what_the_lesson_says() {
        let lesson = precision();
        let text = words(&lesson);
        // f16, from its definition: 5 exponent bits and 10 mantissa bits.
        assert_eq!(F16.bits, 10 + 1);
        assert_eq!(F16.exponents, (1 - 15, (1 << 5) - 2 - 15));
        assert_eq!(F16.epsilon(), two(-10));
        assert_eq!(sig(F16.epsilon(), 2), "0.00098");
        assert_eq!(F16.largest(), (2.0 - two(-10)) * two(15));
        assert_eq!(F16.largest(), 65_504.0);
        assert_eq!(sig(two(F16.exponents.0), 2), "6.1 × 10⁻⁵");
        assert_eq!(F16.smallest_exponent(), -24);
        assert_eq!(sig(two(-24), 1), "6 × 10⁻⁸");
        assert_eq!(sig(two(-25), 1), "3 × 10⁻⁸");
        // bf16: the 8 exponent bits of an f32 and 7 mantissa bits.
        assert_eq!(BF16.bits, 7 + 1);
        assert_eq!(BF16.exponents, F32.exponents);
        assert_eq!(BF16.exponents, (1 - 127, (1 << 8) - 2 - 127));
        assert_eq!(BF16.epsilon(), two(-7));
        assert_eq!(sig(BF16.epsilon(), 2), "0.0078");
        assert_eq!(sig(BF16.largest(), 2), "3.4 × 10³⁸");
        assert_eq!(sig(two(BF16.exponents.0), 2), "1.2 × 10⁻³⁸");
        for part in [
            "ε = 2⁻¹⁰ ≈ 0.00098",
            "(2 − 2⁻¹⁰) × 2¹⁵ = 65 504",
            "2⁻¹⁴ ≈ 6.1 × 10⁻⁵",
            "2⁻²⁴ ≈ 6 × 10⁻⁸",
            "ε = 2⁻⁷ ≈ 0.0078",
            "2⁻¹²⁶ ≈ 1.2 × 10⁻³⁸",
            "2⁻²⁵ ≈ 3 × 10⁻⁸",
        ] {
            assert!(text.contains(part), "{part}");
        }
        // The rounding of f16 at its edges. Python's `struct` format `e`
        // gives the same on each of these (65 520 it refuses to pack).
        assert_eq!(F16.round(1.0 + two(-11)), 1.0);
        assert_eq!(F16.round(1.0 + two(-10)), 1.000_976_562_5);
        assert_eq!(F16.round(1.0 + 3.0 * two(-11)), 1.001_953_125);
        assert_eq!(F16.round(65_519.0), 65_504.0);
        assert_eq!(F16.round(65_520.0), f64::INFINITY);
        assert_eq!(F16.round(two(-24)), two(-24));
        assert_eq!(F16.round(two(-25)), 0.0);
        assert_eq!(F16.round(1.5 * two(-25)), two(-24));
        assert_eq!(F16.round(1e-8), 0.0);
        assert_eq!(F16.round(1e-8 * 65_536.0), 0.000_655_174_255_371_093_8);
        assert!(text.contains("(0.0, 0.0006551742553710938)"));
        // A bf16 is an f32 whose low 16 bits are zero, and the nearest
        // such to the number.
        let mut dice = Dice(0xB16);
        for _ in 0..100_000 {
            let x = f64::from(dice.float(-100, 100));
            let rounded = BF16.round(x);
            let bits = (rounded as f32).to_bits();
            assert_eq!(f64::from(f32::from_bits(bits)), rounded);
            assert_eq!(bits & 0xFFFF, 0, "{x:e}");
            let below = f64::from(f32::from_bits((x as f32).to_bits() & 0xFFFF_0000));
            let above = f64::from(f32::from_bits(
                ((x as f32).to_bits() & 0xFFFF_0000) + 0x1_0000,
            ));
            assert!(rounded == below || rounded == above);
            assert!((rounded - x).abs() <= (below - x).abs().min((above - x).abs()));
        }

        // The update that vanishes: half an ulp of 1 is lost, an ulp is
        // not.
        for (format, half, about) in [
            (BF16, -8, "2⁻⁸ ≈ 0.0039"),
            (F16, -11, "2⁻¹¹ ≈ 0.00049"),
            (F32, -24, "2⁻²⁴ ≈ 6 × 10⁻⁸"),
        ] {
            assert_eq!(format.ulp(1.0), two(half + 1));
            assert_eq!(format.add(1.0, format.store(two(half))), 1.0);
            assert_eq!(
                format.add(1.0, format.store(two(half + 1))),
                1.0 + two(half + 1)
            );
            assert_eq!(format!("{} ≈ {}", pow2(half), sig(two(half), 2)), about);
            assert!(text.contains(about), "{about}");
        }
        for (format, moved) in [(F16, false), (BF16, false), (F32, true), (F64, true)] {
            assert_eq!(
                format.add(1.0, format.store(1e-5)) != 1.0,
                moved,
                "{}",
                format.name
            );
        }
        assert_eq!(BF16.round(1.0 + 0.0039), 1.0);
        assert_eq!(BF16.round(1.0 + 0.004), 1.007_812_5);
        assert_eq!(
            BF16.round(1.0 - 0.003),
            0.996_093_75,
            "below 1 the gap is half as wide"
        );
        assert!(text.contains("1 + 0.0039 stays 1, and 1 + 0.004 becomes 1.0078125"));
        // A thousand of them.
        assert_eq!(repeated(BF16, 1.0, two(-7), STEPS), (2.0, 872));
        assert_eq!(repeated(BF16, 1.0, two(-8), STEPS), (1.0, 1000));
        assert_eq!(repeated(BF16, 1.0, two(-6), STEPS), (4.0, 808));
        assert_eq!(repeated(F16, 1.0, two(-7), STEPS), (8.8125, 0));
        assert_eq!(repeated(F32, 1.0, two(-7), STEPS), (8.8125, 0));
        assert_eq!(repeated(F64, 1.0, two(-7), STEPS), (8.8125, 0));
        assert_eq!(repeated(F32, 1.0, two(-24), STEPS), (1.0, 1000));
        assert_eq!(repeated(F64, 1.0, two(-24), STEPS).1, 0);
        assert_eq!(repeated(F16, 1.0, two(-30), STEPS), (1.0, 1000));
        assert_eq!(BF16.ulp(2.0), two(-6));
        assert_eq!(BF16.add(2.0, two(-7)), 2.0);
        assert!(text.contains("only 128 of the 1 000 updates are applied"));
        assert!(text.contains(
            "872 updates are lost, and it ends at 2 where exact arithmetic ends at 8.8125"
        ));

        // Loss scaling: 2⁻³⁰ is nothing in f16 and a normal number once
        // it is scaled by 2¹⁶, and bf16 holds it as it is.
        let (k, _) = asked(&lesson, "scale");
        assert_eq!(F16.store(two(-30)), 0.0);
        assert!((two(-30) / 1e-9 - 0.93).abs() < 0.01);
        assert_eq!(two(-30 + 16), two(F16.exponents.0));
        assert_eq!(k, 16.0);
        assert_eq!(two(16), 65_536.0);
        assert!(two(-30 + 15) < two(F16.exponents.0));
        assert_eq!(F16.store(two(-14)), two(-14));
        assert_eq!((two(-14) as f32) / 65_536.0_f32, two(-30) as f32);
        assert_eq!(BF16.store(two(-30)), two(-30));
        assert_eq!(BF16.add(1.0, two(-30)), 1.0);
        assert!(
            65_536.0 > F16.largest(),
            "the scale itself is past f16's range"
        );
    }

    #[test]
    fn the_last_figure_runs_the_updates() {
        let lesson = precision();
        // As the lesson shows it.
        let shown = Update::new(&fig("fp-update"));
        assert_eq!((shown.format(), shown.weight, shown.update), (BF16, 0, -4));
        assert!(shown.moves() && !shown.smallest());
        assert_eq!(shown.run(), (16.0, 760));
        let drawn = plain(&shown.draw());
        for part in [
            "weight 1 + update 2⁻⁴, in bf16 (8 significant bits)",
            "one ulp of the weight is 2⁻⁷ ≈ 0.0078",
            "the update is 2⁻⁴ = 0.0625",
            "weight + update is 8 ulp away",
            "the weight moves to 1.0625",
            "1 000 equal updates: 240 applied, 760 lost",
            "the weight ends at 16<",
            "exact arithmetic ends at 63.5",
        ] {
            assert!(drawn.contains(part), "{part} is missing in {drawn}");
        }
        // The goal.
        let (mut update, want) = goal(&lesson, "moves");
        assert!(!update.reached(&want));
        assert!(update.reached("format=bf16&w=0&u=-12&moves=0&lost=1000&stored=kept"));
        assert!(
            update
                .draw()
                .contains("under half an ulp: the sum rounds back to 1")
        );
        for stop in UPDATES.0..=UPDATES.1 {
            update.act(&set("u", f64::from(stop)));
            assert_eq!(update.reached(&want), stop == -7, "{stop}");
            assert_eq!(update.reached("moves=1"), stop >= -7, "{stop}");
        }
        update.act(&set("u", -8.0));
        assert!(
            update
                .draw()
                .contains("exactly half an ulp: the tie goes back to 1")
        );
        update.act(&set("u", -7.0));
        assert!(update.reached(&want));
        let drawn = plain(&update.draw());
        for part in [
            "the weight moves to 1.0078125",
            "1 000 equal updates: 128 applied, 872 lost",
            "the weight ends at 2<",
            "exact arithmetic ends at 8.8125",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert!(plain(&update.readout()).starts_with(
            "In bf16 one ulp of the weight 1 is 2⁻⁷ ≈ 0.0078, and adding 2⁻⁷ ≈ 0.0078 to it gives 1.0078125 (the weight moves to 1.0078125); of 1 000 such updates 128 are applied and 872 lost,"
        ));
        // Another format or another weight is not the goal.
        update.act(&choose("format", 2));
        assert!(!update.reached(&want) && update.reached("lost=0"));
        update.act(&choose("format", 1));
        update.act(&set("w", 3.0));
        assert!(!update.reached(&want));
        update.act(&set("u", -4.0));
        assert!(update.reached("w=3&smallest=1"), "an ulp of 8 is 2⁻⁴");

        // The question on loss scaling sets f16 and 2⁻³⁰.
        let spec = question(&lesson, "scale").figure.clone().expect("a figure");
        let mut under = Update::new(&spec);
        assert_eq!((under.format(), under.update), (F16, -30));
        assert!(under.reached("stored=zero&moves=0&lost=1000"));
        assert!(
            under
                .draw()
                .contains("2⁻³⁰ is under f16's smallest number, 2⁻²⁴: stored as 0")
        );
        under.act(&choose("format", 1));
        assert!(under.reached("stored=kept&moves=0&lost=1000"));
        under.act(&choose("format", 3));
        assert!(under.reached("moves=1&lost=0"));

        for format in 0..FORMATS.len() {
            for weight in WEIGHTS.0..=WEIGHTS.1 {
                for step in UPDATES.0..=UPDATES.1 {
                    let mut figure = Update::new(&fig("fp-update"));
                    figure.act(&choose("format", format));
                    figure.act(&set("w", f64::from(weight)));
                    figure.act(&set("u", f64::from(step)));
                    let (end, lost) = figure.run();
                    assert!(lost <= STEPS && end >= figure.w());
                    assert_eq!(lost == STEPS, !figure.moves(), "{format} {weight} {step}");
                    if weight % 4 == 0 && step % 3 == 0 {
                        assert_fits(&figure, &format!("{format} {weight} {step}"));
                    }
                }
            }
        }
    }

    #[test]
    fn fused_products_nan_and_tolerances() {
        let text = words(&precision());
        // A fused multiply-add rounds once.
        let x = 0.1_f32;
        let p = x * x;
        assert_eq!(x * x - p, 0.0);
        assert_eq!(x.mul_add(x, -p), -4.097_819_3e-10);
        assert_eq!(
            f64::from(x.mul_add(x, -p)),
            f64::from(x) * f64::from(x) - f64::from(p),
            "the exact product less the rounded one"
        );
        assert!(text.contains("assert_eq!(x.mul_add(x, -p), -4.0978193e-10);"));
        // NaN and order.
        let nan = f32::NAN;
        assert_eq!([nan < 1.0, nan > 1.0, nan == 1.0], [false; 3]);
        assert_eq!(1.0_f32.partial_cmp(&nan), None);
        let mut v = [3.0_f32, f32::NAN, -0.0, 1.0, f32::NEG_INFINITY, 0.0];
        v.sort_by(f32::total_cmp);
        assert_eq!(format!("{v:?}"), "[-inf, -0.0, 0.0, 1.0, 3.0, NaN]");
        assert!(text.contains("// [-inf, -0.0, 0.0, 1.0, 3.0, NaN]"));
        let mut signed = [1.0_f32, f32::NAN, -f32::NAN, f32::INFINITY];
        signed.sort_by(f32::total_cmp);
        assert!(signed[0].is_nan() && signed[0].is_sign_negative());
        assert!(signed[3].is_nan() && signed[3].is_sign_positive());
        assert_eq!((signed[1], signed[2]), (1.0, f32::INFINITY));
        // The two rules for "close", as their documentation writes them.
        let isclose = |a: f64, b: f64, rel: f64, abs: f64| {
            (a - b).abs() <= (rel * a.abs().max(b.abs())).max(abs)
        };
        let allclose =
            |a: f64, b: f64, rtol: f64, atol: f64| (a - b).abs() <= atol + rtol * b.abs();
        assert!(!isclose(1e-9, 0.0, 1e-9, 0.0));
        assert!(isclose(1.0, 1.0 + 1e-10, 1e-9, 0.0));
        assert!(allclose(1e-9, 0.0, 1e-5, 1e-8));
        assert!(allclose(1e-9, 2e-9, 1e-5, 1e-8));
        assert!(!allclose(1.0, 1.001, 1e-5, 1e-8));
    }

    #[test]
    fn odd_parameters_start_a_figure_that_works() {
        for spec in [
            fig("fp-sum")
                .set("seq", "nothing")
                .set("method", "?")
                .set("n", -5)
                .set("big", 99),
            fig("fp-sum").set("n", 2_000_000_000_i64).set("big", 2),
            fig("fp-cancel").set("f", "x").set("stop", 400),
            fig("fp-cancel").set("stop", -400),
            fig("fp-softmax").set("scale", 0).set("shift", 12345),
            fig("fp-softmax").set("scale", 999).set("shift", -15),
            fig("fp-update")
                .set("format", "f8")
                .set("w", 100)
                .set("u", 100),
            fig("fp-update").set("w", -100).set("u", -100),
        ] {
            let mut figure = figure(&spec).expect("a figure");
            assert_fits(figure.as_ref(), &format!("{spec:?}"));
            for control in figure.controls() {
                if let Control::Slider { id, min, max, .. } = control {
                    for value in [f64::NAN, min - 10.0, max + 10.0, (min + max) / 2.0] {
                        figure.act(&set(id, value));
                        assert_fits(figure.as_ref(), &format!("{spec:?} {id} {value}"));
                    }
                }
            }
            figure.act(&Action::Tick);
            figure.act(&Action::Press("nothing".to_owned()));
            figure.act(&choose("nothing", 9));
            assert!(figure.ticking().is_none());
        }
        let snapped = Softmax::new(&fig("fp-softmax").set("shift", -15));
        assert_eq!(snapped.shift, -10);
        assert_eq!(SumOrder::new(&fig("fp-sum").set("n", 5000)).n(), 10_000);
        // What the numbers look like.
        assert_eq!(sig(0.000_123_456, 3), "0.000123");
        assert_eq!(sig(123_456.7, 3), "123457");
        assert_eq!(sig(-4.5e-9, 2), "−4.5 × 10⁻⁹");
        assert_eq!(sig(1e6, 3), "1 × 10⁶");
        assert_eq!(sig(f64::NAN, 3), "NaN");
        assert_eq!(sig(f64::NEG_INFINITY, 3), "−∞");
        assert_eq!(sig(-0.0, 3), "0");
        assert_eq!(show32(-1_002_001.7), "−1\u{202f}002\u{202f}001.7");
        assert_eq!(
            show32(1_073_741_824.0),
            "1\u{202f}073\u{202f}741\u{202f}824"
        );
        assert_eq!(show32(0.1), "0.1");
        assert_eq!(show32(-0.0), "0");
        assert_eq!(show64(8.8125), "8.8125");
        assert_eq!(pow2(-8), "2⁻⁸");
        assert_eq!(pow2(24), "2²⁴");
        assert_eq!(pow2_about(3), "2³ = 8");
        assert_eq!(pow2_about(-4), "2⁻⁴ = 0.0625");
        assert_eq!(pow2_about(-8), "2⁻⁸ ≈ 0.0039");
        assert_eq!(pow2_about(-30), "2⁻³⁰ ≈ 9.3 × 10⁻¹⁰");
    }
}
