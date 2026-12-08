//! Lesson 4: system calls, the line between a program and the kernel.
//!
//! Its figures: one `write` stepped through the trap, the calls a copy
//! makes for a size of buffer, a real trace beside the descriptor table it
//! changes, and that table with a limit to run into.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::{minus, superscript};
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![syscalls()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sys-trap" => Box::new(Trap::new(spec)),
        "sys-buffer" => Box::new(Buffer::new(spec)),
        "sys-trace" => Box::new(Trace::new(spec)),
        "sys-errno" => Box::new(Table::new(spec)),
        _ => return None,
    })
}

fn syscalls() -> Lesson {
    Lesson::new("linux", "syscalls", "System calls: asking the kernel", 17)
        .summary("Read an strace, count the calls a program makes, and predict what a change of buffer size does to its running time.")
        .text(
            "Your program cannot read a file. It cannot send a packet, start a process or get more memory either. None of that is in its power, because the processor runs in one of two **modes**:

- **user mode**, where your code runs. Here the processor refuses to touch a device, to read another process's memory, or to change the tables that say which memory is yours;
- **kernel mode**, where the Linux kernel runs. Nothing is refused.

That split is what lets a machine be shared: a bug in your training script cannot scribble over the disk, or over the model server running next to it. The price is that everything outside your own memory has to be *asked for*. The request is a **system call**: the one controlled way from user mode into the kernel.

There are a few hundred of them: `openat`, `read`, `write`, `mmap`, `clone`, `connect`. Every file Python opens and every batch a DataLoader worker hands over goes through a handful of these.",
        )
        .text(
            r#"A system call is not a function call. A function call jumps to an address your program chose, and if a program could jump to any address inside the kernel there would be no protection left. So the processor has one special instruction, a **trap**, that switches to kernel mode *and* jumps to a single entry point, which the kernel fixed when it booted.

The program says what it wants in registers, by a convention each architecture fixes:

- the **call number** goes in one register: `write` is number 64 on ARM64 and number 1 on x86-64;
- the arguments go in the next ones: for `write(1, "hi\n", 3)` the descriptor 1, the *address* of the bytes, and the count 3;
- then the trap: `svc #0` on ARM64, `syscall` on x86-64. On the RISC-V processor of the first course it was `ecall`, and the 64 you put in `a7` to write was Linux's own number.

The kernel trusts none of it. It checks that the number names a call, that the descriptor is open, that the address lies in your memory. Then it does the work and puts **one number** back in a register: zero or more for a result, or **minus an error number**. The C library, which wraps each call in a function of the same name, turns a negative result into −1 and stores the error number in `errno`. Python raises it as an `OSError`."#,
        )
        .figure(
            fig("sys-trap"),
            "One write of three bytes, step by step. Watch which mode the processor is in and what each register holds. Then pick another processor, and then close descriptor 1.",
        )
        .multi(
            "trap",
            r#"Tick every statement that is true of `write(1, "hi\n", 3)` on ARM64 Linux."#,
            &[
                "Before the trap, x8 holds 64.",
                "The three bytes travel to the kernel in x0, x1 and x2.",
                "`svc #0` jumps to an address the program names in a register.",
                "When the call succeeds, x0 holds 3 afterwards.",
                "If descriptor 1 is closed, x0 holds −9 afterwards and no byte is copied.",
            ],
            &[0, 3, 4],
            "x8 carries the call number, 64 for write, and x0 carries the result: 3 bytes written, or −9, which is minus EBADF (bad file descriptor). The kernel checks the descriptor before it copies anything.

The bytes do not travel in registers. x1 holds their *address*, and the kernel copies them out of your memory itself, which is why it must check that address first. And the program names no address to jump to: `svc` always lands on the kernel's own entry point. That is the whole protection: you choose what to ask, never where to enter.",
        )
        .hint("Step the figure on ARM64 and read the register rows at each step. Then pick the closed descriptor.")
        .text(
            "What does the crossing cost? A plain function call takes about a nanosecond. A system call takes on the order of **100 ns to 1 µs before it does any real work**: the processor saves your registers and changes mode, the kernel finds the handler and checks the arguments, and then all of it is undone on the way back. These are rough figures. They differ by processor and by kernel, and the defences against attacks such as Meltdown and Spectre, where they are switched on, make every crossing dearer.

There is a second, hidden cost. The kernel's code and data go through the same caches and the same branch predictor as yours. After the call some of your cache lines are gone and the predictor has partly forgotten your loop, so your own code runs slower for a while.

A program that crosses once per byte, or once per row, spends its life at the border. So every fast program **batches**: it asks for a lot at once and works through it in user mode.

> A few calls never cross at all. Reading the clock is so common that the kernel maps a small library into every process, the **vDSO**, beside a page of clock data that it keeps up to date. `clock_gettime` and `gettimeofday` read that page in user mode, in a few tens of nanoseconds. Python's `time.time()` goes this way, which is why it is cheap and why it never shows up in a trace.",
        )
        .number(
            "persec",
            "A system call costs 0.5 µs before it does any work. A loop on one core does nothing but make such calls. How many can it make in one second, at most?",
            2_000_000.0,
            "calls",
            "1 s ÷ 0.5 µs = 2 000 000. That sounds like plenty until you count bytes: a file of 1 GiB has 2³⁰, about 1.07 billion. Read one byte per call and the reads alone take 2³⁰ ÷ 2 000 000 ≈ 537 seconds, nine minutes, on a machine whose memory moves gigabytes in a second. The call is cheap. A call *per item* is not.",
        )
        .hint("How many times does half a microsecond fit into a second? A second is 1 000 000 µs.")
        .text(
            "Now count the calls. The simplest way to copy a file is a loop: `read` up to B bytes into a buffer, `write` them out, and stop when `read` returns 0. For a file of S bytes that is S ÷ B reads and as many writes:

```
calls ≈ 2 × S ÷ B
```

Take a file of 1 GiB (2³⁰ bytes) and 0.5 µs a call:

- **B = 1 byte**: 2 × 2³⁰ ≈ 2.1 billion calls, about **18 minutes** of pure crossing;
- **B = 4 KiB** (2¹²): 2 × 2¹⁸ = 524 288 calls, about **a quarter of a second**;
- **B = 1 MiB** (2²⁰): 2 × 2¹⁰ = 2 048 calls, about **a millisecond**.

The bytes are the same. Only the number of crossings changed, a million times over.

The crossings are not the whole cost. The bytes must still be copied, from the kernel's memory into your buffer and back again, and that costs the same per byte whatever B is. The next figure takes the copying at 2 GiB a second, a round figure for a file that is already in memory, and splits the total time in two.",
        )
        .figure(
            fig("sys-buffer"),
            "Slide the buffer from 1 byte up to 16 MiB and watch the bar and the curve. Where does the curve go flat? Then make a call dearer or cheaper.",
        )
        .number(
            "calls",
            "You copy a file of 512 MiB with `read` and `write` through a buffer of 16 KiB. How many system calls is that? Leave out the last `read`, the one that returns 0.",
            65_536.0,
            "calls",
            "512 MiB is 2²⁹ bytes and 16 KiB is 2¹⁴, so there are 2²⁹ ÷ 2¹⁴ = 2¹⁵ reads and as many writes: 2¹⁶ = 65 536 calls. At 0.5 µs each that is 33 ms of overhead, beside 250 ms of copying at 2 GiB a second. Dividing powers of two is subtracting exponents, which is why buffer sizes are powers of two in the first place.",
        )
        .hint("Write both sizes as powers of two: 512 MiB = 2⁹ × 2²⁰ and 16 KiB = 2⁴ × 2¹⁰. Then do not forget the writes.")
        .goal(
            "onepercent",
            "A call costs 0.5 µs. Find the **smallest** buffer for which the call overhead is 1% of the total or less.",
            fig("sys-buffer"),
            "cost=500&buffer=18",
            "256 KiB. Copying 1 GiB then takes 2 × 2³⁰ ÷ 2¹⁸ = 8 192 calls, 4.1 ms, beside 500 ms of copying: 0.8%. At 128 KiB it is still 1.6%. The size of the file does not matter: calls and copying both grow with it, so the share depends only on the buffer and on the two costs.

Past this point a bigger buffer buys nothing, because what is left is the copying. Far past it, it costs: a buffer larger than the L2 cache (about 1 MiB a core) no longer stays in the cache between the `read` that fills it and the `write` that empties it. And if the file is not in memory yet, the disk sets the pace and the buffer matters even less. So real tools sit here: the GNU `cat` on this server reads 262 144 bytes at a time, as you will see in its trace.",
        )
        .hint("Each doubling of the buffer halves the overhead. Watch the percentage under the bar, and stop at the first size that shows 1% or less.")
        .goal(
            "second",
            "Now the slow end. Keep the file at 1 GiB and a call at 0.5 µs, and find the buffer at which the calls alone take about one second.",
            fig("sys-buffer").set("buffer", 20),
            "size=30&cost=500&buffer=10",
            "1 KiB. 2 × 2³⁰ ÷ 2¹⁰ = 2²¹ ≈ 2.1 million calls, and at 0.5 µs each that is 1.05 s: twice as long as the copying itself. From here every halving of the buffer doubles the overhead: 512 bytes takes 2.1 s, and one byte 18 minutes.

A parser that asks the kernel for a few hundred bytes at a time lives in this region, and no faster disk will help it. The fix is always the same: read a big block once and cut it up in user mode.",
        )
        .hint("The overhead is 2 × S ÷ B × the cost of a call. With S = 2³⁰ and 0.5 µs a call that is 2³⁰ ÷ B microseconds, and a second is about 2²⁰ of them.")
        .text(
            "This is why you rarely call `read` yourself. Python's `open` gives you a **buffered** file: an object that owns a block of memory in user space. Ask for a line and it makes one `read` for a whole block, then hands out lines from its own memory; it crosses again only when the block is used up. So `for line in f` over a million short lines makes a few thousand system calls, not a million. A text file is fetched 8 KiB at a time. A binary file (`'rb'`) goes through a buffer of 128 KiB in Python 3.14, and of 4 or 8 KiB in older versions.

Writing is buffered in the same way, and three things move the bytes on:

- `f.flush()` hands the buffer to the kernel with a `write`. The bytes now survive your process dying, but they are in the kernel's memory, not on the disk;
- `os.fsync(f.fileno())` makes the kernel push them to the device and waits for it. Only now do they survive a power cut. A database does this at every commit;
- opening with the flag `O_DIRECT` goes round the kernel's own cache of file data, straight to the device. Databases that keep a cache of their own use it.

And `print`. Python looks at what standard output is connected to. On a terminal it is **line-buffered**: each line is written as it ends. On a pipe or a file it is **block-buffered**: nothing is written until the buffer is full or the program exits. That is why a script run as `python train.py | tee train.log`, or inside a container, seems to print nothing for a long time. The cures: `print(..., flush=True)`, `python -u`, or `PYTHONUNBUFFERED=1` in the environment, which is why nearly every Python container image sets it.",
        )
        .number(
            "pyreads",
            "A text file of 1 MiB holds 16 384 lines of 64 bytes. `for line in f:` reads it to the end, fetching 8 KiB at a time. How many `read` calls does Python make on the file?",
            129.0,
            "calls",
            "1 MiB ÷ 8 KiB = 2²⁰ ÷ 2¹³ = 128 reads that each return 8 192 bytes, and one more that returns 0, because only that tells Python the file has ended. 129 calls for 16 384 lines, and it is what the Python 3.14 on this server really does. The same file opened with `open(path, 'rb', buffering=0)` and read with `f.read(1)` takes 1 048 576 calls for the same bytes.",
        )
        .hint("Count the full blocks first. Then ask how Python finds out that nothing is left.")
        .choice(
            "pipe",
            "You start `python train.py | tee train.log`. The script prints one line a second, but the terminal stays empty for many minutes, and then hundreds of lines arrive at once. Why?",
            &[
                "`tee` waits for its input to end before it writes anything.",
                "Standard output is a pipe here, so Python gathers the lines in a buffer in user space and makes one `write` when it is full.",
                "The kernel holds a pipe's data back until 64 KiB have gathered.",
                "`print` makes one system call per line, and those calls queue up behind the training step.",
            ],
            1,
            "With a pipe on standard output Python buffers by the block, so a line stays in the process's own memory until the buffer fills. On this server's Python 3.14 that buffer is about 128 KiB: at one line of 100 bytes a second, the first output comes after some twenty minutes. And if the job is killed first, the lines still in the buffer are lost, often the very ones that said why.

`tee` and the pipe are innocent: both pass bytes on as soon as they are written. The cures are `python -u`, `PYTHONUNBUFFERED=1` or `print(..., flush=True)`.",
        )
        .text(
            r#"To see the calls a program makes, run it under **`strace`**. It prints one line per system call:

```
name(arguments) = result
```

Three lines carry most of what you need:

```
openat(AT_FDCWD, "notes.txt", O_RDONLY) = 3
read(3, "one\ntwo\nthree\n", 262144) = 14
read(3, "", 262144) = 0
```

- `openat` opens a path. `AT_FDCWD` says that a relative path starts at the current directory, and `O_RDONLY` asks for reading only. The result is a **file descriptor**: a small whole number, the index of this file in the process's table of open files. It is always the **lowest number that is free**. 0, 1 and 2 are taken from the start (standard input, output and error), so a first open gives 3.
- `read(3, …, 262144)` asks for up to 262 144 bytes from descriptor 3. The result is how many came: 14, the whole file. Getting fewer than you asked for is normal.
- A `read` that returns **0 is the end of the file**. There is no other sign of it, so every reader makes this one last call.

A call that fails shows −1, the name of the error and its text:

```
openat(AT_FDCWD, "nothere.txt", O_RDONLY) = -1 ENOENT (No such file or directory)
```

The trace in the next figure is real: GNU `cat` printing a file of 14 bytes on an ARM64 Ubuntu server. It made 42 calls. The 14 kept here open, read, write and close; the others map memory and set the process up. An … marks arguments cut to fit."#,
        )
        .figure(
            fig("sys-trace"),
            "Step through it. Before each openat, say which descriptor it will get, then watch the table. Afterwards run it on the file that does not exist, and on two files.",
        )
        .number(
            "nextfd",
            "This time the shell closed standard input before it started the program: `gnucat notes.txt <&-`. The table shows the process as it begins. Which descriptor does its first `openat` return?",
            0.0,
            "",
            "0. The rule has no exception for the three standard numbers: the lowest free one wins, and 0 is free. The real run confirms it: every `openat` returned 0, and `cat` read its file from descriptor 0.

A descriptor's number means nothing by itself. 1 is standard output only by convention, and when you write `> out.txt` the shell makes 1 refer to that file before the program starts. The program writes to 1 as always and never knows.",
        )
        .with(
            fig("sys-trace")
                .set("program", "nostdin")
                .set("at", 1)
                .set("fixed", 1),
        )
        .hint("Look at the table, not at habit. Which is the lowest row that is free?")
        .choice(
            "eof",
            "GNU `cat` asks for 262 144 bytes at a time. The file has 300 000 bytes. What do its `read` calls on the file return, in order?",
            &[
                "300 000",
                "262 144, then 37 856",
                "262 144, then 37 856, then 0",
                "262 144, then 262 144, then 0",
            ],
            2,
            "A `read` returns at most what was asked for and at most what is left: 262 144, then 300 000 − 262 144 = 37 856. That short read does not prove the end, since a pipe or a socket also returns fewer bytes when more are still to come. So `cat` asks once more and gets 0, the one sure sign.

Three reads and two writes move 300 000 bytes. With a buffer of one byte it would be 600 001 calls.",
        )
        .text(
            "A real trace is long, but it is made of a few families. You will meet these:

- **files**: `openat`, `read`, `write`, `pread64` (read at a given offset), `lseek`, `close`; `fstat`, `newfstatat` and `statx` (size, owner, times); `getdents64` (list a directory); `mmap` and `munmap` (map a file into memory);
- **processes**: `clone` or `clone3` (make a process or a thread), `execve` (become another program), `wait4`, `exit_group`;
- **memory**: `brk` and `mmap` (get more), `munmap`, `madvise`;
- **network**: `socket`, `connect`, `accept4`, `sendto`, `recvfrom`;
- **waiting**: `futex` (sleep until another thread lets go of a lock), `epoll_wait` or `epoll_pwait`, `nanosleep` or `clock_nanosleep`.

The names differ a little by architecture. ARM64 is young enough to have dropped the oldest calls, so its traces show `openat`, `newfstatat`, `clone` and `epoll_pwait` where an x86-64 trace may show `open`, `stat`, `fork` and `epoll_wait`.

Waiting needs a word. A **blocking** call does not return until it has something: `read` on an empty socket puts the thread to sleep inside the kernel. A **non-blocking** descriptor answers at once with the error `EAGAIN` instead. A server with ten thousand connections can afford neither a sleeping thread for each, nor a call per connection to ask whether anything has come. **`epoll`** is the answer: one call that sleeps until any of the descriptors it watches is ready, and returns all that are. **`io_uring`** goes further: the program and the kernel share two queues in memory, one of requests and one of results, so that many operations ride on one crossing. Both are batching again.",
        )
        .task(
            r#"**Trace something yourself**, on the server. If `strace` is missing, `sudo apt install strace` gets it.

```bash
printf 'one\ntwo\nthree\n' > notes.txt
```

```bash
strace gnucat notes.txt
```

Find the lines of the figure among the rest. Then the options you will use most:

```bash
strace -c python3 -c 'pass'
```

`-c` prints no lines, only a table at the end: for each call its count, its errors and its share of the time. Starting Python to do nothing already takes about 400 calls.

```bash
strace -f -T -e trace=openat,read python3 -c 'print(open("notes.txt").read())'
```

`-e trace=` keeps only the calls you name. `-f` follows child processes and threads as well, which you need for anything that starts workers. `-T` adds the time spent inside each call, in seconds, at the end of its line.

```bash
sudo strace -p 12345
```

`-p` attaches to a process that is already running, by its process id: the way to find out what a stuck job is waiting for. Ctrl-C stops the tracing and the process carries on. Ubuntu lets a tracer attach only to its own children unless it is root, hence `sudo`.

- Recent Ubuntu has two `cat`s. Plain `cat` is a rewrite in Rust, and its trace shows `splice`, a call that moves data inside the kernel without copying it through the program. GNU's is installed as `gnucat`. `cat --version` says which one you have.
- `strace` slows a program a great deal, because every call now stops twice for the tracer. `perf trace` shows the same calls far more cheaply and needs root. `ltrace` traces calls into shared libraries (`malloc`, `fopen`) instead of into the kernel.
- macOS has `dtruss` and `dtrace` for this, but its System Integrity Protection blocks them for most programs. Do it on the server."#,
        )
        .text(
            "When a call fails, the number that comes back says why. You will see the same few again and again:

- `ENOENT` (2): no such file or directory. Traces are full of these and most are harmless: a program that looks for its configuration in five places gets four of them;
- `EACCES` (13): the file is there, but you may not open it that way;
- `EINTR` (4): a signal arrived while the call was waiting. Nothing is wrong: make the call again. Python does so by itself;
- `EAGAIN` (11): a non-blocking call had nothing to give just now. Try later, or let `epoll` say when;
- `EMFILE` (24): this process has too many files open;
- `ENOMEM` (12): the kernel could not find the memory;
- `ENOSPC` (28): no space left on the device.

`EMFILE` is the one a PyTorch `DataLoader` teaches. A process may hold only so many descriptors at once: `ulimit -n` shows the limit, usually 1 024. With worker processes, each tensor a worker hands to the main process travels through shared memory, and holds a descriptor open for as long as it is alive. Keep enough batches around, and one more `open` fails:

```
RuntimeError: Too many open files. Communication with the workers is no longer possible.
```

The message goes on to name both cures: raise the limit (`ulimit -n 4096` in the shell, before you start), or change PyTorch's sharing strategy to `file_system`.",
        )
        .figure(
            fig("sys-errno"),
            "One process's table of descriptors, with the limit lowered to 8 so that you can reach it. Press openat until it fails and read the error. Press a row to close that descriptor. Then try the other two paths.",
        )
        .goal(
            "hole",
            "Make an `openat` return 4 while six descriptors are open.",
            fig("sys-errno"),
            "ret=4&open=6",
            "The lowest free number wins, so 4 comes back only when 0 to 3 are taken and 4 is free. For six to be open afterwards, something above 4 must be open already: open three files (3, 4 and 5), close 4, and open again.

A number is reused at once, and that makes one bug nasty. Code that closes a descriptor twice may, the second time, close a file that another thread has just opened under the same number.

One more thing to try: fill the table and ask for the file that does not exist. The answer is `EMFILE`, not `ENOENT`, because the kernel reserves the number before it looks at the path.",
        )
        .hint("Open three files first. Which one must you close so that the next openat fills the gap?")
        .text(
            "**What you can do now**

- Say what happens in a system call: a number and arguments in registers, a trap into kernel mode, checks, the work, and one number back, a result or minus an errno.
- Count the calls a loop makes from the size of its data and of its buffer, turn them into time, and say where a larger buffer stops helping.
- Explain why Python reads and prints by the block, and what `flush`, `fsync` and `PYTHONUNBUFFERED=1` change.
- Read a line of `strace`, follow a process's descriptors through a trace, and name the families of calls and the common errors.
- Recognise `EMFILE` and cure it.

Next: virtual memory, page tables and the page cache, which is where the bytes of a `read` come from.",
        )
}

// Small helpers.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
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

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A stretch of seconds in the unit people say it in: "0.5 µs", "262 ms",
/// "17.9 min".
fn span(seconds: f64) -> String {
    let (value, unit) = if seconds < 1e-6 {
        (seconds * 1e9, "ns")
    } else if seconds < 1e-3 {
        (seconds * 1e6, "µs")
    } else if seconds < 1.0 {
        (seconds * 1e3, "ms")
    } else if seconds < 120.0 {
        (seconds, "s")
    } else if seconds < 7200.0 {
        (seconds / 60.0, "min")
    } else if seconds < 172_800.0 {
        (seconds / 3600.0, "hours")
    } else {
        (seconds / 86_400.0, "days")
    };
    let places = if value < 10.0 {
        2
    } else if value < 100.0 {
        1
    } else {
        0
    };
    format!("{} {unit}", tidy(value, places))
}

/// A share (0 to 1) as a percentage with as many digits as it needs.
fn percent(share: f64) -> String {
    let p = share * 100.0;
    if p < 0.01 {
        "under 0.01%".to_owned()
    } else if p < 1.0 {
        format!("{}%", tidy(p, 2))
    } else if p < 10.0 {
        format!("{}%", tidy(p, 1))
    } else {
        format!("{}%", tidy(p, 0))
    }
}

/// `text` cut into lines of at most `width` characters, at its spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Draws `text` as centred small lines from `y` down.
fn explain(svg: &mut Svg, y: f64, text: &str) {
    for (i, line) in wrap(text, WRAP).iter().enumerate() {
        svg.text((200.0, y + 15.0 * i as f64), "lf-mid lf-small", line);
    }
}

/// How many characters of small text fit across a drawing.
const WRAP: usize = 62;

// Errors, as the kernel numbers and names them.

/// An error a system call can come back with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Errno {
    Noent,
    Badf,
    Acces,
    Fault,
    Mfile,
}

impl Errno {
    /// Its number on Linux (the same on ARM64 and x86-64).
    fn number(self) -> i64 {
        match self {
            Self::Noent => 2,
            Self::Badf => 9,
            Self::Acces => 13,
            Self::Fault => 14,
            Self::Mfile => 24,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Noent => "ENOENT",
            Self::Badf => "EBADF",
            Self::Acces => "EACCES",
            Self::Fault => "EFAULT",
            Self::Mfile => "EMFILE",
        }
    }

    /// Its text, as `strace` and Python print it.
    fn text(self) -> &'static str {
        match self {
            Self::Noent => "No such file or directory",
            Self::Badf => "Bad file descriptor",
            Self::Acces => "Permission denied",
            Self::Fault => "Bad address",
            Self::Mfile => "Too many open files",
        }
    }
}

// One write, through the trap.

/// How one architecture makes a system call on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Isa {
    key: &'static str,
    name: &'static str,
    /// The instruction that traps.
    trap: &'static str,
    /// The register that carries the call number.
    number: &'static str,
    /// The registers of the first three arguments.
    args: [&'static str; 3],
    /// The register the result comes back in.
    result: &'static str,
    /// The number of `write`.
    write: i64,
    /// What the two modes are called.
    user: &'static str,
    kernel: &'static str,
}

const ISAS: [Isa; 3] = [
    Isa {
        key: "arm64",
        name: "ARM64",
        trap: "svc #0",
        number: "x8",
        args: ["x0", "x1", "x2"],
        result: "x0",
        write: 64,
        user: "EL0",
        kernel: "EL1",
    },
    Isa {
        key: "x86",
        name: "x86-64",
        trap: "syscall",
        number: "rax",
        args: ["rdi", "rsi", "rdx"],
        result: "rax",
        write: 1,
        user: "ring 3",
        kernel: "ring 0",
    },
    Isa {
        key: "riscv",
        name: "RISC-V",
        trap: "ecall",
        number: "a7",
        args: ["a0", "a1", "a2"],
        result: "a0",
        write: 64,
        user: "U-mode",
        kernel: "S-mode",
    },
];

/// What is wrong with the call, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Fine,
    Closed,
    BadAddress,
}

impl Case {
    const ALL: [Self; 3] = [Self::Fine, Self::Closed, Self::BadAddress];

    fn key(self) -> &'static str {
        match self {
            Self::Fine => "ok",
            Self::Closed => "closed",
            Self::BadAddress => "bad",
        }
    }
}

/// The kernel's side of `write`: the descriptor is checked first, then
/// the bytes are fetched from the caller's memory, and only then is the
/// count of bytes the answer.
fn sys_write(open: bool, mapped: bool, count: i64) -> Result<i64, Errno> {
    if !open {
        return Err(Errno::Badf);
    }
    if !mapped {
        return Err(Errno::Fault);
    }
    Ok(count)
}

/// The steps of a call, in order.
const STEPS: [&str; 7] = [
    "user code",
    "registers",
    "trap",
    "look up",
    "check",
    "copy",
    "return",
];

/// One register as the drawing shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reg {
    name: &'static str,
    /// What it holds; `None` while it holds nothing of this call.
    value: Option<String>,
    meaning: &'static str,
    /// The last step wrote it.
    fresh: bool,
}

/// `write(1, "hi\n", 3)` taken through the trap one step at a time.
#[derive(Clone, Debug)]
pub struct Trap {
    isa: usize,
    case: Case,
    step: usize,
}

impl Trap {
    const LAST: usize = STEPS.len() - 1;
    /// The bytes written, and where the program keeps them.
    const COUNT: i64 = 3;
    const BUFFER: &'static str = "0x4000";
    /// An address no program has memory at.
    const NOWHERE: &'static str = "0x8";

    /// `arch` is `arm64`, `x86` or `riscv`; `case` is `ok`, `closed` or
    /// `bad`; `step` is the step it starts on (0 to 6).
    pub fn new(spec: &FigureSpec) -> Self {
        let arch = spec.text("arch", "arm64");
        let case = spec.text("case", "ok");
        Self {
            isa: ISAS.iter().position(|i| i.key == arch).unwrap_or(0),
            case: Case::ALL
                .into_iter()
                .find(|c| c.key() == case)
                .unwrap_or(Case::Fine),
            step: whole(spec, "step", 0, (0, 6)) as usize,
        }
    }

    fn isa(&self) -> &'static Isa {
        &ISAS[self.isa]
    }

    fn address(&self) -> &'static str {
        if self.case == Case::BadAddress {
            Self::NOWHERE
        } else {
            Self::BUFFER
        }
    }

    /// What the kernel answers.
    fn outcome(&self) -> Result<i64, Errno> {
        sys_write(
            self.case != Case::Closed,
            self.case != Case::BadAddress,
            Self::COUNT,
        )
    }

    /// The processor is in kernel mode from the trap until the return.
    fn in_kernel(&self) -> bool {
        (2..Self::LAST).contains(&self.step)
    }

    /// The bytes have reached the terminal.
    fn written(&self) -> bool {
        self.step >= 5 && self.outcome().is_ok()
    }

    /// What the result register holds once the call is back.
    fn returned(&self) -> Option<i64> {
        (self.step == Self::LAST).then(|| match self.outcome() {
            Ok(count) => count,
            Err(errno) => -errno.number(),
        })
    }

    fn registers(&self) -> [Reg; 4] {
        let isa = self.isa();
        let loaded = self.step >= 1;
        let row = |name, value: &str, meaning| Reg {
            name,
            value: loaded.then(|| value.to_owned()),
            meaning,
            fresh: self.step == 1,
        };
        let mut rows = [
            row(isa.number, &isa.write.to_string(), "call number"),
            row(isa.args[0], "1", "descriptor"),
            row(isa.args[1], self.address(), "address"),
            row(isa.args[2], &Self::COUNT.to_string(), "count"),
        ];
        if let Some(result) = self.returned() {
            for reg in &mut rows {
                if reg.name == isa.result {
                    reg.value = Some(minus(result));
                    reg.meaning = "result";
                    reg.fresh = true;
                }
            }
        }
        rows
    }

    /// What this step does, in words.
    fn told(&self) -> String {
        let isa = self.isa();
        let failed = self.outcome().err();
        match self.step {
            0 => format!(
                "The program wants to write the 3 bytes at {} to descriptor 1. In user mode it cannot touch a device, so it must ask the kernel.",
                self.address()
            ),
            1 => format!(
                "It loads the call number, {} for write on {}, into {}, and the arguments into {}, {} and {}: the descriptor, the address and the count.",
                isa.write, isa.name, isa.number, isa.args[0], isa.args[1], isa.args[2]
            ),
            2 => format!(
                "{} traps: the processor switches to kernel mode ({}) and jumps to the one entry point that Linux set at boot. The program chose neither.",
                isa.trap, isa.kernel
            ),
            3 => format!(
                "The kernel reads {}: {}. Entry {} of its table of calls is write, so it runs its own write with the three arguments.",
                isa.number, isa.write, isa.write
            ),
            4 => match self.case {
                Case::Fine => "It checks before it trusts: descriptor 1 is open for writing, and the three bytes lie in the program's own memory.".to_owned(),
                Case::Closed => "It checks before it trusts: descriptor 1 is not open. The call fails here, with error 9, EBADF (bad file descriptor).".to_owned(),
                Case::BadAddress => "It checks before it trusts: descriptor 1 is open for writing. Next it goes to fetch the bytes.".to_owned(),
            },
            5 => match self.case {
                Case::Fine => "The kernel copies the 3 bytes out of the program's memory and hands them to the terminal, which shows them.".to_owned(),
                Case::Closed => "Nothing is copied: the call has already failed.".to_owned(),
                Case::BadAddress => "The kernel tries to copy from 0x8. This process has no memory there, so the copy fails: error 14, EFAULT (bad address).".to_owned(),
            },
            _ => match failed {
                None => format!(
                    "The result, 3 bytes written, goes into {}. The processor drops back to user mode and the program runs on, just after the {}.",
                    isa.result, isa.trap
                ),
                Some(errno) => format!(
                    "{} gets −{}. Back in user mode, the C library sees a negative result, stores {} in errno and returns −1 to the program.",
                    isa.result,
                    errno.number(),
                    errno.number()
                ),
            },
        }
    }

    fn draw_modes(&self, svg: &mut Svg) {
        let isa = self.isa();
        let modes = [
            (false, 8.0, "user mode", isa.user, "your program"),
            (true, 204.0, "kernel mode", isa.kernel, "Linux"),
        ];
        for (kernel, x, name, level, who) in modes {
            let here = self.in_kernel() == kernel;
            svg.rect(
                (x, 6.0, 188.0, 42.0),
                8.0,
                if here { "lf-on" } else { "lf-box" },
            );
            svg.text(
                (x + 94.0, 24.0),
                if here {
                    "lf-mid lf-bold lf-on-ink"
                } else {
                    "lf-mid lf-bold lf-muted"
                },
                &format!("{name} · {level}"),
            );
            svg.text(
                (x + 94.0, 40.0),
                if here {
                    "lf-mid lf-small lf-on-ink"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &format!("{who}: {}", if here { "running" } else { "waiting" }),
            );
        }
    }

    fn draw_registers(&self, svg: &mut Svg) {
        svg.text((8.0, 68.0), "lf-small lf-muted", "registers");
        for (i, reg) in self.registers().iter().enumerate() {
            let y = 76.0 + 26.0 * i as f64;
            let class = match (reg.fresh, reg.meaning == "result") {
                (true, true) if self.outcome().is_err() => "lf-fill-bad lf-flash",
                (true, true) => "lf-fill-good lf-flash",
                (true, false) => "lf-box lf-flash",
                (false, _) => "lf-box",
            };
            svg.rect((8.0, y, 188.0, 22.0), 5.0, class);
            svg.text((16.0, y + 15.5), "lf-mono lf-bold", reg.name);
            match &reg.value {
                Some(value) => svg.text((106.0, y + 15.5), "lf-end lf-mono", value),
                None => svg.text((106.0, y + 15.5), "lf-end lf-mono lf-muted", "…"),
            };
            svg.text((114.0, y + 15.0), "lf-small lf-muted", reg.meaning);
        }
    }

    fn draw_world(&self, svg: &mut Svg) {
        let isa = self.isa();
        svg.text((204.0, 68.0), "lf-small lf-muted", "the instruction");
        svg.rect(
            (204.0, 76.0, 188.0, 30.0),
            5.0,
            if self.step == 2 {
                "lf-fill-accent lf-flash"
            } else {
                "lf-box"
            },
        );
        svg.text((298.0, 97.0), "lf-mid lf-big lf-mono", isa.trap);
        svg.text(
            (204.0, 122.0),
            "lf-small lf-muted",
            &format!("the program's memory at {}", self.address()),
        );
        if self.case == Case::BadAddress {
            svg.rect((204.0, 128.0, 188.0, 24.0), 5.0, "lf-soft");
            svg.text(
                (298.0, 144.0),
                "lf-mid lf-small lf-muted",
                "nothing is mapped here",
            );
        } else {
            let cells = [("68", "h"), ("69", "i"), ("0A", "\\n")];
            for (i, (hex, shown)) in cells.iter().enumerate() {
                let x = 204.0 + 64.0 * i as f64;
                svg.rect(
                    (x, 128.0, 60.0, 24.0),
                    5.0,
                    if self.step == 5 {
                        "lf-c1 lf-flash"
                    } else {
                        "lf-c1"
                    },
                );
                svg.text(
                    (x + 30.0, 144.5),
                    "lf-mid lf-mono lf-small",
                    &format!("{hex} '{shown}'"),
                );
            }
        }
        svg.text(
            (204.0, 168.0),
            "lf-small lf-muted",
            if self.case == Case::Closed {
                "descriptor 1: closed"
            } else {
                "descriptor 1: the terminal"
            },
        );
        if self.written() {
            svg.rect((204.0, 174.0, 188.0, 24.0), 5.0, "lf-fill-good");
            svg.text((298.0, 190.5), "lf-mid lf-mono lf-bold", "hi");
        } else {
            svg.rect((204.0, 174.0, 188.0, 24.0), 5.0, "lf-box");
            svg.text(
                (298.0, 190.0),
                "lf-mid lf-small lf-muted",
                "nothing written",
            );
        }
    }
}

impl Figure for Trap {
    fn size(&self) -> (u32, u32) {
        (400, 294)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_modes(&mut svg);
        self.draw_registers(&mut svg);
        self.draw_world(&mut svg);
        for (i, name) in STEPS.iter().enumerate() {
            let x = 8.0 + 55.0 * i as f64;
            let here = i == self.step;
            svg.hit(
                &format!("step:{i}"),
                &format!("Step {}: {name}", i + 1),
                |s| {
                    s.rect(
                        (x, 208.0, 52.0, 24.0),
                        5.0,
                        if here { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + 26.0, 223.5),
                        if here {
                            "lf-mid lf-tiny lf-on-ink"
                        } else if i < self.step {
                            "lf-mid lf-tiny"
                        } else {
                            "lf-mid lf-tiny lf-muted"
                        },
                        name,
                    );
                },
            );
        }
        explain(&mut svg, 252.0, &self.told());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let case = Case::ALL.iter().position(|c| *c == self.case).unwrap_or(0);
        vec![
            pick(
                "arch",
                "Processor",
                &[ISAS[0].name, ISAS[1].name, ISAS[2].name],
                self.isa,
            ),
            pick(
                "case",
                "What is wrong",
                &["Nothing", "Descriptor closed", "Bad address"],
                case,
            ),
            button("step", "Next step", self.step < Self::LAST),
            button("reset", "Start again", self.step > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(arch) = action.picked("arch") {
            self.isa = arch.min(ISAS.len() - 1);
        }
        if let Some(case) = action.picked("case") {
            self.case = Case::ALL[case.min(Case::ALL.len() - 1)];
        }
        match action.pressed() {
            Some("step") => self.step = (self.step + 1).min(Self::LAST),
            Some("reset") => self.step = 0,
            _ => {}
        }
        if let Some(step) = action.hit("step:").and_then(|s| s.parse::<usize>().ok())
            && step <= Self::LAST
        {
            self.step = step;
        }
    }

    fn readout(&self) -> String {
        format!(
            "{}, step {} of {}, in {} mode. {}",
            self.isa().name,
            self.step + 1,
            STEPS.len(),
            if self.in_kernel() { "kernel" } else { "user" },
            self.told()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "arch" => want == self.isa().key,
            "case" => want == self.case.key(),
            "step" => want.parse() == Ok(self.step),
            "mode" => (want == "kernel") == self.in_kernel(),
            "ret" => self.returned().is_some() && want.parse().ok() == self.returned(),
            "done" => (want == "1") == (self.step == Self::LAST),
            _ => false,
        })
    }
}

// The calls a copy makes.

/// How many calls a loop of `read` and `write` makes to copy 2^`size`
/// bytes through a buffer of 2^`buffer` bytes: one of each per buffer,
/// and at least one of each. The last `read`, which returns 0, is left out.
fn copy_calls(size: u32, buffer: u32) -> u64 {
    2 << size.saturating_sub(buffer)
}

/// Copying a file with `read` and `write`: the calls, what they cost, and
/// what the copying itself costs.
#[derive(Clone, Debug)]
pub struct Buffer {
    /// The file's size and the buffer's, as powers of two.
    size: u32,
    buffer: u32,
    /// What one call costs before it does any work, in nanoseconds.
    cost: u32,
}

impl Buffer {
    const SIZE: (u32, u32) = (20, 40);
    const BUFFER: (u32, u32) = (0, 24);
    const COST: (u32, u32) = (100, 2000);
    /// The copying moves 2³¹ bytes a second: 2 GiB.
    const RATE: i32 = 31;

    /// `size` and `buffer` are exponents of two (30 is 1 GiB, 12 is
    /// 4 KiB); `cost` is in nanoseconds.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            size: whole(spec, "size", 30, Self::SIZE),
            buffer: whole(spec, "buffer", 12, Self::BUFFER),
            cost: stop(
                spec.number("cost", 500.0) / 100.0,
                Self::COST.0 / 100,
                Self::COST.1 / 100,
            ) * 100,
        }
    }

    fn calls(&self) -> u64 {
        copy_calls(self.size, self.buffer)
    }

    /// The seconds the calls cost with a buffer of 2^`buffer` bytes.
    fn overhead_at(&self, buffer: u32) -> f64 {
        copy_calls(self.size, buffer) as f64 * f64::from(self.cost) * 1e-9
    }

    fn overhead(&self) -> f64 {
        self.overhead_at(self.buffer)
    }

    /// The seconds the copying itself takes, whatever the buffer.
    fn copying(&self) -> f64 {
        2f64.powi(self.size as i32 - Self::RATE)
    }

    fn total(&self) -> f64 {
        self.overhead() + self.copying()
    }

    /// The part of the total that is call overhead, from 0 to 1.
    fn share(&self) -> f64 {
        self.overhead() / self.total()
    }

    fn cost_text(&self) -> String {
        format!("{} µs", tidy(f64::from(self.cost) / 1000.0, 1))
    }

    fn sizes(&self) -> (String, String) {
        (
            bytes(2f64.powi(self.size as i32)),
            bytes(2f64.powi(self.buffer as i32)),
        )
    }

    /// The total time against the buffer size, on a scale of tens.
    fn draw_curve(&self, svg: &mut Svg) {
        let (left, top, width, height) = (8.0, 138.0, 384.0, 112.0);
        let copying = self.copying();
        let total_at = |buffer: u32| self.overhead_at(buffer) + copying;
        let (low, high) = (copying.log10(), total_at(0).log10());
        let x = |buffer: u32| left + width * f64::from(buffer) / f64::from(Self::BUFFER.1);
        let y = |seconds: f64| top + height * (high - seconds.log10()) / (high - low);
        svg.text(
            (200.0, 130.0),
            "lf-mid lf-small lf-muted",
            "total time by buffer size · each line is 10× the one below",
        );
        // A line at every power of ten of seconds.
        #[allow(clippy::cast_possible_truncation)]
        let (first, last) = (low.ceil() as i32, high.floor() as i32);
        for power in first..=last {
            let line = y(10f64.powi(power));
            svg.line((left, line), (left + width, line), "lf-rule");
        }
        svg.line(
            (left, top + height),
            (left + width, top + height),
            "lf-line lf-thin lf-dash",
        );
        let mut path = String::new();
        for buffer in Self::BUFFER.0..=Self::BUFFER.1 {
            let letter = if buffer == 0 { 'M' } else { 'L' };
            path.push_str(&format!(
                "{letter}{:.1} {:.1} ",
                x(buffer),
                y(total_at(buffer))
            ));
        }
        svg.path(path.trim_end(), "lf-none lf-accent-line");
        svg.circle((x(self.buffer), y(self.total())), 5.0, "lf-dot lf-on");
        // The labels sit where the curve never goes: it falls from the
        // top left and runs along the floor to the right.
        svg.text(
            (60.0, top + 8.0),
            "lf-small lf-muted",
            &format!("1 B: {}", span(total_at(0))),
        );
        svg.text(
            (392.0, top + 8.0),
            "lf-end lf-small lf-bold",
            &format!("{}: {} in all", self.sizes().1, span(self.total())),
        );
        svg.text(
            (12.0, top + height - 6.0),
            "lf-small lf-muted",
            &format!("copying: {}", span(copying)),
        );
        let marks = [
            (0, "1 B", ""),
            (10, "1 KiB", "lf-mid "),
            (20, "1 MiB", "lf-mid "),
        ];
        for (buffer, name, sits) in marks {
            svg.text(
                (x(buffer), top + height + 16.0),
                &format!("{sits}lf-small lf-muted"),
                name,
            );
        }
        svg.text(
            (left + width, top + height + 16.0),
            "lf-end lf-small lf-muted",
            "16 MiB",
        );
    }
}

impl Figure for Buffer {
    fn size(&self) -> (u32, u32) {
        (400, 274)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (size, buffer) = self.sizes();
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-small lf-muted",
            &format!("copy {size} with read and write, {buffer} at a time"),
        );
        let sum = if self.buffer >= self.size {
            "one read and one write: 2 calls".to_owned()
        } else {
            format!(
                "2 × 2{} ÷ 2{} = {} calls",
                superscript(self.size),
                superscript(self.buffer),
                grouped(u128::from(self.calls()))
            )
        };
        svg.text((200.0, 42.0), "lf-mid lf-big", &sum);
        svg.text(
            (200.0, 62.0),
            "lf-mid lf-small",
            &format!(
                "at {} a call: {} of overhead",
                self.cost_text(),
                span(self.overhead())
            ),
        );
        // One bar for the total: the calls, then the copying.
        let (left, full) = (8.0, 384.0);
        let share = self.share();
        let calls = (full * share).clamp(1.5, full - 1.5);
        svg.rect((left, 74.0, calls, 24.0), 3.0, "lf-fill-bad");
        svg.rect(
            (left + calls, 74.0, full - calls, 24.0),
            3.0,
            "lf-fill-good",
        );
        svg.text(
            (left, 114.0),
            "lf-small",
            &format!("calls: {} · {}", span(self.overhead()), percent(share)),
        );
        svg.text(
            (left + full, 114.0),
            "lf-end lf-small",
            &format!(
                "copying: {} · {}",
                span(self.copying()),
                percent(1.0 - share)
            ),
        );
        self.draw_curve(&mut svg);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (size, buffer) = self.sizes();
        vec![
            slider(
                "buffer",
                "Buffer",
                (f64::from(Self::BUFFER.0), f64::from(Self::BUFFER.1), 1.0),
                f64::from(self.buffer),
                buffer,
            ),
            slider(
                "cost",
                "One call costs",
                (f64::from(Self::COST.0), f64::from(Self::COST.1), 100.0),
                f64::from(self.cost),
                self.cost_text(),
            ),
            slider(
                "size",
                "File",
                (f64::from(Self::SIZE.0), f64::from(Self::SIZE.1), 1.0),
                f64::from(self.size),
                size,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("buffer") {
            self.buffer = stop(value, Self::BUFFER.0, Self::BUFFER.1);
        }
        if let Some(value) = action.set("cost") {
            self.cost = stop(value / 100.0, Self::COST.0 / 100, Self::COST.1 / 100) * 100;
        }
        if let Some(value) = action.set("size") {
            self.size = stop(value, Self::SIZE.0, Self::SIZE.1);
        }
    }

    fn readout(&self) -> String {
        let (size, buffer) = self.sizes();
        format!(
            "Copying {size} through a buffer of {buffer} takes {} calls; at {} each that is {} of overhead beside {} of copying, {} of the {} in all.",
            grouped(u128::from(self.calls())),
            self.cost_text(),
            span(self.overhead()),
            span(self.copying()),
            percent(self.share()),
            span(self.total())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let number = |want: &str| want.parse::<f64>().ok();
        all_wanted(goal, |key, want| match key {
            "size" => want.parse() == Ok(self.size),
            "buffer" => want.parse() == Ok(self.buffer),
            "cost" => want.parse() == Ok(self.cost),
            "calls" => want.parse() == Ok(self.calls()),
            "share_max" => number(want).is_some_and(|w| self.share() * 100.0 <= w),
            "share_min" => number(want).is_some_and(|w| self.share() * 100.0 >= w),
            "overhead_max" => number(want).is_some_and(|w| self.overhead() <= w),
            "overhead_min" => number(want).is_some_and(|w| self.overhead() >= w),
            _ => false,
        })
    }
}

// A process's table of open files, and the calls that change it.

/// One open file as the kernel keeps it: what it is and how far the
/// reading has got.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenFile {
    name: &'static str,
    /// Its length in bytes; `None` for the terminal.
    size: Option<u64>,
    /// The position the next `read` starts at.
    at: u64,
}

const TERMINAL: &str = "the terminal";
const CACHE: &str = "/etc/ld.so.cache";
const LIBC: &str = "/usr/lib/aarch64-linux-gnu/libc.so.6";
const NOTES: &str = "notes.txt";
const MISSING: &str = "nothere.txt";
const SHADOW: &str = "/etc/shadow";

/// The files of the model's disk: a path's length in bytes, or why it
/// cannot be opened for reading. The lengths are those of the server the
/// trace was taken on.
fn lookup(path: &str) -> Result<u64, Errno> {
    match path {
        CACHE => Ok(17_239),
        LIBC => Ok(1_788_240),
        NOTES => Ok(14),
        // Readable by root and the group shadow only.
        SHADOW => Err(Errno::Acces),
        _ => Err(Errno::Noent),
    }
}

/// A path as the drawing has room to show it.
fn short(path: &str) -> &str {
    if path == LIBC { "…/libc.so.6" } else { path }
}

/// A process's descriptors: slot n is descriptor n.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fds {
    slots: Vec<Option<OpenFile>>,
    /// No descriptor may get this number or a higher one (`ulimit -n`).
    limit: usize,
}

impl Fds {
    /// A table as a shell hands it over: 0, 1 and 2 on the terminal
    /// (0 left closed when `stdin` is false).
    fn new(slots: usize, limit: usize, stdin: bool) -> Self {
        let mut me = Self {
            slots: vec![None; slots],
            limit,
        };
        for (fd, slot) in me.slots.iter_mut().enumerate().take(3) {
            if fd > 0 || stdin {
                *slot = Some(OpenFile {
                    name: TERMINAL,
                    size: None,
                    at: 0,
                });
            }
        }
        me
    }

    /// The number the next open gets: the lowest free one under the limit.
    fn lowest_free(&self) -> Option<usize> {
        self.slots.iter().take(self.limit).position(Option::is_none)
    }

    fn count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    fn is_open(&self, fd: usize) -> bool {
        self.slots.get(fd).is_some_and(Option::is_some)
    }

    /// The kernel reserves the number first and looks at the path second,
    /// so a full table fails even for a path that does not exist.
    fn openat(&mut self, path: &'static str) -> Result<usize, Errno> {
        let fd = self.lowest_free().ok_or(Errno::Mfile)?;
        let size = lookup(path)?;
        self.slots[fd] = Some(OpenFile {
            name: path,
            size: Some(size),
            at: 0,
        });
        Ok(fd)
    }

    /// Up to `want` bytes from where the last read stopped: as many as
    /// are left, and 0 at the end.
    fn read(&mut self, fd: usize, want: u64) -> Result<u64, Errno> {
        let file = self
            .slots
            .get_mut(fd)
            .and_then(Option::as_mut)
            .ok_or(Errno::Badf)?;
        let left = file.size.unwrap_or(0).saturating_sub(file.at);
        let got = want.min(left);
        file.at += got;
        Ok(got)
    }

    fn write(&self, fd: usize, count: u64) -> Result<u64, Errno> {
        if self.is_open(fd) {
            Ok(count)
        } else {
            Err(Errno::Badf)
        }
    }

    fn close(&mut self, fd: usize) -> Result<(), Errno> {
        self.slots
            .get_mut(fd)
            .and_then(Option::take)
            .map(|_| ())
            .ok_or(Errno::Badf)
    }

    /// What descriptor `fd` is, in words.
    fn describe(&self, fd: usize) -> String {
        match self.slots.get(fd).and_then(Option::as_ref) {
            None => "free".to_owned(),
            Some(file) => match file.size {
                None => {
                    let role = ["standard input", "standard output", "standard error"];
                    match role.get(fd) {
                        Some(role) => format!("{} ({role})", file.name),
                        None => file.name.to_owned(),
                    }
                }
                Some(size) => format!(
                    "{} · position {} of {} bytes",
                    short(file.name),
                    grouped(u128::from(file.at)),
                    grouped(u128::from(size))
                ),
            },
        }
    }
}

/// A result as `strace` prints it after the `=`, with the error's text
/// apart (the drawing puts it on a row of its own).
fn printed(result: Result<u64, Errno>) -> (String, Option<String>) {
    match result {
        Ok(value) => (value.to_string(), None),
        Err(errno) => (
            format!("-1 {}", errno.name()),
            Some(format!("({})", errno.text())),
        ),
    }
}

// A trace, and the table beside it.

/// One line of a trace, with the table as the call left it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    /// The call as `strace` prints it, up to the `=`.
    call: String,
    /// What it printed after the `=`.
    result: String,
    /// A second row: the text of an error, or the line that ends a trace.
    more: Option<String>,
    /// What happened, in words.
    told: String,
    table: Fds,
    /// The descriptor the call changed.
    touched: Option<usize>,
}

/// What GNU `cat` is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Program {
    One,
    Missing,
    Two,
    NoStdin,
}

impl Program {
    const ALL: [Self; 4] = [Self::One, Self::Missing, Self::Two, Self::NoStdin];

    fn key(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Missing => "missing",
            Self::Two => "two",
            Self::NoStdin => "nostdin",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::One => "gnucat notes.txt",
            Self::Missing => "gnucat nothere.txt",
            Self::Two => "gnucat notes.txt notes.txt",
            Self::NoStdin => "gnucat notes.txt <&-",
        }
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            Self::One | Self::NoStdin => &[NOTES],
            Self::Missing => &[MISSING],
            Self::Two => &[NOTES, NOTES],
        }
    }

    fn stdin(self) -> bool {
        self != Self::NoStdin
    }
}

/// A process being traced: its table, and the lines so far.
#[derive(Clone, Debug)]
struct Run {
    fds: Fds,
    lines: Vec<Line>,
}

impl Run {
    fn note(&mut self, call: String, result: Result<u64, Errno>, fd: Option<usize>, told: String) {
        let (result, more) = printed(result);
        self.lines.push(Line {
            call,
            result,
            more,
            told,
            table: self.fds.clone(),
            touched: fd,
        });
    }

    fn open(
        &mut self,
        path: &'static str,
        flags: &str,
        told: impl Fn(Result<usize, Errno>) -> String,
    ) -> Result<usize, Errno> {
        let got = self.fds.openat(path);
        self.note(
            format!("openat(AT_FDCWD, \"{}\", {flags})", short(path)),
            got.map(|fd| fd as u64),
            got.ok(),
            told(got),
        );
        got
    }

    /// A read of up to `want` bytes; `data` is how `strace` shows them
    /// when any come.
    fn read(&mut self, fd: usize, want: u64, data: &str, told: impl Fn(u64) -> String) -> u64 {
        let got = self.fds.read(fd, want);
        let count = got.unwrap_or(0);
        let shown = if count == 0 { "\"\"" } else { data };
        self.note(
            format!("read({fd}, {shown}, {want})"),
            got,
            Some(fd),
            told(count),
        );
        count
    }

    fn write(&mut self, fd: usize, data: &str, count: u64, told: &str) {
        let result = self.fds.write(fd, count);
        self.note(
            format!("write({fd}, {data}, {count})"),
            result,
            Some(fd),
            told.to_owned(),
        );
    }

    fn close(&mut self, fd: usize, told: &str) {
        let result = self.fds.close(fd).map(|()| 0);
        self.note(format!("close({fd})"), result, Some(fd), told.to_owned());
    }
}

/// How `strace` shows the 14 bytes of the file, and the start of the C
/// library.
const DATA: &str = r#""one\ntwo\nthree\n""#;
const ELF: &str = r#""\177ELF\2\1\1\3"..."#;
/// The bytes GNU `cat` 9.7 asks for at a time: 256 KiB.
const CAT_BUFFER: u64 = 262_144;

/// The trace of GNU `cat`: its own logic run against the table. The
/// calls that map memory, `fstat` and the start-up calls are left out.
fn cat(program: Program) -> Vec<Line> {
    let mut run = Run {
        fds: Fds::new(8, 1024, program.stdin()),
        lines: Vec::new(),
    };
    run.note(
        "execve(\"/usr/bin/gnucat\", [\"gnucat\", …], …)".to_owned(),
        Ok(0),
        None,
        if program.stdin() {
            "execve starts the program. It inherits descriptors 0, 1 and 2 from the shell: standard input, output and error, here all the terminal.".to_owned()
        } else {
            "execve starts the program. It inherits 1 and 2 from the shell, which closed 0 first: there is no standard input.".to_owned()
        },
    );
    // The loader finds and maps the C library before cat's own code runs.
    if let Ok(fd) = run.open(CACHE, "O_RDONLY|…", |got| match got {
        Ok(fd) => format!(
            "Before cat's own code runs, the loader looks up where the shared libraries are. openat gives it {fd}, the lowest free number."
        ),
        Err(errno) => format!("The loader cannot open its list: {}.", errno.name()),
    }) {
        run.close(
            fd,
            &format!("The loader has mapped that file into memory and closes it. Number {fd} is free again."),
        );
    }
    if let Ok(fd) = run.open(LIBC, "O_RDONLY|…", |got| match got {
        Ok(fd) => format!("It opens the C library and gets {fd} once more: the number was free."),
        Err(errno) => format!("The loader cannot open the C library: {}.", errno.name()),
    }) {
        run.read(fd, 832, ELF, |got| {
            format!("It reads the first {got} bytes, the header that says how to map the library. The mapping itself is done by mmap, left out here.")
        });
        run.close(
            fd,
            &format!("The library is mapped, and a mapping outlives its descriptor. Number {fd} is free again."),
        );
    }
    let mut status = 0;
    for &name in program.files() {
        let opened = run.open(name, "O_RDONLY", |got| match got {
            Ok(fd) => format!(
                "Now cat itself: it opens its argument for reading and gets {fd}, the lowest free number."
            ),
            Err(errno) => format!(
                "No file of that name: the kernel returns −{}, which strace shows as −1 {}. No descriptor is used up.",
                errno.number(),
                errno.name()
            ),
        });
        match opened {
            Ok(fd) => {
                loop {
                    let got = run.read(fd, CAT_BUFFER, DATA, |got| {
                        if got == 0 {
                            "cat asks again, because a short read does not prove the end. 0 bytes does: this is the end of the file.".to_owned()
                        } else {
                            format!("cat asks for up to 262 144 bytes. The file holds {got}, so {got} come back and the position moves on by {got}.")
                        }
                    });
                    if got == 0 {
                        break;
                    }
                    run.write(
                        1,
                        DATA,
                        got,
                        &format!(
                            "The {got} bytes go to descriptor 1, the terminal. All {got} are taken."
                        ),
                    );
                }
                run.close(fd, &format!("cat closes the file. Number {fd} is free."));
            }
            Err(errno) => {
                let parts = [
                    (
                        "\"gnucat: \"".to_owned(),
                        8,
                        "cat complains on descriptor 2, standard error, piece by piece. First its own name.",
                    ),
                    (
                        format!("\"{name}\""),
                        name.len() as u64,
                        "Then the name of the file.",
                    ),
                    (
                        format!("\": {}\"", errno.text()),
                        errno.text().len() as u64 + 2,
                        "Then the text of the error, the same text that strace printed.",
                    ),
                    ("\"\\n\"".to_owned(), 1, "And a newline."),
                ];
                for (data, count, told) in parts {
                    run.write(2, &data, count, told);
                }
                status = 1;
            }
        }
    }
    run.close(1, "On its way out cat closes standard output,");
    run.close(2, "and standard error.");
    // The process ends: the kernel closes whatever is still open.
    run.fds.slots.fill(None);
    let (call, told) = (
        format!("exit_group({status})"),
        format!(
            "exit_group ends the process with status {status} and never returns, which strace shows as a question mark. The kernel closes whatever is still open."
        ),
    );
    run.lines.push(Line {
        call,
        result: "?".to_owned(),
        more: Some(format!("+++ exited with {status} +++")),
        told,
        table: run.fds.clone(),
        touched: None,
    });
    run.lines
}

/// A row of the trace as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Done,
    Latest,
    Next,
    /// An error's text, under its call.
    Text,
    /// The line that ends a trace.
    End,
}

/// A trace of GNU `cat` revealed a call at a time, beside the process's
/// table of descriptors.
#[derive(Clone, Debug)]
pub struct Trace {
    program: Program,
    lines: Vec<Line>,
    /// How many lines are shown.
    at: usize,
    start: usize,
    /// Nothing can be stepped or picked: a state to predict from.
    fixed: bool,
}

impl Trace {
    /// The rows of the trace that fit, and of the table.
    const WINDOW: usize = 8;
    const SLOTS: usize = 4;

    /// `program` is `one`, `missing`, `two` or `nostdin`; `at` is how
    /// many calls are shown at the start; `fixed` takes the controls away.
    pub fn new(spec: &FigureSpec) -> Self {
        let key = spec.text("program", "one");
        let program = Program::ALL
            .into_iter()
            .find(|p| p.key() == key)
            .unwrap_or(Program::One);
        let lines = cat(program);
        let start = usize::try_from(spec.whole("at", 0))
            .unwrap_or(0)
            .min(lines.len());
        Self {
            program,
            lines,
            at: start,
            start,
            fixed: spec.flag("fixed"),
        }
    }

    fn done(&self) -> bool {
        self.at >= self.lines.len()
    }

    /// The line shown last.
    fn latest(&self) -> Option<&Line> {
        self.at.checked_sub(1).and_then(|i| self.lines.get(i))
    }

    /// The table as it is now.
    fn table(&self) -> Fds {
        self.latest().map_or_else(
            || Fds::new(8, 1024, self.program.stdin()),
            |line| line.table.clone(),
        )
    }

    fn told(&self) -> String {
        match self.latest() {
            Some(line) => line.told.clone(),
            None => "The shell is about to start the program. The table is what the program will inherit.".to_owned(),
        }
    }

    /// The rows to draw: what has been shown, and the call that comes
    /// next with its result still hidden.
    fn rows(&self) -> Vec<(String, String, Row)> {
        let mut rows = Vec::new();
        for (i, line) in self.lines.iter().take(self.at).enumerate() {
            let kind = if i + 1 == self.at {
                Row::Latest
            } else {
                Row::Done
            };
            rows.push((line.call.clone(), format!("= {}", line.result), kind));
            if let Some(more) = &line.more {
                if more.starts_with('+') {
                    rows.push((more.clone(), String::new(), Row::End));
                } else {
                    rows.push((String::new(), more.clone(), Row::Text));
                }
            }
        }
        if let Some(next) = self.lines.get(self.at) {
            rows.push((next.call.clone(), "= ?".to_owned(), Row::Next));
        }
        rows
    }
}

impl Figure for Trace {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-mono lf-muted",
            &format!("$ strace {}", self.program.command()),
        );
        svg.text(
            (392.0, 14.0),
            "lf-end lf-small lf-muted",
            &format!("{} of {} calls", self.at, self.lines.len()),
        );
        let rows = self.rows();
        let skip = rows.len().saturating_sub(Self::WINDOW);
        for (i, (left, right, kind)) in rows.iter().skip(skip).enumerate() {
            let y = 34.0 + 16.0 * i as f64;
            if *kind == Row::Latest {
                svg.rect((4.0, y - 11.5, 392.0, 16.0), 3.0, "lf-soft");
            }
            let class = match kind {
                Row::Latest => "lf-small lf-mono lf-bold",
                Row::Next | Row::End => "lf-small lf-mono lf-muted",
                Row::Done | Row::Text => "lf-small lf-mono",
            };
            if !left.is_empty() {
                svg.text((8.0, y), class, left);
            }
            if !right.is_empty() {
                svg.text((392.0, y), &format!("lf-end {class}"), right);
            }
        }
        svg.line((8.0, 158.0), (392.0, 158.0), "lf-rule");
        svg.text(
            (8.0, 174.0),
            "lf-small lf-muted",
            "the process's table of open files: one row per descriptor",
        );
        let table = self.table();
        let touched = self.latest().and_then(|line| line.touched);
        for fd in 0..Self::SLOTS {
            let y = 182.0 + 26.0 * fd as f64;
            let open = table.is_open(fd);
            let class = match (open, touched == Some(fd)) {
                (true, true) => "lf-c2 lf-flash",
                (true, false) => "lf-c2",
                (false, true) => "lf-box lf-flash",
                (false, false) => "lf-box",
            };
            svg.rect((8.0, y, 384.0, 22.0), 5.0, class);
            svg.text((18.0, y + 15.5), "lf-mono lf-bold", &fd.to_string());
            svg.text(
                (38.0, y + 15.0),
                if open {
                    "lf-small"
                } else {
                    "lf-small lf-muted"
                },
                &table.describe(fd),
            );
        }
        explain(&mut svg, 300.0, &self.told());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        if self.fixed {
            return Vec::new();
        }
        let program = Program::ALL
            .iter()
            .position(|p| *p == self.program)
            .unwrap_or(0);
        vec![
            pick(
                "program",
                "cat is given",
                &["notes.txt", "nothere.txt", "Two files", "No stdin"],
                program,
            ),
            button("step", "Next call", !self.done()),
            button("reset", "Start again", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if self.fixed {
            return;
        }
        if let Some(program) = action.picked("program") {
            self.program = Program::ALL[program.min(Program::ALL.len() - 1)];
            self.lines = cat(self.program);
            self.at = 0;
            self.start = 0;
        }
        match action.pressed() {
            Some("step") => self.at = (self.at + 1).min(self.lines.len()),
            Some("reset") => self.at = self.start.min(self.lines.len()),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let open = self.table().count();
        let holds = format!("{} open", counted(open, "descriptor is", "descriptors are"));
        match self.latest() {
            None => format!(
                "None of the {} calls of {} is shown yet, and {holds}.",
                self.lines.len(),
                self.program.command()
            ),
            Some(line) => format!(
                "Call {} of {} of {}: {} = {}{}. {} Now {holds}.",
                self.at,
                self.lines.len(),
                self.program.command(),
                line.call,
                line.result,
                line.more
                    .as_ref()
                    .filter(|more| more.starts_with('('))
                    .map_or_else(String::new, |more| format!(" {more}")),
                line.told
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "program" => want == self.program.key(),
            "at" => want.parse() == Ok(self.at),
            "done" => (want == "1") == self.done(),
            "open" => want.parse() == Ok(self.table().count()),
            "last" => self.latest().is_some_and(|line| line.result == want),
            _ => false,
        })
    }
}

// The table with a limit, and the ways an open fails.

/// The paths the table's `openat` can be given.
const PATHS: [&str; 3] = [NOTES, MISSING, SHADOW];

/// What the last call on the table was.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Last {
    /// The call as `strace` prints it, up to the `=`.
    call: String,
    /// A descriptor (or 0 for a close), or the error.
    result: Result<u64, Errno>,
    touched: Option<usize>,
    closed: bool,
}

/// A process's descriptors with a limit to run into: `openat` takes the
/// lowest free number or fails, and a press on a row closes it.
#[derive(Clone, Debug)]
pub struct Table {
    fds: Fds,
    path: usize,
    last: Option<Last>,
    /// How it started, to start again.
    start: (usize, usize),
}

impl Table {
    const SLOTS: usize = 16;
    const LIMIT: (u32, u32) = (4, 16);

    /// `limit` is `ulimit -n` (4 to 16), and `open` how many files are
    /// open at the start beside the standard three.
    pub fn new(spec: &FigureSpec) -> Self {
        let limit = whole(spec, "limit", 8, Self::LIMIT) as usize;
        let open = whole(spec, "open", 0, (0, 13)) as usize;
        let mut me = Self {
            fds: Fds::new(Self::SLOTS, limit, true),
            path: 0,
            last: None,
            start: (limit, open),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        let (limit, open) = self.start;
        self.fds = Fds::new(Self::SLOTS, limit, true);
        for _ in 0..open {
            let _ = self.fds.openat(NOTES);
        }
        self.last = None;
    }

    fn open(&mut self) {
        let path = PATHS[self.path];
        let got = self.fds.openat(path);
        self.last = Some(Last {
            call: format!("openat(AT_FDCWD, \"{path}\", O_RDONLY)"),
            result: got.map(|fd| fd as u64),
            touched: got.ok(),
            closed: false,
        });
    }

    fn close(&mut self, fd: usize) {
        if self.fds.close(fd).is_ok() {
            self.last = Some(Last {
                call: format!("close({fd})"),
                result: Ok(0),
                touched: Some(fd),
                closed: true,
            });
        }
    }

    /// What the next `openat` will meet.
    fn outlook(&self) -> String {
        match self.fds.lowest_free() {
            Some(fd) => format!("the next openat gets {fd}"),
            None => "the next openat fails".to_owned(),
        }
    }

    /// What the last call's result means.
    fn meaning(&self) -> String {
        match &self.last {
            None => "Press openat to make the call.".to_owned(),
            Some(last) => match (last.result, last.closed) {
                (Ok(_), true) => format!(
                    "the register holds 0: done, and {} is free again",
                    last.touched.unwrap_or(0)
                ),
                (Ok(fd), false) => format!("the register holds {fd}: the lowest free number"),
                (Err(errno), _) => format!(
                    "the register holds −{}: the C library returns −1, errno = {}",
                    errno.number(),
                    errno.number()
                ),
            },
        }
    }
}

impl Figure for Table {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        match &self.last {
            None => {
                svg.text(
                    (8.0, 16.0),
                    "lf-small lf-muted",
                    "no call yet · a real limit is 1 024 or more, this one is small",
                );
            }
            Some(last) => {
                let (result, more) = printed(last.result);
                svg.text(
                    (8.0, 16.0),
                    "lf-small lf-mono lf-bold",
                    &format!("{} = {result}", last.call),
                );
                if let Some(more) = more {
                    svg.text((8.0, 32.0), "lf-small lf-mono", &more);
                }
            }
        }
        svg.text(
            (8.0, 50.0),
            if self.last.as_ref().is_some_and(|l| l.result.is_err()) {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &self.meaning(),
        );
        let touched = self.last.as_ref().and_then(|last| last.touched);
        for (fd, slot) in self.fds.slots.iter().enumerate().take(Self::SLOTS) {
            let x = if fd < 8 { 8.0 } else { 204.0 };
            let y = 62.0 + 26.0 * (fd % 8) as f64;
            let open = slot.as_ref();
            let flash = if touched == Some(fd) { " lf-flash" } else { "" };
            let what = match open {
                Some(file) => file.name,
                None if fd < self.fds.limit => "free",
                None => "past the limit",
            };
            let class = match open {
                Some(_) => format!("lf-bit lf-c2{flash}"),
                None if fd < self.fds.limit => format!("lf-box{flash}"),
                None => "lf-soft".to_owned(),
            };
            let draw = |s: &mut Svg| {
                s.rect((x, y, 188.0, 22.0), 5.0, &class);
                s.text(
                    (x + 22.0, y + 15.5),
                    "lf-end lf-mono lf-bold",
                    &fd.to_string(),
                );
                s.text(
                    (x + 32.0, y + 15.0),
                    if open.is_some() {
                        "lf-small"
                    } else {
                        "lf-small lf-muted"
                    },
                    what,
                );
            };
            if open.is_some() {
                svg.hit(
                    &format!("fd:{fd}"),
                    &format!("Descriptor {fd}, {what}: close it"),
                    draw,
                );
            } else {
                draw(&mut svg);
            }
        }
        svg.text(
            (200.0, 286.0),
            "lf-mid lf-small",
            &format!(
                "{} open · ulimit -n {} · {}",
                self.fds.count(),
                self.fds.limit,
                self.outlook()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("path", "Path", &PATHS, self.path),
            button("open", "openat", true),
            slider(
                "limit",
                "ulimit -n",
                (f64::from(Self::LIMIT.0), f64::from(Self::LIMIT.1), 1.0),
                self.fds.limit as f64,
                self.fds.limit.to_string(),
            ),
            button("reset", "Start again", self.last.is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(path) = action.picked("path") {
            self.path = path.min(PATHS.len() - 1);
        }
        if let Some(limit) = action.set("limit") {
            // Lowering the limit closes nothing: it only bounds new numbers.
            self.fds.limit = stop(limit, Self::LIMIT.0, Self::LIMIT.1) as usize;
        }
        match action.pressed() {
            Some("open") => self.open(),
            Some("reset") => self.reset(),
            _ => {}
        }
        if let Some(fd) = action.hit("fd:").and_then(|fd| fd.parse::<usize>().ok()) {
            self.close(fd);
        }
    }

    fn readout(&self) -> String {
        let state = format!(
            "With ulimit -n at {}, {} open",
            self.fds.limit,
            counted(self.fds.count(), "descriptor is", "descriptors are")
        );
        match &self.last {
            None => format!("{state} and no call has been made yet; {}.", self.outlook()),
            Some(last) => {
                let (result, more) = printed(last.result);
                let more = more.map_or_else(String::new, |more| format!(" {more}"));
                format!(
                    "{state}. The last call was {} = {result}{more}: {}; {}.",
                    last.call,
                    self.meaning(),
                    self.outlook()
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let last = self.last.as_ref();
        all_wanted(goal, |key, want| match key {
            // What the last openat returned.
            "ret" => {
                last.is_some_and(|l| !l.closed && l.result.is_ok_and(|fd| want.parse() == Ok(fd)))
            }
            "errno" => last.is_some_and(|l| l.result.is_err_and(|e| e.name() == want)),
            "open" => want.parse() == Ok(self.fds.count()),
            "limit" => want.parse() == Ok(self.fds.limit),
            "free" => match self.fds.lowest_free() {
                Some(fd) => want.parse() == Ok(fd),
                None => want == "none",
            },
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.syscalls.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.syscalls.{key}");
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

    /// Every text of a drawing: where it is, its classes and what it says.
    fn texts(drawing: &str) -> Vec<(f64, f64, String, String)> {
        drawing
            .split("<text ")
            .skip(1)
            .map(|rest| {
                let attr = |name: &str| {
                    rest.split(&format!("{name}=\""))
                        .nth(1)
                        .and_then(|r| r.split('"').next())
                        .unwrap_or("")
                        .to_owned()
                };
                let said = rest
                    .split_once('>')
                    .and_then(|(_, r)| r.split("</text>").next())
                    .unwrap_or("")
                    .replace("&quot;", "\"")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                (
                    attr("x").parse().expect("x"),
                    attr("y").parse().expect("y"),
                    attr("class"),
                    said,
                )
            })
            .collect()
    }

    /// Where a text starts and ends, by a careful guess at its width.
    fn extent(x: f64, class: &str, said: &str) -> (f64, f64) {
        let has = |name: &str| class.split(' ').any(|c| c == name);
        let size = if has("lf-digit") {
            20.0
        } else if has("lf-big") {
            17.0
        } else if has("lf-small") {
            11.0
        } else if has("lf-tiny") {
            9.5
        } else {
            13.0
        };
        let wide = ["lf-mono", "lf-digit", "lf-bold", "lf-big"];
        let each = if wide.into_iter().any(has) { 0.6 } else { 0.56 };
        let width = said.chars().count() as f64 * size * each;
        if has("lf-mid") {
            (x - width / 2.0, x + width / 2.0)
        } else if has("lf-end") {
            (x - width, x)
        } else {
            (x, x + width)
        }
    }

    /// No text of the figure leaves the drawing, and no two on one line
    /// run into each other.
    fn fits(figure: &dyn Figure, state: &str) {
        let (width, height) = figure.size();
        let all = texts(&figure.draw());
        assert!(!all.is_empty(), "{state}: nothing is written");
        for (x, y, class, said) in &all {
            let (from, to) = extent(*x, class, said);
            assert!(
                from >= 0.0 && to <= f64::from(width) && *y > 0.0 && *y <= f64::from(height),
                "{state}: \"{said}\" runs from {from:.0} to {to:.0} at y {y}"
            );
            assert!(!class.contains("lf-tiny") || said.chars().count() <= 12);
        }
        for (i, (x, y, class, said)) in all.iter().enumerate() {
            let (from, to) = extent(*x, class, said);
            for (ox, oy, oclass, osaid) in &all[i + 1..] {
                if (y - oy).abs() < 9.0 {
                    let (ofrom, oto) = extent(*ox, oclass, osaid);
                    assert!(
                        to <= ofrom || oto <= from,
                        "{state}: \"{said}\" and \"{osaid}\" overlap"
                    );
                }
            }
        }
    }

    #[test]
    fn the_lesson_keeps_to_the_rules() {
        let lesson = syscalls();
        assert_eq!(lesson.id, "linux.syscalls");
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
        assert!(goals >= 2 && numbers >= 3);
        // Never more than two text steps running, and it ends on text.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end on text");
        };
        assert!(body.starts_with("**What you can do now**"));
        // Every figure id carries the lesson's prefix.
        let mut ids = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("sys-"));
                ids.insert(spec.id.clone());
            }
        }
        assert_eq!(ids.len(), 4);
        for body in lesson.steps.iter().filter_map(|s| match s {
            Step::Text { body } | Step::Do { body } => Some(body),
            _ => None,
        }) {
            assert!(!body.contains('—'), "an em dash");
        }
    }

    /// The numbers the text and the answers state, worked out here.
    #[test]
    fn the_lessons_numbers_are_right() {
        let lesson = syscalls();
        // Calls a second at 0.5 µs a call.
        assert!((asked(&lesson, "persec") - 1.0 / 0.5e-6).abs() < 1e-6);
        // One byte per call over 1 GiB at that rate: about nine minutes.
        let per_byte = 2f64.powi(30) / asked(&lesson, "persec");
        assert!((per_byte - 537.0).abs() < 1.0 && (per_byte / 60.0 - 9.0).abs() < 0.1);
        // 1 GiB through 1 byte, 4 KiB and 1 MiB.
        assert_eq!(copy_calls(30, 0), 2 * (1 << 30));
        assert_eq!(copy_calls(30, 12), 524_288);
        assert_eq!(copy_calls(30, 20), 2048);
        let seconds = |buffer| copy_calls(30, buffer) as f64 * 0.5e-6;
        assert!((seconds(0) / 60.0 - 17.9).abs() < 0.05, "about 18 minutes");
        assert!((seconds(12) - 0.262).abs() < 0.001, "a quarter of a second");
        assert!((seconds(20) - 0.001_024).abs() < 1e-9, "a millisecond");
        // 512 MiB through 16 KiB.
        assert_eq!(asked(&lesson, "calls"), copy_calls(29, 14) as f64);
        assert_eq!(copy_calls(29, 14), 65_536);
        assert!((65_536.0_f64 * 0.5e-6 - 0.0328).abs() < 1e-4, "33 ms");
        assert_eq!(2f64.powi(29 - 31), 0.25, "250 ms of copying");
        // Python: a megabyte in blocks of 8 KiB, and the read that says
        // the file has ended.
        assert_eq!(asked(&lesson, "pyreads"), f64::from((1 << 20) / 8192 + 1));
        assert_eq!(16_384 * 64, 1 << 20);
        // The 128 KiB buffer and a line of 100 bytes a second.
        assert!(
            (131_072.0_f64 / 100.0 / 60.0 - 21.8).abs() < 0.1,
            "some twenty minutes"
        );
        // 300 000 bytes through cat's buffer.
        let mut fds = Fds::new(8, 1024, true);
        fds.slots[3] = Some(OpenFile {
            name: "big",
            size: Some(300_000),
            at: 0,
        });
        let reads: Vec<u64> = (0..3)
            .map(|_| fds.read(3, CAT_BUFFER).expect("it is open"))
            .collect();
        assert_eq!(reads, [262_144, 37_856, 0]);
        assert_eq!(2 * 300_000 + 1, 600_001, "one byte a call");
        // The descriptor a first open gets when 0 was closed.
        let mut bare = Fds::new(8, 1024, false);
        assert_eq!(
            bare.openat(NOTES).map(|fd| fd as f64),
            Ok(asked(&lesson, "nextfd"))
        );
    }

    #[test]
    fn helpers_say_times_and_shares() {
        assert_eq!(span(0.5e-6), "500 ns");
        assert_eq!(span(4.096e-3), "4.1 ms");
        assert_eq!(span(0.262_144), "262 ms");
        assert_eq!(span(1.048_576), "1.05 s");
        assert_eq!(span(1073.74), "17.9 min");
        assert_eq!(span(3.0 * 3600.0), "3 hours");
        assert_eq!(percent(0.008_125), "0.81%");
        assert_eq!(percent(0.016), "1.6%");
        assert_eq!(percent(0.344), "34%");
        assert_eq!(percent(0.000_01), "under 0.01%");
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(stop(f64::NAN, 2, 9), 2);
        assert_eq!(stop(99.0, 2, 9), 9);
    }

    #[test]
    fn a_write_crosses_and_comes_back() {
        let mut trap = Trap::new(&fig("sys-trap"));
        assert!(trap.reached("arch=arm64&mode=user&step=0&case=ok"));
        assert!(trap.registers().iter().all(|r| r.value.is_none()));
        trap.act(&press("step"));
        let regs = trap.registers();
        let held: Vec<_> = regs
            .iter()
            .map(|r| (r.name, r.value.as_deref().unwrap_or("")))
            .collect();
        assert_eq!(
            held,
            [("x8", "64"), ("x0", "1"), ("x1", "0x4000"), ("x2", "3")]
        );
        assert!(trap.reached("mode=user"));
        trap.act(&press("step"));
        assert!(trap.reached("mode=kernel&step=2"));
        assert!(trap.draw().contains("svc #0") && trap.readout().contains("EL1"));
        for _ in 0..3 {
            trap.act(&press("step"));
            assert!(trap.reached("mode=kernel"));
        }
        assert!(trap.written() && trap.draw().contains(">hi<"));
        assert!(!trap.reached("ret=3"), "not back yet");
        trap.act(&press("step"));
        assert!(trap.reached("mode=user&ret=3&done=1"));
        // On ARM64 the result replaces the first argument; the number stays.
        let regs = trap.registers();
        assert_eq!(regs[0].value.as_deref(), Some("64"));
        assert_eq!(
            (regs[1].value.as_deref(), regs[1].meaning),
            (Some("3"), "result")
        );
        trap.act(&press("step"));
        assert!(trap.reached("step=6"), "nothing past the end");
        trap.act(&press("reset"));
        assert!(trap.reached("step=0"));
        trap.act(&hit("step:4"));
        assert!(trap.reached("step=4&mode=kernel"));
        trap.act(&hit("step:9"));
        assert!(trap.reached("step=4"));
    }

    #[test]
    fn each_processor_has_its_own_convention() {
        // write is 64 on ARM64 and RISC-V (the kernel's generic table)
        // and 1 on x86-64, where the result comes back in the register
        // that carried the number.
        let mut trap = Trap::new(&fig("sys-trap").set("arch", "x86").set("step", 1));
        let held: Vec<_> = trap
            .registers()
            .iter()
            .map(|r| (r.name, r.value.clone().unwrap_or_default()))
            .collect();
        assert_eq!(
            held,
            [
                ("rax", "1".to_owned()),
                ("rdi", "1".to_owned()),
                ("rsi", "0x4000".to_owned()),
                ("rdx", "3".to_owned())
            ]
        );
        trap.act(&hit("step:6"));
        let regs = trap.registers();
        assert_eq!((regs[0].name, regs[0].value.as_deref()), ("rax", Some("3")));
        assert_eq!(regs[1].value.as_deref(), Some("1"), "rdi is kept");
        assert!(trap.draw().contains("syscall") && trap.draw().contains("ring 3"));
        trap.act(&choose("arch", 2));
        assert!(trap.reached("arch=riscv&ret=3"));
        let regs = trap.registers();
        assert_eq!((regs[0].name, regs[0].value.as_deref()), ("a7", Some("64")));
        assert_eq!((regs[1].name, regs[1].value.as_deref()), ("a0", Some("3")));
        assert!(trap.draw().contains("ecall"));
        assert_eq!(ISAS.map(|isa| isa.write), [64, 1, 64]);
    }

    #[test]
    fn a_failed_write_returns_minus_the_errno() {
        assert_eq!(sys_write(true, true, 3), Ok(3));
        assert_eq!(sys_write(false, true, 3), Err(Errno::Badf));
        assert_eq!(
            sys_write(false, false, 3),
            Err(Errno::Badf),
            "the descriptor first"
        );
        assert_eq!(sys_write(true, false, 3), Err(Errno::Fault));
        let mut trap = Trap::new(&fig("sys-trap").set("case", "closed").set("step", 6));
        assert!(trap.reached("ret=-9&case=closed&mode=user"));
        assert!(!trap.written());
        assert_eq!(trap.registers()[1].value.as_deref(), Some("−9"));
        assert!(trap.readout().contains("stores 9 in errno and returns −1"));
        assert!(trap.draw().contains("descriptor 1: closed"));
        trap.act(&choose("case", 2));
        assert!(trap.reached("ret=-14&case=bad"));
        assert!(trap.draw().contains("nothing is mapped here"));
        trap.act(&hit("step:1"));
        assert_eq!(trap.registers()[2].value.as_deref(), Some("0x8"));
        // The numbers Linux gives these errors.
        let numbers = [
            Errno::Noent,
            Errno::Badf,
            Errno::Acces,
            Errno::Fault,
            Errno::Mfile,
        ]
        .map(Errno::number);
        assert_eq!(numbers, [2, 9, 13, 14, 24]);
    }

    #[test]
    fn calls_halve_as_the_buffer_doubles() {
        let mut buffer = Buffer::new(&fig("sys-buffer"));
        assert!(buffer.reached("size=30&buffer=12&cost=500&calls=524288"));
        assert!((buffer.overhead() - 0.262_144).abs() < 1e-9);
        assert_eq!(buffer.copying(), 0.5);
        assert!(buffer.reached("share_min=34&share_max=35"));
        let drawn = buffer.draw();
        assert!(drawn.contains("2 × 2³⁰ ÷ 2¹² = 524\u{202f}288 calls"));
        assert!(drawn.contains("calls: 262 ms · 34%") && drawn.contains("copying: 500 ms · 66%"));
        assert!(buffer.readout().contains("524\u{202f}288 calls"));
        buffer.act(&set("buffer", 13.0));
        assert!(buffer.reached("calls=262144"));
        buffer.act(&set("buffer", 0.0));
        assert!(buffer.reached("calls=2147483648"));
        assert!(buffer.draw().contains("17.9 min"));
        // A buffer as large as the file, or larger: one read, one write.
        buffer.act(&set("size", 20.0));
        buffer.act(&set("buffer", 24.0));
        assert!(buffer.reached("calls=2"));
        assert!(buffer.draw().contains("one read and one write: 2 calls"));
        buffer.act(&set("cost", 2000.0));
        buffer.act(&set("cost", 149.0));
        assert!(buffer.reached("cost=100"));
        buffer.act(&set("size", 99.0));
        assert!(buffer.reached("size=40"));
    }

    #[test]
    fn the_buffer_goals_can_be_reached() {
        let lesson = syscalls();
        let (mut first, wanted) = goal(&lesson, "onepercent");
        assert!(!first.reached(&wanted));
        first.act(&set("buffer", 18.0));
        assert!(first.reached(&wanted), "{}", first.readout());
        // The goal names the smallest buffer at or under 1%, whatever the
        // size of the file.
        for size in Buffer::SIZE.0..=Buffer::SIZE.1 {
            let smallest = (Buffer::BUFFER.0..=Buffer::BUFFER.1).find(|buffer| {
                let figure = Buffer {
                    size,
                    buffer: *buffer,
                    cost: 500,
                };
                figure.share() <= 0.01
            });
            assert_eq!(smallest, Some(18.min(size)), "{size}");
        }
        let at = |buffer| Buffer {
            size: 30,
            buffer,
            cost: 500,
        };
        assert_eq!(at(18).calls(), 8192);
        assert!((at(18).share() * 100.0 - 0.81).abs() < 0.01);
        assert!((at(17).share() * 100.0 - 1.61).abs() < 0.01);
        // The slow end: the calls take about a second at 1 KiB.
        let (mut second, wanted) = goal(&lesson, "second");
        assert!(!second.reached(&wanted));
        second.act(&set("buffer", 10.0));
        assert!(second.reached(&wanted), "{}", second.readout());
        assert!(second.reached("overhead_min=1&overhead_max=1.1"));
        assert!((at(10).overhead() - 1.048_576).abs() < 1e-9);
        assert!((at(9).overhead() - 2.097_152).abs() < 1e-9);
        assert!(!at(9).reached("overhead_max=1.1") && !at(11).reached("overhead_min=1"));
    }

    /// The trace as it was taken on the server (GNU cat 9.7, ARM64,
    /// Ubuntu 26.04), with the calls the figure leaves out removed.
    #[test]
    fn the_model_gives_the_real_trace() {
        let real = [
            (r#"execve("/usr/bin/gnucat", ["gnucat", …], …)"#, "0"),
            (r#"openat(AT_FDCWD, "/etc/ld.so.cache", O_RDONLY|…)"#, "3"),
            ("close(3)", "0"),
            (r#"openat(AT_FDCWD, "…/libc.so.6", O_RDONLY|…)"#, "3"),
            (r#"read(3, "\177ELF\2\1\1\3"..., 832)"#, "832"),
            ("close(3)", "0"),
            (r#"openat(AT_FDCWD, "notes.txt", O_RDONLY)"#, "3"),
            (r#"read(3, "one\ntwo\nthree\n", 262144)"#, "14"),
            (r#"write(1, "one\ntwo\nthree\n", 14)"#, "14"),
            (r#"read(3, "", 262144)"#, "0"),
            ("close(3)", "0"),
            ("close(1)", "0"),
            ("close(2)", "0"),
            ("exit_group(0)", "?"),
        ];
        let lines = cat(Program::One);
        let got: Vec<_> = lines
            .iter()
            .map(|l| (l.call.as_str(), l.result.as_str()))
            .collect();
        assert_eq!(got, real);
        assert_eq!(
            lines.last().and_then(|l| l.more.as_deref()),
            Some("+++ exited with 0 +++")
        );
        // A file that is not there: the error, cat's complaint in four
        // writes of 8, 11, 27 and 1 bytes, and status 1.
        let missing = cat(Program::Missing);
        let tail: Vec<_> = missing[6..]
            .iter()
            .map(|l| (l.call.as_str(), l.result.as_str()))
            .collect();
        assert_eq!(
            tail,
            [
                (r#"openat(AT_FDCWD, "nothere.txt", O_RDONLY)"#, "-1 ENOENT"),
                (r#"write(2, "gnucat: ", 8)"#, "8"),
                (r#"write(2, "nothere.txt", 11)"#, "11"),
                (r#"write(2, ": No such file or directory", 27)"#, "27"),
                (r#"write(2, "\n", 1)"#, "1"),
                ("close(1)", "0"),
                ("close(2)", "0"),
                ("exit_group(1)", "?"),
            ]
        );
        assert_eq!(
            missing[6].more.as_deref(),
            Some("(No such file or directory)")
        );
        // Two files: the second gets 3 again.
        let two = cat(Program::Two);
        let opens: Vec<_> = two
            .iter()
            .filter(|l| l.call.contains("notes.txt"))
            .map(|l| l.result.as_str())
            .collect();
        assert_eq!(opens, ["3", "3"]);
        assert_eq!(two.len(), 19);
        // Standard input closed: every open gets 0, and cat reads from 0.
        let bare = cat(Program::NoStdin);
        let calls: Vec<_> = bare[1..11]
            .iter()
            .map(|l| format!("{} = {}", l.call, l.result))
            .collect();
        assert_eq!(
            calls,
            [
                r#"openat(AT_FDCWD, "/etc/ld.so.cache", O_RDONLY|…) = 0"#,
                "close(0) = 0",
                r#"openat(AT_FDCWD, "…/libc.so.6", O_RDONLY|…) = 0"#,
                r#"read(0, "\177ELF\2\1\1\3"..., 832) = 832"#,
                "close(0) = 0",
                r#"openat(AT_FDCWD, "notes.txt", O_RDONLY) = 0"#,
                r#"read(0, "one\ntwo\nthree\n", 262144) = 14"#,
                r#"write(1, "one\ntwo\nthree\n", 14) = 14"#,
                r#"read(0, "", 262144) = 0"#,
                "close(0) = 0",
            ]
        );
    }

    #[test]
    fn a_trace_fits_its_rows() {
        for program in Program::ALL {
            let lines = cat(program);
            for line in &lines {
                // A call and its result share a row of small monospace.
                let row = line.call.chars().count() + 3 + line.result.chars().count();
                assert!(row <= 56, "{} is {row} long", line.call);
                assert!(line.told.chars().count() <= 3 * WRAP, "{}", line.told);
                assert!(wrap(&line.told, WRAP).len() <= 3, "{}", line.told);
                // No descriptor beyond the rows that are drawn.
                assert!(line.table.slots[Trace::SLOTS..].iter().all(Option::is_none));
            }
            assert!(lines.last().is_some_and(|l| l.table.count() == 0));
        }
    }

    #[test]
    fn the_trace_steps_and_the_table_follows() {
        let mut trace = Trace::new(&fig("sys-trace"));
        assert!(trace.reached("program=one&at=0&done=0&open=3"));
        assert!(trace.readout().starts_with("None of the 14 calls"));
        // The next call is shown with its result hidden.
        assert!(trace.draw().contains("= ?") && trace.draw().contains("execve("));
        for _ in 0..7 {
            trace.act(&press("step"));
        }
        assert!(trace.reached("at=7&last=3&open=4"));
        let drawn = trace.draw();
        assert!(drawn.contains("notes.txt · position 0 of 14 bytes"));
        assert!(drawn.contains("the terminal (standard output)"));
        assert!(drawn.contains("lf-c2 lf-flash"));
        trace.act(&press("step"));
        assert!(trace.reached("last=14"));
        assert!(trace.draw().contains("position 14 of 14 bytes"));
        trace.act(&press("step"));
        trace.act(&press("step"));
        assert!(trace.reached("at=10&last=0&open=4"));
        assert!(trace.readout().contains("end of the file"));
        while !trace.done() {
            trace.act(&press("step"));
        }
        assert!(trace.reached("at=14&done=1&open=0&last=?"));
        assert!(trace.draw().contains("+++ exited with 0 +++"));
        trace.act(&press("step"));
        assert!(trace.reached("at=14"), "nothing past the end");
        trace.act(&press("reset"));
        assert!(trace.reached("at=0&open=3"));
        // The file that is not there.
        trace.act(&choose("program", 1));
        for _ in 0..7 {
            trace.act(&press("step"));
        }
        assert!(trace.reached("program=missing&last=-1 ENOENT&open=3"));
        assert!(trace.draw().contains("(No such file or directory)"));
        assert!(
            trace
                .readout()
                .contains("= -1 ENOENT (No such file or directory).")
        );
        // A state to predict from takes no action.
        let lesson = syscalls();
        let spec = lesson
            .questions()
            .find(|q| q.id == "linux.syscalls.nextfd")
            .and_then(|q| q.figure.clone())
            .expect("the question has a figure");
        let mut fixed = figure(&spec).expect("the figure exists");
        assert!(fixed.controls().is_empty());
        let before = fixed.draw();
        assert!(before.contains("/etc/ld.so.cache") && before.contains("= ?"));
        assert!(before.contains("gnucat notes.txt &lt;&amp;-"));
        assert!(fixed.reached("program=nostdin&at=1&open=2"));
        fixed.act(&press("step"));
        fixed.act(&choose("program", 0));
        assert_eq!(fixed.draw(), before);
    }

    #[test]
    fn the_lowest_free_number_wins() {
        let mut fds = Fds::new(16, 8, true);
        assert_eq!(fds.count(), 3);
        assert_eq!(fds.openat(NOTES), Ok(3));
        assert_eq!(fds.openat(NOTES), Ok(4));
        assert_eq!(fds.openat(NOTES), Ok(5));
        assert_eq!(fds.close(4), Ok(()));
        assert_eq!(fds.close(4), Err(Errno::Badf), "closed twice");
        assert_eq!(fds.close(3), Ok(()));
        assert_eq!(fds.openat(NOTES), Ok(3));
        assert_eq!(fds.openat(MISSING), Err(Errno::Noent));
        assert_eq!(fds.openat(SHADOW), Err(Errno::Acces));
        assert_eq!(fds.lowest_free(), Some(4), "a failed open takes no number");
        assert_eq!(fds.close(0), Ok(()));
        assert_eq!(fds.openat(NOTES), Ok(0));
        assert_eq!(fds.read(0, 10), Ok(10));
        assert_eq!(fds.read(0, 10), Ok(4));
        assert_eq!(fds.read(0, 10), Ok(0));
        assert_eq!(fds.read(9, 10), Err(Errno::Badf));
        assert_eq!(fds.write(1, 5), Ok(5));
        assert_eq!(fds.write(9, 5), Err(Errno::Badf));
        // With ulimit -n at 8 the numbers 3 to 7 are all there is: five
        // opens, as on the server. A full table fails before the path is
        // looked at.
        let mut full = Fds::new(16, 8, true);
        let opened = (0..10).filter(|_| full.openat(NOTES).is_ok()).count();
        assert_eq!(opened, 5);
        assert_eq!(full.openat(NOTES), Err(Errno::Mfile));
        assert_eq!(full.openat(MISSING), Err(Errno::Mfile));
        // Lowering the limit closes nothing.
        full.limit = 4;
        assert_eq!(full.count(), 8);
        assert_eq!(full.read(7, 3), Ok(3));
        assert_eq!(full.close(2), Ok(()));
        assert_eq!(full.openat(NOTES), Ok(2));
    }

    #[test]
    fn the_table_fills_and_fails() {
        let mut table = Table::new(&fig("sys-errno"));
        assert!(table.reached("open=3&limit=8&free=3"));
        assert!(table.readout().contains("no call has been made yet"));
        for want in 3..8 {
            table.act(&press("open"));
            assert!(table.reached(&format!("ret={want}")), "{}", table.readout());
        }
        assert!(table.reached("open=8&free=none"));
        table.act(&press("open"));
        assert!(table.reached("errno=EMFILE&open=8"));
        let drawn = table.draw();
        assert!(drawn.contains(r#"openat(AT_FDCWD, &quot;notes.txt&quot;, O_RDONLY) = -1 EMFILE"#));
        assert!(drawn.contains("(Too many open files)") && drawn.contains("past the limit"));
        assert!(drawn.contains("the register holds −24"));
        // Even a path that does not exist: the number is reserved first.
        table.act(&choose("path", 1));
        table.act(&press("open"));
        assert!(table.reached("errno=EMFILE"));
        // Raising the limit makes room.
        table.act(&set("limit", 9.0));
        table.act(&press("open"));
        assert!(table.reached("errno=ENOENT&open=8&free=8"));
        table.act(&choose("path", 2));
        table.act(&press("open"));
        assert!(table.reached("errno=EACCES"));
        assert!(table.readout().contains("(Permission denied)"));
        // A press on a row closes it; a press on a free row does nothing.
        table.act(&hit("fd:5"));
        assert!(table.reached("open=7&free=5"));
        assert!(table.draw().contains("close(5) = 0"));
        table.act(&hit("fd:5"));
        assert!(table.reached("open=7"));
        assert!(!table.reached("ret=0"), "a close is not an open");
        table.act(&press("reset"));
        assert!(table.reached("open=3&limit=8"));
        let started = Table::new(&fig("sys-errno").set("open", 2).set("limit", 6));
        assert!(started.reached("open=5&limit=6&free=5"));
    }

    #[test]
    fn the_hole_goal_can_be_reached() {
        let lesson = syscalls();
        let (mut table, wanted) = goal(&lesson, "hole");
        assert!(!table.reached(&wanted));
        for _ in 0..3 {
            table.act(&press("open"));
        }
        // Six are open, but the last open returned 5.
        assert!(table.reached("open=6&ret=5") && !table.reached(&wanted));
        table.act(&hit("fd:4"));
        assert!(!table.reached(&wanted));
        table.act(&press("open"));
        assert!(table.reached(&wanted), "{}", table.readout());
        // Two opens alone give 4 with only five open.
        let mut short = Table::new(&fig("sys-errno"));
        short.act(&press("open"));
        short.act(&press("open"));
        assert!(short.reached("ret=4&open=5") && !short.reached(&wanted));
    }

    #[test]
    fn every_drawing_keeps_its_text_inside() {
        for arch in ["arm64", "x86", "riscv"] {
            for case in ["ok", "closed", "bad"] {
                for step in 0..=6 {
                    let spec = fig("sys-trap")
                        .set("arch", arch)
                        .set("case", case)
                        .set("step", step);
                    let trap = Trap::new(&spec);
                    assert!(wrap(&trap.told(), WRAP).len() <= 3, "{}", trap.told());
                    fits(&trap, &format!("trap {arch} {case} {step}"));
                }
            }
        }
        for size in [20, 30, 40] {
            for buffer in 0..=24 {
                for cost in [100, 500, 2000] {
                    let spec = fig("sys-buffer")
                        .set("size", size)
                        .set("buffer", buffer)
                        .set("cost", cost);
                    fits(
                        &Buffer::new(&spec),
                        &format!("buffer {size} {buffer} {cost}"),
                    );
                }
            }
        }
        for program in Program::ALL {
            let mut trace = Trace::new(&fig("sys-trace").set("program", program.key()));
            loop {
                fits(&trace, &format!("trace {} {}", program.key(), trace.at));
                if trace.done() {
                    break;
                }
                trace.act(&press("step"));
            }
        }
        let mut table = Table::new(&fig("sys-errno"));
        fits(&table, "table at the start");
        for path in 0..3 {
            table.act(&choose("path", path));
            for _ in 0..4 {
                table.act(&press("open"));
                fits(&table, &format!("table, path {path}"));
            }
            table.act(&set("limit", 16.0));
        }
        table.act(&hit("fd:11"));
        fits(&table, "table after a close");
    }
}
