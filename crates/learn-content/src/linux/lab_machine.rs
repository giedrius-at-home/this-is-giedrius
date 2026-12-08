//! The first lab: files, processes and memory on a live machine.
//!
//! Its material is the folder `learn/labs/linux/machine`. Every command in
//! it was run on an Ubuntu server on ARM, and the output quoted is that
//! server's, with its names and process ids replaced by neutral ones. No
//! question asks for a figure that depends on the machine.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// The lab's own log generator, so that the tests can check the counts the
/// lab quotes from the log.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../learn/labs/linux/machine/src/bin/makelog.rs"]
mod makelog;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    let lab = Lesson::new("linux", "lab-machine", "A live machine, read closely", 90)
        .lab()
        .summary("Read a running Linux machine from its own evidence: predict, then check, what a pipeline's status, a redirection, a link, a permission, a signal, a system call and a page of memory each do.")
        .text(
            "The lessons so far took a machine apart from the shell down: words and pipes, names and inodes, processes and signals, system calls, pages of memory. This lab is the same ground on a machine that is running: your server. There are ten experiments, and each time you **predict first**, then run, then explain what you see.

Do the lab on the server, over ssh, as the ordinary user you are there. Nothing in it needs root, changes a setting or touches a process you did not start. Most of it also works on your Mac, and a step says so where it does not: macOS has no `/proc`, and some of its tools take other flags.

Type the commands in `bash`. On the server that is your shell already. The Mac's shell is `zsh`, which differs in places this lab uses, most of all in not splitting `$var` into words, so start `bash` there first.

The output shown here comes from an Ubuntu server on ARM. Your process ids, inode numbers and times will differ. The reasons will not, and the questions ask only for the reasons.",
        );
    let lab = shell_part(lab);
    let lab = files_part(lab);
    let lab = processes_part(lab);
    memory_part(lab).text(
        "**What you can do now**

- Count and rank the lines of a log with a pipeline or with one `awk`, and say what status a pipeline reports and why.
- Send two streams where you mean them to go, and pass a name with a space in it through a shell and through `xargs`.
- Tell a name from an inode: predict what a hard link, a symbolic link and a deleted but open file do, and find the space a deleted file still holds.
- Read a mode and a `umask`, and say what `x` without `r` on a directory allows.
- Make, recognise and clear a zombie, and read 0, 137 and 143 as three different endings of a job.
- Measure what a system call costs, and tell reserved memory from resident memory and from the page cache.

Keep the folder. Change a size, a signal or a mode, and predict again before you run it.

Next: ssh and tmux, and work that stays alive on a machine far away.",
    )
}

/// Getting the lab, and the shell: a pipeline, its status, streams, words.
fn shell_part(lab: Lesson) -> Lesson {
    lab.task(
        "**Get the lab.** On the server, from the root of the repository, copy the lab out, so that what you change is yours:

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

```bash
head -3 access.log
```

```
2026-03-02T09:00:00Z 10.0.1.39 GET /health 200 3687
2026-03-02T09:00:02Z 10.0.3.14 GET /static/app.js 200 1712
2026-03-02T09:00:02Z 10.0.0.11 GET /api/items 200 1499
```

The build ends with a line starting `Finished`. If `cargo` answers that it could not choose a version, `rustup default stable` sets a default toolchain.

`makelog` writes a web server's access log of 300 000 lines (`wc -l access.log` confirms it). The lines are drawn from a fixed seed, so your log is the one these steps were checked on, line for line. A line has six fields with one space between them: the time, the client's address, the method, the path, the status and the bytes sent.

Keep the folder under your home directory, on a real disk. `/tmp` is often a `tmpfs`, which lives in memory, and the last experiment would show nothing there.

Then read what you are about to run: `both.sh`, `checkpoint.sh` and the four files in `src/bin/`. None takes more than a minute.",
    )
    .choice(
        "pipestatus",
        "This pipeline should count the requests that ended in status 500. The log's name is mistyped, so `grep` finds no file, says so, and exits with status 2:

```bash
grep ' 500 ' acess.log | wc -l
```

What does `echo $?` print straight after it?",
        &[
            "0: a pipeline reports the status of its last command, and `wc` did its work",
            "2: the first command to fail decides",
            "1: any failure inside a pipeline is reported as 1",
            "2 0: one status for each command",
        ],
        0,
        r#"A pipeline's status is the status of its **last** command. `wc` read an empty stream, printed `0` and exited with 0. So you will see a complaint from `grep`, then the count `0`, then the status `0`: a script that goes on from here believes the log holds no errors.

The shell does keep every command's status, in the array `PIPESTATUS`: `echo "${PIPESTATUS[@]}"` prints `2 0`. `$?` is one number and takes the last.

`set -o pipefail` changes the rule: the pipeline then reports the last command that failed, and 0 only when all succeeded. With it the same line gives 2. That is why careful scripts begin with `set -euo pipefail`. The rule has a price, and the task shows it."#,
    )
    .task(
        r#"**Who talks most.** The second field of every line is the client. Count the lines of each client and show the five busiest:

```bash
cut -d' ' -f2 access.log | sort | uniq -c | sort -rn | head -5
```

```
  51299 10.0.0.21
  13518 10.0.0.58
   9306 10.0.1.45
   7525 10.0.2.32
   6436 10.0.3.19
```

Yours shows these very counts (macOS pads them with fewer spaces). Now leave the first `sort` out:

```bash
cut -d' ' -f2 access.log | uniq -c | sort -rn | head -3
```

The top line is `8 10.0.0.21`. `uniq` compares each line only with the one before it, so without the sort it counts runs of neighbours, and the longest run of one client is 8 lines.

The same count in one program:

```bash
awk '{ n[$2]++ } END { for (ip in n) print n[ip], ip }' access.log | sort -rn | head -5
```

`awk` keeps one counter for each client in an array indexed by the address, as a Python `dict` would. It reads the log once and never sorts its 300 000 lines: only the 200 totals go through `sort`.

Now the pipeline of the question, with the mistyped name:

```bash
grep ' 500 ' acess.log | wc -l
```

```bash
echo $?
```

Then once more, since `PIPESTATUS` describes only the line just run:

```bash
grep ' 500 ' acess.log | wc -l
```

```bash
echo "${PIPESTATUS[@]}"
```

That prints `2 0`. Turn the other rule on and look at its price:

```bash
set -o pipefail
```

```bash
cut -d' ' -f2 access.log | head -1
```

```bash
echo $?
```

It prints `141`, though nothing went wrong. `head` had its one line and left while `cut` was still writing. A write into a pipe that nobody reads any more gets the signal PIPE, number 13, which ends `cut`, and the shell reports a command ended by signal n as 128 + n. Under `pipefail` that becomes the status of the line. A script that uses both `pipefail` and `head` has to expect it.

```bash
set +o pipefail
```

With the name spelt right, `grep ' 500 ' access.log | wc -l` prints 5925."#,
    )
    .choice(
        "redirect",
        "`./both.sh` writes the line `result: 42` to standard output and a warning to standard error. You run it like this:

```bash
./both.sh 2>&1 >out.txt
```

Where do the two lines go?",
        &[
            "Both into `out.txt`",
            "The warning to the terminal, the result into `out.txt`",
            "The result to the terminal, the warning into `out.txt`",
            "Both to the terminal, and `out.txt` stays empty",
        ],
        1,
        "The shell carries out redirections from left to right, and `2>&1` means \"make descriptor 2 a copy of what descriptor 1 is **now**\". It does not tie the two together. At that moment 1 is the terminal, so 2 becomes the terminal, which it was already. Then `>out.txt` points 1 at the file, and 2 does not follow. In system calls: `dup2(1, 2)`, then an `open` and a `dup2` of the new descriptor onto 1.

The other order, `>out.txt 2>&1`, points 1 at the file first and then copies it to 2: both lines land in the file, and the terminal stays quiet. That is the order you want on a job's command line or in a cron entry.

A pipe is set up before any redirection of the command is carried out. So in `./both.sh 2>&1 | less` descriptor 1 is already the pipe when 2 is copied from it, and both streams go through `less`.",
    )
    .hint("Read the redirections left to right. What is descriptor 1 at the moment `2>&1` is carried out?")
    .task(
        r#"**Two streams, and a name with a space.** First the order the question did not ask about:

```bash
./both.sh >out.txt 2>&1
```

Nothing appears, and `cat out.txt` shows both lines. Now the question's order:

```bash
./both.sh 2>&1 >out.txt
```

The warning appears on the terminal, and `cat out.txt` shows the result alone. One more, to predict before you run it: how many lines does `wc` count here?

```bash
./both.sh 2>&1 >out.txt | wc -l
```

It counts 1. Descriptor 1 was the pipe when 2 was copied from it, and then 1 went to the file: only the warning travels down the pipe. This is how you filter a program's errors and nothing else.

```bash
rm out.txt
```

Now words. Make a file whose name has a space in it:

```bash
mkdir words
```

```bash
f="words/my report.txt"
```

```bash
printf 'one\ntwo\nthree\n' > "$f"
```

Before the next command, write down how many file names `wc` is handed.

```bash
wc -l $f
```

```
wc: words/my: No such file or directory
wc: report.txt: No such file or directory
0 total
```

Two. bash replaces `$f` by its value and then splits the result at the spaces, so `wc` is started with the arguments `-l`, `words/my` and `report.txt`. Inside double quotes the value stays one word:

```bash
wc -l "$f"
```

That prints `3 words/my report.txt`. Had the command been `rm $f`, it would have removed two other files. Quote every `$variable` unless you want it split. (`zsh` does not split, which is why this step is done in bash: a script that starts with `#!/bin/bash` splits whatever your own shell does.)

The same trap lies between two programs, because `xargs` also cuts its input at spaces:

```bash
find words -name '*.txt' | xargs wc -l
```

It fails with the same two complaints. The cure is a separator that no file name can contain, the zero byte:

```bash
find words -name '*.txt' -print0 | xargs -0 wc -l
```

`-print0` ends each name with a zero byte and `-0` splits there and nowhere else. Both flags work on macOS too.

```bash
rm -r words
```"#,
    )
}

/// Files: names and inodes, a deleted file that is still open, permissions.
fn files_part(lab: Lesson) -> Lesson {
    lab.multi(
        "links",
        r#"You give one file two more names and then remove the first:

```
echo "version 1" > original.txt
ln original.txt hard.txt
ln -s original.txt soft.txt
rm original.txt
```

Which of these hold afterwards?"#,
        &[
            "`cat hard.txt` prints `version 1`",
            "`cat soft.txt` prints `version 1`",
            "The file's blocks on disk were freed by the `rm`",
            "`ls -l hard.txt` shows a link count of 1",
            "If a new `original.txt` is written later, `cat soft.txt` prints the new file",
        ],
        &[0, 3, 4],
        "A name is an entry in a directory that points at an **inode**. The inode holds where the data lies and a count of the names that point at it. `ln` adds a second name for the same inode and raises the count to 2. From then on neither name is \"the original\": they are equals.

`rm` removes a name (the system call is `unlink`) and lowers the count to 1. The data is freed only when the count reaches 0 and no process has the file open, so `hard.txt` still reads `version 1` and nothing was freed.

A symbolic link is a small file of its own whose content is a path, here `original.txt`, looked up afresh at every use. After the `rm` it points at a name that is not there, and `cat soft.txt` fails with `No such file or directory` although `ls` shows `soft.txt`. Write a new `original.txt` and the link works again, reading the new file, while `hard.txt` keeps the old inode and the old text.",
    )
    .task(
        r#"**Names and inodes.**

```bash
mkdir names
```

```bash
cd names
```

```bash
echo "version 1" > original.txt
```

```bash
ln original.txt hard.txt
```

```bash
ln -s original.txt soft.txt
```

```bash
ls -li
```

```
1080826 -rw-r--r-- 2 you you 10 Dec  8 18:20 hard.txt
1080826 -rw-r--r-- 2 you you 10 Dec  8 18:20 original.txt
1080827 lrwxrwxrwx 1 you you 12 Dec  8 18:20 soft.txt -> original.txt
```

The first column is the inode number: one number for `hard.txt` and `original.txt`. The third is the link count, 2. `soft.txt` has an inode of its own, the type `l`, and a size of 12 bytes: the twelve characters of `original.txt`.

Write through one name and read through the other:

```bash
echo "version 2" >> hard.txt
```

```bash
cat original.txt
```

Both lines are there. Now remove the first name:

```bash
rm original.txt
```

```bash
ls -li
```

The count of `hard.txt` is back to 1, and `cat hard.txt` still prints both lines.

```bash
cat soft.txt
```

```
cat: soft.txt: No such file or directory
```

Give the dangling link something to point at:

```bash
echo "version 3" > original.txt
```

```bash
cat soft.txt
```

It prints `version 3`, and `ls -li` shows the new `original.txt` with a new inode number. A `latest` link beside a row of checkpoint folders works this way: move the link, and every reader that opens `latest` from then on gets the new folder.

```bash
cd ..
```

```bash
rm -r names
```"#,
    )
    .task(
        r#"**A file deleted while it is open.** This step reads `/proc`, so do it on the server. It writes a file of 100 MB and removes it again.

```bash
dd if=/dev/zero of=held.bin bs=1M count=100
```

```bash
df -m .
```

```
Filesystem     1M-blocks  Used Available Use% Mounted on
/dev/sda1          48527 29602     18910  62% /
```

Note the `Used` column. Now start a process that holds the file open, here a `sleep` with the file as its standard input, and delete the file:

```bash
sleep 300 < held.bin &
```

```bash
rm held.bin
```

Predict before you look: does `df` show the 100 MB back?

```bash
df -m .
```

`Used` has not moved (on a busy machine it drifts by a few megabytes by itself). The name is gone, and `ls held.bin` says so, but the inode lives for as long as a process has it open. The kernel shows you where:

```bash
ls -l /proc/$!/fd
```

```
lr-x------ 1 you you 64 Dec  8 18:20 0 -> '/home/you/machine-lab/held.bin (deleted)'
lrwx------ 1 you you 64 Dec  8 18:20 1 -> /dev/pts/0
lrwx------ 1 you you 64 Dec  8 18:20 2 -> /dev/pts/0
```

`$!` is the process id of the last command you put in the background. Its descriptor 0 still leads to the file, and the file can still be read through it:

```bash
wc -c < /proc/$!/fd/0
```

That prints `104857600`. A file deleted by mistake can be copied back out this way for as long as one process keeps it open. Now end the process, which is yours:

```bash
kill $!
```

```bash
df -m .
```

`Used` is 100 lower: the last descriptor was closed, the link count was already 0, and the blocks were freed. If it has not moved yet, ask again: the freeing takes a moment.

You will meet this as a disk that `df` calls full while `du` finds nothing large in it. A service still holds a log that somebody deleted, and the space comes back only when the service closes the file or is restarted. `find /proc/*/fd -lname '*(deleted)' 2>/dev/null` lists such files for the processes you may look into, with the process id in each path."#,
    )
    .word(
        "umask",
        "A shell has `umask 027`. A program in it creates a file and asks for mode 666, as `touch` and `>` do. What mode does the file get, in octal?",
        &["640", "0640", "rw-r-----", "-rw-r-----"],
        "The `umask` names the permission bits to take away: the file gets the mode asked for with the bits of the mask cleared. 666 is `rw-rw-rw-`. The mask 027 takes nothing from the owner (0), write from the group (2) and everything from the others (7): `rw-r-----`, which is 640.

It is not a subtraction. 666 − 027 would be 637 in octal, `rw--wxrwx`, which is nonsense. Clear each masked bit and leave the rest.

A directory is asked for with 777, so under the same mask it gets 750, `rwxr-x---`. Files are asked for with 666: the execute bit comes only from a program that asks for it, as a linker does, or from `chmod`.

On a machine you share, the usual mask 022 lets every other user read what you write. 027 keeps the others out, and 077 your own group as well.",
    )
    .hint("Write 666 and 027 as bits, three for the owner, three for the group, three for the others. The mask's 1s are cleared.")
    .task(
        r#"**A door without a window.** On a directory, `r` allows reading the list of names in it, and `x` allows looking one name up, which every path through the directory needs. Take `r` away and keep `x`:

```bash
mkdir vault
```

```bash
echo "the secret" > vault/note.txt
```

```bash
chmod 100 vault
```

Predict both of these before you run them:

```bash
ls vault
```

```
ls: cannot open directory 'vault': Permission denied
```

```bash
cat vault/note.txt
```

That prints `the secret`. You may open what you can name and may not ask what is there. A home directory with mode 711 is this arrangement: other users reach a file whose path they were told and cannot list what else you keep.

Now the opposite, `r` without `x`:

```bash
chmod 400 vault
```

```bash
ls vault
```

```bash
cat vault/note.txt
```

`ls` prints `note.txt`, and `cat` is refused: the list of names can be read, and no name can be looked up. Not even the file's size can be had, so `ls -l vault` shows question marks or an error where the details belong. (An `ls` set up to colour its output may complain here too, since it wants to know what each name is.)

```bash
chmod 700 vault
```

```bash
rm -r vault
```

None of these refusals happens to root, whom the kernel lets pass every permission check.

Now the mask of the question. Print your own first:

```bash
umask
```

It is `0022` or `0002` on most machines. Then make a file and a directory under another mask:

```bash
(umask 027; touch quiet.txt; mkdir quiet.d; ls -ld quiet.txt quiet.d)
```

```
drwxr-x--- 2 you you 4096 Dec  8 18:20 quiet.d
-rw-r----- 1 you you    0 Dec  8 18:20 quiet.txt
```

The brackets run the commands in a subshell. The mask belongs to a process and is inherited by its children, so the subshell's mask ends with the subshell: `umask` still prints what it printed before.

```bash
rm -r quiet.txt quiet.d
```"#,
    )
}

/// Processes: a zombie, an orphan, and three ways for a job to end.
fn processes_part(lab: Lesson) -> Lesson {
    lab.choice(
        "zombie",
        "A child process has exited. Its parent is alive and never calls `wait`, so `ps` shows the child in state `Z`, a zombie. What makes that entry go away?",
        &[
            "`kill -KILL` sent to the zombie",
            "The parent waits for it, or the parent ends and the process that adopts the zombie waits for it",
            "The kernel clears it by itself after a while",
            "Only a reboot",
        ],
        1,
        "A zombie is not a running process. Its memory and its open files are gone; what remains is one entry in the process table that keeps the exit status until the parent collects it with `wait`.

A signal cannot end what has already ended: `kill -KILL` reports success and changes nothing. No timer clears it either.

It goes when the parent waits. Or the parent ends: the zombie is then handed to process 1, whose duties include waiting for whatever it is handed, and the entry is gone at once. So the cure for a pile of zombies is to fix or end the **parent**.

One zombie costs a process id and a little kernel memory. The trouble is a parent that makes them without end, since process ids run out. In a container your program is often process 1 itself: every orphan in the container is handed to it, and it never waits for them. `docker run --init` puts a small init in front of it that does.",
    )
    .task(
        "**A zombie and an orphan.** Read `src/bin/zombie.rs`: a parent starts a child that exits at once, and then sleeps for a minute without ever waiting for it.

```bash
./target/release/zombie &
```

```
parent 41350, child 41351
look now:  ps -o pid,ppid,stat,comm -p 41351
```

List the processes of your terminal:

```bash
ps -o pid,ppid,stat,comm
```

```
    PID    PPID STAT COMMAND
  41200   41199 Ss   bash
  41350   41200 S    zombie
  41351   41350 Z    true
  41360   41200 R+   ps
```

The child `true` finished long ago and is still listed, in state `Z`, with the program `zombie` as its parent. `ps -f` and `top` call it `<defunct>`. Try to kill it, with the child's number from your own output in the place of `CHILD`:

```bash
kill -KILL CHILD
```

No complaint, and `ps` shows no change. Now end the parent, which is the last job you started:

```bash
kill $!
```

```bash
ps -o pid,ppid,stat,comm
```

Parent and zombie are both gone: the zombie was handed to process 1, which waited for it.

Now the other way round. Read `src/bin/orphan.rs`: the parent starts `sleep 60` and exits at once.

```bash
./target/release/orphan
```

Run the `ps` line it prints:

```
    PID    PPID STAT COMMAND
  41401       1 S    sleep
```

The child is alive and its parent is now process 1, not the process that started it (`systemd` on the server, `launchd` on the Mac). A process always has a parent, so the kernel gave the orphan a new one. If you see another number than 1, that process is a **subreaper**: one that asked the kernel for the orphans below it, as a user's own `systemd` does. The `sleep` ends by itself after a minute.",
    )
    .number(
        "killed",
        "A shell reports a child that was ended by a signal with the status 128 plus the signal's number. TERM is signal 15 and KILL is signal 9. A background job is ended with `kill -KILL`. What does `echo $?` print after `wait` on it?",
        137.0,
        "",
        "128 + 9 = 137. The process returned nothing itself: the kernel recorded the signal that ended it, and the shell turns that into a number above 128. For TERM it is 128 + 15 = 143. `kill -l 137` translates back and prints `KILL`.

That holds only while the signal ends the process. A program may **catch** TERM, finish what it is doing and exit with a status of its own choosing: `checkpoint.sh` saves its step and exits with 0, and `wait` then reports 0. KILL cannot be caught, so its answer is always 137, with nothing saved.

You will read these numbers in other people's tools. A container or a job step that \"exited with code 137\" was ended by KILL, most often by the kernel's out-of-memory killer. 143 says it was asked to stop and had no handler. 0 after a TERM says it had one. (One exception: process 1 of a container ignores a TERM it has no handler for, so it sits out the grace period and ends with 137.)",
    )
    .task(
        "**Ask, then force.** Read `checkpoint.sh`, a stand-in for a training job: it counts steps, and on TERM it writes its step to `checkpoint.txt` and exits with 0.

```bash
./checkpoint.sh &
```

Give it a few seconds, then ask it to stop:

```bash
kill -TERM $!
```

```
TERM received: checkpoint saved at step 10
```

```bash
wait $!
```

```bash
echo $?
```

`0`, and `cat checkpoint.txt` shows the step it reached. Type `echo $?` straight after `wait`, since every command replaces `$?`. Now the same job, and no asking:

```bash
./checkpoint.sh &
```

```bash
kill -KILL $!
```

```bash
wait $!
```

```bash
echo $?
```

`137`, and bash reports the job as `Killed`. `checkpoint.txt` still holds the old step: no line of the script ran after the signal. Last, a TERM for a program with no handler:

```bash
sleep 300 &
```

```bash
kill -TERM $!
```

```bash
wait $!
```

```bash
echo $?
```

`143`, and the job is reported as `Terminated`.

```bash
rm checkpoint.txt
```

Every scheduler stops a job in these two steps. Slurm sends TERM and, 30 seconds later unless the site set `KillWait` otherwise, KILL. Kubernetes does the same with a grace period of 30 seconds by default, and `docker stop` with 10. A job that traps TERM gets that long to save its work. A job that does not, or that takes longer, loses what it had in memory.",
    )
}

/// System calls and memory: the cost of a call, resident memory, the page
/// cache.
fn memory_part(lab: Lesson) -> Lesson {
    lab.about(
        "percall",
        "`dd` copies 1 000 000 bytes from `/dev/zero` to `/dev/null` one byte at a time: one `read` and one `write` for every byte. That takes 0.60 s. Copied as a single block the same bytes take 0.002 s, which you may neglect. About how many nanoseconds does one system call cost here?",
        300.0,
        5.0,
        "ns",
        "A million blocks of one byte are 2 000 000 calls, and 0.60 s / 2 000 000 = 300 ns each. Nothing else differs between the two runs. The bytes are the same, and neither device does any work: `/dev/zero` hands out zeros and `/dev/null` drops what it is given. The whole 0.6 s is the price of entering the kernel and coming back two million times, with `dd`'s own loop around it.

300 ns is some hundreds of processor cycles, where a call of an ordinary function costs a few. The copying itself is nearly free: as one block the million bytes took 0.002 s.

That gap is why every program buffers. Rust's `BufWriter` collects 8 KiB before it makes one `write`, and Python's files do the same unless you ask them not to. A loop that reads a large file a few bytes at a time without a buffer spends its time in this experiment's first line.",
    )
    .hint("How many system calls does the one-byte run make in all? Divide the time by that.")
    .task(
        "**What a system call costs.** Time the two copies of the question. (Both lines work on macOS too.)

```bash
time dd if=/dev/zero of=/dev/null bs=1 count=1000000
```

```
1000000+0 records in
1000000+0 records out
1000000 bytes (1.0 MB, 977 KiB) copied, 0.584084 s, 1.7 MB/s

real    0m0.588s
user    0m0.168s
sys     0m0.421s
```

```bash
time dd if=/dev/zero of=/dev/null bs=1000000 count=1
```

```
1000000 bytes (1.0 MB, 977 KiB) copied, 0.00156189 s, 1.0 GB/s
```

(Do not check the rate on that line against its time: this `dd` reckons the two over slightly different intervals.) Divide your first time by 2 000 000. The server above gives about 290 ns for a call. Of that, `sys` is the time spent inside the kernel, 0.421 s or about 210 ns a call, and `user` is `dd`'s own loop. Time it twice on a quiet machine: when `real` is much more than `user` and `sys` together, something else had the processor.

You need not take the two million on trust. On Linux the kernel counts every process's `read` and `write` calls in `/proc/<pid>/io`, and a shell's count includes the children it has waited for:

```bash
sh -c 'dd if=/dev/zero of=/dev/null bs=1 count=1000000 2>/dev/null; grep sysc /proc/$$/io'
```

```
syscr: 1000031
syscw: 1000006
```

That line starts a small shell, runs `dd` in it, and prints the shell's own counters: a million reads and a million writes, and a few dozen more for starting the two programs.

Optional, where `strace` is installed (`sudo apt install strace`, which needs root): let it count the calls by name. It stops the process at every call, so the run is many times slower. Use a tenth of the bytes:

```bash
strace -c dd if=/dev/zero of=/dev/null bs=1 count=100000
```

It prints a table with one row for each system call, and `read` and `write` stand in it with a little over 100 000 calls each.",
    )
    .number(
        "pages",
        "A program asks for 200 MiB of memory and then writes one byte into each page of the first 50 MiB. A page is 4 KiB. How many pages does it write to?",
        12_800.0,
        "pages",
        "50 MiB is 51 200 KiB, and 51 200 / 4 = 12 800 pages.

The asking costs almost nothing. The kernel notes that 200 MiB of addresses now belong to the process, so `VmSize` grows by about 204 800 kB, and it maps no memory at all. The first write to a page finds nothing there: a **page fault**. The kernel takes a free page, fills it with zeros, maps it, and lets the write go on. It is a **minor** fault, since nothing had to come from a disk.

So after the writes `VmRSS`, the memory that is really there, has grown by 12 800 × 4 kB = 51 200 kB, and `VmSize` has not grown at all. The other 150 MiB never existed outside the kernel's bookkeeping.

12 800 is also the most faults those writes can cause. A kernel may answer one fault with a **huge page** of 2 MiB, which is 512 small pages at once, and 50 MiB is then only 25 faults. The task shows which of the two your server does.",
    )
    .hint("Put both sizes in KiB first: 1 MiB is 1 024 KiB.")
    .task(
        "**Reserved is not resident.** Read `src/bin/reserve.rs`. It prints what the kernel says of it at the start, after asking for 200 MiB, and after writing to 50 MiB of that. Then it holds still for a minute. The figures come from `/proc`, so do this on the server.

Write down what you expect of `VmSize` and `VmRSS` on each of the three lines, then run it:

```bash
./target/release/reserve &
```

```
pid 41500
at the start             VmSize    3604 kB   VmRSS   1752 kB   minor faults    111
200 MiB reserved         VmSize  208408 kB   VmRSS   1760 kB   minor faults    112
50 MiB written to        VmSize  208408 kB   VmRSS  54560 kB   minor faults    537
holding for 60 s:  grep -E 'VmSize|VmRSS' /proc/41500/status
```

Asking moved `VmSize` by 204 804 kB (the 200 MiB and one page more for the allocator's own note) and `VmRSS` by 8 kB. Writing moved `VmRSS` by 52 800 kB and `VmSize` not at all. While it holds, read the same from outside:

```bash
grep -E 'VmSize|VmRSS' /proc/$!/status
```

```bash
ps -o pid,vsz,rss,min_flt -p $!
```

`top` shows these two columns as `VIRT` and `RES`. A process may show tens of gigabytes of `VIRT` and be small: what a machine runs out of, and what the out-of-memory killer weighs, is resident memory.

Now the faults. The writes above caused 425, not 12 800. (Your count will differ, anywhere from about 25 to about 540, for a reason that follows.) Ask how the memory was given:

```bash
grep AnonHugePages /proc/$!/smaps_rollup
```

```
AnonHugePages:     51200 kB
```

51 200 kB came as huge pages: 25 of them, one fault each. The other 400 faults were small pages at the start of the block, before the first address that is a multiple of 2 MiB: the block starts at a different address on every run, so that number can be anything from none to 511, while the 51 200 kB stays. (If your line says 0 kB, your kernel gave small pages and your count was near 12 800.) Huge pages save faults and page-table entries. Their price is that one byte written makes 2 MiB resident.

```bash
kill $!
```

Whether huge pages are used is a matter of settings. `cat /sys/kernel/mm/transparent_hugepage/enabled` shows the kernel's: on this server `madvise`, huge pages only for memory a program asks them for. Here the C library's allocator asks, for its large blocks, and a tunable turns that off:

```bash
GLIBC_TUNABLES=glibc.malloc.hugetlb=0 ./target/release/reserve &
```

```
200 MiB reserved         VmSize  208096 kB   VmRSS   1768 kB   minor faults    116
50 MiB written to        VmSize  208096 kB   VmRSS  52964 kB   minor faults  12915
```

12 799 faults for 12 800 pages: the block's first page was already there, written by the allocator.

```bash
kill $!
```",
    )
    .choice(
        "cache",
        "You read a 200 MB file from the disk with `dd`, and at once read it again. The second read is a hundred times faster. `free -m`, taken before and after the **first** read, shows which change?",
        &[
            "`used` grows by about 200: the file is now part of `dd`'s memory",
            "`buff/cache` grows by about 200, `free` falls by about as much, and `available` hardly moves",
            "`available` falls by about 200: memory that holds a file cannot be given to a program",
            "Nothing changes: the second read is fast because the disk has a cache of its own",
        ],
        1,
        "The kernel keeps every page it reads from a disk in the **page cache**, for as long as nobody needs the memory for something else. The first read came from the disk at the disk's pace. The second was a copy from memory to memory, at gigabytes a second.

`dd` has exited, so the pages are no process's memory: they are the kernel's, counted under `buff/cache` and not under `used`. `free` falls, because those pages were free before. `available` hardly moves, because a cached page that matches the disk can be dropped the moment a program needs memory.

That is why a healthy server shows little `free` memory, and why that is no cause for alarm: memory with nothing in it is wasted, so the kernel fills it with files. Read `available`.

A training run meets this at every epoch. The first pass over a dataset comes from the disk. The later ones come from memory if the dataset fits beside the job, and from the disk every time if it does not.",
    )
    .task(
        "**The page cache.** `free` and the flags below are Linux's, so do this on the server, in the lab's folder. It writes a file of 200 MB and removes it again.

```bash
dd if=/dev/urandom of=big.bin bs=1M count=200
```

A write goes through the page cache too, so the file is in memory now. To see a first read, put this one file out of the cache. That needs no root and touches nothing else. (The switch that empties the whole cache, `drop_caches`, needs root and slows everything on the machine: leave it alone.)

```bash
sync big.bin
```

```bash
dd if=big.bin iflag=nocache count=0
```

`sync` has the file's pages written to the disk, since a page that was not yet written cannot be dropped. The `dd` copies nothing: `iflag=nocache` with `count=0` tells the kernel that this file's cached pages are no longer wanted.

```bash
free -m
```

```
               total        used        free      shared  buff/cache   available
Mem:           11924        3227        1050        1349        9215        8696
```

```bash
dd if=big.bin of=/dev/null bs=1M
```

```
209715200 bytes (210 MB, 200 MiB) copied, 4.50341 s, 47 MB/s
```

```bash
free -m
```

```
Mem:           11924        3260         762        1349        9471        8664
```

`buff/cache` rose by 256 and `free` fell by 288, while `available` lost 32. On a server that others use the figures move by tens of megabytes by themselves, and the 200 still stand out. Now the second read:

```bash
dd if=big.bin of=/dev/null bs=1M
```

```
209715200 bytes (210 MB, 200 MiB) copied, 0.0509534 s, 4.2 GB/s
```

The same bytes, the same command, and about ninety times the speed. If your first read was as fast as this one, the file was still cached: check with `df -T .` that the folder is not on a `tmpfs`, and run the `sync` and `nocache` lines again.

```bash
rm big.bin
```

```bash
free -m
```

`buff/cache` is down by about 200 again: the pages of a file that no longer exists are of no use to anyone.",
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("linux.lab-machine.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// The text of every task, joined.
    fn tasks() -> String {
        let steps = lab().steps;
        let bodies = steps.iter().filter_map(|s| match s {
            Step::Do { body } => Some(body.as_str()),
            _ => None,
        });
        bodies.collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "linux.lab-machine");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lab.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let mut tasks = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    tasks += 1;
                    assert!(body.starts_with("**"), "a task with no name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    // One command to a block.
                    for block in body.split("```bash\n").skip(1) {
                        let command = block.split("```").next().unwrap_or_default();
                        assert_eq!(command.trim_end().lines().count(), 1, "{command}");
                    }
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
            let (Step::Text { body } | Step::Do { body }) = step else {
                continue;
            };
            assert!(!body.contains('\u{2014}'), "an em dash");
            assert!(!body.contains('\t'), "a tab");
        }
        // Getting the lab, and the ten experiments.
        assert_eq!(tasks, 11);
    }

    /// Every question is a prediction: the step after it is the task that
    /// runs what was predicted.
    #[test]
    fn a_prediction_comes_before_its_task() {
        let lab = lab();
        for pair in lab.steps.windows(2) {
            if let [Step::Question(q), next] = pair {
                assert!(matches!(next, Step::Do { .. }), "{} predicts no task", q.id);
            }
        }
    }

    #[test]
    fn the_material_is_there() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/labs/linux/machine");
        let tasks = tasks();
        for bin in ["makelog", "zombie", "orphan", "reserve"] {
            assert!(dir.join(format!("src/bin/{bin}.rs")).is_file(), "{bin}");
            assert!(
                tasks.contains(&format!("./target/release/{bin}")),
                "{bin} is never run"
            );
        }
        for script in ["both.sh", "checkpoint.sh"] {
            assert!(dir.join(script).is_file(), "{script}");
            assert!(
                tasks.contains(&format!("./{script}")),
                "{script} is never run"
            );
        }
        for file in ["README.md", "Cargo.toml", "Cargo.lock"] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        assert!(tasks.contains("cp -r learn/labs/linux/machine ~/machine-lab"));
    }

    /// The counts the first experiment quotes, from the generator itself.
    #[test]
    fn the_log_is_what_the_lab_says() {
        let mut log = Vec::new();
        makelog::write_log(&mut log).expect("writing to memory");
        let log = String::from_utf8(log).expect("the log is text");
        assert_eq!(log.lines().count(), 300_000);
        let tasks = tasks();
        let head: Vec<&str> = log.lines().take(3).collect();
        assert!(tasks.contains(&head.join("\n")), "the first three lines");

        let mut clients: BTreeMap<&str, u32> = BTreeMap::new();
        let (mut errors, mut run, mut longest) = (0, 0, (0, ""));
        let mut before = "";
        for line in log.lines() {
            let fields: Vec<&str> = line.split(' ').collect();
            assert_eq!(fields.len(), 6, "{line}");
            *clients.entry(fields[1]).or_default() += 1;
            if line.contains(" 500 ") {
                errors += 1;
            }
            // What `uniq -c` counts with no sort before it.
            run = if fields[1] == before { run + 1 } else { 1 };
            before = fields[1];
            if run > longest.0 {
                longest = (run, before);
            }
        }
        assert_eq!(clients.len(), 200);
        let mut busiest: Vec<(u32, &str)> = clients.iter().map(|(ip, n)| (*n, *ip)).collect();
        busiest.sort_unstable_by(|a, b| b.cmp(a));
        for (count, ip) in &busiest[..5] {
            assert!(tasks.contains(&format!("{count:>7} {ip}\n")), "{ip}");
        }
        // No tie among the first six, so every `sort -rn` agrees.
        assert!(busiest.windows(2).take(5).all(|w| w[0].0 > w[1].0));
        assert_eq!(busiest[0], (51_299, "10.0.0.21"));
        assert_eq!(longest, (8, "10.0.0.21"));
        assert!(tasks.contains("The top line is `8 10.0.0.21`"));
        assert_eq!(errors, 5925);
        assert!(tasks.contains("prints 5925."));
    }

    /// The answers are computed here from the rules the lab states.
    #[test]
    fn the_answers_follow_from_the_mechanism() {
        // Signals: 128 + n.
        let (pipe, kill, term) = (13, 9, 15);
        assert!(right("killed", &(128 + kill).to_string()));
        assert!(!right("killed", &(128 + term).to_string()));
        let tasks = tasks();
        assert!(tasks.contains(&format!("It prints `{}`", 128 + pipe)));
        assert!(tasks.contains(&format!("`{}`, and bash reports", 128 + kill)));
        assert!(tasks.contains(&format!("`{}`, and the job is reported", 128 + term)));

        // umask: the masked bits are cleared.
        let (file, dir, mask) = (0o666, 0o777, 0o027);
        assert!(right("umask", &format!("{:o}", file & !mask)));
        assert!(right("umask", "0640"));
        assert!(right("umask", "rw-r-----"));
        assert_eq!(format!("{:o}", dir & !mask), "750");
        assert_eq!(format!("{:o}", file - mask), "637");
        assert!(!right("umask", "637"));

        // Two calls for every one-byte block.
        let calls = 2.0 * 1_000_000.0;
        let each = 0.60 / calls * 1e9;
        assert!(right("percall", &format!("{each:.0}")));
        assert!(right(
            "percall",
            &format!("{:.0}", (0.60 - 0.002) / calls * 1e9)
        ));
        assert!(!right("percall", "600"));
        // The run the task quotes: about 290 ns a call, 210 of them in
        // the kernel.
        assert_eq!((0.584_084 / calls * 1e9_f64).round(), 292.0);
        assert_eq!((0.421 / calls * 1e9_f64).round(), 210.0);
        assert_eq!((4.503_41_f64 / 0.050_953_4).round(), 88.0);

        // Pages and faults.
        let (kib, mib) = (1024_u64, 1024 * 1024_u64);
        let (reserved, written, page, huge) = (200 * mib, 50 * mib, 4 * kib, 2 * mib);
        assert!(right("pages", &(written / page).to_string()));
        assert!(right("pages", "12 800"));
        assert_eq!(reserved / kib, 204_800);
        assert_eq!(written / kib, 51_200);
        assert_eq!(huge / page, 512);
        assert_eq!(written / huge, 25);
        assert_eq!((reserved - written) / mib, 150);
        // What the quoted runs show.
        assert_eq!(208_408 - 3_604, reserved / kib + page / kib);
        assert_eq!(537 - 112, 425);
        assert_eq!(425 - written / huge, 400);
        assert_eq!(12_915 - 116, written / page - 1);
        assert_eq!((9_471 - 9_215, 1_050 - 762, 8_696 - 8_664), (256, 288, 32));

        // Twelve characters in the link's target.
        assert_eq!("original.txt".len(), 12);
        // bash splits the unquoted value in two.
        assert_eq!("words/my report.txt".split(' ').count(), 2);

        assert_eq!(
            answer("links").check(&Given::Multi(vec![0, 3, 4])),
            Ok(true)
        );
        assert_eq!(answer("links").check(&Given::Multi(vec![0, 1])), Ok(false));
        for (key, correct) in [
            ("pipestatus", 0),
            ("redirect", 1),
            ("zombie", 1),
            ("cache", 1),
        ] {
            let Answer::Choice { correct: is, .. } = answer(key) else {
                panic!("{key} is not a choice");
            };
            assert_eq!(is, correct, "{key}");
        }
    }
}
