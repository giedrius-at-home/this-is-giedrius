//! Lesson 6: the roofline model: compute bound or memory bound.
//!
//! Its figures: a machine's peak arithmetic rate built from its factors,
//! a loop turned into bytes of memory traffic and an arithmetic
//! intensity, the roofline itself on logarithmic axes with a loop placed
//! under it, and the same roofline as the cores of a socket are added.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![roofline()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "roof-peak" => Box::new(Peak::new(spec)),
        "roof-kernel" => Box::new(Traffic::new(spec)),
        "roof-plot" => Box::new(Roof::new(spec)),
        "roof-cores" => Box::new(Cores::new(spec)),
        _ => return None,
    })
}

fn roofline() -> Lesson {
    Lesson::new(
        "performance",
        "roofline",
        "The roofline: compute bound or memory bound",
        25,
    )
    .summary("Work out a machine's peak arithmetic rate and a loop's arithmetic intensity, and from those two and the memory bandwidth say how fast the loop can run at most, which of the two ceilings holds it, and what kind of change can still help.")
    .text(
        r#"The lessons before this one each made a loop faster: a tighter layout, a better loop order, vector instructions. Each time you had to measure to learn what the change was worth. This lesson gives you the estimate that comes *before* the measurement: for a loop and a machine, the most the loop can possibly reach, and the name of what holds it there. The model is called the **roofline**. It takes three numbers and one line of arithmetic.

A numerical loop needs two things from the machine: arithmetic, and the bytes to do it on. Each has a ceiling.

The first ceiling is the **peak arithmetic rate**. Its unit is the **FLOP**, one floating-point operation: an add or a multiply. Rates are given in GFLOP/s, 10⁹ operations a second. (You will also read "flops" and GFLOPS. They mean the same.)

The best instruction a core has for this is the **fused multiply-add**, or **FMA**: a × b + c in one instruction, rounded once, and counted as 2 FLOP. On a vector register it does that in every lane at once. So the most a machine can compute is a product of five numbers:

```
peak = cores × frequency × FMA units × lanes × 2
```

- **frequency**: the cycles in a second.
- **FMA units**: how many FMA instructions one core can start in each cycle. Many current cores have two.
- **lanes**: the register's bits ÷ the element's bits, as in the vectorisation lesson.
- **2**: the multiply and the add that each lane does."#,
    )
    .text(
        "Two cores worked through, with `f64` elements.

**An x86 core with AVX2**, as in a recent laptop or desktop. Its 256-bit registers hold 256 ÷ 64 = 4 lanes, it has two FMA units, and say it runs at 3.0 GHz:

```
3.0 × 10⁹ cycles/s × 2 units × 4 lanes × 2 FLOP = 48 × 10⁹ FLOP/s = 48 GFLOP/s
```

**A core of your ARM server.** `lscpu` names it a Neoverse-N1, and the `asimd` among its flags is NEON: 128-bit registers, so 128 ÷ 64 = 2 lanes of `f64`. It has two vector units and both can do an FMA. Chips built from this core run at about 3 GHz:

```
3.0 × 2 × 2 × 2 = 24 GFLOP/s for one core, 48 GFLOP/s for both
```

In `f32` every register holds twice the lanes, so both peaks double. That is one more reason why `float32` is the usual type in machine learning.

Two cautions about this number:

- The frequency is an \"about\". A chip lowers its clock when all of its cores are busy, and several generations of Intel server chips lower it further while the 512-bit registers are in heavy use. A virtual machine may not be told its frequency at all: `lscpu` on your server prints none.
- The peak is the speed of a loop that does nothing but FMAs on numbers that are already in registers. No real loop reaches it. A very good one comes close.",
    )
    .figure(
        fig("roof-peak"),
        "A peak built from its factors. It starts as the x86 core above. Each strip is one FMA unit, with its register cut into lanes. Change the register and the element type, add cores, and press the second FMA unit to take it away.",
    )
    .number(
        "peak",
        "A server core runs at 2.5 GHz while its two 512-bit FMA units are busy. What is its peak for `f32` arithmetic, in GFLOP/s?",
        160.0,
        "GFLOP/s",
        "A 512-bit register holds 512 ÷ 32 = 16 lanes of `f32`. Then 2.5 GHz × 2 units × 16 lanes × 2 FLOP = 160 GFLOP/s.

The two tempting answers are both 80. One forgets that an FMA is two operations, a multiply and an add. The other takes 8 lanes, which is right for `f64` and gives that type's peak. A socket of 32 such cores has a peak of 32 × 160 = 5 120 GFLOP/s in `f32`: about 5 TFLOP/s, a number you can set beside a GPU's later in this lesson.",
    )
    .hint("Lanes first: 512 ÷ 32. Every lane of every FMA is 2 FLOP.")
    .goal(
        "neon",
        "The figure shows the x86 core: 48 GFLOP/s. Switch the registers to NEON's 128 bits, and bring the peak back to 48 GFLOP/s. There are two ways that leave the frequency alone: find one, then the other.",
        fig("roof-peak"),
        "gflops=48&register=128",
        "With 128-bit registers the core has 2 lanes of `f64` and a peak of 3.0 × 2 × 2 × 2 = 24 GFLOP/s. The missing factor of two can come from either end of the product.

- **A second core**: 2 × 24 = 48 GFLOP/s. This is your server: both of its cores together, working in `f64`, have the peak of one AVX2 core.
- **`f32` elements**: 128 ÷ 32 = 4 lanes, and 3.0 × 2 × 4 × 2 = 48 GFLOP/s from one core.

The formula does not care which factor you raise, and that is how machines are compared. A chip with narrow registers and many cores can have the same peak as one with wide registers and few. What differs is how easily a program reaches it: lanes are filled by the compiler, cores by threads you have to write.",
    )
    .hint("The peak is a product: halve one factor and you must double another. Which factors can still grow?")
    .text(
        "The second ceiling is the **memory bandwidth** B: the bytes a second that main memory can deliver to the cores and take back. You met it in How bits move. The next lesson shows where the number comes from and how to measure it, with a small benchmark called STREAM. For now take round figures: about 10 to 20 GB/s for one core alone, and about 100 to 400 GB/s for all the cores of a server socket together, the high end on the newest chips.

Whether B matters depends on the loop, through one number. The **arithmetic intensity** I of a loop is the operations it does for each byte it moves between memory and the processor:

```
I = FLOP per iteration ÷ bytes of memory traffic per iteration
```

A loop of intensity I needs one byte for every I operations, and memory hands over at most B bytes a second. So memory allows the loop at most I × B operations a second: at 16 GB/s, a loop with I = 0.1 gets 1.6 GFLOP/s at the very most, whatever its core could compute.

The FLOP you count in the source. The bytes take three rules, for arrays that are far too large for the caches:

1. An element the loop **reads** comes in from memory once: 8 bytes for an `f64`, 4 for an `f32`.
2. An element the loop **writes** goes back to memory: the same bytes again.
3. A store into a cache line that is not in the cache makes the core **read that line first**. A core has to own a whole line before it writes any part of it (the rule behind false sharing), and it cannot know that you are about to overwrite all 64 bytes. This is the **write-allocate** read. So writing a *new* array costs twice its size in traffic: once in, once out.

Scalars and loop counters live in registers and cost nothing.

Three loop bodies, on `f64`:

```rust
// Dot product: x and y come in. 16 bytes, 2 FLOP.
s += x[i] * y[i];

// axpy, in place: x and y come in, y goes back. 24 bytes, 2 FLOP.
y[i] += a * x[i];

// The same into a new array: x, y and z's line come in, z goes back. 32 bytes, 2 FLOP.
z[i] = a * x[i] + y[i];
```

In `axpy` (its name in BLAS: a times x plus y) rule 3 costs nothing: the loop reads `y[i]` anyway, so the line is already in the cache when the store comes. In the third loop it costs 8 of the 32 bytes. A **non-temporal store**, also called a streaming store, avoids that: it sends a whole line to memory without reading it first and without keeping it in the cache. On x86 these are the `movnt` instructions (`_mm_stream_pd` in Rust's `std::arch`), and the C library's `memcpy` uses them for large blocks. With them the third loop moves 24 bytes.

> Some recent cores, Arm's Neoverse among them, notice a long run of whole-line stores and skip the read by themselves. So 32 bytes is the safe count for a loop that fills a new array, and 24 the best case: measure which one you have.",
    )
    .number(
        "dot",
        "A dot product, `s += x[i] * y[i]`, runs over two large arrays of `f32`. What is its arithmetic intensity, in FLOP per byte?",
        0.25,
        "FLOP per byte",
        "Each iteration multiplies once and adds once: 2 FLOP. It reads one `f32` from each array, 2 × 4 = 8 bytes, and writes nothing to memory, because `s` stays in a register. So I = 2 ÷ 8 = 0.25 FLOP per byte.

On `f64` the same loop moves 16 bytes and has I = 0.125. The arithmetic did not change, the bytes did. Halving the element is the cheapest way there is to double a loop's intensity, when the precision allows it.",
    )
    .hint("Count the FLOP in the statement, then the bytes that come from memory: one `f32` from each array.")
    .figure(
        fig("roof-kernel"),
        "A loop, described by what it moves. It starts as `axpy` on `f64`. Every arrow is one transfer between memory and the core, with its bytes per element. Change what the loop writes, and watch the write-allocate arrow come and go.",
    )
    .goal(
        "fuse",
        "This is `axpy` on `f64`: 2 FLOP for 24 bytes. Keep the same two arrays and the write in place, and bring the intensity to at least 0.25 FLOP per byte.",
        fig("roof-kernel"),
        "reads=2&write=inplace&min=0.25",
        "There are two levers, and you need both or a lot of one.

**The element type.** In `f32` the three transfers are 4 bytes each: 2 FLOP ÷ 12 bytes = 0.167. Better, and not enough.

**The operations per pass.** Suppose the next loop in the program walks the same two arrays and does one more operation on each element. Run as two loops, the arrays travel twice. **Fused** into one loop, they travel once and the pass does 3 FLOP: 3 ÷ 12 = 0.25. With four operations it is 0.33.

In `f64` alone it takes 6 operations in one pass: 6 ÷ 24 = 0.25. Fusing never changes the arithmetic that gets done. It changes how many times the bytes are moved for it, and that is the only thing a memory-bound loop is short of.",
    )
    .hint("Halving the element halves the bytes. More operations in the same pass over the arrays cost no bytes at all.")
    .text(
        "Now put the two ceilings together. Memory allows a loop I × B operations a second, and the core allows the peak. The loop gets the smaller of the two:

```
attainable rate = min(peak, I × B)
```

The units agree: FLOP per byte × GB/s = GFLOP/s.

Take the x86 core with its 48 GFLOP/s, and say that it draws 16 GB/s when it runs alone. `axpy` on `f64` has I = 2 ÷ 24 = 1/12:

```
min(48, 1/12 × 16) = min(48, 1.33) = 1.33 GFLOP/s
```

Memory decides, and by a wide margin. The loop is **memory bound**: its FMA units spend most of their time waiting for bytes. A loop for which I × B comes out above the peak is **compute bound**: the bytes arrive faster than the core can use them.

The border between the two is the **ridge point**, the intensity at which both limits are equal:

```
I* = peak ÷ B = 48 ÷ 16 = 3 FLOP per byte
```

The ridge belongs to the machine, not to the loop. On this core every loop under 3 FLOP per byte is memory bound, and every loop over 3 is compute bound.

Draw the attainable rate against I and you get the picture the model is named after: a slope that rises with I up to the ridge, and from there a flat roof at the peak. Both axes are logarithmic, because loops range from 0.03 to over 100 FLOP per byte and machines from 1 to thousands of GFLOP/s. On such axes I × B is a straight line, and a larger B moves the line up without tilting it.

> The bound is for data that streams from main memory. A loop whose arrays fit in a cache is fed by the cache, which delivers many times B, so a small `axpy` can run near the peak. The roofline is about the large case, which is the one that takes the time.",
    )
    .about(
        "rate",
        "A desktop's memory delivers 20 GB/s to one core, and the core's peak is 48 GFLOP/s. At most how many GFLOP/s can `axpy` on large `f64` arrays reach there?",
        1.667,
        0.02,
        "GFLOP/s",
        "I = 2 FLOP ÷ 24 bytes = 1/12, and 1/12 × 20 GB/s = 1.67 GFLOP/s. That is far under 48, so the minimum is the memory's term and the loop is memory bound. It can use 1.67 ÷ 48 = 3.5% of the peak.

In the units of the measuring lesson: 20 GB/s ÷ 24 bytes is 833 million elements a second, which at 3.0 GHz is 3.6 cycles per element. At the peak the core would finish 8 elements every cycle (2 units × 4 lanes). So when you measure a large `axpy` at three or four cycles per element, nothing is wrong with the code. The memory is setting the pace.

The tempting mistakes are in the bytes: 16 forgets that `y` also goes back to memory, and 8 counts one array.",
    )
    .hint("Intensity first: 2 FLOP over the bytes of x in, y in and y out. Then multiply by B and compare with the peak.")
    .figure(
        fig("roof-plot"),
        "The roofline of the x86 core, with `axpy` on it. The dot is the most the loop can reach, and the shaded area under the roof is everything this machine can do. Raise the peak, then the bandwidth, and watch which of the two moves the dot. Then try the other loops.",
    )
    .goal(
        "lift",
        "`axpy` reaches 1.33 GFLOP/s on this machine. You may change the machine, not the loop. Make `axpy` at least twice as fast.",
        fig("roof-plot"),
        "kernel=axpy&min=2.66",
        "Only the bandwidth does it. At 32 GB/s the loop reaches 1/12 × 32 = 2.67 GFLOP/s, twice what it had.

Now try the peak. Take it all the way to 3 072 GFLOP/s, a whole server's worth of wide registers and cores, and the dot does not move: min(3 072, 1.33) is still 1.33. A loop on the slope answers to B and to nothing else. Wider registers, FMA and a faster clock all raise a roof that the loop is nowhere near.

This is why an elementwise NumPy expression over large arrays is hardly faster on a machine with AVX-512 than on one with AVX2, and why the cheapest way to speed up a memory-bound job is often to stop looking at the processor.",
    )
    .hint("Raise the peak as far as it goes and read the rate. Then go back and raise the other slider.")
    .text(
        "The loops that matter in practice, placed by the same counting. All are on `f64`, and all on data too large for the cache.

**A stencil.** Every point of a grid becomes the average of its four neighbours, written to a second grid:

```rust
b[i][j] = 0.25 * (a[i - 1][j] + a[i + 1][j] + a[i][j - 1] + a[i][j + 1]);
```

Three adds and a multiply: 4 FLOP. The statement reads four values of `a`, but each element of `a` comes from memory only once, as long as three rows of the grid fit in the cache: a value is then still there when the next two rows need it. That makes 8 bytes for `a` and, by rule 3, 16 for the new `b`: I = 4 ÷ 24 ≈ 0.17. An image filter on one channel is the same loop with other weights. The convolutions of a neural network, over many channels, reuse every value many times and behave like the matrix multiply below.

**Sparse matrix times vector.** In the usual compressed-row format each stored entry is a value and the column it stands in:

```rust
y[r] += val[k] * x[col[k] as usize];
```

2 FLOP for 8 bytes of `val`, 4 bytes of `col` (a `u32`), and one element of `x`, fetched through the index. When neighbouring entries use neighbouring columns and `x` is read once for each entry, that element is 8 more bytes: I = 2 ÷ 20 = 0.1. (An `x` that stays in the cache costs almost nothing, and I approaches 2 ÷ 12 ≈ 0.17. The row pointers and `y` are paid once a row, which is small beside the row's entries.) When the columns are scattered, every `x[col[k]]` pulls in a whole 64-byte line for one value: 2 ÷ 76 ≈ 0.026. Graph algorithms and embedding lookups have this shape: a low intensity, and an order of access that the prefetcher cannot follow.

**Dense matrix multiply**, C = A · B with n × n matrices: 2 FLOP in the innermost statement, 2n³ in all. Unblocked, in the `ikj` order of the loops lesson, each row of C needs every element of B once: 8n² bytes for 2n² FLOP, so I = 2n² ÷ 8n² = 0.25, however large n is. (The rows of A and C add n times less.) Memory bound, like everything else on this list.

Blocked into b × b tiles that fit in the cache, one tile product does 2b³ FLOP. Count every tile as fetched afresh: A's and B's come in, C's comes in and goes back, four transfers of 8b² bytes:

```
I = 2b³ ÷ 32b² = b ÷ 16
```

The intensity now *grows with the block size*: 1 at b = 16, 4 at b = 64. That is what blocking is, seen from this lesson: the same arithmetic on fewer bytes, a move to the right along the roofline until the loop stands under the flat part. (A loop order that keeps one tile in the cache across several products moves fewer bytes still.)",
    )
    .goal(
        "onridge",
        "The blocked multiply with b = 16 has I = 1, and on this core memory holds it to 16 GFLOP/s. Leave the machine as it is and find the smallest block size at which the core's peak, not the memory, is the limit.",
        fig("roof-plot").set("kernel", "blocked").set("block", 16),
        "kernel=blocked&peak=48&bw=16&regime=ridge",
        "b = 48. The ridge of this machine is 48 ÷ 16 = 3 FLOP per byte, the blocked multiply has I = b ÷ 16, and b ÷ 16 = 3 gives b = 48. There min(48, 3 × 16) = 48: the loop sits on the ridge and both limits hold at once.

Check the block against the cache, as in the loops lesson: three tiles of 48 × 48 `f64` are 3 × 48² × 8 = 55 296 bytes, 54 KiB. That is too much for a 32 KiB L1 and far within an L2. So two conditions meet in the choice of b: large enough to get past the ridge, small enough for the tiles to fit.

A larger block gains nothing more from the memory side: at b = 64 the loop is compute bound and reaches the same 48. From here on the work is that of the vectorisation lesson, which is why the course's build blocks first and vectorises after.",
    )
    .hint("Work out the ridge, peak ÷ B. Then solve b ÷ 16 = ridge.")
    .text(
        "The roofline tells you which kind of work can pay before you do any of it.

**Under the slope, memory bound: move fewer bytes for each operation.** Nothing else helps.

- **Smaller elements.** `f32` in place of `f64` halves the bytes. Weights quantised to `int8` are a quarter of that again.
- **Fused loops.** NumPy is the usual offender: `z = a * x + y` runs as two loops. The first writes `a * x` to a temporary array (8 bytes in, 16 for the new array), the second adds `y` (16 bytes in, 8 out at best). That is at least 48 bytes for 2 FLOP, where one in-place loop needs 24. (The 48 counts on NumPy adding into its own temporary in place, which it does for large arrays; otherwise it is 56.) The `numexpr` package and PyTorch's `y.add_(x, alpha=a)` do it in one pass. `np.multiply(x, a, out=t)` only saves allocating the temporary, and still makes two passes.
- **Blocking**, as above, when the algorithm uses its data more than once.
- **Compression.** A column stored in fewer bytes and unpacked in the cache trades arithmetic, which the loop has to spare, for bandwidth, which it does not. That is part of why dictionary and bit-packed encodings scan fast.

**Under the flat roof, compute bound: use more of the core.** The peak assumed everything, and each thing a loop leaves out is a lower roof of its own. For the 48 GFLOP/s core:

- no SIMD: 1 lane in place of 4, so 12 GFLOP/s;
- SIMD without FMA: a multiply and an add are then two instructions, so 24 GFLOP/s;
- one accumulator in a reduction: an FMA takes about 4 cycles and each has to wait for the one before, so one finishes every 4 cycles where the two units could have started 8. That is 48 ÷ 8 = 6 GFLOP/s, and the cure is the vectorisation lesson's: several accumulators;
- one thread, on a machine with many cores.

Rust never fuses a multiply and an add for you, because the fused result is rounded differently. You ask for it:

```rust
pub fn axpy(a: f64, x: &[f64], y: &mut [f64]) {
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi = a.mul_add(*xi, *yi);
    }
}
```

On your server, `rustc -O` compiles this body to `fmla`, one FMA on two lanes, and the plain `*yi += a * *xi` to an `fmul` and an `fadd`. On x86, build with `-C target-cpu=native` first: without the FMA feature switched on, `mul_add` becomes a call into a maths library and is far slower than the two instructions it replaced.

A measurement can then be read in two ways. On the roof, the loop is as fast as this machine allows, and only another loop or another machine will do better. Well under both roofs, neither memory nor arithmetic is the limit yet and something else is in the way: a loop that did not vectorise, a dependency chain, an order of access the prefetcher cannot follow.",
    )
    .multi(
        "fewer",
        "A loop over large `f64` arrays has I = 1/12 and is measured at 1.3 GFLOP/s on the core of the figure (peak 48 GFLOP/s, 16 GB/s). Which of these changes can make it faster?",
        &[
            "Store the arrays as `f32`",
            "Rewrite the loop with AVX-512 intrinsics",
            "Fuse it with the next loop, which walks the same arrays",
            "Replace `a * x + y` by `a.mul_add(x, y)`",
            "Run it on a machine whose memory gives a core 32 GB/s",
        ],
        &[0, 2, 4],
        "1/12 × 16 = 1.33 GFLOP/s: the loop is already at the memory's limit, on the slope, and uses under 3% of the peak. On the slope the rate is I × B, so only a larger I or a larger B can help.

`f32` halves the bytes and doubles I. Fusing puts two loops' operations on one pass of bytes, which also raises I. Faster memory raises B.

AVX-512 and `mul_add` are the tempting ones, because they are what makes a loop fast in every benchmark that fits in the cache. Both raise the peak: twice the lanes, and one instruction where there were two. This loop is not short of arithmetic. Its FMA units are idle most of the time already, and they would only wait faster.",
    )
    .hint("Where is the loop: on the slope or under the flat roof? Which numbers does its rate depend on there?")
    .text(
        "More cores change the two ceilings in different ways. Each core brings its own FMA units, so the peak is the number of cores × one core's peak, with no limit but the count. The memory channels are shared: every core draws on the same B, and a few cores are enough to take all of it. Why that is, and how many it takes, is the next lesson.

Take a socket of 32 of the x86 cores. Each can draw 16 GB/s alone, and the socket's memory delivers 128 GB/s in all:

```
peak(n) = n × 48 GFLOP/s
B(n)    = min(n × 16, 128) GB/s
```

Up to 8 cores both grow together, and the ridge stays at 3. Past 8, only the peak grows. With all 32 cores the peak is 1 536 GFLOP/s, B is still 128 GB/s, and the ridge has moved to 1 536 ÷ 128 = 12 FLOP per byte. Loops that were compute bound on one core are memory bound on the full socket. A machine with more cores is a machine whose ridge lies further to the right.",
    )
    .figure(
        fig("roof-cores").set("cores", 2),
        "The roofline of one core (dashed) and of the cores in use (solid), for the socket above. It starts at the size of your server, two cores. The bars underneath are the same loop's speed-up at every core count. Slide the cores up and watch the roof, the ridge and the bars.",
    )
    .goal(
        "enough",
        "Set the fewest cores that already give `axpy` all the speed this socket has for it.",
        fig("roof-cores").set("cores", 2),
        "kernel=axpy&knee=1",
        "8 cores. `axpy` is on the slope at every core count, so its rate is I × B(n) = min(n × 16, 128) ÷ 12. Eight cores draw the full 128 GB/s and reach 10.7 GFLOP/s, 8 times one core. The other 24 add nothing: at 32 cores `axpy` uses 10.7 of 1 536 GFLOP/s, 0.7% of the peak.

Now pick the blocked multiply at b = 64. With I = 4 it is compute bound on one core, where the ridge is 3, and it scales with the peak for the first 10 cores. At 11, memory catches up with it: 4 × 128 = 512 GFLOP/s, a third of what the socket could compute. To use all 32 cores it must clear the socket's ridge of 12, which takes b = 192. Three such tiles are 3 × 192² × 8 = 884 736 bytes, 864 KiB, so that needs a core whose L2 holds 1 MiB or more.

The loop that scales to every core is the one with intensity to spare. The next lesson is about B(n) itself.",
    )
    .hint("The loop is memory bound, so follow the bandwidth, not the peak: how many cores does it take to draw 128 GB/s?")
    .text(
        "A GPU has the same picture with other numbers. An NVIDIA A100 with 40 GB, the card in many GPU nodes of Snellius, the Dutch national supercomputer, is rated at about 19 500 GFLOP/s in `f32`, and its own memory delivers about 1 555 GB/s. Both are some twelve times the figures of the socket above, so the ridge is nearly where the socket's was:

```
I* = 19500 ÷ 1555 ≈ 12.5 FLOP per byte
```

Its tensor cores, which do matrix multiplies and nothing else, are rated at about 312 000 GFLOP/s on 16-bit floats, and for those the ridge is near 200.

This sorts the parts of a training step:

- **Compute bound**: the large matrix multiplies inside linear layers, attention and convolutions. Their intensity grows with the size of the matrices, as b ÷ 16 did, and the libraries block them for you: a BLAS on the processor, cuBLAS and cuDNN on the GPU. This is where the rated FLOP are spent, and where wider vectors, lower precision and tensor cores pay.
- **Memory bound**: everything elementwise. An activation, a normalisation, a residual add and the optimiser's update of every weight are all `axpy`-like: one or two operations per element, whole tensors in and out. The plain SGD step, `w.add_(g, alpha=-lr)` in PyTorch, *is* `axpy`.

A chain of elementwise operations, run one after the other, moves every tensor through memory once per operation and uses a percent or two of the peak. That is why frameworks fuse them: an optimiser that updates a weight in one pass (`fused=True` on PyTorch's `Adam` and `AdamW`), and compilers that merge neighbouring elementwise operations into one loop (`torch.compile`, XLA under JAX).",
    )
    .about(
        "share",
        "A training step on that GPU updates its weights with the plain SGD step, `w.add_(g, alpha=-lr)`, on large `f32` tensors. What percentage of the GPU's 19 500 GFLOP/s can this update use at most? Its memory delivers 1 555 GB/s.",
        1.33,
        0.05,
        "%",
        "Per element the update reads `g` and `w` and writes `w` back: 3 × 4 = 12 bytes, for 2 FLOP. So I = 2 ÷ 12 = 1/6 FLOP per byte, far left of the GPU's ridge at 12.5.

The memory's term is 1/6 × 1 555 = 259 GFLOP/s, and 259 ÷ 19 500 = 1.33% of the peak.

So while the optimiser runs, about 99% of the arithmetic you rented stands idle, and a GPU with more arithmetic on the same memory would change nothing. What changes it is the left side of the fraction: more operations for each pass over the weights. Adam does about a dozen operations per weight. Done as separate elementwise calls, each one is a pass like this one. Fused, they share one.",
    )
    .hint("Bytes per element first: two `f32` tensors read, one written back. Then I × B, then its share of the peak.")
    .text(
        r#"To place a real loop on the picture you need three numbers and no new tool. The peak comes from the processor's data, as in the first figure. B comes from STREAM, in the next lesson. The loop's own point you measure: count the FLOP of one iteration in the source, multiply by the iterations, and divide by a time taken in the way of the measuring lesson. Its intensity is the same FLOP over the bytes you counted. If the point lies on the roof, you are done with that loop on that machine. If it lies under the roof, the gap is what there is to win.

The model comes from a paper of 2009 by Samuel Williams, Andrew Waterman and David Patterson: "Roofline: an insightful visual performance model for multicore architectures". Two tools take the counting off your hands. **LIKWID**, from the computing centre of the university in Erlangen, measures a loop's FLOP rate and its memory traffic with the processor's hardware counters. **Intel Advisor** draws the whole chart, with a point for every loop of a program."#,
    )
    .text(
        "**What you can do now**

- Work out a machine's peak: cores × frequency × FMA units × lanes × 2.
- Count a loop's bytes of memory traffic, with the write-allocate read where a store fills a new array, and turn them into an arithmetic intensity.
- Give the most a loop can reach, min(peak, I × B), and say whether it is memory bound or compute bound.
- Find a machine's ridge point, and the block size that takes a blocked multiply past it.
- Choose the kind of change that can still help: fewer bytes per operation under the slope, more of the core under the flat roof.
- Say why more cores move the ridge to the right, and why elementwise operations use a percent or two of a GPU.

Next: memory bandwidth and why more cores stop helping.",
    )
}

// Helpers.

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A value to about three figures: "0.0833", "2.67", "10.7", "1 536".
fn sig(value: f64) -> String {
    if value.is_nan() || value <= 0.0 {
        "0".to_owned()
    } else if value >= 99.95 {
        grouped(value.round() as u128)
    } else if value >= 9.995 {
        tidy(value, 1)
    } else if value >= 0.9995 {
        tidy(value, 2)
    } else {
        let places = (2.0 - value.log10().floor()).clamp(0.0, 9.0) as usize;
        tidy(value, places)
    }
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// Whether `value` is the number `want` names, to one part in a thousand.
fn near(value: f64, want: &str) -> bool {
    want.parse::<f64>()
        .is_ok_and(|want| (value - want).abs() <= want.abs().max(1.0) * 1e-3)
}

/// Whether `value` is the number `want` names or more.
fn at_least(value: f64, want: &str) -> bool {
    want.parse::<f64>().is_ok_and(|want| value >= want - 1e-9)
}

/// Which of `stops` is nearest to `value`, by ratio.
fn nearest(stops: &[u32], value: f64) -> usize {
    let off = |at: usize| (f64::from(stops[at]).ln() - value.max(1e-9).ln()).abs();
    (0..stops.len())
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))
        .unwrap_or(0)
}

/// A coordinate to a tenth of a unit.
fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

// The model.

/// The lanes of a register of `register` bits holding elements of
/// `element` bits.
pub fn lanes(register: u32, element: u32) -> u32 {
    register / element
}

/// A machine's peak arithmetic rate in GFLOP/s: every FMA unit of every
/// core does a multiply and an add in every lane, every cycle.
pub fn peak(ghz: f64, units: u32, lanes: u32, cores: u32) -> f64 {
    ghz * f64::from(units * lanes * 2 * cores)
}

/// The most a loop of `intensity` FLOP per byte can reach, in GFLOP/s, on
/// a machine with a `peak` in GFLOP/s and a `bandwidth` in GB/s.
pub fn attainable(peak: f64, bandwidth: f64, intensity: f64) -> f64 {
    peak.min(intensity * bandwidth)
}

/// The intensity at which the memory's limit meets the peak.
pub fn ridge(peak: f64, bandwidth: f64) -> f64 {
    peak / bandwidth
}

/// Which ceiling holds a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    /// I × B is under the peak.
    Memory,
    /// Both limits are equal.
    Ridge,
    /// I × B is over the peak.
    Compute,
}

impl Regime {
    pub fn of(peak: f64, bandwidth: f64, intensity: f64) -> Self {
        let memory = intensity * bandwidth;
        if (memory - peak).abs() <= peak * 1e-9 {
            Self::Ridge
        } else if memory < peak {
            Self::Memory
        } else {
            Self::Compute
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Ridge => "ridge",
            Self::Compute => "compute",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Memory => "memory bound",
            Self::Ridge => "on the ridge",
            Self::Compute => "compute bound",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Memory => "lf-warn",
            Self::Ridge => "lf-accent",
            Self::Compute => "lf-good",
        }
    }
}

/// What a loop stores to memory on each iteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    /// Nothing: a reduction into a register.
    None,
    /// Into one of the arrays it reads.
    InPlace,
    /// Into a new array, with ordinary stores: the line is read first.
    Fresh,
    /// Into a new array, with non-temporal stores.
    Streamed,
}

impl Write {
    const ALL: [Self; 4] = [Self::None, Self::InPlace, Self::Fresh, Self::Streamed];

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::InPlace => "inplace",
            Self::Fresh => "fresh",
            Self::Streamed => "streamed",
        }
    }

    /// The transfers of one element that the store adds to the reads.
    pub fn transfers(self) -> u32 {
        match self {
            Self::None => 0,
            Self::InPlace | Self::Streamed => 1,
            Self::Fresh => 2,
        }
    }
}

/// A loop over large arrays, as the roofline sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop {
    /// The arrays it reads an element of.
    pub reads: u32,
    /// Floating-point operations per iteration.
    pub flops: u32,
    /// Bytes in an element.
    pub size: u32,
    pub write: Write,
}

/// `y[i] += a * x[i]` on `f64`.
pub const AXPY: Loop = Loop {
    reads: 2,
    flops: 2,
    size: 8,
    write: Write::InPlace,
};
/// `s += x[i] * y[i]` on `f64`.
pub const DOT: Loop = Loop {
    reads: 2,
    flops: 2,
    size: 8,
    write: Write::None,
};
/// A four-neighbour average from one grid into another: each element of
/// the grid read comes from memory once.
pub const STENCIL: Loop = Loop {
    reads: 1,
    flops: 4,
    size: 8,
    write: Write::Fresh,
};
/// The inner statement of an unblocked matrix multiply: for each row of
/// the result, every element of B comes from memory once.
pub const NAIVE: Loop = Loop {
    reads: 1,
    flops: 2,
    size: 8,
    write: Write::None,
};

impl Loop {
    /// Transfers of one element between memory and the core, per
    /// iteration.
    pub fn transfers(&self) -> u32 {
        self.reads + self.write.transfers()
    }

    /// Bytes of memory traffic per iteration.
    pub fn bytes(&self) -> u32 {
        self.size * self.transfers()
    }

    /// FLOP per byte.
    pub fn intensity(&self) -> f64 {
        f64::from(self.flops) / f64::from(self.bytes())
    }
}

/// A loop the roofline figures can place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    Axpy,
    Sparse,
    Dot,
    Stencil,
    Naive,
    Blocked,
}

impl Kernel {
    /// In the order of their intensity.
    const ALL: [Self; 6] = [
        Self::Axpy,
        Self::Sparse,
        Self::Dot,
        Self::Stencil,
        Self::Naive,
        Self::Blocked,
    ];
    /// The block sizes of the blocked multiply: every eighth up to this.
    const BLOCK_STEP: u32 = 8;
    const BLOCK_MOST: u32 = 256;

    fn key(self) -> &'static str {
        match self {
            Self::Axpy => "axpy",
            Self::Sparse => "sparse",
            Self::Dot => "dot",
            Self::Stencil => "stencil",
            Self::Naive => "naive",
            Self::Blocked => "blocked",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Axpy => "axpy",
            Self::Sparse => "sparse × vector",
            Self::Dot => "dot product",
            Self::Stencil => "stencil",
            Self::Naive => "naive multiply",
            Self::Blocked => "blocked multiply",
        }
    }

    fn named(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.key() == key)
            .unwrap_or(Self::Axpy)
    }

    fn at(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    /// The FLOP and the bytes of memory traffic of one step: an iteration
    /// or, for the blocked multiply, one product of tiles `block` wide.
    pub fn counts(self, block: u32) -> (u64, u64) {
        let of = |l: Loop| (u64::from(l.flops), u64::from(l.bytes()));
        match self {
            Self::Axpy => of(AXPY),
            Self::Dot => of(DOT),
            Self::Stencil => of(STENCIL),
            Self::Naive => of(NAIVE),
            // A value, its column index, and one element of x read afresh.
            Self::Sparse => (2, 8 + 4 + 8),
            // 2b³ operations; A's and B's tiles in, C's in and out.
            Self::Blocked => {
                let b = u64::from(block);
                (2 * b * b * b, 4 * 8 * b * b)
            }
        }
    }

    pub fn intensity(self, block: u32) -> f64 {
        let (flops, bytes) = self.counts(block);
        flops as f64 / bytes as f64
    }

    /// Its name, with the block size where it has one.
    fn label(self, block: u32) -> String {
        match self {
            Self::Blocked => format!("{}, b = {block}", self.name()),
            _ => self.name().to_owned(),
        }
    }

    /// Its name as a sentence takes it: "the dot product".
    fn phrase(self, block: u32) -> String {
        match self {
            Self::Axpy => "axpy".to_owned(),
            Self::Sparse => "the sparse matrix times a vector".to_owned(),
            Self::Blocked => format!("the blocked multiply with b = {block}"),
            _ => format!("the {}", self.name()),
        }
    }

    /// Where its intensity comes from, as a sum.
    fn sum(self, block: u32) -> String {
        let intensity = sig(self.intensity(block));
        match self {
            Self::Blocked => format!("{block} ÷ 16 = {intensity} FLOP per byte"),
            _ => {
                let (flops, bytes) = self.counts(block);
                format!("{flops} FLOP ÷ {bytes} bytes = {intensity} FLOP per byte")
            }
        }
    }

    fn block(value: f64) -> u32 {
        stop(
            value / f64::from(Self::BLOCK_STEP),
            1,
            Self::BLOCK_MOST / Self::BLOCK_STEP,
        ) * Self::BLOCK_STEP
    }

    fn chips(self) -> Control {
        let names: Vec<&str> = Self::ALL.iter().map(|k| k.name()).collect();
        pick("kernel", "Loop", &names, self.at())
    }

    fn blocks(block: u32) -> Control {
        slider(
            "block",
            "Block size of the blocked multiply",
            (
                f64::from(Self::BLOCK_STEP),
                f64::from(Self::BLOCK_MOST),
                f64::from(Self::BLOCK_STEP),
            ),
            f64::from(block),
            format!("b = {block}"),
        )
    }
}

/// The core the lesson works with: an x86 core with AVX2 at 3.0 GHz on
/// `f64`, and what it draws from memory when it runs alone.
pub const CORE_PEAK: f64 = 48.0;
pub const CORE_BAND: f64 = 16.0;
/// The socket made of such cores, and what its memory delivers in all.
pub const SOCKET_CORES: u32 = 32;
pub const SOCKET_BAND: f64 = 128.0;

/// The peak of `cores` of the socket's cores, in GFLOP/s.
pub fn socket_peak(cores: u32) -> f64 {
    f64::from(cores) * CORE_PEAK
}

/// What `cores` of the socket's cores draw from memory together, in GB/s.
pub fn socket_band(cores: u32) -> f64 {
    (f64::from(cores) * CORE_BAND).min(SOCKET_BAND)
}

// The peak, built from its factors.

/// A machine's peak arithmetic rate as a product: frequency, FMA units,
/// lanes and cores.
#[derive(Clone, Debug)]
pub struct Peak {
    /// The clock frequency, in tenths of a GHz.
    tenths: u32,
    /// FMA units in a core: one or two.
    units: u32,
    /// Which of [`Peak::REGISTERS`].
    register: usize,
    /// Which of [`Peak::ELEMENTS`].
    element: usize,
    cores: u32,
}

impl Peak {
    /// The bits of a vector register, with the instruction set that has it.
    const REGISTERS: [(u32, &'static str); 3] = [(128, "NEON"), (256, "AVX2"), (512, "AVX-512")];
    /// The bits of an element, with its type.
    const ELEMENTS: [(u32, &'static str); 2] = [(32, "f32"), (64, "f64")];
    const MOST_CORES: u32 = 64;

    /// `ghz` is the clock frequency, `units` the FMA units of a core,
    /// `register` the register's bits, `element` its type and `cores`
    /// the cores.
    pub fn new(spec: &FigureSpec) -> Self {
        let register = spec.whole("register", 256);
        let element = spec.text("element", "f64");
        Self {
            tenths: stop(spec.number("ghz", 3.0) * 10.0, 10, 50),
            units: whole(spec, "units", 2, (1, 2)),
            register: Self::REGISTERS
                .iter()
                .position(|(bits, _)| i64::from(*bits) == register)
                .unwrap_or(1),
            element: Self::ELEMENTS
                .iter()
                .position(|(_, name)| *name == element)
                .unwrap_or(1),
            cores: whole(spec, "cores", 1, (1, Self::MOST_CORES)),
        }
    }

    fn ghz(&self) -> f64 {
        f64::from(self.tenths) / 10.0
    }

    fn bits(&self) -> u32 {
        Self::REGISTERS[self.register].0
    }

    fn element(&self) -> (u32, &'static str) {
        Self::ELEMENTS[self.element]
    }

    pub fn lanes(&self) -> u32 {
        lanes(self.bits(), self.element().0)
    }

    /// FLOP one core does in a cycle.
    pub fn cycle(&self) -> u32 {
        self.units * self.lanes() * 2
    }

    /// One core's peak, in GFLOP/s.
    pub fn core(&self) -> f64 {
        peak(self.ghz(), self.units, self.lanes(), 1)
    }

    /// The machine's peak, in GFLOP/s.
    pub fn gflops(&self) -> f64 {
        peak(self.ghz(), self.units, self.lanes(), self.cores)
    }
}

impl Figure for Peak {
    fn size(&self) -> (u32, u32) {
        (400, 226)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lanes = self.lanes();
        let (bits, element) = self.element();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "One core, one cycle: an FMA unit does a × b + c in every lane",
        );
        // A register cut into its lanes.
        let strip = |svg: &mut Svg, top: f64| {
            let wide = 384.0 / f64::from(lanes);
            for lane in 0..lanes {
                let x = 8.0 + wide * f64::from(lane);
                svg.rect((x + 1.0, top, wide - 2.0, 24.0), 3.0, "lf-c1");
                svg.text((x + wide / 2.0, top + 15.5), "lf-mid lf-tiny", element);
            }
        };
        let each = format!(
            "{} × 2 FLOP = {} FLOP",
            counted(lanes as usize, "lane", "lanes"),
            lanes * 2
        );
        strip(&mut svg, 22.0);
        svg.text((8.0, 59.0), "lf-small", &format!("FMA unit 1: {each}"));
        if self.units == 2 {
            svg.hit("unit", "FMA unit 2: press to take it away", |s| {
                strip(s, 68.0);
            });
            svg.text(
                (8.0, 105.0),
                "lf-small",
                &format!("FMA unit 2: {each} (press to remove)"),
            );
        } else {
            svg.hit("unit", "No second FMA unit: press to add one", |s| {
                s.rect((9.0, 68.0, 382.0, 24.0), 3.0, "lf-box");
                s.text(
                    (200.0, 83.5),
                    "lf-mid lf-small lf-muted",
                    "no second FMA unit: press here to add one",
                );
            });
            svg.text(
                (8.0, 105.0),
                "lf-small lf-muted",
                "FMA unit 2: none in this core",
            );
        }
        svg.line((8.0, 112.0), (392.0, 112.0), "lf-rule");

        let (cycle, core, all) = (self.cycle(), self.core(), self.gflops());
        let rows = [
            (
                format!("{}-bit register ÷ {bits}-bit {element}", self.bits()),
                format!("= {}", counted(lanes as usize, "lane", "lanes")),
            ),
            (
                format!(
                    "{} × {} × 2 FLOP",
                    counted(self.units as usize, "FMA unit", "FMA units"),
                    counted(lanes as usize, "lane", "lanes")
                ),
                format!("= {cycle} FLOP a cycle"),
            ),
            (
                format!("{cycle} FLOP × {:.1} GHz", self.ghz()),
                format!("= {} GFLOP/s a core", sig(core)),
            ),
            (
                format!(
                    "{} GFLOP/s × {}",
                    sig(core),
                    counted(self.cores as usize, "core", "cores")
                ),
                format!("= {} GFLOP/s", sig(all)),
            ),
        ];
        for (i, (sum, result)) in rows.iter().enumerate() {
            let y = 128.0 + 17.0 * i as f64;
            svg.text((8.0, y), "lf-small", sum);
            svg.text((392.0, y), "lf-end lf-small lf-bold", result);
        }
        // The cores, one square each.
        for core in 0..self.cores {
            svg.rect((8.0 + 6.0 * f64::from(core), 186.0, 5.0, 7.0), 1.0, "lf-c2");
        }
        svg.text(
            (200.0, 217.0),
            "lf-mid lf-big",
            &format!("Peak: {} GFLOP/s", sig(all)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "ghz",
                "Clock frequency",
                (1.0, 5.0, 0.1),
                self.ghz(),
                format!("{:.1} GHz", self.ghz()),
            ),
            pick(
                "register",
                "Vector register, bits",
                &["128 NEON", "256 AVX2", "512 AVX-512"],
                self.register,
            ),
            pick("element", "Element", &["f32", "f64"], self.element),
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(Self::MOST_CORES), 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("ghz") {
            self.tenths = stop(value * 10.0, 10, 50);
        }
        if let Some(option) = action.picked("register") {
            self.register = option.min(Self::REGISTERS.len() - 1);
        }
        if let Some(option) = action.picked("element") {
            self.element = option.min(Self::ELEMENTS.len() - 1);
        }
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, Self::MOST_CORES);
        }
        if action.hit("unit").is_some() {
            self.units = 3 - self.units;
        }
    }

    fn readout(&self) -> String {
        let (bits, name) = Self::REGISTERS[self.register];
        format!(
            "At {:.1} GHz, {} on {} of {} ({bits}-bit {name} registers) do {} FLOP a cycle, which is {} GFLOP/s for one core and a peak of {} GFLOP/s for {}.",
            self.ghz(),
            counted(self.units as usize, "FMA unit", "FMA units"),
            counted(self.lanes() as usize, "lane", "lanes"),
            self.element().1,
            self.cycle(),
            sig(self.core()),
            sig(self.gflops()),
            counted(self.cores as usize, "core", "cores")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gflops" => near(self.gflops(), want),
            "core" => near(self.core(), want),
            "ghz" => near(self.ghz(), want),
            "register" => want.parse() == Ok(self.bits()),
            "element" => want == self.element().1,
            "lanes" => want.parse() == Ok(self.lanes()),
            "units" => want.parse() == Ok(self.units),
            "cores" => want.parse() == Ok(self.cores),
            _ => false,
        })
    }
}

// A loop, as bytes of memory traffic.

/// One transfer of an element between memory and the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    /// The loop reads it.
    In,
    /// The loop writes it back.
    Out,
    /// The line is read because a store is coming: write-allocate.
    Allocate,
}

/// A loop described by what it reads, computes and writes: its bytes of
/// memory traffic, its intensity, and where that puts it on the lesson's
/// core.
#[derive(Clone, Debug)]
pub struct Traffic {
    kernel: Loop,
}

impl Traffic {
    const MOST_READS: u32 = 3;
    const MOST_FLOPS: u32 = 16;
    /// The arrays a loop reads, in order.
    const NAMES: [&'static str; 3] = ["x", "y", "w"];

    /// `reads` is the arrays read, `flops` the operations per element,
    /// `element` the type (`f32` or `f64`) and `write` what is stored
    /// (`none`, `inplace`, `fresh` or `streamed`).
    pub fn new(spec: &FigureSpec) -> Self {
        let write = spec.text("write", "inplace");
        Self {
            kernel: Loop {
                reads: whole(spec, "reads", 2, (1, Self::MOST_READS)),
                flops: whole(spec, "flops", 2, (1, Self::MOST_FLOPS)),
                size: if spec.text("element", "f64") == "f32" {
                    4
                } else {
                    8
                },
                write: Write::ALL
                    .into_iter()
                    .find(|w| w.key() == write)
                    .unwrap_or(Write::InPlace),
            },
        }
    }

    fn element(&self) -> &'static str {
        if self.kernel.size == 4 { "f32" } else { "f64" }
    }

    /// The arrays, each with its part in the loop and its transfers.
    fn arrays(&self) -> Vec<(&'static str, &'static str, Vec<Transfer>)> {
        let reads = self.kernel.reads as usize;
        let mut out = Vec::new();
        for (i, name) in Self::NAMES.iter().take(reads).enumerate() {
            if self.kernel.write == Write::InPlace && i + 1 == reads {
                out.push((*name, "read and written", vec![Transfer::In, Transfer::Out]));
            } else {
                out.push((*name, "read", vec![Transfer::In]));
            }
        }
        match self.kernel.write {
            Write::Fresh => {
                out.push(("z", "new, written", vec![Transfer::Allocate, Transfer::Out]))
            }
            Write::Streamed => out.push(("z", "new, streamed", vec![Transfer::Out])),
            Write::None | Write::InPlace => {}
        }
        out
    }

    /// The loop's statement: the usual name and code where it has one.
    pub fn statement(&self) -> String {
        let Loop {
            reads,
            flops,
            write,
            ..
        } = self.kernel;
        let known = match (reads, flops, write) {
            (2, 2, Write::InPlace) => "axpy: y[i] += a * x[i]",
            (2, 2, Write::None) => "dot product: s += x[i] * y[i]",
            (2, 2, _) => "z[i] = a * x[i] + y[i]",
            (2, 1, Write::InPlace) => "y[i] += x[i]",
            (2, 1, Write::Fresh | Write::Streamed) => "z[i] = x[i] + y[i]",
            (1, 1, Write::InPlace) => "scale: x[i] *= a",
            (1, 1, Write::None) => "sum: s += x[i]",
            (1, 1, _) => "z[i] = a * x[i]",
            (1, 2, Write::InPlace) => "x[i] = a * x[i] + b",
            (1, 2, Write::None) => "sum of squares: s += x[i] * x[i]",
            (1, 2, _) => "z[i] = a * x[i] + b",
            (3, 2, Write::InPlace) => "w[i] += x[i] * y[i]",
            (3, 2, Write::Fresh | Write::Streamed) => "z[i] = x[i] * y[i] + w[i]",
            _ => "",
        };
        if !known.is_empty() {
            return known.to_owned();
        }
        let read: Vec<String> = Self::NAMES
            .iter()
            .take(reads as usize)
            .map(|name| format!("{name}[i]"))
            .collect();
        let read = read.join(", ");
        let does = format!(
            "f does {}",
            counted(flops as usize, "operation", "operations")
        );
        match write {
            Write::None => format!("s = f(s, {read}), {does}"),
            Write::InPlace => format!("{}[i] = f({read}), {does}", Self::NAMES[reads as usize - 1]),
            Write::Fresh | Write::Streamed => format!("z[i] = f({read}), {does}"),
        }
    }

    pub fn intensity(&self) -> f64 {
        self.kernel.intensity()
    }

    fn rate(&self) -> f64 {
        attainable(CORE_PEAK, CORE_BAND, self.intensity())
    }

    fn regime(&self) -> Regime {
        Regime::of(CORE_PEAK, CORE_BAND, self.intensity())
    }
}

impl Figure for Traffic {
    fn size(&self) -> (u32, u32) {
        (400, 294)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let size = self.kernel.size;
        svg.text((8.0, 14.0), "lf-small lf-mono lf-bold", &self.statement());
        svg.text((8.0, 32.0), "lf-small lf-muted", "main memory");
        svg.text((392.0, 32.0), "lf-end lf-small lf-muted", "one core");

        // One lane for each transfer, an array's box beside its lanes.
        let mut lane = 0.0;
        for (name, part, transfers) in self.arrays() {
            let top = 40.0 + 24.0 * lane;
            let count = transfers.len() as f64;
            let written = transfers.contains(&Transfer::Out);
            svg.rect(
                (8.0, top + 2.0, 118.0, 24.0 * count - 4.0),
                4.0,
                if written { "lf-c2" } else { "lf-c1" },
            );
            svg.text(
                (67.0, top + 12.0 * count + 4.0),
                "lf-mid lf-small",
                &format!("{name}: {part}"),
            );
            for (i, transfer) in transfers.iter().enumerate() {
                let top = top + 24.0 * i as f64;
                let y = top + 17.0;
                let (from, to, class, says, tone) = match transfer {
                    Transfer::In => (130.0, 296.0, "lf-accent-line", "in", " lf-accent"),
                    Transfer::Out => (296.0, 130.0, "lf-line", "out", ""),
                    Transfer::Allocate => (
                        130.0,
                        296.0,
                        "lf-bad-line lf-dash",
                        "in (write-allocate)",
                        " lf-bad",
                    ),
                };
                svg.arrow((from, y), (to, y), class);
                svg.text(
                    (213.0, top + 11.0),
                    &format!("lf-mid lf-small{tone}"),
                    &format!("{size} bytes {says}"),
                );
            }
            lane += count;
        }
        svg.rect((300.0, 42.0, 92.0, 116.0), 6.0, "lf-box");
        svg.text(
            (346.0, 98.0),
            "lf-mid lf-big",
            &format!("{} FLOP", self.kernel.flops),
        );
        svg.text((346.0, 116.0), "lf-mid lf-small", "per element");

        let (transfers, bytes) = (self.kernel.transfers(), self.kernel.bytes());
        let intensity = self.intensity();
        let rows = [
            (
                format!(
                    "Memory traffic: {} × {size} bytes",
                    counted(transfers as usize, "transfer", "transfers")
                ),
                format!("= {bytes} bytes per element"),
            ),
            (
                format!("Intensity: {} FLOP ÷ {bytes} bytes", self.kernel.flops),
                format!("= {} FLOP per byte", sig(intensity)),
            ),
        ];
        for (i, (sum, result)) in rows.iter().enumerate() {
            let y = 180.0 + 18.0 * i as f64;
            svg.text((8.0, y), "lf-small", sum);
            svg.text((392.0, y), "lf-end lf-small lf-bold", result);
        }

        // The intensity on a scale of fours, cut where memory's limit
        // meets the peak of the lesson's core.
        let edge = ridge(CORE_PEAK, CORE_BAND);
        svg.text(
            (8.0, 220.0),
            "lf-small lf-bold",
            &format!(
                "On a core with a {} GFLOP/s peak and {} GB/s of memory:",
                sig(CORE_PEAK),
                sig(CORE_BAND)
            ),
        );
        let x = |i: f64| tenth(8.0 + 32.0 * (i.clamp(I_LOW, I_HIGH) / I_LOW).log2());
        for (i, label) in I_LABELS.iter().enumerate() {
            let at = 8.0 + 64.0 * i as f64;
            let class = match i {
                0 => "lf-tiny lf-muted",
                6 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, 234.0), class, label);
        }
        let zones = [
            (I_LOW, edge, "lf-fill-warn", Regime::Memory),
            (edge, I_HIGH, "lf-fill-good", Regime::Compute),
        ];
        for (from, to, class, regime) in zones {
            svg.rect((x(from), 238.0, tenth(x(to) - x(from)), 22.0), 2.0, class);
            svg.text(
                (tenth((x(from) + x(to)) / 2.0), 253.0),
                "lf-mid lf-small",
                regime.says(),
            );
        }
        let at = x(intensity);
        svg.path(&format!("M{at} 262 l-6 9 h12 z"), "lf-on");
        let regime = self.regime();
        svg.text(
            (200.0, 287.0),
            &format!("lf-mid lf-small lf-bold {}", regime.class()),
            &format!(
                "min({}, {} × {}) = {} GFLOP/s: {}",
                sig(CORE_PEAK),
                sig(intensity),
                sig(CORE_BAND),
                sig(self.rate()),
                regime.says()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let write = Write::ALL
            .iter()
            .position(|w| *w == self.kernel.write)
            .unwrap_or(0);
        vec![
            slider(
                "reads",
                "Arrays read",
                (1.0, f64::from(Self::MOST_READS), 1.0),
                f64::from(self.kernel.reads),
                self.kernel.reads.to_string(),
            ),
            slider(
                "flops",
                "Operations per element, in one pass",
                (1.0, f64::from(Self::MOST_FLOPS), 1.0),
                f64::from(self.kernel.flops),
                format!("{} FLOP", self.kernel.flops),
            ),
            pick(
                "element",
                "Element",
                &["f32", "f64"],
                usize::from(self.kernel.size == 8),
            ),
            pick(
                "write",
                "The loop writes",
                &["Nothing", "In place", "New array", "Streamed"],
                write,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("reads") {
            self.kernel.reads = stop(value, 1, Self::MOST_READS);
        }
        if let Some(value) = action.set("flops") {
            self.kernel.flops = stop(value, 1, Self::MOST_FLOPS);
        }
        if let Some(option) = action.picked("element") {
            self.kernel.size = if option == 0 { 4 } else { 8 };
        }
        if let Some(option) = action.picked("write") {
            self.kernel.write = Write::ALL[option.min(Write::ALL.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        format!(
            "The loop {}, on {}, makes {} of {} bytes: {} bytes per element for {} FLOP, an intensity of {} FLOP per byte. On a core with a peak of {} GFLOP/s and {} GB/s it can reach {} GFLOP/s: {}.",
            self.statement(),
            self.element(),
            counted(self.kernel.transfers() as usize, "transfer", "transfers"),
            self.kernel.size,
            self.kernel.bytes(),
            self.kernel.flops,
            sig(self.intensity()),
            sig(CORE_PEAK),
            sig(CORE_BAND),
            sig(self.rate()),
            self.regime().says()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "reads" => want.parse() == Ok(self.kernel.reads),
            "flops" => want.parse() == Ok(self.kernel.flops),
            "bytes" => want.parse() == Ok(self.kernel.bytes()),
            "element" => want == self.element(),
            "write" => want == self.kernel.write.key(),
            "intensity" => near(self.intensity(), want),
            "min" => at_least(self.intensity(), want),
            "regime" => want == self.regime().key(),
            _ => false,
        })
    }
}

// The roofline.

/// The intensities both roofline plots run between, and their marks.
const I_LOW: f64 = 1.0 / 64.0;
const I_HIGH: f64 = 64.0;
const I_LABELS: [&str; 7] = ["1/64", "1/16", "1/4", "1", "4", "16", "64"];
/// The box in a plot's upper left corner that says what its lines are:
/// its left edge, its top, its width and its height.
const LEGEND: (f64, f64, f64, f64) = (48.0, 42.0, 154.0, 42.0);

/// A plot of rate against intensity, both in powers of two.
#[derive(Clone, Copy, Debug)]
struct Chart {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    /// The rates at the bottom and at the top, in GFLOP/s.
    low: f64,
    high: f64,
}

impl Chart {
    fn x(&self, intensity: f64) -> f64 {
        let octaves = (intensity.clamp(I_LOW, I_HIGH) / I_LOW).log2();
        tenth(self.left + (self.right - self.left) * octaves / (I_HIGH / I_LOW).log2())
    }

    fn y(&self, rate: f64) -> f64 {
        let octaves = (rate.clamp(self.low, self.high) / self.low).log2();
        tenth(self.bottom - (self.bottom - self.top) * octaves / (self.high / self.low).log2())
    }

    /// The frame, with a mark at every fourfold step.
    fn axes(&self, svg: &mut Svg) {
        let mut rate = self.high;
        while rate >= self.low {
            let y = self.y(rate);
            svg.line((self.left, y), (self.right, y), "lf-rule");
            let label = if rate < 1.0 {
                tidy(rate, 2)
            } else {
                grouped(rate as u128)
            };
            svg.text(
                (self.left - 6.0, tenth(y + 3.5)),
                "lf-end lf-tiny lf-muted",
                &label,
            );
            rate /= 4.0;
        }
        let mut intensity = I_LOW;
        for label in I_LABELS {
            let x = self.x(intensity);
            svg.line((x, self.top), (x, self.bottom), "lf-rule");
            svg.text((x, self.bottom + 14.0), "lf-mid lf-tiny lf-muted", label);
            intensity *= 4.0;
        }
        svg.line(
            (self.left, self.bottom),
            (self.right, self.bottom),
            "lf-line",
        );
        svg.line((self.left, self.top), (self.left, self.bottom), "lf-line");
        svg.text(
            (tenth((self.left + self.right) / 2.0), self.bottom + 28.0),
            "lf-mid lf-small lf-muted",
            "arithmetic intensity I, FLOP per byte",
        );
    }

    /// The corners of a machine's roof on the plot: where the slope
    /// comes in, the ridge when it is on the plot, and where the roof
    /// leaves on the right.
    fn roof(&self, peak: f64, bandwidth: f64) -> Vec<(f64, f64)> {
        let edge = ridge(peak, bandwidth);
        let enter = I_LOW.max(self.low / bandwidth).min(edge);
        let mut points = vec![(self.x(enter), self.y(enter * bandwidth))];
        if edge < I_HIGH {
            points.push((self.x(edge), self.y(peak)));
            points.push((self.x(I_HIGH), self.y(peak)));
        } else {
            points.push((self.x(I_HIGH), self.y(I_HIGH * bandwidth)));
        }
        points
    }

    /// Everything under a roof, shaded.
    fn shade(&self, svg: &mut Svg, peak: f64, bandwidth: f64) {
        let points = self.roof(peak, bandwidth);
        let mut d = String::new();
        for (i, (x, y)) in points.iter().enumerate() {
            let _ = write!(d, "{}{x} {y} ", if i == 0 { "M" } else { "L" });
        }
        let _ = write!(
            d,
            "L{} {} L{} {} Z",
            self.right, self.bottom, points[0].0, self.bottom
        );
        svg.path(&d, "lf-soft");
    }

    /// A roof as lines: the slope in one class, the flat part in another.
    fn lines(&self, svg: &mut Svg, peak: f64, bandwidth: f64, slope: &str, flat: &str) {
        let points = self.roof(peak, bandwidth);
        svg.line(points[0], points[1], slope);
        if let Some(end) = points.get(2) {
            svg.line(points[1], *end, flat);
        }
    }
}

/// The roofline of a machine, and a loop under it.
#[derive(Clone, Debug)]
pub struct Roof {
    /// Which of [`Roof::PEAKS`].
    peak: usize,
    /// Which of [`Roof::BANDS`].
    band: usize,
    kernel: Kernel,
    /// The block size of the blocked multiply.
    block: u32,
}

impl Roof {
    /// The peaks on the slider, in GFLOP/s: each twice the last.
    const PEAKS: [u32; 10] = [6, 12, 24, 48, 96, 192, 384, 768, 1536, 3072];
    /// The bandwidths on the slider, in GB/s.
    const BANDS: [u32; 13] = [4, 8, 12, 16, 20, 24, 32, 48, 64, 96, 128, 160, 256];
    const CHART: Chart = Chart {
        left: 46.0,
        right: 388.0,
        top: 40.0,
        bottom: 250.0,
        low: 0.25,
        high: 4096.0,
    };

    /// `peak` is the machine's peak in GFLOP/s, `bw` its bandwidth in
    /// GB/s, `kernel` the loop and `block` the blocked multiply's block.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            peak: nearest(&Self::PEAKS, spec.number("peak", CORE_PEAK)),
            band: nearest(&Self::BANDS, spec.number("bw", CORE_BAND)),
            kernel: Kernel::named(spec.text("kernel", "axpy")),
            block: Kernel::block(spec.number("block", 64.0)),
        }
    }

    fn peak(&self) -> f64 {
        f64::from(Self::PEAKS[self.peak])
    }

    fn band(&self) -> f64 {
        f64::from(Self::BANDS[self.band])
    }

    pub fn intensity(&self) -> f64 {
        self.kernel.intensity(self.block)
    }

    /// The most the loop can reach, in GFLOP/s.
    pub fn rate(&self) -> f64 {
        attainable(self.peak(), self.band(), self.intensity())
    }

    fn regime(&self) -> Regime {
        Regime::of(self.peak(), self.band(), self.intensity())
    }

    fn ridge(&self) -> f64 {
        ridge(self.peak(), self.band())
    }

    /// The share of the peak the loop can use, in percent.
    pub fn share(&self) -> f64 {
        100.0 * self.rate() / self.peak()
    }
}

impl Figure for Roof {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let chart = Self::CHART;
        let (peak, band, intensity) = (self.peak(), self.band(), self.intensity());
        let (rate, regime, edge) = (self.rate(), self.regime(), self.ridge());
        svg.circle((13.0, 10.0), 4.5, "lf-dot lf-on");
        svg.text(
            (24.0, 14.0),
            "lf-small",
            &format!(
                "{}: {}",
                self.kernel.label(self.block),
                self.kernel.sum(self.block)
            ),
        );
        svg.text(
            (24.0, 29.0),
            &format!("lf-small lf-bold {}", regime.class()),
            &format!(
                "min({}, {} × {}) = {} GFLOP/s: {}",
                sig(peak),
                sig(intensity),
                sig(band),
                sig(rate),
                regime.says()
            ),
        );
        chart.shade(&mut svg, peak, band);
        chart.axes(&mut svg);
        chart.lines(&mut svg, peak, band, "lf-accent-line", "lf-good-line");

        // What the lines are, in the corner no roof reaches.
        svg.rect(LEGEND, 3.0, "lf-box");
        svg.text((52.0, 52.0), "lf-small lf-muted", "GFLOP/s, at most");
        svg.line((52.0, 61.0), (70.0, 61.0), "lf-accent-line");
        svg.text(
            (76.0, 65.0),
            "lf-small",
            &format!("memory: I × {} GB/s", sig(band)),
        );
        svg.line((52.0, 74.0), (70.0, 74.0), "lf-good-line");
        svg.text(
            (76.0, 78.0),
            "lf-small",
            &format!("peak: {} GFLOP/s", sig(peak)),
        );

        // The ridge, when it is on the plot, and the loop.
        if edge < I_HIGH {
            let (x, y) = (chart.x(edge), chart.y(peak));
            svg.line((x, y), (x, chart.bottom), "lf-line lf-dash lf-thin");
            svg.circle((x, y), 7.0, "lf-dot");
        }
        let (x, y) = (chart.x(intensity), chart.y(rate));
        svg.line((x, chart.bottom), (x, y), "lf-accent-line lf-thin");
        svg.circle((x, y), 5.0, "lf-dot lf-on");

        svg.circle((13.0, 291.0), 5.5, "lf-dot");
        let off = if edge < I_HIGH {
            ""
        } else {
            ", right of this plot"
        };
        svg.text(
            (24.0, 295.0),
            "lf-small",
            &format!(
                "ridge: {} ÷ {} = {} FLOP per byte{off}",
                sig(peak),
                sig(band),
                sig(edge)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "peak",
                "Peak",
                (0.0, (Self::PEAKS.len() - 1) as f64, 1.0),
                self.peak as f64,
                format!("{} GFLOP/s", sig(self.peak())),
            ),
            slider(
                "bw",
                "Memory bandwidth",
                (0.0, (Self::BANDS.len() - 1) as f64, 1.0),
                self.band as f64,
                format!("{} GB/s", sig(self.band())),
            ),
            self.kernel.chips(),
            Kernel::blocks(self.block),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("peak") {
            self.peak = stop(value, 0, Self::PEAKS.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("bw") {
            self.band = stop(value, 0, Self::BANDS.len() as u32 - 1) as usize;
        }
        if let Some(option) = action.picked("kernel") {
            self.kernel = Kernel::ALL[option.min(Kernel::ALL.len() - 1)];
        }
        if let Some(value) = action.set("block") {
            self.block = Kernel::block(value);
            self.kernel = Kernel::Blocked;
        }
    }

    fn readout(&self) -> String {
        format!(
            "For {}, with {} FLOP per byte, a machine with a peak of {} GFLOP/s and {} GB/s allows min({}, {} × {}) = {} GFLOP/s, {}% of the peak: {}. The machine's ridge is at {} FLOP per byte.",
            self.kernel.phrase(self.block),
            sig(self.intensity()),
            sig(self.peak()),
            sig(self.band()),
            sig(self.peak()),
            sig(self.intensity()),
            sig(self.band()),
            sig(self.rate()),
            sig(self.share()),
            self.regime().says(),
            sig(self.ridge())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kernel" => want == self.kernel.key(),
            "block" => want.parse() == Ok(self.block),
            "peak" => near(self.peak(), want),
            "bw" => near(self.band(), want),
            "rate" => near(self.rate(), want),
            "min" => at_least(self.rate(), want),
            "regime" => want == self.regime().key(),
            _ => false,
        })
    }
}

// The roofline as cores are added.

/// The roofline of some of a socket's cores beside one core's, and a
/// loop's speed-up at every core count.
#[derive(Clone, Debug)]
pub struct Cores {
    cores: u32,
    kernel: Kernel,
    /// The block size of the blocked multiply.
    block: u32,
}

impl Cores {
    const CHART: Chart = Chart {
        left: 46.0,
        right: 388.0,
        top: 40.0,
        bottom: 209.0,
        low: 0.5,
        high: 4096.0,
    };

    /// `cores` is the cores in use, `kernel` the loop and `block` the
    /// blocked multiply's block.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cores: whole(spec, "cores", 1, (1, SOCKET_CORES)),
            kernel: Kernel::named(spec.text("kernel", "axpy")),
            block: Kernel::block(spec.number("block", 64.0)),
        }
    }

    fn intensity(&self) -> f64 {
        self.kernel.intensity(self.block)
    }

    /// The most the loop can reach on `cores` cores, in GFLOP/s.
    pub fn rate_on(&self, cores: u32) -> f64 {
        attainable(socket_peak(cores), socket_band(cores), self.intensity())
    }

    /// How many times one core's rate the loop reaches on `cores` cores.
    pub fn speedup_on(&self, cores: u32) -> f64 {
        self.rate_on(cores) / self.rate_on(1)
    }

    /// The fewest cores that already give the loop the whole socket's
    /// rate.
    pub fn knee(&self) -> u32 {
        let full = self.rate_on(SOCKET_CORES);
        (1..=SOCKET_CORES)
            .find(|cores| self.rate_on(*cores) >= full * (1.0 - 1e-9))
            .unwrap_or(SOCKET_CORES)
    }

    fn regime(&self) -> Regime {
        Regime::of(
            socket_peak(self.cores),
            socket_band(self.cores),
            self.intensity(),
        )
    }
}

impl Figure for Cores {
    fn size(&self) -> (u32, u32) {
        (400, 326)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let chart = Self::CHART;
        let (peak, band) = (socket_peak(self.cores), socket_band(self.cores));
        let intensity = self.intensity();
        let (one, now) = (self.rate_on(1), self.rate_on(self.cores));
        let cores = counted(self.cores as usize, "core", "cores");
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{cores}: peak {} GFLOP/s, memory {} GB/s, ridge {}",
                sig(peak),
                sig(band),
                sig(ridge(peak, band))
            ),
        );
        svg.text(
            (8.0, 29.0),
            &format!("lf-small lf-bold {}", self.regime().class()),
            &format!(
                "{}: {} GFLOP/s, {}× one core",
                self.kernel.label(self.block),
                sig(now),
                sig(self.speedup_on(self.cores))
            ),
        );
        chart.shade(&mut svg, peak, band);
        chart.axes(&mut svg);
        chart.lines(
            &mut svg,
            CORE_PEAK,
            CORE_BAND,
            "lf-line lf-dash",
            "lf-line lf-dash",
        );
        chart.lines(&mut svg, peak, band, "lf-accent-line", "lf-good-line");

        // What the lines are, in the corner no roof reaches.
        svg.rect(LEGEND, 3.0, "lf-box");
        svg.text((52.0, 52.0), "lf-small lf-muted", "GFLOP/s, at most");
        svg.line((52.0, 61.0), (70.0, 61.0), "lf-line lf-dash");
        svg.text((76.0, 65.0), "lf-small", "one core");
        svg.line((52.0, 74.0), (70.0, 74.0), "lf-accent-line");
        svg.text((76.0, 78.0), "lf-small", &cores);

        // The loop on both roofs.
        let x = chart.x(intensity);
        let (low, high) = (chart.y(one), chart.y(now));
        svg.line((x, chart.bottom), (x, low), "lf-accent-line lf-thin");
        if low - high > 22.0 {
            svg.arrow((x, low - 7.0), (x, high + 7.0), "lf-accent-line");
        }
        svg.circle((x, low), 5.0, "lf-dot");
        svg.circle((x, high), 5.0, "lf-dot lf-on");

        // The loop's speed-up at every core count.
        svg.text(
            (8.0, 253.0),
            "lf-small",
            "Speed-up over one core, at 1 to 32 cores (dashed: the peak's)",
        );
        let most = f64::from(SOCKET_CORES);
        let (base, tall, pitch) = (306.0, 44.0, 10.7);
        let left = |cores: u32| tenth(chart.left + pitch * f64::from(cores - 1));
        for n in 1..=SOCKET_CORES {
            let height = tenth(tall * self.speedup_on(n) / most).max(1.0);
            let class = if n == self.cores {
                "lf-fill-accent"
            } else {
                "lf-c1"
            };
            svg.rect((left(n), tenth(base - height), 8.7, height), 1.0, class);
        }
        svg.line(
            (left(1) + 4.3, tenth(base - tall / most)),
            (left(SOCKET_CORES) + 4.3, base - tall),
            "lf-line lf-dash lf-thin",
        );
        svg.line((chart.left, base), (chart.right, base), "lf-line lf-thin");
        svg.text((40.0, 265.5), "lf-end lf-tiny lf-muted", "32×");
        svg.text((8.0, 318.0), "lf-tiny lf-muted", "cores");
        for n in [1, 8, 16, 24, 32] {
            svg.text(
                (tenth(left(n) + 4.3), 318.0),
                "lf-mid lf-tiny lf-muted",
                &n.to_string(),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cores",
                "Cores in use",
                (1.0, f64::from(SOCKET_CORES), 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
            self.kernel.chips(),
            Kernel::blocks(self.block),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, SOCKET_CORES);
        }
        if let Some(option) = action.picked("kernel") {
            self.kernel = Kernel::ALL[option.min(Kernel::ALL.len() - 1)];
        }
        if let Some(value) = action.set("block") {
            self.block = Kernel::block(value);
            self.kernel = Kernel::Blocked;
        }
    }

    fn readout(&self) -> String {
        let (peak, band) = (socket_peak(self.cores), socket_band(self.cores));
        format!(
            "On {} the peak is {} × {} = {} GFLOP/s and memory delivers min({} × {}, {}) = {} GB/s, so the ridge is at {} FLOP per byte. For {}, with {} FLOP per byte, that allows {} GFLOP/s, {} times its {} GFLOP/s on one core: {}.",
            counted(self.cores as usize, "core", "cores"),
            self.cores,
            sig(CORE_PEAK),
            sig(peak),
            self.cores,
            sig(CORE_BAND),
            sig(SOCKET_BAND),
            sig(band),
            sig(ridge(peak, band)),
            self.kernel.phrase(self.block),
            sig(self.intensity()),
            sig(self.rate_on(self.cores)),
            sig(self.speedup_on(self.cores)),
            sig(self.rate_on(1)),
            self.regime().says()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kernel" => want == self.kernel.key(),
            "block" => want.parse() == Ok(self.block),
            "cores" => want.parse() == Ok(self.cores),
            "knee" => (want == "1") == (self.cores == self.knee()),
            "speedup" => near(self.speedup_on(self.cores), want),
            "min" => at_least(self.rate_on(self.cores), want),
            "regime" => want == self.regime().key(),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Step};

    use super::*;

    /// `z[i] = a * x[i] + y[i]` on `f64`, into a new array.
    const TRIAD: Loop = Loop {
        reads: 2,
        flops: 2,
        size: 8,
        write: Write::Fresh,
    };

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.roofline.{key}");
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

    /// Everything the lesson says: its texts, captions, prompts, hints and
    /// explanations, joined.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}\n{}\n{}", q.prompt, q.hint, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Every text of a drawing, as where it starts and ends across the
    /// drawing (by a generous guess at its width), its baseline and what
    /// it says.
    fn texts(drawn: &str) -> Vec<(f64, f64, f64, String)> {
        let mut out = Vec::new();
        for piece in drawn.split("<text ").skip(1) {
            let attribute = |name: &str| {
                let from = piece.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
                let len = piece[from..].find('"').expect("a closing quote");
                &piece[from..from + len]
            };
            let (x, y): (f64, f64) = (
                attribute("x").parse().expect("x is a number"),
                attribute("y").parse().expect("y is a number"),
            );
            let class = attribute("class");
            let from = piece.find('>').expect("the tag closes") + 1;
            let said = &piece[from..from + piece[from..].find("</text>").expect("it ends")];
            let said = said
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">");
            let each = if class.contains("lf-tiny") {
                5.2
            } else if class.contains("lf-mono") {
                6.7
            } else if class.contains("lf-small") {
                6.0
            } else if class.contains("lf-big") {
                9.6
            } else {
                7.1
            } * if class.contains("lf-bold") { 1.06 } else { 1.0 };
            let wide = each * said.chars().count() as f64;
            let start = if class.contains("lf-mid") {
                x - wide / 2.0
            } else if class.contains("lf-end") {
                x - wide
            } else {
                x
            };
            out.push((start, start + wide, y, said));
        }
        out
    }

    /// A drawing keeps inside its frame, has no number that is not one,
    /// and no two of its texts on one line run into each other.
    fn sound(figure: &dyn Figure) {
        let (width, height) = figure.size();
        let drawn = figure.draw();
        assert!(width <= 400 && height <= 340);
        assert!(!drawn.contains("NaN") && !drawn.contains("inf"), "{drawn}");
        let texts = texts(&drawn);
        assert!(!texts.is_empty());
        for (start, end, y, said) in &texts {
            assert!(
                *start >= 0.0 && *end <= f64::from(width) && *y >= 9.0 && *y <= f64::from(height),
                "\"{said}\" runs from {start} to {end} at {y}: {}",
                figure.readout()
            );
        }
        for (i, a) in texts.iter().enumerate() {
            for b in &texts[i + 1..] {
                let apart = a.1 <= b.0 || b.1 <= a.0 || (a.2 - b.2).abs() >= 9.0;
                assert!(
                    apart,
                    "\"{}\" and \"{}\" meet: {}",
                    a.3,
                    b.3,
                    figure.readout()
                );
            }
        }
        // Every shape is inside the frame too.
        for (name, most) in [
            (" x=\"", width),
            (" x1=\"", width),
            (" x2=\"", width),
            (" cx=\"", width),
            (" y=\"", height),
            (" y1=\"", height),
            (" y2=\"", height),
            (" cy=\"", height),
        ] {
            for piece in drawn.split(name).skip(1) {
                let value: f64 = piece[..piece.find('"').expect("a closing quote")]
                    .parse()
                    .expect("a number");
                assert!(
                    (0.0..=f64::from(most)).contains(&value),
                    "{name}{value}: {}",
                    figure.readout()
                );
            }
        }
        for name in [" width=\"", " height=\""] {
            for piece in drawn.split(name).skip(1) {
                let value: f64 = piece[..piece.find('"').expect("a closing quote")]
                    .parse()
                    .expect("a number");
                assert!(value > 0.0, "{name}{value}: {}", figure.readout());
            }
        }
        let readout = figure.readout();
        assert!(readout.ends_with('.') && !readout.contains("NaN"));
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        // The peak: every register, element and number of units, at the
        // ends and in the middle of both sliders.
        for ghz in [1.0, 3.0, 3.7, 5.0] {
            for register in 0..3 {
                for element in 0..2 {
                    for cores in [1.0, 2.0, 9.0, 10.0, 32.0, 64.0] {
                        let mut peak = Peak::new(&fig("roof-peak"));
                        peak.act(&set("ghz", ghz));
                        peak.act(&choose("register", register));
                        peak.act(&choose("element", element));
                        peak.act(&set("cores", cores));
                        sound(&peak);
                        peak.act(&hit("unit"));
                        sound(&peak);
                    }
                }
            }
        }
        // The loop: every setting of its four controls.
        for reads in 1..=Traffic::MOST_READS {
            for flops in 1..=Traffic::MOST_FLOPS {
                for element in 0..2 {
                    for write in 0..4 {
                        let mut traffic = Traffic::new(&fig("roof-kernel"));
                        traffic.act(&set("reads", f64::from(reads)));
                        traffic.act(&set("flops", f64::from(flops)));
                        traffic.act(&choose("element", element));
                        traffic.act(&choose("write", write));
                        sound(&traffic);
                    }
                }
            }
        }
        // The roofline: every peak and bandwidth, with every loop and
        // every block size.
        for peak in 0..Roof::PEAKS.len() {
            for band in 0..Roof::BANDS.len() {
                let mut roof = Roof::new(&fig("roof-plot"));
                roof.act(&set("peak", peak as f64));
                roof.act(&set("bw", band as f64));
                for kernel in 0..Kernel::ALL.len() {
                    roof.act(&choose("kernel", kernel));
                    sound(&roof);
                }
                for block in (Kernel::BLOCK_STEP..=Kernel::BLOCK_MOST).step_by(8) {
                    roof.act(&set("block", f64::from(block)));
                    sound(&roof);
                }
            }
        }
        // The cores: every count, with every loop and every block size.
        for cores in 1..=SOCKET_CORES {
            let mut socket = Cores::new(&fig("roof-cores"));
            socket.act(&set("cores", f64::from(cores)));
            for kernel in 0..Kernel::ALL.len() {
                socket.act(&choose("kernel", kernel));
                sound(&socket);
            }
            for block in (Kernel::BLOCK_STEP..=Kernel::BLOCK_MOST).step_by(8) {
                socket.act(&set("block", f64::from(block)));
                sound(&socket);
            }
        }
    }

    /// The roof of every machine the sliders reach stays on the plot, the
    /// slope rises, the flat part is flat, and the corner that holds the
    /// words is above every roof.
    #[test]
    fn every_roof_stays_on_its_plot() {
        let mut machines: Vec<(f64, f64)> = Vec::new();
        for peak in Roof::PEAKS {
            for band in Roof::BANDS {
                machines.push((f64::from(peak), f64::from(band)));
            }
        }
        let mut sockets: Vec<(f64, f64)> = Vec::new();
        for cores in 1..=SOCKET_CORES {
            sockets.push((socket_peak(cores), socket_band(cores)));
        }
        for (chart, machines) in [(Roof::CHART, machines), (Cores::CHART, sockets)] {
            for (peak, band) in machines {
                let points = chart.roof(peak, band);
                assert!((2..=3).contains(&points.len()));
                for (x, y) in &points {
                    assert!(
                        (chart.left..=chart.right).contains(x)
                            && (chart.top..=chart.bottom).contains(y),
                        "{peak} {band}: {x} {y}"
                    );
                }
                // Left to right, and upwards.
                assert!(points[0].0 < points[1].0 && points[0].1 > points[1].1);
                if let Some(end) = points.get(2) {
                    assert!(points[1].0 < end.0 && close(points[1].1, end.1));
                    assert!(close(points[1].0, chart.x(ridge(peak, band))));
                    assert!(close(points[1].1, chart.y(peak)));
                }
                // The box of words is clear of the roof, by 4 units.
                let across = (chart.right - chart.left) / 12.0;
                let at = |x: f64| {
                    let i = I_LOW * 2f64.powf((x - chart.left) / across);
                    chart.y(attainable(peak, band, i))
                };
                let (corner, floor) = (LEGEND.0 + LEGEND.2, LEGEND.1 + LEGEND.3);
                assert!(
                    at(corner + 4.0) > floor + 4.0,
                    "{peak} {band}: {}",
                    at(corner)
                );
            }
            // One step along either axis is a doubling.
            let wide = chart.x(2.0) - chart.x(1.0);
            assert!((chart.x(4.0) - chart.x(2.0) - wide).abs() < 0.2);
            let tall = chart.y(1.0) - chart.y(2.0);
            assert!((chart.y(2.0) - chart.y(4.0) - tall).abs() < 0.2);
            assert!(close(chart.x(I_LOW), chart.left) && close(chart.x(I_HIGH), chart.right));
            assert!(close(chart.y(chart.low), chart.bottom));
            assert!(close(chart.y(chart.high), chart.top));
            // Outside the plot, a point is held at its edge.
            assert!(close(chart.x(1e-6), chart.left) && close(chart.y(1e9), chart.top));
        }
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = roofline();
        assert_eq!(lesson.id, "performance.roofline");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let keys: Vec<&str> = lesson
            .questions()
            .map(|q| q.id.trim_start_matches("performance.roofline."))
            .collect();
        assert_eq!(
            keys,
            [
                "peak", "neon", "dot", "fuse", "rate", "lift", "onridge", "fewer", "enough",
                "share"
            ]
        );
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(numbers >= 3 && goals >= 2, "{numbers} {goals}");
        assert!(lesson.questions().all(|q| !q.explain.is_empty()));

        // Never more than two texts running, and a figure is followed by
        // a question.
        let mut texts = 0;
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: memory bandwidth and why more cores stop helping."));

        // Four figures, all under this lesson's prefix.
        let ids: BTreeSet<String> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids.iter().map(String::as_str).collect::<Vec<_>>(),
            ["roof-cores", "roof-kernel", "roof-peak", "roof-plot"]
        );
        assert!(figure(&fig("roof-nothing")).is_none());
        assert!(figure(&fig("meas-units")).is_none());

        // No em dashes, no combining marks, no lesson called by a number,
        // and no escape left in the text.
        let words = words(&lesson);
        assert!(!words.contains('\u{2014}'));
        assert!(!words.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        for left in ["\\\"", "\\n", "lesson 5", "lesson 7", "Lesson 1"] {
            assert!(!words.contains(left), "{left}");
        }
        // No goal holds before a move.
        for key in ["neon", "fuse", "lift", "onridge", "enough"] {
            let (figure, want) = goal(&lesson, key);
            assert!(!figure.reached(&want), "{key}");
        }
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let lesson = roofline();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");
        let number = |key: &str, value: f64| {
            let (asked, tolerance) = asked(&lesson, key);
            assert!(
                (asked - value).abs() <= 0.005 * value.abs() && tolerance < 0.05 * value.abs(),
                "{key}: {asked} is not {value}"
            );
        };

        // The two cores of the opening.
        assert_eq!(lanes(256, 64), 4);
        assert_eq!(peak(3.0, 2, lanes(256, 64), 1), CORE_PEAK);
        has("3.0 × 10⁹ cycles/s × 2 units × 4 lanes × 2 FLOP = 48 × 10⁹ FLOP/s = 48 GFLOP/s");
        assert_eq!(lanes(128, 64), 2);
        assert_eq!(peak(3.0, 2, lanes(128, 64), 1), 24.0);
        assert_eq!(peak(3.0, 2, lanes(128, 64), 2), 48.0);
        has("3.0 × 2 × 2 × 2 = 24 GFLOP/s for one core, 48 GFLOP/s for both");
        assert_eq!(peak(3.0, 2, lanes(128, 32), 1), 48.0);
        has("128 ÷ 32 = 4 lanes, and 3.0 × 2 × 4 × 2 = 48 GFLOP/s from one core");

        // The server core of the first question.
        assert_eq!(lanes(512, 32), 16);
        let core = peak(2.5, 2, lanes(512, 32), 1);
        number("peak", core);
        assert_eq!(core, 160.0);
        has("2.5 GHz × 2 units × 16 lanes × 2 FLOP = 160 GFLOP/s");
        // Its two tempting answers: an FMA as one operation, and `f64`.
        assert_eq!(core / 2.0, 80.0);
        assert_eq!(peak(2.5, 2, lanes(512, 64), 1), 80.0);
        assert_eq!(peak(2.5, 2, lanes(512, 32), 32), 5120.0);
        has("32 × 160 = 5 120 GFLOP/s");

        // The three loops, counted.
        assert_eq!((DOT.bytes(), DOT.flops), (16, 2));
        assert_eq!((AXPY.bytes(), AXPY.flops), (24, 2));
        assert_eq!((TRIAD.bytes(), TRIAD.flops), (32, 2));
        has("16 bytes, 2 FLOP");
        has("24 bytes, 2 FLOP");
        has("32 bytes, 2 FLOP");
        assert_eq!(TRIAD.bytes() - AXPY.bytes(), 8);
        has("it costs 8 of the 32 bytes");
        let streamed = Loop {
            write: Write::Streamed,
            ..TRIAD
        };
        assert_eq!(streamed.bytes(), 24);
        has("With them the third loop moves 24 bytes");
        let dot = Loop { size: 4, ..DOT };
        assert_eq!(dot.bytes(), 8);
        number("dot", dot.intensity());
        assert_eq!(DOT.intensity(), 0.125);
        has("has I = 0.125");

        // Fusing and a smaller element.
        let single = Loop { size: 4, ..AXPY };
        assert_eq!(single.bytes(), 12);
        assert_eq!(sig(single.intensity()), "0.167");
        has("2 FLOP ÷ 12 bytes = 0.167");
        assert_eq!(Loop { flops: 3, ..single }.intensity(), 0.25);
        assert_eq!(
            format!("{:.2}", Loop { flops: 4, ..single }.intensity()),
            "0.33"
        );
        assert_eq!(Loop { flops: 6, ..AXPY }.intensity(), 0.25);
        has("6 ÷ 24 = 0.25");

        // What memory allows a loop.
        assert!(close(attainable(f64::INFINITY, 16.0, 0.1), 1.6));
        has("at 16 GB/s, a loop with I = 0.1 gets 1.6 GFLOP/s at the very most");

        // The roofline of the lesson's core.
        let axpy = AXPY.intensity();
        assert!(close(axpy, 1.0 / 12.0));
        assert_eq!(sig(attainable(CORE_PEAK, CORE_BAND, axpy)), "1.33");
        has("min(48, 1/12 × 16) = min(48, 1.33) = 1.33 GFLOP/s");
        assert_eq!(ridge(CORE_PEAK, CORE_BAND), 3.0);
        has("I* = peak ÷ B = 48 ÷ 16 = 3 FLOP per byte");

        // The desktop of the question.
        let rate = attainable(CORE_PEAK, 20.0, axpy);
        number("rate", rate);
        assert_eq!(format!("{rate:.2}"), "1.67");
        assert_eq!(format!("{:.1}", 100.0 * rate / CORE_PEAK), "3.5");
        has("1.67 ÷ 48 = 3.5% of the peak");
        let elements = 20e9 / f64::from(AXPY.bytes());
        assert_eq!(format!("{:.0}", elements / 1e6), "833");
        assert_eq!(format!("{:.1}", 3.0e9 / elements), "3.6");
        has("833 million elements a second, which at 3.0 GHz is 3.6 cycles per element");
        // At the peak: 48 GFLOP/s is 24 billion axpy elements a second.
        assert_eq!(CORE_PEAK / f64::from(AXPY.flops) / 3.0, 8.0);
        has("8 elements every cycle (2 units × 4 lanes)");

        // Only the bandwidth lifts a loop on the slope.
        assert_eq!(sig(attainable(3072.0, CORE_BAND, axpy)), "1.33");
        assert_eq!(sig(attainable(CORE_PEAK, 32.0, axpy)), "2.67");
        has("1/12 × 32 = 2.67 GFLOP/s");

        // The loops of practice.
        assert_eq!(Kernel::Stencil.counts(0), (4, 24));
        assert_eq!(format!("{:.2}", Kernel::Stencil.intensity(0)), "0.17");
        has("I = 4 ÷ 24 ≈ 0.17");
        assert_eq!(Kernel::Sparse.counts(0), (2, 20));
        assert_eq!(Kernel::Sparse.intensity(0), 0.1);
        has("I = 2 ÷ 20 = 0.1");
        assert_eq!(format!("{:.3}", 2.0 / f64::from(8 + 4 + 64)), "0.026");
        has("2 ÷ 76 ≈ 0.026");
        // Unblocked: for each row of C, 2n² operations on B's 8n² bytes.
        for n in [100u64, 4096] {
            assert_eq!(
                (2 * n * n) as f64 / (8 * n * n) as f64,
                Kernel::Naive.intensity(0)
            );
        }
        assert_eq!(Kernel::Naive.intensity(0), 0.25);
        has("I = 2n² ÷ 8n² = 0.25");
        // Blocked: 2b³ operations on four tiles of 8b² bytes.
        for b in [16u32, 48, 64, 192] {
            let (flops, bytes) = Kernel::Blocked.counts(b);
            let b = u64::from(b);
            assert_eq!((flops, bytes), (2 * b.pow(3), 32 * b.pow(2)));
            assert_eq!(flops as f64 / bytes as f64, b as f64 / 16.0);
        }
        assert_eq!(Kernel::Blocked.intensity(16), 1.0);
        assert_eq!(Kernel::Blocked.intensity(64), 4.0);
        has("1 at b = 16, 4 at b = 64");
        // The kernels are listed by their intensity.
        let listed: Vec<f64> = Kernel::ALL.iter().map(|k| k.intensity(64)).collect();
        assert!(
            listed.windows(2).all(|pair| pair[0] < pair[1]),
            "{listed:?}"
        );

        // The block on the ridge.
        assert_eq!(Kernel::Blocked.intensity(48), ridge(CORE_PEAK, CORE_BAND));
        assert_eq!(attainable(CORE_PEAK, CORE_BAND, 1.0), 16.0);
        has("memory holds it to 16 GFLOP/s");
        assert_eq!(3 * 48 * 48 * 8, 55_296);
        assert_eq!(55_296 / 1024, 54);
        has("3 × 48² × 8 = 55 296 bytes, 54 KiB");
        assert_eq!(
            attainable(CORE_PEAK, CORE_BAND, Kernel::Blocked.intensity(64)),
            48.0
        );

        // NumPy's two loops against one.
        let first = Loop {
            reads: 1,
            flops: 1,
            size: 8,
            write: Write::Fresh,
        };
        let second = Loop {
            reads: 2,
            flops: 1,
            size: 8,
            write: Write::InPlace,
        };
        assert_eq!((first.bytes(), second.bytes()), (24, 24));
        assert_eq!(first.bytes() + second.bytes(), 48);
        has("at least 48 bytes for 2 FLOP, where one in-place loop needs 24");

        // The lower roofs of the 48 GFLOP/s core.
        assert_eq!(peak(3.0, 2, 1, 1), 12.0);
        has("so 12 GFLOP/s");
        // Without FMA an instruction is one operation per lane.
        assert_eq!(peak(3.0, 2, 4, 1) / 2.0, 24.0);
        has("so 24 GFLOP/s");
        // One chain: an FMA every 4 cycles, where 2 units × 4 cycles
        // could hold 8.
        assert_eq!(CORE_PEAK / (4.0 * 2.0), 6.0);
        has("48 ÷ 8 = 6 GFLOP/s");

        // The multi-choice question's loop.
        let slow = attainable(CORE_PEAK, CORE_BAND, 1.0 / 12.0);
        assert!(100.0 * slow / CORE_PEAK < 3.0);
        has("1/12 × 16 = 1.33 GFLOP/s");

        // The socket.
        assert_eq!(socket_peak(SOCKET_CORES), 1536.0);
        assert_eq!(socket_band(SOCKET_CORES), 128.0);
        assert_eq!(ridge(socket_peak(32), socket_band(32)), 12.0);
        has("1 536 ÷ 128 = 12 FLOP per byte");
        for cores in 1..=8 {
            assert_eq!(ridge(socket_peak(cores), socket_band(cores)), 3.0);
        }
        assert!(ridge(socket_peak(9), socket_band(9)) > 3.0);
        assert_eq!(socket_band(8), SOCKET_BAND);
        let full = attainable(socket_peak(8), socket_band(8), axpy);
        assert_eq!(sig(full), "10.7");
        assert_eq!(
            format!("{:.1}", 100.0 * full / socket_peak(SOCKET_CORES)),
            "0.7"
        );
        has("`axpy` uses 10.7 of 1 536 GFLOP/s, 0.7% of the peak");
        // The blocked multiply at b = 64 on the socket.
        let four = Kernel::Blocked.intensity(64);
        assert_eq!(attainable(socket_peak(10), socket_band(10), four), 480.0);
        assert_eq!(attainable(socket_peak(11), socket_band(11), four), 512.0);
        assert_eq!(attainable(socket_peak(32), socket_band(32), four), 512.0);
        assert_eq!(512.0 * 3.0, socket_peak(SOCKET_CORES));
        has("4 × 128 = 512 GFLOP/s, a third of what the socket could compute");
        let clears = (Kernel::BLOCK_STEP..=Kernel::BLOCK_MOST)
            .step_by(8)
            .find(|b| {
                Regime::of(
                    socket_peak(32),
                    socket_band(32),
                    Kernel::Blocked.intensity(*b),
                ) != Regime::Memory
            })
            .expect("a block clears the ridge");
        assert_eq!(clears, 192);
        assert_eq!(3 * 192 * 192 * 8, 884_736);
        assert_eq!(884_736 / 1024, 864);
        has("3 × 192² × 8 = 884 736 bytes, 864 KiB");

        // The GPU.
        let (gpu, gpu_band, tensor) = (19_500.0, 1555.0, 312_000.0);
        assert_eq!(format!("{:.1}", ridge(gpu, gpu_band)), "12.5");
        has("I* = 19500 ÷ 1555 ≈ 12.5 FLOP per byte");
        assert!((ridge(tensor, gpu_band) - 200.0).abs() < 2.0);
        for times in [gpu / socket_peak(32), gpu_band / socket_band(32)] {
            assert!((12.0..13.0).contains(&times), "{times}");
        }
        let update = Loop { size: 4, ..AXPY };
        assert_eq!(update.bytes(), 12);
        assert!(close(update.intensity(), 1.0 / 6.0));
        let reached = attainable(gpu, gpu_band, update.intensity());
        assert_eq!(format!("{reached:.0}"), "259");
        number("share", 100.0 * reached / gpu);
        assert_eq!(format!("{:.2}", 100.0 * reached / gpu), "1.33");
        has("1/6 × 1 555 = 259 GFLOP/s, and 259 ÷ 19 500 = 1.33% of the peak");
    }

    #[test]
    fn numbers_are_written_to_be_read() {
        assert_eq!(sig(1.0 / 12.0), "0.0833");
        assert_eq!(sig(1.0 / 6.0), "0.167");
        assert_eq!(sig(0.25), "0.25");
        assert_eq!(sig(4.0 / 3.0), "1.33");
        assert_eq!(sig(9.999), "10");
        assert_eq!(sig(32.0 / 3.0), "10.7");
        assert_eq!(sig(99.99), "100");
        assert_eq!(sig(1536.0), "1\u{202f}536");
        assert_eq!(sig(0.0), "0");
        assert_eq!(tidy(2.50, 2), "2.5");
        assert_eq!(tenth(12.34), 12.3);
        assert_eq!(nearest(&Roof::PEAKS, 48.0), 3);
        assert_eq!(nearest(&Roof::BANDS, 16.0), 3);
        assert_eq!(nearest(&Roof::BANDS, 1000.0), Roof::BANDS.len() - 1);
        assert_eq!(nearest(&Roof::PEAKS, 0.0), 0);
        assert!(near(3.0, "3") && near(1.0 / 3.0, "0.3333") && !near(3.1, "3"));
        assert!(at_least(0.25, "0.25") && at_least(3.0 / 12.0, "0.25"));
        assert!(!at_least(0.2499, "0.25") && !at_least(1.0, "much"));
        assert_eq!(stop(f64::NAN, 2, 9), 2);
        assert_eq!(stop(99.0, 2, 9), 9);
        assert_eq!(Kernel::block(0.0), 8);
        assert_eq!(Kernel::block(50.0), 48);
        assert_eq!(Kernel::block(1e9), Kernel::BLOCK_MOST);
    }

    #[test]
    fn a_regime_is_the_lower_ceiling() {
        assert_eq!(attainable(48.0, 16.0, 0.125), 2.0);
        assert_eq!(attainable(48.0, 16.0, 8.0), 48.0);
        assert_eq!(Regime::of(48.0, 16.0, 0.125), Regime::Memory);
        assert_eq!(Regime::of(48.0, 16.0, 3.0), Regime::Ridge);
        assert_eq!(Regime::of(48.0, 16.0, 3.5), Regime::Compute);
        // A ridge that is not a round number is still found.
        let edge = ridge(48.0, 20.0);
        assert_eq!(Regime::of(48.0, 20.0, edge), Regime::Ridge);
        assert_eq!(Regime::of(48.0, 20.0, edge * 0.999), Regime::Memory);
        for regime in [Regime::Memory, Regime::Ridge, Regime::Compute] {
            assert!(!regime.key().is_empty() && !regime.says().is_empty());
            assert!(regime.class().starts_with("lf-"));
        }
        // What a store adds to the reads: nothing, the way back, the way
        // in and back, the way back.
        assert_eq!(Write::ALL.map(Write::transfers), [0, 1, 2, 1]);
        let keys: BTreeSet<&str> = Write::ALL.iter().map(|w| w.key()).collect();
        assert_eq!(keys.len(), 4);
        let keys: BTreeSet<&str> = Kernel::ALL.iter().map(|k| k.key()).collect();
        assert_eq!(keys.len(), Kernel::ALL.len());
        for kernel in Kernel::ALL {
            assert_eq!(Kernel::named(kernel.key()), kernel);
            assert_eq!(Kernel::ALL[kernel.at()], kernel);
        }
        assert_eq!(Kernel::named("nothing"), Kernel::Axpy);
    }

    #[test]
    fn a_peak_is_the_product_of_its_factors() {
        let lesson = roofline();
        let start = Peak::new(&fig("roof-peak"));
        assert_eq!((start.lanes(), start.cycle()), (4, 16));
        assert_eq!((start.core(), start.gflops()), (48.0, 48.0));
        let drawn = start.draw();
        for part in [
            "256-bit register ÷ 64-bit f64",
            "= 4 lanes",
            "2 FMA units × 4 lanes × 2 FLOP",
            "= 16 FLOP a cycle",
            "16 FLOP × 3.0 GHz",
            "= 48 GFLOP/s a core",
            "48 GFLOP/s × 1 core",
            "Peak: 48 GFLOP/s",
            "FMA unit 1: 4 lanes × 2 FLOP = 8 FLOP",
            "data-hit=\"unit\"",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Two strips of four lanes, and one square for the core.
        assert_eq!(drawn.matches(">f64</text>").count(), 8);
        assert_eq!(drawn.matches("lf-c2").count(), 1);
        assert!(start.readout().contains("a peak of 48 GFLOP/s for 1 core."));

        // The goal, by a second core.
        let (mut peak, want) = goal(&lesson, "neon");
        assert!(!peak.reached(&want));
        peak.act(&choose("register", 0));
        assert!(!peak.reached(&want) && peak.reached("gflops=24&lanes=2"));
        peak.act(&set("cores", 2.0));
        assert!(peak.reached(&want), "{}", peak.readout());
        assert!(peak.readout().contains("24 GFLOP/s for one core"));
        // And by `f32`.
        peak.act(&set("cores", 1.0));
        assert!(!peak.reached(&want));
        peak.act(&choose("element", 0));
        assert!(peak.reached(&want) && peak.reached("lanes=4&element=f32&cores=1"));
        // AVX2 again is not the goal, whatever the peak.
        peak.act(&choose("register", 1));
        peak.act(&set("ghz", 1.5));
        assert!(peak.reached("gflops=48&register=256") && !peak.reached(&want));

        // Pressing the second unit takes it away and brings it back.
        let mut one = Peak::new(&fig("roof-peak"));
        one.act(&hit("unit"));
        assert!(one.reached("units=1&gflops=24"));
        assert!(one.draw().contains("no second FMA unit"));
        assert_eq!(one.draw().matches(">f64</text>").count(), 4);
        one.act(&hit("unit"));
        assert!(one.reached("units=2&gflops=48"));

        // The first question on the figure, and the widest machine.
        let server = Peak::new(
            &fig("roof-peak")
                .set("ghz", 2.5)
                .set("register", 512)
                .set("element", "f32"),
        );
        assert_eq!((server.lanes(), server.core()), (16, 160.0));
        let mut most = server.clone();
        most.act(&set("ghz", 9.0));
        most.act(&set("cores", 1000.0));
        assert!(most.reached("ghz=5&cores=64&gflops=20480"));
        assert!(most.draw().contains("Peak: 20\u{202f}480 GFLOP/s"));
        assert_eq!(most.draw().matches("lf-c2").count(), 64);
        // Your server, as the text has it.
        let server = Peak::new(&fig("roof-peak").set("register", 128).set("cores", 2));
        assert!(server.reached("core=24&gflops=48&lanes=2&units=2"));
    }

    #[test]
    fn a_loop_is_counted_by_its_transfers() {
        let lesson = roofline();
        let start = Traffic::new(&fig("roof-kernel"));
        assert_eq!(start.kernel, AXPY);
        assert_eq!(start.statement(), "axpy: y[i] += a * x[i]");
        let drawn = start.draw();
        for part in [
            "x: read",
            "y: read and written",
            "8 bytes in",
            "8 bytes out",
            "2 FLOP",
            "Memory traffic: 3 transfers × 8 bytes",
            "= 24 bytes per element",
            "Intensity: 2 FLOP ÷ 24 bytes",
            "= 0.0833 FLOP per byte",
            "On a core with a 48 GFLOP/s peak and 16 GB/s of memory:",
            "min(48, 0.0833 × 16) = 1.33 GFLOP/s: memory bound",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // In place, nothing is read only because it is written.
        assert!(!drawn.contains("write-allocate"));
        assert_eq!(drawn.matches("lf-head").count(), 3);

        // The same into a new array: a fourth transfer.
        let mut new = start.clone();
        new.act(&choose("write", 2));
        assert_eq!(new.kernel, TRIAD);
        assert!(new.draw().contains("8 bytes in (write-allocate)"));
        assert!(new.draw().contains("z: new, written"));
        assert_eq!(new.draw().matches("lf-head").count(), 4);
        assert!(new.reached("bytes=32&write=fresh&intensity=0.0625"));
        // Streamed, the read is gone.
        new.act(&choose("write", 3));
        assert!(!new.draw().contains("write-allocate"));
        assert!(new.draw().contains("z: new, streamed"));
        assert!(new.reached("bytes=24&write=streamed"));
        // A reduction writes nothing.
        new.act(&choose("write", 0));
        assert_eq!(new.kernel, DOT);
        assert_eq!(new.statement(), "dot product: s += x[i] * y[i]");
        assert!(new.reached("bytes=16&write=none&intensity=0.125"));

        // The goal: `f32` is not enough, a third operation is.
        let (mut traffic, want) = goal(&lesson, "fuse");
        assert!(!traffic.reached(&want));
        traffic.act(&choose("element", 0));
        assert!(!traffic.reached(&want) && traffic.reached("bytes=12"));
        traffic.act(&set("flops", 3.0));
        assert!(traffic.reached(&want), "{}", traffic.readout());
        assert!(traffic.reached("intensity=0.25&element=f32"));
        traffic.act(&set("flops", 4.0));
        assert!(traffic.reached(&want));
        // In `f64` it takes six.
        traffic.act(&choose("element", 1));
        assert!(!traffic.reached(&want));
        traffic.act(&set("flops", 5.0));
        assert!(!traffic.reached(&want));
        traffic.act(&set("flops", 6.0));
        assert!(traffic.reached(&want) && traffic.reached("bytes=24&flops=6"));
        // Dropping the write, or an array, is not the goal.
        traffic.act(&choose("write", 0));
        assert!(traffic.reached("min=0.25") && !traffic.reached(&want));
        traffic.act(&choose("write", 1));
        traffic.act(&set("reads", 1.0));
        assert!(traffic.reached("min=0.25") && !traffic.reached(&want));

        // Every statement names the arrays the loop uses and no other.
        for reads in 1..=Traffic::MOST_READS {
            for flops in 1..=Traffic::MOST_FLOPS {
                for write in Write::ALL {
                    let traffic = Traffic {
                        kernel: Loop {
                            reads,
                            flops,
                            size: 8,
                            write,
                        },
                    };
                    let statement = traffic.statement();
                    for (i, name) in Traffic::NAMES.iter().enumerate() {
                        assert_eq!(
                            statement.contains(&format!("{name}[i]")),
                            i < reads as usize,
                            "{statement}"
                        );
                    }
                    let new = matches!(write, Write::Fresh | Write::Streamed);
                    assert_eq!(statement.contains("z[i]"), new, "{statement}");
                    assert_eq!(
                        statement.contains("s +=") || statement.contains("s ="),
                        write == Write::None,
                        "{statement}"
                    );
                    let arrays = traffic.arrays();
                    assert_eq!(arrays.len(), reads as usize + usize::from(new));
                    let lanes: usize = arrays.iter().map(|(_, _, t)| t.len()).sum();
                    assert_eq!(lanes as u32, traffic.kernel.transfers());
                    assert!(lanes <= 5);
                }
            }
        }
        // The statements with a name do the operations they are set to:
        // each `*` and `+` in them is one.
        for (reads, flops, write, code) in [
            (1, 1, Write::None, "sum: s += x[i]"),
            (1, 1, Write::InPlace, "scale: x[i] *= a"),
            (1, 1, Write::Fresh, "z[i] = a * x[i]"),
            (1, 2, Write::None, "sum of squares: s += x[i] * x[i]"),
            (1, 2, Write::InPlace, "x[i] = a * x[i] + b"),
            (1, 2, Write::Streamed, "z[i] = a * x[i] + b"),
            (2, 1, Write::InPlace, "y[i] += x[i]"),
            (2, 1, Write::Fresh, "z[i] = x[i] + y[i]"),
            (2, 2, Write::Streamed, "z[i] = a * x[i] + y[i]"),
            (3, 2, Write::InPlace, "w[i] += x[i] * y[i]"),
            (3, 2, Write::Streamed, "z[i] = x[i] * y[i] + w[i]"),
        ] {
            let traffic = Traffic {
                kernel: Loop {
                    reads,
                    flops,
                    size: 8,
                    write,
                },
            };
            assert_eq!(traffic.statement(), code);
            assert_eq!(code.matches(['*', '+']).count() as u32, flops, "{code}");
        }
        for (reads, flops, write, code) in [
            (
                2,
                5,
                Write::InPlace,
                "y[i] = f(x[i], y[i]), f does 5 operations",
            ),
            (
                2,
                1,
                Write::None,
                "s = f(s, x[i], y[i]), f does 1 operation",
            ),
            (
                3,
                2,
                Write::None,
                "s = f(s, x[i], y[i], w[i]), f does 2 operations",
            ),
            (
                3,
                16,
                Write::Fresh,
                "z[i] = f(x[i], y[i], w[i]), f does 16 operations",
            ),
        ] {
            let traffic = Traffic {
                kernel: Loop {
                    reads,
                    flops,
                    size: 8,
                    write,
                },
            };
            assert_eq!(traffic.statement(), code);
        }
        // Enough operations in one pass reach the ridge and pass it.
        let mut dense = Traffic::new(&fig("roof-kernel").set("reads", 1).set("write", "none"));
        dense.act(&choose("element", 0));
        dense.act(&set("flops", 12.0));
        assert!(dense.reached("intensity=3&regime=ridge"));
        dense.act(&set("flops", 16.0));
        assert!(dense.reached("regime=compute"));
        assert!(
            dense
                .draw()
                .contains("min(48, 4 × 16) = 48 GFLOP/s: compute bound")
        );
    }

    #[test]
    fn the_roofline_is_the_lower_of_two_ceilings() {
        let lesson = roofline();
        let start = Roof::new(&fig("roof-plot"));
        assert_eq!((start.peak(), start.band()), (CORE_PEAK, CORE_BAND));
        assert_eq!(start.kernel, Kernel::Axpy);
        assert_eq!(sig(start.rate()), "1.33");
        assert_eq!(sig(start.share()), "2.78");
        assert_eq!(start.regime(), Regime::Memory);
        let drawn = start.draw();
        for part in [
            "axpy: 2 FLOP ÷ 24 bytes = 0.0833 FLOP per byte",
            "min(48, 0.0833 × 16) = 1.33 GFLOP/s: memory bound",
            "memory: I × 16 GB/s",
            "peak: 48 GFLOP/s",
            "ridge: 48 ÷ 16 = 3 FLOP per byte",
            "arithmetic intensity I, FLOP per byte",
            ">1/64<",
            ">4\u{202f}096<",
            ">0.25<",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(start.readout().contains("2.78% of the peak: memory bound."));

        // The goal: the peak does nothing, the bandwidth does.
        let (mut roof, want) = goal(&lesson, "lift");
        assert!(!roof.reached(&want));
        roof.act(&set("peak", (Roof::PEAKS.len() - 1) as f64));
        assert!(roof.reached("peak=3072&rate=1.3333") && !roof.reached(&want));
        roof.act(&set("peak", 3.0));
        roof.act(&set("bw", 5.0));
        assert!(roof.reached("bw=24&rate=2") && !roof.reached(&want));
        roof.act(&set("bw", 6.0));
        assert!(roof.reached(&want), "{}", roof.readout());
        assert!(roof.reached("bw=32&rate=2.6667&regime=memory"));
        // Another loop is not the goal.
        roof.act(&choose("kernel", 2));
        assert!(roof.reached("kernel=dot&rate=4") && !roof.reached(&want));
        // A low peak can hold even `axpy` down.
        let mut low = Roof::new(&fig("roof-plot").set("peak", 6).set("bw", 256));
        assert!(low.reached("rate=6&regime=compute"));
        low.act(&set("bw", 9.0));
        assert!(low.reached("bw=96&regime=compute"));
        low.act(&set("bw", 7.0));
        assert!(low.reached("bw=48&rate=4&regime=memory"));

        // The second goal: the block that puts the multiply on the ridge.
        let (mut blocked, want) = goal(&lesson, "onridge");
        assert!(!blocked.reached(&want));
        assert!(blocked.reached("kernel=blocked&block=16&rate=16&regime=memory"));
        assert!(
            blocked
                .draw()
                .contains("blocked multiply, b = 16: 16 ÷ 16 = 1 FLOP per byte")
        );
        blocked.act(&set("block", 40.0));
        assert!(blocked.reached("rate=40&regime=memory") && !blocked.reached(&want));
        blocked.act(&set("block", 48.0));
        assert!(blocked.reached(&want), "{}", blocked.readout());
        assert!(
            blocked
                .draw()
                .contains("min(48, 3 × 16) = 48 GFLOP/s: on the ridge")
        );
        blocked.act(&set("block", 56.0));
        assert!(blocked.reached("rate=48&regime=compute") && !blocked.reached(&want));
        // Another machine has another ridge, and is not the one asked for.
        blocked.act(&set("bw", 7.0));
        blocked.act(&set("block", 16.0));
        assert!(blocked.reached("bw=48&regime=ridge") && !blocked.reached(&want));
        // Moving the block from another loop goes to the blocked multiply.
        let mut other = Roof::new(&fig("roof-plot"));
        other.act(&set("block", 128.0));
        assert!(other.reached("kernel=blocked&block=128&regime=compute"));
        other.act(&choose("kernel", 4));
        assert!(other.reached("kernel=naive&block=128&rate=4"));

        // The ridge leaves the plot on the right for the largest machines
        // on the least memory, and the words say so.
        let far = Roof::new(&fig("roof-plot").set("peak", 3072).set("bw", 4));
        assert_eq!(far.ridge(), 768.0);
        assert!(far.draw().contains("768 FLOP per byte, right of this plot"));
        assert_eq!(Roof::CHART.roof(far.peak(), far.band()).len(), 2);
        // The longest words about the lines still fit their box.
        let wide = Roof::new(&fig("roof-plot").set("peak", 3072).set("bw", 256));
        let mut inside = 0;
        for (start, end, y, said) in texts(&wide.draw()) {
            if start > LEGEND.0 && (LEGEND.1..LEGEND.1 + LEGEND.3).contains(&y) {
                assert!(end <= LEGEND.0 + LEGEND.2, "{said}");
                inside += 1;
            }
        }
        assert_eq!(inside, 3);
        // Every loop's point is on the plot at every setting.
        for peak in Roof::PEAKS {
            for band in Roof::BANDS {
                for kernel in Kernel::ALL {
                    for block in [8, 256] {
                        let i = kernel.intensity(block);
                        let rate = attainable(f64::from(peak), f64::from(band), i);
                        assert!((I_LOW..=I_HIGH).contains(&i));
                        assert!((Roof::CHART.low..=Roof::CHART.high).contains(&rate));
                    }
                }
            }
        }
    }

    #[test]
    fn cores_raise_the_peak_and_not_the_bandwidth() {
        let lesson = roofline();
        let (mut socket, want) = goal(&lesson, "enough");
        assert!(!socket.reached(&want));
        // Two cores, as the lesson starts it.
        let start = Cores::new(&fig("roof-cores").set("cores", 2));
        assert_eq!(start.kernel, Kernel::Axpy);
        assert_eq!(start.speedup_on(2), 2.0);
        let drawn = start.draw();
        for part in [
            "2 cores: peak 96 GFLOP/s, memory 32 GB/s, ridge 3",
            "axpy: 2.67 GFLOP/s, 2× one core",
            "one core",
            "Speed-up over one core, at 1 to 32 cores",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // One bar for each core count, and one of them is the cores in use.
        assert_eq!(drawn.matches("width=\"8.7\"").count(), 32);
        assert_eq!(drawn.matches("lf-fill-accent").count(), 1);

        // `axpy` follows the bandwidth: 8 cores, and no more.
        assert_eq!(start.knee(), 8);
        for cores in 1..=SOCKET_CORES {
            assert!(close(start.speedup_on(cores), f64::from(cores.min(8))));
        }
        socket.act(&set("cores", 7.0));
        assert!(!socket.reached(&want));
        socket.act(&set("cores", 9.0));
        assert!(!socket.reached(&want) && socket.reached("speedup=8"));
        socket.act(&set("cores", 8.0));
        assert!(socket.reached(&want), "{}", socket.readout());
        assert!(socket.readout().contains(
            "On 8 cores the peak is 8 × 48 = 384 GFLOP/s and memory delivers min(8 × 16, 128) = 128 GB/s"
        ));
        assert!(
            socket
                .readout()
                .contains("8 times its 1.33 GFLOP/s on one core: memory bound.")
        );
        // The same count for another loop is not the goal.
        socket.act(&choose("kernel", 2));
        assert!(socket.reached("kernel=dot&knee=1") && !socket.reached(&want));

        // The blocked multiply at b = 64: compute bound on one core, held
        // by memory from 11.
        let mut blocked = Cores::new(&fig("roof-cores").set("kernel", "blocked"));
        assert!(blocked.reached("cores=1&block=64&regime=compute&min=48"));
        assert_eq!(blocked.knee(), 11);
        blocked.act(&set("cores", 10.0));
        assert!(blocked.reached("speedup=10&regime=compute"));
        blocked.act(&set("cores", 11.0));
        assert!(blocked.reached("knee=1&regime=memory&min=512"));
        assert!(close(blocked.speedup_on(32), 32.0 / 3.0));
        // With b = 192 it uses every core.
        blocked.act(&set("block", 192.0));
        assert_eq!(blocked.knee(), 32);
        blocked.act(&set("cores", 32.0));
        assert!(blocked.reached("speedup=32&regime=ridge&knee=1"));
        assert!(
            blocked
                .draw()
                .contains("blocked multiply, b = 192: 1\u{202f}536 GFLOP/s, 32× one core")
        );
        blocked.act(&set("block", 184.0));
        assert!(blocked.reached("regime=memory") && blocked.speedup_on(32) < 32.0);
        // No loop is faster on more cores than the peak's growth, or
        // slower than on fewer.
        for kernel in Kernel::ALL {
            for block in [8, 64, 256] {
                let socket = Cores {
                    cores: 1,
                    kernel,
                    block,
                };
                let mut last = 0.0;
                for cores in 1..=SOCKET_CORES {
                    let speedup = socket.speedup_on(cores);
                    assert!(speedup >= last && speedup <= f64::from(cores) + 1e-9);
                    last = speedup;
                }
                assert!((1..=SOCKET_CORES).contains(&socket.knee()));
            }
        }
    }
}
