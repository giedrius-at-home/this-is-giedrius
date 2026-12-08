# The machine lab

Material for the first lab of the course "Fluent Linux": "A live machine,
read closely". The lab lesson in Learn says what to predict before each
step and what to look for after it. This folder holds the few files the
steps need.

It is written for a Linux server on which you are an ordinary user. Most
of it also runs on macOS; the lab says which steps do not.

## Setting up

It needs Rust 1.85 or newer (`cargo`), `bash`, and nothing else: there
are no dependencies. Copy the folder out of the repository, so the work is
your own:

```bash
cp -r learn/labs/linux/machine ~/machine-lab
```

```bash
cd ~/machine-lab
```

```bash
cargo build --release
```

```bash
./target/release/makelog > access.log
```

If `cargo` answers that it could not choose a version, the machine has a
toolchain for the repository only and no default one. `rustup default
stable` sets one.

Keep the folder on a real disk, under your home directory. `/tmp` is
often kept in memory (`tmpfs`), and the lab's last experiment, on the
page cache, shows nothing there.

## What is in the folder

Read each file before you run it: none takes more than a minute.

| File | What it is |
| --- | --- |
| `src/bin/makelog.rs` | Writes an access log of 300 000 lines, the same on every machine: the pipelines have something to chew on |
| `both.sh` | Writes one line to standard output and one to standard error |
| `checkpoint.sh` | A stand-in for a training job: on TERM it saves a checkpoint and exits 0 |
| `src/bin/zombie.rs` | A parent that does not wait for its child, for 60 seconds |
| `src/bin/orphan.rs` | A parent that exits 60 seconds before its child |
| `src/bin/reserve.rs` | Asks for 200 MiB, writes to a quarter of it, and prints what the kernel says of it after each step |

## What the steps leave behind

`access.log` (16 MB), and for a while `out.txt`, `checkpoint.txt`,
`held.bin`, `big.bin` and the folders `words`, `names` and `vault`. Each
step of the lab removes what it made; `.gitignore` lists them all. To
start again from nothing, delete the folder and copy it out anew.

Nothing here needs root, changes a system setting or signals a process
you did not start. The largest things it does: a file of 200 MB on disk,
removed at the end of its step, and 200 MiB of address space of which
50 MiB is used, for one minute.
