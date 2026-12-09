//! Lesson 6: domain decomposition and halo exchange.
//!
//! Its figures: a 12 × 12 plate cut into strips or blocks, with one rank's
//! halo and neighbours counted; two ranks of a rod that order their send,
//! receive and update, against the serial solver; cells sent against cells
//! computed as the plate and the ranks grow; and the elements that
//! `MPI_Type_vector` picks out of a row-major array.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![halo()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "halo-grid" => Box::new(Grid::new(spec)),
        "halo-step" => Box::new(Exchange::new(spec)),
        "halo-surface" => Box::new(Surface::new(spec)),
        "halo-vector" => Box::new(Vector::new(spec)),
        _ => return None,
    })
}

/// The program of the lesson, `halo.rs`, built with rustc 1.99.1 `-O` and
/// run on the server: a 20 × 12 plate, 100 steps, strips over threads
/// joined by channels.
const RUN: &str = "serial: 100 steps of a 20 x 12 plate, centre cell (10, 6) = 11.118851293085484
2 threads (rows 9 9), exchange then update: 240 of 240 cells equal to the bit
4 threads (rows 5 5 4 4), exchange then update: 240 of 240 cells equal to the bit
2 threads, update then exchange: 180 cells differ, the most at (10, 5): 10.9020 against 11.1189
4 threads, update then exchange: 180 cells differ, the most at (10, 5): 10.5874 against 11.1189";

/// The remainder question: rows, ranks, the rank asked about.
const Q_REM: (usize, usize, usize) = (1000, 6, 4);
/// The question on cells sent: the plate's side and the ranks.
const Q_SEND: (usize, usize) = (4096, 64);
/// The cost model of the lesson: α in ns, β in ns a byte, t in ns a cell.
const COST: (f64, f64, f64) = (2000.0, 0.1, 2.0);

/// The side b of a square block at which four messages of b doubles,
/// each α + β·8b, take as long as b² updates of t: t·b² = 4α + 32β·b.
pub fn even_side(alpha: f64, beta: f64, t: f64) -> f64 {
    let lin = 32.0 * beta;
    (lin + (lin * lin + 16.0 * t * alpha).sqrt()) / (2.0 * t)
}

/// The exchange and the update of a b × b block, in ns, by the model.
pub fn step_parts(b: f64, (alpha, beta, t): (f64, f64, f64)) -> (f64, f64) {
    (4.0 * (alpha + beta * 8.0 * b), t * b * b)
}

#[allow(clippy::too_many_lines)]
fn halo() -> Lesson {
    let (rn, rp, rr) = Q_REM;
    let (rem_first, rem_rows) = split(rn, rp, rr);
    let (sn, sp) = Q_SEND;
    let send_cut = Cut::new(sn, sp, Layout::Blocks);
    let (block_sent, block_work) = most_sent(sn, sp, Layout::Blocks).unwrap_or((0, 1));
    let (strip_sent, strip_work) = most_sent(sn, sp, Layout::Strips).unwrap_or((0, 1));
    let side = sn / send_cut.pc;
    let grid4 = Cut::new(PLATE, 4, Layout::Strips).total(false);
    let block4 = Cut::new(PLATE, 4, Layout::Blocks).total(false);
    let nine9 = Cut::new(PLATE, 9, Layout::Blocks);
    let ten = first_over_tenth(4096, Layout::Strips).unwrap_or(0);
    let ten_share = share(4096, ten, Layout::Strips);
    let ten_below = share(4096, ten / 2, Layout::Strips);
    let ten_blocks = share(4096, ten, Layout::Blocks);
    let block_cross = (0.1 * 4096.0 / 4.0_f64).powi(2);
    let even = even_side(COST.0, COST.1, COST.2);
    let (even_x, _) = step_parts(even, COST);
    let (big_x, big_u) = step_parts(1024.0, COST);
    let mut bug = Exchange::fresh([3, 3]);
    bug.step();
    let mut good = Exchange::fresh([0, 0]);
    for _ in 0..3 {
        good.step();
    }
    let mut late = Exchange::fresh([2, 2]);
    for _ in 0..3 {
        late.step();
    }
    Lesson::new("parallel", "halo", "Domain decomposition and halo exchange", 25)
    .summary("Cut a grid among ranks in strips or blocks, count what each rank owns, receives and sends, write the halo exchange with MPI's Cartesian calls and datatypes so that it cannot hang, and say from the cost of a message how small a block is still worth a rank.")
    .text(
        r#"
*Data parallelism with Rayon and OpenMP* swept the heat equation's plate with threads that all read one grid in one memory. *Message passing: ranks, sends, receives* took that memory away: ranks share nothing. Put the two together and you have how every large simulation runs. The plate is cut into pieces, one a rank, and each rank keeps only its piece in memory: this is **domain decomposition**. It is also what lets a plate too large for one node exist at all.

The stencil is the difficulty. Each step replaces a cell by the average of its four neighbours, and for a cell on the edge of a rank's piece, one of those neighbours belongs to another rank. So each rank stores one more layer of cells round its piece, copies of its neighbours' edge cells: the **halo**, or **ghost cells**. They are never computed by this rank, only received. One step of every rank is then

1. **exchange halos**: send your edge cells to the neighbours that need them, receive theirs into your halo;
2. **update** the cells you own, reading the halo where the stencil reaches past your edge.

Everything in this lesson is about those two lines: what to cut, what to send, in which order, and what it costs.
"#,
    )
    .text(
        r#"
**Two ways to cut an N × N plate among P ranks.**

- **Strips**, a decomposition in one dimension: rank r owns a run of whole rows. Its neighbours are r − 1 above and r + 1 below; each step it sends its first and last rows and receives one halo row from each, N cells a row.
- **Blocks**, in two dimensions: the ranks form a grid of Pr × Pc, numbered along the rows of that grid (rank = row × Pc + column), and each owns a rectangle. A block in the middle has four neighbours and sends its four edges.

When P does not divide N, someone owns more. This lesson's rule is the one GCC's `schedule(static)` followed in *Data parallelism with Rayon and OpenMP*: N = q·P + m, the first m ranks get q + 1 rows and the rest q, and rank r starts at row r·q + min(r, m). No rank has more than one row above the average, which matters because every step ends with the slowest rank.

The halo is whatever the stencil reaches. The five-point stencil reaches up, down, left and right, never diagonally, so a block needs its neighbours' edges and not their corners. A **nine-point** stencil, which also reads the four diagonal neighbours, needs the corner cells as well: one cell from each of up to four more ranks.
"#,
    )
    .figure(
        fig("halo-grid"),
        "A 12 × 12 plate cut among P ranks. Choose strips or blocks (the grid of blocks is the one `MPI_Dims_create` chooses) and the number of ranks, and press a rank to select it: its halo is drawn in the cells of its neighbours. The counts are the model's: one halo layer, every cell sent as one value, and the plate's fixed edges left out of the picture.",
    )
    .goal(
        "four",
        "With the five-point stencil, find a decomposition and a rank that has four neighbours.",
        fig("halo-grid"),
        "neighbours=4&stencil=5",
        &format!(
            "A rank needs a neighbour on every side, so the grid of ranks must be at least 3 × 3 and the rank must be inside it: blocks on 9 ranks and rank 4, or on 12 ranks (4 × 3) and rank 4 or 7. Strips never give more than two neighbours, whatever P is, and blocks on 4 ranks give each rank two: a 2 × 2 grid has no inside.

Rank 4 of 9 owns a block of 4 × 4 = {} cells and its halo is {} cells, as many as it owns: on a plate this small the halo is no small thing. Turn on the nine-point stencil and the same rank has {} neighbours and a halo of {} cells, because each diagonal rank sends it one corner cell.",
            nine9.owned(4),
            nine9.halo(4, false),
            nine9.neighbours(4, true).len(),
            nine9.halo(4, true),
        ),
    )
    .hint("A rank in the middle of a grid of ranks has a neighbour on each side. How many ranks does the smallest grid with a middle have?")
    .goal(
        "fewest",
        "At P = 4, predict which cut sends fewer cells in all, then find it.",
        fig("halo-grid").set("p", "2"),
        "p=4&fewest=1",
        &format!(
            "Blocks, a 2 × 2 grid: {block4} cells a step in all, against {grid4} for strips. Strips have three boundaries between ranks, each a row of 12 cells sent both ways: 3 × 12 × 2 = {grid4}. The blocks have one horizontal and one vertical cut right across the plate, 12 cells each, both ways: 2 × 12 × 2 = {block4}.

The total is the plate's cut length times two, so the question is which cut is shortest, and the answer at large P is the one with the most square pieces. Per rank, each block sends 6 + 6 = 12 cells, the two strips in the middle 24 and the two at the edges 12. The next steps show how the gap grows with P."
        ),
    )
    .hint("Count the cuts: each is 12 cells long and is crossed both ways.")
    .text(
        r#"
**MPI does the bookkeeping.** The MPI 4.1 standard of *Message passing: ranks, sends, receives* (its section numbers below, again those of the HTML version, one chapter higher than the PDF's) has calls that build the grid of ranks and name each rank's neighbours:

```c
int MPI_Dims_create(int nnodes, int ndims, int dims[]);
int MPI_Cart_create(MPI_Comm comm_old, int ndims, const int dims[],
                    const int periods[], int reorder, MPI_Comm *comm_cart);
int MPI_Cart_shift(MPI_Comm comm, int direction, int disp,
                   int *rank_source, int *rank_dest);
```

`MPI_Dims_create` (9.5.2) fills the entries of `dims` that are 0 with sizes "as close to each other as possible", in nonincreasing order; the standard's own examples give (3, 2) for 6 processes in two dimensions and (7, 1) for 7. `MPI_Cart_create` (9.5.1) returns a new communicator whose ranks sit on that grid; `periods` says for each dimension whether the grid wraps round, and with `reorder` true the library may renumber the ranks to suit the machine, so you ask the new communicator for your rank. "Row-major numbering is always used for the MPI processes in a Cartesian structure" (9.2). `MPI_Cart_shift` (9.5.6) gives your two neighbours along one dimension: the rank you receive from and the rank you send to, for a shift of `disp`. Past the edge of a grid that does not wrap, it gives `MPI_PROC_NULL`, and a send to `MPI_PROC_NULL` "succeeds and returns as soon as possible"; a receive from it does too, "with no modifications to the receive buffer" (4.10). So the ranks at the edge run the same code as the rest. The exchange of the strips:

```c
int dims[1] = {0}, periods[1] = {0}, rank, up, down;
MPI_Dims_create(size, 1, dims);              /* dims[0] = size */
MPI_Comm strips;
MPI_Cart_create(MPI_COMM_WORLD, 1, dims, periods, 1, &strips);
MPI_Comm_rank(strips, &rank);
MPI_Cart_shift(strips, 0, 1, &up, &down);    /* MPI_PROC_NULL past an edge */

/* u: a halo row, `rows` owned rows, a halo row; n doubles a row */
MPI_Sendrecv(&u[rows * n], n, MPI_DOUBLE, down, 0,       /* last row down */
             &u[0], n, MPI_DOUBLE, up, 0,                /* halo from above */
             strips, MPI_STATUS_IGNORE);
MPI_Sendrecv(&u[1 * n], n, MPI_DOUBLE, up, 1,            /* first row up */
             &u[(rows + 1) * n], n, MPI_DOUBLE, down, 1, /* halo from below */
             strips, MPI_STATUS_IGNORE);
```

A row is contiguous in C, so it is one message, sent from where it lies. Each `MPI_Sendrecv` (4.2.7) is one shift of the whole chain: everyone sends down and receives from above, then everyone sends up and receives from below, and the library orders each rank's two halves so that the chain cannot hang. Rank 0's `up` is `MPI_PROC_NULL`, so its receive leaves `u[0]` as it was, which is where its fixed edge of the plate lives. There is no MPI on the course's server, so this has not been run here; with Open MPI on your laptop (the packages of *Message passing: ranks, sends, receives*), `mpicc -O2 heat.c -o heat` and `mpirun -n 4 ./heat`.
"#,
    )
    .number(
        "remainder",
        &format!(
            "A plate has {} rows to update, of {} cells each, cut into strips among {rp} ranks by the lesson's rule. How many cells does rank {rr} own?",
            grouped(rn as u128),
            grouped(rn as u128),
        ),
        (rem_rows * rn) as f64,
        "cells",
        &format!(
            "{} = 6 × 166 + 4, so ranks 0 to 3 get 167 rows and ranks 4 and 5 get 166. Rank 4 owns {} rows of {} cells, {} cells, starting at row 4 × 166 + min(4, 4) = {rem_first}.

The tempting answer is 167 000, from rounding up for everyone; that would make 1 002 rows. Rank 4 is the first rank without the extra row, because the extra rows go to the first m = 4 ranks, numbered from 0.",
            grouped(rn as u128),
            rem_rows,
            grouped(rn as u128),
            grouped((rem_rows * rn) as u128),
        ),
    )
    .hint("Divide 1 000 by 6 with a remainder. Which ranks get the extra rows, counting from rank 0?")
    .text(
        r#"
**Exchange, then update.** The update of an edge row reads the halo, so the halo must hold the neighbour's values of *this* step before the update runs. Swap the two lines and a rank computes its edge from last step's values, or on the first step from whatever the halo was set to when it was allocated. Nothing fails: the numbers are wrong, and the error then spreads inwards like the heat itself.

Jacobi makes the order easy, because it keeps two arrays: `new` is computed from `old` only. Once the halos of `old` are filled, every cell of `new` can be computed in any order, by any rank, and the exchange is the only moment the ranks meet. **Gauss–Seidel** updates in place, and *Data parallelism with Rayon and OpenMP* showed its dependence: a cell reads the new value of the cell before it. Across a boundary between strips, the first row of rank 1 then needs the last row of rank 0 *of this sweep*, so rank 1 cannot begin a sweep until rank 0 has finished it, and within a sweep the ranks run one after another; at best they form a pipeline, each a sweep behind the one above. The usual way out is **red-black ordering**: colour the cells like a chessboard, update every red cell from its black neighbours, exchange, then every black cell from the red ones. A red cell's four neighbours are all black, so each half-sweep is parallel, at the price of two exchanges a sweep. It is a different order of Gauss–Seidel, and it gives different numbers from the row-by-row one.
"#,
    )
    .figure(
        fig("halo-step"),
        "A model of two ranks on a rod of 10 cells, the plate cut down to one row: a step replaces each cell by the average of its two neighbours (Jacobi), with the ends fixed at 100 and 0. Rank 0 owns cells 1 to 4 and keeps a halo copy of cell 5; rank 1 owns 5 to 8 and keeps a copy of cell 4. The halos start at 0, as a fresh `vec![0.0; n]` does. Choose the order of each rank's three calls and run steps. A send never waits (a channel, or a small message sent eagerly); a receive waits for its message. The top row is the serial solver.",
    )
    .goal(
        "rightstep",
        "The ranks start by both receiving first. Choose orders that run three steps and match the serial solver in every cell.",
        fig("halo-step"),
        "steps=3&right=1",
        &format!(
            "Send, receive, update on both ranks, or one rank receiving first and the other sending first. As the figure starts, both ranks wait in a receive for a message the other will only send after its own receive returns: the first step never ends. That is the deadlock of *Message passing: ranks, sends, receives*, in two ranks and three lines.

With the right order, after three steps cells 1 to 8 are {} in both, to the bit. Any order that updates before it receives is wrong at once: rank 0 computes cell 4 from a halo that still holds 0, (50 + 0) ÷ 2 = {}, against the serial {}. And it stays wrong. With send, update, receive the halo is filled every step, but after the update, so every update reads the halo of the step before: after three steps {} of the 8 cells differ, and the error has spread from the boundary into both ranks.",
            good.serial_text(),
            tidy(bug.local[0][4], 2),
            tidy(bug.serial[4], 2),
            late.wrong().len(),
        ),
    )
    .hint("A receive waits until the other rank has sent. Make sure at least one rank sends before it receives, and that both receive before they update.")
    .text(
        &format!(
            r#"
**The same in Rust, run here.** A plate of 20 × 12 cells, its top edge at 100, its other edges at 0 and its inside starting at 50, cut into strips among threads joined by channels, as you will write it over sockets in the build. Each rank owns a `Vec<f64>` of its rows with one halo row above and one below, made with `vec![0.0; (rows + 2) * COLS]`, so the halos start at 0; the links to the rank above and below are `Option`s, and a `None` plays `MPI_PROC_NULL`.

```rust
fn exchange(u: &mut [f64], rows: usize, l: &Links) {{
    // Send first, then receive: a channel never blocks a send.
    if let Some(s) = &l.to_up {{
        s.send(u[COLS..2 * COLS].to_vec()).unwrap();
    }}
    if let Some(s) = &l.to_down {{
        s.send(u[rows * COLS..(rows + 1) * COLS].to_vec()).unwrap();
    }}
    if let Some(r) = &l.from_up {{
        u[..COLS].copy_from_slice(&r.recv().unwrap());
    }}
    if let Some(r) = &l.from_down {{
        u[(rows + 1) * COLS..].copy_from_slice(&r.recv().unwrap());
    }}
}}

for _ in 0..STEPS {{
    exchange(&mut old, rows, &links);
    sweep(&old, &mut new, rows + 2);
    std::mem::swap(&mut old, &mut new);
}}
```

`sweep` is the one of *Data parallelism with Rayon and OpenMP*, over the rows of this rank's array. The program runs the serial solver, then 2 and 4 ranks, then the same with the exchange moved after the update, and compares every cell's bits (`f64::to_bits`) with the serial plate after 100 steps (rustc 1.99.1, `-O`, on the server):

```
{RUN}
```

With the exchange moved after the update, the first update read halos of 0, and that one wrong step has reached all 180 inner cells 100 steps later: the error does not stay at the boundary, and it differs with the cut, since 2 and 4 strips put the wrong halos in different rows. With the exchange first, equal to the bit, and not by luck. Each new cell is `0.25 * (up + down + left + right)`, added in that order, from the same four old values, whichever rank computes it: the halo copies are those values, moved and not recomputed. No result depends on which thread ran first. Over TCP the same holds, since `to_le_bytes` and `from_le_bytes` carry the 64 bits of each `f64` unchanged; a row of N values is then a frame of 8N + 12 bytes in the format of *Message passing: ranks, sends, receives*.
"#
        ),
    )
    .choice(
        "bitwise",
        "The run on 4 ranks equals the serial solver to the bit. Which change could make the parallel and serial plates differ, with the exchange still done before the update?",
        &[
            "Running the 4 threads on the server's 2 cores, so that threads are paused in the middle of a sweep.",
            "Stopping when the plate has settled: each rank sums |new − old| over its cells, the ranks add their sums, and all stop when the total is below a tolerance.",
            "Cutting the plate into 3 strips of 6 rows instead of 4 uneven ones.",
            "Sending the rows over TCP as `to_le_bytes` instead of over channels.",
        ],
        1,
        "The stopping test adds floating-point numbers in a grouping that depends on P: each rank sums its own cells, and the partial sums are combined, an all-reduce in the words of the lesson *Collectives*. *Data parallelism with Rayon and OpenMP* showed that another grouping can change the last bits of a sum. If the total lands just above the tolerance on one run and just below on another, the runs stop a step apart, and then every cell differs. Production codes accept this, or fix the order of the sum when the bits matter.

Pausing threads changes when cells are computed, not from what. Uneven strips change who computes a cell, not its formula or its inputs. And the bytes of an `f64` cross TCP unchanged.",
    )
    .hint("Which of these adds up numbers that come from different ranks?")
    .text(
        r#"
**Surface against volume.** A rank's work grows with the area it owns and its messages with the length of its edges. On an N × N plate every rank computes about N²/P cells a step. A strip in the middle sends two rows, 2N cells, whatever P is. A block in the middle of a √P × √P grid has sides of N/√P cells and sends four of them, 4N/√P. Sent over computed:

- strips: 2N ÷ (N²/P) = 2P/N
- blocks: (4N/√P) ÷ (N²/P) = 4√P/N

Both grow with P, the strips much faster. The formulas meet at P = 4, 8/N each (though a 2 × 2 grid has no block in the middle, and each of its blocks sends only two sides); at P = 64 blocks send a quarter of what strips do, and at P = 1 024 a sixteenth. Blocks win at scale.

Strips are still right with few ranks, where the two hardly differ: every message is one contiguous row sent from where it lies, with no packing; each rank has two neighbours, not four, so half the latencies; the code is shorter; and the ranks at the top and bottom send only one row.
"#,
    )
    .number(
        "blocksend",
        &format!(
            "A {} × {} plate on {sp} ranks, cut into blocks in an {} × {} grid. How many cells does a rank in the middle of the grid send each step?",
            grouped(sn as u128),
            grouped(sn as u128),
            send_cut.pr,
            send_cut.pc,
        ),
        block_sent as f64,
        "cells",
        &format!(
            "Each block is {} ÷ {} = {side} cells a side, and a block in the middle sends all four sides: 4 × {side} = {}, which is 4N/√P. It computes {side}² = {} cells, so it sends {} of what it computes.

In strips the same rank would send two whole rows, 2 × {} = {}, against the same {} cells of work: {}. Four times as much, because √64 = 8 and 2P/N ÷ 4√P/N = √P/2 = 4.",
            grouped(sn as u128),
            send_cut.pc,
            grouped(block_sent as u128),
            grouped(block_work as u128),
            pct(block_sent as f64 / block_work as f64),
            grouped(sn as u128),
            grouped(strip_sent as u128),
            grouped(strip_work as u128),
            pct(strip_sent as f64 / strip_work as f64),
        ),
    )
    .hint("Find the side of one block first. How many sides does a block in the middle share with another rank?")
    .figure(
        fig("halo-surface"),
        "Cells sent against cells computed in a step, for the rank that sends most, as the plate's side N and the ranks P grow in powers of two. Blocks use the grid `MPI_Dims_create` chooses; a strip needs at least one row, so the strips stop at P = N. The model counts cells only: what a cell costs to send or to compute comes next.",
    )
    .goal(
        "tenpct",
        "With N = 4 096, find the smallest P at which a strip sends more than 10% of what it computes.",
        fig("halo-surface"),
        "n=4096&layout=strips&first10=1",
        &format!(
            "P = {ten}: 2P/N > 0.1 means P > 0.05 × 4 096 = 204.8, and the next power of two is {ten}, where a strip sends {} of what it computes. At {} it was {}.

Switch to blocks at the same P: {}. Blocks reach 10% only when 4√P/N > 0.1, √P > 102.4, P ≥ {}: beyond this figure. Ten per cent of cells is not yet ten per cent of time; the cost of a cell sent and of a cell computed are very different, and the next step prices them.",
            pct(ten_share),
            ten / 2,
            pct(ten_below),
            pct(ten_blocks),
            grouped(block_cross.ceil() as u128),
        ),
    )
    .hint("Solve 2P/N > 0.1 for P with N = 4 096, then take the next power of two.")
    .text(
        &format!(
            r#"
**What the halo costs.** Count time, not cells. With the model of *Message passing: ranks, sends, receives*, a message of n bytes costs α + β·n. A b × b block in the middle of the grid sends four messages of b doubles a step and updates b² cells at t a cell. If the messages go one after another and nothing overlaps them, the step takes

T = 4·(α + 8β·b) + t·b²

The exchange grows with b and the update with b². Take α = 2 µs, β = 0.1 ns a byte (10 GB/s) and t = 2 ns a cell, all three the model's choices and not measurements: at b = 1 024 the exchange is {} µs and the update {} ms, {} of the step. Shrink the block, as more ranks on the same plate do, and the exchange's share grows; once it is half the step, more ranks buy mostly more waiting. A halo exchange is also a meeting of neighbours every step, so the step ends when the slowest arrives, as a Spark stage waits for its largest partition in *Skew, and four ways to deal with it*.

The exchange can be hidden behind the update. Post the receives and the sends without blocking, update the cells that need no halo, then wait, then update the edge:

```c
MPI_Request req[4];
MPI_Irecv(&u[0], n, MPI_DOUBLE, up, 0, strips, &req[0]);
MPI_Irecv(&u[(rows + 1) * n], n, MPI_DOUBLE, down, 1, strips, &req[1]);
MPI_Isend(&u[rows * n], n, MPI_DOUBLE, down, 0, strips, &req[2]);
MPI_Isend(&u[1 * n], n, MPI_DOUBLE, up, 1, strips, &req[3]);
/* update rows 2 to rows - 1, which read no halo */
MPI_Waitall(4, req, MPI_STATUSES_IGNORE);
/* update rows 1 and rows */
```

All receives first, then all sends, then one wait: no call here waits for another rank before every message is under way, so it cannot hang whatever the library buffers; *Deadlock and how to design it out* says why in general. Whether the bytes actually move while you compute is up to the library and the network.
"#,
            tidy(big_x / 1000.0, 2),
            tidy(big_u / 1e6, 2),
            pct(big_x / (big_x + big_u)),
        ),
    )
    .about(
        "smallest",
        "Under that model, α = 2 µs, β = 0.1 ns a byte and t = 2 ns a cell, with four messages of b doubles and no overlap: at what block side b does the exchange take as long as the update?",
        even,
        1.0,
        "cells",
        &format!(
            "Set 4·(α + 8β·b) = t·b²: 2b² = 8 000 + 3.2b, so b = (3.2 + √(3.2² + 64 000)) ÷ 4 ≈ {}. A block of about 64 × 64 cells, 32 KiB of doubles: the exchange and the update then both take about {} µs.

Of that exchange, 8 µs is the four latencies and only {} ns is bytes: at this size β hardly matters, and halving α helps far more than a faster link. On a 4 096 × 4 096 plate, blocks of 64 × 64 mean 4 096 ranks, and that is where this model says to stop adding them. With overlap the limit moves down, but only to where the update of the inside no longer covers the exchange.",
            tidy(even, 2),
            tidy(even_x / 1000.0, 1),
            tidy(even_x - 4.0 * COST.0, 0),
        ),
    )
    .hint("Write both sides in ns and solve the quadratic 2b² − 3.2b − 8 000 = 0.")
    .text(
        r#"
**Sending a column.** In a row-major array a row is contiguous and a column is not: the cells of column j of an array w wide are at j, j + w, j + 2w, and so on. Blocks have to send columns, in one of two ways. Pack: copy the column into a buffer, send the buffer, and unpack it into the halo column at the other end, which is what your Rust will do. Or describe the column to MPI with a **derived datatype** (6.1.2) and let the library gather it:

```c
int MPI_Type_vector(int count, int blocklength, int stride,
                    MPI_Datatype oldtype, MPI_Datatype *newtype);
```

`count` blocks of `blocklength` elements of `oldtype` each, the starts of neighbouring blocks `stride` elements apart. A datatype "has to be committed before it can be used in a communication" (`MPI_Type_commit`, 6.1.9). For `rows` × `cols` owned cells stored with their halo, an array of `(rows + 2) × (cols + 2)` doubles, with `left` and `right` from `MPI_Cart_shift(cart, 1, 1, &left, &right)`:

```c
MPI_Datatype column;
MPI_Type_vector(rows, 1, cols + 2, MPI_DOUBLE, &column);
MPI_Type_commit(&column);
MPI_Sendrecv(&u[1 * (cols + 2) + cols], 1, column, right, 2,  /* last owned column */
             &u[1 * (cols + 2) + 0], 1, column, left, 2,      /* into the left halo */
             cart, MPI_STATUS_IGNORE);
```

The count of the send is 1, one element of the type `column`, and where the column starts is the buffer's address, not part of the type. A nine-point stencil needs the corners too. Either send four more messages to the diagonal ranks, or exchange left and right first and then up and down, with rows that include the halo columns just received: the corner cells then travel in two hops, and no rank talks to a diagonal neighbour.
"#,
    )
    .figure(
        fig("halo-vector"),
        "A row-major array of 6 × 8 doubles, each cell showing its index, and under it the same 48 elements as they lie in memory. Set the element the buffer starts at, and the vector's count, blocklength and stride: the cells marked are what `MPI_Type_vector` picks, in that order.",
    )
    .goal(
        "column",
        "Pick column 5, all six rows of it, and nothing else.",
        fig("halo-vector"),
        "col=5",
        "Start at element 5, with count 6, blocklength 1 and stride 8: six blocks of one element, each a row width further on, so 5, 13, 21, 29, 37, 45. The stride is the width of a row, because that is how far apart two cells of a column lie in memory.

Stride 7 picks a diagonal, each block one row down and one column left. Blocklength 2 picks columns 5 and 6, which is what a halo two cells deep needs. And count 7 runs past the end of the array: MPI would read whatever lies after it.",
    )
    .hint("How many elements apart are two cells of the same column in a row-major array 8 wide?")
    .word(
        "halocol",
        "Now the array holds a block of 4 × 5 owned cells with its halo: 6 × 7 doubles, the outer ring being the halo. A receive fills the left halo column beside the owned rows, from the left neighbour, with one element of a vector type. Give its count, blocklength and stride, separated by commas.",
        &["4, 1, 7", "4,1,7", "(4,1,7)", "4 1 7", "4;1;7"],
        "4 blocks of 1 element, 7 apart, with the receive buffer starting at element 7 (row 1, column 0). The count is the owned rows, 4, because the five-point stencil does not need the corners. The stride is the width of the array *with* its halo, 7, not the 5 owned columns: getting that wrong is the classic bug, and it picks a slanting line instead of a column.

The same type sends the first owned column to the left, from element 8, and fills the right halo column from element 13.",
    )
    .with(fig("halo-vector").set("halo", "1").set("cols", "7"))
    .hint("Count the owned rows, then the width of a whole row of the array, halo included.")
    .text(
        r#"
**Wider halos.** A stencil that reaches two cells in each direction needs a halo two deep, and exchanges two rows. The same depth buys something else: with a halo k deep, a rank can take k steps for each exchange, if it also updates the halo cells it holds, a band that loses one layer of correct cells a step. For strips that is one message each way every k steps instead of every step, k − 1 latencies saved on each side, for k(k − 1) extra rows of N cells computed per exchange, cells a neighbour also computes. It pays where α dominates, which the last calculation showed is where blocks are small.

**The same structure elsewhere.** A **graph** cut among ranks: each rank owns vertices, and the edges cut by the partition are its halo; a partitioner such as METIS chooses the cut to balance the vertices and keep the cut edges few, surface against volume without a grid. **Particles** with a cut-off radius: a rank owns a region of space and keeps copies of the particles within that radius of its border. A **convolution** over an image split across GPUs: each needs a border of (k − 1)/2 pixels from each neighbour for a k × k kernel. And **load balance**: equal numbers of cells are fair only if every cell costs the same. Where cells cost differently, a refined region of a mesh or a place where the chemistry is active, give each cell a weight, cut by weight rather than by count, and cut again as the weights move.
"#,
    )
    .text(
        r#"
**What you can do now**

- Cut an N × N plate into strips or blocks, give the remainder to the first ranks, and say what each rank owns, which ranks are its neighbours and how many cells it sends a step, corners included where the stencil needs them.
- Build the grid of ranks with `MPI_Dims_create`, `MPI_Cart_create` and `MPI_Cart_shift`, and let `MPI_PROC_NULL` handle the edges.
- Order a step as exchange, then update, and say why Jacobi parallelises to the bit and Gauss–Seidel needs red-black ordering.
- Compare strips and blocks by 2P/N against 4√P/N, and find the block size below which the exchange costs more than the update.
- Send a column by packing or with `MPI_Type_vector`, and write an exchange with `MPI_Sendrecv` or with non-blocking calls that cannot hang.

Next: Deadlock and how to design it out, the ways such a program hangs and the designs in which it cannot.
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
    // Halves round up, as people round: 3.125 is "3.13".
    tidy(value * (1.0 + 1e-12), places)
}

/// A share as a percentage to three significant digits: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", sig(share * 100.0))
}

/// A whole number with its thousands apart.
fn whole(value: usize) -> String {
    grouped(value as u128)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// Cutting a plate.

/// Rank `r`'s first index and count when `n` is cut among `p`: the first
/// n mod p ranks get one more.
pub fn split(n: usize, p: usize, r: usize) -> (usize, usize) {
    let (base, extra) = (n / p, n % p);
    (r * base + r.min(extra), base + usize::from(r < extra))
}

/// The grid `MPI_Dims_create(p, 2, dims)` gives from dims = {0, 0}: as
/// close to square as p allows, the larger first (the standard's examples:
/// 6 gives 3 × 2, 7 gives 7 × 1).
pub fn dims(p: usize) -> (usize, usize) {
    let mut d = 1;
    let mut k = 1;
    while k * k <= p {
        if p.is_multiple_of(k) {
            d = k;
        }
        k += 1;
    }
    (p / d, d)
}

/// Strips of whole rows, or blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Strips,
    Blocks,
}

/// A neighbour: its rank, which way it lies, and the halo cells from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    pub rank: usize,
    pub di: isize,
    pub dj: isize,
    pub cells: usize,
}

/// An n × n plate on a grid of pr × pc ranks, numbered row-major.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub n: usize,
    pub pr: usize,
    pub pc: usize,
}

impl Cut {
    pub fn new(n: usize, p: usize, layout: Layout) -> Self {
        let (pr, pc) = match layout {
            Layout::Strips => (p, 1),
            Layout::Blocks => dims(p),
        };
        Self { n, pr, pc }
    }

    pub fn ranks(&self) -> usize {
        self.pr * self.pc
    }

    /// The rank's rows and columns, each as (first, count).
    pub fn block(&self, r: usize) -> ((usize, usize), (usize, usize)) {
        let (i, j) = (r / self.pc, r % self.pc);
        (split(self.n, self.pr, i), split(self.n, self.pc, j))
    }

    pub fn owned(&self, r: usize) -> usize {
        let ((_, h), (_, w)) = self.block(r);
        h * w
    }

    /// The neighbours of `r`, in row-major order; the diagonal ones only
    /// for the nine-point stencil.
    pub fn neighbours(&self, r: usize, nine: bool) -> Vec<Near> {
        let (i, j) = ((r / self.pc) as isize, (r % self.pc) as isize);
        let ((_, h), (_, w)) = self.block(r);
        let mut out = Vec::new();
        for di in -1..=1_isize {
            for dj in -1..=1_isize {
                if (di == 0 && dj == 0) || (di != 0 && dj != 0 && !nine) {
                    continue;
                }
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= self.pr as isize || nj >= self.pc as isize {
                    continue;
                }
                let cells = match (di, dj) {
                    (0, _) => h,
                    (_, 0) => w,
                    _ => 1,
                };
                out.push(Near {
                    rank: ni as usize * self.pc + nj as usize,
                    di,
                    dj,
                    cells,
                });
            }
        }
        out
    }

    /// The halo cells `r` receives a step, which is also what it sends.
    pub fn halo(&self, r: usize, nine: bool) -> usize {
        self.neighbours(r, nine).iter().map(|n| n.cells).sum()
    }

    /// The cells all ranks send in a step.
    pub fn total(&self, nine: bool) -> usize {
        (0..self.ranks()).map(|r| self.halo(r, nine)).sum()
    }
}

// A plate cut among ranks, and one rank's halo.

/// The side of the figure's plate, and its cells as drawn.
const PLATE: usize = 12;
const CELL: f64 = 20.0;
const GX: f64 = 8.0;
const GY: f64 = 30.0;
const P_MAX: usize = 12;
const LAYOUTS: [&str; 2] = ["Strips", "Blocks"];

/// The plate, the cut and the rank looked at.
#[derive(Clone, Debug)]
pub struct Grid {
    layout: Layout,
    p: usize,
    rank: usize,
    nine: bool,
}

impl Grid {
    /// `layout` (strips or blocks), `p` (1 to 12), `rank`, `nine`.
    pub fn new(spec: &FigureSpec) -> Self {
        let layout = if spec.text("layout", "strips") == "blocks" {
            Layout::Blocks
        } else {
            Layout::Strips
        };
        let p = spec.whole("p", 4).clamp(1, P_MAX as i64) as usize;
        let rank = spec.whole("rank", 1).clamp(0, p as i64 - 1) as usize;
        Self {
            layout,
            p,
            rank,
            nine: spec.flag("nine"),
        }
    }

    pub fn cut(&self) -> Cut {
        Cut::new(PLATE, self.p, self.layout)
    }

    /// Whether this cut sends the fewest cells of the two at this P.
    pub fn fewest(&self) -> bool {
        let strips = Cut::new(PLATE, self.p, Layout::Strips).total(self.nine);
        let blocks = Cut::new(PLATE, self.p, Layout::Blocks).total(self.nine);
        self.p > 1 && self.cut().total(self.nine) == strips.min(blocks)
    }

    fn rect(rows: (usize, usize), cols: (usize, usize)) -> (f64, f64, f64, f64) {
        (
            GX + cols.0 as f64 * CELL,
            GY + rows.0 as f64 * CELL,
            cols.1 as f64 * CELL,
            rows.1 as f64 * CELL,
        )
    }

    fn span(first: usize, count: usize, one: &str, many: &str) -> String {
        if count == 1 {
            format!("{one} {first}")
        } else {
            format!("{many} {first} to {}", first + count - 1)
        }
    }
}

impl Figure for Grid {
    fn size(&self) -> (u32, u32) {
        (400, 284)
    }

    fn draw(&self) -> String {
        let cut = self.cut();
        let near = cut.neighbours(self.rank, self.nine);
        let mut svg = Svg::new();
        svg.text(
            (GX, 18.0),
            "lf-small",
            &format!(
                "{} on {}: a grid of {} × {} ranks",
                LAYOUTS[usize::from(self.layout == Layout::Blocks)],
                counted(self.p, "rank", "ranks"),
                cut.pr,
                cut.pc
            ),
        );
        for r in 0..cut.ranks() {
            let (rows, cols) = cut.block(r);
            let class = if r == self.rank {
                "lf-c2 lf-chosen"
            } else if near.iter().any(|n| n.rank == r) {
                "lf-c1"
            } else {
                "lf-box"
            };
            let at = Self::rect(rows, cols);
            svg.hit(&format!("rank:{r}"), &format!("Rank {r}"), |s| {
                s.rect(at, 0.0, class);
            });
        }
        // The halo: one run of cells along each side with a neighbour, and
        // a corner cell for each diagonal one.
        let ((r0, h), (c0, w)) = cut.block(self.rank);
        for n in &near {
            let rows = match n.di {
                -1 => (r0 - 1, 1),
                1 => (r0 + h, 1),
                _ => (r0, h),
            };
            let cols = match n.dj {
                -1 => (c0 - 1, 1),
                1 => (c0 + w, 1),
                _ => (c0, w),
            };
            svg.rect(Self::rect(rows, cols), 0.0, "lf-fill-warn");
        }
        // Each rank's name, kept off its halo cells.
        for r in 0..cut.ranks() {
            let ((nr, nh), (nc, nw)) = cut.block(r);
            let (mut top, mut rows, mut left, mut cols) = (nr, nh, nc, nw);
            if let Some(n) = near
                .iter()
                .find(|n| n.rank == r && (n.di == 0 || n.dj == 0))
            {
                match (n.di, n.dj) {
                    (-1, _) if rows > 1 => rows -= 1,
                    (1, _) if rows > 1 => {
                        top += 1;
                        rows -= 1;
                    }
                    (_, -1) if cols > 1 => cols -= 1,
                    (_, 1) if cols > 1 => {
                        left += 1;
                        cols -= 1;
                    }
                    _ => {}
                }
            }
            let (x, y, w, h) = Self::rect((top, rows), (left, cols));
            let bold = if r == self.rank { " lf-bold" } else { "" };
            svg.text(
                (x + w / 2.0, y + h / 2.0 + 4.0),
                &format!("lf-mid lf-small{bold}"),
                &format!("r{r}"),
            );
        }
        let px = 260.0;
        let lines = [
            (format!("Rank {}", self.rank), "lf-small lf-bold"),
            (Self::span(r0, h, "row", "rows"), "lf-small"),
            (Self::span(c0, w, "column", "columns"), "lf-small"),
            (format!("owns {} cells", h * w), "lf-small"),
            (
                counted(near.len(), "neighbour", "neighbours"),
                "lf-small lf-bold",
            ),
            (
                if near.is_empty() {
                    "none".to_owned()
                } else {
                    near.iter()
                        .map(|n| n.rank.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                },
                "lf-small",
            ),
            (
                format!(
                    "halo: {}",
                    counted(cut.halo(self.rank, self.nine), "cell", "cells")
                ),
                "lf-small",
            ),
            (String::new(), "lf-small"),
            ("All ranks send".to_owned(), "lf-small lf-bold"),
            (
                format!("{} a step", counted(cut.total(self.nine), "cell", "cells")),
                "lf-small",
            ),
            (
                if self.nine {
                    "nine-point stencil"
                } else {
                    "five-point stencil"
                }
                .to_owned(),
                "lf-small lf-muted",
            ),
        ];
        for (k, (line, class)) in lines.iter().enumerate() {
            if !line.is_empty() {
                svg.text((px, 44.0 + k as f64 * 18.0), class, line);
            }
        }
        let keys = [
            ("lf-c2", "this rank"),
            ("lf-fill-warn", "its halo"),
            ("lf-c1", "its neighbours"),
        ];
        for (k, (class, label)) in keys.iter().enumerate() {
            let y = 236.0 + k as f64 * 16.0;
            svg.rect((px, y - 10.0, 12.0, 12.0), 2.0, class);
            svg.text((px + 18.0, y), "lf-small", label);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "layout",
                "Cut into",
                &LAYOUTS,
                usize::from(self.layout == Layout::Blocks),
            ),
            slider(
                "p",
                "Ranks",
                (1.0, P_MAX as f64, 1.0),
                self.p as f64,
                self.p.to_string(),
            ),
            toggle("nine", "Nine-point stencil", self.nine),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("layout") {
            self.layout = if k == 1 {
                Layout::Blocks
            } else {
                Layout::Strips
            };
        }
        if let Some(v) = action.set("p") {
            self.p = stop(v, 1, P_MAX as u32) as usize;
            self.rank = self.rank.min(self.p - 1);
        }
        if action.pressed() == Some("nine") {
            self.nine = !self.nine;
        }
        if let Some(r) = action.hit("rank:").and_then(|r| r.parse::<usize>().ok())
            && r < self.cut().ranks()
        {
            self.rank = r;
        }
    }

    fn readout(&self) -> String {
        let cut = self.cut();
        let ((r0, h), (c0, w)) = cut.block(self.rank);
        let near = cut.neighbours(self.rank, self.nine);
        let names: Vec<String> = near.iter().map(|n| n.rank.to_string()).collect();
        format!(
            "{} on {} ({} × {}): rank {} owns {} and {}, {} cells, has {}{}, a halo of {}, and all ranks send {} a step with the {} stencil.",
            LAYOUTS[usize::from(self.layout == Layout::Blocks)],
            counted(self.p, "rank", "ranks"),
            cut.pr,
            cut.pc,
            self.rank,
            Self::span(r0, h, "row", "rows"),
            Self::span(c0, w, "column", "columns"),
            h * w,
            counted(near.len(), "neighbour", "neighbours"),
            if names.is_empty() {
                String::new()
            } else {
                format!(" ({})", names.join(", "))
            },
            counted(cut.halo(self.rank, self.nine), "cell", "cells"),
            counted(cut.total(self.nine), "cell", "cells"),
            if self.nine {
                "nine-point"
            } else {
                "five-point"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "neighbours" => is(
                want,
                self.cut().neighbours(self.rank, self.nine).len() as f64,
            ),
            "stencil" => want == if self.nine { "9" } else { "5" },
            "p" => is(want, self.p as f64),
            "rank" => is(want, self.rank as f64),
            "layout" => {
                want == if self.layout == Layout::Blocks {
                    "blocks"
                } else {
                    "strips"
                }
            }
            "fewest" => flag(want, self.fewest()),
            _ => false,
        })
    }
}

// Two ranks of a rod, and the order of their calls.

/// One call of a rank's step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Send,
    Recv,
    Update,
}

/// The six orders of a step's three calls.
pub const ORDERS: [[Op; 3]; 6] = [
    [Op::Send, Op::Recv, Op::Update],
    [Op::Recv, Op::Send, Op::Update],
    [Op::Send, Op::Update, Op::Recv],
    [Op::Update, Op::Send, Op::Recv],
    [Op::Recv, Op::Update, Op::Send],
    [Op::Update, Op::Recv, Op::Send],
];
const ORDER_NAMES: [&str; 6] = [
    "send, receive, update",
    "receive, send, update",
    "send, update, receive",
    "update, send, receive",
    "receive, update, send",
    "update, receive, send",
];

/// The rod: 10 cells, the ends fixed at 100 and 0, the rest at 50.
const ROD: usize = 10;
const HOT: f64 = 100.0;
const START: f64 = 50.0;
/// The most steps the figure runs.
const STEPS_MAX: usize = 99;

/// Two ranks, each with its six cells: an edge or a halo, four owned
/// cells, a halo or an edge.
#[derive(Clone, Debug)]
pub struct Exchange {
    order: [usize; 2],
    local: [[f64; 6]; 2],
    serial: [f64; ROD],
    steps: usize,
    /// Where each rank waits, when a step could not finish.
    stuck: Option<[usize; 2]>,
}

impl Exchange {
    /// `r0` and `r1`: each rank's order, 0 to 5 (both 1 unless set).
    pub fn new(spec: &FigureSpec) -> Self {
        let order = |name: &str| spec.whole(name, 1).clamp(0, 5) as usize;
        Self::fresh([order("r0"), order("r1")])
    }

    pub fn fresh(order: [usize; 2]) -> Self {
        let mut serial = [START; ROD];
        serial[0] = HOT;
        serial[ROD - 1] = 0.0;
        Self {
            order,
            local: [
                [HOT, START, START, START, START, 0.0],
                [0.0, START, START, START, START, 0.0],
            ],
            serial,
            steps: 0,
            stuck: None,
        }
    }

    /// The cell a rank sends, and its halo cell, in its own six.
    fn edge(r: usize) -> (usize, usize) {
        if r == 0 { (4, 5) } else { (1, 0) }
    }

    /// One step of both ranks: each runs its three calls, a receive waiting
    /// until the other rank's message is there.
    pub fn step(&mut self) {
        if self.stuck.is_some() || self.steps >= STEPS_MAX {
            return;
        }
        let mut pc = [0usize; 2];
        let mut inbox: [VecDeque<f64>; 2] = [VecDeque::new(), VecDeque::new()];
        loop {
            let mut moved = false;
            for r in 0..2 {
                while pc[r] < 3 {
                    let (out, halo) = Self::edge(r);
                    match ORDERS[self.order[r]][pc[r]] {
                        Op::Send => inbox[1 - r].push_back(self.local[r][out]),
                        Op::Recv => match inbox[r].pop_front() {
                            Some(v) => self.local[r][halo] = v,
                            None => break,
                        },
                        Op::Update => {
                            let old = self.local[r];
                            for k in 1..=4 {
                                self.local[r][k] = (old[k - 1] + old[k + 1]) / 2.0;
                            }
                        }
                    }
                    pc[r] += 1;
                    moved = true;
                }
            }
            if pc == [3, 3] {
                break;
            }
            if !moved {
                self.stuck = Some(pc);
                return;
            }
        }
        let old = self.serial;
        for k in 1..ROD - 1 {
            self.serial[k] = (old[k - 1] + old[k + 1]) / 2.0;
        }
        self.steps += 1;
    }

    /// The owned cells that differ from the serial solver: global index,
    /// value, serial value.
    pub fn wrong(&self) -> Vec<(usize, f64, f64)> {
        let mut out = Vec::new();
        for r in 0..2 {
            for k in 1..=4 {
                let g = r * 4 + k;
                let v = self.local[r][k];
                if v.to_bits() != self.serial[g].to_bits() {
                    out.push((g, v, self.serial[g]));
                }
            }
        }
        out
    }

    /// Whether some steps ran, and every owned cell is the serial one.
    pub fn right(&self) -> bool {
        self.steps > 0 && self.stuck.is_none() && self.wrong().is_empty()
    }

    /// The serial rod's inner cells, as the text says them.
    fn serial_text(&self) -> String {
        self.serial[1..ROD - 1]
            .iter()
            .map(|v| tidy(*v, 4))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn call(r: usize, op: Op) -> String {
        match (r, op) {
            (0, Op::Send) => "send cell 4 to rank 1".to_owned(),
            (_, Op::Send) => "send cell 5 to rank 0".to_owned(),
            (0, Op::Recv) => "receive cell 5".to_owned(),
            (_, Op::Recv) => "receive cell 4".to_owned(),
            (0, Op::Update) => "update cells 1 to 4".to_owned(),
            (_, Op::Update) => "update cells 5 to 8".to_owned(),
        }
    }
}

/// Where the rod's cells are drawn.
const RX: f64 = 20.0;
const RW: f64 = 36.0;

impl Figure for Exchange {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            "A rod of 10 cells, ends fixed at 100 and 0, cut after cell 4",
        );
        svg.text(
            (8.0, 38.0),
            "lf-small lf-bold",
            &format!(
                "Serial solver after {}",
                counted(self.steps, "step", "steps")
            ),
        );
        for g in 0..ROD {
            let x = RX + g as f64 * RW;
            svg.rect((x, 44.0, RW, 28.0), 0.0, "lf-box");
            svg.text(
                (x + RW / 2.0, 62.0),
                "lf-mid lf-small",
                &tidy(self.serial[g], 2),
            );
            svg.text(
                (x + RW / 2.0, 88.0),
                "lf-mid lf-small lf-muted",
                &g.to_string(),
            );
        }
        let wrong = self.wrong();
        for r in 0..2 {
            let top = 116.0 + r as f64 * 70.0;
            svg.text(
                (8.0, top - 6.0),
                "lf-small lf-bold",
                &if r == 0 {
                    "Rank 0: owns cells 1 to 4, halo of cell 5".to_owned()
                } else {
                    "Rank 1: owns cells 5 to 8, halo of cell 4".to_owned()
                },
            );
            for k in 0..6 {
                let g = r * 4 + k;
                let x = RX + g as f64 * RW;
                let owned = (1..=4).contains(&k);
                let bad = owned && wrong.iter().any(|w| w.0 == g);
                let class = if bad {
                    "lf-fill-bad"
                } else if owned {
                    if r == 0 { "lf-c1" } else { "lf-c2" }
                } else {
                    "lf-soft"
                };
                svg.rect((x, top, RW, 28.0), 0.0, class);
                svg.text(
                    (x + RW / 2.0, top + 18.0),
                    "lf-mid lf-small",
                    &tidy(self.local[r][k], 2),
                );
                let note = if bad {
                    "wrong"
                } else if owned {
                    ""
                } else if (r == 0 && k == 0) || (r == 1 && k == 5) {
                    "edge"
                } else {
                    "halo"
                };
                if !note.is_empty() {
                    svg.text(
                        (x + RW / 2.0, top + 44.0),
                        if bad {
                            "lf-mid lf-small lf-bad"
                        } else {
                            "lf-mid lf-small lf-muted"
                        },
                        note,
                    );
                }
            }
        }
        for r in 0..2 {
            let x = 8.0 + r as f64 * 198.0;
            svg.text((x, 262.0), "lf-small lf-bold", &format!("Rank {r} runs"));
            for (k, op) in ORDERS[self.order[r]].iter().enumerate() {
                let waits = self.stuck.is_some_and(|pc| pc[r] == k);
                let line = format!(
                    "{}. {}{}",
                    k + 1,
                    Self::call(r, *op),
                    if waits { ": waits" } else { "" }
                );
                svg.text(
                    (x, 280.0 + k as f64 * 16.0),
                    if waits {
                        "lf-small lf-bad lf-bold"
                    } else {
                        "lf-small"
                    },
                    &line,
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("r0", "Rank 0", &ORDER_NAMES, self.order[0]),
            pick("r1", "Rank 1", &ORDER_NAMES, self.order[1]),
            button(
                "step",
                "Step",
                self.stuck.is_none() && self.steps < STEPS_MAX,
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("r0") {
            *self = Self::fresh([k.min(5), self.order[1]]);
        }
        if let Some(k) = action.picked("r1") {
            *self = Self::fresh([self.order[0], k.min(5)]);
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("reset") => *self = Self::fresh(self.order),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        if self.stuck.is_some() {
            return format!(
                "Step {} never ends: both ranks wait in a receive for a message the other has not sent, a deadlock.",
                self.steps + 1
            );
        }
        if self.steps == 0 {
            return "Before the first step every owned cell holds 50, and both halos hold 0 until a message fills them.".to_owned();
        }
        let wrong = self.wrong();
        if wrong.is_empty() {
            return format!(
                "After {} all 8 owned cells equal the serial solver's to the bit: {}.",
                counted(self.steps, "step", "steps"),
                self.serial_text()
            );
        }
        let shown: Vec<String> = wrong
            .iter()
            .take(2)
            .map(|(g, v, s)| format!("cell {g} is {} against {}", tidy(*v, 4), tidy(*s, 4)))
            .collect();
        format!(
            "After {}, {} of 8 owned cells differ from the serial solver: {}.",
            counted(self.steps, "step", "steps"),
            wrong.len(),
            shown.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "steps" => at_least(want, self.steps as f64),
            "right" => flag(want, self.right()),
            "wrong" => flag(want, self.steps > 0 && !self.wrong().is_empty()),
            "deadlock" => flag(want, self.stuck.is_some()),
            "r0" => is(want, self.order[0] as f64),
            "r1" => is(want, self.order[1] as f64),
            _ => false,
        })
    }
}

// Surface against volume.

/// For the rank that sends most: (cells sent, cells computed) a step, or
/// None when strips would be thinner than a row.
pub fn most_sent(n: usize, p: usize, layout: Layout) -> Option<(usize, usize)> {
    if layout == Layout::Strips && p > n {
        return None;
    }
    let cut = Cut::new(n, p, layout);
    let mut best = (0, cut.owned(0));
    for r in 0..cut.ranks() {
        let sent = cut.halo(r, false);
        if sent > best.0 {
            best = (sent, cut.owned(r));
        }
    }
    Some(best)
}

/// Sent over computed, for the rank that sends most.
pub fn share(n: usize, p: usize, layout: Layout) -> f64 {
    most_sent(n, p, layout).map_or(f64::NAN, |(s, c)| s as f64 / c as f64)
}

/// The smallest power of two P at which the share passes 10%.
pub fn first_over_tenth(n: usize, layout: Layout) -> Option<usize> {
    (0..=P_EXP_MAX)
        .map(|e| 1usize << e)
        .find(|p| share(n, *p, layout) > 0.1)
}

const N_EXP: (u32, u32) = (6, 14);
const P_EXP_MAX: u32 = 12;
/// The plot: P from 2⁰ to 2¹², the share from 0.01% to 1000%, on logs.
const PX0: f64 = 52.0;
const PX1: f64 = 384.0;
const PY0: f64 = 290.0;
const PY1: f64 = 76.0;
const DEC: (f64, f64) = (-4.0, 1.0);

/// N and P, as powers of two, and the cut.
#[derive(Clone, Debug)]
pub struct Surface {
    n_exp: u32,
    p_exp: u32,
    layout: Layout,
}

impl Surface {
    /// `n` and `p` (rounded to powers of two) and `layout`.
    pub fn new(spec: &FigureSpec) -> Self {
        let exp = |v: f64| v.max(1.0).log2().round();
        let n_exp = stop(exp(spec.number("n", 1024.0)), N_EXP.0, N_EXP.1);
        let p_exp = stop(exp(spec.number("p", 16.0)), 0, P_EXP_MAX);
        let layout = if spec.text("layout", "strips") == "blocks" {
            Layout::Blocks
        } else {
            Layout::Strips
        };
        Self {
            n_exp,
            p_exp,
            layout,
        }
    }

    pub fn n(&self) -> usize {
        1 << self.n_exp
    }

    pub fn p(&self) -> usize {
        1 << self.p_exp
    }

    fn x(e: u32) -> f64 {
        PX0 + (PX1 - PX0) * f64::from(e) / f64::from(P_EXP_MAX)
    }

    fn y(share: f64) -> f64 {
        let d = share.log10().clamp(DEC.0, DEC.1);
        PY0 - (PY0 - PY1) * (d - DEC.0) / (DEC.1 - DEC.0)
    }

    /// Whether P is the first power of two at which this cut passes 10%.
    pub fn first10(&self) -> bool {
        first_over_tenth(self.n(), self.layout) == Some(self.p())
    }

    fn what(&self) -> String {
        let cut = Cut::new(self.n(), self.p(), self.layout);
        match self.layout {
            Layout::Strips if self.p() > self.n() => "strips thinner than a row".to_owned(),
            Layout::Strips => format!("strips of {}", counted(self.n() / self.p(), "row", "rows")),
            Layout::Blocks => {
                let ((_, h), (_, w)) = cut.block(0);
                format!(
                    "blocks of {} × {} ({} × {})",
                    whole(h),
                    whole(w),
                    cut.pr,
                    cut.pc
                )
            }
        }
    }
}

impl Figure for Surface {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "N = {}, P = {}: {}",
                whole(self.n()),
                whole(self.p()),
                self.what()
            ),
        );
        let line = match most_sent(self.n(), self.p(), self.layout) {
            Some((s, c)) => format!(
                "a rank computes {} cells and sends {}: {}",
                whole(c),
                whole(s),
                pct(s as f64 / c as f64)
            ),
            None => "no such cut: P is more than N".to_owned(),
        };
        svg.text((8.0, 34.0), "lf-small lf-bold", &line);
        // The key.
        svg.line((8.0, 54.0), (30.0, 54.0), "lf-accent-line");
        svg.text((36.0, 58.0), "lf-small", "strips");
        svg.line((90.0, 54.0), (112.0, 54.0), "lf-good-line");
        svg.text((118.0, 58.0), "lf-small", "blocks");
        svg.line((172.0, 54.0), (194.0, 54.0), "lf-rule lf-dash");
        svg.text((200.0, 58.0), "lf-small", "10%");
        // Axes.
        svg.line((PX0, PY0), (PX1, PY0), "lf-line");
        svg.line((PX0, PY0), (PX0, PY1), "lf-line");
        for (k, label) in ["0.01%", "0.1%", "1%", "10%", "100%", "1000%"]
            .iter()
            .enumerate()
        {
            let y = Self::y(10f64.powf(DEC.0 + k as f64));
            svg.line((PX0 - 4.0, y), (PX0, y), "lf-line");
            svg.text((PX0 - 6.0, y + 4.0), "lf-small lf-end", label);
        }
        for e in (0..=P_EXP_MAX).step_by(2) {
            let x = Self::x(e);
            svg.line((x, PY0), (x, PY0 + 4.0), "lf-line");
            svg.text((x, PY0 + 18.0), "lf-mid lf-small", &whole(1 << e));
        }
        svg.text(
            ((PX0 + PX1) / 2.0, PY0 + 38.0),
            "lf-mid lf-small",
            "ranks P; up: sent ÷ computed",
        );
        let ten = Self::y(0.1);
        svg.line((PX0, ten), (PX1, ten), "lf-rule lf-dash");
        for (layout, class) in [
            (Layout::Strips, "lf-none lf-accent-line"),
            (Layout::Blocks, "lf-none lf-good-line"),
        ] {
            let mut d = String::new();
            for e in 1..=P_EXP_MAX {
                let s = share(self.n(), 1 << e, layout);
                if s.is_nan() {
                    break;
                }
                let cmd = if d.is_empty() { 'M' } else { 'L' };
                d.push_str(&format!("{cmd}{:.1} {:.1} ", Self::x(e), Self::y(s)));
            }
            if !d.is_empty() {
                svg.path(d.trim_end(), class);
            }
        }
        let s = share(self.n(), self.p(), self.layout);
        if self.p_exp > 0 && !s.is_nan() {
            svg.circle((Self::x(self.p_exp), Self::y(s)), 5.0, "lf-on");
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Plate side N",
                (f64::from(N_EXP.0), f64::from(N_EXP.1), 1.0),
                f64::from(self.n_exp),
                whole(self.n()),
            ),
            slider(
                "p",
                "Ranks P",
                (0.0, f64::from(P_EXP_MAX), 1.0),
                f64::from(self.p_exp),
                whole(self.p()),
            ),
            pick(
                "layout",
                "Cut into",
                &LAYOUTS,
                usize::from(self.layout == Layout::Blocks),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n_exp = stop(v, N_EXP.0, N_EXP.1);
        }
        if let Some(v) = action.set("p") {
            self.p_exp = stop(v, 0, P_EXP_MAX);
        }
        if let Some(k) = action.picked("layout") {
            self.layout = if k == 1 {
                Layout::Blocks
            } else {
                Layout::Strips
            };
        }
    }

    fn readout(&self) -> String {
        let other = match self.layout {
            Layout::Strips => Layout::Blocks,
            Layout::Blocks => Layout::Strips,
        };
        let name = |l: Layout| {
            if l == Layout::Strips {
                "strips"
            } else {
                "blocks"
            }
        };
        let Some((s, c)) = most_sent(self.n(), self.p(), self.layout) else {
            return format!(
                "With N = {} there are not {} rows to give out, so strips stop here; blocks would send {} of what they compute.",
                whole(self.n()),
                whole(self.p()),
                pct(share(self.n(), self.p(), Layout::Blocks))
            );
        };
        let then = most_sent(self.n(), self.p(), other).map_or_else(
            || format!("{} cannot be cut that thin", name(other)),
            |(s2, c2)| {
                format!(
                    "in {} it would send {}, {}",
                    name(other),
                    whole(s2),
                    pct(s2 as f64 / c2 as f64)
                )
            },
        );
        format!(
            "With N = {} and P = {} in {}, the rank that sends most computes {} cells and sends {} a step, {} of what it computes; {}.",
            whole(self.n()),
            whole(self.p()),
            name(self.layout),
            whole(c),
            whole(s),
            pct(s as f64 / c as f64),
            then
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, self.n() as f64),
            "p" => is(want, self.p() as f64),
            "layout" => {
                want == if self.layout == Layout::Blocks {
                    "blocks"
                } else {
                    "strips"
                }
            }
            "first10" => flag(want, self.first10()),
            _ => false,
        })
    }
}

// A vector datatype over a row-major array.

/// The array, with or without its halo ring, and the vector laid on it.
#[derive(Clone, Debug)]
pub struct Vector {
    rows: usize,
    cols: usize,
    halo: bool,
    start: usize,
    count: usize,
    block: usize,
    stride: usize,
}

const V_MAX: usize = 8;
const STRIDE_MAX: usize = 16;

impl Vector {
    /// `rows` (3 to 6), `cols` (4 to 8), `halo`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rows: spec.whole("rows", 6).clamp(3, 6) as usize,
            cols: spec.whole("cols", 8).clamp(4, 8) as usize,
            halo: spec.flag("halo"),
            start: 0,
            count: 1,
            block: 1,
            stride: 1,
        }
    }

    fn len(&self) -> usize {
        self.rows * self.cols
    }

    /// The elements picked, in order: some may lie past the end.
    pub fn picks(&self) -> Vec<usize> {
        (0..self.count)
            .flat_map(|b| (0..self.block).map(move |e| (b, e)))
            .map(|(b, e)| self.start + b * self.stride + e)
            .collect()
    }

    /// Whether the picks are column `c`, over the owned rows when the
    /// array has a halo and over all rows when not.
    pub fn is_column(&self, c: usize) -> bool {
        let rows = if self.halo {
            1..self.rows - 1
        } else {
            0..self.rows
        };
        let want: Vec<usize> = rows.map(|i| i * self.cols + c).collect();
        c < self.cols && self.picks() == want
    }

    fn list(&self) -> String {
        let picks = self.picks();
        let shown: Vec<String> = picks.iter().take(12).map(ToString::to_string).collect();
        let more = if picks.len() > 12 { ", …" } else { "" };
        format!("{}{more}", shown.join(", "))
    }
}

impl Figure for Vector {
    fn size(&self) -> (u32, u32) {
        (400, 334)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cw = 46.0;
        let ch = 32.0;
        let x0 = (400.0 - cw * self.cols as f64) / 2.0;
        let y0 = 40.0;
        svg.text(
            (8.0, 18.0),
            "lf-small",
            &if self.halo {
                format!(
                    "{} × {} doubles: {} × {} owned, the outer ring halo",
                    self.rows,
                    self.cols,
                    self.rows - 2,
                    self.cols - 2
                )
            } else {
                format!("{} × {} doubles, row-major", self.rows, self.cols)
            },
        );
        let picks = self.picks();
        let times = |i: usize| picks.iter().filter(|p| **p == i).count();
        for i in 0..self.len() {
            let (r, c) = (i / self.cols, i % self.cols);
            let ring = self.halo && (r == 0 || c == 0 || r == self.rows - 1 || c == self.cols - 1);
            let class = match times(i) {
                0 if ring => "lf-soft",
                0 => "lf-box",
                1 => "lf-c2",
                _ => "lf-fill-warn",
            };
            let (x, y) = (x0 + c as f64 * cw, y0 + r as f64 * ch);
            svg.rect((x, y, cw, ch), 0.0, class);
            svg.text(
                (x + cw / 2.0, y + ch / 2.0 + 4.0),
                if times(i) > 0 {
                    "lf-mid lf-small lf-bold"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &i.to_string(),
            );
        }
        let my = y0 + ch * self.rows as f64 + 26.0;
        svg.text(
            (8.0, my),
            "lf-small",
            &format!(
                "In memory, elements 0 to {}, one row after another",
                self.len() - 1
            ),
        );
        let sw = 384.0 / self.len() as f64;
        for i in 0..self.len() {
            let class = match times(i) {
                0 => "lf-box",
                1 => "lf-c2",
                _ => "lf-fill-warn",
            };
            svg.rect((8.0 + i as f64 * sw, my + 6.0, sw, 14.0), 0.0, class);
        }
        let past = picks.iter().filter(|p| **p >= self.len()).count();
        svg.text(
            (8.0, my + 42.0),
            "lf-small lf-mono",
            &format!(
                "MPI_Type_vector({}, {}, {}, ...) at element {}",
                self.count, self.block, self.stride, self.start
            ),
        );
        svg.text(
            (8.0, my + 60.0),
            if past > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &if past > 0 {
                format!(
                    "{} past the end of the array",
                    counted(past, "element lies", "elements lie")
                )
            } else {
                format!("picks {}", self.list())
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "start",
                "Starts at element",
                (0.0, (self.len() - 1) as f64, 1.0),
                self.start as f64,
                self.start.to_string(),
            ),
            slider(
                "count",
                "count",
                (1.0, V_MAX as f64, 1.0),
                self.count as f64,
                self.count.to_string(),
            ),
            slider(
                "block",
                "blocklength",
                (1.0, V_MAX as f64, 1.0),
                self.block as f64,
                self.block.to_string(),
            ),
            slider(
                "stride",
                "stride",
                (1.0, STRIDE_MAX as f64, 1.0),
                self.stride as f64,
                self.stride.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("start") {
            self.start = stop(v, 0, (self.len() - 1) as u32) as usize;
        }
        if let Some(v) = action.set("count") {
            self.count = stop(v, 1, V_MAX as u32) as usize;
        }
        if let Some(v) = action.set("block") {
            self.block = stop(v, 1, V_MAX as u32) as usize;
        }
        if let Some(v) = action.set("stride") {
            self.stride = stop(v, 1, STRIDE_MAX as u32) as usize;
        }
    }

    fn readout(&self) -> String {
        let picks = self.picks();
        let past = picks.iter().filter(|p| **p >= self.len()).count();
        format!(
            "Starting at element {}, {} of {} with a stride of {} pick {}: {}{}.",
            self.start,
            counted(self.count, "block", "blocks"),
            counted(self.block, "element", "elements"),
            self.stride,
            counted(picks.len(), "element", "elements"),
            self.list(),
            if past > 0 {
                format!(
                    ", and {} past the end of the array",
                    counted(past, "lies", "lie")
                )
            } else {
                String::new()
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "col" => want.parse::<usize>().is_ok_and(|c| self.is_column(c)),
            "count" => is(want, self.count as f64),
            "block" => is(want, self.block as f64),
            "stride" => is(want, self.stride as f64),
            "start" => is(want, self.start as f64),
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
        let lesson = halo();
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
            matches!(answer(".remainder"), Some(Answer::Number { value, .. }) if value == 166_000.0)
        );
        assert!(
            matches!(answer(".blocksend"), Some(Answer::Number { value, .. }) if value == 2048.0)
        );
        assert!(
            matches!(answer(".smallest"), Some(Answer::Number { value, .. }) if (value - 64.05).abs() < 0.01)
        );
        assert!(
            matches!(answer(".halocol"), Some(Answer::Word { accepted }) if accepted[0] == "4, 1, 7")
        );
        // Every goal is reachable: see the figures' tests below.
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(split(1000, 6, 4), (668, 166));
        assert_eq!(split(1000, 6, 3), (501, 167));
        assert_eq!(split(18, 4, 2), (10, 4));
        // MPI_Dims_create, as the standard's examples.
        assert_eq!(dims(6), (3, 2));
        assert_eq!(dims(7), (7, 1));
        assert_eq!(dims(4), (2, 2));
        assert_eq!(dims(12), (4, 3));
        assert_eq!(dims(64), (8, 8));
        assert_eq!(dims(256), (16, 16));
        // The 12 × 12 plate at P = 4.
        assert_eq!(Cut::new(PLATE, 4, Layout::Strips).total(false), 72);
        assert_eq!(Cut::new(PLATE, 4, Layout::Blocks).total(false), 48);
        let nine = Cut::new(PLATE, 9, Layout::Blocks);
        assert_eq!((nine.owned(4), nine.halo(4, false)), (16, 16));
        assert_eq!(
            (nine.neighbours(4, true).len(), nine.halo(4, true)),
            (8, 20)
        );
        // 4 096 on 64.
        assert_eq!(most_sent(4096, 64, Layout::Blocks), Some((2048, 262_144)));
        assert_eq!(most_sent(4096, 64, Layout::Strips), Some((8192, 262_144)));
        assert_eq!(pct(2048.0 / 262_144.0), "0.781%");
        assert_eq!(pct(8192.0 / 262_144.0), "3.13%");
        // The first P past 10% for strips at N = 4 096.
        assert_eq!(first_over_tenth(4096, Layout::Strips), Some(256));
        assert_eq!(pct(share(4096, 256, Layout::Strips)), "12.5%");
        assert_eq!(pct(share(4096, 128, Layout::Strips)), "6.25%");
        assert_eq!(pct(share(4096, 256, Layout::Blocks)), "1.56%");
        assert_eq!(first_over_tenth(4096, Layout::Blocks), None);
        assert_eq!(grouped(10_486), "10\u{202f}486");
        // 2P/N and 4√P/N against the counts of the model.
        for (n, p) in [(1024, 16), (4096, 1024), (16_384, 4096)] {
            let strips = 2.0 * p as f64 / n as f64;
            let blocks = 4.0 * (p as f64).sqrt() / n as f64;
            assert!((share(n, p, Layout::Strips) - strips).abs() < 1e-12);
            assert!((share(n, p, Layout::Blocks) - blocks).abs() < 1e-12);
        }
        // The block side at which exchange equals update.
        let b = even_side(2000.0, 0.1, 2.0);
        assert_eq!(tidy(b, 2), "64.05");
        let (x, u) = step_parts(b, COST);
        assert!((x - u).abs() < 1e-6);
        assert_eq!(tidy(x / 1000.0, 1), "8.2");
        assert_eq!(tidy(x - 8000.0, 0), "205");
        let (x, u) = step_parts(1024.0, COST);
        assert_eq!(tidy(x / 1000.0, 2), "11.28");
        assert_eq!(tidy(u / 1e6, 2), "2.1");
        assert_eq!(pct(x / (x + u)), "0.535%");
    }

    #[test]
    fn the_run_says_what_the_text_says() {
        assert!(RUN.contains(
            "2 threads (rows 9 9), exchange then update: 240 of 240 cells equal to the bit"
        ));
        assert!(RUN.contains(
            "4 threads (rows 5 5 4 4), exchange then update: 240 of 240 cells equal to the bit"
        ));
        assert!(RUN.contains("2 threads, update then exchange: 180 cells differ"));
        assert!(RUN.contains("4 threads, update then exchange: 180 cells differ"));
        // 18 inner rows of 10 inner cells.
        assert!(RUN.starts_with("serial: 100 steps of a 20 x 12 plate"));
        assert_eq!((20 - 2) * (12 - 2), 180);
        assert_eq!(split(18, 4, 3), (14, 4));
    }

    #[test]
    fn the_grid_counts_and_goals() {
        let mut g = Grid::new(&fig("halo-grid"));
        assert!(!g.reached("neighbours=4&stencil=5"));
        assert!(g.readout().contains("rank 1 owns rows 3 to 5"));
        assert!(g.readout().contains("2 neighbours (0, 2)"));
        assert!(g.readout().contains("all ranks send 72 cells"));
        g.act(&choose("layout", 1));
        g.act(&set("p", 9.0));
        g.act(&Action::Hit("rank:4".to_owned()));
        assert!(g.reached("neighbours=4&stencil=5"));
        let shown = g.draw();
        assert!(shown.contains("4 neighbours") && shown.contains("halo: 16 cells"));
        assert!(shown.contains(r#"data-hit="rank:8""#));
        g.act(&press("nine"));
        assert!(!g.reached("neighbours=4&stencil=5"));
        assert!(g.reached("neighbours=8"));
        // Fewest at P = 4: blocks, not strips.
        let mut f = Grid::new(&fig("halo-grid").set("p", "2"));
        assert!(!f.reached("p=4&fewest=1"));
        f.act(&set("p", 4.0));
        assert!(!f.reached("p=4&fewest=1"));
        f.act(&choose("layout", 1));
        assert!(f.reached("p=4&fewest=1"));
        // A rank out of range after fewer ranks is pulled back.
        f.act(&Action::Hit("rank:3".to_owned()));
        f.act(&set("p", 2.0));
        assert!(f.reached("rank=1"));
        f.act(&set("p", 1.0));
        assert!(f.readout().contains("0 neighbours") && f.readout().contains("0 cells a step"));
    }

    #[test]
    fn names_stay_off_the_halo() {
        // Strips of two rows: a neighbour's name sits in its row away from
        // the halo row, not on the line between them.
        let g = Grid::new(&fig("halo-grid").set("p", "6").set("rank", "2"));
        let shown = g.draw();
        // Rank 1 owns rows 2 and 3; its name is in row 2, centred at y 30 + 2.5·20 + 4.
        assert!(
            shown.contains(r#"y="84" class="lf-text lf-mid lf-small">r1<"#),
            "{shown}"
        );
        // Rank 3 owns rows 6 and 7; its name is in row 7.
        assert!(shown.contains(r#"y="184" class="lf-text lf-mid lf-small">r3<"#));
    }

    #[test]
    fn the_exchange_runs_and_goes_wrong() {
        let mut e = Exchange::new(&fig("halo-step"));
        assert!(!e.reached("steps=3&right=1"));
        e.act(&press("step"));
        assert!(e.reached("deadlock=1"));
        assert!(e.readout().contains("Step 1 never ends"));
        assert!(e.draw().contains("receive cell 5: waits"));
        assert!(e.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "step",
                enabled: false,
                ..
            }
        )));
        e.act(&choose("r0", 0));
        for _ in 0..3 {
            e.act(&press("step"));
        }
        assert!(e.reached("steps=3&right=1"));
        assert!(e.readout().contains("all 8 owned cells equal"));
        // Both send first: right too.
        let mut b = Exchange::fresh([0, 0]);
        for _ in 0..5 {
            b.step();
        }
        assert!(b.right());
        // Update before receive: wrong at once.
        let mut u = Exchange::fresh([3, 3]);
        u.step();
        assert_eq!(u.wrong(), vec![(4, 25.0, 50.0), (5, 25.0, 50.0)]);
        assert!(u.reached("wrong=1"));
        assert!(u.readout().contains("cell 4 is 25 against 50"));
        // Send, update, receive: the halo is one step old.
        let mut l = Exchange::fresh([2, 2]);
        l.step();
        assert_eq!(l.wrong(), vec![(4, 25.0, 50.0), (5, 25.0, 50.0)]);
        assert_eq!(l.local[0][5], 50.0, "the halo arrives after the update");
        l.step();
        l.step();
        let late = l.wrong();
        assert!(late.iter().any(|w| w.0 <= 4) && late.iter().any(|w| w.0 >= 5));
        assert!(late.len() >= 4, "{late:?}");
        // The serial values of three steps.
        let mut s = Exchange::fresh([0, 1]);
        for _ in 0..3 {
            s.step();
        }
        assert!(s.right());
        assert_eq!(
            s.serial_text(),
            "81.25, 62.5, 56.25, 50, 50, 43.75, 37.5, 18.75"
        );
    }

    #[test]
    fn the_surface_finds_ten_percent() {
        let mut s = Surface::new(&fig("halo-surface"));
        assert_eq!((s.n(), s.p()), (1024, 16));
        let goal = "n=4096&layout=strips&first10=1";
        assert!(!s.reached(goal));
        assert!(
            s.readout()
                .contains("computes 65\u{202f}536 cells and sends 2\u{202f}048 a step, 3.13%")
        );
        assert!(
            s.readout()
                .contains("in blocks it would send 1\u{202f}024, 1.56%")
        );
        s.act(&set("n", 12.0));
        s.act(&set("p", 7.0));
        assert!(!s.reached(goal));
        s.act(&set("p", 8.0));
        assert!(s.reached(goal));
        assert!(s.draw().contains("12.5%"));
        s.act(&choose("layout", 1));
        assert!(!s.reached(goal));
        // Strips thinner than a row do not exist.
        let mut t = Surface::new(&fig("halo-surface").set("n", "64").set("p", "128"));
        assert_eq!(most_sent(64, 128, Layout::Strips), None);
        assert!(t.readout().contains("strips stop here"));
        t.act(&choose("layout", 1));
        assert!(t.readout().contains("in blocks"));
        assert!(t.draw().contains("<path"));
    }

    #[test]
    fn the_vector_picks_a_column() {
        let mut v = Vector::new(&fig("halo-vector"));
        assert!(!v.reached("col=5"));
        assert_eq!(v.picks(), vec![0]);
        v.act(&set("start", 5.0));
        v.act(&set("count", 6.0));
        v.act(&set("stride", 8.0));
        assert!(v.reached("col=5"));
        assert!(
            v.readout()
                .contains("pick 6 elements: 5, 13, 21, 29, 37, 45.")
        );
        v.act(&set("count", 7.0));
        assert!(!v.reached("col=5"));
        assert!(v.readout().contains("1 lies past the end"));
        assert!(v.draw().contains("1 element lies past the end"));
        // Blocklength 2: columns 5 and 6.
        v.act(&set("count", 6.0));
        v.act(&set("block", 2.0));
        assert_eq!(&v.picks()[..4], &[5, 6, 13, 14]);
        // The halo version: 6 × 7, the left halo column beside the owned rows.
        let mut h = Vector::new(&fig("halo-vector").set("halo", "1").set("cols", "7"));
        assert!(h.draw().contains("4 × 5 owned"));
        h.act(&set("start", 7.0));
        h.act(&set("count", 4.0));
        h.act(&set("stride", 7.0));
        assert!(h.reached("col=0"));
        assert_eq!(h.picks(), vec![7, 14, 21, 28]);
        // Stride 5, the owned width, slants.
        h.act(&set("stride", 5.0));
        assert!(!h.reached("col=0"));
        // The same type from element 8 is the first owned column, from 13 the right halo.
        h.act(&set("stride", 7.0));
        h.act(&set("start", 13.0));
        assert!(h.reached("col=6"));
    }
}
