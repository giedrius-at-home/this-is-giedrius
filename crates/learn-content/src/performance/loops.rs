//! Lesson 4: loop order, blocking and tiling.
//!
//! Its figures: an array walked by rows or by columns through a small
//! cache, a NumPy view's shape and strides, the six loop orders of a
//! matrix multiply, and the misses of a blocked multiply against the tile
//! size. Every miss count the lesson quotes comes from the one cache model
//! at the top of this file, and a test runs it.

use std::sync::OnceLock;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![loops()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "loop-walk" => Box::new(WalkSim::new(spec)),
        "loop-strides" => Box::new(Strides::new(spec)),
        "loop-order" => Box::new(Orders::new(spec)),
        "loop-block" => Box::new(Blocks::new(spec)),
        _ => return None,
    })
}

fn loops() -> Lesson {
    Lesson::new("performance", "loops", "Loop order, blocking and tiling", 20)
        .summary("Predict a loop nest's cache misses from the strides of its inner loop, reorder it so that it walks memory in order, and choose a tile size that keeps its data in the cache.")
        .text(
            "The caches lesson of How bits move ended on a rule: walk memory in order and you pay one miss per line, jump around and you pay one per access. The lesson on cache-friendly data applied the rule to how data is laid out. This one applies it to **the order of your loops**, on the structure where it matters most: a matrix.

A matrix has rows and columns; memory has only addresses in a row. So an n × n matrix is stored as n² values one after another, and there are two natural ways to do it:

- **Row-major**: row 0, then row 1, and so on. C, Rust (an array of arrays, or a flat `Vec` indexed by hand) and NumPy by default.
- **Column-major**: column 0, then column 1. Fortran, Julia, MATLAB and R, and the convention of BLAS and LAPACK, the libraries under nearly all numerical code, which began in Fortran. NumPy does it when you ask for `order='F'`.

In row-major order with 8-byte elements (`f64`), element `a[i][j]` of an n × n matrix lives at

```
address = base + (i·n + j)·8
```

In Rust you usually write that sum yourself, on one flat allocation:

```rust
let n = 1000;
let a = vec![0.0_f64; n * n];
let x = a[i * n + j]; // row i, column j
```

Column-major swaps the roles: base + (j·n + i)·8.",
        )
        .number(
            "address",
            "A 1 000 × 1 000 matrix of `f64` is stored row-major. How many bytes after the start of the matrix does `a[2][5]` begin?",
            element_offset(2, 5, 1000) as f64,
            "bytes",
            "(2 × 1 000 + 5) × 8 = 16 040. Two whole rows of 8 000 bytes lie before row 2, then five elements of 8 bytes. In column-major order the same element would be at (5 × 1 000 + 2) × 8 = 40 016: five whole columns first.

Neighbours along a row are 8 bytes apart. Neighbours down a column are 8 000 bytes apart. That asymmetry is the subject of this lesson.",
        )
        .hint("Count the whole rows in front of row 2, then the elements in front of column 5.")
        .text(
            "Walk a row-major matrix **by rows** and each step moves 8 bytes: eight steps to a 64-byte line, one miss in eight, and a stride the prefetcher follows without effort.

Walk it **by columns** and each step moves 8·n bytes. Once n is 8 or more, that is a new line on every step. Whether those lines are still in the cache when the next column comes back to them depends on one thing: a column passes through n different lines, and they must all fit.

```rust
// by rows: the inner loop moves 8 bytes a step
for i in 0..n {
    for j in 0..n {
        sum += a[i * n + j];
    }
}

// by columns: the inner loop moves 8·n bytes a step
for j in 0..n {
    for i in 0..n {
        sum += a[i * n + j];
    }
}
```

The figure runs both through a small cache that holds a chosen number of lines and throws out the least recently used. This cache is not cut into sets, so only its size limits it: the conflict misses of the caches lesson are left out on purpose.",
        )
        .figure(
            fig("loop-walk"),
            "A 16 × 16 array of doubles: a row is two lines, and the two shades mark the lines, numbered in memory order from line 0. Play the walk by rows and read the count. Before you switch to columns, predict how many of the 256 accesses will miss with 8 lines of cache.",
        )
        .goal(
            "fit",
            "This is the column walk through 8 lines of cache: play it, and every access misses. Leave the order alone and change the cache or the array, so that the column walk finishes with exactly as many misses as the row walk.",
            fig("loop-walk").set("order", "col"),
            "order=col&done=1&same=1",
            "A column of the 16 × 16 array passes through 16 lines. With 8 lines of cache, a line has been thrown out before the walk returns to it in the next column, so all 256 accesses miss. With 16 lines the whole column stays: column 0 misses 16 times, columns 1 to 7 find those same lines and hit, column 8 moves on to the second line of every row and misses 16 more. That is 32 misses, the same as by rows. Shrinking the array to 8 × 8 works for the same reason: its columns pass through 8 lines.

Note what had to fit: not the whole array (32 lines) but the lines one column passes through (16). When a row is a whole number of lines, as here, a column walk is exactly as good as a row walk while those n lines fit, and it falls off a cliff after that: one line short, and nothing survives.",
        )
        .hint("How many different lines does one column of the array pass through? The cache must hold them all.")
        .text(
            "Now a matrix of real size: 4 096 × 4 096 doubles, 128 MiB. One row is 4 096 × 8 = 32 768 bytes, so a step down a column moves 32 KiB, and three things go wrong together.

- **Lines.** A column passes through 4 096 lines. An L1 cache of 32 KiB holds 512.
- **Sets.** That L1 has 8 ways, so one way covers 4 096 bytes, and 32 768 is a whole number of times that, so every element of a column lands in the same set, as the caches lesson warned. Powers of two are the worst sizes a matrix can have.
- **Pages.** With 4 KiB pages a row covers 8 pages, so every step lands on a new page: 4 096 pages for one column. A TLB holds a few dozen to about a hundred translations at its first level and, on current cores, one to a few thousand at its second. A column does not fit there either, and a TLB miss adds a walk of the page table to the cache miss.

The row walk has none of these problems: one miss per line, in a stride the prefetcher runs ahead of, and a new page only every 512 elements.",
        )
        .number(
            "columns",
            "The 4 096 × 4 096 matrix above, with none of it in the cache, is walked once **by columns**. Count as the figure does, with a cache of 512 lines that throws out the least recently used. How many of the accesses miss?",
            walk_misses_by_rule(Along::Columns, 4096, 512) as f64,
            "misses",
            "All of them: 4 096² = 16 777 216. A column passes through 4 096 lines and the cache holds 512, so by the time the walk returns to a line, thousands of others have been through and it is long gone.

By rows the same matrix takes one miss per line of 8: 16 777 216 ÷ 8 = 2 097 152. So the column walk has 8 times the misses, and each of them costs more, because the row walk's misses come in a stride the prefetcher fetches ahead. Swapping the two `for` lines is called **loop interchange**. It changes nothing in the result and it is the cheapest optimisation there is.",
        )
        .hint("How many lines does one column pass through, and how many does the cache hold?")
        .text(
            "NumPy makes the address formula a property of the array. An `ndarray` is a pointer to a buffer plus a **shape** and a tuple of **strides**: how many bytes to move for one step along each axis. Element `[i, j]` is at `base + i·strides[0] + j·strides[1]`.

```python
>>> import numpy as np
>>> a = np.arange(16.0).reshape(4, 4)
>>> a.strides
(32, 8)
>>> a.T.strides
(8, 32)
>>> a[::2].strides
(64, 8)
>>> np.shares_memory(a, a.T)
True
```

Row-major is strides of (32, 8): a row down is 32 bytes, a column right is 8. The transpose `a.T` copies nothing. It is a **view**: the same buffer with the shape and the strides swapped. `a[::2]`, every second row, is also a view, with the row stride doubled.

Two flags say whether a walk in index order is a walk in memory order:

- **C-contiguous**: the last axis moves by one element, and each axis before it by one whole run of the next. Row-major, with no gaps.
- **F-contiguous**: the same with the axes taken in the other order. Column-major, as Fortran lays it out.

`a` is C-contiguous. `a.T` is F-contiguous: read in index order, its last axis jumps 32 bytes. `a[::2]` is neither, because it skips rows. When you need the row-major layout back, `np.ascontiguousarray(x)` returns `x` itself if it is already C-contiguous, and a fresh row-major copy if it is not.",
        )
        .figure(
            fig("loop-strides"),
            "A 4 × 4 array of doubles and its buffer. Press `.T` and watch the strides swap while the buffer stays as it is. Then try `[::2]`, and a copy.",
        )
        .goal(
            "view",
            "From the fresh 4 × 4 array, make a view of shape (2, 4) with strides (16, 32).",
            fig("loop-strides"),
            "shape=2,4&strides=16,32",
            "`a.T[::2]`: transpose first, then take every second row of the result. The transpose swaps the strides to (8, 32), and every second row of *that* doubles its first stride to 16. In the other order, `a[::2].T`, you get shape (4, 2) and strides (8, 64): a different view of the same 128 bytes. Neither moved a byte.

The price comes later. This view reads bytes 0, 32, 64, 96, then 16, 48 and so on, and anything that walks it in index order walks memory that way. The same holds in PyTorch: `x.t()` and `x.permute(...)` return views with other strides, and `.contiguous()` is the copy that makes memory match the shape again. A loop you write yourself over such a view, in Python, in Numba or in a Rust extension, pays for the strides on every step.",
        )
        .hint("Two presses, and their order matters. Which operation swaps the strides, and which doubles the first one?")
        .text(
            "The worked case of this lesson, and of the course's build, is **matrix multiplication**: C = A·B, where

```
C[i][j] = A[i][0]·B[0][j] + A[i][1]·B[1][j] + … + A[i][n−1]·B[n−1][j]
```

Row i of A against column j of B. It is the kernel under a neural network's linear layers and its attention, and, as the end of this lesson shows, under convolutions too. Written as the formula reads:

```rust
pub fn multiply_ijk(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0.0;
            for k in 0..n {
                sum += a[i * n + k] * b[k * n + j];
            }
            c[i * n + j] = sum;
        }
    }
}
```

Three loops of n: the inner statement runs n³ times. Look at what moves as k counts up. `a[i * n + k]` goes along a row, 8 bytes a step. `b[k * n + j]` goes **down a column**, 8·n bytes a step. That is the column walk of the first figure, done n² times.",
        )
        .about(
            "iterations",
            "Two 2 048 × 2 048 matrices are multiplied. Suppose each run of the inner statement takes 1 ns. About how many seconds does the multiply take?",
            inner_iterations(2048) as f64 / 1e9,
            0.1,
            "s",
            "2 048³ = 8 589 934 592 inner iterations, so about 8.6 s at 1 ns each.

Everything in this lesson is about that 1 ns. If the load from B misses every time, as it does going down a column that passes through 2 048 lines, an iteration costs what a miss costs. An out-of-order core keeps several of those misses in flight at once, because their addresses do not depend on each other, so it is less than the full 100 ns of main memory each. It is still many times the nanosecond. Reordering loops cannot change the n³. It changes what each of the n³ costs.",
        )
        .hint("2 048 is 2¹¹, so n³ is 2³³, and 2³⁰ is about a billion.")
        .figure(
            fig("loop-order"),
            "C = A·B for 4 × 4 matrices, with the loops nested i, j, k. Step through one run of the inner loop and watch which cell of each matrix is touched next. Under each matrix is its stride in the inner loop.",
        )
        .goal(
            "inner",
            "The three loops can be nested in six orders, and all six compute the same C. Pick an order whose inner loop moves a whole row at a time in none of the three matrices.",
            fig("loop-order"),
            "strided=0",
            "Two orders do it: i, k, j and k, i, j. Both have j innermost, and j is the *column* index of B[k][j] and of C[i][j], so those two move 8 bytes a step, while A[i][k] does not depend on j at all and stays put. The rule for any nest: the innermost index should be the last index of everything it appears in.

The other four fail in one of two ways. With k innermost (i, j, k and j, i, k), B is walked down a column. With i innermost (j, k, i and k, j, i), both A and C are.",
        )
        .hint("Which index is the last one of both B[k][j] and C[i][j]? Put that loop innermost.")
        .order(
            "rank",
            "Put these three orders from the fewest cache misses to the most, for matrices far too large for the cache.",
            &[
                "i, k, j: the inner loop runs over j",
                "i, j, k: the inner loop runs over k",
                "j, k, i: the inner loop runs over i",
            ],
            "Count the matrices that move a whole row per inner step: none for i, k, j, one (B) for i, j, k, and two (A and C) for j, k, i.

The figure's model turns that into numbers. For 32 × 32 matrices through a cache of 32 lines, the 98 304 accesses miss 4 352 times, 33 024 times and 66 560 times. The first is about one miss per line of B on each pass, n³ ÷ 8 = 4 096. The second is about one per element of B, n³ = 32 768. The third is twice that.",
        )
        .with(fig("loop-order"))
        .text(
            "Here is the good order in Rust. The row of C and the row of B are taken as slices once, outside the inner loop, and `a[i][k]` is read once:

```rust
pub fn multiply_ikj(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
    c.fill(0.0);
    for i in 0..n {
        let c_row = &mut c[i * n..(i + 1) * n];
        for k in 0..n {
            let a_ik = a[i * n + k];
            let b_row = &b[k * n..(k + 1) * n];
            for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                *c_ij += a_ik * b_kj;
            }
        }
    }
}
```

The inner loop is now *add a multiple of one row to another*: two streams side by side, no bounds to check, no sum carried from one step to the next. That is the shape a compiler can turn into SIMD. On the server, `rustc -O --emit asm` gives this for it, two doubles in each register and two registers a turn:

```
fmul    v1.2d, v1.2d, v0.d[0]
fmul    v2.2d, v2.2d, v0.d[0]
fadd    v1.2d, v3.2d, v1.2d
fadd    v2.2d, v4.2d, v2.2d
```

The inner loop of `multiply_ijk` compiles to one `fmul d1, d1, d2` and one `fadd d0, d0, d1` per element: scalar, with two bounds checks, and with the index into B still stepping by n. The compiler did not interchange the loops. The vectorisation lesson explains why a running sum of floats stays scalar.

As an illustration, not a benchmark: one run on the server at n = 1 024 took about 3.8 s for `multiply_ijk` and about 0.34 s for `multiply_ikj`. The server is shared and your numbers will differ. A gap of that order between the two is what to expect.",
        )
        .text(
            "The good order still has a weakness. For each row i of C, the k loop reads **all of B**, row after row. When B is larger than the cache, every row of B has been thrown out by the time the next i wants it. For n = 2 048, B is 32 MiB, and it travels from memory to the core 2 048 times: 64 GiB of traffic to multiply two matrices of 32 MiB. The misses are sequential, so the prefetcher softens them, but nothing is ever *reused* from the cache.

**Blocking**, also called **tiling**, fixes the reuse. Cut each matrix into b × b **tiles** and do the multiply tile by tile, finishing everything that needs one tile of B while it is in the cache:

```rust
pub fn multiply_blocked(a: &[f64], b: &[f64], c: &mut [f64], n: usize, tile: usize) {
    c.fill(0.0);
    for ii in (0..n).step_by(tile) {
        for kk in (0..n).step_by(tile) {
            for jj in (0..n).step_by(tile) {
                let j_end = (jj + tile).min(n);
                for i in ii..(ii + tile).min(n) {
                    let c_row = &mut c[i * n + jj..i * n + j_end];
                    for k in kk..(kk + tile).min(n) {
                        let a_ik = a[i * n + k];
                        let b_row = &b[k * n + jj..k * n + j_end];
                        for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                            *c_ij += a_ik * b_kj;
                        }
                    }
                }
            }
        }
    }
}
```

The three inner loops are the same multiply as before, on three tiles: one of A, one of B, one of C. The usual rule for choosing b is that **the three tiles in use fit in the cache together**:

```
3 · b² · 8 bytes ≤ cache size
```

Then a tile is missed once per line when it is first touched, and hit for the rest of the b³ steps that use it. For an L1 of 32 KiB: b² ≤ 32 768 ÷ 24 = 1 365, so b ≤ 36, and in practice 32.",
        )
        .number(
            "tile",
            "An L2 cache holds 1 MiB. What is the largest whole b for which three b × b tiles of `f64` fit in it?",
            rule_tile(1 << 20) as f64,
            "",
            "3 · b² · 8 ≤ 1 048 576 gives b² ≤ 43 690, and √43 690 ≈ 209.02, so b = 209. Three such tiles take 3 × 209² × 8 = 1 048 344 bytes, and b = 210 would take 1 058 400.

In practice you round down to something friendlier, 192 or 128, because the cache also holds everything else the loop touches. Blocking for L2 and blocking for L1 are not rivals: fast libraries nest them, a large tile sized for L2 cut into pieces sized for L1.",
        )
        .hint("Divide the cache size by 24, take the square root and round down.")
        .figure(
            fig("loop-block"),
            "The blocked multiply of two 32 × 32 matrices, traced through a cache of 2 KiB. Each point is a whole run with one tile size. The dashed lines are the count with no blocking, and the largest b the rule allows.",
        )
        .goal(
            "best",
            "Find the tile size with the fewest misses for the 2 KiB cache.",
            fig("loop-block"),
            "best=1&lines=32",
            "b = 8: 1 152 misses against 4 352 with no blocking, 3.8 times fewer. The rule says 3 · b² · 8 ≤ 2 048, so b ≤ 9, and the curve agrees: it falls as the tiles grow, because a larger tile is used more often for each line loaded, and it jumps back up once the tiles stop fitting, from b = 13 here.

The curve shows two things the rule does not. First, it is not smooth. b = 8 beats 7 and 9, because a tile whose side is a whole number of lines wastes none, while other tiles drag in half-used lines at their edges. Second, the rule is safe rather than tight. Try the 1 KiB and 4 KiB caches: the best b is 8 and 16, where the rule allows only 6 and 13. In this loop order the tile of B is the one used again and again through a whole tile multiply, while one row each of A and C comes and goes, so B's tile with a little room is what must stay. On a real machine you start from the rule and then measure.",
        )
        .hint("Slide b and watch the current point. The lowest point of the curve is the answer.")
        .text(
            "The model counts misses. A machine also has a prefetcher and a clock. One run on the server at n = 1 024: `multiply_blocked` with tiles of 64 took about 0.45 s, no better than the 0.34 s of `multiply_ikj`. At n = 2 000, one run took about 3.7 s with tiles of 80 against 4.6 s without. These are single runs on a shared machine, so read them as a direction only. A likely reason is that the i, k, j order already reads memory in streams the prefetcher keeps up with. And n = 1 024 is a power of two, so the rows of a tile crowd into a few sets of the cache, as the warning about sets said. Blocking starts to pay when memory traffic becomes the limit. That happens sooner once SIMD makes the inner loop several times faster, and once several cores share one memory bus. The roofline and memory bandwidth lessons put numbers on both, and the build has you measure every step.

A BLAS library goes further than tiles. It **packs** each tile into a small contiguous buffer first, so that the tile fills whole lines and few pages whatever n is, and it runs a hand-vectorised kernel on the packed tiles.

Interchange and blocking belong to a small family of **loop transformations**:

- **Interchange**: swap two loops of a nest, to change which index is innermost.
- **Blocking**: cut loops into tiles, for reuse.
- **Fusion**: merge two loops over the same range into one, so that a value is used again while it is still close.
- **Fission**: the reverse. Split one loop into two, for instance to separate a part that vectorises from a part that does not.
- **Unrolling**: do several iterations per turn of the loop, to spend less on counting and branching.
- **Hoisting**: move a computation that does not change inside the loop to just before it, as `a_ik` was above.

Hoisting and unrolling the compiler does without being asked, when it can prove them safe. The ones that change the order in which memory is visited are, in practice, yours. LLVM, under rustc, has interchange and fusion passes that are off by default, and GCC at `-O3` will interchange or split some simple nests, but you cannot count on any of them: on the server, rustc 1.99 compiled `multiply_ijk` exactly as written, column walk included.",
        )
        .choice(
            "fusion",
            "In NumPy, `d = (a + b) * c` on three large arrays runs as two loops: one computes a temporary `a + b`, and a second multiplies the temporary by `c`. Written as one loop in Rust, each sum is multiplied while it is still in a register. Which transformation turns the first form into the second?",
            &["Interchange", "Fusion", "Fission", "Unrolling"],
            1,
            "Fusion: two loops over the same range become one. The two-pass form writes the whole temporary out and reads it back, so with arrays larger than the cache every element of it travels to memory and back for nothing. Fused, it never leaves the core. This is what Numba or a hand-written Rust loop buys over a plain NumPy expression, and what a deep-learning compiler does when it fuses operators.

Interchange needs a nest of two loops to swap. Fission goes the other way. Unrolling changes how many elements one turn of a loop handles, not how many passes there are over the data.",
        )
        .text(
            "The same story covers every loop nest over a grid. A **stencil** computes each cell from its neighbours: a blur, or a step of a heat or weather simulation. Its inner loop should run along the storage order, and when the grid is larger than the cache it is tiled, so that a tile is finished while its rows are still cached.

A **convolution** is a stencil with learned weights, seven loops deep: over images, output channels, output rows and columns, input channels, and the kernel's rows and columns. There are thousands of orders (7! = 5 040), before any tiling. Rather than tune them all, deep-learning libraries often turn the problem into the one that has been tuned for decades. The method called **im2col** copies every input patch into a column of a big matrix, after which the whole convolution is one matrix multiply, handed to a BLAS. On a GPU, cuDNN chooses among several algorithms, and matrix multiply is among them.

So the n³ loop of this lesson, blocked, packed, vectorised and threaded, is where much of the time of a training run goes. That is why the course's build is a matrix multiply, taken from the naive order to near a BLAS one measured step at a time.",
        )
        .text(
            "**What you can do now**

- Compute the address of `a[i][j]` in row-major and in column-major order, and read a NumPy array's strides as the same formula.
- Predict the misses of a walk from its stride: one per line along the storage order, one per access across it once a column's lines no longer fit.
- Judge any order of a loop nest by the strides of its inner loop, and pick i, k, j for a matrix multiply.
- Choose a tile size from 3 · b² · 8 ≤ cache size, and say why the best one is found by measuring.
- Name interchange, blocking, fusion, fission, unrolling and hoisting, and say which of them the compiler leaves to you.

Next: vectorisation, what the compiler does and what stops it.",
        )
}

// The model: memory in lines of eight doubles, and a cache of some lines.

/// The bytes of one element: an `f64`.
const ELEMENT: usize = 8;
/// The bytes of a cache line.
const LINE: usize = 64;
/// How many elements share a line.
const PER_LINE: usize = LINE / ELEMENT;
/// No line: the end of the list of held lines.
const NONE: usize = usize::MAX;

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(min as f64, max as f64)) as usize
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: usize, (min, max): (usize, usize)) -> usize {
    usize::try_from(spec.whole(name, default as i64)).map_or(default, |v| v.clamp(min, max))
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A count, grouped in thousands.
fn count(value: usize) -> String {
    grouped(value as u128)
}

/// The bytes between the start of a row-major n × n matrix of `f64` and
/// its element in `row` and `col`.
fn element_offset(row: usize, col: usize, n: usize) -> usize {
    (row * n + col) * ELEMENT
}

/// How many times the inner statement of an n × n multiply runs.
fn inner_iterations(n: usize) -> u64 {
    (n as u64).pow(3)
}

/// The largest tile side b for which three b × b tiles of `f64` take no
/// more than `cache` bytes: 3·b²·8 ≤ cache.
fn rule_tile(cache: usize) -> usize {
    let mut b = 0;
    while 3 * (b + 1) * (b + 1) * ELEMENT <= cache {
        b += 1;
    }
    b
}

/// A cache that holds `capacity` whole lines and throws out the least
/// recently used. It is not cut into sets (it is fully associative), so
/// only its size limits what it keeps.
#[derive(Clone, Debug)]
pub struct Lru {
    capacity: usize,
    /// For each line of memory that is held: the line used just before
    /// it and the line used just after it.
    older: Vec<usize>,
    newer: Vec<usize>,
    held: Vec<bool>,
    oldest: usize,
    newest: usize,
    len: usize,
    pub accesses: usize,
    pub misses: usize,
}

impl Lru {
    /// An empty cache of `capacity` lines, for a memory of `lines` lines.
    pub fn new(capacity: usize, lines: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            older: vec![NONE; lines],
            newer: vec![NONE; lines],
            held: vec![false; lines],
            oldest: NONE,
            newest: NONE,
            len: 0,
            accesses: 0,
            misses: 0,
        }
    }

    /// Takes `line` out of the list of held lines.
    fn unlink(&mut self, line: usize) {
        let (before, after) = (self.older[line], self.newer[line]);
        if before == NONE {
            self.oldest = after;
        } else {
            self.newer[before] = after;
        }
        if after == NONE {
            self.newest = before;
        } else {
            self.older[after] = before;
        }
    }

    /// Reads the element numbered `element` in memory (eight to a line):
    /// whether its line was held. A miss loads the line, over the least
    /// recently used one when the cache is full.
    pub fn touch(&mut self, element: usize) -> bool {
        let line = element / PER_LINE;
        self.accesses += 1;
        let hit = self.held[line];
        if hit {
            self.unlink(line);
        } else {
            self.misses += 1;
            if self.len == self.capacity {
                let out = self.oldest;
                self.unlink(out);
                self.held[out] = false;
                self.len -= 1;
            }
            self.held[line] = true;
            self.len += 1;
        }
        self.older[line] = self.newest;
        self.newer[line] = NONE;
        if self.newest == NONE {
            self.oldest = line;
        } else {
            self.newer[self.newest] = line;
        }
        self.newest = line;
        hit
    }

    /// The lines held, the least recently used first.
    pub fn lines(&self) -> Vec<usize> {
        let mut lines = Vec::with_capacity(self.len);
        let mut line = self.oldest;
        while line != NONE {
            lines.push(line);
            line = self.newer[line];
        }
        lines
    }
}

/// Which way an array is walked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// Along each row: the order the elements are stored in.
    Rows,
    /// Down each column.
    Columns,
}

impl Along {
    fn key(self) -> &'static str {
        match self {
            Self::Rows => "row",
            Self::Columns => "col",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rows => "by rows",
            Self::Columns => "by columns",
        }
    }
}

/// The element (numbered in memory, row-major) that step `at` of a walk
/// of an n × n array reads.
fn walk_element(along: Along, n: usize, at: usize) -> usize {
    let (outer, inner) = (at / n, at % n);
    match along {
        Along::Rows => outer * n + inner,
        Along::Columns => inner * n + outer,
    }
}

/// The misses of one whole walk of an n × n array of `f64`, none of it
/// held at the start, through a cache of `lines` lines.
pub fn walk_misses(along: Along, n: usize, lines: usize) -> usize {
    let mut cache = Lru::new(lines, (n * n).div_ceil(PER_LINE));
    for at in 0..n * n {
        cache.touch(walk_element(along, n, at));
    }
    cache.misses
}

/// The same count by reasoning, for arrays too large to be worth running
/// through the model each time (a test checks that the two agree): by
/// rows, or when the lines one column passes through all fit, each line
/// of the array misses once; otherwise every access of the column walk
/// misses. It holds when a row is a whole number of lines, so `n` must be
/// a multiple of eight.
fn walk_misses_by_rule(along: Along, n: usize, lines: usize) -> usize {
    debug_assert!(n.is_multiple_of(PER_LINE), "a row must be whole lines");
    if along == Along::Rows || n <= lines {
        n * n / PER_LINE
    } else {
        n * n
    }
}

/// The six orders the loops of C = A·B can be nested in, outermost first.
const ORDERS: [&str; 6] = ["ijk", "ikj", "jik", "jki", "kij", "kji"];

/// The letters of an order.
fn letters(order: &str) -> [u8; 3] {
    let bytes = order.as_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

/// The values of i, j and k when the loops, nested as `order` says, are
/// at `nest` (outermost first).
fn named(order: [u8; 3], nest: [usize; 3]) -> [usize; 3] {
    let mut ijk = [0; 3];
    for (value, letter) in nest.into_iter().zip(order) {
        ijk[usize::from(letter - b'i')] = value;
    }
    ijk
}

/// Runs the loops of an n × n multiply nested as `order` says, in tiles
/// of side `tile` (a tile as large as n is no blocking at all), and calls
/// `visit` with i, j and k for every run of the inner statement.
fn nest(order: [u8; 3], n: usize, tile: usize, mut visit: impl FnMut(usize, usize, usize)) {
    let tile = tile.clamp(1, n.max(1));
    for first in (0..n).step_by(tile) {
        for second in (0..n).step_by(tile) {
            for third in (0..n).step_by(tile) {
                for x in first..(first + tile).min(n) {
                    for y in second..(second + tile).min(n) {
                        for z in third..(third + tile).min(n) {
                            let [i, j, k] = named(order, [x, y, z]);
                            visit(i, j, k);
                        }
                    }
                }
            }
        }
    }
}

/// The misses of C = A·B for n × n matrices of `f64` through a cache of
/// `lines` lines. A, B and C lie one after another in memory, each
/// starting on a line, and every run of the inner statement reads
/// A[i][k], reads B[k][j] and updates C[i][j]: three accesses.
pub fn multiply_misses(order: &str, n: usize, tile: usize, lines: usize) -> usize {
    let size = (n * n).div_ceil(PER_LINE) * PER_LINE;
    let mut cache = Lru::new(lines, 3 * size / PER_LINE);
    nest(letters(order), n, tile, |i, j, k| {
        cache.touch(i * n + k);
        cache.touch(size + k * n + j);
        cache.touch(2 * size + i * n + j);
    });
    cache.misses
}

// An array walked by rows or by columns through a small cache.

/// An n × n array of doubles walked through a cache of a few lines.
#[derive(Clone, Debug)]
pub struct WalkSim {
    along: Along,
    /// The side of the array: 4, 8, 12 or 16.
    n: usize,
    /// How many lines the cache holds: 2, 4, 8, 16 or 32.
    lines: usize,
    cache: Lru,
    /// How many accesses are done.
    at: usize,
    /// What reading each element gave: a hit or a miss.
    marks: Vec<Option<bool>>,
    playing: bool,
}

impl WalkSim {
    /// `order` is `row` or `col`, `n` the side of the array (4 to 16 in
    /// fours) and `lines` the size of the cache (2 to 32, a power of
    /// two).
    pub fn new(spec: &FigureSpec) -> Self {
        let along = if spec.text("order", "row") == "col" {
            Along::Columns
        } else {
            Along::Rows
        };
        let n = whole(spec, "n", 16, (4, 16)) / 4 * 4;
        let lines = 1 << whole(spec, "lines", 8, (2, 32)).ilog2();
        let mut me = Self {
            along,
            n,
            lines,
            cache: Lru::new(lines, 1),
            at: 0,
            marks: Vec::new(),
            playing: false,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.cache = Lru::new(self.lines, self.total().div_ceil(PER_LINE));
        self.at = 0;
        self.marks = vec![None; self.total()];
        self.playing = false;
    }

    fn total(&self) -> usize {
        self.n * self.n
    }

    fn done(&self) -> bool {
        self.at >= self.total()
    }

    fn misses(&self) -> usize {
        self.cache.misses
    }

    /// The miss rate so far, in percent.
    fn rate(&self) -> f64 {
        if self.at == 0 {
            0.0
        } else {
            100.0 * self.misses() as f64 / self.at as f64
        }
    }

    /// What the row walk of this array costs through this cache.
    fn by_rows(&self) -> usize {
        walk_misses(Along::Rows, self.n, self.lines)
    }

    fn step(&mut self) {
        if self.done() {
            return;
        }
        let element = walk_element(self.along, self.n, self.at);
        let hit = self.cache.touch(element);
        self.marks[element] = Some(hit);
        self.at += 1;
        if self.done() {
            self.playing = false;
        }
    }

    /// How far one step of the walk moves, in words.
    fn stride(&self) -> String {
        match self.along {
            Along::Rows => "a step moves 8 bytes: 8 steps to a line".to_owned(),
            Along::Columns => {
                let step = self.n * ELEMENT;
                if step >= LINE {
                    format!("a step moves {step} bytes: a new line every time")
                } else {
                    format!(
                        "a step moves {step} bytes: a new line every {} steps",
                        LINE / step
                    )
                }
            }
        }
    }

    fn draw_array(&self, svg: &mut Svg) {
        let n = self.n;
        let cell = (208.0 / n as f64).min(26.0);
        let side = cell * n as f64;
        let (left, top) = (8.0 + (208.0 - side) / 2.0, 24.0 + (208.0 - side) / 2.0);
        svg.text(
            (112.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!("{n} × {n} doubles, stored row by row"),
        );
        for element in 0..self.total() {
            let (row, col) = (element / n, element % n);
            let (x, y) = (left + col as f64 * cell, top + row as f64 * cell);
            let class = match self.marks[element] {
                Some(true) => "lf-fill-good",
                Some(false) => "lf-fill-bad",
                None if (element / PER_LINE).is_multiple_of(2) => "lf-box",
                None => "lf-soft",
            };
            svg.rect((x + 0.5, y + 0.5, cell - 1.0, cell - 1.0), 2.0, class);
            if self.marks[element] == Some(false) {
                svg.circle(
                    (x + cell / 2.0, y + cell / 2.0),
                    (cell / 6.0).max(2.0),
                    "lf-dot",
                );
            }
        }
        svg.text(
            (112.0, 248.0),
            "lf-mid lf-small lf-muted",
            "dot = miss · no dot = hit · shades = lines",
        );
    }

    fn draw_cache(&self, svg: &mut Svg) {
        let (left, top) = (224.0, 24.0);
        svg.text(
            (309.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!("cache: {} lines of 8 doubles", self.lines),
        );
        let held = self.cache.lines();
        for slot in 0..self.lines {
            let (x, y) = (
                left + (slot % 4) as f64 * 43.0,
                top + (slot / 4) as f64 * 22.0,
            );
            match held.get(slot) {
                Some(line) => {
                    svg.rect((x, y, 41.0, 20.0), 3.0, "lf-c2");
                    svg.text(
                        (x + 20.5, y + 13.5),
                        "lf-mid lf-tiny",
                        &format!("line {line}"),
                    );
                }
                None => {
                    svg.rect((x, y, 41.0, 20.0), 3.0, "lf-box");
                    svg.text((x + 20.5, y + 13.5), "lf-mid lf-tiny lf-muted", "empty");
                }
            }
        }
        let rows = self.lines.div_ceil(4);
        svg.text(
            (309.0, top + rows as f64 * 22.0 + 12.0),
            "lf-mid lf-small lf-muted",
            "oldest first: it goes next",
        );
    }
}

impl Figure for WalkSim {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_array(&mut svg);
        self.draw_cache(&mut svg);
        let counts = if self.at == 0 {
            format!("0 of {} accesses done", self.total())
        } else {
            format!(
                "{} in {} · {}%",
                counted(self.misses(), "miss", "misses"),
                counted(self.at, "access", "accesses"),
                tidy(self.rate(), 1)
            )
        };
        svg.text((200.0, 272.0), "lf-mid lf-big", &counts);
        svg.text((200.0, 291.0), "lf-mid lf-small", &self.stride());
        if self.along == Along::Columns {
            svg.text(
                (309.0, 248.0),
                "lf-mid lf-small",
                &format!(
                    "the row walk: {}",
                    counted(self.by_rows(), "miss", "misses")
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Walk",
                &["By rows", "By columns"],
                usize::from(self.along == Along::Columns),
            ),
            slider(
                "n",
                "Array",
                (4.0, 16.0, 4.0),
                self.n as f64,
                format!("{0} × {0}", self.n),
            ),
            slider(
                "cache",
                "Cache",
                (1.0, 5.0, 1.0),
                f64::from(self.lines.ilog2()),
                format!(
                    "{} lines ({})",
                    self.lines,
                    bytes((self.lines * LINE) as f64)
                ),
            ),
            button(
                "play",
                if self.done() {
                    "Start again"
                } else if self.playing {
                    "Pause"
                } else {
                    "Play"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(order) = action.picked("order") {
            self.along = if order == 0 {
                Along::Rows
            } else {
                Along::Columns
            };
            self.reset();
        }
        if let Some(n) = action.set("n") {
            self.n = stop(n / 4.0, 1, 4) * 4;
            self.reset();
        }
        if let Some(cache) = action.set("cache") {
            self.lines = 1 << stop(cache, 1, 5);
            self.reset();
        }
        match action {
            Action::Press(id) if id == "play" => {
                if self.done() {
                    self.reset();
                } else {
                    self.playing = !self.playing;
                }
            }
            // One row or one column a tick.
            Action::Tick if self.playing => {
                for _ in 0..self.n {
                    self.step();
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!(
            "The {0} × {0} array of doubles walked {1} through a cache of {2} lines",
            self.n,
            self.along.name(),
            self.lines
        );
        let rows = if self.along == Along::Columns {
            format!(
                "; by rows the same array misses {}",
                counted(self.by_rows(), "time", "times")
            )
        } else {
            String::new()
        };
        if self.at == 0 {
            return format!(
                "{setting}: none of the {} accesses done yet{rows}.",
                self.total()
            );
        }
        format!(
            "{setting}: {} of {} accesses done, {} and {}, a miss rate of {}%{rows}.",
            self.at,
            self.total(),
            counted(self.misses(), "miss", "misses"),
            counted(self.at - self.misses(), "hit", "hits"),
            tidy(self.rate(), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "order" => want == self.along.key(),
            "n" => want.parse() == Ok(self.n),
            "lines" => want.parse() == Ok(self.lines),
            "done" => (want == "1") == self.done(),
            "at" => want.parse() == Ok(self.at),
            "misses" => want.parse() == Ok(self.misses()),
            // The whole walk cost what the row walk costs.
            "same" => (want == "1") == (self.done() && self.misses() == self.by_rows()),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(350)
    }
}

// A NumPy view: one buffer, a shape and strides.

/// Whether a walk of a view in index order is a walk of memory in order,
/// by NumPy's rule: taking the axes from the last to the first
/// (`row_major`, C order) or from the first to the last (F order), each
/// stride must be the element's size times the lengths of the axes
/// already taken. An axis of length 1 is never stepped along, so its
/// stride does not count.
fn contiguous(shape: [usize; 2], strides: [usize; 2], row_major: bool) -> bool {
    let axes = if row_major { [1, 0] } else { [0, 1] };
    let mut expect = ELEMENT;
    for axis in axes {
        if shape[axis] != 1 && strides[axis] != expect {
            return false;
        }
        expect *= shape[axis];
    }
    true
}

/// A two-dimensional NumPy array of `f64` as NumPy holds it: a buffer,
/// and a shape and strides that say how to read it.
#[derive(Clone, Debug)]
pub struct Strides {
    /// The shape it starts with.
    start: [usize; 2],
    /// The values in the buffer, in memory order.
    buffer: Vec<usize>,
    shape: [usize; 2],
    /// The bytes one step along each axis moves.
    strides: [usize; 2],
    /// The name of the array that owns the buffer, and how it was made.
    owner: char,
    made: String,
    /// The view, as NumPy writes it.
    expr: String,
    /// What the last press did.
    note: String,
}

impl Strides {
    /// `rows` and `cols` (2 to 4 each) are the shape it starts with.
    pub fn new(spec: &FigureSpec) -> Self {
        let start = [
            whole(spec, "rows", 4, (2, 4)),
            whole(spec, "cols", 4, (2, 4)),
        ];
        let mut me = Self {
            start,
            buffer: Vec::new(),
            shape: start,
            strides: [0; 2],
            owner: 'a',
            made: String::new(),
            expr: String::new(),
            note: String::new(),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        let [rows, cols] = self.start;
        self.buffer = (0..rows * cols).collect();
        self.shape = self.start;
        self.strides = [cols * ELEMENT, ELEMENT];
        self.owner = 'a';
        self.made = format!("np.arange({}.0).reshape({rows}, {cols})", rows * cols);
        self.expr = "a".to_owned();
        self.note = "a fresh array: row-major, and it uses its whole buffer".to_owned();
    }

    /// Where in the buffer the view's element in `row` and `col` is, in
    /// bytes from the start.
    fn offset(&self, row: usize, col: usize) -> usize {
        row * self.strides[0] + col * self.strides[1]
    }

    /// The byte offsets the view reads, in index order.
    fn offsets(&self) -> Vec<usize> {
        (0..self.shape[0])
            .flat_map(|row| (0..self.shape[1]).map(move |col| (row, col)))
            .map(|(row, col)| self.offset(row, col))
            .collect()
    }

    fn c_contiguous(&self) -> bool {
        contiguous(self.shape, self.strides, true)
    }

    fn f_contiguous(&self) -> bool {
        contiguous(self.shape, self.strides, false)
    }

    /// `.T`: the axes change places, and nothing else.
    fn transpose(&mut self) {
        self.shape.reverse();
        self.strides.reverse();
        // Twice is the view it started from.
        match self.expr.strip_suffix(".T") {
            Some(before) => self.expr = before.to_owned(),
            None => self.expr.push_str(".T"),
        }
        self.note = "transposed: shape and strides swapped, no data moved".to_owned();
    }

    /// `[::2]`: every second row.
    fn every_second(&mut self) {
        if self.shape[0] < 2 {
            return;
        }
        self.shape[0] = self.shape[0].div_ceil(2);
        self.strides[0] *= 2;
        self.expr.push_str("[::2]");
        self.note = "every second row: the row stride doubled, no data moved".to_owned();
    }

    /// `np.ascontiguousarray`: the same array when it is C-contiguous
    /// already, or else a row-major copy in a buffer of its own.
    fn copy(&mut self) {
        if self.c_contiguous() {
            self.note = "already C-contiguous: no copy, the same array comes back".to_owned();
            return;
        }
        let values: Vec<usize> = self
            .offsets()
            .into_iter()
            .map(|offset| self.buffer[offset / ELEMENT])
            .collect();
        self.owner = match self.owner {
            'a'..='y' => char::from(self.owner as u8 + 1),
            _ => 'a',
        };
        self.made = format!("np.ascontiguousarray({})", self.expr);
        self.expr = self.owner.to_string();
        self.strides = [self.shape[1] * ELEMENT, ELEMENT];
        self.note = format!(
            "copied {} into a new buffer of {} bytes, row-major",
            counted(values.len(), "value", "values"),
            values.len() * ELEMENT
        );
        self.buffer = values;
    }

    /// The first few bytes the view reads, as a list in words.
    fn reads(&self) -> String {
        let offsets = self.offsets();
        let shown: Vec<String> = offsets.iter().take(6).map(usize::to_string).collect();
        if offsets.len() > shown.len() {
            format!("{}, …", shown.join(", "))
        } else {
            shown.join(", ")
        }
    }

    fn draw_buffer(&self, svg: &mut Svg) {
        let used: Vec<usize> = self.offsets().iter().map(|o| o / ELEMENT).collect();
        svg.text(
            (8.0, 58.0),
            "lf-small lf-muted",
            &format!(
                "{}'s buffer: {} doubles, {} bytes, in memory order",
                self.owner,
                self.buffer.len(),
                self.buffer.len() * ELEMENT
            ),
        );
        for (at, value) in self.buffer.iter().enumerate() {
            let x = 8.0 + at as f64 * 24.0;
            let is_used = used.contains(&at);
            svg.rect(
                (x + 1.0, 64.0, 22.0, 24.0),
                3.0,
                if is_used { "lf-c1" } else { "lf-box" },
            );
            svg.text(
                (x + 12.0, 80.5),
                if is_used {
                    "lf-mid lf-small"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &value.to_string(),
            );
            if at % 4 == 0 {
                svg.text(
                    (x + 12.0, 101.0),
                    "lf-mid lf-tiny lf-muted",
                    &format!("byte {}", at * ELEMENT),
                );
            }
        }
    }

    fn draw_view(&self, svg: &mut Svg) {
        let [rows, cols] = self.shape;
        let (left, top, wide, high) = (30.0, 146.0, 34.0, 28.0);
        svg.text(
            (8.0, 124.0),
            "lf-small lf-muted",
            &format!("the view, shape ({rows}, {cols}): each cell shows the value it reads"),
        );
        let right = left + cols as f64 * wide;
        let bottom = top + rows as f64 * high;
        svg.arrow((left, 139.0), (right, 139.0), "lf-line lf-thin");
        svg.text(
            (right + 4.0, 142.5),
            "lf-tiny",
            &format!("+{} B", self.strides[1]),
        );
        svg.arrow((20.0, top), (20.0, bottom), "lf-line lf-thin");
        svg.text(
            (20.0, bottom + 11.0),
            "lf-mid lf-tiny",
            &format!("+{} B", self.strides[0]),
        );
        for row in 0..rows {
            for col in 0..cols {
                let (x, y) = (left + col as f64 * wide, top + row as f64 * high);
                svg.rect((x + 1.0, y + 1.0, wide - 2.0, high - 2.0), 3.0, "lf-c1");
                svg.text(
                    (x + wide / 2.0, y + high / 2.0 + 4.5),
                    "lf-mid",
                    &self.buffer[self.offset(row, col) / ELEMENT].to_string(),
                );
            }
        }
    }

    fn draw_facts(&self, svg: &mut Svg) {
        let [rows, cols] = self.shape;
        let [down, right] = self.strides;
        let x = 210.0;
        svg.text((x, 152.0), "lf-mono", &format!("shape ({rows}, {cols})"));
        svg.text(
            (x, 172.0),
            "lf-mono lf-bold",
            &format!("strides ({down}, {right})"),
        );
        svg.text(
            (x, 191.0),
            "lf-small",
            &format!("a row down: +{down} bytes"),
        );
        svg.text(
            (x, 206.0),
            "lf-small",
            &format!("a column right: +{right} bytes"),
        );
        for (y, name, holds) in [
            (227.0, "C_CONTIGUOUS", self.c_contiguous()),
            (242.0, "F_CONTIGUOUS", self.f_contiguous()),
        ] {
            svg.text(
                (x, y),
                if holds {
                    "lf-mono lf-small lf-good"
                } else {
                    "lf-mono lf-small lf-muted"
                },
                &format!("{name} {}", if holds { "True" } else { "False" }),
            );
        }
        svg.text(
            (x, 261.0),
            "lf-small",
            &format!(
                "reads {} of the buffer's {}",
                rows * cols,
                counted(self.buffer.len(), "value", "values")
            ),
        );
    }
}

impl Figure for Strides {
    fn size(&self) -> (u32, u32) {
        (400, 308)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-mono lf-small",
            &format!("{} = {}", self.owner, self.made),
        );
        svg.text((8.0, 37.0), "lf-small lf-muted", "the view:");
        svg.text((62.0, 37.0), "lf-mono lf-bold", &self.expr);
        self.draw_buffer(&mut svg);
        self.draw_view(&mut svg);
        self.draw_facts(&mut svg);
        svg.text(
            (200.0, 285.0),
            "lf-mid lf-small",
            &format!("index order reads bytes {}", self.reads()),
        );
        svg.text((200.0, 301.0), "lf-mid lf-small lf-accent", &self.note);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("t", ".T", true),
            button("step", "[::2]", self.shape[0] > 1),
            button("copy", "ascontiguousarray", true),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("t") => self.transpose(),
            Some("step") => self.every_second(),
            Some("copy") => self.copy(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let order = match (self.c_contiguous(), self.f_contiguous()) {
            (true, true) => "both C- and F-contiguous",
            (true, false) => "C-contiguous",
            (false, true) => "F-contiguous",
            (false, false) => "neither C- nor F-contiguous",
        };
        format!(
            "{} has shape ({}, {}) and strides ({}, {}) on {}'s buffer of {} bytes: it is {order}, and read in index order it visits bytes {}.",
            self.expr,
            self.shape[0],
            self.shape[1],
            self.strides[0],
            self.strides[1],
            self.owner,
            self.buffer.len() * ELEMENT,
            self.reads().replace(", …", " and so on"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let pair = |values: [usize; 2]| format!("{},{}", values[0], values[1]);
        all_wanted(goal, |key, want| match key {
            "shape" => want == pair(self.shape),
            "strides" => want == pair(self.strides),
            "c" => (want == "1") == self.c_contiguous(),
            "f" => (want == "1") == self.f_contiguous(),
            "copied" => (want == "1") == (self.owner != 'a'),
            "size" => want.parse() == Ok(self.buffer.len()),
            _ => false,
        })
    }
}

// The six loop orders of a matrix multiply.

/// How far an access moves from one inner iteration to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stride {
    /// The same element again.
    Same,
    /// The next element of the row: 8 bytes.
    Next,
    /// The same column of the next row: 8·n bytes.
    Row,
}

/// The three matrices of C = A·B as the figure shows them: the name, and
/// the loop indices of its row and of its column.
const MATRICES: [(&str, u8, u8); 3] = [("C", b'i', b'j'), ("A", b'i', b'k'), ("B", b'k', b'j')];

/// The stride, in the inner loop of `order`, of a matrix indexed by the
/// loop indices `row` and `col`.
fn inner_stride(order: &str, row: u8, col: u8) -> Stride {
    let inner = letters(order)[2];
    if inner == col {
        Stride::Next
    } else if inner == row {
        Stride::Row
    } else {
        Stride::Same
    }
}

/// How many of the three matrices move a whole row per inner iteration.
fn strided(order: &str) -> usize {
    MATRICES
        .iter()
        .filter(|(_, row, col)| inner_stride(order, *row, *col) == Stride::Row)
        .count()
}

/// The size the figure's miss count is modelled at: matrices of this
/// side, through a cache of this many lines.
const MODEL_N: usize = 32;
const MODEL_LINES: usize = 32;

/// C = A·B on small grids, one inner iteration at a time, in any of the
/// six loop orders.
#[derive(Clone, Debug)]
pub struct Orders {
    /// Which of [`ORDERS`].
    order: usize,
    /// The side of the matrices drawn: 3, 4 or 5.
    n: usize,
    /// How many inner iterations are done.
    at: usize,
    playing: bool,
    /// The misses of this order in the model.
    model: usize,
}

impl Orders {
    /// `order` is one of the six orders (`ijk` to `kji`) and `n` the side
    /// of the matrices drawn (3 to 5).
    pub fn new(spec: &FigureSpec) -> Self {
        let order = ORDERS
            .iter()
            .position(|o| *o == spec.text("order", "ijk"))
            .unwrap_or(0);
        let mut me = Self {
            order,
            n: whole(spec, "n", 4, (3, 5)),
            at: 0,
            playing: false,
            model: 0,
        };
        me.choose(order);
        me
    }

    fn choose(&mut self, order: usize) {
        self.order = order.min(ORDERS.len() - 1);
        self.at = 0;
        self.playing = false;
        self.model = multiply_misses(self.name(), MODEL_N, MODEL_N, MODEL_LINES);
    }

    fn name(&self) -> &'static str {
        ORDERS[self.order]
    }

    fn total(&self) -> usize {
        self.n.pow(3)
    }

    fn done(&self) -> bool {
        self.at >= self.total()
    }

    /// The values of i, j and k in inner iteration `at` (from 0).
    fn indices(&self, at: usize) -> [usize; 3] {
        let n = self.n;
        named(letters(self.name()), [at / (n * n), at / n % n, at % n])
    }

    /// The cell of a matrix indexed by `row` and `col` that inner
    /// iteration `at` touches.
    fn cell(&self, at: usize, row: u8, col: u8) -> (usize, usize) {
        let ijk = self.indices(at);
        (ijk[usize::from(row - b'i')], ijk[usize::from(col - b'i')])
    }

    /// The inner iterations of the run of the inner loop that is under
    /// way (or has just ended).
    fn run(&self) -> std::ops::Range<usize> {
        if self.at == 0 {
            return 0..0;
        }
        (self.at - 1) / self.n * self.n..self.at
    }

    fn step(&mut self) {
        if !self.done() {
            self.at += 1;
        }
        // Playing stops by itself after each pass of the middle loop.
        if self.done() || self.at.is_multiple_of(self.n * self.n) {
            self.playing = false;
        }
    }

    fn draw_matrix(&self, svg: &mut Svg, at: usize, left: f64) {
        let (name, row, col) = MATRICES[at];
        let n = self.n;
        let top = 64.0;
        let cell = (104.0 / n as f64).floor();
        let side = cell * n as f64;
        let x0 = left + (104.0 - side) / 2.0;
        let (r, c) = (char::from(row), char::from(col));
        svg.text(
            (left + 52.0, 56.0),
            "lf-mid lf-small",
            &format!(
                "{name}[{r}][{c}]: {}",
                if name == "C" { "written" } else { "read" }
            ),
        );
        let touched: Vec<(usize, usize)> =
            self.run().map(|step| self.cell(step, row, col)).collect();
        let stride = inner_stride(self.name(), row, col);
        let tint = ["lf-c1", "lf-c2", "lf-c3"][at];
        for y in 0..n {
            for x in 0..n {
                let times = touched.iter().filter(|t| **t == (y, x)).count();
                let class = if touched.last() == Some(&(y, x)) {
                    format!("{tint} lf-flash")
                } else if times > 0 {
                    tint.to_owned()
                } else {
                    "lf-box".to_owned()
                };
                let (px, py) = (x0 + x as f64 * cell, top + y as f64 * cell);
                svg.rect((px + 1.0, py + 1.0, cell - 2.0, cell - 2.0), 3.0, &class);
                if times > 0 {
                    // The place in the run when each cell is touched
                    // once; how many times when one cell takes them all.
                    let label = if stride == Stride::Same {
                        format!("×{times}")
                    } else {
                        let place = touched.iter().position(|t| *t == (y, x)).unwrap_or(0);
                        (place + 1).to_string()
                    };
                    svg.text(
                        (px + cell / 2.0, py + cell / 2.0 + 4.0),
                        "lf-mid lf-small",
                        &label,
                    );
                }
            }
        }
        let (title, what, class) = match stride {
            Stride::Same => (
                "stride 0".to_owned(),
                "the same element".to_owned(),
                "lf-good",
            ),
            Stride::Next => (
                "stride 1".to_owned(),
                "next door: +8 bytes".to_owned(),
                "lf-good",
            ),
            Stride::Row => (
                format!("stride n = {n}"),
                format!("a row on: +{} bytes", n * ELEMENT),
                "lf-bad",
            ),
        };
        svg.text(
            (left + 52.0, 186.0),
            &format!("lf-mid lf-small lf-bold {class}"),
            &title,
        );
        svg.text((left + 52.0, 201.0), "lf-mid lf-small", &what);
    }
}

impl Figure for Orders {
    fn size(&self) -> (u32, u32) {
        (400, 284)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let [a, b, c] = letters(self.name()).map(char::from);
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-mono lf-small",
            &format!("for {a} {{ for {b} {{ for {c} {{ … }} }} }}"),
        );
        svg.text(
            (200.0, 36.0),
            "lf-mid lf-mono",
            "C[i][j] += A[i][k] * B[k][j]",
        );
        for (at, left) in [16.0, 148.0, 280.0].into_iter().enumerate() {
            self.draw_matrix(&mut svg, at, left);
        }
        svg.text((134.0, 122.0), "lf-mid lf-big", "+=");
        svg.text((266.0, 122.0), "lf-mid lf-big", "×");
        let progress = if self.at == 0 {
            format!("the inner loop runs over {c}: press Step")
        } else {
            let [i, j, k] = self.indices(self.at - 1);
            format!(
                "inner iteration {} of {} · i = {i}, j = {j}, k = {k}",
                self.at,
                self.total()
            )
        };
        svg.text((200.0, 226.0), "lf-mid", &progress);
        svg.text(
            (200.0, 250.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "model: {MODEL_N} × {MODEL_N} matrices through a cache of {MODEL_LINES} lines"
            ),
        );
        svg.text(
            (200.0, 270.0),
            "lf-mid lf-bold",
            &format!(
                "{} misses in {} accesses",
                count(self.model),
                count(3 * MODEL_N.pow(3))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("order", "Loops, outermost first", &ORDERS, self.order),
            button("step", "Step", !self.done()),
            button(
                "play",
                if self.done() {
                    "Start again"
                } else if self.playing {
                    "Pause"
                } else {
                    "Play"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(order) = action.picked("order") {
            self.choose(order);
        }
        match action {
            Action::Press(id) if id == "step" => {
                self.step();
                self.playing = false;
            }
            Action::Press(id) if id == "play" => {
                if self.done() {
                    self.at = 0;
                } else {
                    self.playing = !self.playing;
                }
            }
            Action::Tick if self.playing => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let [a, b, c] = letters(self.name()).map(char::from);
        let moves = |at: usize| {
            let (_, row, col) = MATRICES[at];
            match inner_stride(self.name(), row, col) {
                Stride::Same => "stays on one element",
                Stride::Next => "moves to the next element",
                Stride::Row => "jumps a whole row",
            }
        };
        let progress = if self.at == 0 {
            "no inner iteration is done yet".to_owned()
        } else {
            format!("{} of {} inner iterations are done", self.at, self.total())
        };
        format!(
            "With the loops nested {a}, {b}, {c} the inner loop runs over {c}: C[i][j] {}, A[i][k] {} and B[k][j] {}; {progress}, and in the model ({MODEL_N} × {MODEL_N} matrices, a cache of {MODEL_LINES} lines) this order misses {} times in {} accesses.",
            moves(0),
            moves(1),
            moves(2),
            count(self.model),
            count(3 * MODEL_N.pow(3)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "order" => want == self.name(),
            "inner" => want.as_bytes() == [letters(self.name())[2]],
            "strided" => want.parse() == Ok(strided(self.name())),
            "at" => want.parse() == Ok(self.at),
            "done" => (want == "1") == self.done(),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(300)
    }
}

// The misses of a blocked multiply against the tile size.

/// The side of the matrices the blocked multiply is traced for.
const BLOCK_N: usize = 32;
/// The caches the figure offers, in lines.
const CACHES: [usize; 3] = [16, 32, 64];

/// The misses of the blocked multiply (loops nested i, k, j, tiles and
/// all) for every tile side from 1 to [`BLOCK_N`], through the cache
/// numbered `cache` of [`CACHES`]. A curve is three million accesses of
/// the model, so each is worked out once and kept.
fn block_curve(cache: usize) -> &'static [usize] {
    static CURVES: [OnceLock<Vec<usize>>; CACHES.len()] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let cache = cache.min(CACHES.len() - 1);
    CURVES[cache].get_or_init(|| {
        (1..=BLOCK_N)
            .map(|tile| multiply_misses("ikj", BLOCK_N, tile, CACHES[cache]))
            .collect()
    })
}

/// A blocked multiply traced through a small cache for every tile size.
#[derive(Clone, Debug)]
pub struct Blocks {
    /// Which of [`CACHES`].
    cache: usize,
    /// The tile side chosen.
    tile: usize,
    /// The misses for each tile side, from 1.
    curve: &'static [usize],
}

impl Blocks {
    /// `b` is the tile side (1 to 32) and `lines` the cache (16, 32 or
    /// 64 lines).
    pub fn new(spec: &FigureSpec) -> Self {
        let lines = whole(spec, "lines", 32, (16, 64));
        let cache = CACHES.iter().position(|c| *c >= lines).unwrap_or(1);
        Self {
            cache,
            tile: whole(spec, "b", BLOCK_N, (1, BLOCK_N)),
            curve: block_curve(cache),
        }
    }

    fn lines(&self) -> usize {
        CACHES[self.cache]
    }

    /// The cache's size in bytes.
    fn capacity(&self) -> usize {
        self.lines() * LINE
    }

    fn misses(&self) -> usize {
        self.curve[self.tile - 1]
    }

    /// The misses with one tile as large as the matrix: no blocking.
    fn plain(&self) -> usize {
        self.curve[BLOCK_N - 1]
    }

    fn is_best(&self) -> bool {
        self.curve.iter().min() == Some(&self.misses())
    }

    /// The bytes of the three tiles in use.
    fn tiles(&self) -> usize {
        3 * self.tile * self.tile * ELEMENT
    }

    fn fits(&self) -> bool {
        self.tiles() <= self.capacity()
    }

    /// The count against no blocking, in words.
    fn against_plain(&self) -> String {
        let (now, plain) = (self.misses() as f64, self.plain() as f64);
        if self.tile == BLOCK_N {
            "the tile is the whole matrix, so nothing is blocked".to_owned()
        } else if self.misses() < self.plain() {
            format!(
                "{} times fewer misses than not blocked",
                tidy(plain / now, 1)
            )
        } else if self.misses() == self.plain() {
            "as many misses as not blocked".to_owned()
        } else {
            format!(
                "{} times more misses than not blocked",
                tidy(now / plain, 1)
            )
        }
    }

    fn draw_chart(&self, svg: &mut Svg) {
        let (left, right, top, bottom) = (46.0, 390.0, 34.0, 200.0);
        let highest = self.curve.iter().max().copied().unwrap_or(1);
        let ceiling = highest.div_ceil(1000) * 1000;
        let x = |tile: usize| left + (tile - 1) as f64 * (right - left) / (BLOCK_N - 1) as f64;
        let y = |misses: usize| bottom - (bottom - top) * misses as f64 / ceiling as f64;
        svg.line((left, bottom), (right, bottom), "lf-rule");
        svg.line((left, top), (left, bottom), "lf-rule");
        svg.text(
            (8.0, 28.0),
            "lf-tiny lf-muted",
            &format!("misses in {} accesses", count(3 * BLOCK_N.pow(3))),
        );
        svg.text(
            (left - 4.0, top + 4.0),
            "lf-end lf-tiny lf-muted",
            &count(ceiling),
        );
        svg.text((left - 4.0, bottom + 3.0), "lf-end lf-tiny lf-muted", "0");
        // No blocking, and the largest tile the rule allows.
        let plain = y(self.plain());
        svg.line((left, plain), (right, plain), "lf-line lf-thin lf-dash");
        let rule = x(rule_tile(self.capacity()).clamp(1, BLOCK_N));
        svg.line(
            (rule, top),
            (rule, bottom),
            "lf-accent-line lf-thin lf-dash",
        );
        let path: Vec<String> = self
            .curve
            .iter()
            .enumerate()
            .map(|(at, misses)| {
                format!(
                    "{}{:.1} {:.1}",
                    if at == 0 { "M" } else { "L" },
                    x(at + 1),
                    y(*misses)
                )
            })
            .collect();
        svg.path(&path.join(" "), "lf-line lf-none");
        for (at, misses) in self.curve.iter().enumerate() {
            svg.circle((x(at + 1), y(*misses)), 2.5, "lf-dot");
        }
        let (px, py) = (x(self.tile), y(self.misses()));
        svg.circle((px, py), 6.0, "lf-fill-accent");
        svg.text(
            (
                px.clamp(left + 14.0, right - 14.0),
                (py - 10.0).max(top - 4.0),
            ),
            "lf-mid lf-small lf-bold",
            &count(self.misses()),
        );
        for tile in [1, 4, 8, 12, 16, 20, 24, 28, 32] {
            svg.text(
                (x(tile), bottom + 14.0),
                "lf-mid lf-tiny lf-muted",
                &tile.to_string(),
            );
        }
        svg.text(
            (200.0, 231.0),
            "lf-mid lf-small lf-muted",
            "tile side b, in doubles",
        );
        svg.text(
            (200.0, 246.0),
            "lf-mid lf-tiny lf-muted",
            &format!(
                "dashed across: not blocked ({}) · dashed up: three tiles fit to b = {}",
                count(self.plain()),
                rule_tile(self.capacity())
            ),
        );
    }
}

impl Figure for Blocks {
    fn size(&self) -> (u32, u32) {
        (400, 314)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{BLOCK_N} × {BLOCK_N} doubles, tile by tile, through {} lines ({})",
                self.lines(),
                bytes(self.capacity() as f64)
            ),
        );
        self.draw_chart(&mut svg);
        svg.text(
            (200.0, 270.0),
            "lf-mid lf-big",
            &format!(
                "b = {}: {} {}",
                self.tile,
                count(self.misses()),
                if self.misses() == 1 { "miss" } else { "misses" }
            ),
        );
        let (verdict, class) = if self.fits() {
            ("they fit in", "lf-mid lf-small lf-good")
        } else {
            ("more than the cache's", "lf-mid lf-small lf-bad")
        };
        svg.text(
            (200.0, 289.0),
            class,
            &format!(
                "three {0} × {0} tiles take {1} bytes: {verdict} {2}",
                self.tile,
                count(self.tiles()),
                count(self.capacity())
            ),
        );
        svg.text(
            (200.0, 305.0),
            "lf-mid lf-small lf-muted",
            &self.against_plain(),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "b",
                "Tile side b",
                (1.0, BLOCK_N as f64, 1.0),
                self.tile as f64,
                format!("{0} × {0}", self.tile),
            ),
            pick("cache", "Cache", &["1 KiB", "2 KiB", "4 KiB"], self.cache),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(tile) = action.set("b") {
            self.tile = stop(tile, 1, BLOCK_N);
        }
        if let Some(cache) = action.picked("cache") {
            self.cache = cache.min(CACHES.len() - 1);
            self.curve = block_curve(self.cache);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With tiles of {0} × {0} the multiply of two {BLOCK_N} × {BLOCK_N} matrices misses {1} times in {2} accesses through a cache of {3} lines ({4}), and {5}; three tiles take {6} bytes, which {7}, and the rule 3·b²·8 ≤ {8} allows b up to {9}.",
            self.tile,
            count(self.misses()),
            count(3 * BLOCK_N.pow(3)),
            self.lines(),
            bytes(self.capacity() as f64),
            self.against_plain(),
            count(self.tiles()),
            if self.fits() {
                "fits"
            } else {
                "is more than the cache holds"
            },
            count(self.capacity()),
            rule_tile(self.capacity()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "best" => (want == "1") == self.is_best(),
            "b" => want.parse() == Ok(self.tile),
            "lines" => want.parse() == Ok(self.lines()),
            "fits" => (want == "1") == self.fits(),
            "misses" => want.parse() == Ok(self.misses()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// Plays a figure until it stops by itself.
    fn play(figure: &mut dyn Figure) {
        figure.act(&press("play"));
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 1000, "it never stops");
        }
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("performance.loops.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("performance.loops.{key}");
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

    /// Every word of the lesson: its text, captions, prompts, hints and
    /// explanations.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|step| match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.hint, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    // The three functions as the lesson prints them.

    fn multiply_ijk(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
        for i in 0..n {
            for j in 0..n {
                let mut sum = 0.0;
                for k in 0..n {
                    sum += a[i * n + k] * b[k * n + j];
                }
                c[i * n + j] = sum;
            }
        }
    }

    fn multiply_ikj(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
        c.fill(0.0);
        for i in 0..n {
            let c_row = &mut c[i * n..(i + 1) * n];
            for k in 0..n {
                let a_ik = a[i * n + k];
                let b_row = &b[k * n..(k + 1) * n];
                for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                    *c_ij += a_ik * b_kj;
                }
            }
        }
    }

    fn multiply_blocked(a: &[f64], b: &[f64], c: &mut [f64], n: usize, tile: usize) {
        c.fill(0.0);
        for ii in (0..n).step_by(tile) {
            for kk in (0..n).step_by(tile) {
                for jj in (0..n).step_by(tile) {
                    let j_end = (jj + tile).min(n);
                    for i in ii..(ii + tile).min(n) {
                        let c_row = &mut c[i * n + jj..i * n + j_end];
                        for k in kk..(kk + tile).min(n) {
                            let a_ik = a[i * n + k];
                            let b_row = &b[k * n + jj..k * n + j_end];
                            for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                                *c_ij += a_ik * b_kj;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Two matrices of awkward fractions, so that the order of the
    /// additions would show in the last bits.
    fn samples(n: usize) -> (Vec<f64>, Vec<f64>) {
        let a = (0..n * n).map(|x| (x % 7) as f64 / 3.0 + 0.1).collect();
        let b = (0..n * n).map(|x| (x % 5) as f64 / 7.0 - 0.3).collect();
        (a, b)
    }

    #[test]
    fn the_least_recently_used_line_goes() {
        let mut cache = Lru::new(2, 8);
        assert!(!cache.touch(0), "nothing is held at the start");
        assert!(cache.touch(7), "the same line");
        assert!(!cache.touch(8));
        assert_eq!(cache.lines(), [0, 1]);
        // Using line 0 again makes line 1 the older.
        assert!(cache.touch(3));
        assert_eq!(cache.lines(), [1, 0]);
        assert!(!cache.touch(16), "a third line");
        assert_eq!(cache.lines(), [0, 2], "line 1 went");
        assert!(!cache.touch(8), "and is a miss again");
        assert_eq!(cache.lines(), [2, 1]);
        assert_eq!((cache.accesses, cache.misses), (6, 4));
        // One line: every change of line is a miss.
        let mut one = Lru::new(1, 4);
        assert_eq!(
            [0, 1, 8, 9, 0, 8].map(|element| one.touch(element)),
            [false, true, false, true, false, false]
        );
        assert_eq!(one.lines(), [1]);
    }

    /// By hand, for the first figure's 16 × 16 array: 256 doubles in 32
    /// lines, two lines to a row.
    ///
    /// By rows each line is read eight times running: 32 misses, with
    /// any cache.
    ///
    /// By columns, column 0 passes through lines 0, 2, … 30: sixteen of
    /// them. Eight lines of cache have lost line 0 when column 1 comes
    /// back to it, and so on for ever: 256. Sixteen lines keep the whole
    /// column: column 0 misses 16 times, columns 1 to 7 hit, column 8
    /// moves to lines 1, 3, … 31 and misses 16 times: 32. Fifteen lines
    /// are one too few: line 0 goes to make room for line 30, then line 2
    /// for line 0, and nothing is ever found again.
    #[test]
    fn the_walks_miss_as_a_hand_counts() {
        for lines in [2, 4, 8, 16, 32] {
            assert_eq!(walk_misses(Along::Rows, 16, lines), 32, "{lines}");
        }
        assert_eq!(walk_misses(Along::Columns, 16, 8), 256);
        assert_eq!(walk_misses(Along::Columns, 16, 15), 256);
        assert_eq!(walk_misses(Along::Columns, 16, 16), 32);
        assert_eq!(walk_misses(Along::Columns, 16, 32), 32);
        // 8 × 8: a row is one line, and a column passes through all 8.
        assert_eq!(walk_misses(Along::Rows, 8, 8), 8);
        assert_eq!(walk_misses(Along::Columns, 8, 8), 8);
        assert_eq!(walk_misses(Along::Columns, 8, 4), 64);
        // 4 × 4 is two lines: nothing can go wrong with two lines held.
        assert_eq!(walk_misses(Along::Columns, 4, 2), 2);
        // 12 × 12: a row is a line and a half, so the lines wrap round
        // the rows and each column passes through its own 12 of the 18.
        // Sixteen lines hold one column and still lose lines between
        // columns; all 18 must fit before the walks agree.
        assert_eq!(walk_misses(Along::Rows, 12, 8), 18);
        assert_eq!(walk_misses(Along::Columns, 12, 8), 144);
        assert_eq!(walk_misses(Along::Columns, 12, 16), 24);
        assert_eq!(walk_misses(Along::Columns, 12, 32), 18);
        // The walks read every element exactly once.
        for along in [Along::Rows, Along::Columns] {
            let mut seen: Vec<usize> = (0..144).map(|at| walk_element(along, 12, at)).collect();
            seen.sort_unstable();
            assert_eq!(seen, (0..144).collect::<Vec<_>>());
        }
        assert_eq!(
            [0, 1, 2].map(|at| walk_element(Along::Columns, 16, at)),
            [0, 16, 32]
        );
    }

    /// The rule the big question is answered by agrees with the model
    /// wherever a row is whole lines, and on the question's own matrix at
    /// a quarter of its side (the same regime: 1 024 lines to a column
    /// against 512 held).
    #[test]
    fn the_rule_for_a_walk_is_the_model() {
        for n in [8, 16, 24, 32, 64] {
            for lines in [2, 4, 8, 16, 32, 64, 128] {
                for along in [Along::Rows, Along::Columns] {
                    assert_eq!(
                        walk_misses(along, n, lines),
                        walk_misses_by_rule(along, n, lines),
                        "{along:?} {n} {lines}"
                    );
                }
            }
        }
        assert_eq!(walk_misses(Along::Columns, 1024, 512), 1024 * 1024);
        assert_eq!(walk_misses(Along::Rows, 1024, 512), 1024 * 1024 / 8);
        assert_eq!(walk_misses(Along::Columns, 1024, 1024), 1024 * 1024 / 8);
    }

    #[test]
    fn the_sums_of_the_lesson_are_right() {
        let lesson = loops();
        let text = words(&lesson);
        // The address of an element.
        assert_eq!(asked(&lesson, "address"), 16_040.0);
        assert_eq!((5 * 1000 + 2) * ELEMENT, 40_016);
        assert!(text.contains("16 040") && text.contains("40 016"));
        // The big matrix: its size, its rows, its pages and its lines.
        let n = 4096_usize;
        assert_eq!(n * n * ELEMENT, 128 << 20, "128 MiB");
        assert_eq!(n * ELEMENT, 32_768);
        assert_eq!(n * ELEMENT / 4096, 8, "pages to a row");
        assert_eq!(4096 / ELEMENT, 512, "elements to a page");
        assert_eq!((32 << 10) / LINE, 512, "lines in an L1 of 32 KiB");
        // One way of an 8-way L1 of 32 KiB, and rows that are a multiple
        // of it.
        assert_eq!((32 << 10) / 8, 4096);
        assert!((n * ELEMENT).is_multiple_of(4096));
        assert_eq!(asked(&lesson, "columns"), 16_777_216.0);
        assert_eq!(walk_misses_by_rule(Along::Rows, n, 512), 2_097_152);
        assert!(text.contains("16 777 216") && text.contains("2 097 152"));
        // The multiply at n = 2 048.
        assert_eq!(inner_iterations(2048), 8_589_934_592);
        assert!(text.contains("8 589 934 592"));
        assert!((asked(&lesson, "iterations") - 8.59).abs() < 0.01);
        assert_eq!(2048_u64 * 2048 * 8, 32 << 20, "B is 32 MiB");
        assert_eq!(2048_u64 * (32 << 20), 64 << 30, "64 GiB of traffic");
        // The tiles.
        assert_eq!((32 << 10) / 24, 1365);
        assert_eq!(rule_tile(32 << 10), 36);
        assert_eq!(asked(&lesson, "tile"), 209.0);
        assert_eq!((1 << 20) / 24, 43_690);
        assert!((43_690_f64.sqrt() - 209.02).abs() < 0.005);
        assert_eq!(3 * 209 * 209 * 8, 1_048_344);
        assert_eq!(3 * 210 * 210 * 8, 1_058_400);
        assert!(text.contains("1 048 344") && text.contains("1 058 400"));
        // The small caches of the last figure.
        assert_eq!(
            CACHES.map(|lines| rule_tile(lines * LINE)),
            [6, 9, 13],
            "what the rule allows"
        );
    }

    /// NumPy's own answers for the session the lesson prints, and for the
    /// views the figure can make.
    #[test]
    fn views_have_the_strides_numpy_gives() {
        let mut f = Strides::new(&fig("loop-strides"));
        assert!(f.reached("shape=4,4&strides=32,8&c=1&f=0&copied=0&size=16"));
        assert_eq!(f.reads(), "0, 8, 16, 24, 32, 40, …");
        // a.T
        f.act(&press("t"));
        assert!(f.reached("shape=4,4&strides=8,32&c=0&f=1&copied=0"));
        assert_eq!(f.expr, "a.T");
        assert_eq!(f.reads(), "0, 32, 64, 96, 8, 40, …");
        // a.T.T is a again.
        f.act(&press("t"));
        assert!(f.reached("strides=32,8&c=1"));
        assert_eq!(f.expr, "a");
        // a[::2]
        f.act(&press("step"));
        assert!(f.reached("shape=2,4&strides=64,8&c=0&f=0"));
        assert_eq!(f.expr, "a[::2]");
        assert_eq!(f.offsets(), [0, 8, 16, 24, 64, 72, 80, 88]);
        // a[::2].T
        f.act(&press("t"));
        assert!(f.reached("shape=4,2&strides=8,64&c=0&f=0"));
        // A copy is row-major in a buffer of its own, in the view's
        // index order.
        f.act(&press("copy"));
        assert!(f.reached("shape=4,2&strides=16,8&c=1&f=0&copied=1&size=8"));
        assert_eq!(f.buffer, [0, 8, 1, 9, 2, 10, 3, 11]);
        assert_eq!(f.made, "np.ascontiguousarray(a[::2].T)");
        assert_eq!(f.expr, "b");
        // A second copy of a contiguous array is no copy.
        f.act(&press("copy"));
        assert_eq!(f.owner, 'b');
        assert!(f.note.contains("no copy"));
        f.act(&press("reset"));
        assert!(f.reached("shape=4,4&strides=32,8&copied=0&size=16"));
        // An axis of length 1 does not count: one row is contiguous both
        // ways, and it cannot be halved again.
        f.act(&press("step"));
        f.act(&press("step"));
        assert!(f.reached("shape=1,4&strides=128,8&c=1&f=1"));
        assert!(matches!(
            f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        f.act(&press("step"));
        assert!(f.reached("shape=1,4&strides=128,8"));
        // Other shapes: 3 × 4 doubles are strides (32, 8), transposed
        // (8, 32); and the rule by itself.
        let wide = Strides::new(&fig("loop-strides").set("rows", 3).set("cols", 4));
        assert!(wide.reached("shape=3,4&strides=32,8&size=12"));
        assert!(contiguous([3, 5], [40, 8], true));
        assert!(!contiguous([3, 5], [40, 8], false));
        assert!(contiguous([5, 3], [8, 40], false));
        assert!(!contiguous([2, 4], [64, 8], true));
    }

    #[test]
    fn a_view_reads_the_values_it_shows() {
        let (mut f, goal) = goal(&loops(), "view");
        assert!(!f.reached(&goal));
        // The other order of the two presses is another view.
        f.act(&press("step"));
        f.act(&press("t"));
        assert!(!f.reached(&goal));
        f.act(&press("reset"));
        f.act(&press("t"));
        assert!(!f.reached(&goal));
        f.act(&press("step"));
        assert!(f.reached(&goal));
        let drawn = f.draw();
        assert!(drawn.contains("a.T[::2]"));
        assert!(drawn.contains("shape (2, 4)") && drawn.contains("strides (16, 32)"));
        assert!(drawn.contains("C_CONTIGUOUS False") && drawn.contains("F_CONTIGUOUS False"));
        assert!(drawn.contains("index order reads bytes 0, 32, 64, 96, 16, 48, …"));
        assert!(drawn.contains("reads 8 of the buffer's 16 values"));
        let said = f.readout();
        assert!(said.contains("a.T[::2] has shape (2, 4) and strides (16, 32)"));
        assert!(said.contains("neither C- nor F-contiguous"));
        assert!(said.ends_with("0, 32, 64, 96, 16, 48 and so on."));
    }

    #[test]
    fn the_walk_figure_runs_the_model() {
        for (along, option) in [(Along::Rows, 0), (Along::Columns, 1)] {
            for n in [4, 8, 12, 16] {
                for exponent in 1..=5 {
                    let mut f = WalkSim::new(&fig("loop-walk"));
                    f.act(&choose("order", option));
                    f.act(&set("n", n as f64));
                    f.act(&set("cache", f64::from(exponent)));
                    assert!(f.reached("at=0&done=0&misses=0"));
                    play(&mut f);
                    let lines = 1 << exponent;
                    let misses = walk_misses(along, n, lines);
                    assert!(
                        f.reached(&format!(
                            "done=1&n={n}&lines={lines}&at={}&misses={misses}",
                            n * n
                        )),
                        "{along:?} {n} {lines}: {}",
                        f.readout()
                    );
                    assert!(f.cache.lines().len() <= lines);
                }
            }
        }
    }

    #[test]
    fn a_column_walk_matches_the_row_walk_once_a_column_fits() {
        let lesson = loops();
        // As the question starts: all 256 miss.
        let (mut f, goal) = goal(&lesson, "fit");
        assert!(!f.reached(&goal));
        play(f.as_mut());
        assert!(f.reached("order=col&done=1&misses=256&same=0"));
        assert!(!f.reached(&goal));
        assert!(f.draw().contains("256 misses in 256 accesses · 100%"));
        assert!(f.draw().contains("the row walk: 32 misses"));
        // A cache of 16 lines holds a column.
        f.act(&set("cache", 4.0));
        assert!(!f.reached(&goal), "not before the walk is done");
        play(f.as_mut());
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(f.reached("misses=32&lines=16"));
        // So does an array of 8 × 8 in the cache of 8 lines.
        let (mut f, goal) = self::goal(&lesson, "fit");
        f.act(&set("n", 8.0));
        play(f.as_mut());
        assert!(f.reached(&goal));
        assert!(f.reached("misses=8&lines=8&n=8"));
        // The row walk is not an answer: the order must stay.
        let (mut f, goal) = self::goal(&lesson, "fit");
        f.act(&choose("order", 0));
        play(f.as_mut());
        assert!(f.reached("same=1&order=row") && !f.reached(&goal));
    }

    #[test]
    fn the_walk_figure_says_what_it_shows() {
        let mut f = WalkSim::new(&fig("loop-walk"));
        assert_eq!(
            f.readout(),
            "The 16 × 16 array of doubles walked by rows through a cache of 8 lines: none of the 256 accesses done yet."
        );
        let drawn = f.draw();
        assert!(drawn.contains("16 × 16 doubles, stored row by row"));
        assert!(drawn.contains("cache: 8 lines of 8 doubles"));
        assert!(drawn.contains("0 of 256 accesses done"));
        assert_eq!(drawn.matches(">empty<").count(), 8);
        // One tick is one row: two lines, two misses, fourteen hits.
        f.act(&press("play"));
        assert_eq!(f.ticking(), Some(350));
        f.act(&Action::Tick);
        assert!(f.reached("at=16&misses=2&done=0"));
        let drawn = f.draw();
        assert!(drawn.contains("2 misses in 16 accesses · 12.5%"));
        assert!(drawn.contains(">line 0<") && drawn.contains(">line 1<"));
        assert_eq!(drawn.matches("lf-dot").count(), 2);
        assert_eq!(drawn.matches("lf-fill-good").count(), 14);
        // Pausing stops the ticks; a control starts the walk again.
        f.act(&press("play"));
        assert_eq!(f.ticking(), None);
        f.act(&Action::Tick);
        assert!(f.reached("at=16"));
        f.act(&choose("order", 1));
        assert!(f.reached("at=0&order=col"));
        play(&mut f);
        assert_eq!(
            f.readout(),
            "The 16 × 16 array of doubles walked by columns through a cache of 8 lines: 256 of 256 accesses done, 256 misses and 0 hits, a miss rate of 100%; by rows the same array misses 32 times."
        );
        assert!(
            f.draw()
                .contains("a step moves 128 bytes: a new line every time")
        );
        // Done, the button starts again.
        assert!(matches!(
            &f.controls()[3],
            Control::Button { label, .. } if label == "Start again"
        ));
        f.act(&press("play"));
        assert!(f.reached("at=0&done=0"));
        // A column step in a 4 × 4 array is half a line.
        f.act(&set("n", 4.0));
        assert!(
            f.draw()
                .contains("a step moves 32 bytes: a new line every 2 steps")
        );
        // The parameters are kept within what the sliders offer.
        let odd = WalkSim::new(&fig("loop-walk").set("n", 14).set("lines", 24));
        assert!(odd.reached("n=12&lines=16"));
    }

    /// Judged by strides, as the lesson says: with j innermost nothing
    /// jumps a row, with k innermost B does, with i innermost A and C do.
    #[test]
    fn the_six_orders_by_their_inner_strides() {
        let by_name =
            |order: &str| MATRICES.map(|(name, row, col)| (name, inner_stride(order, row, col)));
        use Stride::{Next, Row, Same};
        assert_eq!(by_name("ijk"), [("C", Same), ("A", Next), ("B", Row)]);
        assert_eq!(by_name("jik"), [("C", Same), ("A", Next), ("B", Row)]);
        assert_eq!(by_name("ikj"), [("C", Next), ("A", Same), ("B", Next)]);
        assert_eq!(by_name("kij"), [("C", Next), ("A", Same), ("B", Next)]);
        assert_eq!(by_name("jki"), [("C", Row), ("A", Row), ("B", Same)]);
        assert_eq!(by_name("kji"), [("C", Row), ("A", Row), ("B", Same)]);
        assert_eq!(ORDERS.map(strided), [1, 0, 1, 2, 0, 2]);
        // The strides are what the trace does: the step in memory of
        // each matrix between two inner iterations of one run.
        let n = 5;
        for order in ORDERS {
            let mut trace = Vec::new();
            nest(letters(order), n, n, |i, j, k| trace.push([i, j, k]));
            assert_eq!(trace.len(), n * n * n);
            let [first, second] = [trace[0], trace[1]];
            for (name, row, col) in MATRICES {
                let at = |ijk: [usize; 3]| {
                    ijk[usize::from(row - b'i')] * n + ijk[usize::from(col - b'i')]
                };
                let step = at(second) - at(first);
                let expected = match inner_stride(order, row, col) {
                    Same => 0,
                    Next => 1,
                    Row => n,
                };
                assert_eq!(step, expected, "{order} {name}");
            }
        }
    }

    /// The counts the lesson quotes for the six orders, and what they
    /// are made of.
    #[test]
    fn the_six_orders_miss_as_the_lesson_says() {
        let misses = |order: &str| multiply_misses(order, MODEL_N, MODEL_N, MODEL_LINES);
        let (n3, n2) = (MODEL_N.pow(3), MODEL_N.pow(2));
        assert_eq!(3 * n3, 98_304);
        // B a line at a time on every pass, and A and C a line at a time
        // once.
        assert_eq!(misses("ikj"), n3 / 8 + 2 * n2 / 8);
        assert_eq!(misses("ikj"), 4_352);
        // B an element at a time.
        assert_eq!(misses("ijk"), n3 + 2 * n2 / 8);
        assert_eq!(misses("ijk"), 33_024);
        // A and C an element at a time, and B a line at a time once.
        assert_eq!(misses("jki"), 2 * n3 + n2);
        assert_eq!(misses("jki"), 66_560);
        // The order of the question is the order of the counts, and the
        // number of row strides orders all six.
        assert!(misses("ikj") < misses("ijk") && misses("ijk") < misses("jki"));
        for good in ["ikj", "kij"] {
            for middling in ["ijk", "jik"] {
                for bad in ["jki", "kji"] {
                    assert!(misses(good) < misses(middling), "{good} {middling}");
                    assert!(misses(middling) < misses(bad), "{middling} {bad}");
                }
            }
        }
        let text = words(&loops());
        for quoted in ["98 304", "4 352", "33 024", "66 560", "4 096", "32 768"] {
            assert!(text.contains(quoted), "{quoted}");
        }
        // The lesson's order question lists them from fewest to most.
        let lesson = loops();
        let rank = lesson
            .questions()
            .find(|q| q.id == "performance.loops.rank")
            .expect("the question");
        let Answer::Order { items, .. } = &rank.answer else {
            panic!("rank is not an order");
        };
        let counts: Vec<usize> = items
            .iter()
            .map(|item| misses(&item[..7].replace(", ", "")))
            .collect();
        assert_eq!(counts, [4_352, 33_024, 66_560]);
    }

    /// Every order and every tiling adds the same products to each
    /// C[i][j] in the same order (k rising), so the results are the same
    /// to the last bit; and the lesson's three functions are those loops.
    #[test]
    fn every_order_computes_the_same_product() {
        let n = 12;
        let (a, b) = samples(n);
        let mut plain = vec![0.0; n * n];
        multiply_ijk(&a, &b, &mut plain, n);
        assert!(plain.iter().any(|x| *x != 0.0));
        for order in ORDERS {
            for tile in [1, 4, 5, 12] {
                let mut c = vec![0.0; n * n];
                let mut runs = 0;
                nest(letters(order), n, tile, |i, j, k| {
                    c[i * n + j] += a[i * n + k] * b[k * n + j];
                    runs += 1;
                });
                assert_eq!(runs, n * n * n, "{order} {tile}");
                assert_eq!(c, plain, "{order} {tile}");
            }
        }
        let mut c = vec![1.0; n * n];
        multiply_ikj(&a, &b, &mut c, n);
        assert_eq!(c, plain);
        for tile in [1, 4, 5, 12, 64] {
            let mut c = vec![1.0; n * n];
            multiply_blocked(&a, &b, &mut c, n, tile);
            assert_eq!(c, plain, "{tile}");
        }
    }

    #[test]
    fn the_order_figure_steps_through_the_inner_loop() {
        let mut f = Orders::new(&fig("loop-order"));
        assert!(f.reached("order=ijk&inner=k&strided=1&at=0&done=0"));
        let drawn = f.draw();
        assert!(drawn.contains("for i { for j { for k { … } } }"));
        assert!(drawn.contains("C[i][j] += A[i][k] * B[k][j]"));
        assert!(drawn.contains("the inner loop runs over k: press Step"));
        assert!(drawn.contains("C[i][j]: written") && drawn.contains("B[k][j]: read"));
        assert!(drawn.contains("stride 0") && drawn.contains("stride 1"));
        assert!(drawn.contains("stride n = 4") && drawn.contains("a row on: +32 bytes"));
        assert!(drawn.contains("33\u{202f}024 misses in 98\u{202f}304 accesses"));
        assert!(!drawn.contains("lf-flash"));
        // Three steps of i, j, k: C stays, A goes along row 0, B goes
        // down column 0.
        for _ in 0..3 {
            f.act(&press("step"));
        }
        assert_eq!(f.indices(2), [0, 0, 2]);
        assert_eq!(f.cell(2, b'k', b'j'), (2, 0));
        let drawn = f.draw();
        assert!(drawn.contains("inner iteration 3 of 64 · i = 0, j = 0, k = 2"));
        assert!(drawn.contains(">×3<"), "C[0][0] three times");
        assert_eq!(drawn.matches("lf-flash").count(), 3, "one cell a matrix");
        assert_eq!(
            drawn.matches("class=\"lf-c2").count(),
            3,
            "three cells of A"
        );
        assert_eq!(
            drawn.matches("class=\"lf-c3").count(),
            3,
            "three cells of B"
        );
        assert_eq!(drawn.matches("class=\"lf-c1").count(), 1, "one cell of C");
        // A new run of the inner loop starts a new trail.
        f.act(&press("step"));
        f.act(&press("step"));
        assert_eq!(f.run(), 4..5);
        assert_eq!(f.indices(4), [0, 1, 0]);
        // Playing goes to the end of a pass of the middle loop and
        // stops.
        play(&mut f);
        assert!(f.reached("at=16&done=0"));
        play(&mut f);
        assert!(f.reached("at=32"));
        play(&mut f);
        play(&mut f);
        assert!(f.reached("at=64&done=1"));
        assert_eq!(f.indices(63), [3, 3, 3]);
        assert!(matches!(
            f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        f.act(&press("step"));
        assert!(f.reached("at=64"));
        f.act(&press("play"));
        assert!(f.reached("at=0"));
        // Another order starts again and is judged again.
        f.act(&press("step"));
        f.act(&choose("order", 3));
        assert!(f.reached("order=jki&inner=i&strided=2&at=0"));
        assert!(
            f.draw()
                .contains("66\u{202f}560 misses in 98\u{202f}304 accesses")
        );
        assert_eq!(
            f.readout(),
            "With the loops nested j, k, i the inner loop runs over i: C[i][j] jumps a whole row, A[i][k] jumps a whole row and B[k][j] stays on one element; no inner iteration is done yet, and in the model (32 × 32 matrices, a cache of 32 lines) this order misses 66\u{202f}560 times in 98\u{202f}304 accesses."
        );
        // Every iteration of every order is one of the n³, once.
        for (option, order) in ORDERS.into_iter().enumerate() {
            f.act(&choose("order", option));
            let mut traced = Vec::new();
            nest(letters(order), 4, 4, |i, j, k| traced.push([i, j, k]));
            let stepped: Vec<[usize; 3]> = (0..64).map(|at| f.indices(at)).collect();
            assert_eq!(stepped, traced, "the figure walks the model's loops");
            let mut seen = stepped;
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), 64, "{order}");
        }
        // Other sides are drawn too.
        let small = Orders::new(&fig("loop-order").set("n", 3).set("order", "kij"));
        assert!(small.reached("order=kij&strided=0"));
        assert!(small.draw().contains("for k { for i { for j { … } } }"));
    }

    #[test]
    fn an_order_with_no_row_stride_is_the_goal() {
        let (start, goal) = goal(&loops(), "inner");
        assert!(!start.reached(&goal));
        let reached: Vec<&str> = (0..ORDERS.len())
            .filter(|option| {
                let (mut f, goal) = self::goal(&loops(), "inner");
                f.act(&choose("order", *option));
                f.reached(&goal)
            })
            .map(|option| ORDERS[option])
            .collect();
        assert_eq!(reached, ["ikj", "kij"]);
    }

    /// The curve of the last figure, for each of its caches: the counts
    /// the lesson quotes, where the lowest point is, and what the rule
    /// allows.
    #[test]
    fn the_blocked_curve_is_what_the_lesson_says() {
        let [small, middle, large] = [0, 1, 2].map(block_curve);
        let at = |curve: &[usize], tile: usize| curve[tile - 1];
        let best = |curve: &[usize]| {
            let fewest = *curve.iter().min().expect("a curve");
            let tiles: Vec<usize> = (1..=BLOCK_N)
                .filter(|tile| at(curve, *tile) == fewest)
                .collect();
            (tiles, fewest)
        };
        // A tile of one element, and one tile for the whole matrix, are
        // both the plain i, k, j order.
        let plain = multiply_misses("ikj", BLOCK_N, BLOCK_N, 32);
        assert_eq!(plain, 4_352);
        assert_eq!(at(middle, 1), plain);
        assert_eq!(at(middle, BLOCK_N), plain);
        // The 2 KiB cache of the question.
        assert_eq!(best(middle), (vec![8], 1_152));
        assert_eq!(rule_tile(32 * LINE), 9);
        assert!((plain as f64 / 1_152.0 - 3.8).abs() < 0.05);
        assert!(at(middle, 7) > 1_152 && at(middle, 9) > 1_152);
        // It jumps back up from b = 13: every larger tile but the whole
        // matrix is worse than no blocking, and none up to 12 is.
        assert!((1..=12).all(|tile| at(middle, tile) <= plain));
        assert!((13..=23).all(|tile| at(middle, tile) > plain));
        assert!(at(middle, 13) > 2 * at(middle, 12));
        // The other two: the best tile is larger than the rule allows.
        assert_eq!(best(small).0, [8]);
        assert_eq!(rule_tile(16 * LINE), 6);
        assert_eq!(best(large).0, [16]);
        assert_eq!(rule_tile(64 * LINE), 13);
        // Why: B's tile and a little room are what must stay. A tile of
        // 8 × 8 is 8 lines, and from 12 lines of cache up the count is
        // the one for 16; a tile of 16 × 16 is 32 lines, and from 39 up
        // the count is the one for 64. Three tiles would be 24 and 96.
        let tiled = |tile: usize, lines: usize| multiply_misses("ikj", BLOCK_N, tile, lines);
        assert!(tiled(8, 11) > tiled(8, 12));
        assert_eq!(tiled(8, 12), at(small, 8));
        assert!(tiled(16, 38) > tiled(16, 39));
        assert_eq!(tiled(16, 39), at(large, 16));
        let text = words(&loops());
        for quoted in ["1 152", "4 352", "3.8 times", "from b = 13", "6 and 13"] {
            assert!(text.contains(quoted), "{quoted}");
        }
    }

    #[test]
    fn the_block_figure_finds_the_best_tile() {
        let (mut f, goal) = goal(&loops(), "best");
        assert!(!f.reached(&goal));
        assert!(f.reached("b=32&lines=32&best=0&fits=0&misses=4352"));
        let drawn = f.draw();
        assert!(drawn.contains("32 × 32 doubles, tile by tile, through 32 lines (2 KiB)"));
        assert!(drawn.contains("misses in 98\u{202f}304 accesses"));
        assert!(drawn.contains("b = 32: 4\u{202f}352 misses<"));
        assert!(drawn.contains("the tile is the whole matrix, so nothing is blocked"));
        assert!(drawn.contains("three tiles fit to b = 9"));
        assert!(drawn.contains("more than the cache's 2\u{202f}048"));
        assert_eq!(drawn.matches("lf-dot").count(), BLOCK_N);
        // What the rule allows is close, and not the lowest point.
        f.act(&set("b", 9.0));
        assert!(f.reached("b=9&fits=1&best=0"));
        assert!(!f.reached(&goal));
        f.act(&set("b", 8.0));
        assert!(f.reached(&goal));
        assert!(f.reached("misses=1152&fits=1"));
        let drawn = f.draw();
        assert!(drawn.contains("b = 8: 1\u{202f}152 misses<"));
        assert!(
            drawn.contains("three 8 × 8 tiles take 1\u{202f}536 bytes: they fit in 2\u{202f}048")
        );
        assert!(drawn.contains("3.8 times fewer misses than not blocked"));
        assert_eq!(
            f.readout(),
            "With tiles of 8 × 8 the multiply of two 32 × 32 matrices misses 1\u{202f}152 times in 98\u{202f}304 accesses through a cache of 32 lines (2 KiB), and 3.8 times fewer misses than not blocked; three tiles take 1\u{202f}536 bytes, which fits, and the rule 3·b²·8 ≤ 2\u{202f}048 allows b up to 9."
        );
        // The best tile of another cache is not the question's answer.
        f.act(&choose("cache", 2));
        assert!(f.reached("lines=64&b=8&best=0"));
        f.act(&set("b", 16.0));
        assert!(f.reached("best=1&fits=0") && !f.reached(&goal));
        f.act(&choose("cache", 0));
        f.act(&set("b", 8.0));
        assert!(f.reached("lines=16&best=1&fits=0"));
        // Worse than no blocking is said so.
        f.act(&set("b", 7.0));
        assert!(f.draw().contains("times more misses than not blocked"));
        // The parameters.
        let set_up = Blocks::new(&fig("loop-block").set("b", 4).set("lines", 64));
        assert!(set_up.reached("b=4&lines=64"));
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = loops();
        assert_eq!(lesson.id, "performance.loops");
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
        let sums = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && sums >= 3, "{goals} goals, {sums} sums");
        // Every figure is one of this file's, with its prefix, and all
        // four are used.
        let mut ids: Vec<String> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert!(ids.iter().all(|id| id.starts_with("loop-")));
        assert!(ids.iter().all(|id| figure(&fig(id)).is_some()));
        ids.sort();
        ids.dedup();
        assert_eq!(
            ids,
            ["loop-block", "loop-order", "loop-strides", "loop-walk"]
        );
        assert!(figure(&fig("loop-nothing")).is_none());
        // Never more than two texts in a row, and something to do after
        // each figure.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                }
                Step::Figure { .. } => {
                    texts = 0;
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "nothing to do after the figure at step {at}"
                    );
                }
                _ => texts = 0,
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: vectorisation"));
        // No em dashes, and no combining marks.
        let text = words(&lesson);
        assert!(!text.contains('—'));
        assert!(!text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
    }

    #[test]
    fn controls_keep_their_ids() {
        for (id, expected) in [
            ("loop-walk", vec!["order", "n", "cache", "play"]),
            ("loop-strides", vec!["t", "step", "copy", "reset"]),
            ("loop-order", vec!["order", "step", "play"]),
            ("loop-block", vec!["b", "cache"]),
        ] {
            let mut f = figure(&fig(id)).expect("the figure");
            let ids = |f: &dyn Figure| f.controls().iter().map(Control::id).collect::<Vec<_>>();
            assert_eq!(ids(f.as_ref()), expected);
            assert!(expected.len() <= 4);
            for control in f.controls() {
                f.act(&press(control.id()));
                f.act(&Action::Tick);
                assert_eq!(ids(f.as_ref()), expected, "{id}");
            }
            let (wide, high) = f.size();
            assert!(wide <= 400 && high <= 340, "{id}");
            assert!(f.readout().ends_with('.'), "{id}");
        }
    }
}
