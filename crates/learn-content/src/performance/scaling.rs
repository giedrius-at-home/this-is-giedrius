//! Lesson 10: Amdahl, Gustafson and the algebra of scaling.
//!
//! Its figures: Amdahl's and Gustafson's laws as a curve, with the two
//! runs they compare drawn as bars; a scaling table with the Karp-Flatt
//! fraction worked out for every row and a verdict on its trend; the
//! universal scalability law with its peak; and a run's time beside its
//! bill in core-hours, with a deadline to meet.
//!
//! Every curve and every table here is computed from a stated model. The
//! machine the lesson was written on has two shared cores, which is one
//! point of a scaling curve and no evidence for any of them.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![scaling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "law-amdahl" => Box::new(Law::new(spec)),
        "law-karp" => Box::new(Table::new(spec)),
        "law-usl" => Box::new(Usl::new(spec)),
        "law-cost" => Box::new(Cost::new(spec)),
        _ => return None,
    })
}

fn scaling() -> Lesson {
    Lesson::new("performance", "scaling", "Amdahl, Gustafson and the algebra of scaling", 24)
        .summary("Work out what more cores can give a program and what they cost: derive Amdahl's and Gustafson's laws, measure the serial fraction from a scaling table, find the peak of a system whose overhead grows, and price a run in core-hours.")
        .text(
            "The bits course gave you Amdahl's law as a formula to use. This lesson derives it, because the derivation shows what the law assumes, and every way a real program misses the law is one of those assumptions failing. Four more pieces of algebra grow from the same start: the speed-up of a problem that grows with the machine, the serial fraction measured from timings, a model for overhead that grows with the cores, and what a run costs in core-hours.

Take a program that runs for T(1) on one core. Split that time in two: a share **s**, the **serial fraction**, in code that runs on one core however many there are, and the rest, 1 − s, in work that p cores can divide among themselves. Assume the division is perfect: the parallel part takes exactly a p-th of its time, and nothing is added for handing out the work. Then

```
T(p) = s·T(1) + (1 − s)·T(1) ÷ p
```

The **speed-up** is how many times sooner the run ends, S(p) = T(1) ÷ T(p):

```
S(p) = 1 ÷ (s + (1 − s)/p)
```

That is **Amdahl's law**, after Gene Amdahl's argument of 1967. Take a program that is 10% serial, on 8 cores: s + (1 − s)/p = 0.1 + 0.9/8 = 0.2125, so S = 4.71. Two more things follow from the formula by looking at it.

- As p grows, (1 − s)/p goes to zero and S approaches **1 ÷ s**. That is the **limit**: 10 for this program, on any machine.
- The **efficiency** E = S ÷ p is the share of the cores' time that did work. Multiply p into the bracket:

```
E(p) = S(p) ÷ p = 1 ÷ (1 + s·(p − 1))
```

Here E = 1 ÷ (1 + 0.1 × 7) = 59%. The other 41% of eight cores' time went into waiting for the serial part.

The law rests on three assumptions: that s is a fixed property of the program, that the parallel part divides perfectly, and that the problem stays the same size. The rest of the lesson drops them one at a time.",
        )
        .about(
            "s16",
            "A program is 5% serial. By Amdahl's law, what is its speed-up on 16 cores?",
            9.14,
            0.05,
            "times",
            "s + (1 − s)/p = 0.05 + 0.95 ÷ 16 = 0.109375, and 1 ÷ 0.109375 = 9.14.

The tempting answer is 16 × 0.95 = 15.2: sixteen cores, less the 5%. But the 5% is not lost from each core's share. It is a stretch of the run during which one core works and fifteen wait, and it does not shrink while everything around it does: on 16 cores the serial part is 0.05 of the 0.109, nearly half of the run.

The efficiency is 9.14 ÷ 16 = 57%, and the limit is 1 ÷ 0.05 = 20. Sixteen cores already deliver 46% of all that any machine can.",
        )
        .hint("Work out s + (1 − s)/p first, then take 1 over it.")
        .figure(
            fig("law-amdahl").set("s", 5).set("cores", 16),
            "The law as a curve. Both axes double at every step, so the ideal, a speed-up of p on p cores, is the diagonal. The two bars on top are the derivation: the run on one core and the run on p cores, drawn to one scale. It starts at 5% serial on 16 cores, the question you just answered. Move the cores and watch which part of the lower bar shrinks. Then move the serial fraction. The last control changes the question to a problem that grows with the cores: leave it for two more steps.",
        )
        .goal(
            "twenty",
            "A program is 2% serial. Find the fewest cores that make it 20 times faster.",
            fig("law-amdahl").set("s", 2).set("cores", 8),
            "law=fixed&s=2&cores=33",
            "33 cores. Solve 1 ÷ (0.02 + 0.98/p) = 20: the bracket must be 0.05, so 0.98/p = 0.03 and p = 32.7. 32 cores give 19.8 and 33 give 20.1, at an efficiency of 61%.

In general p = (1 − s) ÷ (1/S − s), and that formula shows what the last stretch costs. The limit of this program is 50. A speed-up of 20 took 33 cores. 40 takes 196. 49 takes 2 401.

There is a rule of thumb in the efficiency. E = 1 ÷ (1 + s·(p − 1)) is one half when s·(p − 1) = 1, at p = 1 + 1/s. Here that is 51 cores, and they give 25.5. So 1/s is two numbers in one: the speed-up you can never pass, and about the number of cores at which half of them are wasted and half of the limit is reached. Put the figure there: in the lower bar the parallel part has shrunk to about the length of the serial part (exactly so at 49 cores). Every core beyond that works on the smaller part of the run.",
        )
        .hint("Step the cores up one at a time near 32 and read the speed-up in the heading.")
        .text(
            "Before the formula is of any use you need s, and it is rarely where you first look. In your kind of work it hides in four places.

- **The input pipeline of a training job.** Batches are read, decoded and augmented on the CPU, and the GPUs wait for them. Say that on one GPU 20% of a step passes outside the GPU: waiting for the batch, Python between the calls, logging. More GPUs divide the other 80%. The limit is 1 ÷ 0.2 = 5, whatever you rent.
- **A Spark driver.** The executors scale out; the one driver plans the query, schedules every task and receives whatever you `collect()`. A `toPandas()` at the end pulls every row through that one process. A shuffle is different: it is not serial, but its cost grows with the number of partitions, which is the kind of loss the second half of this lesson models.
- **A global lock.** In the standard CPython build only one thread runs Python bytecode at a time, so threads of pure Python have s close to 1 (NumPy and PyTorch release the lock inside their own loops). An allocator's lock, a mutex around a shared map and a database with a single writer are the same thing at other scales.
- **Everything around the loop.** Start-up, imports, loading a checkpoint, evaluation and checkpoint writing between epochs, the final write of the result. For a short job these are most of s.

You can predict s from a profile of the one-core run (the profiling lesson): it is the share of the samples in code that will not be spread over the cores. And you can measure it from timings, which comes later in this lesson.",
        )
        .choice(
            "pipeline",
            "A training step takes 100 ms on one GPU: 20 ms to prepare the batch on the CPU and 80 ms on the GPU. On 8 GPUs, with the batch kept the same size and the GPU work shared perfectly, a step takes 20 + 10 = 30 ms. You may change one thing. Which gives the shortest step?",
            &[
                "16 GPUs in place of 8",
                "32 GPUs in place of 8",
                "The same 8 GPUs, with batch preparation made twice as fast",
                "All three give the same step",
            ],
            2,
            "Halving the preparation: 10 + 10 = 20 ms. With 16 GPUs the step takes 20 + 5 = 25 ms, and with 32 GPUs 20 + 2.5 = 22.5 ms. No number of GPUs brings it under the 20 ms that preparation takes: that is the limit of 5, in milliseconds.

The reason is in the run on 8 GPUs. Of its 30 ms, 20 are the serial part. More GPUs work on the 10 ms that are left. A faster pipeline works on the 20. Whenever the efficiency is under one half, the serial part is the larger part of the run, and it is the part to work on. In practice that means more DataLoader workers, decoding on the GPU, or caching the prepared data: all cheaper than GPUs.

Amdahl's law is usually quoted as a limit on parallel machines. Read it the other way round: it tells you which part of the program deserves your next week.",
        )
        .hint("Work out the step time for each choice: the 20 ms of preparation does not shrink with GPUs.")
        .text(
            "Amdahl's question holds the problem still and asks how much sooner it ends. That is **strong scaling**. It is often not what a bigger machine is bought for. Given 64 times the cores, people run a finer grid, more data or a larger model in the time they were willing to wait anyway. Growing the problem with the machine, so that the work per core stays the same, is **weak scaling**.

John Gustafson turned the algebra round in 1988, in a two-page note called \"Reevaluating Amdahl's Law\". Start from the run on p cores, and let s be the serial share *of that run*. One core, given the same job, would do the serial part and then the parallel work of all p cores, one after the other:

```
T(1) = s·T(p) + (1 − s)·T(p)·p
```

The **scaled speed-up** is how many times longer one core would need:

```
S(p) = s + (1 − s)·p = p − s·(p − 1)
```

This is a straight line in p, and it has no limit. The serial part has not gone away. It is the same stretch of time as before, with p cores' worth of parallel work beside it in place of one core's worth. Gustafson's note reported speed-ups of 1021, 1020 and 1016 on a machine of 1024 processors, for three applications at Sandia National Laboratories; Amdahl's formula with even 1% serial allows 91 on that machine.

The two laws do not disagree. They are the same split of a run, described from its two ends, and their two s are shares of different runs: Amdahl's of the run on one core, Gustafson's of the run on p cores. What weak scaling adds is an observation about programs: when the problem grows, the parallel part usually grows faster than the serial part, so the serial *fraction* shrinks.

They are measured differently too.

- **Strong scaling**: one fixed input, timed on 1, 2, 4, 8… cores. Plot the speed-up against the cores on doubling axes, with the ideal as the diagonal, as in the figure above. Report the efficiency T(1) ÷ (p × T(p)).
- **Weak scaling**: the input grows in proportion to the cores. Plot the run time against the cores: the ideal is a flat line. Report the weak-scaling efficiency T(1) ÷ T(p).

Always say which of the two a number is. \"It scales to 1 000 cores\" is a weak-scaling sentence far more often than a strong-scaling one.",
        )
        .about(
            "scaled",
            "A simulation sized for 64 cores spends 5% of its run there in serial code. By Gustafson's formula, how many times longer would one core need for the same job?",
            60.85,
            0.01,
            "times",
            "S = p − s·(p − 1) = 64 − 0.05 × 63 = 60.85.

Compare the other 5%. A fixed problem that is 5% serial *on one core* gets 1 ÷ (0.05 + 0.95/64) = 15.4 from 64 cores. The same percentage and the same cores give 15.4 or 60.85, and both are right, because the two percentages are shares of different runs.

Seen from one core, this simulation is hardly serial at all. Its serial part is 0.05 of a run that one core would need 60.85 times as long for, so s = 0.05 ÷ 60.85 = 0.082%. Put that into Amdahl's formula with p = 64 and 60.85 comes out again. The figure above draws it when you switch it to the scaled problem: the one-core bar is then the long one, and nearly all of it is parallel work.",
        )
        .hint("S = p − s × (p − 1), with s = 0.05.")
        .text(
            "Training on several GPUs is weak scaling in exactly this sense. In data-parallel training every GPU keeps its own batch, so p GPUs process a **global batch** p times as large in each step, and the samples per second grow nearly in step with p until the input pipeline or the exchange of gradients holds them back.

That is a statement about throughput, and throughput is not what you wanted. You wanted a trained model sooner: **time to accuracy**. The two part ways because a larger batch changes the optimisation. An epoch now has p times fewer weight updates. Each update averages more samples and is less noisy, which allows a larger learning rate, but only up to a point. Goyal and colleagues (\"Accurate, Large Minibatch SGD: Training ImageNet in 1 Hour\", 2017) raised the learning rate in proportion to the batch, with a warm-up over the first epochs, and matched the accuracy of the small-batch run up to a global batch of 8 192 images on 256 GPUs. Where that stops holding depends on the model, the data and the optimiser. Past it, the same accuracy takes more epochs or is not reached, and the GPUs you added produce samples per second that do not turn into progress.

So measure both, and name them: samples per second against GPUs, and hours (or GPU-hours) to a stated validation accuracy. Only the second is the speed-up of training.",
        )
        .text(
            "Now measure s. A scaling table gives you T(p) for a few values of p. Solve Amdahl's law for the serial fraction: 1/S = s + (1 − s)/p, so s·(1 − 1/p) = 1/S − 1/p. Computed from a *measured* speed-up, that s is the **experimentally determined serial fraction** of Alan Karp and Horace Flatt (1990), written e:

```
e = (1/S − 1/p) ÷ (1 − 1/p)
```

Read it as it stands. 1/S is the share of the one-core time that the run took. 1/p is the share a perfect run would have taken. Their difference is the time that should not be there, and the division rescales it so that no speed-up at all gives e = 1 and a perfect one gives e = 0.

One row gives one e, and that says no more than the efficiency does. The information is in how e **changes down the table**, because by Amdahl's law it must not:

- **e the same in every row**: a true serial part. The program follows Amdahl's curve, and the work to do is in the serial code.
- **e rising with p**: the loss grows with the cores, so it is not a serial part but **overhead**: communication, a contended lock, cache lines passed between cores (the false sharing lesson). A cost of c seconds for each core added makes e rise in a straight line, by c ÷ T(1) per core.
- **e near zero, then jumping**: the time stopped falling at some p. Something shared is full, most often the memory bus (the bandwidth lesson).
- **e negative**: the speed-up is above p. Cores do not make work disappear, so look at the baseline: usually the one-core run did not fit a cache that each core's share fits.

The efficiency cannot tell these apart: it falls in all of the first three.",
        )
        .about(
            "karp",
            "A job takes 100 s on one core and 20 s on 8 cores. What is its Karp-Flatt serial fraction e, in percent?",
            8.57,
            0.05,
            "%",
            "S = 100 ÷ 20 = 5, so 1/S = 0.2, and 1/p = 0.125. Then e = (0.2 − 0.125) ÷ (1 − 0.125) = 0.075 ÷ 0.875 = 0.0857, or 8.57%.

Check it against Amdahl's law: 0.0857 + (1 − 0.0857)/8 = 0.2, the share of the one-core time that the run took. Two wrong answers come from stopping early: 7.5% is the difference before the division, and 37.5% is 1 − E, the share of the cores' time that was wasted, which is another quantity.

From this one row you cannot tell a program that is 8.57% serial from a perfectly parallel one that loses 7.5 s to overhead. You need the other rows.",
        )
        .hint("S = 5. Then e = (1/S − 1/p) ÷ (1 − 1/p).")
        .figure(
            fig("law-karp"),
            "Four jobs, each timed on 1 to 32 cores. The times come from four small models, one for each cause in the list above, so every shape is clean; a measured table is noisier. The figure works out the speed-up, the efficiency and e for every row, and draws e as a bar. Press a row to see its arithmetic. For each job, decide from the e column what limits it before you read the verdict under the table. The slider adds a cost for every core beyond the first.",
        )
        .goal(
            "turn",
            "One of the four jobs has nothing wrong with it but a serial part. Find it. Then give that job a cost for each added core, and raise it until 32 cores are slower than 16.",
            fig("law-karp").set("job", "c"),
            "job=a&slower=1",
            "Job A: e is 5.0% in every row, so Amdahl's law fits it with s = 5% and a limit of 20. (Job B's e climbs from 1.5% to 9.0%: a cost per core. Job C's is zero until the time stops at 31.25 s: a full memory bus. Job D's turns negative at 4 cores, down to −8.6%: a baseline that did not fit the cache.)

With 0.19 s for every added core, job A takes 13.79 s on 16 cores and 13.86 s on 32. Now read the two columns. The speed-up still rises down to the 16-core row, and only the last row shows that something is wrong. The e column shows it from the top: 5.4%, 5.8%, 6.5%, 8.0%, 11.1%. That is the use of the measure: it warns at 4 cores of what the time shows at 32. The rise per core is c ÷ T(1) = 0.19 ÷ 100, which is 0.19 points, so two rows of the table are enough to read off both s and c.

One caution, with numbers. At 2 cores e is 2/S − 1, the difference of two nearly equal numbers. If job A's 52.5 s on 2 cores is measured 1% too long, e comes out as 6.05% in place of 5%. The same 1% on the 32-core row moves e by 0.08 of a point. Trust the rows with many cores, and time them with the care of the measuring lesson.",
        )
        .hint("Look for the job whose e column does not change. Then move the slider and compare the times of the last two rows.")
        .text(
            "Amdahl's model knows one way to lose time: waiting for the serial part. The table showed a second, a cost that grows with the cores. Neil Gunther's **universal scalability law** has a term for each. It is written for throughput: C(N) is the work that N workers (cores, nodes, executors) finish per second, relative to one worker.

```
C(N) = N ÷ (1 + α·(N − 1) + β·N·(N − 1))
```

- **α, contention**: the share of the work that has to queue for something only one worker can have at a time: a lock, the driver, a single disk. With β = 0, divide top and bottom by N and you have Amdahl's law with s = α.
- **β, coherency**: what the workers pay to stay consistent with each other. Each of the N workers loses a little time to each of the other N − 1, so the term counts pairs. It is the cache line that every core writes in turn, the state that nodes exchange at every step, the shuffle that moves data from every input partition to every output partition.

A term that grows with N² changes the picture more than the size of β suggests. The top of the fraction grows with N and the bottom with N², so the throughput does not level off: it reaches a **peak** and then falls. Past the peak, an added node makes the whole system slower. To find the peak, turn the fraction over:

```
1 ÷ C(N) = (1 − α)/N + α + β·(N − 1)
```

The first term falls as N grows and the last one rises. Their sum is smallest where the two change at the same rate, (1 − α)/N² = β:

```
N* = √((1 − α) ÷ β)
```

In practice you measure the throughput at five or six values of N, fit α and β to them, and know the peak before you pay for the nodes beyond it. The method is from Gunther's book *Guerrilla Capacity Planning* (2007).",
        )
        .number(
            "peak",
            "A service is measured on 1 to 24 nodes, and the fit gives α = 4% and β = 0.06%. At how many nodes does its throughput peak?",
            40.0,
            "nodes",
            "N* = √((1 − 0.04) ÷ 0.0006) = √1 600 = 40.

At the peak C(40) = 40 ÷ (1 + 0.04 × 39 + 0.0006 × 40 × 39) = 40 ÷ 3.496 = 11.4: forty nodes, the throughput of eleven and a half. Contention alone, the 4%, would have allowed 25 in the end. A coherency cost that looks like a rounding error, six parts in ten thousand, holds the system under half of that.

And the fit was made on 24 nodes or fewer, where the curve is still rising. That is the value of the model: the peak is predicted from measurements taken before it.",
        )
        .hint("N* = √((1 − α) ÷ β), with both as fractions: 0.04 and 0.0006.")
        .figure(
            fig("law-usl").set("alpha", 4).set("beta", 0.06).set("nodes", 24),
            "The law as a curve, for the service of the last question: α = 4%, β = 0.06%, measured up to 24 nodes. The two thin lines are what you would have without the losses: the ideal, and contention alone, which is Amdahl's curve. Slide the nodes past the peak and read the second line of the heading. Then set β to zero, and bring it back one step at a time.",
        )
        .goal(
            "peak16",
            "A cluster has a contention of 5%. Set the coherency so that its throughput peaks at 16 nodes.",
            fig("law-usl").set("alpha", 5).set("beta", 0.02).set("nodes", 32),
            "alpha=5&peak=16",
            "Solve N* = √((1 − α) ÷ β) for β: β = (1 − α) ÷ N*² = 0.95 ÷ 256 = 0.37%. (Anything from 0.35% to 0.39% puts the best whole number of nodes at 16.)

A third of a percent for each pair of nodes, and the cluster is at its best with 16, where at β = 0.37% it delivers 6.07 times one node. Now slide the nodes to 64. The throughput is 3.36, and the figure says that 4 nodes give the same. That is no accident. In 1 ÷ C(N) = (1 − α)/N + α + β·(N − 1), the node counts N and N*²/N give the same value, so on a doubling axis the curve is symmetric around its peak: four times too many nodes are as bad as four times too few, 64 and 4 on either side of 16.

So the question \"how many nodes should we buy?\" can have an answer smaller than the number you have. The work that pays is on β: less shared state, fewer rounds of agreement, coarser partitions.",
        )
        .hint("Turn the peak formula round: β = (1 − α) ÷ N*². The slider is in percent.")
        .text(
            "A cluster does not bill you for speed-up. It bills **core-hours**: the cores you hold, times the hours you hold them, whether they worked or waited. On Snellius, the Dutch national supercomputer at SURF, a project's budget is counted in SBUs (system billing units), and one core of a thin node for one hour is 1 SBU. LUMI, the EuroHPC machine in Finland, grants CPU-core-hours and GPU-hours. So a run on p cores costs p × T(p), and with Amdahl's T(p):

```
p × T(p) = T(1) × (1 − s + s·p) = T(1) ÷ E
```

Both forms say something. The first: the parallel work costs the same core-hours however many cores share it, while the serial part is paid for p times over, because p − 1 cores are held idle while one works. Every core you add puts s × T(1) core-hours on the bill. The second: the efficiency is the share of the bill that bought work.

So under Amdahl's law more cores always finish sooner and always cost more, and the choice lies between two limits.

- A **deadline**: use the fewest cores that meet it. Every core beyond that only adds cost.
- A **budget**: use as many cores as it pays for, and think twice beyond about 1/s cores, where half the bill is idling.

Under the universal scalability law there is a third case: past the peak, more cores cost more *and* finish later.

When you have many independent runs, a sweep over hyper-parameters or a thousand files to convert, there is a better use of the same cores: give each run few cores, where its efficiency is high, and run many at once. Across independent runs s is zero.

The same algebra holds for GPU-hours. The eight GPUs of the training step above, at an efficiency of 42%, are billed as eight and work as 3.3.",
        )
        .number(
            "hours",
            "A job takes 100 hours on one core and is 4% serial. On 16 cores it runs for 10 hours and costs 160 core-hours. By Amdahl's law, how many core-hours does it cost on 64 cores?",
            352.0,
            "core-hours",
            "On 64 cores it runs for 100 × (0.04 + 0.96/64) = 5.5 hours, and 64 × 5.5 = 352 core-hours. Or straight from the bill: 100 × (1 − 0.04 + 0.04 × 64) = 352.

Going from 16 to 64 cores saved 4.5 hours and cost 192 more core-hours: 43 core-hours for every hour saved. The efficiency fell from 100 ÷ 160 = 62.5% to 100 ÷ 352 = 28%. Whether that is a good trade depends on what an hour of waiting is worth to you, and that is a question the formula cannot answer. It can only make sure you know the price.",
        )
        .hint("First the run time on 64 cores, then times 64.")
        .figure(
            fig("law-cost").set("t1", 100).set("s", 4).set("cores", 16),
            "The job of the last question: 100 hours on one core, 4% serial, here on 16 cores. On the left its run time, on the right its bill, both on doubling axes. Add cores and watch the two dots part: the time sinks towards the serial part, the bill climbs away from the thin line. Then choose a deadline.",
        )
        .goal(
            "deadline",
            "A job takes 48 hours on one core and is 2% serial. The result is needed within 2 hours. Meet the deadline for the fewest core-hours.",
            fig("law-cost").set("t1", 48).set("s", 2).set("cores", 8).set("deadline", 2),
            "t1=48&s=2&deadline=2&cheapest=1",
            "46 cores. The run time 48 × (0.02 + 0.98/p) must be at most 2 hours: 0.98/p ≤ 2/48 − 0.02, so p ≥ 45.2. With 46 cores the job runs for 1.98 hours and costs 91.2 core-hours. Since every added core adds to the bill, the fewest cores that meet a deadline are also the cheapest way to meet it.

One core would have cost 48 core-hours. You pay 1.9 times that to wait 24 times less, which is a good trade. Compare the easy choice, a whole node of 128 cores: 1.33 hours and 170 core-hours, nearly twice the bill to save 39 minutes.

Now set the deadline to 1 hour. The serial part alone takes 48 × 0.02 = 0.96 hours, so the deadline is only just possible: it takes 1 176 cores and 1 176 core-hours. A deadline under 0.96 hours cannot be bought at any price. When someone asks for a result sooner, the first thing to compute is s × T(1).",
        )
        .hint("More cores always cost more here. So how many do you need at the least?")
        .text(
            r#"A scaling claim is a measurement, so everything in the measuring lesson applies, and a scaling study adds a few rules of its own.

1. **Fix the input and the build**, and decide what is timed: the whole job with its start-up, or the steady state of its main loop. Say which.
2. **Pin the threads**, so that p threads have p cores to themselves and the scheduler cannot move them elsewhere. Check with `lscpu -e` that the CPUs you name are distinct cores and not two hardware threads of one.
3. **Double the cores** from 1 to all you have, with **several runs of each**, warmed up. Take the minimum or the median as the measuring lesson says, and keep the spread.
4. **Choose the baseline honestly.** T(1) is the best one-core program you have. A parallel program run on one thread still pays for its locks and atomics, and makes every speed-up look better.
5. **Make the table**: cores, time, speed-up, efficiency, e.
6. **State the machine**: processor, sockets and cores, memory channels, compiler and flags, the pinning, the input size.

The loop, for a program that takes its thread count from the environment:

```bash
for p in 1 2 4 8; do
  OMP_NUM_THREADS=$p taskset -c 0-$((p-1)) ./solver input.dat
done
```

A Rust program on Rayon reads `RAYON_NUM_THREADS` in the same way. macOS has no `taskset`; there you can only set the thread count. On a cluster, ask Slurm for the cores with `--cpus-per-task`, and for the node to yourself with `--exclusive`, or your neighbours share the memory bus with you.

The table, in Python:

```python
def karp_flatt(speedup, p):
    return (1 / speedup - 1 / p) / (1 - 1 / p)

times = {1: 100.0, 2: 52.5, 4: 28.75, 8: 16.875}   # cores: seconds

print("  p       T      S     E      e")
for p, t in times.items():
    s = times[1] / t
    e = f"{karp_flatt(s, p):6.3f}" if p > 1 else ""
    print(f"{p:3d} {t:7.2f} {s:6.2f} {s / p:5.0%} {e}")
```

```
  p       T      S     E      e
  1  100.00   1.00  100%
  2   52.50   1.90   95%  0.050
  4   28.75   3.48   87%  0.050
  8   16.88   5.93   74%  0.050
```

Your server has two cores, so its table has two rows: one value of e and no trend. That is enough for the lab, and it is why the curves in this lesson come from models and not from that machine.

With the table you can answer the question people ask, **"will it scale?"**, and the answer is never yes or no. It has four parts: which scaling (the same problem sooner, or a bigger problem in the same time), up to how many cores, limited by what, and at what cost. For example: "On this input e stays at 3% from 4 to 32 cores, so it is a serial part: the loader. That is worth about 34 cores, where the job runs 17 times faster for twice the core-hours. Beyond that, fix the loader first.""#,
        )
        .text(
            "**What you can do now**

- Derive Amdahl's law, and work out a speed-up, an efficiency and the limit 1/s.
- Find the cores a speed-up needs, and the point near 1/s cores where half of them are wasted.
- Tell strong scaling from weak scaling, and compute Gustafson's scaled speed-up.
- Compute the Karp-Flatt fraction for every row of a scaling table, and read its trend: a serial part, growing overhead, a full shared resource, a doubtful baseline.
- Find the peak of a system with contention and coherency, and say when more nodes make it slower.
- Price a run in core-hours, and choose the cores for a deadline or a budget.
- Run a scaling study that someone else can repeat, and answer \"will it scale?\" in four parts.

Next: the lab, where you measure, predict and measure again on your own machines, and then the build: matrix multiply, from naive to near BLAS.",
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

/// A speed-up, a time or a count to about three figures: "9.14", "20.1",
/// "352", "1 176".
fn figures(value: f64) -> String {
    if value.is_nan() {
        "0".to_owned()
    } else if value >= 999.5 {
        grouped(value.round() as u128)
    } else if value >= 99.95 {
        format!("{value:.0}")
    } else if value >= 9.995 {
        tidy(value, 1)
    } else {
        tidy(value, 2)
    }
}

/// A share as a percentage to one decimal, with a real minus sign and no
/// minus zero: "5.0%", "−8.6%".
fn points(share: f64) -> String {
    let rounded = (share * 1000.0).round() / 10.0;
    if rounded < 0.0 {
        format!("−{:.1}%", -rounded)
    } else {
        format!("{:.1}%", rounded.abs())
    }
}

/// A coordinate to one decimal, so that the drawing stays short.
fn px(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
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

/// The serial fractions a slider stops at, in tenths of a percent: close
/// to even steps on a logarithmic scale, from 0.1% to 50%.
const SERIAL: [u32; 27] = [
    1, 2, 3, 4, 5, 6, 8, 10, 12, 14, 16, 18, 20, 25, 30, 40, 50, 60, 80, 100, 120, 150, 200, 250,
    300, 400, 500,
];

/// The stop of [`SERIAL`] nearest to `percent`.
fn serial_stop(percent: f64) -> usize {
    let off = |stop: &usize| (f64::from(SERIAL[*stop]) - percent * 10.0).abs();
    (0..SERIAL.len())
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(0)
}

/// The serial fraction at a stop of [`SERIAL`].
fn serial(stop: usize) -> f64 {
    f64::from(SERIAL[stop.min(SERIAL.len() - 1)]) / 1000.0
}

/// The same in percent, as it is written: "1.6", "20".
fn serial_percent(stop: usize) -> String {
    tidy(f64::from(SERIAL[stop.min(SERIAL.len() - 1)]) / 10.0, 1)
}

/// A curve through `points`, as the `d` of a path.
fn curve(points: impl Iterator<Item = (f64, f64)>) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.enumerate() {
        d.push_str(&format!("{}{x:.1} {y:.1}", if i == 0 { "M" } else { " L" }));
    }
    d
}

/// A box in the drawing that steps a count down or up by one: `id` is
/// what it sends, `label` what a screen reader says, `text` what it
/// shows.
fn step_box(svg: &mut Svg, id: &str, label: &str, text: &str, (x, y): (f64, f64)) {
    svg.hit(id, label, |s| {
        s.rect((x, y, 64.0, 20.0), 4.0, "lf-bit");
        s.text((x + 32.0, y + 14.0), "lf-mid lf-small", text);
    });
}

// The laws.

/// Amdahl's law: the speed-up on `p` cores of a fixed problem whose run on
/// one core is serial for the share `s`.
pub fn amdahl(s: f64, p: f64) -> f64 {
    1.0 / (s + (1.0 - s) / p)
}

/// Gustafson's law: how many times longer one core would need for a run
/// that on `p` cores is serial for the share `s`.
pub fn gustafson(s: f64, p: f64) -> f64 {
    p - s * (p - 1.0)
}

/// The serial fraction Amdahl's law would need to give `speedup` on `p`
/// cores (Karp and Flatt): 1 for no speed-up, 0 for a perfect one.
pub fn karp_flatt(speedup: f64, p: f64) -> f64 {
    (1.0 / speedup - 1.0 / p) / (1.0 - 1.0 / p)
}

/// The universal scalability law: the throughput of `n` workers relative
/// to one, with contention `alpha` and coherency `beta`.
pub fn usl(alpha: f64, beta: f64, n: f64) -> f64 {
    n / (1.0 + alpha * (n - 1.0) + beta * n * (n - 1.0))
}

/// Where that throughput peaks: √((1 − α) ÷ β). There is no peak without
/// coherency.
pub fn usl_peak(alpha: f64, beta: f64) -> Option<f64> {
    (beta > 0.0).then(|| ((1.0 - alpha) / beta).sqrt())
}

// Amdahl's and Gustafson's laws as one curve.

/// A program with a serial fraction on a number of cores, read as a fixed
/// problem (Amdahl) or as one that grows with the cores (Gustafson).
#[derive(Clone, Debug)]
pub struct Law {
    /// Which stop of [`SERIAL`] the serial fraction is.
    serial: usize,
    cores: u32,
    /// Whether the problem grows with the cores.
    scaled: bool,
}

impl Law {
    const MOST: u32 = 128;
    /// The plot: its left and right edges, its top and its bottom.
    const PLOT: (f64, f64, f64, f64) = (44.0, 388.0, 96.0, 286.0);

    /// `s` is the serial fraction in percent, `cores` the cores, and `law`
    /// is "fixed" (Amdahl) or "scaled" (Gustafson).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            serial: serial_stop(spec.number("s", 5.0)),
            cores: whole(spec, "cores", 16, (1, Self::MOST)),
            scaled: spec.text("law", "fixed") == "scaled",
        }
    }

    fn s(&self) -> f64 {
        serial(self.serial)
    }

    /// The speed-up by the law chosen.
    pub fn speedup(&self) -> f64 {
        self.by(self.scaled, f64::from(self.cores))
    }

    fn by(&self, scaled: bool, p: f64) -> f64 {
        if scaled {
            gustafson(self.s(), p)
        } else {
            amdahl(self.s(), p)
        }
    }

    pub fn efficiency(&self) -> f64 {
        self.speedup() / f64::from(self.cores)
    }

    /// The run on one core and the run on all the cores, each as the
    /// lengths of its serial and its parallel part, with the longer run
    /// as 1.
    fn runs(&self) -> [(f64, f64); 2] {
        let (s, p) = (self.s(), f64::from(self.cores));
        if self.scaled {
            let one = s + (1.0 - s) * p;
            [(s / one, (1.0 - s) * p / one), (s / one, (1.0 - s) / one)]
        } else {
            [(s, 1.0 - s), (s, (1.0 - s) / p)]
        }
    }

    fn said(&self) -> String {
        counted(self.cores as usize, "core", "cores")
    }

    fn x(cores: f64) -> f64 {
        let (left, right, ..) = Self::PLOT;
        left + cores.log2().clamp(0.0, 7.0) / 7.0 * (right - left)
    }

    fn y(speedup: f64) -> f64 {
        let (.., top, bottom) = Self::PLOT;
        bottom - speedup.log2().clamp(0.0, 7.0) / 7.0 * (bottom - top)
    }

    /// One law's curve over the whole plot.
    fn path(&self, scaled: bool) -> String {
        curve((0..=70).map(|k| {
            let p = 2f64.powf(f64::from(k) / 10.0);
            (Self::x(p), Self::y(self.by(scaled, p)))
        }))
    }
}

impl Figure for Law {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (s, p) = (self.s(), f64::from(self.cores));
        let speedup = self.speedup();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &format!(
                "{}, {}% serial: {} {}",
                self.said(),
                serial_percent(self.serial),
                if self.scaled {
                    "scaled speed-up"
                } else {
                    "speed-up"
                },
                figures(speedup)
            ),
        );
        let percent = format!("{:.0}%", 100.0 * self.efficiency());
        svg.text(
            (8.0, 27.0),
            "lf-small",
            &if self.scaled {
                format!("Efficiency {percent}. No limit: the problem grows with the cores.")
            } else {
                format!(
                    "Efficiency {percent}. The limit is 1 ÷ s = {}.",
                    figures(1.0 / s)
                )
            },
        );

        // The two runs, to one scale.
        let (left, full) = (84.0, 308.0);
        for (row, (label, (serial, parallel))) in ["1 core".to_owned(), self.said()]
            .into_iter()
            .zip(self.runs())
            .enumerate()
        {
            let top = 36.0 + 16.0 * row as f64;
            svg.text((8.0, top + 10.0), "lf-small", &label);
            svg.rect((left, top, px(serial * full), 12.0), 0.0, "lf-on");
            svg.rect(
                (px(left + serial * full), top, px(parallel * full), 12.0),
                0.0,
                "lf-c1",
            );
        }
        svg.rect((84.0, 69.0, 9.0, 9.0), 0.0, "lf-on");
        svg.text((97.0, 77.0), "lf-tiny", "serial part");
        svg.rect((170.0, 69.0, 9.0, 9.0), 0.0, "lf-c1");
        svg.text(
            (183.0, 77.0),
            "lf-tiny",
            &if self.scaled {
                format!("parallel work: × {} for 1 core alone", self.cores)
            } else {
                format!("parallel part: ÷ {} on {}", self.cores, self.said())
            },
        );

        // The plot: both axes double at every step.
        // The rules start at the ideal line: above it there is nothing to
        // read, and the corner is kept for the legend.
        let (x0, x1, y1, y0) = Self::PLOT;
        svg.line((x0, y1), (x0, y0), "lf-rule");
        for k in 0..=7u32 {
            let value = f64::from(1u32 << k);
            let label = (1u32 << k).to_string();
            let at = px(Self::y(value));
            svg.line((x0 - 3.0, at), (x0, at), "lf-rule");
            svg.line((px(Self::x(value)), at), (x1, at), "lf-rule");
            svg.text(
                (38.0, px(Self::y(value) + 3.5)),
                "lf-end lf-tiny lf-muted",
                &label,
            );
            svg.text(
                (px(Self::x(value)), 298.0),
                "lf-mid lf-tiny lf-muted",
                &label,
            );
        }
        // Above the top mark of the axis, clear of its number.
        svg.text((8.0, 84.0), "lf-tiny lf-muted", "speed-up");
        svg.text((216.0, 311.0), "lf-mid lf-tiny lf-muted", "cores");
        svg.line((x0, y0), (x1, Self::y(128.0)), "lf-line lf-thin lf-dash");
        svg.path(&self.path(!self.scaled), "lf-none lf-line lf-thin");
        svg.path(&self.path(self.scaled), "lf-none lf-accent-line");
        // Amdahl's limit, from where the ideal line reaches it.
        let limit = 1.0 / s;
        if !self.scaled && limit <= 128.0 {
            let at = px(Self::y(limit));
            svg.line(
                (px(Self::x(limit)), at),
                (x1, at),
                "lf-bad-line lf-thin lf-dash",
            );
            // Its name goes left of where it starts: above the ideal line,
            // where nothing else is drawn.
            svg.text(
                (px(Self::x(limit)) - 4.0, at - 2.0),
                "lf-end lf-tiny lf-bad",
                &format!("limit {}", figures(limit)),
            );
        }
        // What each line is, and the two boxes that step the cores: all in
        // the corner above the ideal line, where no curve can be.
        let names = [
            "fixed problem: Amdahl's law",
            "scaled problem: Gustafson's law",
        ];
        for (row, (class, name)) in [
            (
                "lf-line lf-thin lf-dash",
                "ideal: every core counts in full",
            ),
            ("lf-accent-line", names[usize::from(self.scaled)]),
            ("lf-line lf-thin", names[usize::from(!self.scaled)]),
        ]
        .into_iter()
        .enumerate()
        {
            let at = 107.0 + 13.0 * row as f64;
            svg.line((52.0, at), (72.0, at), class);
            svg.text((77.0, at + 3.5), "lf-tiny", name);
        }
        step_box(
            &mut svg,
            "cores:less",
            "One core fewer",
            "− 1 core",
            (52.0, 146.0),
        );
        step_box(
            &mut svg,
            "cores:more",
            "One core more",
            "+ 1 core",
            (124.0, 146.0),
        );

        let (at, up) = (px(Self::x(p)), px(Self::y(speedup)));
        svg.line((at, y0), (at, up), "lf-line lf-thin");
        svg.circle((at, up), 4.5, "lf-on");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "serial",
                "Serial fraction",
                (0.0, (SERIAL.len() - 1) as f64, 1.0),
                self.serial as f64,
                format!("{}%", serial_percent(self.serial)),
            ),
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(Self::MOST), 1.0),
                f64::from(self.cores),
                self.said(),
            ),
            pick(
                "law",
                "The problem",
                &["stays fixed (Amdahl)", "grows with the cores (Gustafson)"],
                usize::from(self.scaled),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("serial") {
            self.serial = stop(value, 0, (SERIAL.len() - 1) as u32) as usize;
        }
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, Self::MOST);
        }
        if let Some(option) = action.picked("law") {
            self.scaled = option == 1;
        }
        match action.hit("cores:") {
            Some("less") => self.cores = (self.cores - 1).max(1),
            Some("more") => self.cores = (self.cores + 1).min(Self::MOST),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let percent = format!("{:.0}%", 100.0 * self.efficiency());
        if self.scaled {
            format!(
                "A run on {} that spends {}% of its time in serial code has a scaled speed-up of {} by Gustafson's law, which is how many times as long one core would need for the same work; the efficiency is {percent}, and there is no limit, because the problem grows with the cores.",
                self.said(),
                serial_percent(self.serial),
                figures(self.speedup())
            )
        } else {
            format!(
                "On {} a program that is {}% serial has a speed-up of {} by Amdahl's law, at an efficiency of {percent}; no number of cores takes it past {}.",
                self.said(),
                serial_percent(self.serial),
                figures(self.speedup()),
                figures(1.0 / self.s())
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "law" => (want == "scaled") == self.scaled,
            "s" => near(100.0 * self.s(), want),
            "cores" => want.parse() == Ok(self.cores),
            "speedup_min" => want
                .parse::<f64>()
                .is_ok_and(|least| self.speedup() >= least),
            _ => false,
        })
    }
}

// A scaling table, with the serial fraction it shows.

/// What the Karp-Flatt fraction does down a scaling table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trend {
    /// The same in every row: a serial part.
    Constant,
    /// Higher with more cores: overhead that grows.
    Rising,
    /// Rising because the time has stopped falling.
    Ceiling,
    /// Under zero: a speed-up above the core count.
    Negative,
    /// None of these.
    Mixed,
}

impl Trend {
    fn key(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Rising => "rising",
            Self::Ceiling => "ceiling",
            Self::Negative => "negative",
            Self::Mixed => "mixed",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Constant => "e is the same in every row: a true serial part.",
            Self::Rising => "e rises with the cores: overhead that grows.",
            Self::Ceiling => "e jumps where the time stops falling.",
            Self::Negative => "e is negative: the speed-up beats the core count.",
            Self::Mixed => "e has no clear trend.",
        }
    }
}

/// One job timed on 1 to 32 cores, with its speed-up, its efficiency and
/// its Karp-Flatt fraction in every row.
#[derive(Clone, Debug)]
pub struct Table {
    /// Which of the four jobs.
    job: usize,
    /// The cost of every core beyond the first, in hundredths of a second.
    cost: u32,
    /// The row whose arithmetic is shown, as an index into
    /// [`Table::CORES`].
    row: usize,
}

impl Table {
    const CORES: [u32; 6] = [1, 2, 4, 8, 16, 32];
    const JOBS: [&'static str; 4] = ["a", "b", "c", "d"];
    const MOST: u32 = 50;
    /// A change in e under half a point is no change.
    const SLACK: f64 = 0.005;

    /// `job` is "a" to "d", `cost` the cost of every added core in
    /// hundredths of a second, and `row` the core count whose arithmetic
    /// is shown.
    pub fn new(spec: &FigureSpec) -> Self {
        let job = spec.text("job", "a");
        let row = spec.whole("row", 8);
        Self {
            job: Self::JOBS.iter().position(|j| *j == job).unwrap_or(0),
            cost: whole(spec, "cost", 0, (0, Self::MOST)),
            row: Self::CORES
                .iter()
                .position(|p| i64::from(*p) == row)
                .filter(|at| *at > 0)
                .unwrap_or(3),
        }
    }

    /// The seconds job `job` takes on `p` cores, by its model. All four
    /// take 100 s on one core.
    ///
    /// - A is 5% serial and otherwise perfect.
    /// - B is 1% serial and pays 0.25 s for every core beyond the first.
    /// - C is perfectly parallel, but each core draws 10 GB/s from a
    ///   memory bus that carries 32 GB/s, so it gains nothing past 3.2
    ///   cores' worth.
    /// - D is 2% serial, and from 4 cores on each core's share of the data
    ///   fits its cache, which makes all the work 30% faster.
    fn model(job: usize, p: f64) -> f64 {
        match job {
            0 => 100.0 * (0.05 + 0.95 / p),
            1 => 100.0 * (0.01 + 0.99 / p) + 0.25 * (p - 1.0),
            2 => 100.0 / p.min(3.2),
            _ => 100.0 * (0.02 + 0.98 / p) * if p >= 4.0 { 0.7 } else { 1.0 },
        }
    }

    /// The seconds on `p` cores, with the cost that was added.
    pub fn time(&self, p: u32) -> f64 {
        let p = f64::from(p);
        Self::model(self.job, p) + f64::from(self.cost) / 100.0 * (p - 1.0)
    }

    pub fn speedup(&self, p: u32) -> f64 {
        self.time(1) / self.time(p)
    }

    /// The Karp-Flatt fraction of the row for `p` cores (p above 1).
    pub fn e(&self, p: u32) -> f64 {
        karp_flatt(self.speedup(p), f64::from(p))
    }

    /// The fraction in every row but the first.
    fn fractions(&self) -> Vec<f64> {
        Self::CORES[1..].iter().map(|p| self.e(*p)).collect()
    }

    /// The core count from which the time no longer falls, when that
    /// covers the last three rows or more.
    fn flat_from(&self) -> Option<u32> {
        let last = self.time(32);
        Self::CORES
            .iter()
            .copied()
            .find(|p| (self.time(*p) - last).abs() <= 0.001 * last)
            .filter(|p| *p <= 8)
    }

    pub fn trend(&self) -> Trend {
        let es = self.fractions();
        let (first, last) = (es[0], es[es.len() - 1]);
        let low = es.iter().copied().fold(f64::INFINITY, f64::min);
        let high = es.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if low < -Self::SLACK {
            Trend::Negative
        } else if high - low <= Self::SLACK {
            Trend::Constant
        } else if last - first > Self::SLACK && es.windows(2).all(|w| w[1] >= w[0] - Self::SLACK) {
            if self.flat_from().is_some() {
                Trend::Ceiling
            } else {
                Trend::Rising
            }
        } else {
            Trend::Mixed
        }
    }

    /// How much e rises for every core added, when it rises in a straight
    /// line.
    fn slope(&self) -> Option<f64> {
        let es = self.fractions();
        let cores = &Self::CORES[1..];
        let rise = |i: usize, j: usize| (es[j] - es[i]) / f64::from(cores[j] - cores[i]);
        let overall = rise(0, es.len() - 1);
        (1..es.len())
            .all(|j| (rise(j - 1, j) - overall).abs() <= 0.1 * overall.abs())
            .then_some(overall)
    }

    /// What the trend means for this job, in a sentence.
    fn advice(&self) -> String {
        match self.trend() {
            Trend::Constant => {
                let es = self.fractions();
                let mean = es.iter().sum::<f64>() / es.len() as f64;
                format!(
                    "Amdahl's law fits with s = {}: the limit is {} times.",
                    points(mean),
                    figures(1.0 / mean)
                )
            }
            Trend::Rising => match self.slope() {
                Some(slope) => format!(
                    "It rises by {} points for every core added: a cost per core.",
                    tidy(100.0 * slope, 2)
                ),
                None => "The rise is not a straight line: more than one cause.".to_owned(),
            },
            Trend::Ceiling => format!(
                "From {} cores on the time stays at {} s: something is full.",
                self.flat_from().unwrap_or(32),
                tidy(self.time(32), 2)
            ),
            Trend::Negative => {
                "Suspect the one-core time: the baseline may be thrashing a cache.".to_owned()
            }
            Trend::Mixed => "Measure again, with more runs for each row.".to_owned(),
        }
    }

    fn name(&self) -> String {
        format!("Job {}", Self::JOBS[self.job].to_uppercase())
    }

    fn added(&self) -> String {
        format!("{:.2} s", f64::from(self.cost) / 100.0)
    }

    /// Whether 32 cores take longer than 16.
    pub fn slower(&self) -> bool {
        self.time(32) > self.time(16)
    }
}

impl Figure for Table {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &if self.cost == 0 {
                format!("{}, timed on 1 to 32 cores", self.name())
            } else {
                format!(
                    "{}, with {} for every core added",
                    self.name(),
                    self.added()
                )
            },
        );
        for (x, head) in [
            (44.0, "cores"),
            (118.0, "time, s"),
            (186.0, "speed-up"),
            (256.0, "efficiency"),
            (318.0, "e"),
        ] {
            svg.text((x, 32.0), "lf-end lf-tiny lf-muted", head);
        }
        svg.text((326.0, 32.0), "lf-tiny lf-muted", "e as a bar");
        for (i, p) in Self::CORES.into_iter().enumerate() {
            let base = 52.0 + 22.0 * i as f64;
            let cells = |s: &mut Svg| {
                let speedup = self.speedup(p);
                s.text((44.0, base), "lf-end lf-small", &p.to_string());
                s.text(
                    (118.0, base),
                    "lf-end lf-small",
                    &format!("{:.2}", self.time(p)),
                );
                s.text((186.0, base), "lf-end lf-small", &format!("{speedup:.2}"));
                s.text(
                    (256.0, base),
                    "lf-end lf-small",
                    &format!("{:.0}%", 100.0 * speedup / f64::from(p)),
                );
                if p > 1 {
                    let e = self.e(p);
                    s.text((318.0, base), "lf-end lf-small", &points(e));
                    // 1.6 units for a point, from −10% to 30%.
                    let wide = px((160.0 * e).clamp(-16.0, 48.0));
                    if wide < 0.0 {
                        s.rect((340.0 + wide, base - 9.0, -wide, 9.0), 0.0, "lf-fill-bad");
                    } else {
                        s.rect((340.0, base - 9.0, wide, 9.0), 0.0, "lf-c3");
                    }
                }
            };
            if p == 1 {
                cells(&mut svg);
            } else {
                svg.hit(
                    &format!("row:{p}"),
                    &format!("{p} cores: show the arithmetic"),
                    |s| {
                        s.rect(
                            (4.0, base - 14.0, 392.0, 19.0),
                            3.0,
                            if i == self.row {
                                "lf-box lf-chosen"
                            } else {
                                "lf-box"
                            },
                        );
                        cells(s);
                    },
                );
            }
        }

        // Where e is zero, over the rows.
        svg.line((340.0, 60.0), (340.0, 168.0), "lf-line lf-thin");

        // The arithmetic of the chosen row.
        let p = Self::CORES[self.row];
        let (took, perfect) = (self.time(p) / self.time(1), 1.0 / f64::from(p));
        svg.text(
            (8.0, 192.0),
            "lf-small",
            &format!(
                "{p} cores: 1/S = {:.2} ÷ {:.0} = {took:.4}, and 1/p = {}",
                self.time(p),
                self.time(1),
                tidy(perfect, 5)
            ),
        );
        svg.text(
            (8.0, 206.0),
            "lf-small",
            &format!(
                "e = ({took:.4} − {}) ÷ (1 − {}) = {}",
                tidy(perfect, 5),
                tidy(perfect, 5),
                points(self.e(p))
            ),
        );
        svg.text((8.0, 227.0), "lf-small lf-bold", self.trend().says());
        svg.text((8.0, 242.0), "lf-small", &self.advice());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "job",
                "Job",
                &["Job A", "Job B", "Job C", "Job D"],
                self.job,
            ),
            slider(
                "cost",
                "Cost of every added core",
                (0.0, f64::from(Self::MOST), 1.0),
                f64::from(self.cost),
                self.added(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("job") {
            self.job = option.min(Self::JOBS.len() - 1);
        }
        if let Some(value) = action.set("cost") {
            self.cost = stop(value, 0, Self::MOST);
        }
        if let Some(row) = action.hit("row:")
            && let Some(at) = Self::CORES
                .iter()
                .position(|p| row.parse() == Ok(*p))
                .filter(|at| *at > 0)
        {
            self.row = at;
        }
    }

    fn readout(&self) -> String {
        format!(
            "{}{} takes {:.0} s on 1 core and {:.2} s on 32, a speed-up of {:.2}; its measured serial fraction e is {} on 2 cores and {} on 32. So {} {}",
            self.name(),
            if self.cost == 0 {
                String::new()
            } else {
                format!(" with {} for every core added", self.added())
            },
            self.time(1),
            self.time(32),
            self.speedup(32),
            points(self.e(2)),
            points(self.e(32)),
            self.trend().says(),
            self.advice()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "job" => want == Self::JOBS[self.job],
            "trend" => want == self.trend().key(),
            "slower" => (want == "1") == self.slower(),
            "cost" => want.parse() == Ok(self.cost),
            "row" => want.parse() == Ok(Self::CORES[self.row]),
            _ => false,
        })
    }
}

// Throughput with contention and coherency.

/// The smallest round number that is `value` or more, to end an axis on.
fn roof(value: f64) -> f64 {
    let power = 10f64.powf(value.max(1e-9).log10().floor());
    [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .into_iter()
        .map(|m| m * power)
        .find(|round| *round >= value)
        .unwrap_or(10.0 * power)
}

/// A system of some nodes by the universal scalability law.
#[derive(Clone, Debug)]
pub struct Usl {
    /// Contention, in percent.
    alpha: u32,
    /// Coherency, in hundredths of a percent.
    beta: u32,
    nodes: u32,
}

impl Usl {
    const MOST: u32 = 128;
    const ALPHA: u32 = 20;
    const BETA: u32 = 100;
    /// The plot: its left and right edges, its top and its bottom.
    const PLOT: (f64, f64, f64, f64) = (44.0, 388.0, 82.0, 262.0);

    /// `alpha` and `beta` are in percent (`beta` to two decimals), and
    /// `nodes` is where the point starts.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            alpha: whole(spec, "alpha", 5, (0, Self::ALPHA)),
            beta: stop(spec.number("beta", 0.02) * 100.0, 0, Self::BETA),
            nodes: whole(spec, "nodes", 32, (1, Self::MOST)),
        }
    }

    fn a(&self) -> f64 {
        f64::from(self.alpha) / 100.0
    }

    fn b(&self) -> f64 {
        f64::from(self.beta) / 10_000.0
    }

    fn beta_percent(&self) -> String {
        format!("{:.2}", f64::from(self.beta) / 100.0)
    }

    /// The throughput of `n` nodes, relative to one.
    pub fn capacity(&self, n: f64) -> f64 {
        usl(self.a(), self.b(), n)
    }

    /// Where the curve peaks, as a real number.
    pub fn peak(&self) -> Option<f64> {
        usl_peak(self.a(), self.b())
    }

    /// The whole number of nodes with the highest throughput.
    pub fn best(&self) -> Option<u32> {
        let low = (self.peak()?.floor() as u32).max(1);
        let (here, next) = (
            self.capacity(f64::from(low)),
            self.capacity(f64::from(low + 1)),
        );
        Some(if next > here { low + 1 } else { low })
    }

    /// The smaller node count that gives the throughput of the nodes now,
    /// once they are past the peak: N*² ÷ N.
    pub fn twin(&self) -> Option<f64> {
        let peak = self.peak()?;
        (f64::from(self.nodes) > peak).then(|| peak * peak / f64::from(self.nodes))
    }

    fn said(&self) -> String {
        counted(self.nodes as usize, "node", "nodes")
    }

    /// Where the nodes stand against the peak, in a sentence.
    fn verdict(&self) -> String {
        let Some(best) = self.best() else {
            return if self.alpha == 0 {
                "No losses: every node counts in full.".to_owned()
            } else {
                format!(
                    "No peak: with β = 0 this is Amdahl's law, limit {}.",
                    figures(1.0 / self.a())
                )
            };
        };
        let top = figures(self.capacity(f64::from(best)));
        if self.nodes < best {
            format!("Peak: {top} times, at {best} nodes. More nodes still help.")
        } else if self.nodes == best {
            "This is the peak. One node more and the throughput falls.".to_owned()
        } else if self.capacity(f64::from(self.nodes)) < 1.0 {
            format!("Past the peak ({top} at {best}): slower than one node alone.")
        } else {
            let same = tidy(self.twin().unwrap_or(1.0), 1);
            format!(
                "Past the peak ({top} at {best}): {} the same.",
                if same == "1" {
                    "1 node gives".to_owned()
                } else {
                    format!("{same} nodes give")
                }
            )
        }
    }

    /// The top of the throughput axis.
    fn top(&self) -> f64 {
        let most = (1..=Self::MOST)
            .map(|n| self.capacity(f64::from(n)))
            .fold(1.0, f64::max);
        roof(most * 1.05)
    }

    fn x(n: f64) -> f64 {
        let (left, right, ..) = Self::PLOT;
        left + n / f64::from(Self::MOST) * (right - left)
    }

    fn y(&self, capacity: f64) -> f64 {
        let (.., top, bottom) = Self::PLOT;
        bottom - (capacity / self.top()).clamp(0.0, 1.0) * (bottom - top)
    }

    /// A curve that only rises, drawn up to where it leaves the plot.
    fn rising(&self, of: impl Fn(f64) -> f64) -> String {
        let top = self.top();
        let mut points = Vec::new();
        for n in 1..=Self::MOST {
            let (n, value) = (f64::from(n), of(f64::from(n)));
            if value > top {
                // Where it crosses the top, between the last node and
                // this one.
                let before = of(n - 1.0);
                let part = (top - before) / (value - before);
                points.push((Self::x(n - 1.0 + part), self.y(top)));
                break;
            }
            points.push((Self::x(n), self.y(value)));
        }
        curve(points.into_iter())
    }
}

impl Figure for Usl {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = f64::from(self.nodes);
        let here = self.capacity(n);
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &format!(
                "{}: throughput C = {} (one node is 1)",
                self.said(),
                figures(here)
            ),
        );
        svg.text((8.0, 27.0), "lf-small", &self.verdict());

        step_box(
            &mut svg,
            "nodes:less",
            "One node fewer",
            "− 1 node",
            (8.0, 36.0),
        );
        step_box(
            &mut svg,
            "nodes:more",
            "One node more",
            "+ 1 node",
            (80.0, 36.0),
        );
        for (row, (class, name)) in [
            ("lf-line lf-thin lf-dash", "ideal: C = N"),
            ("lf-line lf-thin", "contention only (β = 0)"),
            ("lf-accent-line", "contention and coherency"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = 39.0 + 12.0 * row as f64;
            svg.line((160.0, at), (180.0, at), class);
            svg.text((185.0, at + 3.5), "lf-tiny", name);
        }

        let (x0, x1, y1, y0) = Self::PLOT;
        let top = self.top();
        for (share, label) in [
            (0.0, "0".to_owned()),
            (0.5, tidy(top / 2.0, 2)),
            (1.0, tidy(top, 1)),
        ] {
            let at = px(y0 - share * (y0 - y1));
            svg.line((x0, at), (x1, at), "lf-rule");
            svg.text((38.0, at + 3.5), "lf-end lf-tiny lf-muted", &label);
        }
        svg.text((8.0, 70.0), "lf-tiny lf-muted", "throughput");
        for nodes in [1u32, 32, 64, 96, 128] {
            svg.text(
                (px(Self::x(f64::from(nodes))), 274.0),
                "lf-mid lf-tiny lf-muted",
                &nodes.to_string(),
            );
        }
        svg.text((216.0, 286.0), "lf-mid lf-tiny lf-muted", "nodes");

        svg.path(&self.rising(|n| n), "lf-none lf-line lf-thin lf-dash");
        svg.path(
            &self.rising(|n| usl(self.a(), 0.0, n)),
            "lf-none lf-line lf-thin",
        );
        svg.path(
            &curve((1..=Self::MOST).map(|n| {
                let n = f64::from(n);
                (Self::x(n), self.y(self.capacity(n)))
            })),
            "lf-none lf-accent-line",
        );
        // Where the peak's name is, across the plot, when it has one.
        let mut named = None;
        if let (Some(peak), Some(best)) = (self.peak(), self.best()) {
            let (at, up) = (px(Self::x(peak)), px(self.y(self.capacity(peak))));
            svg.line((at, y0), (at, up), "lf-accent-line lf-thin lf-dash");
            // Its name stands at the foot of that line, under the curve,
            // on the side away from the point when there is room.
            let name = format!("peak: {best} nodes");
            let wide = 5.2 * name.chars().count() as f64;
            if self.nodes > best && at >= 140.0 {
                svg.text((at - 4.0, y0 - 4.0), "lf-end lf-tiny lf-accent", &name);
                named = Some((at - 4.0 - wide, at - 4.0));
            } else {
                svg.text((at + 4.0, y0 - 4.0), "lf-tiny lf-accent", &name);
                named = Some((at + 4.0, at + 4.0 + wide));
            }
        }
        let (at, up) = (px(Self::x(n)), px(self.y(here)));
        if let Some(twin) = self.twin().filter(|twin| *twin >= 1.0) {
            let from = px(Self::x(twin));
            svg.line((from, up), (at, up), "lf-line lf-thin lf-dash");
            svg.circle((from, up), 3.0, "lf-dot");
        }
        // The point's line to the axis stops short of the peak's name.
        let foot = match named {
            Some((from, to)) if at > from - 2.0 && at < to + 2.0 => (y0 - 14.0).max(up),
            _ => y0,
        };
        svg.line((at, foot), (at, up), "lf-line lf-thin");
        svg.circle((at, up), 4.5, "lf-on");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "alpha",
                "Contention α",
                (0.0, f64::from(Self::ALPHA), 1.0),
                f64::from(self.alpha),
                format!("{}%", self.alpha),
            ),
            slider(
                "beta",
                "Coherency β",
                (0.0, f64::from(Self::BETA), 1.0),
                f64::from(self.beta),
                format!("{}%", self.beta_percent()),
            ),
            slider(
                "nodes",
                "Nodes",
                (1.0, f64::from(Self::MOST), 1.0),
                f64::from(self.nodes),
                self.said(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("alpha") {
            self.alpha = stop(value, 0, Self::ALPHA);
        }
        if let Some(value) = action.set("beta") {
            self.beta = stop(value, 0, Self::BETA);
        }
        if let Some(value) = action.set("nodes") {
            self.nodes = stop(value, 1, Self::MOST);
        }
        match action.hit("nodes:") {
            Some("less") => self.nodes = (self.nodes - 1).max(1),
            Some("more") => self.nodes = (self.nodes + 1).min(Self::MOST),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "With a contention of {}% and a coherency of {}%, {} {} {} times the throughput of one node. {}",
            self.alpha,
            self.beta_percent(),
            self.said(),
            if self.nodes == 1 { "gives" } else { "give" },
            figures(self.capacity(f64::from(self.nodes))),
            self.verdict()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "alpha" => want.parse() == Ok(self.alpha),
            "beta" => near(f64::from(self.beta) / 100.0, want),
            "nodes" => want.parse() == Ok(self.nodes),
            "peak" => self.best().is_some_and(|best| want.parse() == Ok(best)),
            // Fewer nodes, named by the goal, that do better than these.
            "below" => want.parse::<u32>().is_ok_and(|fewer| {
                fewer < self.nodes
                    && self.capacity(f64::from(self.nodes)) < self.capacity(f64::from(fewer))
            }),
            _ => false,
        })
    }
}

// A run's time and its bill.

/// What a deadline asks of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// The fewest cores that meet it.
    Cores(u32),
    /// No number of cores meets it: the serial part alone takes longer.
    Never,
}

/// A job by Amdahl's law on some cores: how long it runs and what it is
/// billed, with a deadline to meet.
#[derive(Clone, Debug)]
pub struct Cost {
    /// The hours the job takes on one core.
    hours: u32,
    /// Which stop of [`SERIAL`] its serial fraction is.
    serial: usize,
    cores: u32,
    /// Which of [`Cost::DEADLINES`] holds.
    deadline: usize,
}

impl Cost {
    const MOST: u32 = 128;
    /// The one-core time goes from 4 to 100 hours, in steps of 4.
    const STEP: u32 = 4;
    /// The deadlines to pick from, in hours; 0 is none.
    const DEADLINES: [u32; 4] = [0, 4, 2, 1];
    /// The two plots: where each starts across, their width, their top
    /// and their bottom.
    const PLOTS: (f64, f64, f64, f64, f64) = (40.0, 240.0, 150.0, 68.0, 218.0);

    /// `t1` is the hours on one core, `s` the serial fraction in percent,
    /// `cores` the cores and `deadline` the deadline in hours (0 for
    /// none).
    pub fn new(spec: &FigureSpec) -> Self {
        let deadline = spec.whole("deadline", 0);
        Self {
            hours: whole(spec, "t1", 48, (Self::STEP, 100)) / Self::STEP * Self::STEP,
            serial: serial_stop(spec.number("s", 2.0)),
            cores: whole(spec, "cores", 8, (1, Self::MOST)),
            deadline: Self::DEADLINES
                .iter()
                .position(|d| i64::from(*d) == deadline)
                .unwrap_or(0),
        }
    }

    fn s(&self) -> f64 {
        serial(self.serial)
    }

    fn t1(&self) -> f64 {
        f64::from(self.hours)
    }

    /// The hours the job runs on `p` cores.
    pub fn time_on(&self, p: u32) -> f64 {
        self.t1() * (self.s() + (1.0 - self.s()) / f64::from(p))
    }

    /// The hours it runs on the cores chosen.
    pub fn time(&self) -> f64 {
        self.time_on(self.cores)
    }

    /// The core-hours it is billed.
    pub fn bill(&self) -> f64 {
        f64::from(self.cores) * self.time()
    }

    /// The core-hours in which a core was held and had nothing to do.
    pub fn idle(&self) -> f64 {
        self.bill() - self.t1()
    }

    /// The deadline in hours, when there is one.
    fn limit(&self) -> Option<f64> {
        Some(Self::DEADLINES[self.deadline])
            .filter(|d| *d > 0)
            .map(f64::from)
    }

    fn meets(&self, p: u32, limit: f64) -> bool {
        self.time_on(p) <= limit * (1.0 + 1e-9)
    }

    /// What the deadline asks, when there is one.
    pub fn need(&self) -> Option<Need> {
        let limit = self.limit()?;
        let floor = self.s() * self.t1();
        if limit <= floor * (1.0 + 1e-9) {
            return Some(Need::Never);
        }
        let mut p = ((1.0 - self.s()) * self.t1() / (limit - floor))
            .ceil()
            .clamp(1.0, 1e9) as u32;
        // The division can land a hair to either side of a whole number.
        while p > 1 && self.meets(p - 1, limit) {
            p -= 1;
        }
        while !self.meets(p, limit) {
            p += 1;
        }
        Some(Need::Cores(p))
    }

    /// Whether the deadline is met.
    pub fn met(&self) -> bool {
        self.limit()
            .is_some_and(|limit| self.meets(self.cores, limit))
    }

    /// Whether the deadline is met with the fewest core-hours.
    pub fn cheapest(&self) -> bool {
        self.need() == Some(Need::Cores(self.cores))
    }

    fn said(&self) -> String {
        counted(self.cores as usize, "core", "cores")
    }

    /// How the run stands against the deadline, in a sentence.
    fn verdict(&self) -> String {
        let Some(limit) = self.limit() else {
            return if self.cores == 1 {
                "No deadline. On one core nothing is held idle.".to_owned()
            } else {
                format!(
                    "No deadline. This costs {} times the one-core run.",
                    figures(self.bill() / self.t1())
                )
            };
        };
        let limit = format!("Deadline {limit:.0} h");
        match self.need() {
            Some(Need::Never) | None => format!(
                "{limit}: out of reach. The serial part alone is {} h.",
                figures(self.s() * self.t1())
            ),
            Some(Need::Cores(need)) if need == self.cores => {
                format!("{limit}: met, with the fewest core-hours.")
            }
            Some(Need::Cores(need)) if need < self.cores => format!(
                "{limit}: met. {} would do, for {} core-hours.",
                counted(need as usize, "core", "cores"),
                figures(f64::from(need) * self.time_on(need))
            ),
            Some(Need::Cores(need)) => format!(
                "{limit}: missed. It needs {} {}.",
                grouped(u128::from(need)),
                if need == 1 { "core" } else { "cores" }
            ),
        }
    }

    /// Where `p` cores are across a plot that starts at `left`.
    fn x(left: f64, p: f64) -> f64 {
        left + p.log2().clamp(0.0, 7.0) / 7.0 * Self::PLOTS.2
    }

    /// Where a time is on the left plot: the one-core time at the top,
    /// halving on the way down.
    fn down(&self, hours: f64) -> f64 {
        let (.., top, bottom) = Self::PLOTS;
        top + (self.t1() / hours).log2().clamp(0.0, 7.0) / 7.0 * (bottom - top)
    }

    /// Where a bill is on the right plot: the one-core bill at the bottom,
    /// doubling on the way up.
    fn up(&self, bill: f64) -> f64 {
        let (.., top, bottom) = Self::PLOTS;
        bottom - (bill / self.t1()).log2().clamp(0.0, 7.0) / 7.0 * (bottom - top)
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 278)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (t1, s) = (self.t1(), self.s());
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} hours, {} core-hours",
                self.said(),
                figures(self.time()),
                figures(self.bill())
            ),
        );
        svg.text(
            (8.0, 27.0),
            match self.limit() {
                None => "lf-small",
                Some(_) if self.met() => "lf-small lf-good",
                Some(_) => "lf-small lf-bad",
            },
            &self.verdict(),
        );

        // What each plot shows and what its lines are, above it.
        let (left, right, wide, top, bottom) = Self::PLOTS;
        svg.text(
            (left, 44.0),
            "lf-tiny",
            &match self.limit() {
                Some(limit) => format!("run time, hours; dashed: deadline {limit:.0} h"),
                None => "run time, hours".to_owned(),
            },
        );
        let floor = s * t1;
        svg.text(
            (left, 56.0),
            "lf-tiny",
            &if floor * 128.0 >= t1 {
                format!("flat solid line: serial part, {} h", figures(floor))
            } else {
                format!("serial part: {} h, under this plot", figures(floor))
            },
        );
        svg.text((right, 44.0), "lf-tiny", "the bill, core-hours");
        svg.text((right, 56.0), "lf-tiny", "thin line: no idle core");
        for k in [0u32, 2, 4, 6] {
            let factor = f64::from(1u32 << k);
            let (falls, rises) = (px(self.down(t1 / factor)), px(self.up(t1 * factor)));
            svg.line((left, falls), (left + wide, falls), "lf-rule");
            svg.text(
                (left - 4.0, falls + 3.5),
                "lf-end lf-tiny lf-muted",
                &figures(t1 / factor),
            );
            svg.line((right, rises), (right + wide, rises), "lf-rule");
            svg.text(
                (right - 4.0, rises + 3.5),
                "lf-end lf-tiny lf-muted",
                &figures(t1 * factor),
            );
        }
        for start in [left, right] {
            for p in [1u32, 4, 16, 64, 128] {
                svg.text(
                    (px(Self::x(start, f64::from(p))), bottom + 12.0),
                    "lf-mid lf-tiny lf-muted",
                    &p.to_string(),
                );
            }
        }
        svg.text(
            (115.0, bottom + 24.0),
            "lf-mid lf-tiny lf-muted",
            "cores (thin diagonal: perfect scaling)",
        );
        svg.text((315.0, bottom + 24.0), "lf-mid lf-tiny lf-muted", "cores");

        // The run time: perfect scaling, the serial part it cannot go
        // under, the deadline and the curve.
        svg.line((left, top), (left + wide, bottom), "lf-line lf-thin");
        if floor * 128.0 >= t1 {
            let at = px(self.down(floor));
            svg.line((left, at), (left + wide, at), "lf-bad-line lf-thin");
        }
        if let Some(limit) = self.limit().filter(|d| *d <= t1 && *d * 128.0 >= t1) {
            let at = px(self.down(limit));
            svg.line((left, at), (left + wide, at), "lf-line lf-dash");
        }
        let cores = |k: u32| 2f64.powf(f64::from(k) / 10.0);
        svg.path(
            &curve((0..=70).map(|k| {
                let p = cores(k);
                (Self::x(left, p), self.down(t1 * (s + (1.0 - s) / p)))
            })),
            "lf-none lf-accent-line",
        );
        // The bill: flat if no core were ever idle, and the line it is.
        svg.line((right, bottom), (right + wide, bottom), "lf-line lf-thin");
        svg.path(
            &curve((0..=70).map(|k| {
                let p = cores(k);
                (Self::x(right, p), self.up(t1 * (1.0 - s + s * p)))
            })),
            "lf-none lf-accent-line",
        );
        let p = f64::from(self.cores);
        for (at, up) in [
            (px(Self::x(left, p)), px(self.down(self.time()))),
            (px(Self::x(right, p)), px(self.up(self.bill()))),
        ] {
            svg.line((at, bottom), (at, up), "lf-line lf-thin");
            svg.circle((at, up), 4.5, "lf-on");
        }

        step_box(
            &mut svg,
            "cores:less",
            "One core fewer",
            "− 1 core",
            (40.0, 252.0),
        );
        step_box(
            &mut svg,
            "cores:more",
            "One core more",
            "+ 1 core",
            (112.0, 252.0),
        );
        // Whole percentages that add up to 100.
        let share = (100.0 * t1 / self.bill()).round();
        svg.text(
            (200.0, 260.0),
            "lf-small",
            &format!("Work: {} core-hours ({share:.0}%)", figures(t1)),
        );
        svg.text(
            (200.0, 273.0),
            "lf-small",
            &format!(
                "Held idle: {} core-hours ({:.0}%)",
                figures(self.idle().max(0.0)),
                100.0 - share
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "t1",
                "Time on one core",
                (f64::from(Self::STEP), 100.0, f64::from(Self::STEP)),
                f64::from(self.hours),
                format!("{} hours", self.hours),
            ),
            slider(
                "serial",
                "Serial fraction",
                (0.0, (SERIAL.len() - 1) as f64, 1.0),
                self.serial as f64,
                format!("{}%", serial_percent(self.serial)),
            ),
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(Self::MOST), 1.0),
                f64::from(self.cores),
                self.said(),
            ),
            pick(
                "deadline",
                "Deadline",
                &["none", "4 hours", "2 hours", "1 hour"],
                self.deadline,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("t1") {
            self.hours = stop(value / f64::from(Self::STEP), 1, 100 / Self::STEP) * Self::STEP;
        }
        if let Some(value) = action.set("serial") {
            self.serial = stop(value, 0, (SERIAL.len() - 1) as u32) as usize;
        }
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, Self::MOST);
        }
        if let Some(option) = action.picked("deadline") {
            self.deadline = option.min(Self::DEADLINES.len() - 1);
        }
        match action.hit("cores:") {
            Some("less") => self.cores = (self.cores - 1).max(1),
            Some("more") => self.cores = (self.cores + 1).min(Self::MOST),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "A job that takes {} hours on one core and is {}% serial runs for {} hours on {} and is billed {} core-hours, of which {} were held idle. {}",
            self.hours,
            serial_percent(self.serial),
            figures(self.time()),
            self.said(),
            figures(self.bill()),
            figures(self.idle().max(0.0)),
            self.verdict()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "t1" => want.parse() == Ok(self.hours),
            "s" => near(100.0 * self.s(), want),
            "cores" => want.parse() == Ok(self.cores),
            "deadline" => want.parse() == Ok(Self::DEADLINES[self.deadline]),
            "met" => (want == "1") == self.met(),
            "cheapest" => (want == "1") == self.cheapest(),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.scaling.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for, with its tolerance.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// Whether the answer the lesson gives for `key` is `truth`, as far as
    /// its tolerance (or, for an exact one, the arithmetic) can tell.
    fn answers(lesson: &Lesson, key: &str, truth: f64) {
        let (value, tolerance) = asked(lesson, key);
        assert!(
            (value - truth).abs() <= (tolerance / 2.0).max(1e-9),
            "{key}: the lesson says {value}, the model {truth}"
        );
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
            } else if class.contains("lf-small") {
                6.0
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
        assert!(
            !drawn.contains("NaN") && !drawn.contains("inf"),
            "{}",
            figure.readout()
        );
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
        // Every shape starts inside the frame too.
        for (name, most) in [
            (" x=\"", width),
            (" x1=\"", width),
            (" x2=\"", width),
            (" cx=\"", width),
            (" y=\"", height),
            (" y1=\"", height),
            (" y2=\"", height),
            (" cy=\"", height),
            (" width=\"", width),
            (" height=\"", height),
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
        // And so does every point of every curve.
        for path in drawn.split(" d=\"").skip(1) {
            let path = &path[..path.find('"').expect("a closing quote")];
            for point in path.split(['M', 'L']).filter(|p| !p.trim().is_empty()) {
                let (x, y) = point.trim().split_once(' ').expect("two numbers");
                let (x, y): (f64, f64) = (x.parse().expect("x"), y.parse().expect("y"));
                assert!(
                    (0.0..=f64::from(width)).contains(&x) && (0.0..=f64::from(height)).contains(&y),
                    "a curve leaves the frame at {x} {y}: {}",
                    figure.readout()
                );
            }
        }
        let readout = figure.readout();
        assert!(
            readout.ends_with('.') && !readout.contains("NaN") && !readout.contains("inf"),
            "{readout}"
        );
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        // The laws: every serial fraction, a spread of core counts that
        // puts the point in every part of the plot, both laws.
        for serial in 0..SERIAL.len() {
            for cores in [1, 2, 3, 5, 8, 13, 21, 33, 51, 64, 90, 127, 128] {
                for scaled in [0, 1] {
                    let mut law = Law::new(&fig("law-amdahl"));
                    law.act(&set("serial", serial as f64));
                    law.act(&set("cores", f64::from(cores)));
                    law.act(&choose("law", scaled));
                    sound(&law);
                }
            }
        }
        // The table: every job, cost and row.
        for job in 0..4 {
            for cost in 0..=Table::MOST {
                for row in [2, 4, 8, 16, 32] {
                    let mut table = Table::new(&fig("law-karp"));
                    table.act(&choose("job", job));
                    table.act(&set("cost", f64::from(cost)));
                    table.act(&hit(&format!("row:{row}")));
                    sound(&table);
                }
            }
        }
        // The scalability law: a spread of contentions, every coherency,
        // at node counts on both sides of any peak.
        for alpha in [0, 1, 4, 5, 11, 20] {
            for beta in 0..=Usl::BETA {
                for nodes in [1, 2, 9, 16, 40, 64, 128] {
                    let mut system = Usl::new(&fig("law-usl"));
                    system.act(&set("alpha", f64::from(alpha)));
                    system.act(&set("beta", f64::from(beta)));
                    system.act(&set("nodes", f64::from(nodes)));
                    sound(&system);
                }
            }
        }
        // The bill: a spread of one-core times, every serial fraction, a
        // spread of core counts, every deadline.
        for hours in [4, 8, 24, 48, 76, 100] {
            for serial in 0..SERIAL.len() {
                for cores in [1, 2, 7, 46, 128] {
                    for deadline in 0..Cost::DEADLINES.len() {
                        let mut cost = Cost::new(&fig("law-cost"));
                        cost.act(&set("t1", f64::from(hours)));
                        cost.act(&set("serial", serial as f64));
                        cost.act(&set("cores", f64::from(cores)));
                        cost.act(&choose("deadline", deadline));
                        sound(&cost);
                    }
                }
            }
        }
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = scaling();
        assert_eq!(lesson.id, "performance.scaling");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let keys: Vec<&str> = lesson
            .questions()
            .map(|q| q.id.trim_start_matches("performance.scaling."))
            .collect();
        assert_eq!(
            keys,
            [
                "s16", "twenty", "pipeline", "scaled", "karp", "turn", "peak", "peak16", "hours",
                "deadline"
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
        assert_eq!((numbers, goals), (5, 4));
        assert!(lesson.questions().all(|q| !q.explain.is_empty()));

        // Never more than two texts running, and a figure is followed by
        // a question.
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut running = 0;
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
        assert!(body.contains("Next: the lab"));

        // Four figures, all under this lesson's prefix, and each goal is
        // out of reach where its figure starts.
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
            ["law-amdahl", "law-cost", "law-karp", "law-usl"]
        );
        assert!(figure(&fig("law-nothing")).is_none());
        assert!(figure(&fig("meas-runs")).is_none());
        for key in ["twenty", "turn", "peak16", "deadline"] {
            let (start, want) = goal(&lesson, key);
            assert!(!start.reached(&want), "{key} holds at the start");
        }

        // No em dashes, no combining marks, no escape left in a raw
        // string.
        let words = words(&lesson);
        assert!(!words.contains('\u{2014}'));
        assert!(!words.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        assert!(!words.contains("\\\""));
    }

    /// The fewest cores that give a program with serial fraction `s` a
    /// speed-up of `want` by Amdahl's law.
    fn fewest(s: f64, want: f64) -> u32 {
        (1..100_000)
            .find(|p| amdahl(s, f64::from(*p)) >= want - 1e-9)
            .expect("the speed-up is under the limit")
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let lesson = scaling();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");

        // The derivation's example: 10% serial on 8 cores.
        assert_eq!(format!("{:.4}", 0.1 + 0.9 / 8.0), "0.2125");
        assert_eq!(format!("{:.2}", amdahl(0.1, 8.0)), "4.71");
        has("0.1 + 0.9/8 = 0.2125, so S = 4.71");
        let efficiency = amdahl(0.1, 8.0) / 8.0;
        assert!((efficiency - 1.0 / (1.0 + 0.1 * 7.0)).abs() < 1e-12);
        assert_eq!(format!("{:.0}", 100.0 * efficiency), "59");
        assert_eq!(format!("{:.0}", 100.0 * (1.0 - efficiency)), "41");
        has("E = 1 ÷ (1 + 0.1 × 7) = 59%. The other 41%");

        // 5% serial on 16 cores.
        let s16 = amdahl(0.05, 16.0);
        answers(&lesson, "s16", s16);
        assert_eq!(format!("{:.6}", 0.05 + 0.95 / 16.0), "0.109375");
        assert_eq!(format!("{s16:.2}"), "9.14");
        assert_eq!(format!("{:.1}", 16.0 * 0.95), "15.2");
        assert_eq!(format!("{:.0}", 100.0 * s16 / 16.0), "57");
        assert_eq!(format!("{:.0}", 100.0 * s16 / 20.0), "46");
        let serial_share = 0.05 * s16;
        assert!(serial_share > 0.45 && serial_share < 0.5, "{serial_share}");
        has("9.14 ÷ 16 = 57%");
        has("deliver 46% of all");

        // 2% serial: the cores a speed-up takes.
        assert_eq!(fewest(0.02, 20.0), 33);
        assert_eq!(format!("{:.1}", 0.98 / 0.03), "32.7");
        assert_eq!(format!("{:.1}", amdahl(0.02, 32.0)), "19.8");
        assert_eq!(format!("{:.1}", amdahl(0.02, 33.0)), "20.1");
        assert_eq!(format!("{:.0}", 100.0 * amdahl(0.02, 33.0) / 33.0), "61");
        assert_eq!(fewest(0.02, 40.0), 196);
        assert_eq!(fewest(0.02, 49.0), 2401);
        for (want, cores) in [(40.0, 196.0), (49.0, 2401.0)] {
            let solved: f64 = (1.0 - 0.02) / (1.0 / want - 0.02);
            assert!((solved - cores).abs() < 1e-6);
        }
        has("32 cores give 19.8 and 33 give 20.1, at an efficiency of 61%");
        has("40 takes 196. 49 takes 2 401.");
        // Half the cores are wasted at 1 + 1/s of them.
        assert!((amdahl(0.02, 51.0) - 25.5).abs() < 1e-9);
        assert!((amdahl(0.02, 51.0) / 51.0 - 0.5).abs() < 1e-9);
        has("Here that is 51 cores, and they give 25.5.");

        // The training step.
        let step = |gpus: f64, prepare: f64| prepare + 80.0 / gpus;
        assert_eq!(step(8.0, 20.0), 30.0);
        assert_eq!(step(16.0, 20.0), 25.0);
        assert_eq!(step(32.0, 20.0), 22.5);
        assert_eq!(step(8.0, 10.0), 20.0);
        let Answer::Choice { options, correct } = &question(&lesson, "pipeline").answer else {
            panic!("pipeline is not a choice");
        };
        assert!(options[*correct].contains("twice as fast"));
        assert_eq!(*correct, 2);
        assert_eq!(1.0 / 0.2, 5.0);
        // Under half efficiency, the serial part is the larger part.
        for p in 2..200 {
            for s in SERIAL.map(|tenths| f64::from(tenths) / 1000.0) {
                let p = f64::from(p);
                if amdahl(s, p) / p < 0.5 {
                    assert!(s > (1.0 - s) / p);
                }
            }
        }
        let eight = amdahl(0.2, 8.0);
        assert_eq!(format!("{eight:.1}"), "3.3");
        assert_eq!(format!("{:.0}", 100.0 * eight / 8.0), "42");
        has("at an efficiency of 42%, are billed as eight and work as 3.3");

        // Gustafson.
        let scaled = gustafson(0.05, 64.0);
        answers(&lesson, "scaled", scaled);
        assert!((scaled - (0.05 + 0.95 * 64.0)).abs() < 1e-12);
        assert_eq!(format!("{scaled:.2}"), "60.85");
        assert_eq!(format!("{:.1}", amdahl(0.05, 64.0)), "15.4");
        let seen_from_one = 0.05 / scaled;
        assert_eq!(format!("{:.3}", 100.0 * seen_from_one), "0.082");
        assert!((amdahl(seen_from_one, 64.0) - scaled).abs() < 1e-9);
        assert_eq!(format!("{:.0}", amdahl(0.01, 1024.0)), "91");
        has("with even 1% serial allows 91");

        // Karp and Flatt.
        let e = karp_flatt(100.0 / 20.0, 8.0);
        answers(&lesson, "karp", 100.0 * e);
        assert!((e - 0.075 / 0.875).abs() < 1e-12);
        assert_eq!(format!("{e:.4}"), "0.0857");
        assert_eq!(format!("{:.1}", 0.0857 + (1.0 - 0.0857) / 8.0), "0.2");
        assert_eq!(1.0 - 5.0 / 8.0, 0.375);
        assert_eq!(100.0 / 8.0 + 7.5, 20.0);
        // It is Amdahl's law solved for s, whatever s and p are.
        for p in [2.0, 8.0, 64.0] {
            for s in [0.0, 0.05, 0.3, 1.0] {
                assert!((karp_flatt(amdahl(s, p), p) - s).abs() < 1e-12);
            }
        }

        // The table of job A, with and without a cost per core.
        let plain = Table::new(&fig("law-karp"));
        let mut costly = plain.clone();
        costly.act(&set("cost", 19.0));
        assert_eq!(
            [16, 32].map(|p| format!("{:.2}", costly.time(p))),
            ["13.79", "13.86"]
        );
        assert_eq!(
            costly
                .fractions()
                .iter()
                .map(|e| points(*e))
                .collect::<Vec<_>>(),
            ["5.4%", "5.8%", "6.5%", "8.0%", "11.1%"]
        );
        has("5.4%, 5.8%, 6.5%, 8.0%, 11.1%");
        has("13.79 s on 16 cores and 13.86 s on 32");
        // The speed-up still rises to the 16-core row.
        assert!(costly.speedup(16) > costly.speedup(8) && costly.speedup(32) < costly.speedup(16));
        // A 1% error in a time, at 2 cores and at 32.
        let off = |p: u32| {
            let slow = plain.time(1) / (1.01 * plain.time(p));
            karp_flatt(slow, f64::from(p)) - plain.e(p)
        };
        assert_eq!(plain.time(2), 52.5);
        assert_eq!(format!("{:.2}", 100.0 * (plain.e(2) + off(2))), "6.05");
        assert_eq!(format!("{:.2}", 100.0 * off(32)), "0.08");
        let other = |job: usize| {
            let mut table = plain.clone();
            table.act(&choose("job", job));
            table
        };
        assert_eq!(
            [points(other(1).e(2)), points(other(1).e(32))],
            ["1.5%", "9.0%"]
        );
        assert_eq!(format!("{:.2}", other(2).time(32)), "31.25");
        has("Job B's e climbs from 1.5% to 9.0%");

        // The scalability law.
        let peak = usl_peak(0.04, 0.0006).expect("it has a peak");
        answers(&lesson, "peak", peak);
        assert!((peak * peak - 1600.0).abs() < 1e-9);
        assert_eq!(
            format!("{:.3}", 1.0 + 0.04 * 39.0 + 0.0006 * 40.0 * 39.0),
            "3.496"
        );
        let most = usl(0.04, 0.0006, 40.0);
        assert_eq!(format!("{most:.1}"), "11.4");
        assert!(most < 0.5 * (1.0 / 0.04) && (1.0_f64 / 0.04 - 25.0).abs() < 1e-12);
        assert_eq!(format!("{:.2}", 100.0 * 0.95 / 256.0), "0.37");
        assert_eq!(format!("{:.2}", usl(0.05, 0.0037, 16.0)), "6.07");
        assert_eq!(format!("{:.2}", usl(0.05, 0.0037, 64.0)), "3.36");
        has("it delivers 6.07 times one node");
        has("The throughput is 3.36");

        // Core-hours.
        let job = |hours: u32, s: f64, cores: u32| {
            let mut cost = Cost::new(&fig("law-cost").set("t1", hours).set("s", s));
            cost.act(&set("cores", f64::from(cores)));
            cost
        };
        let (few, many) = (job(100, 4.0, 16), job(100, 4.0, 64));
        answers(&lesson, "hours", many.bill());
        assert!((few.time() - 10.0).abs() < 1e-9 && (few.bill() - 160.0).abs() < 1e-9);
        assert!((many.time() - 5.5).abs() < 1e-9);
        assert!((many.bill() - 100.0 * (1.0 - 0.04 + 0.04 * 64.0)).abs() < 1e-9);
        assert_eq!(format!("{:.1}", few.time() - many.time()), "4.5");
        assert_eq!(format!("{:.0}", many.bill() - few.bill()), "192");
        assert_eq!(
            format!(
                "{:.0}",
                (many.bill() - few.bill()) / (few.time() - many.time())
            ),
            "43"
        );
        assert_eq!(format!("{:.1}", 100.0 * 100.0 / few.bill()), "62.5");
        assert_eq!(format!("{:.0}", 100.0 * 100.0 / many.bill()), "28");

        // The deadline.
        assert_eq!(format!("{:.1}", 0.98 / (2.0 / 48.0 - 0.02)), "45.2");
        let (met, node) = (job(48, 2.0, 46), job(48, 2.0, 128));
        assert_eq!(figures(met.time()), "1.98");
        assert_eq!(figures(met.bill()), "91.2");
        assert_eq!(format!("{:.1}", met.bill() / 48.0), "1.9");
        assert_eq!(format!("{:.0}", 48.0 / met.time()), "24");
        assert_eq!(figures(node.time()), "1.33");
        assert_eq!(figures(node.bill()), "170");
        let dearer = node.bill() / met.bill();
        assert!(dearer > 1.8 && dearer < 2.0, "{dearer}");
        assert_eq!(format!("{:.0}", 60.0 * (met.time() - node.time())), "39");
        assert_eq!(format!("{:.2}", 48.0 * 0.02), "0.96");
        let mut hour = met.clone();
        hour.act(&choose("deadline", 3));
        assert_eq!(hour.need(), Some(Need::Cores(1176)));
        assert!((1176.0 * hour.time_on(1176) - 1176.0).abs() < 1e-6);
        has("it takes 1 176 cores and 1 176 core-hours");

        // The table the Python prints.
        let rows = [(2.0, 52.5), (4.0, 28.75), (8.0, 16.875)].map(|(p, t): (f64, f64)| {
            let s = 100.0 / t;
            assert!((t - 100.0 * (0.05 + 0.95 / p)).abs() < 1e-12);
            format!("{s:6.2} {:4.0}%  {:.3}", 100.0 * s / p, karp_flatt(s, p))
        });
        assert_eq!(
            rows,
            [
                "  1.90   95%  0.050",
                "  3.48   87%  0.050",
                "  5.93   74%  0.050"
            ]
        );
        for row in rows {
            has(&row);
        }

        // "Will it scale?": 3% serial.
        assert_eq!((1.0_f64 + 1.0 / 0.03).round(), 34.0);
        assert_eq!(format!("{:.0}", amdahl(0.03, 34.0)), "17");
        assert_eq!(format!("{:.1}", 1.0 - 0.03 + 0.03 * 34.0), "2.0");
    }

    #[test]
    fn the_laws_agree_with_each_other() {
        // One core is no speed-up; no serial part is a perfect one.
        for s in [0.0, 0.02, 0.5, 1.0] {
            assert!((amdahl(s, 1.0) - 1.0).abs() < 1e-12);
            assert!((gustafson(s, 1.0) - 1.0).abs() < 1e-12);
        }
        assert!((amdahl(0.0, 64.0) - 64.0).abs() < 1e-12);
        assert!((gustafson(0.0, 64.0) - 64.0).abs() < 1e-12);
        assert!((amdahl(1.0, 64.0) - 1.0).abs() < 1e-12);
        // Amdahl's speed-up stays under 1/s and under p; Gustafson's is at
        // least Amdahl's for the same numbers.
        for s in SERIAL.map(|tenths| f64::from(tenths) / 1000.0) {
            for p in [2.0, 16.0, 128.0, 1e6] {
                let (fixed, scaled) = (amdahl(s, p), gustafson(s, p));
                assert!(fixed < 1.0 / s && fixed <= p && scaled >= fixed && scaled <= p);
                // The efficiency, in the form the lesson gives.
                assert!((fixed / p - 1.0 / (1.0 + s * (p - 1.0))).abs() < 1e-12);
                // The two laws are one split of a run: Gustafson's s, seen
                // from the one-core run, gives the same speed-up.
                assert!((amdahl(s / scaled, p) - scaled).abs() < 1e-6 * scaled);
            }
        }
        // Without coherency the scalability law is Amdahl's.
        for n in [1.0, 7.0, 128.0] {
            assert!((usl(0.05, 0.0, n) - amdahl(0.05, n)).abs() < 1e-12);
        }
        assert_eq!(usl_peak(0.05, 0.0), None);
        // The peak formula finds the best whole number of nodes, and the
        // node counts N and N*² ÷ N do equally well.
        for (alpha, beta) in [(0.04, 0.0006), (0.05, 0.0037), (0.0, 0.0001), (0.2, 0.01)] {
            let peak = usl_peak(alpha, beta).expect("a peak");
            let best = (1..=1000)
                .max_by(|a, b| {
                    usl(alpha, beta, f64::from(*a)).total_cmp(&usl(alpha, beta, f64::from(*b)))
                })
                .expect("a best count");
            assert!((f64::from(best) - peak).abs() < 1.0, "{best} {peak}");
            for n in [2.0, 10.0, 64.0] {
                let (here, there) = (usl(alpha, beta, n), usl(alpha, beta, peak * peak / n));
                assert!((here - there).abs() < 1e-9, "{here} {there}");
            }
        }
    }

    #[test]
    fn numbers_are_written_to_be_read() {
        assert_eq!(figures(9.142), "9.14");
        assert_eq!(figures(20.12), "20.1");
        assert_eq!(figures(5.5), "5.5");
        assert_eq!(figures(169.92), "170");
        assert_eq!(figures(352.0), "352");
        assert_eq!(figures(1176.0), "1\u{202f}176");
        assert_eq!(figures(0.96), "0.96");
        assert_eq!(points(0.05), "5.0%");
        assert_eq!(points(-0.086), "−8.6%");
        assert_eq!(points(-1e-17), "0.0%");
        assert_eq!(tidy(0.03125, 5), "0.03125");
        assert_eq!(roof(11.9), 15.0);
        assert_eq!(roof(1.05), 1.5);
        assert_eq!(roof(134.4), 150.0);
        assert_eq!(roof(20.0), 20.0);
        assert!(near(1.6, "1.6") && near(2.0, "2") && !near(2.5, "2"));
        // The serial fractions rise, and hold the ones the lesson uses.
        assert!(SERIAL.windows(2).all(|pair| pair[0] < pair[1]));
        for percent in [0.1, 1.6, 2.0, 4.0, 5.0, 10.0, 20.0, 50.0] {
            let stop = serial_stop(percent);
            assert!((serial(stop) - percent / 100.0).abs() < 1e-12, "{percent}");
            assert_eq!(serial_percent(stop), tidy(percent, 1));
        }
        assert_eq!(serial_stop(0.0), 0);
        assert_eq!(serial_stop(99.0), SERIAL.len() - 1);
    }

    #[test]
    fn the_law_figure_follows_both_laws() {
        let lesson = scaling();
        // As the lesson shows it first: 5% serial on 16 cores.
        let start = Law::new(&fig("law-amdahl").set("s", 5).set("cores", 16));
        assert!((start.speedup() - amdahl(0.05, 16.0)).abs() < 1e-12);
        let drawn = start.draw();
        for part in [
            "16 cores, 5% serial: speed-up 9.14",
            "Efficiency 57%. The limit is 1 ÷ s = 20.",
            "limit 20",
            "parallel part: ÷ 16 on 16 cores",
            "fixed problem: Amdahl&apos;s law",
            "− 1 core",
            "+ 1 core",
            "data-hit=\"cores:more\"",
        ] {
            let part = part.replace("&apos;", "'");
            assert!(drawn.contains(&part), "{part} is missing from {drawn}");
        }
        assert!(
            start
                .readout()
                .contains("a speed-up of 9.14 by Amdahl's law")
        );
        // The two bars: the serial part is as long on both, the parallel
        // part a sixteenth.
        let [(serial, parallel), (same, shared)] = start.runs();
        assert_eq!((serial, same), (0.05, 0.05));
        assert!((parallel - 0.95).abs() < 1e-12 && (shared - 0.95 / 16.0).abs() < 1e-12);

        // The goal: the fewest cores for 20 times, at 2% serial.
        let (mut law, want) = goal(&lesson, "twenty");
        assert_eq!(want, format!("law=fixed&s=2&cores={}", fewest(0.02, 20.0)));
        for _ in 0..24 {
            law.act(&hit("cores:more"));
        }
        assert!(!law.reached(&want), "{}", law.readout());
        assert!(law.readout().contains("On 32 cores") && law.readout().contains("of 19.8 by"));
        law.act(&hit("cores:more"));
        assert!(law.reached(&want), "{}", law.readout());
        assert!(law.reached("speedup_min=20"));
        assert!(law.readout().contains("a speed-up of 20.1 by Amdahl's law"));
        // More cores also give 20, but they are not the fewest; and
        // another program is another question.
        law.act(&set("cores", 40.0));
        assert!(!law.reached(&want) && law.reached("speedup_min=20"));
        law.act(&set("cores", 33.0));
        law.act(&set("serial", serial_stop(5.0) as f64));
        assert!(!law.reached(&want));
        law.act(&set("serial", serial_stop(2.0) as f64));
        assert!(law.reached(&want));
        law.act(&hit("cores:less"));
        assert!(!law.reached(&want));

        // Half the limit at half efficiency: 64 cores give 32 where s is
        // 1/63, which the slider meets at 1.6%.
        let mut half = Law::new(&fig("law-amdahl").set("s", 1.6).set("cores", 64));
        assert!(half.reached("law=fixed&s=1.6&cores=64&speedup_min=31.5"));
        assert!(!half.reached("speedup_min=32.5"));
        assert!((amdahl(1.0 / 63.0, 64.0) - 32.0).abs() < 1e-9);

        // The scaled problem.
        half.act(&choose("law", 1));
        assert!(half.reached("law=scaled") && !half.reached("law=fixed"));
        assert!((half.speedup() - gustafson(0.016, 64.0)).abs() < 1e-12);
        let drawn = half.draw();
        for part in [
            "64 cores, 1.6% serial: scaled speed-up 63",
            "No limit: the problem grows with the cores.",
            "parallel work: × 64 for 1 core alone",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(!drawn.contains("limit 6"));
        // Now the one-core run is the long bar, and the run on 64 cores
        // is 1/S of it.
        let [(a, b), (c, d)] = half.runs();
        assert!((a + b - 1.0).abs() < 1e-12);
        assert!((c + d - 1.0 / half.speedup()).abs() < 1e-12);
        assert!(half.readout().contains("by Gustafson's law"));

        // The ends of the sliders hold.
        half.act(&set("cores", 1e9));
        half.act(&hit("cores:more"));
        assert!(half.reached("cores=128"));
        half.act(&set("cores", -3.0));
        half.act(&hit("cores:less"));
        assert!(half.reached("cores=1") && (half.speedup() - 1.0).abs() < 1e-12);
        half.act(&set("serial", 1e9));
        assert!(half.reached("s=50"));
        half.act(&set("serial", f64::NAN));
        assert!(half.reached("s=0.1"));
    }

    #[test]
    fn the_table_reads_each_job() {
        let lesson = scaling();
        let table = |job: &str| Table::new(&fig("law-karp").set("job", job));

        // A: a serial part and nothing else.
        let a = table("a");
        assert_eq!(a.time(1), 100.0);
        assert!(a.fractions().iter().all(|e| (e - 0.05).abs() < 1e-12));
        assert_eq!(a.trend(), Trend::Constant);
        let drawn = a.draw();
        for part in [
            "Job A, timed on 1 to 32 cores",
            "8 cores: 1/S = 16.88 ÷ 100 = 0.1688, and 1/p = 0.125",
            "e = (0.1688 − 0.125) ÷ (1 − 0.125) = 5.0%",
            "e is the same in every row: a true serial part.",
            "Amdahl's law fits with s = 5.0%: the limit is 20 times.",
            "data-hit=\"row:32\"",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert_eq!(drawn.matches("lf-chosen").count(), 1);
        assert!(!drawn.contains("data-hit=\"row:1\""));
        assert!(a.reached("job=a&trend=constant&row=8") && !a.reached("slower=1"));

        // B: a cost for every core added, so e rises in a straight line.
        let b = table("b");
        assert_eq!(
            b.fractions().iter().map(|e| points(*e)).collect::<Vec<_>>(),
            ["1.5%", "2.0%", "3.0%", "5.0%", "9.0%"]
        );
        assert_eq!(b.trend(), Trend::Rising);
        assert!((b.slope().expect("a straight line") - 0.0025).abs() < 1e-9);
        assert!(
            b.draw()
                .contains("It rises by 0.25 points for every core added: a cost per core.")
        );

        // C: a memory bus that is full at 3.2 cores' worth.
        let c = table("c");
        assert_eq!(
            Table::CORES.map(|p| c.time(p)),
            [100.0, 50.0, 31.25, 31.25, 31.25, 31.25]
        );
        assert!(c.e(2).abs() < 1e-12 && c.e(4) > 0.08 && c.e(32) > 0.29);
        assert_eq!((c.trend(), c.flat_from()), (Trend::Ceiling, Some(4)));
        assert!(
            c.draw()
                .contains("From 4 cores on the time stays at 31.25 s: something is full.")
        );

        // D: faster than the cores can explain, once the data fits.
        let d = table("d");
        assert!(d.speedup(2) < 2.0 && d.speedup(4) > 4.0 && d.speedup(8) > 8.0);
        assert!(d.e(4) < 0.0);
        assert_eq!(d.trend(), Trend::Negative);
        assert!(d.draw().contains("lf-fill-bad") && d.draw().contains("−8.6%"));
        assert!(!a.draw().contains("lf-fill-bad"));
        assert_eq!(
            [&a, &b, &c, &d].map(|job| job.trend().key()),
            ["constant", "rising", "ceiling", "negative"]
        );

        // A cost of c seconds for each added core lifts e by c ÷ T(1) for
        // every core, on top of the serial fraction.
        let mut costly = a.clone();
        costly.act(&set("cost", 30.0));
        for p in [2, 4, 8, 16, 32] {
            assert!((costly.e(p) - (0.05 + 0.3 * f64::from(p) / 100.0)).abs() < 1e-12);
        }
        assert_eq!(costly.trend(), Trend::Rising);
        assert!(
            costly
                .draw()
                .contains("Job A, with 0.30 s for every core added")
        );
        assert!(
            costly
                .draw()
                .contains("It rises by 0.3 points for every core added")
        );
        // On the full bus the same cost gives a rise that is no straight
        // line.
        let mut both = c.clone();
        both.act(&set("cost", 30.0));
        assert_eq!((both.trend(), both.slope()), (Trend::Rising, None));
        assert!(both.draw().contains("more than one cause"));

        // The goal: find job A, then add cost until 32 cores are slower
        // than 16.
        let (mut table, want) = goal(&lesson, "turn");
        assert!(table.reached("job=c"));
        table.act(&set("cost", 50.0));
        assert!(!table.reached(&want), "another job does not count");
        table.act(&set("cost", 0.0));
        table.act(&choose("job", 0));
        assert!(table.reached("trend=constant") && !table.reached(&want));
        table.act(&set("cost", 18.0));
        assert!(!table.reached(&want), "{}", table.readout());
        table.act(&set("cost", 19.0));
        assert!(table.reached(&want), "{}", table.readout());
        assert!(table.reached("trend=rising"));
        let drawn = table.draw();
        for part in ["13.79", "13.86", "11.1%", "e rises with the cores"] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }

        // Pressing a row shows its arithmetic; the first row has none.
        table.act(&set("cost", 0.0));
        table.act(&hit("row:32"));
        assert!(table.reached("row=32"));
        let drawn = table.draw();
        assert!(drawn.contains("32 cores: 1/S = 7.97 ÷ 100 = 0.0797, and 1/p = 0.03125"));
        assert!(drawn.contains("e = (0.0797 − 0.03125) ÷ (1 − 0.03125) = 5.0%"));
        table.act(&hit("row:1"));
        table.act(&hit("row:nine"));
        assert!(table.reached("row=32"));
        assert!(
            table
                .readout()
                .contains("Job A takes 100 s on 1 core and 7.97 s on 32")
        );
    }

    #[test]
    fn the_scalability_law_has_a_peak() {
        let lesson = scaling();
        // The service of the lesson: α = 4%, β = 0.06%, seen at 24 nodes.
        let mut service = Usl::new(
            &fig("law-usl")
                .set("alpha", 4)
                .set("beta", 0.06)
                .set("nodes", 24),
        );
        assert!((service.peak().expect("a peak") - 40.0).abs() < 1e-9);
        assert_eq!(service.best(), Some(40));
        assert_eq!(service.twin(), None);
        let drawn = service.draw();
        for part in [
            "24 nodes: throughput C = 10.7 (one node is 1)",
            "Peak: 11.4 times, at 40 nodes. More nodes still help.",
            "peak: 40 nodes",
            "contention only (β = 0)",
            "data-hit=\"nodes:less\"",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        service.act(&set("nodes", 40.0));
        assert!(service.draw().contains("This is the peak."));
        // Twice the peak is as good as half of it.
        service.act(&set("nodes", 80.0));
        assert!((service.twin().expect("past the peak") - 20.0).abs() < 1e-9);
        assert!((service.capacity(80.0) - service.capacity(20.0)).abs() < 1e-9);
        assert!(
            service
                .draw()
                .contains("Past the peak (11.4 at 40): 20 nodes give the same.")
        );
        assert!(!service.reached("nodes=80&below=20.5"));
        assert!(service.reached("below=40") && !service.reached("below=16"));
        // Without coherency there is no peak.
        service.act(&set("beta", 0.0));
        assert_eq!((service.peak(), service.best()), (None, None));
        assert!(
            service
                .draw()
                .contains("No peak: with β = 0 this is Amdahl's law, limit 25.")
        );
        assert!(!service.reached("peak=16"));
        service.act(&set("alpha", 0.0));
        assert!(
            service
                .draw()
                .contains("No losses: every node counts in full.")
        );
        assert!((service.capacity(80.0) - 80.0).abs() < 1e-12);
        // With the most of both, 128 nodes do less than one.
        service.act(&set("alpha", 20.0));
        service.act(&set("beta", 100.0));
        service.act(&set("nodes", 128.0));
        assert!(service.capacity(128.0) < 1.0);
        assert!(service.draw().contains("slower than one node alone"));

        // The goal: a peak at 16 nodes with 5% contention.
        let (mut cluster, want) = goal(&lesson, "peak16");
        assert!(cluster.reached("alpha=5&beta=0.02&nodes=32&peak=69"));
        for (beta, holds) in [
            (34.0, false),
            (35.0, true),
            (37.0, true),
            (39.0, true),
            (40.0, false),
        ] {
            cluster.act(&set("beta", beta));
            assert_eq!(cluster.reached(&want), holds, "{}", cluster.readout());
        }
        cluster.act(&set("beta", 37.0));
        assert!(cluster.reached("beta=0.37"));
        // Whatever the nodes: the peak belongs to the system.
        for _ in 0..40 {
            cluster.act(&hit("nodes:more"));
        }
        assert!(cluster.reached(&want) && cluster.reached("nodes=72"));
        cluster.act(&set("nodes", 64.0));
        assert!(cluster.reached("nodes=64&below=16"));
        let drawn = cluster.draw();
        assert!(drawn.contains("64 nodes: throughput C = 3.36 (one node is 1)"));
        assert!(
            cluster
                .readout()
                .contains("64 nodes give 3.36 times the throughput of one node.")
        );
        assert!(drawn.contains("Past the peak (6.07 at 16): 4 nodes give the same."));
        // Another contention is another system.
        cluster.act(&set("alpha", 6.0));
        assert!(!cluster.reached(&want));

        // 64 nodes are slower than 16 exactly when the peak is under 32,
        // the number halfway between them on a doubling scale.
        for beta in 1..=Usl::BETA {
            let mut system = Usl::new(&fig("law-usl").set("alpha", 5).set("nodes", 64));
            system.act(&set("beta", f64::from(beta)));
            let peak = system.peak().expect("a peak");
            assert_eq!(system.reached("below=16"), peak < 32.0, "{beta}");
            // The best whole number is next to the peak, and is the best.
            let best = system.best().expect("a best count");
            assert!((f64::from(best) - peak).abs() < 1.0);
            for n in 1..=Usl::MOST {
                assert!(system.capacity(f64::from(n)) <= system.capacity(f64::from(best)));
            }
        }
    }

    #[test]
    fn the_bill_follows_the_cores() {
        let lesson = scaling();
        // The job of the lesson: 100 hours, 4% serial.
        let mut job = Cost::new(&fig("law-cost").set("t1", 100).set("s", 4).set("cores", 16));
        assert!((job.time() - 10.0).abs() < 1e-9 && (job.bill() - 160.0).abs() < 1e-9);
        let drawn = job.draw();
        for part in [
            "16 cores: 10 hours, 160 core-hours",
            "No deadline. This costs 1.6 times the one-core run.",
            "flat solid line: serial part, 4 h",
            "thin line: no idle core",
            "Work: 100 core-hours (63%)",
            "Held idle: 60 core-hours (37%)",
            "run time, hours",
            "the bill, core-hours",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(!drawn.contains("dashed: deadline"));
        job.act(&set("cores", 64.0));
        assert!(job.draw().contains("64 cores: 5.5 hours, 352 core-hours"));
        assert!(job.draw().contains("Held idle: 252 core-hours (72%)"));
        // The bill in its two forms, for every core count.
        for cores in 1..=Cost::MOST {
            job.act(&set("cores", f64::from(cores)));
            let p = f64::from(cores);
            assert!((job.bill() - 100.0 * (1.0 - 0.04 + 0.04 * p)).abs() < 1e-9);
            assert!((job.bill() - 100.0 / (amdahl(0.04, p) / p)).abs() < 1e-9);
            assert!((job.idle() - 100.0 * 0.04 * (p - 1.0)).abs() < 1e-9);
        }
        job.act(&set("cores", 1.0));
        assert!(job.draw().contains("On one core nothing is held idle."));

        // The goal: two hours, for the fewest core-hours.
        let (mut run, want) = goal(&lesson, "deadline");
        assert!(run.reached("t1=48&s=2&cores=8&deadline=2&met=0"));
        assert!(
            run.draw()
                .contains("Deadline 2 h: missed. It needs 46 cores.")
        );
        assert!(run.draw().contains("dashed: deadline"));
        for _ in 0..37 {
            run.act(&hit("cores:more"));
        }
        assert!(run.reached("cores=45&met=0") && !run.reached(&want));
        run.act(&hit("cores:more"));
        assert!(run.reached(&want), "{}", run.readout());
        assert!(run.draw().contains("46 cores: 1.98 hours, 91.2 core-hours"));
        assert!(
            run.draw()
                .contains("Deadline 2 h: met, with the fewest core-hours.")
        );
        run.act(&hit("cores:more"));
        assert!(run.reached("met=1") && !run.reached(&want));
        assert!(
            run.draw()
                .contains("Deadline 2 h: met. 46 cores would do, for 91.2 core-hours.")
        );
        // Another job, or another deadline, is another question.
        run.act(&set("cores", 46.0));
        run.act(&set("t1", 44.0));
        assert!(!run.reached(&want));
        run.act(&set("t1", 48.0));
        run.act(&choose("deadline", 1));
        assert!(!run.reached(&want) && run.reached("met=1"));
        // One hour is only just possible, and not on this slider.
        run.act(&choose("deadline", 3));
        assert!(
            run.draw()
                .contains("Deadline 1 h: missed. It needs 1\u{202f}176 cores.")
        );
        // Where the serial part alone takes longer, no cores will do.
        run.act(&set("serial", serial_stop(5.0) as f64));
        run.act(&choose("deadline", 2));
        assert!(!run.reached("met=1") && !run.reached("cheapest=1"));
        assert!(
            run.draw()
                .contains("Deadline 2 h: out of reach. The serial part alone is 2.4 h.")
        );
        let mut never = Cost::new(&fig("law-cost").set("s", 5).set("deadline", 2));
        assert_eq!(never.need(), Some(Need::Never));
        never.act(&choose("deadline", 0));
        assert_eq!(never.need(), None);
        run.act(&choose("deadline", 0));
        assert!(!run.reached("met=1") && !run.reached("cheapest=1"));

        // What a deadline asks is right for every job on the sliders: the
        // cores it names meet it, and one fewer does not.
        for hours in (Cost::STEP..=100).step_by(Cost::STEP as usize) {
            for serial in 0..SERIAL.len() {
                for deadline in 1..Cost::DEADLINES.len() {
                    let mut cost = Cost::new(&fig("law-cost"));
                    cost.act(&set("t1", f64::from(hours)));
                    cost.act(&set("serial", serial as f64));
                    cost.act(&choose("deadline", deadline));
                    let limit = cost.limit().expect("a deadline");
                    match cost.need().expect("a deadline asks something") {
                        Need::Never => {
                            assert!(cost.s() * cost.t1() >= limit - 1e-9);
                        }
                        Need::Cores(cores) => {
                            assert!(cost.meets(cores, limit));
                            assert!(cores == 1 || !cost.meets(cores - 1, limit));
                            assert!(cores < 100_000, "{hours} {serial} {deadline}: {cores}");
                        }
                    }
                }
            }
        }
        // The one-core time keeps to its steps.
        run.act(&set("t1", 47.0));
        assert!(run.reached("t1=48"));
        run.act(&set("t1", 1e9));
        assert!(run.reached("t1=100"));
        run.act(&set("t1", -5.0));
        assert!(run.reached("t1=4"));
    }
}
