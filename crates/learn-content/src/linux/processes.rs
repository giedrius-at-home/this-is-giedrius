//! Lesson 3: processes, signals and what the kernel schedules.
//!
//! Its figures: a process tree to fork, exec, exit and wait in; one
//! process with its table of signal dispositions; a job between a
//! scheduler's TERM and its KILL; and three tasks sharing one or two
//! cores by weight.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::minus;
use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![processes()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ps-tree" => Box::new(ProcTree::new(spec)),
        "ps-signal" => Box::new(Signals::new(spec)),
        "ps-grace" => Box::new(Grace::new(spec)),
        "ps-sched" => Box::new(Sched::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn processes() -> Lesson {
    Lesson::new("linux", "processes", "Processes, signals and the scheduler", 15)
        .summary("Follow a job from fork to its exit status: read ps and top, survive a scheduler's SIGTERM, and predict CPU shares and load.")
        .text(
            "A program is a file on disk. A **process** is one run of it: start `python train.py` twice and you have one program and two processes. The kernel keeps a record for each, and each has its own:

- **address space**: its private view of memory. One process cannot read another's;
- **file-descriptor table**: its open files, pipes and sockets, numbered 0, 1, 2 and up;
- **credentials**: the user and groups it runs as, which decide what it may open;
- **PID**, the number that names it, and a **parent**: the process that started it. The parent's PID is its **PPID**.

A **thread** is a second flow of control inside the *same* address space. It has its own stack and registers, and shares the memory and the open files. Linux calls both a **task** and schedules every thread by itself, so a process with 8 threads is 8 tasks under one PID.

This is why a PyTorch `DataLoader` with `num_workers=8` shows up in `ps` as 8 more *processes*: each worker has its own memory and its own Python interpreter.",
        )
        .text(
            r#"Linux makes a new process in two steps.

1. **`fork`** copies the calling process. The child is a duplicate with a new PID: the same program, the same contents of memory, the same open files. Both carry on from the same line. `fork` returns 0 in the child and the child's PID in the parent, which is how each knows which one it is.
2. **`exec`** replaces the program in the *current* process: new code and fresh memory, but the same PID and the same open files.

Between the two the child can rearrange itself. This is where a shell points file descriptor 1 at a file for `> out.txt`, before it execs the command.

A process ends with **`exit`** and leaves a small number, its **exit status**: 0 for success, anything else for a failure. The parent collects it with **`wait`**. In a shell, `$?` holds the status of the last command.

```python
import os

pid = os.fork()
if pid == 0:                          # this branch runs in the child
    os.execvp("ls", ["ls", "/nope"])  # the child becomes ls; never returns
_, status = os.waitpid(pid, 0)        # the parent waits for it
print("ls exited with", os.waitstatus_to_exitcode(status))
```

It prints `ls exited with 2`. `subprocess.run(["ls", "/nope"])` does the same job for you."#,
        )
        .figure(
            fig("ps-tree"),
            "The process table, drawn as a tree. bash is chosen: press fork (the new child is chosen for you), then exec. Same PID, new program: this is how a shell starts every command.",
        )
        .goal(
            "zombie",
            "Make a child exit while its parent lives, and look at what is left of it. Then have the right process collect it, so that the table holds no zombie.",
            fig("ps-tree"),
            "reaped_min=1&zombies=0",
            "A process that has exited keeps its row in the process table until its parent calls `wait`, because the exit status must be kept somewhere until someone reads it. That leftover is a **zombie**: state `Z`, shown by `ps` as `<defunct>`. It has no memory and no open files any more, only the row with its PID and status. `wait` hands the status to the parent and frees the row.

Note who had to act: the parent. A zombie runs no code, so no signal reaches it, not even `kill -9`. A zombie that stays means a parent that does not wait, and the fix is in the parent.",
        )
        .hint("Fork a child and press exit on it. Then choose its parent and press wait.")
        .text(
            r#"The same thing on a real machine:

```python
import os, subprocess, time

pid = os.fork()
if pid == 0:
    os._exit(7)          # the child ends at once, with status 7

time.sleep(1)            # the parent has not called wait yet
show = ["ps", "-o", "pid,ppid,stat,comm", "-p", str(pid)]
subprocess.run(show)
_, status = os.waitpid(pid, 0)
print("exit status", os.waitstatus_to_exitcode(status), flush=True)
subprocess.run(show)
```

```
    PID    PPID STAT COMMAND
1347509 1347508 Z    python3
exit status 7
    PID    PPID STAT COMMAND
```

One zombie costs almost nothing. But each holds a PID, and a parent that forks for years without waiting runs the table out of them.

The other way round: when a **parent** dies first, its children live on as **orphans**. Every process needs a parent to collect it one day, so the kernel hands an orphan to PID 1 (or to a nearer ancestor that asked to be a **subreaper**, as `systemd --user` and container runtimes do). PID 1 is the **init** process, `systemd` on most distributions. Part of its job is to wait for everything it is handed."#,
        )
        .goal(
            "orphan",
            "A training script (PID 101) was started from bash and has two DataLoader workers, 102 and 103. Orphan both workers: make them children of PID 1 while they are still alive.",
            fig("ps-tree").set("start", "train"),
            "orphans_min=2",
            "When 101 exited, the kernel gave 102 and 103 to PID 1, and nothing told them to stop. This is what `kill -9` on a parent leaves behind: the parent gets no chance to shut its children down, so they run on and keep their memory. (101 itself was a zombie until bash waited for it, which a real shell does at once.)

After a job has crashed or been killed, look for what it left:

```bash
ps -ef --forest
```

```bash
pgrep -a python
```

The first draws the tree with `\\_` under each parent (`pstree -p` does the same more compactly, where it is installed). The second lists every process whose name matches, with its command line. macOS has neither `--forest` nor `/proc`; there, `ps -ef` and `pgrep -l` are what you get.",
        )
        .hint("An orphan is a living process whose parent has died. Which process is the workers' parent?")
        .text(
            "In a container the first process started is PID 1 *of that container* (the lesson on namespaces shows how). Orphans inside the container are handed to it, not to the host's init. Most programs were never written to be an init: they wait for the children they started and for nothing else.",
        )
        .choice(
            "pid1",
            "This container's PID 1 is your model server. It started a shell script (PID 7), which started `sleep` (PID 8). The server waits for the script, and for nothing it did not start. The script exits first, then `sleep` exits. What is left? Decide, then try it.",
            &[
                "Nothing: a process with no parent of its own is freed by the kernel as soon as it exits",
                "A zombie, PID 8, for as long as the container runs",
                "A zombie, PID 8, until the host's PID 1 collects it",
                "`sleep` cannot exit: it blocks until some process waits for it",
            ],
            1,
            "When 7 exited, 8 became a child of the container's PID 1. The server collected 7, which it had started, but it knows nothing of 8 and never waits for it, so the row of 8 stays for the container's life. The host's init is no help: inside the container, the server *is* PID 1. And exiting never blocks: a process dies whether or not anyone is waiting.

One zombie is harmless. A server that runs a script like this for every request leaks a PID each time, until `fork` fails. The usual cure is a tiny real init as PID 1, which waits for everything and passes signals on, with your program as its child: `docker run --init` adds one. In the figure, choose PID 1 and press wait to do its work by hand.",
        )
        .with(fig("ps-tree").set("start", "container"))
        .text(
            "`ps` and `top` show the **state** of each task as one letter:

- **R**: running or **runnable**. On a core right now, or ready and queued for one. Both show as R.
- **S**: sleeping. Waiting for something: a timer, a socket, a child, the keyboard. Most tasks, most of the time. A signal wakes it.
- **D**: uninterruptible sleep. Waiting inside the kernel for something that should come soon, nearly always a disk or NFS. Signals have to wait until it wakes.
- **T**: stopped. Frozen by a signal (Ctrl-Z sends one) until it is told to continue.
- **Z**: zombie. Dead, not yet collected.

`ps aux` lists every process once, with the state under `STAT` (letters after the first are flags: `Sl` is a sleeping process with several threads, `SN` a niced one). `top` shows the busiest live:

```
    PID USER      PR  NI    VIRT    RES    SHR S  %CPU  %MEM     TIME+ COMMAND
1345903 dev       20   0 4776020   2.5g 271004 S 200.0  21.1   1:18.41 rustc
```

- `S` is the state, here of the process's first thread only. Press `H` in `top` to see every thread on its own line.
- `%CPU` counts **one core as 100%**: this compiler's threads are using two whole cores.
- `TIME+` is CPU time used so far, 1 min 18.41 s, not the time since it started.
- `VIRT` is the address space it has reserved and `RES` the memory it really has in RAM. Read `RES`.
- `PR` and `NI` are its priority and nice value, which come later in this lesson.

The kernel's own record of a process is a file, `/proc/<pid>/status`, where `State`, `PPid`, `Threads` and `VmRSS` are the same facts as lines of text.",
        )
        .text(
            "A **signal** is a small message delivered to a process: a number and nothing more. It comes from another process (`kill`), from the terminal (Ctrl-C) or from the kernel itself (a bad memory access).

For each signal a process has a **disposition**. It can leave the **default action**, ignore the signal, or install a **handler**: a function of its own that runs when the signal arrives. Two signals accept neither: **SIGKILL** and **SIGSTOP** can be neither caught nor ignored. The kernel acts on those itself, so they always work.

- `SIGHUP` 1: the terminal went away (the ssh connection dropped). Default: terminate.
- `SIGINT` 2: Ctrl-C. Terminate.
- `SIGKILL` 9: terminate, with no appeal.
- `SIGSEGV` 11: the process touched memory it may not. Terminate and dump core.
- `SIGPIPE` 13: it wrote to a pipe that nobody reads any more. Terminate. This is how `yes | head -n 1` ends.
- `SIGTERM` 15: the polite request to stop. Terminate. It is what `kill` sends when you name no signal.
- `SIGCHLD` 17: one of its children ended or stopped. Ignored.
- `SIGCONT` 18 and `SIGSTOP` 19: continue, stop.

```bash
kill -TERM 4242    # the same as: kill 4242
kill -KILL 4242    # the same as: kill -9 4242
kill -0 4242       # sends nothing: only checks that 4242 exists and is yours to signal
pgrep -a python    # find processes by name: PID and command line
pkill -TERM -f train.py    # signal every process whose command line matches
```

When a signal kills a process there is no exit status of its own, so a shell reports **128 + the signal's number**: 130 after Ctrl-C, 137 after SIGKILL, 143 after SIGTERM.",
        )
        .figure(
            fig("ps-signal"),
            "One process and its table of dispositions. Press a row to send that signal. Try TERM without the handler and with it. Then stop the process and send TERM while it is stopped.",
        )
        .number(
            "status139",
            "A DataLoader worker ends with exit status 139. What is the number of the signal that killed it?",
            11.0,
            "",
            "139 − 128 = 11, SIGSEGV: the worker touched memory it may not. In a Python job that is a bug in native code, a C extension or a library under it, and not in your script. Python's own `subprocess` reports the same death as `returncode == -11`.

The one to know by heart is 137, SIGKILL. A program cannot catch it and does not send it to itself, so somebody else did: a person, a scheduler whose patience ran out, or the kernel's out-of-memory killer. A container that goes over its memory limit ends this way, and Kubernetes shows it as `OOMKilled` with exit code 137.",
        )
        .hint("A status above 128 is 128 plus the signal's number.")
        .task(
            "**Watch one process change state.** On your Linux server, with a process you start yourself:

```bash
sleep 600 &
```

```bash
ps -o pid,ppid,stat,ni,comm -p $!
```

`$!` is the PID of the last background job. Its state is `S`: it sleeps on a timer. Stop it, send it SIGTERM, and look again:

```bash
kill -STOP $!
```

```bash
kill -TERM $!
```

```bash
ps -o pid,stat,comm -p $!
```

State `T`, and still there. A stopped process runs nothing, so the TERM stays pending. Let it continue:

```bash
kill -CONT $!
```

Press Enter once more and the shell reports `Terminated`. Now read an exit status. `wait` gives the shell the status of a background job:

```bash
sleep 600 &
```

```bash
kill -TERM $!; wait $!; echo $?
```

That prints `143`. Do both lines again with `-KILL` and you get `137`. Last, run `sleep 600` in the foreground, press Ctrl-C, and `echo $?` prints `130`.

All of it works on macOS too, where SIGSTOP and SIGCONT have other numbers (17 and 19). Use the names.",
        )
        .text(
            r#"Everything that runs jobs for you stops them in the same way: **SIGTERM, a grace period, then SIGKILL**.

- **Slurm**: `scancel`, or the job reaching its time limit, sends SIGTERM. `KillWait` seconds later (30 unless the administrators changed it) comes SIGKILL.
- **Kubernetes**: deleting a pod sends SIGTERM, and SIGKILL after `terminationGracePeriodSeconds`, 30 by default.
- `docker stop` waits 10 s, and `systemctl stop` 90 s, by default.

SIGTERM is the only warning a job gets. Without a handler its default action ends the process on the spot, and everything since the last checkpoint is lost. With a handler the job can save and leave by itself:

```python
import signal, sys, time

stop = False

def on_term(signum, frame):
    global stop
    stop = True              # only set a flag; the loop does the work

signal.signal(signal.SIGTERM, on_term)

step = 0
while not stop:
    time.sleep(0.1)          # one training step
    step += 1

print(f"saving a checkpoint at step {step}", flush=True)
sys.exit(0)
```

Two rules.

- **A handler must be quick.** It interrupts the program at an arbitrary point, perhaps half-way through writing a file. So it only sets a flag, and the main loop does the real work when it reaches a safe point.
- **The save must fit in the grace period**, with room to spare. Write the checkpoint to a temporary file and rename it over the old one (`os.replace`), so that a KILL in the middle of a save cannot leave half a file where the last good checkpoint was.

> In a container the signal goes to PID 1 only. If PID 1 is a wrapper script, the script gets the TERM and your program never hears of it: end the script with `exec python serve.py`, so that Python replaces the shell and *is* PID 1. And a PID 1 is special in one more way: the kernel drops any signal it has no handler for. A server without a SIGTERM handler sits through all 10 s of `docker stop` and then dies with 137."#,
        )
        .goal(
            "graceful",
            "Your training job is about to be cancelled. As it stands it dies at once and saves nothing. Change what you must so that it leaves by itself with its checkpoint saved, then cancel it and watch.",
            fig("ps-grace"),
            "saved=1",
            "It takes both things: a handler, so that SIGTERM does not end the job at once, and a save that finishes before the SIGKILL. With a 45 s save and 30 s of grace, the handler alone ends in exit status 137 and a checkpoint that was never completed.

On a real cluster you can rarely lengthen the grace period: Slurm's `KillWait` belongs to the administrators. (In Kubernetes it is yours, in the pod's spec.) So make the save fast, and checkpoint on a timer as well, so that the last good one is never old.

You can rehearse all of this on your server. `timeout -k 5 3 python train.py` sends SIGTERM after 3 s and SIGKILL 5 s after that.",
        )
        .hint("Two things stand in the way: SIGTERM's default action, and a save that takes longer than the grace period.")
        .text(
            "A machine usually has more tasks that want to run than cores to run them on. The kernel's **scheduler** shares the cores out. A task runs for a **time slice** of a few milliseconds; then a timer interrupt gives the core back to the kernel, which hands it to the task that has had the least so far. Taking the core from a task that would have gone on is **preemption**. With hundreds of slices a second, everything seems to run at once.

\"The least\" is measured by weight. Every task has a **nice** value from −20 to 19, 0 unless you say otherwise: the higher, the *nicer* it is to the others. The kernel turns nice into a **weight**, and tasks competing for a core get time in proportion to their weights:

- nice −5: 3121
- nice 0: 1024
- nice 1: 820
- nice 3: 526
- nice 5: 335
- nice 19: 15

Each step of nice changes the weight by a factor of about 1.25. For two tasks one step apart that is 1024 against 820, so 55.5% of the core against 44.5%: about a tenth more than half for one and a tenth less for the other.

```bash
nice -n 10 python preprocess.py    # start it at nice 10
renice -n 5 -p 4242                # move a running process to nice 5
```

You may always make your own process nicer. Going back down, asking for more, needs root.

Two more rules. A task that **blocks**, on a read from disk or a socket, leaves the core at once without using up its slice, and gets it back soon after it wakes. And one task is on one core at a time, however large its weight.

> The scheduler that does this was called CFS up to kernel 6.5 and is EEVDF from 6.6 on. Both share the cores by these weights.",
        )
        .goal(
            "twice",
            "Three tasks and one core. Each column is one time slice: a tall coloured bar means the task had the core, a tall faint one that it was ready and waiting. A and B both want the core all the time; C is asleep. Choose a task, then move its nice value: using nice values only, give A about twice as much CPU time as B.",
            fig("ps-sched").set("kc", "sleep"),
            "a_over_b=2&kind_a=cpu&kind_b=cpu",
            "Three steps of nice: 1.25³ ≈ 1.95. With A at 0 and B at 3 the weights are 1024 and 526, so A gets 1024 ÷ 1550 = 66% of the core and B 34%. Only the difference counts: −3 against 0, or 5 against 8, give the same split to within a percent.

Nice is relative. Set C running too and both shares shrink, but A still gets about twice what B gets. And a task at nice 19 with a core to itself gets all of it.",
        )
        .hint("Each step of nice is a factor of about 1.25 in weight. How many steps make a factor of 2?")
        .about(
            "nice5",
            "Two tasks compete for one core, and both would use all of it: your training script at nice 0 (weight 1024) and a preprocessing job you started with `nice -n 5` (weight 335). What percentage of the core does the preprocessing job get?",
            24.7,
            0.8,
            "%",
            "335 ÷ (1024 + 335) = 335 ÷ 1359 = 24.7%. The rule of thumb agrees: five steps of 1.25 are 1.25⁵ ≈ 3.05, so the core is split about 3 to 1.

This holds only while both want to run. Whenever the training script blocks, waiting for its next batch, the preprocessing job has the whole core. That is what makes `nice` safe for background work: it costs the important job something only when the two collide.",
        )
        .hint("A task's share is its weight divided by the sum of the weights.")
        .text(
            "Handing a core from one task to another is a **context switch**: save one task's registers, load the other's, and change address space if they belong to different processes. That costs a few microseconds. The larger cost comes afterwards. The new task finds the caches full of the other one's data and takes misses, about 100 ns each from main memory, until its own lines are back.

So a slice is a compromise: short enough that a task you are typing into answers at once, long enough that switching stays cheap.

Tasks fall into two kinds. A **CPU-bound** task computes whenever it has a core and uses every slice to the end: decoding images, compressing, a training step on the CPU. An **I/O-bound** task mostly waits and runs in short bursts: a web server, your editor, a DataLoader worker reading from a slow disk. The kernel counts which is which, in `/proc/<pid>/status`: `voluntary_ctxt_switches` is how often the task gave up the core by blocking, `nonvoluntary_ctxt_switches` how often the scheduler took it away.

For CPU-bound work, more tasks than cores buy nothing. Sixteen DataLoader workers decoding JPEGs on 8 cores take turns, and pay for the switches. One more tool: `taskset -c 0-3 python train.py` keeps a process on cores 0 to 3.",
        )
        .about(
            "switches",
            "A core is always busy, with slices of 4 ms, and each context switch costs 5 µs directly. What percentage of the core's time goes into switching?",
            0.125,
            0.005,
            "%",
            "One second holds 1 000 ms ÷ 4 ms = 250 slices, so 250 switches. 250 × 5 µs = 1 250 µs = 1.25 ms in every second, which is 0.125%. Say each switch also costs 100 cache misses of 100 ns while the caches warm up again: that adds 250 × 10 µs = 2.5 ms, and the total is still under half a percent.

So ordinary time-slicing is nearly free. Switching hurts when a task runs for far less than a slice: two processes passing small messages through a pipe can switch tens of thousands of times a second, and then the switches are most of the work.",
        )
        .hint("First find how many slices, and so how many switches, fit in one second.")
        .text(
            "One number sums the queue up. The **load average** is the average number of tasks that are **runnable (R) or in uninterruptible sleep (D)**, over the last 1, 5 and 15 minutes:

```bash
uptime
```

```
 18:06:53 up 14 days,  2:52,  6 users,  load average: 0.17, 1.38, 1.65
```

The same three numbers open `top` and sit in `/proc/loadavg`. Read them against the number of cores, which `nproc` prints:

- a load of 8 on **2** cores: eight tasks want two cores, so on average six are waiting. The machine is saturated, and a CPU-bound task gets about a quarter of a core.
- a load of 8 on **64** cores: an eighth of the machine is in use.
- the three numbers together show the trend. 0.17, 1.38, 1.65 is a machine that was busy and has just gone quiet.

Because D counts, load is not CPU use. A load well above the number of cores *while the CPUs are idle* means tasks stuck waiting on storage. Look for `D` in the state column, and for a high `wa` (waiting for I/O) on the `%Cpu(s)` line of `top`.",
        )
        .multi(
            "load",
            "A node with 64 cores shows `load average: 70.20, 40.10, 20.30`. Tick every statement that must be true.",
            &[
                "The load has been rising over the last quarter of an hour.",
                "Over the last minute, more tasks were runnable or waiting on I/O than the node has cores.",
                "All 64 cores were busy over the last minute.",
                "If all of those tasks are CPU-bound, each gets about 91% of a core.",
                "The node was busier fifteen minutes ago than it is now.",
            ],
            &[0, 1, 3],
            "The averages run from the last minute to the last fifteen, so 70, 40, 20 is a load that is climbing, and 70.2 is more than 64. If every one of those tasks wants a core, 64 cores among 70.2 tasks is 64 ÷ 70.2 = 91% of a core each: slightly oversubscribed, and nothing to worry about.

But the cores need not be busy at all. Tasks in state D count too, so the same numbers fit 70 processes hanging on a dead NFS mount with every core idle. The load average says how long the queue is, not what it is queueing for. `top` tells the two apart: a high `us` means computing, a high `wa` means waiting.",
        )
        .hint("Which states does the load average count? And which of the three numbers is the most recent?")
        .goal(
            "idleload",
            "Two cores now. Make the picture of a node that is choking on its storage: a load average of 2.5 or more while the CPUs are at least half idle.",
            fig("ps-sched").set("cores", 2).set("kc", "sleep"),
            "load_min=2.5&idle_min=50",
            "All three tasks wait on disk. Each computes for one slice and then sits in state D for four, so together they use 0.6 of the 2 cores: the CPUs are 70% idle. Yet at every moment each task is either runnable or in D, so the load average is 3.00, above the number of cores.

Switch the three to the network and the load falls to 0.60 with the same CPU use, because a task waiting on a socket is in state S, and S is not counted.

On a cluster this is the signature of a slow shared filesystem: many DataLoader workers in D, a high load, and a GPU waiting for batches. More workers will not help. Faster storage, or a copy of the data on the node's local disk, will.",
        )
        .hint("A sleeping task counts towards the load in one of the two sleeping states only: S or D?")
        .text(
            "**What you can do now**

- Say what `fork`, `exec`, `exit` and `wait` each do, and explain a zombie and an orphan with them.
- Read the state letters R, S, D, T and Z, and the columns of `top`.
- Turn an exit status above 128 into the signal that killed the process, and back.
- Write a job that survives a scheduler's SIGTERM: a quick handler, and a save that fits in the grace period.
- Predict CPU shares from nice values, and judge a load average against the number of cores.

Next: system calls, the line between a program and the kernel.",
        )
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation)]
fn stop(value: f64, min: i32, max: i32) -> i32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as i32
}

// The process tree.

/// One row of the process table.
#[derive(Clone, Debug, PartialEq)]
struct Proc {
    pid: u32,
    ppid: u32,
    program: &'static str,
    /// It has exited and nobody has waited for it yet.
    zombie: bool,
    /// Its first parent died and PID 1 took it in.
    adopted: bool,
}

/// What the last press on the tree did.
#[derive(Clone, Debug, PartialEq)]
enum Event {
    Start,
    Chosen,
    Forked {
        parent: u32,
        child: u32,
    },
    /// No fork: the drawing has no room for the child.
    Full,
    Exec {
        pid: u32,
        from: &'static str,
        to: &'static str,
    },
    Exited {
        pid: u32,
        parent: u32,
        /// It stays as a zombie; otherwise its parent collected it at once.
        zombie: bool,
        /// Living children that PID 1 took in.
        orphans: usize,
    },
    Waited {
        parent: u32,
        child: u32,
    },
    /// The parent has children, and none of them has exited.
    WaitBlocks,
    /// The process has no children at all.
    WaitAlone,
    /// A button pressed on a zombie.
    Dead,
    /// Exec or exit pressed on PID 1.
    Init,
}

/// The process table as a tree, to fork, exec, exit and wait in.
#[derive(Clone, Debug)]
pub struct ProcTree {
    /// In order of birth; PID 1 is first and never leaves.
    procs: Vec<Proc>,
    chosen: u32,
    next_pid: u32,
    /// PID 1 is a real init: it waits for every child it has or is given.
    /// Otherwise it is a program that waits only for what it started.
    init: bool,
    /// Statuses collected by a wait the owner pressed.
    reaped: usize,
    last: Event,
}

impl ProcTree {
    /// The most rows the drawing has room for, PID 1 among them.
    const ROOM: usize = 7;
    /// The deepest generation drawn (PID 1 is generation 0).
    const DEEPEST: usize = 3;
    /// What exec turns a process into, in turn.
    const PROGRAMS: [&'static str; 3] = ["python", "sleep", "bash"];

    /// `start` is `shell` (bash under systemd), `train` (a script with
    /// two workers) or `container` (PID 1 is a server that is no init).
    pub fn new(spec: &FigureSpec) -> Self {
        let born = |pid, ppid, program| Proc {
            pid,
            ppid,
            program,
            zombie: false,
            adopted: false,
        };
        let (procs, chosen, next_pid, init) = match spec.text("start", "shell") {
            "train" => (
                vec![
                    born(1, 0, "systemd"),
                    born(100, 1, "bash"),
                    born(101, 100, "python"),
                    born(102, 101, "python"),
                    born(103, 101, "python"),
                ],
                100,
                104,
                true,
            ),
            "container" => (
                vec![born(1, 0, "server"), born(7, 1, "sh"), born(8, 7, "sleep")],
                7,
                9,
                false,
            ),
            _ => (
                vec![born(1, 0, "systemd"), born(100, 1, "bash")],
                100,
                101,
                true,
            ),
        };
        Self {
            procs,
            chosen,
            next_pid,
            init,
            reaped: 0,
            last: Event::Start,
        }
    }

    fn get(&self, pid: u32) -> Option<&Proc> {
        self.procs.iter().find(|p| p.pid == pid)
    }

    fn the_chosen(&self) -> &Proc {
        self.get(self.chosen).unwrap_or(&self.procs[0])
    }

    /// How many generations below PID 1 a process is.
    fn generation(&self, pid: u32) -> usize {
        let mut at = pid;
        let mut depth = 0;
        while let Some(p) = self.get(at).filter(|p| p.pid != 1) {
            at = p.ppid;
            depth += 1;
        }
        depth
    }

    fn zombies(&self) -> usize {
        self.procs.iter().filter(|p| p.zombie).count()
    }

    /// Living processes whose parent died: PID 1 took them in.
    fn orphans(&self) -> usize {
        self.procs.iter().filter(|p| p.adopted && !p.zombie).count()
    }

    fn can_fork(&self) -> bool {
        let p = self.the_chosen();
        !p.zombie && self.procs.len() < Self::ROOM && self.generation(p.pid) < Self::DEEPEST
    }

    fn fork(&mut self) {
        let parent = self.the_chosen().clone();
        if parent.zombie {
            self.last = Event::Dead;
            return;
        }
        if !self.can_fork() {
            self.last = Event::Full;
            return;
        }
        let child = self.next_pid;
        self.next_pid += 1;
        self.procs.push(Proc {
            pid: child,
            ppid: parent.pid,
            program: parent.program,
            zombie: false,
            adopted: false,
        });
        self.chosen = child;
        self.last = Event::Forked {
            parent: parent.pid,
            child,
        };
    }

    fn exec(&mut self) {
        let me = self.the_chosen().clone();
        if me.zombie {
            self.last = Event::Dead;
            return;
        }
        if me.pid == 1 {
            self.last = Event::Init;
            return;
        }
        let at = Self::PROGRAMS.iter().position(|p| *p == me.program);
        let to = Self::PROGRAMS[at.map_or(0, |at| (at + 1) % Self::PROGRAMS.len())];
        if let Some(p) = self.procs.iter_mut().find(|p| p.pid == me.pid) {
            p.program = to;
        }
        self.last = Event::Exec {
            pid: me.pid,
            from: me.program,
            to,
        };
    }

    fn exit(&mut self) {
        let me = self.the_chosen().clone();
        if me.zombie {
            self.last = Event::Dead;
            return;
        }
        if me.pid == 1 {
            self.last = Event::Init;
            return;
        }
        // Its children go to PID 1. A real init collects at once those
        // that were zombies already.
        let init = self.init;
        let mut orphans = 0;
        self.procs.retain_mut(|p| {
            if p.ppid != me.pid {
                return true;
            }
            p.ppid = 1;
            p.adopted = true;
            if !p.zombie {
                orphans += 1;
            }
            !(p.zombie && init)
        });
        // Itself: a zombie until its parent waits. PID 1 waits at once
        // for a child it started, and a real init for any child.
        let collected = me.ppid == 1 && (init || !me.adopted);
        if collected {
            self.procs.retain(|p| p.pid != me.pid);
            self.chosen = 1;
        } else if let Some(p) = self.procs.iter_mut().find(|p| p.pid == me.pid) {
            p.zombie = true;
        }
        self.last = Event::Exited {
            pid: me.pid,
            parent: me.ppid,
            zombie: !collected,
            orphans,
        };
    }

    fn wait(&mut self) {
        let me = self.the_chosen().clone();
        if me.zombie {
            self.last = Event::Dead;
            return;
        }
        let mut children = self.procs.iter().filter(|p| p.ppid == me.pid);
        let Some(first) = children.next() else {
            self.last = Event::WaitAlone;
            return;
        };
        let dead = std::iter::once(first).chain(children).find(|p| p.zombie);
        let Some(child) = dead.map(|p| p.pid) else {
            self.last = Event::WaitBlocks;
            return;
        };
        self.procs.retain(|p| p.pid != child);
        self.reaped += 1;
        self.last = Event::Waited {
            parent: me.pid,
            child,
        };
    }

    /// Where each process is drawn: its generation, and its row counted
    /// in leaves from the top (a parent sits midway between its first
    /// and last child). With the number of leaves.
    fn layout(&self) -> (Vec<(u32, usize, f64)>, f64) {
        fn place(
            tree: &ProcTree,
            pid: u32,
            level: usize,
            next: &mut f64,
            out: &mut Vec<(u32, usize, f64)>,
        ) -> f64 {
            let children: Vec<u32> = tree
                .procs
                .iter()
                .filter(|p| p.ppid == pid)
                .map(|p| p.pid)
                .collect();
            let row = if children.is_empty() {
                *next += 1.0;
                *next - 1.0
            } else {
                let rows: Vec<f64> = children
                    .iter()
                    .map(|child| place(tree, *child, level + 1, next, out))
                    .collect();
                f64::midpoint(rows[0], rows[rows.len() - 1])
            };
            out.push((pid, level, row));
            row
        }
        let mut out = Vec::new();
        let mut leaves = 0.0;
        place(self, 1, 0, &mut leaves, &mut out);
        (out, leaves)
    }

    /// What a process's box says under its name.
    fn state(&self, p: &Proc) -> &'static str {
        match (p.pid == 1, p.zombie, p.adopted) {
            (true, _, _) if self.init => "init, reaps",
            (true, _, _) => "not an init",
            (_, true, _) => "zombie (Z)",
            (_, false, true) => "alive, orphan",
            (_, false, false) => "alive",
        }
    }

    /// The last event in a few words, for the drawing.
    fn headline(&self) -> String {
        match &self.last {
            Event::Start => "choose a process, then press a button".to_owned(),
            Event::Chosen => format!("PID {} is chosen", self.chosen),
            Event::Forked { parent, child } => {
                format!("fork: {parent} made {child}, a copy of itself")
            }
            Event::Full => "fork: no room left in this drawing".to_owned(),
            Event::Exec { pid, to, .. } => format!("exec: {pid} now runs {to}, still PID {pid}"),
            Event::Exited {
                pid,
                zombie,
                orphans,
                parent,
            } => match (*orphans, *zombie) {
                (0, true) => format!("exit: {pid} is a zombie until {parent} waits"),
                (0, false) => format!("exit: {pid} is gone, PID 1 collected it"),
                (n, _) => format!(
                    "exit: {pid} died, PID 1 took in {}",
                    counted(n, "orphan", "orphans")
                ),
            },
            Event::Waited { parent, child } => {
                format!("wait: {parent} collected the status of {child}")
            }
            Event::WaitBlocks => format!("wait: {} blocks until a child exits", self.chosen),
            Event::WaitAlone => format!("wait: {} has no child (ECHILD)", self.chosen),
            Event::Dead => format!("{} is a zombie: it runs no code", self.chosen),
            Event::Init => "PID 1 stays: all else would die with it".to_owned(),
        }
    }
}

impl Figure for ProcTree {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        const BOX: (f64, f64) = (88.0, 34.0);
        const ROW: f64 = 39.0;
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "parent → child, left to right · press a process to choose it",
        );
        let (placed, leaves) = self.layout();
        let top = 22.0 + (6.0 - leaves).max(0.0) * ROW / 2.0;
        let corner = |level: usize, row: f64| (3.0 + 102.0 * level as f64, top + row * ROW);
        let spot = |pid: u32| {
            placed
                .iter()
                .find(|(p, _, _)| *p == pid)
                .map(|(_, level, row)| corner(*level, *row))
        };
        for p in &self.procs {
            if let (Some((px, py)), Some((cx, cy))) = (spot(p.ppid), spot(p.pid)) {
                svg.wire(
                    (px + BOX.0, py + BOX.1 / 2.0),
                    (cx, cy + BOX.1 / 2.0),
                    "lf-line lf-thin",
                );
            }
        }
        for p in &self.procs {
            let Some((x, y)) = spot(p.pid) else { continue };
            let state = self.state(p);
            let kind = match (p.pid == 1, p.zombie, p.adopted) {
                (true, _, _) => "lf-c1",
                (_, true, _) => "lf-fill-bad",
                (_, false, true) => "lf-c4",
                (_, false, false) => "lf-box",
            };
            let class = if p.pid == self.chosen {
                format!("{kind} lf-chosen")
            } else {
                kind.to_owned()
            };
            let label = if p.pid == 1 {
                format!("PID 1, {}, {state}: choose it", p.program)
            } else {
                format!(
                    "PID {}, {}, {state}, child of {}: choose it",
                    p.pid, p.program, p.ppid
                )
            };
            svg.hit(&format!("proc:{}", p.pid), &label, |s| {
                s.rect((x, y, BOX.0, BOX.1), 6.0, &class);
                s.text((x + 7.0, y + 14.0), "lf-bold", &p.pid.to_string());
                s.text((x + 38.0, y + 14.0), "lf-mono lf-small", p.program);
                s.text(
                    (x + 7.0, y + 28.0),
                    if p.zombie {
                        "lf-small lf-bad"
                    } else {
                        "lf-small lf-muted"
                    },
                    state,
                );
            });
        }
        svg.text((200.0, 274.0), "lf-mid", &self.headline());
        svg.text(
            (200.0, 291.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} · {} · {}",
                counted(self.procs.len(), "process", "processes"),
                counted(self.zombies(), "zombie", "zombies"),
                counted(self.orphans(), "orphan", "orphans")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let p = self.the_chosen();
        let runs = !p.zombie;
        vec![
            button("fork", "fork", self.can_fork()),
            button("exec", "exec", runs && p.pid != 1),
            button("exit", "exit", runs && p.pid != 1),
            button("wait", "wait", runs),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(pid) = action.hit("proc:").and_then(|p| p.parse::<u32>().ok())
            && self.get(pid).is_some()
        {
            self.chosen = pid;
            self.last = Event::Chosen;
        }
        match action.pressed() {
            Some("fork") => self.fork(),
            Some("exec") => self.exec(),
            Some("exit") => self.exit(),
            Some("wait") => self.wait(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let chosen = self.the_chosen();
        let what = match &self.last {
            Event::Start | Event::Chosen => format!(
                "PID {} ({}) is chosen{}",
                chosen.pid,
                chosen.program,
                if chosen.pid == 1 {
                    String::new()
                } else {
                    format!(", a child of PID {}", chosen.ppid)
                }
            ),
            Event::Forked { parent, child } => format!(
                "fork copied PID {parent}: the child, PID {child}, runs the same program ({}) and is chosen now",
                chosen.program
            ),
            Event::Full => {
                "No fork here: this drawing has room for 7 processes and 4 generations".to_owned()
            }
            Event::Exec { pid, from, to } => format!(
                "exec replaced the program in PID {pid}: it ran {from} and now runs {to}, with the same PID and the same parent"
            ),
            Event::Exited {
                pid,
                parent,
                zombie,
                orphans,
            } => {
                let own = if *zombie {
                    format!(
                        "PID {pid} exited with status 0 and is a zombie until its parent, PID {parent}, calls wait"
                    )
                } else {
                    format!(
                        "PID {pid} exited with status 0 and its parent, PID 1, collected the status at once"
                    )
                };
                match *orphans {
                    0 => own,
                    n => format!(
                        "{own}; PID 1 took in the {} it left alive",
                        counted(n, "child", "children")
                    ),
                }
            }
            Event::Waited { parent, child } => format!(
                "wait gave PID {parent} the exit status of PID {child}, 0, and the kernel freed the row of {child}"
            ),
            Event::WaitBlocks => format!(
                "wait in PID {} would block: it has children, and none of them has exited",
                chosen.pid
            ),
            Event::WaitAlone => format!(
                "wait in PID {} fails at once with the error ECHILD: it has no children",
                chosen.pid
            ),
            Event::Dead => format!(
                "PID {} is a zombie and runs no code: only a wait by its parent, PID {}, removes it",
                chosen.pid, chosen.ppid
            ),
            Event::Init => {
                "PID 1 does not exec or exit here: when PID 1 ends, every process under it is killed"
                    .to_owned()
            }
        };
        format!(
            "{what}. The table holds {}, {} and {}.",
            counted(self.procs.len(), "process", "processes"),
            counted(self.zombies(), "zombie", "zombies"),
            counted(self.orphans(), "living orphan", "living orphans")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            let Ok(n) = want.parse::<usize>() else {
                return false;
            };
            match key {
                "zombies" => self.zombies() == n,
                "procs" => self.procs.len() == n,
                "reaped_min" => self.reaped >= n,
                "orphans_min" => self.orphans() >= n,
                _ => false,
            }
        })
    }
}

// One process and the signals sent to it.

/// What the kernel does with a signal the process has no say in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usual {
    Terminate,
    Core,
    Ignore,
    Continue,
    Stop,
}

impl Usual {
    fn name(self) -> &'static str {
        match self {
            Self::Terminate => "terminate",
            Self::Core => "terminate + core dump",
            Self::Ignore => "ignore",
            Self::Continue => "continue",
            Self::Stop => "stop",
        }
    }
}

/// A signal: its number on Linux, its name without SIG, its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sig {
    n: u8,
    name: &'static str,
    default: Usual,
}

/// The signals of the lesson, by number (as on Linux for x86 and ARM).
const SIGS: [Sig; 9] = [
    Sig {
        n: 1,
        name: "HUP",
        default: Usual::Terminate,
    },
    Sig {
        n: 2,
        name: "INT",
        default: Usual::Terminate,
    },
    Sig {
        n: 9,
        name: "KILL",
        default: Usual::Terminate,
    },
    Sig {
        n: 11,
        name: "SEGV",
        default: Usual::Core,
    },
    Sig {
        n: 13,
        name: "PIPE",
        default: Usual::Terminate,
    },
    Sig {
        n: 15,
        name: "TERM",
        default: Usual::Terminate,
    },
    Sig {
        n: 17,
        name: "CHLD",
        default: Usual::Ignore,
    },
    Sig {
        n: 18,
        name: "CONT",
        default: Usual::Continue,
    },
    Sig {
        n: 19,
        name: "STOP",
        default: Usual::Stop,
    },
];

/// The status a shell reports for a process killed by signal `n`.
pub fn status_of_signal(n: u8) -> u32 {
    128 + u32::from(n)
}

/// The signal behind an exit status, when the status says there was one.
pub fn signal_of_status(status: u32) -> Option<u8> {
    status
        .checked_sub(128)
        .filter(|n| (1..=64).contains(n))
        .and_then(|n| u8::try_from(n).ok())
}

/// Where the signalled process is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    Running,
    Stopped,
    /// Its handler ran, and it saved its work and left with status 0.
    Left,
    /// The signal of this number ended it.
    Killed(u8),
}

/// One process, its dispositions, and whatever signal is sent to it.
#[derive(Clone, Debug)]
pub struct Signals {
    /// It has installed a handler for INT and for TERM.
    handler: bool,
    run: Run,
    /// Signals that arrived while it was stopped, lowest number first.
    pending: Vec<u8>,
    /// The signal sent last.
    sent: Option<u8>,
    /// What that did: in a few words, and in a sentence.
    brief: String,
    told: String,
}

impl Signals {
    const PID: u32 = 4242;

    /// `handler` starts it with handlers installed, `stopped` in state T.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            handler: spec.flag("handler"),
            run: Run::Running,
            pending: Vec::new(),
            sent: None,
            brief: String::new(),
            told: String::new(),
        };
        me.start();
        if spec.flag("stopped") {
            me.run = Run::Stopped;
        }
        me
    }

    fn start(&mut self) {
        self.run = Run::Running;
        self.pending.clear();
        self.sent = None;
        self.brief = format!("press a row to send that signal to {}", Self::PID);
        self.told = "No signal sent yet".to_owned();
    }

    /// Whether the process itself decides what `sig` does.
    fn handled(&self, sig: Sig) -> bool {
        self.handler && matches!(sig.n, 2 | 15)
    }

    fn fixed(sig: Sig) -> bool {
        matches!(sig.n, 9 | 19)
    }

    /// The exit status its parent reads, once it is gone.
    fn status(&self) -> Option<u32> {
        match self.run {
            Run::Left => Some(0),
            Run::Killed(n) => Some(status_of_signal(n)),
            Run::Running | Run::Stopped => None,
        }
    }

    /// Acts on `sig` in a running process: what happened, short and long.
    fn deliver(&mut self, sig: Sig) -> (String, String) {
        let name = format!("SIG{} ({})", sig.name, sig.n);
        if self.handled(sig) {
            self.run = Run::Left;
            return (
                "handler ran: saved, exit 0".to_owned(),
                format!(
                    "{name} has a handler here: it ran, and the script saved its work and left by itself with exit status 0"
                ),
            );
        }
        let why = if Self::fixed(sig) {
            "cannot be caught or ignored"
        } else {
            "has its default action here"
        };
        match sig.default {
            Usual::Terminate | Usual::Core => {
                self.run = Run::Killed(sig.n);
                let status = status_of_signal(sig.n);
                let core = if sig.default == Usual::Core {
                    " and wrote a core dump"
                } else {
                    ""
                };
                (
                    format!("terminated: {status}"),
                    format!(
                        "{name} {why}: the kernel ended the process{core}, and its parent reads exit status 128 + {} = {status}",
                        sig.n
                    ),
                )
            }
            Usual::Stop => {
                self.run = Run::Stopped;
                (
                    "stopped until CONT".to_owned(),
                    format!(
                        "{name} {why}: the process is stopped, state T, and gets no CPU until SIGCONT"
                    ),
                )
            }
            Usual::Continue => (
                "nothing: it was not stopped".to_owned(),
                format!(
                    "{name} continues a stopped process, and this one is running: nothing changes"
                ),
            ),
            Usual::Ignore => (
                "ignored by default".to_owned(),
                format!("{name} is ignored by default: nothing happens"),
            ),
        }
    }

    fn send(&mut self, n: u8) {
        let Some(sig) = SIGS.iter().copied().find(|s| s.n == n) else {
            return;
        };
        self.sent = Some(n);
        let name = format!("SIG{} ({})", sig.name, sig.n);
        let (brief, told) = match (self.run, self.status()) {
            (_, Some(status)) => (
                "no such process: start it again".to_owned(),
                format!(
                    "kill fails with \"No such process\": PID {} ended with exit status {status}",
                    Self::PID
                ),
            ),
            (Run::Stopped, _) => match sig.n {
                9 => self.deliver(sig),
                19 => (
                    "it is stopped already".to_owned(),
                    format!("{name} changes nothing: the process is stopped already"),
                ),
                18 => self.resume(),
                _ if sig.default == Usual::Ignore => (
                    "ignored by default".to_owned(),
                    format!("{name} is ignored by default: nothing happens"),
                ),
                _ => {
                    if !self.pending.contains(&n) {
                        self.pending.push(n);
                        self.pending.sort_unstable();
                    }
                    (
                        "pending: a stopped process runs nothing".to_owned(),
                        format!(
                            "{name} is kept pending: a stopped process runs nothing, not even a default action, until SIGCONT"
                        ),
                    )
                }
            },
            _ => self.deliver(sig),
        };
        self.brief = format!("{} → {brief}", sig.name);
        self.told = told;
    }

    /// SIGCONT to a stopped process: it runs again, and what was pending
    /// is delivered at once.
    fn resume(&mut self) -> (String, String) {
        self.run = Run::Running;
        let waiting: Vec<u8> = std::mem::take(&mut self.pending);
        let mut brief = "running again".to_owned();
        let mut told = "SIGCONT (18) set the process running again".to_owned();
        for n in waiting {
            if self.run != Run::Running {
                break;
            }
            if let Some(sig) = SIGS.iter().copied().find(|s| s.n == n) {
                let (short, long) = self.deliver(sig);
                brief = format!("running, then {}: {short}", sig.name);
                told = format!("{told}, and what was pending was delivered at once: {long}");
            }
        }
        (brief, told)
    }

    fn state_line(&self) -> String {
        match (self.run, self.status()) {
            (Run::Running, _) => "state R: running".to_owned(),
            (Run::Stopped, _) if self.pending.is_empty() => "state T: stopped".to_owned(),
            (Run::Stopped, _) => format!(
                "state T: stopped · pending: {}",
                self.pending
                    .iter()
                    .filter_map(|n| SIGS.iter().find(|s| s.n == *n))
                    .map(|s| s.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            (_, Some(status)) => match signal_of_status(status) {
                Some(n) => format!("gone · exit status {status} = 128 + {n}"),
                None => format!("gone · exit status {status}: it left by itself"),
            },
            (Run::Left | Run::Killed(_), None) => String::new(),
        }
    }
}

impl Figure for Signals {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let class = match self.run {
            Run::Running => "lf-c2",
            Run::Stopped => "lf-fill-warn",
            Run::Left => "lf-fill-good",
            Run::Killed(_) => "lf-fill-bad",
        };
        svg.rect((4.0, 4.0, 392.0, 44.0), 6.0, class);
        svg.text(
            (14.0, 22.0),
            "lf-bold",
            &format!("PID {} · python train.py", Self::PID),
        );
        svg.text(
            (386.0, 22.0),
            "lf-end lf-small",
            if self.handler {
                "handlers: INT, TERM"
            } else {
                "no handlers"
            },
        );
        svg.text((14.0, 40.0), "", &self.state_line());
        for (x, class, title) in [
            (28.0, "lf-end lf-tiny lf-muted", "no."),
            (36.0, "lf-tiny lf-muted", "signal"),
            (98.0, "lf-tiny lf-muted", "default action"),
            (238.0, "lf-tiny lf-muted", "in this process"),
        ] {
            svg.text((x, 63.0), class, title);
        }
        for (i, sig) in SIGS.iter().copied().enumerate() {
            let y = 68.0 + 22.0 * i as f64;
            let (how, tone) = if Self::fixed(sig) {
                ("cannot be changed", "lf-small lf-bold")
            } else if self.handled(sig) {
                ("handler: save, exit 0", "lf-small lf-accent")
            } else {
                ("default action", "lf-small lf-muted")
            };
            let label = format!(
                "Send SIG{}, number {}: by default {}, in this process {how}",
                sig.name,
                sig.n,
                sig.default.name()
            );
            svg.hit(&format!("send:{}", sig.n), &label, |s| {
                s.rect(
                    (4.0, y, 392.0, 20.0),
                    4.0,
                    if self.sent == Some(sig.n) {
                        "lf-bit lf-chosen"
                    } else {
                        "lf-bit"
                    },
                );
                s.text(
                    (28.0, y + 14.0),
                    "lf-end lf-mono lf-small",
                    &sig.n.to_string(),
                );
                s.text(
                    (36.0, y + 14.0),
                    "lf-mono lf-small lf-bold",
                    &format!("SIG{}", sig.name),
                );
                s.text((98.0, y + 14.0), "lf-small", sig.default.name());
                s.text((238.0, y + 14.0), tone, how);
            });
        }
        svg.text((200.0, 287.0), "lf-mid", &self.brief);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("handler", "Handler for INT and TERM", self.handler),
            button("restart", "Start it again", self.status().is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(n) = action.hit("send:").and_then(|n| n.parse::<u8>().ok()) {
            self.send(n);
        }
        match action.pressed() {
            Some("handler") => {
                self.handler = !self.handler;
                // A handler is installed by a process that runs: one
                // that is gone is started afresh.
                if self.status().is_some() {
                    self.start();
                }
            }
            Some("restart") => self.start(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let handlers = if self.handler {
            "with handlers for INT and TERM"
        } else {
            "with no handlers"
        };
        let state = match (self.run, self.status()) {
            (Run::Running, _) => "is running".to_owned(),
            (Run::Stopped, _) => format!(
                "is stopped with {}",
                counted(self.pending.len(), "signal pending", "signals pending")
            ),
            (_, status) => format!("is gone, exit status {}", status.unwrap_or(0)),
        };
        format!("{}. PID {}, {handlers}, {state}.", self.told, Self::PID)
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "status" => want.parse().ok() == self.status() && self.status().is_some(),
            "state" => {
                want == match self.run {
                    Run::Running => "running",
                    Run::Stopped => "stopped",
                    Run::Left | Run::Killed(_) => "gone",
                }
            }
            "pending" => want.parse() == Ok(self.pending.len()),
            "handler" => (want == "1") == self.handler,
            _ => false,
        })
    }
}

// A job between a scheduler's TERM and its KILL.

/// How the cancelled job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// No handler: SIGTERM's default action, at once.
    Terminated,
    /// The handler's save finished inside the grace period.
    Saved,
    /// The grace period ran out first.
    Killed,
}

impl End {
    fn status(self) -> u32 {
        match self {
            Self::Saved => 0,
            Self::Terminated => status_of_signal(15),
            Self::Killed => status_of_signal(9),
        }
    }
}

/// A training job that a scheduler cancels: TERM, a grace period, KILL.
#[derive(Clone, Debug)]
pub struct Grace {
    /// The job has a TERM handler that saves a checkpoint.
    handler: bool,
    /// How long the save takes, and how long the scheduler waits, in
    /// seconds.
    save: u32,
    grace: u32,
    /// Seconds since the TERM, once the job is cancelled.
    at: Option<u32>,
    end: Option<End>,
}

impl Grace {
    const SAVE: (u32, u32) = (5, 60);
    const GRACE: (u32, u32) = (10, 90);

    /// `handler` gives the job its handler; `save` and `grace` are in
    /// seconds.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            handler: spec.flag("handler"),
            save: whole(spec, "save", 45, Self::SAVE) / 5 * 5,
            grace: whole(spec, "grace", 30, Self::GRACE) / 10 * 10,
            at: None,
            end: None,
        }
    }

    fn fresh(&mut self) {
        self.at = None;
        self.end = None;
    }

    /// Whether the save, started at the TERM, ends before the KILL.
    fn in_time(&self) -> bool {
        self.save <= self.grace
    }

    /// One second passes.
    fn second(&mut self) {
        let (Some(at), None) = (self.at, self.end) else {
            return;
        };
        let now = at + 1;
        self.at = Some(now);
        if self.in_time() && now >= self.save {
            self.end = Some(End::Saved);
        } else if now >= self.grace {
            self.end = Some(End::Killed);
        }
    }

    fn cancel(&mut self) {
        if self.end.is_some() {
            self.fresh();
        } else if self.at.is_none() {
            self.at = Some(0);
            if !self.handler {
                self.end = Some(End::Terminated);
            }
        }
    }

    /// The outcome in a few words, and the reason under it.
    fn verdict(&self) -> (String, String) {
        let (save, grace) = (self.save, self.grace);
        match (self.end, self.at) {
            (Some(End::Saved), _) => (
                "exit status 0: checkpoint saved".to_owned(),
                if save == grace {
                    "the save ended just as the KILL was due".to_owned()
                } else {
                    format!("the save ended {} s before the KILL was due", grace - save)
                },
            ),
            (Some(End::Killed), _) => (
                "exit status 137: checkpoint lost".to_owned(),
                format!(
                    "137 = 128 + 9: KILL came {} s before the save would have ended",
                    save - grace
                ),
            ),
            (Some(End::Terminated), _) => (
                "exit status 143: nothing saved".to_owned(),
                "143 = 128 + 15: SIGTERM's default action ended the job".to_owned(),
            ),
            (None, Some(at)) => (
                format!(
                    "{at} s after TERM: {} s of grace left",
                    grace - at.min(grace)
                ),
                format!("the handler set its flag; the save takes {save} s"),
            ),
            (None, None) => (
                "the job is running".to_owned(),
                if self.handler {
                    format!(
                        "TERM handler installed · the save takes {save} s · KILL after {grace} s"
                    )
                } else {
                    format!("no TERM handler · the save would take {save} s · KILL after {grace} s")
                },
            ),
        }
    }
}

impl Figure for Grace {
    fn size(&self) -> (u32, u32) {
        (400, 204)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The axis runs a little past whichever comes last.
        let span = self.grace.max(self.save).div_ceil(10) * 10 + 10;
        // It starts far enough in for TERM to be centred under its mark.
        let x = |second: u32| 18.0 + 368.0 * f64::from(second) / f64::from(span);
        let (term, kill) = (x(0), x(self.grace));
        // The two rows: what the scheduler does, and what the job does.
        const ROWS: [f64; 2] = [19.0, 63.0];
        svg.text(
            (term, 13.0),
            "lf-small",
            &format!("scheduler: SIGTERM now, SIGKILL {} s later", self.grace),
        );
        svg.rect((term, ROWS[0], kill - term, 20.0), 4.0, "lf-soft");
        if self.handler {
            svg.text(
                (term, 57.0),
                "lf-small",
                &format!("your job: its handler saves a checkpoint, {} s", self.save),
            );
            let done = self.at.unwrap_or(0).min(self.save).min(self.grace);
            svg.rect((term, ROWS[1], x(self.save) - term, 20.0), 4.0, "lf-box");
            if done > 0 {
                let fill = match self.end {
                    Some(End::Saved) => "lf-fill-good",
                    Some(End::Killed) => "lf-fill-bad",
                    _ => "lf-fill-accent",
                };
                svg.rect((term, ROWS[1], x(done) - term, 20.0), 4.0, fill);
            }
        } else {
            svg.text(
                (term, 57.0),
                "lf-small",
                "your job: no handler, so SIGTERM ends it at once",
            );
            if self.end == Some(End::Terminated) {
                svg.rect((term, ROWS[1], 6.0, 20.0), 2.0, "lf-fill-bad");
            }
        }
        // The marks cross the rows and leave the captions clear.
        for top in ROWS {
            svg.line((term, top - 2.0), (term, top + 22.0), "lf-line");
            svg.line((kill, top - 2.0), (kill, top + 22.0), "lf-bad-line");
            if let Some(at) = self.at.filter(|at| *at > 0 && self.handler) {
                let now = x(at.min(span));
                svg.line((now, top - 2.0), (now, top + 22.0), "lf-accent-line");
            }
        }
        svg.line((term, 92.0), (x(span), 92.0), "lf-line lf-thin");
        for second in (0..=span).step_by(10) {
            svg.line((x(second), 92.0), (x(second), 96.0), "lf-line lf-thin");
            let label = if second == span {
                format!("{second} s")
            } else {
                second.to_string()
            };
            svg.text((x(second), 107.0), "lf-mid lf-tiny lf-muted", &label);
        }
        // Its mark is at the left edge: the label is moved in a little.
        svg.text((term + 4.0, 122.0), "lf-mid lf-small lf-bold", "TERM");
        svg.text((kill, 122.0), "lf-mid lf-small lf-bold lf-bad", "KILL");
        let (verdict, reason) = self.verdict();
        let tone = match self.end {
            Some(End::Saved) => "lf-mid lf-big lf-good",
            Some(_) => "lf-mid lf-big lf-bad",
            None => "lf-mid lf-big",
        };
        svg.text((200.0, 152.0), tone, &verdict);
        svg.text((200.0, 174.0), "lf-mid lf-small", &reason);
        svg.text(
            (200.0, 194.0),
            "lf-mid lf-small lf-muted",
            "Slurm and Kubernetes wait 30 s by default, docker stop 10 s",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("handler", "TERM handler that saves", self.handler),
            slider(
                "save",
                "Saving a checkpoint takes",
                (f64::from(Self::SAVE.0), f64::from(Self::SAVE.1), 5.0),
                f64::from(self.save),
                format!("{} s", self.save),
            ),
            slider(
                "grace",
                "Grace period",
                (f64::from(Self::GRACE.0), f64::from(Self::GRACE.1), 10.0),
                f64::from(self.grace),
                format!("{} s", self.grace),
            ),
            button(
                "cancel",
                match (self.end, self.at) {
                    (Some(_), _) => "Start the job again",
                    (None, Some(_)) => "Cancelling…",
                    (None, None) => "Cancel the job",
                },
                self.end.is_some() || self.at.is_none(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        #[allow(clippy::cast_sign_loss)]
        let seconds = |value: f64, (min, max): (u32, u32), step: u32| {
            let min = i32::try_from(min).unwrap_or(0);
            let max = i32::try_from(max).unwrap_or(i32::MAX);
            (stop(value, min, max) as u32) / step * step
        };
        if let Some(value) = action.set("save") {
            self.save = seconds(value, Self::SAVE, 5);
            self.fresh();
        }
        if let Some(value) = action.set("grace") {
            self.grace = seconds(value, Self::GRACE, 10);
            self.fresh();
        }
        match action {
            Action::Press(id) if id == "handler" => {
                self.handler = !self.handler;
                self.fresh();
            }
            Action::Press(id) if id == "cancel" => self.cancel(),
            Action::Tick => self.second(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (verdict, reason) = self.verdict();
        let job = if self.handler {
            format!("a TERM handler whose save takes {} s", self.save)
        } else {
            "no TERM handler".to_owned()
        };
        format!(
            "A job with {job}, and a scheduler that sends KILL {} s after TERM: {verdict} ({reason}).",
            self.grace
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "saved" => (want == "1") == (self.end == Some(End::Saved)),
            "done" => (want == "1") == self.end.is_some(),
            "status" => self.end.is_some_and(|end| want.parse() == Ok(end.status())),
            "handler" => (want == "1") == self.handler,
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.at.is_some() && self.end.is_none()).then_some(120)
    }
}

// The scheduler.

/// The kernel's weight for each nice value, −20 first
/// (`sched_prio_to_weight` in `kernel/sched/core.c`): each step is a
/// factor of about 1.25.
const WEIGHTS: [u32; 40] = [
    88761, 71755, 56483, 46273, 36291, 29154, 23254, 18705, 14949, 11916, 9548, 7620, 6100, 4904,
    3906, 3121, 2501, 1991, 1586, 1277, 1024, 820, 655, 526, 423, 335, 272, 215, 172, 137, 110, 87,
    70, 56, 45, 36, 29, 23, 18, 15,
];

/// The weight of a task at `nice` (−20 to 19).
pub fn weight(nice: i32) -> u32 {
    let at = usize::try_from(nice.clamp(-20, 19) + 20).unwrap_or(20);
    WEIGHTS[at]
}

/// What a task spends its time on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Computes whenever it has a core.
    Cpu,
    /// Runs one slice, then waits on a disk: uninterruptible, state D.
    Disk,
    /// Runs one slice, then waits on a socket: state S.
    Net,
    /// Never wants a core.
    Sleep,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Cpu, Self::Disk, Self::Net, Self::Sleep];

    fn key(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Disk => "disk",
            Self::Net => "net",
            Self::Sleep => "sleep",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU-bound",
            Self::Disk => "waits on disk",
            Self::Net => "waits on network",
            Self::Sleep => "asleep",
        }
    }

    /// The name in the room a task's box has.
    fn short(self) -> &'static str {
        match self {
            Self::Cpu => "CPU-bound",
            Self::Disk => "disk I/O",
            Self::Net => "network I/O",
            Self::Sleep => "asleep",
        }
    }

    fn blocks(self) -> bool {
        matches!(self, Self::Disk | Self::Net)
    }
}

/// One of the three tasks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Task {
    nice: i32,
    kind: Kind,
}

/// What a task is doing during one time slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// On a core.
    Run,
    /// Runnable, and waiting for a core.
    Ready,
    /// In uninterruptible sleep.
    Disk,
    /// Asleep, and not counted in the load.
    Asleep,
}

/// How many slices a task that blocks waits for its I/O.
const WAIT: usize = 4;
/// The slices the drawing shows, and the slices the numbers are taken
/// over.
const SHOWN: usize = 36;
const WINDOW: usize = 1200;
const NAMES: [&str; 3] = ["A", "B", "C"];

/// Who runs in each of `ticks` time slices on `cores` cores. In every
/// slice the runnable tasks that have had the least, by weight, get the
/// cores: each slice a task runs adds 1024 ÷ its weight to its account
/// (the kernel calls it virtual runtime).
fn simulate(tasks: &[Task; 3], cores: usize, ticks: usize) -> Vec<[Slot; 3]> {
    let mut account = [0_u64; 3];
    // The slice in which a task that blocked is runnable again.
    let mut wakes = [0_usize; 3];
    let mut away = [false; 3];
    // When each last had a core: of equals, the longest wait goes first.
    let mut ran = [0_usize; 3];
    let mut out = Vec::with_capacity(ticks);
    for tick in 0..ticks {
        let ready: [bool; 3] =
            std::array::from_fn(|i| tasks[i].kind != Kind::Sleep && wakes[i] <= tick);
        // A task that wakes gets no credit for the time it was away: its
        // account is brought up to the least of those in the queue.
        let floor = (0..3)
            .filter(|i| ready[*i] && !away[*i])
            .map(|i| account[i])
            .min();
        for i in 0..3 {
            if ready[i] && away[i] {
                away[i] = false;
                account[i] = account[i].max(floor.unwrap_or(0));
            }
        }
        let mut queue: Vec<usize> = (0..3).filter(|i| ready[*i]).collect();
        queue.sort_by_key(|i| (account[*i], ran[*i], *i));
        let mut slots: [Slot; 3] = std::array::from_fn(|i| match tasks[i].kind {
            _ if ready[i] => Slot::Ready,
            Kind::Disk => Slot::Disk,
            _ => Slot::Asleep,
        });
        for i in queue.into_iter().take(cores) {
            slots[i] = Slot::Run;
            account[i] += (1024 << 16) / u64::from(weight(tasks[i].nice));
            ran[i] = tick + 1;
            if tasks[i].kind.blocks() {
                wakes[i] = tick + 1 + WAIT;
                away[i] = true;
            }
        }
        out.push(slots);
    }
    out
}

/// What a long run comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Outcome {
    /// The slices each task ran, out of [`WINDOW`].
    runs: [usize; 3],
    /// The average number of tasks runnable or in uninterruptible sleep.
    load: f64,
    /// The share of the cores' time that nobody used, from 0 to 1.
    idle: f64,
}

/// Three tasks sharing one or two cores by weight.
#[derive(Clone, Debug)]
pub struct Sched {
    tasks: [Task; 3],
    cores: usize,
    /// The task the nice slider and the kind control act on.
    chosen: usize,
}

impl Sched {
    /// `cores` is 1 or 2; `a`, `b`, `c` are the nice values; `ka`, `kb`,
    /// `kc` what each spends its time on (`cpu`, `disk`, `net`, `sleep`);
    /// `task` is the one chosen (0 to 2).
    pub fn new(spec: &FigureSpec) -> Self {
        let task = |nice: &str, kind: &str| Task {
            nice: i32::try_from(spec.whole(nice, 0).clamp(-20, 19)).unwrap_or(0),
            kind: Kind::ALL
                .into_iter()
                .find(|k| k.key() == spec.text(kind, "cpu"))
                .unwrap_or(Kind::Cpu),
        };
        Self {
            tasks: [task("a", "ka"), task("b", "kb"), task("c", "kc")],
            cores: whole(spec, "cores", 1, (1, 2)) as usize,
            chosen: whole(spec, "task", 0, (0, 2)) as usize,
        }
    }

    fn outcome(&self) -> Outcome {
        let slices = simulate(&self.tasks, self.cores, WINDOW);
        let mut runs = [0; 3];
        let mut in_load = 0;
        for slots in &slices {
            for (i, slot) in slots.iter().enumerate() {
                if *slot == Slot::Run {
                    runs[i] += 1;
                }
                if *slot != Slot::Asleep {
                    in_load += 1;
                }
            }
        }
        let used: usize = runs.iter().sum();
        Outcome {
            runs,
            load: in_load as f64 / WINDOW as f64,
            idle: 1.0 - used as f64 / (self.cores * WINDOW) as f64,
        }
    }

    /// A task's CPU time as `top` shows it: a percentage of one core.
    fn percent(runs: usize) -> String {
        format!("{:.0}%", (100.0 * runs as f64 / WINDOW as f64).round())
    }

    fn cores_name(&self) -> &'static str {
        if self.cores == 1 { "1 core" } else { "2 cores" }
    }
}

impl Figure for Sched {
    fn size(&self) -> (u32, u32) {
        (400, 212)
    }

    fn draw(&self) -> String {
        const CELL: f64 = 7.5;
        const LEFT: f64 = 76.0;
        const TINT: [&str; 3] = ["lf-c1", "lf-c2", "lf-c4"];
        let mut svg = Svg::new();
        let outcome = self.outcome();
        let slices = simulate(&self.tasks, self.cores, SHOWN);
        svg.text(
            (LEFT, 13.0),
            "lf-small lf-muted",
            &format!("one column = one time slice, on {}", self.cores_name()),
        );
        svg.text((396.0, 13.0), "lf-end lf-small lf-muted", "of a core");
        for (i, task) in self.tasks.iter().enumerate() {
            let y = 20.0 + 34.0 * i as f64;
            let label = format!(
                "Task {}, nice {}, {}: choose it",
                NAMES[i],
                minus(i64::from(task.nice)),
                task.kind.name()
            );
            svg.hit(&format!("task:{i}"), &label, |s| {
                s.rect(
                    (2.0, y, 70.0, 28.0),
                    5.0,
                    if i == self.chosen {
                        "lf-bit lf-chosen"
                    } else {
                        "lf-bit"
                    },
                );
                s.text((8.0, y + 13.0), "lf-bold", NAMES[i]);
                s.text(
                    (22.0, y + 13.0),
                    "lf-small",
                    &format!("nice {}", minus(i64::from(task.nice))),
                );
                s.text((8.0, y + 24.0), "lf-tiny lf-muted", task.kind.short());
            });
            for (tick, slots) in slices.iter().enumerate() {
                let x = LEFT + CELL * tick as f64;
                match slots[i] {
                    Slot::Run => {
                        svg.rect((x + 0.75, y, CELL - 1.5, 28.0), 1.5, TINT[i]);
                    }
                    Slot::Ready => {
                        svg.rect((x + 0.75, y, CELL - 1.5, 28.0), 1.5, "lf-soft");
                    }
                    Slot::Disk => {
                        svg.rect((x + 0.75, y + 17.0, CELL - 1.5, 11.0), 1.5, "lf-fill-warn");
                    }
                    Slot::Asleep => {
                        svg.line((x + 1.0, y + 27.5), (x + CELL - 1.0, y + 27.5), "lf-rule");
                    }
                }
            }
            svg.text(
                (396.0, y + 20.0),
                "lf-end lf-big",
                &Self::percent(outcome.runs[i]),
            );
        }
        // The tasks the load counts in each slice: runnable or in D.
        svg.text((8.0, 134.0), "lf-small lf-muted", "in the load");
        for (tick, slots) in slices.iter().enumerate() {
            let in_load = slots.iter().filter(|s| **s != Slot::Asleep).count();
            svg.text(
                (LEFT + CELL * (tick as f64 + 0.5), 134.0),
                "lf-mid lf-mono lf-tiny",
                &in_load.to_string(),
            );
        }
        svg.text(
            (200.0, 160.0),
            "lf-mid lf-big",
            &format!(
                "load average {:.2} · CPUs {:.0}% idle",
                outcome.load,
                (outcome.idle * 100.0).round()
            ),
        );
        svg.text(
            (200.0, 184.0),
            "lf-mid lf-small lf-muted",
            "tall and coloured: on a core · tall and faint: runnable, waiting",
        );
        svg.text(
            (200.0, 200.0),
            "lf-mid lf-small lf-muted",
            "short box: waiting on disk (D) · line: asleep (S)",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let task = self.tasks[self.chosen];
        let name = NAMES[self.chosen];
        let kind = Kind::ALL.iter().position(|k| *k == task.kind).unwrap_or(0);
        vec![
            pick("task", "Task", &NAMES, self.chosen),
            slider(
                "nice",
                &format!("Nice value of {name}"),
                (-20.0, 19.0, 1.0),
                f64::from(task.nice),
                minus(i64::from(task.nice)),
            ),
            pick(
                "kind",
                &format!("{name} spends its time on"),
                &["CPU", "Disk I/O", "Network", "Sleep"],
                kind,
            ),
            pick("cores", "Cores", &["1 core", "2 cores"], self.cores - 1),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(task) = action.picked("task") {
            self.chosen = task.min(2);
        }
        if let Some(task) = action.hit("task:").and_then(|t| t.parse::<usize>().ok())
            && task < 3
        {
            self.chosen = task;
        }
        if let Some(nice) = action.set("nice") {
            self.tasks[self.chosen].nice = stop(nice, -20, 19);
        }
        if let Some(kind) = action.picked("kind") {
            self.tasks[self.chosen].kind = Kind::ALL[kind.min(Kind::ALL.len() - 1)];
        }
        if let Some(cores) = action.picked("cores") {
            self.cores = cores.min(1) + 1;
        }
    }

    fn readout(&self) -> String {
        let outcome = self.outcome();
        let tasks: Vec<String> = self
            .tasks
            .iter()
            .enumerate()
            .map(|(i, task)| {
                if task.kind == Kind::Sleep {
                    format!("{} is asleep", NAMES[i])
                } else {
                    format!(
                        "{} (nice {}, {}) gets {} of a core",
                        NAMES[i],
                        minus(i64::from(task.nice)),
                        task.kind.name(),
                        Self::percent(outcome.runs[i])
                    )
                }
            })
            .collect();
        format!(
            "On {}: {}, {} and {}; the CPUs are {:.0}% idle and the load average settles at {:.2}.",
            self.cores_name(),
            tasks[0],
            tasks[1],
            tasks[2],
            (outcome.idle * 100.0).round(),
            outcome.load
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let outcome = self.outcome();
        let kind = |i: usize, want: &str| self.tasks[i].kind.key() == want;
        let number = |want: &str| want.parse::<f64>().ok();
        all_wanted(goal, |key, want| match key {
            // A's CPU time over B's, to within 0.15.
            "a_over_b" => number(want).is_some_and(|ratio| {
                outcome.runs[1] > 0
                    && (outcome.runs[0] as f64 / outcome.runs[1] as f64 - ratio).abs() <= 0.15
            }),
            "kind_a" => kind(0, want),
            "kind_b" => kind(1, want),
            "kind_c" => kind(2, want),
            "cores" => want.parse() == Ok(self.cores),
            "load_min" => number(want).is_some_and(|least| outcome.load >= least - 1e-9),
            "load_max" => number(want).is_some_and(|most| outcome.load <= most + 1e-9),
            "idle_min" => number(want).is_some_and(|least| outcome.idle * 100.0 >= least - 1e-9),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The number a question of the lesson asks for, and its tolerance.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        let id = format!("linux.processes.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number {
                value, tolerance, ..
            }) => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.processes.{key}");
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

    /// The share of a core, from 0 to 1, that a task at `nice` gets when
    /// it competes with tasks at `others` and all want the core all the
    /// time.
    fn share(nice: i32, others: &[i32]) -> f64 {
        let all: u32 = others.iter().map(|n| weight(*n)).sum::<u32>() + weight(nice);
        f64::from(weight(nice)) / f64::from(all)
    }

    /// Plays a figure until it stops by itself.
    fn play(figure: &mut dyn Figure) -> u32 {
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 1000, "it never stops");
        }
        ticks
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = processes();
        assert_eq!(lesson.id, "linux.processes");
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
        // Never more than two texts in a row, and it ends on the summary.
        let mut texts = 0;
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row");
            if let Step::Text { body } | Step::Do { body } = step {
                assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                assert!(!body.contains('—'), "an em dash");
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("it does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: system calls"));
        // Every figure is one of this file's.
        let figures: std::collections::BTreeSet<String> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures.into_iter().collect::<Vec<_>>(),
            ["ps-grace", "ps-sched", "ps-signal", "ps-tree"]
        );
    }

    #[test]
    fn the_numbers_in_the_text_are_right() {
        let lesson = processes();
        // Exit statuses of deaths by signal, and back.
        assert_eq!(status_of_signal(2), 130);
        assert_eq!(status_of_signal(9), 137);
        assert_eq!(status_of_signal(15), 143);
        assert_eq!(signal_of_status(139), Some(11));
        assert_eq!(signal_of_status(7), None);
        let (signal, _) = asked(&lesson, "status139");
        assert_eq!(signal_of_status(139).map(f64::from), Some(signal));
        assert_eq!(
            SIGS.iter().find(|s| s.name == "SEGV").map(|s| s.n),
            Some(11)
        );

        // The weights the text lists, and a step of about 1.25.
        for (nice, listed) in [
            (-5, 3121),
            (0, 1024),
            (1, 820),
            (3, 526),
            (5, 335),
            (19, 15),
        ] {
            assert_eq!(weight(nice), listed);
        }
        for pair in WEIGHTS.windows(2) {
            let step = f64::from(pair[0]) / f64::from(pair[1]);
            assert!((1.15..=1.3).contains(&step), "{step}");
        }
        // One step apart: 55.5% against 44.5%.
        assert!((share(0, &[1]) - 0.555).abs() < 0.001);
        assert!((share(1, &[0]) - 0.445).abs() < 0.001);
        // Three steps are about a factor of two, whatever the level.
        assert!((1.25_f64.powi(3) - 1.95).abs() < 0.01);
        assert!((share(0, &[3]) - 0.66).abs() < 0.005);
        for (high, low) in [(0, 3), (-3, 0), (5, 8)] {
            let ratio = f64::from(weight(high)) / f64::from(weight(low));
            assert!((ratio - 1.95).abs() < 0.02, "{ratio}");
        }
        // Nice 5 against nice 0.
        let (percent, tolerance) = asked(&lesson, "nice5");
        assert!((share(5, &[0]) * 100.0 - percent).abs() < tolerance / 4.0);
        assert!((1.25_f64.powi(5) - 3.05).abs() < 0.01);

        // Slices of 4 ms and switches of 5 µs.
        let switches = 1000.0 / 4.0;
        assert!((switches - 250.0_f64).abs() < f64::EPSILON);
        let direct_ms = switches * 5.0 / 1000.0;
        assert!((direct_ms - 1.25_f64).abs() < 1e-12);
        let (percent, _) = asked(&lesson, "switches");
        assert!((direct_ms / 1000.0 * 100.0 - percent).abs() < 1e-12);
        // And 100 misses of 100 ns a switch on top: still under 0.5%.
        let warm_ms = switches * 100.0 * 100.0 / 1e6;
        assert!((warm_ms - 2.5_f64).abs() < 1e-12);
        assert!((direct_ms + warm_ms) / 1000.0 < 0.005);

        // A load of 70.2 on 64 cores.
        assert_eq!((64.0_f64 / 70.2 * 100.0).round(), 91.0);
    }

    #[test]
    fn a_child_is_forked_execed_and_collected() {
        let lesson = processes();
        let mut tree = ProcTree::new(&fig("ps-tree"));
        assert_eq!(tree.procs.len(), 2);
        assert!(tree.readout().contains("PID 100 (bash) is chosen"));
        tree.act(&press("fork"));
        assert_eq!(tree.chosen, 101);
        assert_eq!(
            tree.get(101).map(|p| (p.ppid, p.program)),
            Some((100, "bash"))
        );
        tree.act(&press("exec"));
        assert_eq!(tree.get(101).map(|p| p.program), Some("python"));
        assert!(tree.readout().contains("it ran bash and now runs python"));
        // wait with a living child would block; with none it fails.
        tree.act(&press("wait"));
        assert_eq!(tree.last, Event::WaitAlone);
        tree.act(&hit("proc:100"));
        tree.act(&press("wait"));
        assert_eq!(tree.last, Event::WaitBlocks);
        assert_eq!(tree.procs.len(), 3);

        // The goal: a zombie, then its parent's wait.
        let (mut figure, goal) = goal(&lesson, "zombie");
        assert!(!figure.reached(&goal));
        figure.act(&press("fork"));
        figure.act(&press("exit"));
        assert!(figure.reached("zombies=1"));
        assert!(!figure.reached(&goal));
        assert!(figure.draw().contains("zombie (Z)"));
        // The zombie runs nothing: its own buttons are off.
        assert!(
            figure
                .controls()
                .iter()
                .all(|c| matches!(c, Control::Button { enabled, .. } if !enabled))
        );
        figure.act(&press("wait"));
        assert!(figure.reached("zombies=1"), "a zombie cannot wait");
        figure.act(&hit("proc:100"));
        figure.act(&press("wait"));
        assert!(figure.reached(&goal), "{}", figure.readout());
        assert!(figure.readout().contains("the exit status of PID 101"));
    }

    #[test]
    fn init_reaps_but_does_not_count_as_a_wait() {
        let (mut figure, goal) = goal(&processes(), "zombie");
        // A zombie whose parent then dies is collected by init: the
        // table is clean, but nobody pressed wait.
        figure.act(&press("fork"));
        figure.act(&press("exit"));
        figure.act(&hit("proc:100"));
        figure.act(&press("exit"));
        assert!(figure.reached("zombies=0&procs=1"), "{}", figure.readout());
        assert!(!figure.reached(&goal));
    }

    #[test]
    fn orphans_go_to_pid_1() {
        let lesson = processes();
        let (mut figure, goal) = goal(&lesson, "orphan");
        assert!(!figure.reached(&goal));
        figure.act(&hit("proc:101"));
        figure.act(&press("exit"));
        assert!(figure.reached(&goal), "{}", figure.readout());
        assert!(figure.reached("zombies=1&procs=5"));
        assert!(figure.readout().contains("took in the 2 children"));
        assert!(figure.draw().contains("alive, orphan"));

        let mut tree = ProcTree::new(&fig("ps-tree").set("start", "train"));
        tree.act(&hit("proc:101"));
        tree.act(&press("exit"));
        assert_eq!(tree.get(102).map(|p| p.ppid), Some(1));
        assert_eq!(tree.get(103).map(|p| p.ppid), Some(1));
        // An orphan that exits is collected by init at once.
        tree.act(&hit("proc:102"));
        tree.act(&press("exit"));
        assert!(tree.get(102).is_none());
        assert_eq!(tree.zombies(), 1);
        assert_eq!(tree.chosen, 1);
        // PID 1 neither execs nor exits.
        tree.act(&press("exit"));
        tree.act(&press("exec"));
        assert_eq!(tree.last, Event::Init);
        assert!(tree.get(1).is_some());
    }

    #[test]
    fn a_pid_1_that_is_no_init_leaves_a_zombie() {
        let mut tree = ProcTree::new(&fig("ps-tree").set("start", "container"));
        assert_eq!(tree.chosen, 7);
        // The script exits: the server waits for what it started.
        tree.act(&press("exit"));
        assert!(tree.get(7).is_none());
        assert_eq!(tree.get(8).map(|p| (p.ppid, p.adopted)), Some((1, true)));
        // The sleep exits: nobody waits for it.
        tree.act(&hit("proc:8"));
        tree.act(&press("exit"));
        assert_eq!(tree.get(8).map(|p| p.zombie), Some(true));
        assert!(tree.reached("zombies=1"));
        assert!(tree.draw().contains("not an init"));
        // Doing an init's work by hand.
        tree.act(&hit("proc:1"));
        tree.act(&press("wait"));
        assert!(tree.reached("zombies=0&reaped_min=1&procs=1"));
    }

    #[test]
    fn the_tree_keeps_to_its_room() {
        let mut tree = ProcTree::new(&fig("ps-tree"));
        // A chain stops at the fourth generation.
        for _ in 0..5 {
            tree.act(&press("fork"));
        }
        assert_eq!(tree.procs.len(), 4);
        assert_eq!(tree.last, Event::Full);
        // And the table at seven rows.
        for _ in 0..6 {
            tree.act(&hit("proc:1"));
            tree.act(&press("fork"));
        }
        assert_eq!(tree.procs.len(), ProcTree::ROOM);
        let (placed, leaves) = tree.layout();
        assert_eq!(placed.len(), ProcTree::ROOM);
        assert!(leaves <= 6.0);
        // Nothing is drawn outside the figure.
        let (width, height) = tree.size();
        for (_, level, row) in placed {
            assert!(3.0 + 102.0 * level as f64 + 88.0 <= f64::from(width));
            assert!(22.0 + row * 39.0 + 34.0 <= f64::from(height) - 30.0);
        }
        assert!(tree.draw().contains("data-hit=\"proc:1\""));
    }

    #[test]
    fn signals_do_what_their_disposition_says() {
        let fresh = |spec: FigureSpec| Signals::new(&spec);
        // With no handler, each fatal signal gives 128 + its number.
        for sig in SIGS {
            let mut p = fresh(fig("ps-signal"));
            p.act(&hit(&format!("send:{}", sig.n)));
            match sig.default {
                Usual::Terminate | Usual::Core => {
                    assert_eq!(p.status(), Some(128 + u32::from(sig.n)), "{}", sig.name);
                }
                Usual::Stop => assert_eq!(p.run, Run::Stopped),
                Usual::Ignore | Usual::Continue => assert_eq!(p.run, Run::Running),
            }
        }
        // With one, INT and TERM are caught; KILL and STOP never are.
        for (n, status) in [(15, 0), (2, 0), (9, 137), (1, 129)] {
            let mut p = fresh(fig("ps-signal").set("handler", 1));
            p.act(&hit(&format!("send:{n}")));
            assert_eq!(p.status(), Some(status), "{n}");
        }
        let mut p = fresh(fig("ps-signal").set("handler", 1));
        p.act(&hit("send:19"));
        assert!(p.reached("state=stopped&pending=0"));
        assert!(p.draw().contains("cannot be changed"));
        assert!(p.draw().contains("handler: save, exit 0"));
        // A signal to a process that is gone.
        p.act(&hit("send:9"));
        assert!(p.reached("status=137&state=gone"));
        p.act(&hit("send:15"));
        assert!(p.readout().contains("No such process"));
        assert!(p.reached("status=137"));
        p.act(&press("restart"));
        assert!(p.reached("state=running"));
    }

    #[test]
    fn a_stopped_process_keeps_signals_pending() {
        let mut p = Signals::new(&fig("ps-signal").set("stopped", 1));
        assert!(p.reached("state=stopped"));
        p.act(&hit("send:15"));
        p.act(&hit("send:15"));
        p.act(&hit("send:17"));
        assert!(p.reached("state=stopped&pending=1"), "{}", p.readout());
        assert!(p.draw().contains("pending: TERM"));
        p.act(&hit("send:18"));
        assert!(p.reached("status=143"), "{}", p.readout());
        assert!(p.readout().contains("128 + 15 = 143"));

        // KILL does not wait for CONT.
        let mut p = Signals::new(&fig("ps-signal").set("stopped", 1));
        p.act(&hit("send:9"));
        assert!(p.reached("status=137"));

        // With a handler, the pending TERM is handled once it continues.
        let mut p = Signals::new(&fig("ps-signal").set("stopped", 1).set("handler", 1));
        p.act(&hit("send:15"));
        assert!(p.reached("state=stopped&pending=1"));
        p.act(&hit("send:18"));
        assert!(p.reached("status=0&state=gone"));

        // Toggling the handler on a process that is gone starts a new one.
        p.act(&press("handler"));
        assert!(p.reached("state=running&handler=0"));
    }

    #[test]
    fn a_job_is_saved_only_with_a_handler_and_in_time() {
        let lesson = processes();
        let (mut job, goal) = goal(&lesson, "graceful");
        // As it stands: no handler, and it dies at once.
        job.act(&press("cancel"));
        assert_eq!(job.ticking(), None);
        assert!(job.reached("done=1&status=143&saved=0"));
        assert!(job.readout().contains("143 = 128 + 15"));
        // A handler alone: the 45 s save meets the KILL at 30 s.
        job.act(&press("handler"));
        assert!(job.reached("done=0"));
        job.act(&press("cancel"));
        assert_eq!(play(job.as_mut()), 30);
        assert!(
            job.reached("done=1&status=137&saved=0"),
            "{}",
            job.readout()
        );
        assert!(job.readout().contains("KILL came 15 s before"));
        assert!(!job.reached(&goal));
        // A save that fits.
        job.act(&set("save", 25.0));
        job.act(&press("cancel"));
        assert_eq!(play(job.as_mut()), 25);
        assert!(job.reached(&goal), "{}", job.readout());
        assert!(job.reached("status=0"));
        assert!(job.readout().contains("5 s before the KILL was due"));
        assert!(job.draw().contains("exit status 0: checkpoint saved"));
        // Or a longer grace period.
        job.act(&set("save", 45.0));
        job.act(&set("grace", 50.0));
        job.act(&press("cancel"));
        assert_eq!(play(job.as_mut()), 45);
        assert!(job.reached(&goal));
        // The button starts a fresh job.
        job.act(&press("cancel"));
        assert!(job.reached("done=0&saved=0"));
    }

    #[test]
    fn the_grace_figure_keeps_to_its_stops() {
        let mut job = Grace::new(&fig("ps-grace").set("handler", 1).set("save", 30));
        assert_eq!((job.save, job.grace), (30, 30));
        // A save exactly as long as the grace period just makes it.
        job.act(&press("cancel"));
        play(&mut job);
        assert_eq!(job.end, Some(End::Saved));
        job.act(&set("save", 1000.0));
        job.act(&set("grace", -3.0));
        assert_eq!((job.save, job.grace), (60, 10));
        job.act(&press("cancel"));
        // Pressing while it plays changes nothing.
        job.act(&press("cancel"));
        assert_eq!(play(&mut job), 10);
        assert_eq!(job.end.map(End::status), Some(137));
        assert!(job.draw().contains("KILL"));
    }

    #[test]
    fn cores_are_shared_by_weight() {
        let run = |spec: FigureSpec| Sched::new(&spec).outcome();
        let percent = |runs: usize| 100.0 * runs as f64 / WINDOW as f64;
        // Equal tasks get equal thirds, and the load is their number.
        let even = run(fig("ps-sched"));
        assert_eq!(even.runs, [400, 400, 400]);
        assert!((even.load - 3.0).abs() < 1e-9 && even.idle.abs() < 1e-9);
        // Two tasks by weight, as the sum says.
        let two = run(fig("ps-sched").set("b", 3).set("kc", "sleep"));
        assert!((percent(two.runs[0]) - 100.0 * share(0, &[3])).abs() < 0.5);
        assert!((two.load - 2.0).abs() < 1e-9);
        let nice5 = run(fig("ps-sched").set("b", 5).set("kc", "sleep"));
        assert!((percent(nice5.runs[1]) - 24.7).abs() < 0.5);
        // A task is on one core at a time, whatever its weight.
        let heavy = run(fig("ps-sched").set("cores", 2).set("a", -5));
        assert_eq!(heavy.runs[0], WINDOW);
        assert!((percent(heavy.runs[1]) - 50.0).abs() < 0.5);
        // On two cores a light task still gets its weighted share.
        let light = run(fig("ps-sched").set("cores", 2).set("a", 5));
        let fair = 200.0 * f64::from(weight(5)) / f64::from(weight(5) + 2 * weight(0));
        assert!((percent(light.runs[0]) - fair).abs() < 0.5, "{light:?}");
        // A task that blocks takes what it asks for; the rest is shared.
        let io = run(fig("ps-sched").set("kc", "disk"));
        assert_eq!(io.runs[2], WINDOW / (1 + WAIT));
        assert!((percent(io.runs[0]) - 40.0).abs() < 0.5);
        assert!((io.load - 3.0).abs() < 1e-9, "a task in D counts");
        let net = run(fig("ps-sched").set("kc", "net"));
        assert_eq!(net.runs, io.runs);
        assert!(net.load < 2.5, "a task in S does not");
    }

    #[test]
    fn nice_values_reach_twice_the_cpu() {
        let lesson = processes();
        let (mut sched, goal) = goal(&lesson, "twice");
        assert!(sched.readout().contains("C is asleep"));
        assert!(!sched.reached(&goal));
        sched.act(&hit("task:1"));
        sched.act(&set("nice", 3.0));
        assert!(sched.reached(&goal), "{}", sched.readout());
        assert!(
            sched
                .readout()
                .contains("A (nice 0, CPU-bound) gets 66% of a core")
        );
        assert!(
            sched
                .readout()
                .contains("B (nice 3, CPU-bound) gets 34% of a core")
        );
        // One step more is too much, and the other way round works too.
        sched.act(&set("nice", 4.0));
        assert!(!sched.reached(&goal));
        sched.act(&set("nice", 0.0));
        sched.act(&choose("task", 0));
        sched.act(&set("nice", -3.0));
        assert!(sched.reached(&goal));
        assert!(sched.draw().contains("nice −3"));
        // Not by making B wait instead.
        sched.act(&set("nice", 0.0));
        sched.act(&choose("task", 1));
        sched.act(&choose("kind", 1));
        assert!(!sched.reached(&goal));
    }

    #[test]
    fn a_high_load_with_idle_cpus_is_io() {
        let lesson = processes();
        let (mut sched, goal) = goal(&lesson, "idleload");
        assert!(sched.readout().contains("On 2 cores"));
        assert!(sched.readout().contains("load average settles at 2.00"));
        assert!(!sched.reached(&goal));
        // Waking the third task as a CPU-bound one fills the cores.
        sched.act(&choose("task", 2));
        sched.act(&choose("kind", 0));
        assert!(sched.reached("load_min=3&idle_min=0") && !sched.reached(&goal));
        // All three on disk.
        for task in 0..3 {
            sched.act(&choose("task", task));
            sched.act(&choose("kind", 1));
        }
        assert!(sched.reached(&goal), "{}", sched.readout());
        assert!(sched.readout().contains("70% idle"));
        assert!(sched.readout().contains("load average settles at 3.00"));
        assert!(sched.draw().contains("load average 3.00 · CPUs 70% idle"));
        // On the network the CPU use is the same and the load is not.
        for task in 0..3 {
            sched.act(&choose("task", task));
            sched.act(&choose("kind", 2));
        }
        assert!(sched.readout().contains("70% idle"));
        assert!(sched.readout().contains("load average settles at 0.60"));
        assert!(!sched.reached(&goal));
        // One core is too few for the CPUs to be half idle.
        for task in 0..3 {
            sched.act(&choose("task", task));
            sched.act(&choose("kind", 1));
        }
        sched.act(&choose("cores", 0));
        assert!(!sched.reached(&goal));
    }

    #[test]
    fn the_sched_figure_takes_any_setting() {
        let mut sched = Sched::new(&fig("ps-sched").set("a", -99).set("task", 9));
        assert_eq!((sched.tasks[0].nice, sched.chosen), (-20, 2));
        sched.act(&set("nice", 19.0));
        sched.act(&choose("kind", 3));
        sched.act(&choose("cores", 1));
        assert_eq!(
            sched.tasks[2],
            Task {
                nice: 19,
                kind: Kind::Sleep
            }
        );
        // The heaviest against the lightest: the light one all but starves.
        sched.act(&choose("task", 1));
        sched.act(&set("nice", 19.0));
        sched.act(&choose("cores", 0));
        let outcome = sched.outcome();
        assert!(outcome.runs[0] > WINDOW - 2 && outcome.runs[1] <= 1);
        assert!(!sched.reached("a_over_b=2"));
        let drawing = sched.draw();
        assert!(drawing.contains("data-hit=\"task:2\"") && drawing.contains("in the load"));
        // A has every slice shown but the one B took at the start.
        assert_eq!(drawing.matches("lf-c1").count(), SHOWN - 1);
    }
}
