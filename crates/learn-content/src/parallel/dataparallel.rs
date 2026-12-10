//! Lesson 2: data parallelism with Rayon and OpenMP.
//!
//! Its figures: the dependences between the iterations of five loop
//! bodies, to be judged; OpenMP's schedules simulated on sixteen
//! iterations of a load you shape; a reduction tree you can regroup, with
//! an operator that may or may not allow it; and the fixed cost of a
//! fork-join against the size of the loop.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![loops()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "dpar-deps" => Box::new(Deps::new(spec)),
        "dpar-schedule" => Box::new(Schedule::new(spec)),
        "dpar-reduce" => Box::new(Reduce::new(spec)),
        "dpar-overhead" => Box::new(Overhead::new(spec)),
        _ => return None,
    })
}

/// The Rust program of the lesson (`thread::scope`), run on the server.
const RUST_RUN: &str = "spawning and joining 2 threads: 129.4 us
1 thread(s): 20 sweeps 89.8 ms, 20 sums 66.1 ms, sum = 613185.0797719657
2 thread(s): 20 sweeps 86.2 ms, 20 sums 70.0 ms, sum = 613185.0797719657
spawning and joining 2 threads: 118.1 us
1 thread(s): 20 sweeps 110.7 ms, 20 sums 66.3 ms, sum = 613185.0797719657
2 thread(s): 20 sweeps 84.3 ms, 20 sums 67.3 ms, sum = 613185.0797719657";

/// What rustc 1.99.1 said about a closure that adds to a captured sum.
const REFUSED: &str = r"error[E0499]: cannot borrow `sum` as mutable more than once at a time
  --> refuse.rs:13:17
   |
 7 |       thread::scope(|s| {
   |                      - has type `&'1 Scope<'1, '_>`
 8 |           s.spawn(|| {
   |           -       -- first mutable borrow occurs here
   |  _________|
   | |
 9 | |             for x in left {
10 | |                 sum += x;
   | |                 --- first borrow occurs due to use of `sum` in closure
11 | |             }
12 | |         });
   | |__________- argument requires that `sum` is borrowed for `'1`
13 |           s.spawn(|| {
   |                   ^^ second mutable borrow occurs here
14 |               for x in right {
15 |                   sum += x;
   |                   --- second borrow occurs due to use of `sum` in closure";

/// The OpenMP sweep and sum, built with `gcc -O2 -fopenmp`, run twice
/// with one thread and with two.
const OMP_RUN: &str = "1 thread(s): 20 sweeps 128.8 ms, 20 sums 77.3 ms, sum = 613185.07977196574
2 thread(s): 20 sweeps 130.8 ms, 20 sums 76.9 ms, sum = 613185.07977196574
1 thread(s): 20 sweeps 147.5 ms, 20 sums 75.0 ms, sum = 613185.07977196574
2 thread(s): 20 sweeps 148.6 ms, 20 sums 89.9 ms, sum = 613185.07977196574";

/// Which thread took which of ten iterations, with `OMP_NUM_THREADS=4`.
const SCHED_RUN: &str = "(no clause)        0 0 0 1 1 1 2 2 3 3
static             0 0 0 1 1 1 2 2 3 3
static, 1          0 1 2 3 0 1 2 3 0 1
dynamic, 1         1 1 1 1 1 1 1 1 1 1";

/// Eight iterations of i + 1 ms each on two threads.
const TRI_RUN: &str = "static      0 0 0 0 1 1 1 1   thread 0 done at 12.5 ms, thread 1 at 26.5 ms
static, 1   0 1 0 1 0 1 0 1   thread 0 done at 16.2 ms, thread 1 at 24.0 ms
dynamic, 1  0 0 1 0 1 0 1 0   thread 0 done at 24.0 ms, thread 1 at 18.0 ms";

/// The harmonic sum to ten million with `reduction(+:sum)`.
const FSUM_RUN: &str = "1 thread(s): sum = 16.695311365857272
2 thread(s): sum = 16.695311365858508
2 thread(s): sum = 16.695311365858508
4 thread(s): sum = 16.695311365859041";

/// The C89 loop with a shared `j`, three runs of each build.
const SHARED_RUN: &str = "-O0:
994711 of 1000000 cells set once
997079 of 1000000 cells set once
998935 of 1000000 cells set once
-O2:
1000000 of 1000000 cells set once
1000000 of 1000000 cells set once
1000000 of 1000000 cells set once";

/// What GCC's static schedule gave six threads over 1 000 iterations.
const SPLIT_RUN: &str = "thread 0: 0 to 166
thread 1: 167 to 333
thread 2: 334 to 500
thread 3: 501 to 667
thread 4: 668 to 833
thread 5: 834 to 999";

/// An empty `parallel for` of two iterations, repeated 100 000 times.
const OVERHEAD_RUN: &str = "1 thread(s): 0.39 us for each parallel for of 2 iterations
2 thread(s): 1.80 us for each parallel for of 2 iterations
2 thread(s): 4.07 us for each parallel for of 2 iterations";

fn loops() -> Lesson {
    let tri = costs(1);
    let tri_static = finish(&schedule(&tri, 4, 0, GRAB));
    let tri_cyclic = finish(&schedule(&tri, 4, 1, GRAB));
    let tri_dynamic = finish(&schedule(&tri, 4, 2, GRAB));
    let tri_guided = finish(&schedule(&tri, 4, 3, GRAB));
    let tri_ideal = tri.iter().sum::<f64>() / 4.0;
    let flat = costs(0);
    let flat_static = finish(&schedule(&flat, 4, 0, GRAB));
    let flat_dynamic = finish(&schedule(&flat, 4, 2, GRAB));
    let heavy = costs(2);
    let heavy_static = finish(&schedule(&heavy, 4, 0, GRAB));
    let heavy_dynamic = finish(&schedule(&heavy, 4, 2, GRAB));
    let split_start = static_split(1000, 6)[5].0;
    let tenths_order = in_order(0, LEAVES).eval(&TENTHS, Op::FSum);
    let tenths_pairs = balanced(0, LEAVES).eval(&TENTHS, Op::FSum);
    let four = [TWO53, 1.0, 1.0, -TWO53];
    let four_order = ((four[0] + four[1]) + four[2]) + four[3];
    let four_two = (four[0] + four[1]) + (four[2] + four[3]);
    let even = break_even(1.0, 5.0, 8.0);
    let even_n = iterations(GOAL_EXP);
    let even_s = speedup(even_n, 1.0, 5.0, 8.0);
    let half = half_ideal(1.0, 5.0, 8.0);
    Lesson::new("parallel", "loops", "Data parallelism with Rayon and OpenMP", 25)
    .summary("Tell a loop that can run in parallel from one that cannot, write it with threads, Rayon and OpenMP, choose how its iterations are divided, and predict when going parallel pays and when the sum changes its last digits.")
    .text(
        r#"
*Races, and why they are hard to see* ended on a rule: share nothing while working, combine at the end. This lesson is about the loops where the rule is easy to keep, and they are most of the loops worth making parallel: a sweep of the heat equation over a plate, a sum over a column, a histogram of the trips of the stage before. A loop is **data parallel** when its iterations can run in any order, or all at once, and give the same result.

How to tell. A later iteration j **depends** on an earlier one i when both touch the same location and at least one of them writes it. There are three kinds:

- **flow**, a true dependence: j reads what i wrote;
- **anti**: j writes what i read, so j must wait until i has read it;
- **output**: both write it, and the last write must be j's.

A dependence from one iteration to another is **loop-carried**. A loop with none is parallel as written. The standard counter-example is the **prefix sum**, `a[i] = a[i-1] + a[i]`: each element needs the one just stored before it, a chain of flow dependences from the first iteration to the last.

One kind of chain can be broken. `sum += a[i]` has a flow dependence on `sum` from every iteration to the next. But the only thing that ever happens to `sum` is `+`, and `+` on integers is **associative**: (a + b) + c = a + (b + c). So the additions may be grouped in any way: each thread sums its own part, and the parts are added at the end. A dependence that can be reorganised like this, because its operator is associative, is a **reduction**. The prefix sum is not one as written, because every partial total is a result that must be stored, not only the last.
"#,
    )
    .figure(
        fig("dpar-deps"),
        "Iterations i = 1 to 8 of the loop body you choose. An arrow above runs from an iteration to a later one that reads what it wrote (flow); a dashed one below, to a later one that writes what it read (anti). Through `sum` the arrows are blue: every pair of iterations conflicts there, and the drawing shows only neighbours. Press an iteration to list what it reads and writes, and judge each body with the three buttons.",
    )
    .goal(
        "markall",
        "Judge all five loop bodies: parallel as written, a reduction, or not parallel as written.",
        fig("dpar-deps"),
        "right=5",
        "Two are parallel as written: `b[i] = 2.0 * a[i]` and the sweep into a second array, `new[i] = (old[i-1] + old[i+1]) / 2.0`. The sweep reads its neighbours, but only from `old`, and nothing writes `old`. That is why the heat solver of this course keeps two grids and swaps them: it is a **Jacobi** iteration, and it is parallel because of the second grid.

The same stencil written into one array, `u[i] = (u[i-1] + u[i+1]) / 2.0`, is a Gauss–Seidel sweep. Iteration i reads `u[i-1]`, which i − 1 has just written (flow), and `u[i+1]`, which i + 1 is about to overwrite (anti): 14 dependences between 7 neighbouring pairs, and the result depends on the order. It is a different algorithm with a different answer, not the parallel one done carelessly. The prefix sum has a chain of 7 flow dependences and is not parallel as written either; it has a parallel algorithm of its own, a scan in two passes, which does more additions.

`sum += a[i]` is the reduction: all 28 pairs conflict, every conflict is through `sum`, and `sum` is touched only by `+`.",
    )
    .hint("Press an iteration and look for a location that another iteration writes. If there is one, is it only ever updated with `+`?")
    .text(
        &format!(
            r#"
**The same loop three ways.** First by hand, with the tools of *Threads, locks and channels*. One sweep of the plate: the inner rows of `new` are cut into one block of rows a thread with `chunks_mut`, and each thread gets a `&mut` to its own block and a shared `&` to all of `old`.

```rust
use std::thread;

const N: usize = 2000; // a 2000 × 2000 plate of f64: 32 MB a grid

fn sweep(old: &[f64], new: &mut [f64], threads: usize) {{
    let inner = &mut new[N..N * (N - 1)]; // rows 1 to N − 2
    let rows_each = (N - 2).div_ceil(threads);
    thread::scope(|s| {{
        for (part, rows) in inner.chunks_mut(rows_each * N).enumerate() {{
            s.spawn(move || {{
                for (k, row) in rows.chunks_mut(N).enumerate() {{
                    let i = 1 + part * rows_each + k;
                    for j in 1..N - 1 {{
                        row[j] = 0.25
                            * (old[(i - 1) * N + j] + old[(i + 1) * N + j]
                                + old[i * N + j - 1] + old[i * N + j + 1]);
                    }}
                }}
            }});
        }}
    }});
}}
```

The borrow checker has checked the argument of the figure for you: the blocks of `new` do not overlap, because `chunks_mut` hands out disjoint `&mut` slices, and `old` is only read. The sum is the counter of the last lesson: each thread sums its own `chunks` into a local value and returns it, and the joined handles are added. The program sweeps 20 times and sums 20 times, first with one thread and then with two, after timing 10 000 spawns and joins of two empty threads. Built with `rustc -O` (1.99.1) and run twice on the 2-core server:

```
{RUST_RUN}
```

The times are about, on two shared cores: other sessions kept the load average at about 1.5 while this ran, so the second thread mostly had no core of its own, and two threads were barely faster than one. A sweep also reads and writes 64 MB of grid for 4 floating-point operations a cell, which *Memory bandwidth and why more cores stop helping* would call a loop bound by memory, not by the cores. Two cores is also where this machine's curve stops; *Strong and weak scaling, measured honestly*, at the end of this course, is how to make one that a reviewer believes. The sum is the same to the last digit here, and the reason it need not be comes later in this lesson.
"#
        ),
    )
    .text(
        &format!(
            r#"
Now the obvious way to write the sum, the way a C programmer would: every thread adds into one `sum` that they share.

```rust
let (left, right) = data.split_at(500);
let mut sum = 0.0;
thread::scope(|s| {{
    s.spawn(|| {{
        for x in left {{
            sum += x;
        }}
    }});
    s.spawn(|| {{
        for x in right {{
            sum += x;
        }}
    }});
}});
```

rustc 1.99.1 refuses it, on the server (the last lines, a note pointing into the standard library's source, are left out):

```
{REFUSED}
```

Each closure holds a `&mut sum`, and two of them exist at once. That is the rule of *Ownership is a model of memory* (one `&mut` at a time, or any number of `&`), and it is the data race of the last lesson caught before the program exists.
"#
        ),
    )
    .choice(
        "borrow",
        "`gcc -fopenmp` compiles the C version of this loop, `#pragma omp parallel for` over `sum += x[i]` with no `reduction` clause, without a word. What does the C program do that rustc ruled out?",
        &[
            "Nothing: the C program gets a private copy of `sum` in every thread, which OpenMP adds at the end.",
            "Both threads load, add and store the shared `sum` with nothing ordering them: a data race, which loses additions in practice and is undefined behaviour in C.",
            "It runs the loop on one thread, because OpenMP sees the dependence on `sum` and does not split the loop.",
            "It fails at run time with a lock error, because OpenMP locks a shared variable that two threads write.",
        ],
        1,
        "Without `reduction(+:sum)`, `sum` is shared (the specification's default for a variable declared outside the construct, which comes up again below), and `sum += x[i]` is the load, add and store of the last lesson on a plain `double`. OpenMP does not analyse dependences; the pragma is your promise that the iterations are independent, and the compiler takes it.

So the tempting first answer is what `reduction(+:sum)` asks for, not what happens by default, and there is no hidden lock. Rust's refusal is not an analysis of dependences either: it only knows that two closures want `&mut sum` at once. A loop whose iterations write *disjoint* parts of one slice must be split so that the compiler can see they are disjoint, which is what `chunks_mut` does.",
    )
    .text(
        r#"
**Rayon** is the crate that turns this into one line. Everything here is from the documentation of rayon **1.12.0** on docs.rs and its source at that release. Rayon cannot be built on the course's server, so this code has not been run here: try it on your laptop with `cargo add rayon@1.12.0` and `cargo run --release`.

```rust
use rayon::prelude::*;

fn sweep(old: &[f64], new: &mut [f64]) {
    new[N..N * (N - 1)]
        .par_chunks_mut(N)              // one row at a time, in parallel
        .enumerate()
        .for_each(|(k, row)| {
            let i = k + 1;
            for j in 1..N - 1 {
                row[j] = 0.25
                    * (old[(i - 1) * N + j] + old[(i + 1) * N + j]
                        + old[i * N + j - 1] + old[i * N + j + 1]);
            }
        });
}

fn total(grid: &[f64]) -> f64 {
    grid.par_iter().sum()
}

fn halve(grid: &mut [f64]) {
    grid.par_iter_mut().for_each(|x| *x *= 0.5);
}
```

`par_iter` lends the items as `&T`, `par_iter_mut` as `&mut T`, and `par_chunks_mut(n)` (of the trait `ParallelSliceMut`) as disjoint `&mut` slices of at most n items. After that they read like iterators: `map`, `filter`, `enumerate`, `sum`. The bounds are the safety argument in types. `map` takes `F: Fn(Self::Item) -> R + Sync + Send`: a `Fn`, not a `FnMut`, so the closure cannot mutate what it captures, and `Sync`, because many threads call it at once. The shared `sum += x` of the last step cannot be written here at all.
"#,
    )
    .text(
        r#"
`sum` is the special case of `reduce`, whose signature in 1.12.0 is

```rust
fn reduce<OP, ID>(self, identity: ID, op: OP) -> Self::Item
where
    OP: Fn(Self::Item, Self::Item) -> Self::Item + Sync + Send,
    ID: Fn() -> Self::Item + Sync + Send,
```

Two rules come with it. `identity` is a closure, because the documentation says its value "may be inserted into the sequence as needed to create opportunities for parallel execution"; in the source of 1.12.0 that means once for every piece the work is split into. So it must change nothing, 0 for `+`, 1 for `×`, minus infinity for a maximum. And `op` must be associative, "or else the results will be non-deterministic": Rayon groups the items however its splitting went.

`fold` is the other half. `fold(identity, fold_op)` folds each piece serially into an accumulator of its own and returns a parallel iterator *of accumulators*, one for each piece; their number, the documentation says, is nondeterministic. So a `fold` is followed by a `reduce` or a `sum` that combines them. The histogram of the last lesson is exactly this:

```rust
let hours = trips
    .par_iter()
    .fold(|| [0u64; 24], |mut h, t| { h[t.hour as usize] += 1; h })
    .reduce(|| [0u64; 24], |mut a, b| {
        for k in 0..24 { a[k] += b[k]; }
        a
    });
```

`fold` lets the accumulator be a different type from the items (an array of counts, from trips), which `reduce` cannot.
"#,
    )
    .choice(
        "identity",
        "What does `(1..=100).into_par_iter().reduce(|| 1, |a, b| a + b)` return?",
        &[
            "5050, the sum of 1 to 100.",
            "5051: the identity is added once.",
            "5050 plus the number of times Rayon called the identity, which depends on how it split the range, so it can change with the number of threads.",
            "It does not compile: the identity of `+` must be 0.",
        ],
        2,
        "1 is not an identity of `+`, and Rayon calls the identity closure for every piece the range was split into, so each piece starts its total at 1. The result is 5050 plus the number of pieces, in the source of 1.12.0 (the documentation promises no count). Even on one thread the range is split at least once, giving 5052 or more, and stealing adds pieces, so the answer changes with the machine and possibly from run to run.

The compiler cannot see this: `|| 1` has the right type, and the type system does not know which value is neutral for your operator. The same mistake in `fold`, starting each accumulator at 1, has the same effect, because `fold` also makes one accumulator a piece.",
    )
    .hint("How many times is the identity used? Once, or once for each piece of the split?")
    .text(
        &format!(
            r#"
**OpenMP** is what the field's C, C++ and Fortran codes use. The same sweep and sum, in C:

```c
#pragma omp parallel for
for (int i = 1; i < N - 1; i++)
    for (int j = 1; j < N - 1; j++)
        new[i * N + j] = 0.25 * (old[(i - 1) * N + j] + old[(i + 1) * N + j]
                               + old[i * N + j - 1] + old[i * N + j + 1]);

double sum = 0.0;
#pragma omp parallel for reduction(+:sum)
for (long k = 0; k < (long)N * N; k++)
    sum += old[k];
```

`parallel` starts a team of threads, `for` divides the iterations of the next loop among them, and `reduction(+:sum)` gives each thread a private `sum` that starts at the identity of `+` and is combined at the end: the `fold` and `reduce` of Rayon in one clause. Built with GCC 15.2 as `gcc -O2 -fopenmp`, and run with `OMP_NUM_THREADS=1` and then `2`, twice:

```
{OMP_RUN}
```

About, on two shared cores, with another session's `clippy` running on one of them at the time: a measurement that shows nothing about two threads except that they had about one core between them.

Which variables are private? In the OpenMP 5.2 specification (5.1.1), a variable referenced in a `parallel` construct is **shared** when no `default` clause says otherwise; a variable declared inside the construct is private, and so is the iteration variable of the loop the `for` divides. Here is a loop written as old C code is, with its variables declared at the top:

```c
int i, j;

#pragma omp parallel for
for (i = 0; i < ROWS; i++)
    for (j = 0; j < COLS; j++)
        grid[i][j] += 1.0;
```

`i` belongs to the divided loop and is private. `j` is not, so both threads run their inner loop with one shared `j`, and each thread's inner loop is pushed on by the other's `j++` and pulled back by its `j = 0`: some cells are skipped and others are done twice. A 1000 × 1000 grid, then counting the cells that were set once, three runs with two threads of each build:

```
{SHARED_RUN}
```

At `-O2` the bug went quiet: the assembly shows that the compiler rewrote the inner loop as a pointer walking along the row, two doubles an instruction, and stores the shared `j` only once, its final value 1000, when the thread is done. It is still a data race, and nothing obliges the next compiler to do the same.
"#
        ),
    )
    .multi(
        "shared",
        "Which changes make that loop correct? Tick every one.",
        &[
            "`#pragma omp parallel for private(j)`",
            "Declare it in the loop: `for (int j = 0; j < COLS; j++)`.",
            "`#pragma omp parallel for default(none) shared(grid)`",
            "`#pragma omp parallel for shared(j)`",
            "Build with `-O2`, which gave the right count every time.",
        ],
        &[0, 1],
        "`private(j)` gives each thread its own `j`, and a variable declared inside the construct is private by the rules, so both are correct; the second is the habit to keep, because it cannot be forgotten.

`default(none)` makes the compiler refuse every variable you have not named. GCC 15.2 says `error: 'j' not specified in enclosing 'parallel'`, which is a good thing to have: it does not make the loop right, it makes you decide. `shared(j)` writes down the bug. And `-O2` only moved it out of sight, as the last lesson's counter did: the program is still undefined, and a different compiler, flag or loop body can bring the lost cells back.",
    )
    .text(
        &format!(
            r#"
**How the iterations are divided** is the `schedule` clause, and the OpenMP 5.2 specification (11.5.3) defines its kinds:

- `static`: the iterations are cut into chunks of about equal size, at most one a thread. `static, k`: chunks of k iterations dealt to the threads in turn, in the order of their numbers. The division is fixed before the loop runs.
- `dynamic, k`: each thread takes a chunk of k iterations, and when it has finished, asks for the next, until none are left. With no k, the chunk is 1.
- `guided, k`: like `dynamic`, but each chunk is proportional to the iterations not yet given out divided by the threads, so the chunks shrink as the loop goes, never below k except the last; with no k, 1.

With no `schedule` clause the schedule is implementation defined (11.5). `schedule(runtime)` takes it from `OMP_SCHEDULE`, and libgomp's manual for GCC 15.2 says that unset, that is `dynamic` with a chunk of 1. Which thread took which of 10 iterations with `OMP_NUM_THREADS=4` (four threads on two cores: only the division matters here, not the time):

```
{SCHED_RUN}
```

With no clause, GCC 15.2 divided the loop as `static` does: 3, 3, 2, 2. And `dynamic, 1` gave all ten to thread 1: each iteration took nanoseconds, and the first thread to reach the shared counter emptied it before the others had woken. Dynamic balances the time; it does not promise to spread the work.

Rayon has no schedule clause. A parallel iterator is split in halves, and the halves in halves, into jobs that idle threads take from busy ones. In the source of 1.12.0 (`src/iter/plumbing/mod.rs`), a splitter starts with as many splits as the pool has threads and halves that budget at each split; a job another thread has stolen gets a budget of at least the number of threads again. So the work is cut finely only where it is being stolen, which is where it is needed. `with_min_len(k)` sets a floor: no piece shorter than k iterations. What the threads do with the halves is the next lesson.
"#
        ),
    )
    .number(
        "staticsplit",
        "GCC's `schedule(static)` divides 1 000 iterations, numbered from 0, among 6 threads. At which iteration does thread 5, the last, begin?",
        f64::from(split_start),
        "",
        &format!(
            "1 000 = 6 × 166 + 4. The specification asks only for chunks \"approximately equal in size\". GCC, in the code it generates for `schedule(static)`, gives the first 1 000 mod 6 = 4 threads one iteration more, 167, and the other two 166: that is what eight sizes run here showed, and what the generated assembly computes. Thread 5 begins after 4 × 167 + 166 = {split_start}. Run on the server with `OMP_NUM_THREADS=6`:

```
{SPLIT_RUN}
```

The same rule gave 3, 3, 2, 2 for ten iterations on four threads. Another OpenMP library may round differently; a program that depends on the exact boundaries should use `schedule(static, k)`, whose chunks the specification fixes."
        ),
    )
    .hint("Divide 1 000 by 6 with a remainder. Which threads get the extra iterations?")
    .number(
        "triangletime",
        "A loop of 16 iterations in which iteration i (from 1 to 16) costs i units, such as a loop over the rows of a triangular matrix. With 4 threads and `schedule(static)`, when does the last thread finish?",
        tri_static,
        "units",
        &format!(
            "Each thread gets a block of 4. The last block is 13 + 14 + 15 + 16 = {} units, while thread 0's is 1 + 2 + 3 + 4 = 10. The work is 136 units, {} a thread if it were shared evenly, so `static` takes {} times as long as it needs to.

Dealing the iterations in turn, `static, 1`, gives the threads 28, 32, 36 and 40. The same on the server, 8 iterations of i + 1 ms on 2 threads, with the thread that ran each iteration and when each thread finished:

```
{TRI_RUN}
```

By the model, `static` finishes its threads at 1 + 2 + 3 + 4 = 10 ms and 5 + 6 + 7 + 8 = 26 ms, `static, 1` at 16 and 20, and `dynamic, 1` (with thread 1 taking the second iteration) at 16 and 20 as well. The run is close for `static` and further off for the others: the times are about, on two shared cores, with another session's compile on one of them, and in the `dynamic` run thread 1 started late, so thread 0 took both of the first two iterations.",
            tidy(tri_static, 1),
            tidy(tri_ideal, 1),
            tidy(tri_static / tri_ideal, 2),
        ),
    )
    .figure(
        fig("dpar-schedule").set("load", "triangle"),
        "A model of 16 iterations on a few threads. Choose the load (every iteration 4 units, iteration i costing i, or one of 20 units among fifteen of 2), the schedule and the threads. `dynamic` and `guided` pay a cost for every chunk they take from the shared counter, 0.5 units unless you change it; `static` divides the loop before it starts and pays nothing. A thread's bar shows its iterations in the order it ran them; the dashed line is the work divided evenly.",
    )
    .goal(
        "triangle",
        "With the triangular load and 4 threads, choose the schedule that finishes first.",
        fig("dpar-schedule").set("load", "triangle"),
        "load=triangle&threads=4&best=1",
        &format!(
            "`static, 1`, at {} units, against {} for `guided`, {} for `dynamic, 1` and {} for `static`. Dealing in turn spreads the cheap and the dear iterations evenly, and it costs nothing at run time.

`dynamic` balances what it cannot know in advance, and here the load is known: it is a triangle. It also takes the iterations in order, so the most expensive ones start last, and every one of its 16 grabs costs. Set the cost of a grab to 0 and `guided` wins by a little; on a real machine a grab is an atomic add on a shared counter, the contended line of the last lesson.

Now try the other two loads. With equal iterations `static` is best, at {}, and `dynamic` pays for 16 grabs to finish at {}. With one heavy iteration nothing static helps, since the heavy one sits in a block with three others: `static` takes {} and `dynamic` {}, because the other threads take all the rest while one works through the heavy one.",
            tidy(tri_cyclic, 2),
            tidy(tri_guided, 2),
            tidy(tri_dynamic, 2),
            tidy(tri_static, 2),
            tidy(flat_static, 2),
            tidy(flat_dynamic, 2),
            tidy(heavy_static, 2),
            tidy(heavy_dynamic, 2),
        ),
    )
    .hint("Try all four schedules on the triangle and compare the finishing times in the bottom line.")
    .text(
        &format!(
            r#"
**Floating-point sums.** `+` on floats is not associative: *Floating-point error and when it grows* showed that each addition rounds, so another grouping rounds other numbers and can change the last digits. A parallel sum is another grouping. The harmonic sum 1 + 1/2 + … + 1/10⁷ with `reduction(+:sum)`, built with GCC 15.2 and run with 1, 2, 2 and 4 threads:

```
{FSUM_RUN}
```

The same 2 threads gave the same bits twice, and that is luck, not a promise. The OpenMP 5.2 specification (5.5.6) says that the order in which a reduction's values are combined is unspecified, "Thus, when comparing sequential and parallel executions, or when comparing one parallel execution to another (even if the number of threads used is the same), bitwise-identical results are not guaranteed." A `static` schedule fixes which iterations each thread adds, not the order of the final combination.

Rayon says the same of `sum` in 1.12.0: the order is not specified, so for an operator that is not truly associative, floats among them, "the results are not fully deterministic". If you need the same bits on every run and on any number of threads, fix the tree yourself: sum chunks of a fixed size in parallel, keep the partial sums in order, and add those serially.

```rust
let parts: Vec<f64> = data.par_chunks(4096).map(|c| c.iter().sum::<f64>()).collect();
let total: f64 = parts.iter().sum();
```

`collect` into a `Vec` keeps the order of the chunks, so the grouping depends only on 4096, not on the threads.
"#
        ),
    )
    .figure(
        fig("dpar-reduce"),
        "Eight numbers combined by a tree, with the result of combining them in order, left to right, beside it. Choose the operator and a starting shape, or press a circle to regroup it: (a ∘ b) ∘ c becomes a ∘ (b ∘ c), which is exactly the step associativity allows. Integer sums, subtraction and the maximum use the integers; the float sum uses the numbers you choose.",
    )
    .goal(
        "wrong",
        "Find an operator and a tree that give a different answer from combining in order.",
        fig("dpar-reduce"),
        "differs=1&op=sub",
        &format!(
            "Subtraction. In order, 7 − (−3) − 12 − 5 − (−8) − 4 − 9 − (−2) = {}. The balanced tree computes ((7 − (−3)) − (12 − 5)) − ((−8 − 4) − (9 − (−2))) = 3 − (−23) = {}. Subtraction is not associative, so no regrouping is safe, and a parallel reduction with it is a different calculation.

The integer sum and the maximum give the same answer for every tree you can build, which is what associativity means. The float sum is the one in between: with the tenths, the balanced tree gives {} and the order gives {}, a difference in the last bit.",
            tidy(in_order(0, LEAVES).eval(&INTS, Op::Sub), 0),
            tidy(balanced(0, LEAVES).eval(&INTS, Op::Sub), 0),
            show_f64(tenths_pairs),
            show_f64(tenths_order),
        ),
    )
    .hint("Which of the four operators would a mathematician not call associative?")
    .number(
        "floatsum",
        "Four `f64` values: a = 2⁵³ = 9 007 199 254 740 992, b = 1, c = 1, d = −2⁵³. One thread computes ((a + b) + c) + d and gets 0. Two threads compute (a + b) and (c + d), and add the two. What do they get?",
        four_two,
        "",
        &format!(
            "Between 2⁵³ and 2⁵⁴ the gap between neighbouring `f64` values is 2, so 2⁵³ + 1 lies exactly halfway between 2⁵³ and 2⁵³ + 2. A tie rounds to the neighbour whose last bit is even, which is 2⁵³: the 1 is lost. In order, the second 1 is lost the same way, and 2⁵³ − 2⁵³ = {}.

With two threads, c + d = 1 − 2⁵³ = −(2⁵³ − 1), which is exact: below 2⁵³ the gap is 1. Then 2⁵³ − (2⁵³ − 1) = {}, exactly. The right answer is 2. Neither order is right, and the parallel one is closer: on long sums of same-signed numbers a tree is usually better than one running total, which is why pairwise summation exists. Set the figure to the float sum and the numbers 2⁵³ and ones to see eight of them.",
            tidy(four_order, 0),
            tidy(four_two, 0),
        ),
    )
    .with(fig("dpar-reduce").set("op", "fsum").set("data", "big"))
    .hint("What is the gap between neighbouring f64 values just above 2⁵³, and which way does a tie round?")
    .text(
        &format!(
            r#"
**How many threads.** OpenMP takes `OMP_NUM_THREADS`; unset, libgomp's manual says "one thread per CPU is used". Rayon takes `RAYON_NUM_THREADS`; unset, its 1.12.0 documentation of `ThreadPoolBuilder::num_threads` says it uses the number of logical CPUs, and points to `std::thread::available_parallelism` as the way to get the same number yourself. That function's documentation for Rust 1.99.1 says it takes the process's CPU affinity mask and cgroup quotas into account on Linux, so a pool sized from it in a container started with `--cpus=2` gets 2 threads. libgomp's manual names no quota. *Threads, locks and channels* showed what 64 threads do inside a quota of 2 CPUs; in a container, set `OMP_NUM_THREADS` yourself.

**The cost of going parallel.** A parallel loop wakes the pool, hands out the work and waits for the last thread: a fork and a join, with a cost that does not depend on the loop's length. On the server, an OpenMP `parallel for` of two iterations that do nothing, repeated 100 000 times:

```
{OVERHEAD_RUN}
```

About 2 to 4 µs a loop with two threads on two shared cores, and more on a node with many cores, where the join waits for the slowest of them. The Rust program above spawned fresh threads for every sweep, and its first line priced that at about 120 to 130 µs for two threads on the same busy machine: that is why Rayon and OpenMP keep a pool of threads that wait for the next loop. So a loop must be long enough to pay its fork-join.

**Where the memory lives.** On a node with two sockets, a page of memory sits beside the socket whose thread first wrote it, *Many at once* explained: **first touch**. A grid that one thread fills with zeros sits entirely beside one socket, and the threads on the other then read every cell through the link between the sockets. The rule: initialise in parallel what you compute in parallel, with the same division, so that each thread first touches the rows it will later sweep. In OpenMP that means the same `schedule(static)`, over the same number of iterations, on the loop that fills the grid as on the loops that use it, and threads pinned to their cores (`OMP_PROC_BIND=close` or `spread`), so that thread k stays on the socket where its rows are. The specification promises the same division only for loops in one parallel region (4.4.5); GCC gives it across regions too, but that is the implementation, not a promise. A Rayon pool does not promise which thread takes which piece, so on a two-socket machine `par_chunks_mut` fills only roughly where the sweeps will run.
"#
        ),
    )
    .figure(
        fig("dpar-overhead"),
        "A model, not a measurement: a loop of n iterations of t ns each takes n·t on one thread and n·t ÷ p + c on p threads, where c is the fixed cost of a fork-join. Set the loop's size, the threads, c and t; the curve is the speed-up against the size, on log scales, with the line where it breaks even.",
    )
    .goal(
        "breakeven",
        "Keep a fork-join of 5 µs and iterations of 1 ns. Find the size of loop at which 8 threads just break even: a speed-up within 5% of 1.",
        fig("dpar-overhead"),
        "threads=8&overhead=5&cost=1&even=1",
        &format!(
            "Break-even is where n·t = n·t ÷ p + c, that is n = c ÷ (t · (1 − 1/p)) = 5 000 ns ÷ (1 ns × 7/8) = {} iterations. The figure's nearest size, {}, gives a speed-up of {}.

A loop of 5 000 additions is not short by most people's standards, and it gains nothing from 8 threads. To get half of the ideal speed-up, 4, the loop needs n·t ÷ 8 = c, so n = c · p ÷ t = {} iterations. Two rules follow: make the parallel loop the outer one (the rows, not the cells of one row), and set `with_min_len` or a larger chunk so that no piece is smaller than what its overhead is worth.",
            whole(even.round() as u64),
            whole(even_n as u64),
            tidy(even_s, 3),
            whole(half.round() as u64),
        ),
    )
    .hint("Set the threads to 8 and move the size until the speed-up reads 1.")
    .text(
        r#"
**What you can do now**

- Find the dependences between a loop's iterations, and say whether it is parallel as written, a reduction, or neither.
- Write the same loop by hand with `thread::scope` and `chunks_mut`, with Rayon's `par_iter`, `par_chunks_mut`, `fold` and `reduce`, and with OpenMP's `parallel for` and `reduction`.
- Spot a variable OpenMP shares by default, and make the compiler ask with `default(none)`.
- Work out the chunks of `schedule(static)`, and choose between `static`, `static, 1`, `dynamic` and `guided` by the shape of the load.
- Explain why a parallel float sum changes its last digits, and fix the tree when the same bits matter.
- Say how many threads a pool starts, and from the fork-join cost, how long a loop must be before it gains.

Next: Work stealing, what the pool underneath does with the pieces.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, with no trailing zeros, and a
/// true minus sign.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// `value` to three significant digits: "4.17", "0.0694", "100".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value, places)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// A whole number with its thousands apart: "5 714".
fn whole(value: u64) -> String {
    grouped(u128::from(value))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// Which iterations depend on which.

/// The verdicts a body can get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Parallel,
    Reduction,
    Serial,
}

/// The verdicts: the value, the button's id, its label and how it is said.
const VERDICTS: [(Verdict, &str, &str, &str); 3] = [
    (
        Verdict::Parallel,
        "parallel",
        "Parallel",
        "parallel as written",
    ),
    (Verdict::Reduction, "reduction", "Reduction", "a reduction"),
    (
        Verdict::Serial,
        "serial",
        "Not as written",
        "not parallel as written",
    ),
];

/// The loop bodies: name, code, the label of its option.
const BODIES: [(&str, &str, &str); 5] = [
    ("scale", "b[i] = 2.0 * a[i]", "b = 2a"),
    (
        "jacobi",
        "new[i] = (old[i-1] + old[i+1]) / 2.0",
        "two grids",
    ),
    ("inplace", "u[i] = (u[i-1] + u[i+1]) / 2.0", "in place"),
    ("prefix", "a[i] = a[i-1] + a[i]", "prefix sum"),
    ("sum", "sum += a[i]", "sum"),
];

/// The iterations drawn: i = 1 to 8.
const ITERS: usize = 8;

/// A location: an array (or a scalar, at 0) and an index.
type Loc = (&'static str, i64);

/// What iteration `i` of body `body` reads and writes.
pub fn access(body: usize, i: i64) -> (Vec<Loc>, Vec<Loc>) {
    match body {
        0 => (vec![("a", i)], vec![("b", i)]),
        1 => (vec![("old", i - 1), ("old", i + 1)], vec![("new", i)]),
        2 => (vec![("u", i - 1), ("u", i + 1)], vec![("u", i)]),
        3 => (vec![("a", i - 1), ("a", i)], vec![("a", i)]),
        _ => (vec![("sum", 0), ("a", i)], vec![("sum", 0)]),
    }
}

/// The scalar a body only ever updates with an associative operator.
fn combined(body: usize) -> Option<&'static str> {
    (body == 4).then_some("sum")
}

/// The kinds of dependence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepKind {
    /// A later iteration reads what an earlier one wrote.
    Flow,
    /// A later iteration writes what an earlier one read.
    Anti,
    /// Both write.
    Output,
}

/// A dependence from iteration `from` to the later `to`, through `loc`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dep {
    pub from: usize,
    pub to: usize,
    pub kind: DepKind,
    pub loc: Loc,
}

/// Every dependence between the iterations of `body`.
pub fn deps(body: usize) -> Vec<Dep> {
    let mut out = Vec::new();
    for i in 1..=ITERS {
        for j in i + 1..=ITERS {
            let (ri, wi) = access(body, i as i64);
            let (rj, wj) = access(body, j as i64);
            for (kind, first, then) in [
                (DepKind::Flow, &wi, &rj),
                (DepKind::Anti, &ri, &wj),
                (DepKind::Output, &wi, &wj),
            ] {
                if let Some(loc) = first.iter().find(|l| then.contains(l)) {
                    out.push(Dep {
                        from: i,
                        to: j,
                        kind,
                        loc: *loc,
                    });
                }
            }
        }
    }
    out
}

/// What `body` is, from its dependences.
pub fn classify(body: usize) -> Verdict {
    let d = deps(body);
    if d.is_empty() {
        Verdict::Parallel
    } else if d.iter().all(|x| Some(x.loc.0) == combined(body)) {
        Verdict::Reduction
    } else {
        Verdict::Serial
    }
}

/// The pairs of iterations of `body` that conflict.
fn pairs(body: usize) -> usize {
    let mut p: Vec<(usize, usize)> = deps(body).iter().map(|d| (d.from, d.to)).collect();
    p.dedup();
    p.len()
}

/// A location as code: `u[4]`, `sum`.
fn loc_name((array, index): Loc) -> String {
    if array == "sum" {
        "sum".to_owned()
    } else {
        format!("{array}[{index}]")
    }
}

/// Five loop bodies, their dependences, and the owner's verdicts.
#[derive(Clone, Debug)]
pub struct Deps {
    body: usize,
    marks: [Option<Verdict>; 5],
    at: usize,
}

impl Deps {
    /// `body` names the body shown first.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("body", "scale");
        Self {
            body: BODIES.iter().position(|b| b.0 == name).unwrap_or(0),
            marks: [None; 5],
            at: 3,
        }
    }

    /// The bodies marked right.
    fn right(&self) -> usize {
        (0..BODIES.len())
            .filter(|b| self.marks[*b] == Some(classify(*b)))
            .count()
    }

    fn box_x(i: usize) -> f64 {
        14.0 + (i - 1) as f64 * 48.0
    }

    /// The dependences in a sentence.
    fn summary(&self) -> String {
        let d = deps(self.body);
        if d.is_empty() {
            return "no iteration touches what another writes".to_owned();
        }
        let count = |k: DepKind| d.iter().filter(|x| x.kind == k).count();
        let p = pairs(self.body);
        if let Some(scalar) = combined(self.body) {
            return format!("all {p} pairs conflict, only through {scalar}, which only + updates");
        }
        let mut parts = Vec::new();
        for (k, word) in [
            (DepKind::Flow, "flow"),
            (DepKind::Anti, "anti"),
            (DepKind::Output, "output"),
        ] {
            let c = count(k);
            if c > 0 {
                parts.push(format!("{c} {word}"));
            }
        }
        format!("{p} pairs conflict: {}", parts.join(", "))
    }

    fn mark_text(&self) -> String {
        match self.marks[self.body] {
            None => "not judged yet".to_owned(),
            Some(v) => {
                let said = VERDICTS.iter().find(|x| x.0 == v).map_or("", |x| x.3);
                let right = if v == classify(self.body) {
                    "right"
                } else {
                    "not right"
                };
                format!("you judged it {said}: {right}")
            }
        }
    }
}

impl Figure for Deps {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (_, code, _) = BODIES[self.body];
        svg.text((8.0, 16.0), "lf-small lf-muted", "for i in 1..=8:");
        svg.text((8.0, 36.0), "lf-mono", code);
        svg.text(
            (8.0, 60.0),
            "lf-small lf-muted",
            "above: a later iteration reads what this one wrote",
        );
        svg.text(
            (8.0, 76.0),
            "lf-small lf-muted",
            "below, dashed: a later one writes what this one read",
        );
        let (top, bottom) = (128.0, 158.0);
        let reduction = combined(self.body).is_some();
        for d in deps(self.body) {
            if d.to != d.from + 1 || d.kind == DepKind::Output {
                continue;
            }
            let x1 = Self::box_x(d.from) + 24.0;
            let x2 = Self::box_x(d.to) + 16.0;
            let mid = (x1 + x2) / 2.0;
            let (y, bend, class) = match (d.kind, reduction) {
                (DepKind::Flow, false) => (top, top - 44.0, "lf-bad-line"),
                (DepKind::Flow, true) => (top, top - 44.0, "lf-accent-line"),
                (_, false) => (bottom, bottom + 40.0, "lf-bad-line lf-dash"),
                (_, true) => (bottom, bottom + 40.0, "lf-accent-line lf-dash"),
            };
            svg.path(
                &format!("M{x1} {y} Q{mid} {bend} {x2} {y}"),
                &format!("lf-none {class}"),
            );
            let tip = if y == top { y - 1.0 } else { y + 1.0 };
            let back = if y == top { y - 9.0 } else { y + 9.0 };
            svg.arrow((x2 - 3.0, back), (x2, tip), class);
        }
        let (reads, writes) = access(self.body, self.at as i64);
        for i in 1..=ITERS {
            let x = Self::box_x(i);
            let class = if i == self.at {
                "lf-bit lf-chosen"
            } else {
                "lf-bit"
            };
            svg.hit(&format!("it:{i}"), &format!("Iteration {i}"), |s| {
                s.rect((x, top, 40.0, bottom - top), 4.0, class);
                s.text(
                    (x + 20.0, top + 19.0),
                    "lf-mid lf-small",
                    &format!("i = {i}"),
                );
            });
        }
        let list = |l: &[Loc]| {
            l.iter()
                .map(|x| loc_name(*x))
                .collect::<Vec<_>>()
                .join(", ")
        };
        svg.text(
            (8.0, 222.0),
            "lf-small",
            &format!(
                "iteration {} reads {}; writes {}",
                self.at,
                list(&reads),
                list(&writes)
            ),
        );
        svg.text((8.0, 242.0), "lf-small", &self.summary());
        let class = match self.marks[self.body] {
            None => "lf-small lf-muted",
            Some(v) if v == classify(self.body) => "lf-small lf-good",
            Some(_) => "lf-small lf-bad",
        };
        svg.text((8.0, 262.0), class, &self.mark_text());
        svg.text(
            (8.0, 282.0),
            "lf-small lf-bold",
            &format!("judged right: {} of 5", self.right()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = BODIES.iter().map(|b| b.2).collect();
        let mut out = vec![pick("body", "Loop body", &names, self.body)];
        for (_, id, label, _) in VERDICTS {
            out.push(button(id, label, true));
        }
        out
    }

    fn act(&mut self, action: &Action) {
        if let Some(b) = action.picked("body") {
            self.body = b.min(BODIES.len() - 1);
        }
        if let Some(id) = action.pressed()
            && let Some(v) = VERDICTS.iter().find(|x| x.1 == id)
        {
            self.marks[self.body] = Some(v.0);
        }
        if let Some(i) = action.hit("it:").and_then(|i| i.parse::<usize>().ok())
            && (1..=ITERS).contains(&i)
        {
            self.at = i;
        }
    }

    fn readout(&self) -> String {
        format!(
            "The body {} over iterations 1 to 8: {}. Iteration {} reads {} and writes {}. For this body, {}; {} of 5 bodies judged right.",
            BODIES[self.body].1,
            self.summary(),
            self.at,
            access(self.body, self.at as i64)
                .0
                .iter()
                .map(|l| loc_name(*l))
                .collect::<Vec<_>>()
                .join(" and "),
            access(self.body, self.at as i64)
                .1
                .iter()
                .map(|l| loc_name(*l))
                .collect::<Vec<_>>()
                .join(" and "),
            self.mark_text(),
            self.right(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => is(want, self.right() as f64),
            "body" => want == BODIES[self.body].0,
            _ => false,
        })
    }
}

// How OpenMP's schedules divide sixteen iterations.

/// The loads on offer: name and label.
const LOADS: [(&str, &str); 3] = [
    ("flat", "flat"),
    ("triangle", "triangle"),
    ("heavy", "one heavy"),
];

/// The schedules: name and label.
const SCHEDS: [(&str, &str); 4] = [
    ("static", "static"),
    ("static1", "static, 1"),
    ("dynamic", "dynamic, 1"),
    ("guided", "guided"),
];

/// The cost of taking a chunk from the shared counter, in the lesson.
const GRAB: f64 = 0.5;

/// The iterations of a load.
const S_ITERS: usize = 16;

/// The cost of each iteration of load `load`.
pub fn costs(load: usize) -> Vec<f64> {
    match load {
        0 => vec![4.0; S_ITERS],
        1 => (1..=S_ITERS).map(|i| i as f64).collect(),
        _ => {
            let mut v = vec![2.0; S_ITERS];
            v[0] = 20.0;
            v
        }
    }
}

/// How GCC's `schedule(static)` divides `n` iterations among `p`
/// threads: the first n mod p threads get one more. Each thread's first
/// iteration and count.
pub fn static_split(n: u32, p: u32) -> Vec<(u32, u32)> {
    let (q, t) = (n / p, n % p);
    (0..p)
        .map(|k| (q * k + k.min(t), q + u32::from(k < t)))
        .collect()
}

/// A chunk one thread ran: which iterations, when it took it, what the
/// taking cost, and when it ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub thread: usize,
    pub first: usize,
    pub len: usize,
    pub start: f64,
    pub grab: f64,
    pub end: f64,
}

/// The loop of `costs` run on `threads` threads under schedule `kind`
/// (an index of [`SCHEDS`]), where taking a chunk from the shared counter
/// costs `grab`.
pub fn schedule(costs: &[f64], threads: usize, kind: usize, grab: f64) -> Vec<Piece> {
    let n = costs.len();
    let work = |first: usize, len: usize| costs[first..first + len].iter().sum::<f64>();
    let mut out = Vec::new();
    match kind {
        0 => {
            for (k, (first, len)) in static_split(n as u32, threads as u32).iter().enumerate() {
                let (first, len) = (*first as usize, *len as usize);
                if len > 0 {
                    out.push(Piece {
                        thread: k,
                        first,
                        len,
                        start: 0.0,
                        grab: 0.0,
                        end: work(first, len),
                    });
                }
            }
        }
        1 => {
            let mut free = vec![0.0; threads];
            for (i, cost) in costs.iter().enumerate() {
                let k = i % threads;
                let start = free[k];
                free[k] += cost;
                out.push(Piece {
                    thread: k,
                    first: i,
                    len: 1,
                    start,
                    grab: 0.0,
                    end: free[k],
                });
            }
        }
        _ => {
            let mut free = vec![0.0_f64; threads];
            let mut next = 0;
            while next < n {
                let k = (1..threads).fold(0, |k, t| if free[t] < free[k] - 1e-12 { t } else { k });
                let left = n - next;
                let len = if kind == 2 {
                    1
                } else {
                    left.div_ceil(threads).max(1)
                };
                let start = free[k];
                free[k] += grab + work(next, len);
                out.push(Piece {
                    thread: k,
                    first: next,
                    len,
                    start,
                    grab,
                    end: free[k],
                });
                next += len;
            }
        }
    }
    out
}

/// When the last thread finishes.
pub fn finish(pieces: &[Piece]) -> f64 {
    pieces.iter().map(|p| p.end).fold(0.0, f64::max)
}

/// Sixteen iterations, a load, a schedule and a few threads.
#[derive(Clone, Debug)]
pub struct Schedule {
    load: usize,
    kind: usize,
    threads: usize,
    grab: f64,
}

impl Schedule {
    /// `load` (`flat`, `triangle`, `heavy`), `schedule` (`static`,
    /// `static1`, `dynamic`, `guided`), `threads` (2 to 8) and `grab`.
    pub fn new(spec: &FigureSpec) -> Self {
        let load = spec.text("load", "flat");
        let kind = spec.text("schedule", "static");
        Self {
            load: LOADS.iter().position(|l| l.0 == load).unwrap_or(0),
            kind: SCHEDS.iter().position(|s| s.0 == kind).unwrap_or(0),
            threads: stop(spec.number("threads", 4.0), 2, 8) as usize,
            grab: (spec.number("grab", GRAB) * 4.0).round().clamp(0.0, 8.0) / 4.0,
        }
    }

    fn run(&self, kind: usize) -> Vec<Piece> {
        schedule(&costs(self.load), self.threads, kind, self.grab)
    }

    fn finishes(&self) -> [f64; 4] {
        [0, 1, 2, 3].map(|k| finish(&self.run(k)))
    }

    fn ideal(&self) -> f64 {
        costs(self.load).iter().sum::<f64>() / self.threads as f64
    }

    /// Whether the schedule chosen finishes first (ties count).
    fn best(&self) -> bool {
        let f = self.finishes();
        let least = f.iter().copied().fold(f64::INFINITY, f64::min);
        f[self.kind] <= least + 1e-9
    }
}

impl Figure for Schedule {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let mine = finish(&self.run(self.kind));
        let all = self.finishes();
        let scale = all.iter().copied().fold(1.0, f64::max);
        let (left, right) = (64.0, 390.0);
        let x = |t: f64| left + (right - left) * t / scale;
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} load, {} threads, {}, a grab costs {}",
                LOADS[self.load].1,
                self.threads,
                SCHEDS[self.kind].1,
                tidy(self.grab, 2)
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small lf-bold",
            &format!(
                "last thread done at {}; the work shared evenly: {}",
                tidy(mine, 2),
                tidy(self.ideal(), 2)
            ),
        );
        let row = (190.0 / self.threads as f64).min(28.0);
        let top = 50.0;
        for k in 0..self.threads {
            let y = top + row * k as f64;
            svg.text(
                (8.0, y + row / 2.0 + 4.0),
                "lf-small",
                &format!("thread {k}"),
            );
            svg.rect((left, y + 2.0, right - left, row - 4.0), 2.0, "lf-soft");
        }
        let costs = costs(self.load);
        for p in self.run(self.kind) {
            let y = top + row * p.thread as f64 + 3.0;
            let h = row - 6.0;
            let mut t = p.start;
            if p.grab > 0.0 {
                svg.rect((x(t), y, x(t + p.grab) - x(t), h), 0.0, "lf-box");
                t += p.grab;
            }
            for (i, cost) in costs.iter().enumerate().skip(p.first).take(p.len) {
                let w = x(t + cost) - x(t);
                let class = if i % 2 == 0 { "lf-c1" } else { "lf-c2" };
                svg.rect((x(t), y, w, h), 2.0, class);
                if w >= 15.0 && h >= 12.0 {
                    svg.text(
                        (x(t) + w / 2.0, y + h / 2.0 + 4.0),
                        "lf-mid lf-small",
                        &i.to_string(),
                    );
                }
                t += cost;
            }
        }
        let bottom = top + row * self.threads as f64;
        let ideal = x(self.ideal());
        svg.line(
            (ideal, top - 4.0),
            (ideal, bottom + 2.0),
            "lf-accent-line lf-dash",
        );
        svg.line((left, bottom + 6.0), (right, bottom + 6.0), "lf-rule");
        for t in [0.0, scale / 2.0, scale] {
            let anchor = if t == 0.0 {
                "lf-small lf-muted"
            } else {
                "lf-mid lf-small lf-muted"
            };
            let at = if t >= scale { x(t) - 8.0 } else { x(t) };
            svg.text((at, bottom + 18.0), anchor, &tidy(t, 1));
        }
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            "time; the dashed line is the work shared evenly",
        );
        let line = SCHEDS
            .iter()
            .zip(all)
            .map(|(s, f)| format!("{} {}", s.1, tidy(f, 2)))
            .collect::<Vec<_>>()
            .join(" · ");
        svg.text((8.0, 294.0), "lf-small", &line);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let loads: Vec<&str> = LOADS.iter().map(|l| l.1).collect();
        let scheds: Vec<&str> = SCHEDS.iter().map(|s| s.1).collect();
        vec![
            pick("load", "Load", &loads, self.load),
            pick("schedule", "Schedule", &scheds, self.kind),
            slider(
                "threads",
                "Threads",
                (2.0, 8.0, 1.0),
                self.threads as f64,
                self.threads.to_string(),
            ),
            slider(
                "grab",
                "Cost of a grab",
                (0.0, 2.0, 0.25),
                self.grab,
                tidy(self.grab, 2),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(l) = action.picked("load") {
            self.load = l.min(LOADS.len() - 1);
        }
        if let Some(s) = action.picked("schedule") {
            self.kind = s.min(SCHEDS.len() - 1);
        }
        if let Some(v) = action.set("threads") {
            self.threads = stop(v, 2, 8) as usize;
        }
        if let Some(v) = action.set("grab")
            && v.is_finite()
        {
            self.grab = (v * 4.0).round().clamp(0.0, 8.0) / 4.0;
        }
    }

    fn readout(&self) -> String {
        let all = self.finishes();
        format!(
            "Sixteen iterations of the {} load on {} threads under {} finish at {} units, against {} if the work were shared evenly; static {}, static, 1 {}, dynamic, 1 {}, guided {}.",
            LOADS[self.load].1,
            self.threads,
            SCHEDS[self.kind].1,
            tidy(all[self.kind], 2),
            tidy(self.ideal(), 2),
            tidy(all[0], 2),
            tidy(all[1], 2),
            tidy(all[2], 2),
            tidy(all[3], 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "load" => want == LOADS[self.load].0,
            "schedule" => want == SCHEDS[self.kind].0,
            "threads" => is(want, self.threads as f64),
            "best" => flag(want, self.best()),
            "finish_max" => at_most(want, finish(&self.run(self.kind))),
            _ => false,
        })
    }
}

// A reduction tree.

/// The leaves of the tree.
const LEAVES: usize = 8;
/// 2⁵³.
const TWO53: f64 = 9_007_199_254_740_992.0;
/// The integers.
const INTS: [f64; LEAVES] = [7.0, -3.0, 12.0, 5.0, -8.0, 4.0, 9.0, -2.0];
/// The tenths.
const TENTHS: [f64; LEAVES] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
/// 2⁵³, six ones and −2⁵³.
const BIG: [f64; LEAVES] = [TWO53, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, -TWO53];

/// The operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    ISum,
    FSum,
    Sub,
    Max,
}

/// The operators: value, name, label.
const OPS: [(Op, &str, &str); 4] = [
    (Op::ISum, "isum", "i64 +"),
    (Op::FSum, "fsum", "f64 +"),
    (Op::Sub, "sub", "i64 −"),
    (Op::Max, "max", "max"),
];

/// The float data: name, label.
const DATA: [(&str, &str); 2] = [("tenths", "0.1 to 0.8"), ("big", "2⁵³ and ones")];

/// The starting shapes: name, label.
const SHAPES: [(&str, &str); 4] = [
    ("order", "in order"),
    ("balanced", "balanced"),
    ("two", "2 threads"),
    ("four", "4 threads"),
];

impl Op {
    fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            Self::ISum | Self::FSum => a + b,
            Self::Sub => a - b,
            Self::Max => a.max(b),
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::ISum | Self::FSum => "+",
            Self::Sub => "−",
            Self::Max => "max",
        }
    }
}

/// A tree that combines the leaves `lo..hi`.
#[derive(Clone, Debug, PartialEq)]
pub enum Tree {
    Leaf(usize),
    Join(Box<Tree>, Box<Tree>),
}

fn join(a: Tree, b: Tree) -> Tree {
    Tree::Join(Box::new(a), Box::new(b))
}

/// The leaves `lo..hi` combined left to right.
pub fn in_order(lo: usize, hi: usize) -> Tree {
    (lo + 1..hi).fold(Tree::Leaf(lo), |acc, k| join(acc, Tree::Leaf(k)))
}

/// The leaves `lo..hi` combined in halves.
pub fn balanced(lo: usize, hi: usize) -> Tree {
    if hi - lo == 1 {
        Tree::Leaf(lo)
    } else {
        let mid = lo + (hi - lo) / 2;
        join(balanced(lo, mid), balanced(mid, hi))
    }
}

/// A starting shape.
fn preset(shape: usize) -> Tree {
    match shape {
        1 => balanced(0, LEAVES),
        2 => join(in_order(0, 4), in_order(4, 8)),
        3 => join(
            join(join(in_order(0, 2), in_order(2, 4)), in_order(4, 6)),
            in_order(6, 8),
        ),
        _ => in_order(0, LEAVES),
    }
}

impl Tree {
    /// The leaves it covers, `lo..hi`.
    pub fn span(&self) -> (usize, usize) {
        match self {
            Self::Leaf(k) => (*k, k + 1),
            Self::Join(a, b) => (a.span().0, b.span().1),
        }
    }

    /// Joins on the longest path to a leaf.
    pub fn height(&self) -> usize {
        match self {
            Self::Leaf(_) => 0,
            Self::Join(a, b) => 1 + a.height().max(b.height()),
        }
    }

    pub fn eval(&self, values: &[f64], op: Op) -> f64 {
        match self {
            Self::Leaf(k) => values[*k],
            Self::Join(a, b) => op.apply(a.eval(values, op), b.eval(values, op)),
        }
    }

    /// Regroup the join over `span`: (a ∘ b) ∘ c becomes a ∘ (b ∘ c), or
    /// else a ∘ (b ∘ c) becomes (a ∘ b) ∘ c. Whether there was one.
    pub fn regroup(&mut self, span: (usize, usize)) -> bool {
        if self.span() == span {
            let old = std::mem::replace(self, Self::Leaf(0));
            *self = match old {
                Self::Join(l, r) => match (*l, *r) {
                    (Self::Join(a, b), c) => Self::Join(a, Box::new(Self::Join(b, Box::new(c)))),
                    (a, Self::Join(b, c)) => Self::Join(Box::new(Self::Join(Box::new(a), b)), c),
                    (a, b) => join(a, b),
                },
                leaf => leaf,
            };
            return true;
        }
        match self {
            Self::Leaf(_) => false,
            Self::Join(a, b) => a.regroup(span) || b.regroup(span),
        }
    }
}

/// An `f64` as people read it: the shortest that reads back the same, a
/// true minus, and the neighbours of 2⁵³ as 2⁵³ ± k.
fn show_f64(v: f64) -> String {
    if v.abs() >= TWO53 / 2.0 {
        let (sign, base) = if v < 0.0 {
            ("−", -TWO53)
        } else {
            ("", TWO53)
        };
        let d = v - base;
        let rest = if d == 0.0 {
            String::new()
        } else if d > 0.0 {
            format!("+{}", tidy(d, 0))
        } else {
            tidy(d, 0)
        };
        return format!("{sign}2⁵³{rest}");
    }
    format!("{v}").replace('-', "−")
}

/// Eight numbers, a tree and an operator.
#[derive(Clone, Debug)]
pub struct Reduce {
    op: Op,
    data: usize,
    shape: usize,
    tree: Tree,
}

impl Reduce {
    /// `op` (`isum`, `fsum`, `sub`, `max`), `data` (`tenths`, `big`) and
    /// `shape` (`order`, `balanced`, `two`, `four`).
    pub fn new(spec: &FigureSpec) -> Self {
        let op = spec.text("op", "isum");
        let data = spec.text("data", "tenths");
        let shape = spec.text("shape", "order");
        let shape = SHAPES.iter().position(|s| s.0 == shape).unwrap_or(0);
        Self {
            op: OPS.iter().find(|o| o.1 == op).map_or(Op::ISum, |o| o.0),
            data: DATA.iter().position(|d| d.0 == data).unwrap_or(0),
            shape,
            tree: preset(shape),
        }
    }

    fn values(&self) -> [f64; LEAVES] {
        match (self.op, self.data) {
            (Op::FSum, 0) => TENTHS,
            (Op::FSum, _) => BIG,
            _ => INTS,
        }
    }

    fn result(&self) -> f64 {
        self.tree.eval(&self.values(), self.op)
    }

    fn serial(&self) -> f64 {
        in_order(0, LEAVES).eval(&self.values(), self.op)
    }

    fn differs(&self) -> bool {
        self.result().to_bits() != self.serial().to_bits()
    }

    fn op_index(&self) -> usize {
        OPS.iter().position(|o| o.0 == self.op).unwrap_or(0)
    }

    fn shape_name(&self) -> String {
        SHAPES
            .iter()
            .enumerate()
            .find(|(k, _)| preset(*k) == self.tree)
            .map_or("a tree of your own".to_owned(), |(_, s)| {
                format!("the {} tree", s.1)
            })
    }

    fn leaf_x(k: usize) -> f64 {
        25.0 + 50.0 * k as f64
    }

    /// The node's centre.
    fn place(tree: &Tree) -> (f64, f64) {
        match tree {
            Tree::Leaf(k) => (Self::leaf_x(*k), 272.0),
            Tree::Join(a, b) => {
                let (xa, _) = Self::place(a);
                let (xb, _) = Self::place(b);
                ((xa + xb) / 2.0, 272.0 - 30.0 * tree.height() as f64)
            }
        }
    }

    fn draw_tree(&self, svg: &mut Svg, tree: &Tree) {
        let Tree::Join(a, b) = tree else { return };
        let (x, y) = Self::place(tree);
        for child in [a.as_ref(), b.as_ref()] {
            let (cx, cy) = Self::place(child);
            let cy = if matches!(child, Tree::Leaf(_)) {
                cy - 12.0
            } else {
                cy - 11.0
            };
            svg.line((x, y + 11.0), (cx, cy), "lf-line");
            self.draw_tree(svg, child);
        }
        let (lo, hi) = tree.span();
        let value = tree.eval(&self.values(), self.op);
        let label = if self.op == Op::FSum {
            "+".to_owned()
        } else {
            tidy(value, 0)
        };
        svg.hit(
            &format!("node:{lo}-{hi}"),
            &format!(
                "Regroup the {} of numbers {} to {}",
                self.op.symbol(),
                lo + 1,
                hi
            ),
            |s| {
                s.circle((x, y), 11.0, "lf-bit");
                s.text((x, y + 4.0), "lf-mid lf-small", &label);
            },
        );
    }
}

impl Figure for Reduce {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} over eight numbers, {}",
                OPS[self.op_index()].2,
                self.shape_name()
            ),
        );
        let verdict = if self.differs() {
            "different"
        } else {
            "the same"
        };
        let class = if self.differs() {
            "lf-small lf-bold lf-bad"
        } else {
            "lf-small lf-bold lf-good"
        };
        svg.text(
            (8.0, 32.0),
            class,
            &format!(
                "this tree {}, in order {}: {verdict}",
                show_f64(self.result()),
                show_f64(self.serial())
            ),
        );
        self.draw_tree(&mut svg, &self.tree);
        for (k, v) in self.values().iter().enumerate() {
            let x = Self::leaf_x(k);
            svg.rect((x - 23.0, 260.0, 46.0, 24.0), 3.0, "lf-box");
            svg.text((x, 276.0), "lf-mid lf-small", &show_f64(*v));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let ops: Vec<&str> = OPS.iter().map(|o| o.2).collect();
        let shapes: Vec<&str> = SHAPES.iter().map(|s| s.1).collect();
        let data: Vec<&str> = DATA.iter().map(|d| d.1).collect();
        vec![
            pick("op", "Operator", &ops, self.op_index()),
            pick("shape", "Start from", &shapes, self.shape),
            pick("data", "Floats", &data, self.data),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("op") {
            self.op = OPS[o.min(OPS.len() - 1)].0;
        }
        if let Some(s) = action.picked("shape") {
            self.shape = s.min(SHAPES.len() - 1);
            self.tree = preset(self.shape);
        }
        if let Some(d) = action.picked("data") {
            self.data = d.min(DATA.len() - 1);
        }
        if let Some(span) = action.hit("node:")
            && let Some((lo, hi)) = span.split_once('-')
            && let (Ok(lo), Ok(hi)) = (lo.parse::<usize>(), hi.parse::<usize>())
        {
            self.tree.regroup((lo, hi));
        }
    }

    fn readout(&self) -> String {
        let numbers = self
            .values()
            .iter()
            .map(|v| show_f64(*v))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Combining {numbers} with {} by {} gives {}, and in order {}: {}.",
            OPS[self.op_index()].2,
            self.shape_name(),
            show_f64(self.result()),
            show_f64(self.serial()),
            if self.differs() {
                "a different answer"
            } else {
                "the same answer"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "op" => want == OPS[self.op_index()].1,
            "data" => want == DATA[self.data].0,
            "differs" => flag(want, self.differs()),
            _ => false,
        })
    }
}

// What a fork-join costs.

/// The thread counts on offer.
const P_STOPS: [f64; 6] = [2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
/// The fork-join costs on offer, in µs.
const C_STOPS: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
/// The costs of an iteration on offer, in ns.
const T_STOPS: [f64; 5] = [0.5, 1.0, 2.0, 5.0, 10.0];
/// The size, as a power of ten, nearest break-even for the lesson's goal.
const GOAL_EXP: f64 = 3.75;

/// The iterations of a loop of 10^`exp`.
fn iterations(exp: f64) -> f64 {
    10_f64.powf(exp).round()
}

/// The speed-up of `n` iterations of `t` ns on `p` threads, with a
/// fork-join of `c` µs.
pub fn speedup(n: f64, t: f64, c: f64, p: f64) -> f64 {
    let one = n * t;
    one / (one / p + c * 1000.0)
}

/// The size at which `p` threads break even.
pub fn break_even(t: f64, c: f64, p: f64) -> f64 {
    c * 1000.0 / (t * (1.0 - 1.0 / p))
}

/// The size at which `p` threads reach half of the ideal speed-up.
pub fn half_ideal(t: f64, c: f64, p: f64) -> f64 {
    c * 1000.0 * p / t
}

/// A time in ns as people say it.
fn span_ns(ns: f64) -> String {
    if ns >= 1e6 {
        format!("{} ms", sig(ns / 1e6))
    } else if ns >= 1e3 {
        format!("{} µs", sig(ns / 1e3))
    } else {
        format!("{} ns", sig(ns))
    }
}

/// A loop's size against a fork-join's fixed cost.
#[derive(Clone, Debug)]
pub struct Overhead {
    exp: f64,
    p: usize,
    c: usize,
    t: usize,
}

impl Overhead {
    /// `n` iterations (100 to 10⁷), `threads`, `overhead` in µs and
    /// `cost` in ns, each to the nearest stop.
    pub fn new(spec: &FigureSpec) -> Self {
        let near = |stops: &[f64], v: f64| {
            (0..stops.len())
                .min_by(|a, b| (stops[*a] - v).abs().total_cmp(&(stops[*b] - v).abs()))
                .unwrap_or(0)
        };
        Self {
            exp: Self::snap(spec.number("n", 1000.0).max(1.0).log10()),
            p: near(&P_STOPS, spec.number("threads", 8.0)),
            c: near(&C_STOPS, spec.number("overhead", 5.0)),
            t: near(&T_STOPS, spec.number("cost", 1.0)),
        }
    }

    fn snap(exp: f64) -> f64 {
        if exp.is_finite() {
            ((exp * 20.0).round() / 20.0).clamp(2.0, 7.0)
        } else {
            2.0
        }
    }

    fn n(&self) -> f64 {
        iterations(self.exp)
    }

    fn s(&self) -> f64 {
        speedup(self.n(), T_STOPS[self.t], C_STOPS[self.c], P_STOPS[self.p])
    }

    fn even(&self) -> f64 {
        break_even(T_STOPS[self.t], C_STOPS[self.c], P_STOPS[self.p])
    }

    fn y(s: f64) -> f64 {
        240.0 - (s.log10() + 2.0).clamp(0.0, 4.0) / 4.0 * 176.0
    }

    fn x(exp: f64) -> f64 {
        52.0 + (exp - 2.0) / 5.0 * 336.0
    }
}

impl Figure for Overhead {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (t, c, p) = (T_STOPS[self.t], C_STOPS[self.c], P_STOPS[self.p]);
        let n = self.n();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} iterations of {} ns; fork-join {} µs; {} threads",
                whole(n as u64),
                tidy(t, 1),
                tidy(c, 0),
                p
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small lf-bold",
            &format!(
                "1 thread {}, {} threads {}: speed-up {}",
                span_ns(n * t),
                p,
                span_ns(n * t / p + c * 1000.0),
                tidy(self.s(), 2)
            ),
        );
        svg.text(
            (8.0, 48.0),
            "lf-small",
            &format!(
                "breaks even at {} iterations",
                whole(self.even().round() as u64)
            ),
        );
        for (s, word) in [
            (0.01, "0.01"),
            (0.1, "0.1"),
            (1.0, "1"),
            (10.0, "10"),
            (100.0, "100"),
        ] {
            let y = Self::y(s);
            let class = if s == 1.0 { "lf-line" } else { "lf-rule" };
            svg.line((52.0, y), (388.0, y), class);
            svg.text((46.0, y + 4.0), "lf-end lf-small lf-muted", word);
        }
        let ideal = Self::y(p);
        svg.line((52.0, ideal), (388.0, ideal), "lf-accent-line lf-dash");
        svg.text(
            (388.0, ideal - 4.0),
            "lf-end lf-small lf-accent",
            &format!("{p} threads"),
        );
        let mut d = String::new();
        let mut e = 2.0;
        while e <= 7.0 + 1e-9 {
            let s = speedup(iterations(e), t, c, p);
            let cmd = if d.is_empty() { 'M' } else { 'L' };
            let _ = write!(d, "{cmd}{:.1} {:.1} ", Self::x(e), Self::y(s));
            e += 0.05;
        }
        svg.path(d.trim_end(), "lf-none lf-good-line");
        let ex = self.even().log10();
        if (2.0..=7.0).contains(&ex) {
            let x = Self::x(ex);
            svg.line(
                (x, Self::y(100.0)),
                (x, Self::y(0.01)),
                "lf-bad-line lf-dash lf-thin",
            );
        }
        svg.circle((Self::x(self.exp), Self::y(self.s())), 5.0, "lf-dot");
        for k in 2..=7 {
            svg.text(
                (Self::x(f64::from(k)), 258.0),
                "lf-mid lf-small lf-muted",
                &format!("10{}", ["²", "³", "⁴", "⁵", "⁶", "⁷"][k as usize - 2]),
            );
        }
        svg.text(
            (220.0, 280.0),
            "lf-mid lf-small lf-muted",
            "iterations in the loop; speed-up on the left",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Iterations",
                (2.0, 7.0, 0.05),
                self.exp,
                whole(self.n() as u64),
            ),
            slider(
                "threads",
                "Threads",
                (0.0, 5.0, 1.0),
                self.p as f64,
                tidy(P_STOPS[self.p], 0),
            ),
            slider(
                "overhead",
                "Fork-join",
                (0.0, 5.0, 1.0),
                self.c as f64,
                format!("{} µs", tidy(C_STOPS[self.c], 0)),
            ),
            slider(
                "cost",
                "An iteration",
                (0.0, 4.0, 1.0),
                self.t as f64,
                format!("{} ns", tidy(T_STOPS[self.t], 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.exp = Self::snap(v);
        }
        if let Some(v) = action.set("threads") {
            self.p = stop(v, 0, 5) as usize;
        }
        if let Some(v) = action.set("overhead") {
            self.c = stop(v, 0, 5) as usize;
        }
        if let Some(v) = action.set("cost") {
            self.t = stop(v, 0, 4) as usize;
        }
    }

    fn readout(&self) -> String {
        let (t, c, p) = (T_STOPS[self.t], C_STOPS[self.c], P_STOPS[self.p]);
        let n = self.n();
        format!(
            "A loop of {} iterations of {} ns takes {} on one thread and {} on {} threads with a fork-join of {} µs, a speed-up of {}; it breaks even at {} iterations.",
            whole(n as u64),
            tidy(t, 1),
            span_ns(n * t),
            span_ns(n * t / p + c * 1000.0),
            p,
            tidy(c, 0),
            tidy(self.s(), 2),
            whole(self.even().round() as u64),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "threads" => is(want, P_STOPS[self.p]),
            "overhead" => is(want, C_STOPS[self.c]),
            "cost" => is(want, T_STOPS[self.t]),
            "even" => flag(want, (self.s() - 1.0).abs() <= 0.05),
            "speedup_min" => at_least(want, self.s()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = loops();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 3);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let answer = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .map(|q| q.answer.clone())
        };
        assert!(
            matches!(answer(".staticsplit"), Some(Answer::Number { value, .. }) if value == 834.0)
        );
        assert!(
            matches!(answer(".triangletime"), Some(Answer::Number { value, .. }) if value == 58.0)
        );
        assert!(matches!(answer(".floatsum"), Some(Answer::Number { value, .. }) if value == 1.0));
        // The quoted runs say what the text says of them.
        assert!(SPLIT_RUN.contains("thread 5: 834 to 999"));
        assert!(SCHED_RUN.contains("static             0 0 0 1 1 1 2 2 3 3"));
        assert!(SHARED_RUN.contains("-O2:\n1000000 of 1000000"));
        assert_eq!(
            RUST_RUN
                .lines()
                .filter(|l| l.ends_with("sum = 613185.0797719657"))
                .count(),
            4
        );
        assert!(REFUSED.starts_with("error[E0499]"));
        assert!(
            FSUM_RUN
                .lines()
                .filter(|l| l.contains("16.69531136585"))
                .count()
                == 4
        );
    }

    #[test]
    fn the_dependences_are_found() {
        assert!(deps(0).is_empty() && deps(1).is_empty());
        let inplace = deps(2);
        assert_eq!(
            inplace.iter().filter(|d| d.kind == DepKind::Flow).count(),
            7
        );
        assert_eq!(
            inplace.iter().filter(|d| d.kind == DepKind::Anti).count(),
            7
        );
        assert_eq!(pairs(2), 7);
        let prefix = deps(3);
        assert_eq!(prefix.len(), 7);
        assert!(
            prefix
                .iter()
                .all(|d| d.kind == DepKind::Flow && d.to == d.from + 1)
        );
        assert_eq!(pairs(4), 28);
        assert_eq!(deps(4).len(), 84);
        let verdicts: Vec<Verdict> = (0..5).map(classify).collect();
        assert_eq!(
            verdicts,
            [
                Verdict::Parallel,
                Verdict::Parallel,
                Verdict::Serial,
                Verdict::Serial,
                Verdict::Reduction
            ]
        );
    }

    #[test]
    fn the_deps_goal_takes_all_five() {
        let mut d = Deps::new(&fig("dpar-deps"));
        let goal = "right=5";
        assert!(!d.reached(goal));
        for (b, id) in ["parallel", "parallel", "serial", "serial", "reduction"]
            .iter()
            .enumerate()
        {
            d.act(&choose("body", b));
            d.act(&press(id));
        }
        assert!(d.reached(goal));
        d.act(&choose("body", 2));
        d.act(&press("reduction"));
        assert!(!d.reached(goal));
        d.act(&Action::Hit("it:5".to_owned()));
        let shown = d.draw();
        assert!(
            shown.contains("iteration 5 reads u[4], u[6]; writes u[5]"),
            "{shown}"
        );
        assert!(shown.contains("7 pairs conflict: 7 flow, 7 anti"));
        assert!(d.readout().contains("judged right"));
    }

    #[test]
    fn the_schedules_divide_as_the_model_says() {
        assert_eq!(static_split(10, 4), vec![(0, 3), (3, 3), (6, 2), (8, 2)]);
        assert_eq!(static_split(1000, 6)[5], (834, 166));
        let tri = costs(1);
        let f: Vec<f64> = (0..4)
            .map(|k| finish(&schedule(&tri, 4, k, GRAB)))
            .collect();
        assert_eq!(f, vec![58.0, 40.0, 42.0, 40.5]);
        let f0: Vec<f64> = (0..4).map(|k| finish(&schedule(&tri, 4, k, 0.0))).collect();
        assert_eq!(f0, vec![58.0, 40.0, 40.0, 39.0]);
        let flat = costs(0);
        let f: Vec<f64> = (0..4)
            .map(|k| finish(&schedule(&flat, 4, k, GRAB)))
            .collect();
        assert_eq!(f, vec![16.0, 16.0, 18.0, 17.5]);
        let heavy = costs(2);
        let f: Vec<f64> = (0..4)
            .map(|k| finish(&schedule(&heavy, 4, k, GRAB)))
            .collect();
        assert_eq!(f, vec![26.0, 26.0, 20.5, 26.5]);
        // Guided's chunks shrink: 4, 3, 3, 2, then ones.
        let lens: Vec<usize> = schedule(&flat, 4, 3, 0.0).iter().map(|p| p.len).collect();
        assert_eq!(lens, vec![4, 3, 3, 2, 1, 1, 1, 1]);
        // Every iteration runs exactly once.
        for kind in 0..4 {
            let total: usize = schedule(&tri, 3, kind, 0.25).iter().map(|p| p.len).sum();
            assert_eq!(total, 16);
        }
        // The two-thread run on the server, by the model: 10 and 26.
        let eight: Vec<f64> = (1..=8).map(f64::from).collect();
        let s = schedule(&eight, 2, 0, 0.0);
        assert_eq!((s[0].end, s[1].end), (10.0, 26.0));
        let s = schedule(&eight, 2, 1, 0.0);
        assert_eq!(finish(&s), 20.0);
        let s = schedule(&eight, 2, 2, 0.0);
        let ends: Vec<f64> = (0..2)
            .map(|k| {
                s.iter()
                    .filter(|p| p.thread == k)
                    .map(|p| p.end)
                    .fold(0.0, f64::max)
            })
            .collect();
        assert_eq!(ends, vec![16.0, 20.0]);
    }

    #[test]
    fn the_schedule_goal_is_static_one_on_the_triangle() {
        let mut s = Schedule::new(&fig("dpar-schedule").set("load", "triangle"));
        let goal = "load=triangle&threads=4&best=1";
        assert!(!s.reached(goal));
        for k in [0, 2, 3] {
            s.act(&choose("schedule", k));
            assert!(!s.reached(goal), "{k}");
        }
        s.act(&choose("schedule", 1));
        assert!(s.reached(goal));
        assert!(
            s.draw()
                .contains("static 58 · static, 1 40 · dynamic, 1 42 · guided 40.5")
        );
        // With free grabs, guided is first.
        s.act(&set("grab", 0.0));
        assert!(!s.reached(goal));
        s.act(&choose("schedule", 3));
        assert!(s.reached(goal));
        // On the flat load static wins.
        s.act(&set("grab", 0.5));
        s.act(&choose("load", 0));
        s.act(&choose("schedule", 0));
        assert!(s.reached("load=flat&best=1"));
        assert!(s.readout().contains("finish at 16 units"));
    }

    #[test]
    fn regrouping_keeps_the_leaves() {
        let mut t = in_order(0, LEAVES);
        assert_eq!(t.height(), 7);
        assert!(t.regroup((0, 8)));
        assert_eq!(t.span(), (0, 8));
        assert_eq!(t.height(), 6);
        assert_eq!(t.eval(&INTS, Op::ISum), INTS.iter().sum::<f64>());
        assert!(!t.regroup((3, 5)));
        assert_eq!(balanced(0, LEAVES).height(), 3);
        // Associative operators do not care.
        for shape in 0..4 {
            let tree = preset(shape);
            assert_eq!(tree.eval(&INTS, Op::ISum), 24.0);
            assert_eq!(tree.eval(&INTS, Op::Max), 12.0);
        }
        assert_eq!(in_order(0, LEAVES).eval(&INTS, Op::Sub), -10.0);
        assert_eq!(balanced(0, LEAVES).eval(&INTS, Op::Sub), 26.0);
    }

    #[test]
    fn float_sums_change_with_the_tree() {
        let order = in_order(0, LEAVES).eval(&TENTHS, Op::FSum);
        let pairs = balanced(0, LEAVES).eval(&TENTHS, Op::FSum);
        assert_eq!(format!("{order}"), "3.5999999999999996");
        assert_eq!(format!("{pairs}"), "3.6");
        assert_eq!(in_order(0, LEAVES).eval(&BIG, Op::FSum), 0.0);
        assert_eq!(balanced(0, LEAVES).eval(&BIG, Op::FSum), 5.0);
        assert_eq!(preset(2).eval(&BIG, Op::FSum), 3.0);
        let four = [TWO53, 1.0, 1.0, -TWO53];
        assert_eq!(((four[0] + four[1]) + four[2]) + four[3], 0.0);
        assert_eq!((four[0] + four[1]) + (four[2] + four[3]), 1.0);
        assert_eq!(show_f64(TWO53 + 2.0), "2⁵³+2");
        assert_eq!(show_f64(3.0 - TWO53), "−2⁵³+3");
        assert_eq!(show_f64(-3.0), "−3");
    }

    #[test]
    fn the_reduce_goal_needs_subtraction() {
        let mut r = Reduce::new(&fig("dpar-reduce"));
        let goal = "differs=1&op=sub";
        assert!(!r.reached(goal));
        r.act(&choose("shape", 1));
        assert!(!r.reached(goal), "an integer sum is the same in any tree");
        r.act(&choose("op", 3));
        assert!(!r.reached(goal));
        r.act(&choose("op", 2));
        assert!(r.reached(goal));
        assert!(r.draw().contains("this tree 26, in order −10: different"));
        // Regrouping the root by a press.
        let mut r = Reduce::new(&fig("dpar-reduce").set("op", "sub"));
        assert!(!r.reached(goal));
        r.act(&Action::Hit("node:0-8".to_owned()));
        assert!(r.reached(goal));
        assert!(r.readout().contains("a tree of your own"));
        // The float sum of the tenths differs in the last bit.
        let mut r = Reduce::new(&fig("dpar-reduce").set("op", "fsum"));
        assert!(!r.reached("differs=1"));
        r.act(&choose("shape", 2));
        assert!(r.reached("op=fsum&data=tenths&differs=1"));
        assert!(r.draw().contains("3.5999999999999996"));
        let r = Reduce::new(&fig("dpar-reduce").set("op", "fsum").set("data", "big"));
        assert!(r.draw().contains("2⁵³"));
    }

    #[test]
    fn break_even_is_where_the_algebra_says() {
        let n = break_even(1.0, 5.0, 8.0);
        assert!((n - 5714.2857).abs() < 1e-3, "{n}");
        assert!((speedup(n, 1.0, 5.0, 8.0) - 1.0).abs() < 1e-12);
        assert_eq!(half_ideal(1.0, 5.0, 8.0), 40_000.0);
        assert!((speedup(40_000.0, 1.0, 5.0, 8.0) - 4.0).abs() < 1e-12);
        assert_eq!(iterations(GOAL_EXP), 5623.0);
    }

    #[test]
    fn the_overhead_goal_has_one_size() {
        let mut o = Overhead::new(&fig("dpar-overhead"));
        let goal = "threads=8&overhead=5&cost=1&even=1";
        assert!(!o.reached(goal));
        let mut hits = Vec::new();
        for k in 40..=140 {
            let e = f64::from(k) * 0.05;
            o.act(&set("size", e));
            if o.reached(goal) {
                hits.push(e);
            }
        }
        assert_eq!(hits.len(), 1);
        assert!((hits[0] - GOAL_EXP).abs() < 1e-9);
        o.act(&set("size", GOAL_EXP));
        let shown = o.draw().replace('\u{202f}', " ");
        assert!(shown.contains("breaks even at 5 714 iterations"), "{shown}");
        assert!(o.readout().contains("speed-up of 0.99"));
        // More threads, the same fork-join: break-even moves little.
        o.act(&set("threads", 5.0));
        assert!((o.even() - 5000.0 / (63.0 / 64.0)).abs() < 1e-6);
    }
}
