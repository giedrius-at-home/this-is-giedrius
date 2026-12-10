//! Lesson 1: the shell as a language: pipes, redirection, job control.
//!
//! Its figures: a line taken through the shell's expansions to the argv a
//! program receives, one process's file descriptors under redirection, a
//! pipe between a writer and a reader, and the shell's job control.
//!
//! Every command, output and status in the text was run on bash 5.3 on
//! Linux; the figures' rules were checked against the same shell (what a
//! line expands to, which signals reach a job when its terminal goes).

use std::mem::take;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, esc, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![shell()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sh-expand" => Box::new(Expand::new(spec)),
        "sh-fds" => Box::new(Fds::new(spec)),
        "sh-pipe" => Box::new(Pipe::new(spec)),
        "sh-jobs" => Box::new(Jobs::new(spec)),
        _ => return None,
    })
}

/// The line of the question `argcount`, which the expander is run on in a
/// test.
const ARGCOUNT_LINE: &str = r#"touch "$d".csv log-$d.txt '$d' {a,b}$d"#;

/// The line of the question `procs`.
const PROCS_LINE: &str = "find . -name '*.gz' -print0 | xargs -0 -n 1 zcat | wc -l";

fn shell() -> Lesson {
    Lesson::new("linux", "shell", "The shell is a language", 20)
        .summary("Predict what the shell will do with a line before you run it: the arguments a program receives, where its output goes, what a pipeline does when one end stops, and what its exit status will be.")
        .text(
            r#"You type into a **shell**. On your server that is `bash`: a program like any other, whose job is to read a line, work out which programs to start and with what, and start them. It is also a programming language, with rules as strict as Python's but less visible. Most surprises at the command line come from one of those rules: **the shell rewrites your line before any program sees it**.

For one command, bash does this, always in this order:

1. **Split** the line into words and operators (such as `>` and `|`), at the spaces that are not quoted.
2. **Brace expansion**: `run{1..3}.log` is written out as `run1.log run2.log run3.log`.
3. **Tilde, variables, command substitution, arithmetic**, from left to right: `~` becomes your home directory, `$f` the value of `f`, `$(date +%F)` the output of that command, `$((2 * 5))` the number 10.
4. **Word splitting**: whatever stage 3 put in *outside double quotes* is cut into separate words at spaces, tabs and newlines.
5. **Pathname expansion**, also called globbing: a word with an unquoted `*`, `?` or `[…]` is replaced by the names of the files that match it.
6. **Quote removal**. Then the redirections (`> out.txt`) are set up and taken off the line.

What is left is a list of strings: the **argument vector**, `argv`. The shell makes a new process (`fork`) and replaces it with the program the first string names (`exec`), handing over the list. The program never sees the `*`, the `$` or the quotes. `sys.argv` in Python is exactly this list."#,
        )
        .figure(
            fig("sh-expand").set("line", "var"),
            "A shell where the variable f holds my file.txt, in a directory of three files. Step the line through the six stages and watch the number of words. Then try the other lines, and each of them with quotes round the coloured part.",
        )
        .goal(
            "onearg",
            "`rm $f` is about to delete the wrong things: here is the argv it ends with. Choose the quoting that gives `rm` exactly one argument, the name of the file.",
            fig("sh-expand").set("line", "var").set("stage", 6),
            "line=var&args=1&arg1=my file.txt",
            r#"Unquoted, the value is cut at its space in stage 4, and `rm` receives `my` and `file.txt`: two names that are not the file you meant, and if they exist they are gone. In double quotes the variable is still replaced, but its value is not split: one argument, `my file.txt`.

Single quotes also give one argument, but it is the two characters `$f`, because nothing at all is replaced inside them. The habit that follows: write `"$var"` every time, unless you want the splitting."#,
        )
        .hint("Two of the three choices give one argument. Read what the argument is.")
        .text(
            r#"To **quote** is to take a character's special meaning away. There are three ways:

- **Single quotes**, `'…'`: everything inside is literal. No `$`, no `*`, no backslash means anything.
- **Double quotes**, `"…"`: `$var`, `$(…)` and `$((…))` still work, but what they put in is never split and never globbed. Spaces and `*` are plain characters.
- **Backslash**, `\`: quotes the one character after it. `my\ file.txt` is one word.

Quotes need not wrap a whole word, and they do not end one. `"$dir"/*.csv` is a single word: its first part is protected, and its `*` is still a pattern.

A script's own arguments follow the same rules. `"$@"` expands to every argument as its own word, exactly as the script received them. `$*` and an unquoted `$@` put them through word splitting again, and `"$*"` joins them all into one word. To pass arguments on to another program, `"$@"` is the form that is right.

Two things follow from the order of the stages. A pattern that matches nothing is left as typed: `ls *.parquet` in a directory without Parquet files runs `ls` with the argument `*.parquet`, and `ls` reports that no file has that name. And braces come before variables, so `{1..$n}` does not count to `n`.

> On your Mac the shell is `zsh`, which differs in stages 4 and 5: it does not split an unquoted `$var`, and a pattern that matches nothing is an error. A script that starts with `#!/bin/bash` is run by bash on both machines."#,
        )
        .number(
            "argcount",
            &format!(
                "A script sets `d=\"2026 12\"` and then runs the line below. How many arguments does `touch` receive, not counting its own name?\n\n```bash\n{ARGCOUNT_LINE}\n```"
            ),
            8.0,
            "arguments",
            r#"Take the words one at a time. `"$d".csv`: the value is inside double quotes, so it stays whole: 1 argument, `2026 12.csv`. `log-$d.txt`: the bare value is cut at its space: 2 arguments, `log-2026` and `12.txt`. `'$d'`: single quotes, nothing is replaced: 1 argument. `{a,b}$d`: braces go first and make `a$d b$d`, and then each bare `$d` is cut in two: 4 arguments. That is 1 + 2 + 1 + 4 = 8.

To check any line, put `printf '<%s>\n'` where the command is: it prints each argument it receives on a line of its own."#,
        )
        .hint("Braces are expanded before variables. After that, each bare $d adds one extra word, because its value has one space.")
        .choice(
            "subst",
            "The directory holds `a.csv`, `b.csv` and `my file.txt`. Which line gives `wc` exactly three file names, one for each file?",
            &["`wc -l $(ls)`", "`wc -l \"$(ls)\"`", "`wc -l *`", "`wc -l \"*\"`"],
            2,
            r#"`*` is expanded in stage 5, after word splitting, so the names it produces are never cut: three words, spaces and all.

`$(ls)` is replaced in stage 3 by the text that `ls` printed, and stage 4 then cuts that text at every space and newline: four words, `a.csv`, `b.csv`, `my` and `file.txt`. Quoting it stops the cutting altogether and leaves one word with two newlines in it. `"*"` is a file name of one character. So loop over files with `for f in *.csv`, never with `for f in $(ls)`."#,
        )
        .with(fig("sh-expand").set("line", "subst"))
        .text(
            r#"Every program ends with an **exit status**: a number from 0 to 255 that it hands back to whoever started it. **0 means success; anything else means failure**, and the number says which kind. The shell keeps the status of the last command in `$?`.

```bash
grep -q nologin /etc/passwd; echo $?     # 0: a line matched
grep -q zebra /etc/passwd;   echo $?     # 1: no line matched
grep -q zebra /no/such/file; echo $?     # 2: an error
```

Some statuses the shell sets itself: 127 when the command was not found, 126 when it was found but could not be run, and 128 + n when the program was killed by signal number n.

The shell's control flow runs on statuses:

- `a ; b` runs `a`, then `b`, whatever happened.
- `a && b` runs `b` only if `a` succeeded.
- `a || b` runs `b` only if `a` failed.
- `! a` turns the status round: 0 becomes 1, and anything else becomes 0.

The status of a list is the status of the last command that ran. `&&` and `||` have **equal precedence** and are read from left to right, unlike `and` and `or` in Python: `a || b && c` means `(a || b) && c`.

`if` and `while` test a status too. `if grep -q ERROR train.log; then …` runs `grep` and branches on how it ended. There is no separate boolean type."#,
        )
        .number(
            "chain",
            "What number does this line print?\n\n```bash\ntrue || false && false ; echo $?\n```",
            1.0,
            "",
            r#"The list groups from the left: `(true || false) && false`. `true` succeeds, so the `false` after `||` is skipped and the group has status 0. Then `&&` runs its right side, `false`, and the list ends with status 1.

Read as Python, `True or (False and False)`, the answer would be 0. That reading is wrong in the shell. The same trap sits in the popular `test && this || that`: when `this` fails, `that` runs as well. For an either-or, write `if`."#,
        )
        .hint("&& and || have the same precedence. Group from the left, and skip what a short circuit skips.")
        .text(
            r#"A process does all its input and output through **file descriptors**: small whole numbers, each an index into a table the kernel keeps for that process. An entry points to something open: a file, a terminal, a pipe, a socket. Three are open by convention when a program starts:

- **0, standard input** (stdin): where it reads.
- **1, standard output** (stdout): where its results go.
- **2, standard error** (stderr): where messages and errors go, so that they do not mix with the results.

In a terminal all three point to the terminal. The program reads 0 and writes 1 and 2, and does not know what is at the other end. **Redirection** is the shell changing where an entry points, after `fork` and before `exec`:

- `> file` points 1 at the file, emptied first. `>> file` appends instead.
- `< file` points 0 at the file.
- `2> file` points 2 at the file. Any descriptor's number can go in front.
- `2>&1` makes 2 point to **whatever 1 points to at that moment**. It copies the pointer. It does not tie 2 to 1.
- `&> file` is bash's short form of `> file 2>&1`.
- `<<< "some text"`, a **here-string**, gives the text to 0.

Redirections are applied **from left to right**, one at a time. That is the whole reason these two lines differ:

```bash
python train.py > out.log 2>&1     # results and errors both in out.log
python train.py 2>&1 > out.log     # errors still on the terminal
```"#,
        )
        .figure(
            fig("sh-fds"),
            "The file descriptors of one process. Press > out.txt and then 2>&1, and read where each number points. Start again and press them in the other order.",
        )
        .goal(
            "both",
            "This is `cmd 2>&1 > out.txt`: the errors still reach the terminal. Change the redirections so that both 1 and 2 point to `out.txt`.",
            fig("sh-fds").set("start", "wrong"),
            "1=file&2=file",
            r#"`> out.txt` must come first, so that 1 already points to the file when `2>&1` copies it. In the other order, `2>&1` copies 1 while it still points to the terminal, and only then is 1 moved.

Under the syntax these are system calls, which the system calls lesson takes apart: `> out.txt` is `open` followed by `dup2(fd, 1)`, and `2>&1` is `dup2(1, 2)`. The swapped order has a use of its own. `cmd 2>&1 > out.txt | less` sends only the errors to `less`: 1 pointed to the pipe when it was copied, and was moved to the file afterwards."#,
        )
        .hint("Start again, then think about what 1 points to at the moment 2>&1 copies it.")
        .text(
            r#"`a | b` joins two commands with a **pipe**: a buffer inside the kernel with a write end and a read end. The shell creates it, starts `a` with descriptor 1 pointing to the write end and `b` with descriptor 0 pointing to the read end, and neither program knows.

What you need in order to predict a pipeline:

- **Every stage is its own process, and they all run at the same time.** `a` does not finish before `b` starts. Data flows through as it is produced, which is why a pipeline can work through a file far larger than memory.
- **The buffer is bounded**: 64 KiB by default on Linux. When it is full, a `write` **blocks**: the kernel puts the writer to sleep until the reader has made room. When it is empty, a `read` blocks until data arrives. So a fast stage is held to the speed of the slowest, with no code written for it. This is **back-pressure**, the idea behind `prefetch_factor` in a PyTorch DataLoader: the workers may run only so many batches ahead of the training loop.
- **End of input**: when the writer exits, its end closes. The reader drains what is left, and its next `read` returns nothing, which is how `sort` or `wc` learns that the input is over.
- **Reader gone**: when the reader exits first, the writer's next `write` has nowhere to go. The kernel sends the writer the signal **SIGPIPE**, which kills it unless it has arranged otherwise. That is why `zcat huge.log.gz | head` returns at once: `head` prints ten lines and exits, and `zcat` is stopped at its next write instead of unpacking the whole file."#,
        )
        .figure(
            fig("sh-pipe"),
            "A writer with 256 KiB to send, the pipe, and a reader half as fast. Play it and watch who waits. Then make the reader the faster one. Each step is 1/128 of a second.",
        )
        .about(
            "stall",
            "A writer produces 1 MiB of output every second. Its reader has stalled and reads nothing. The pipe starts empty and holds 64 KiB. After how many milliseconds does the writer block?",
            62.5,
            0.5,
            "ms",
            "1 MiB is 1 024 KiB, so the pipe is full after 64 ÷ 1 024 = 1/16 of a second, 62.5 ms, and the writer's next `write` puts it to sleep. From then on it produces nothing at all, however fast it could run.

A pipe couples two processes; it is not a place to keep work. It holds a sixteenth of a second of this writer's output. If two stages need real buffering between them, that is a file or a queue.",
        )
        .with(fig("sh-pipe").set("writer", 1024).set("reader", 0))
        .hint("Time is capacity ÷ rate, in the same units: 64 KiB and 1 024 KiB per second.")
        .goal(
            "sigpipe",
            "The reader here has stalled. Let the pipe fill until the writer blocks. Then make the reader exit, as `head` does when it has enough, and take one more step.",
            fig("sh-pipe").set("writer", 1024).set("reader", 0),
            "writer=sigpipe&lost=64",
            "The blocked `write` failed and the kernel sent the writer SIGPIPE, signal 13, which killed it. The 64 KiB in the pipe went with it: once the last reader is gone, nobody can read them.

This is what happens in `zcat huge.log.gz | head`. `zcat` does at most a pipe's worth of work that nobody wanted, and is then stopped. It also means a writer cannot tell how much of what it wrote was really read.",
        )
        .hint("Play until nothing moves: the pipe shows 64 of 64 KiB. Then press Reader exits, and step once.")
        .text(
            r#"A pipeline has one exit status per stage, and `$?` holds one number. By default it is the status of the **last** stage, and the others are dropped. (bash keeps them all in the array `PIPESTATUS` until the next command.)

```bash
zcat missing.gz | wc -l
```

This prints an error from `zcat`, then `0`, and `$?` is 0: `zcat` failed with status 1, `wc` counted the nothing it received and succeeded. A script would carry on with a wrong number. So bash scripts that matter start with this line:

```bash
set -euo pipefail
```

- `-e`: exit at once when a command fails. A command whose status is being tested does not count: the condition of an `if` or `while`, and every command but the last in a `&&` or `||` list.
- `-u`: using a variable that was never set is an error, where it would quietly expand to nothing. With a variable's name mistyped, `rm -rf "$build_dri"/tmp` is `rm -rf /tmp`; under `-u` it is an error message.
- `-o pipefail`: a pipeline's status is that of the **last stage that failed**, and 0 only if every stage succeeded. With it, `(exit 3) | (exit 5) | true` has status 5.

A process killed by signal number n is reported with status 128 + n, and under `pipefail` being killed counts as failing."#,
        )
        .number(
            "pipestatus",
            "A script has `set -o pipefail`. In it, `zcat big.log.gz | head -n 1` prints the first line: `head` exits with status 0, and `zcat` is killed by SIGPIPE, which is signal number 13. What is `$?` after the pipeline?",
            141.0,
            "",
            "128 + 13 = 141. `head` succeeded, but under `pipefail` the status is that of the last stage that failed, and `zcat` was killed. Without `pipefail` the answer would be 0, the status of `head`.

So a line that did exactly what you wanted counts as a failure, and with `-e` as well the script stops there. When you cut a stream short on purpose in a strict script, say so: `zcat big.log.gz | head -n 1 || true`.",
        )
        .hint("A process killed by signal n has status 128 + n. Under pipefail the last stage that failed decides.")
        .text(
            r#"Here is the pipeline every data engineer ends up writing. A web server's log has one request on each line, starting with the client's address. Which ten addresses sent the most requests?

```bash
zcat access.log.gz | cut -d' ' -f1 | sort | uniq -c | sort -rn | head
```

- `zcat` unpacks the file to stdout. (`gunzip -c` does the same, on a Mac too.)
- `cut -d' ' -f1` keeps the first field of each line, cutting at single spaces.
- `sort` puts equal addresses next to each other.
- `uniq -c` replaces each run of equal lines by one line, with the length of the run in front.
- `sort -rn` sorts by that count, as a number, largest first.
- `head` keeps the first ten lines.

Six stages: six processes, started together and joined by five pipes.

`sort | uniq -c` is SQL's `GROUP BY` with `COUNT(*)`, done the way a database does a sort-based aggregation. `uniq` only compares neighbours, so the sort must come first; without it you get one group for each run, not for each value. The whole line is `SELECT ip, COUNT(*) … GROUP BY ip ORDER BY 2 DESC LIMIT 10`. Only the two `sort` stages need all their input before they can print anything, and `sort` moves to temporary files when the input outgrows its buffer. Every other stage handles a line and forgets it.

The other tools you will reach for:

- `grep PATTERN` keeps the lines that match, like a `WHERE`. `grep -c` counts them and `grep -v` keeps the others.
- `awk '{print $1}'` prints the first field, cutting at any run of blanks, which `cut` cannot do. The single quotes matter: `$1` is for awk, and the shell must not touch it.
- `wc -l` counts lines.
- `tee file` copies stdin to the file and also to stdout: a tap in the middle of a pipeline.
- `xargs cmd` turns stdin into arguments: it reads names and runs `cmd name1 name2 …`. It cuts at blanks, so a name with a space breaks it. `find . -name '*.csv' -print0 | xargs -0 wc -l` separates the names with a zero byte instead, the one byte a file name cannot contain."#,
        )
        .number(
            "procs",
            &format!(
                "Four files under the current directory match `*.gz`. How many processes are started to run this line, not counting the shell itself?\n\n```bash\n{PROCS_LINE}\n```"
            ),
            7.0,
            "processes",
            "The shell starts one process for each stage, three at once: `find`, `xargs` and `wc`, joined by two pipes. `xargs -n 1` then starts `zcat` once for each name it reads, one after another: four more, 3 + 4 = 7. Each `zcat` inherits the file descriptors of `xargs`, so its output goes down the same pipe to `wc`. Without `-n 1`, `xargs` would hand all four names to a single `zcat`, and there would be four processes.

Two details from earlier in the lesson are at work. The quotes keep the shell from expanding `*.gz` itself, so that `find` receives the pattern. And `-print0` with `-0` keeps a name with a space in one piece.",
        )
        .hint("One process for each stage of the pipeline, and then one for each time xargs runs its command.")
        .task(
            r#"**Try it on your server.** Every Linux machine has `/etc/passwd`: one account on each line, its fields separated by `:`, the seventh being the login shell. Group the accounts by shell:

```bash
cut -d: -f7 /etc/passwd | sort | uniq -c | sort -rn
```

Take the first `sort` out and see what `uniq -c` makes of unsorted input. Then look at every status of a pipeline:

```bash
yes | head -n 1; echo "${PIPESTATUS[@]}"
```

It prints `y` and then `141 0`: `yes` was killed by SIGPIPE, and `head` succeeded.

Last, ask a tool what it is:

```bash
sort --version
```

If the answer names `uutils coreutils`, your `sort`, `cut`, `uniq`, `head` and `wc` are the rewrite of the classic GNU tools in Rust. They take the same options."#,
        )
        .text(
            r#"One terminal, several programs: the shell arranges that with **job control**. Each pipeline you start is a **job**, and the shell puts its processes into a **process group** of their own. The terminal has exactly one **foreground process group** at a time. That group receives what you type, and the signals the terminal makes from certain keys.

- A command typed plainly runs in the **foreground**: its group owns the terminal, and the shell waits for it.
- A command ending in `&` runs in the **background**: the shell prints its job number and process id, as in `[1] 48213`, and gives you the prompt back at once.
- **Ctrl-C** makes the terminal send **SIGINT** to the foreground group, and by default the job dies. **Ctrl-Z** sends **SIGTSTP**: the job is **stopped**, frozen in memory, and the shell takes the terminal back.
- `jobs` lists the shell's jobs. `fg` moves a job to the foreground and `bg` lets a stopped job run on in the background; both wake it with **SIGCONT**. `kill %1` sends job 1 **SIGTERM**, a request to exit. `wait` holds the shell until the background jobs have finished, and `wait %1` returns the exit status of job 1.

Then there is the end of the terminal. When the window closes or the ssh connection drops, the kernel sends **SIGHUP**, the hang-up signal, to the shell, and bash passes it on to every job in its table. By default SIGHUP kills. There are two ways out:

- `nohup cmd &` starts `cmd` with SIGHUP ignored, and sends its output to the file `nohup.out` if it would have gone to the terminal.
- `disown` takes a job that is already running off the shell's table, so that bash does not send it the SIGHUP. Its output must already go to a file: a write to a terminal that no longer exists fails.

The processes lesson explains signals properly, and the ssh lesson gives you `tmux`, which makes both tricks unnecessary."#,
        )
        .figure(
            fig("sh-jobs"),
            "The shell, one job and the terminal. Press what you would type, and watch the job's state and which process group owns the terminal. Try a command while the job is in the foreground.",
        )
        .goal(
            "survive",
            "`python train.py > out.log 2>&1` is running in the foreground and you have to close the laptop. Without killing the job, make it survive the terminal closing, and then close the terminal.",
            fig("sh-jobs").set("start", "fg"),
            "terminal=closed&alive=1&starts=0",
            r#"Ctrl-Z stops the job and gives you the prompt back. `bg` lets it run on in the background. `disown` takes it off bash's table. When the terminal closes, the kernel sends SIGHUP to bash, bash has no job to pass it on to, and the job runs on, writing to `out.log`.

Each step is needed. A job left stopped is killed when bash exits, and one left on the table gets the SIGHUP. Had you started it as `nohup python train.py > out.log 2>&1 &`, none of this would have been needed. It is fragile all the same: you can no longer bring the job back to a terminal, which is what `tmux` is for, later in this course."#,
        )
        .hint("You need the prompt back first, with the job still running. Then take it off bash's table.")
        .text(
            r#"**What you can do now**

- Take a line through the shell's stages, say what `argv` the program receives, and quote so that it is the one you meant.
- Read and write exit statuses: `$?`, `&&`, `||`, `!`, and `set -euo pipefail` at the top of a script.
- Point file descriptors 0, 1 and 2 where you want them, and say why the order of redirections matters.
- Say what a pipe does when it is full, when it is empty and when its reader has gone, and build a `sort | uniq -c` pipeline over a file larger than memory.
- Stop, resume, background and kill a job, and keep one alive after its terminal has closed.

Next: files, permissions and what an inode is."#,
        )
}

// What the figures share.

/// `text` cut into lines of at most `width` characters, at its spaces.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// How many characters of small text a note's line holds, and how many
/// lines a drawing leaves for a note.
const NOTE_WIDTH: usize = 64;
#[cfg(test)]
const NOTE_LINES: usize = 3;

/// A note in small text, centred, its first line at `top`.
fn note(svg: &mut Svg, top: f64, text: &str) {
    for (i, line) in wrapped(text, NOTE_WIDTH).iter().enumerate() {
        svg.text((200.0, top + 14.0 * i as f64), "lf-mid lf-small", line);
    }
}

/// Something to press in a drawing: a box with a label in it.
fn chip(svg: &mut Svg, id: &str, say: &str, label: &str, at: (f64, f64, f64, f64), mono: bool) {
    let (x, y, w, h) = at;
    svg.hit(id, say, |s| {
        s.rect((x, y, w, h), 6.0, "lf-bit");
        s.text(
            (x + w / 2.0, y + h / 2.0 + 4.5),
            if mono { "lf-mid lf-mono" } else { "lf-mid" },
            label,
        );
    });
}

/// `value` to one decimal, without a needless ".0".
fn tidy(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

// A line through the shell's expansions.

/// The little world the lines are expanded in: a home directory, the
/// files of the current directory, and the variables that are set.
const HOME: &str = "/home/you";
const FILES: [&str; 3] = ["a.csv", "b.csv", "my file.txt"];

/// The value of a variable; one that is not set expands to nothing.
fn variable(name: &str) -> &'static str {
    match name {
        "f" => "my file.txt",
        "d" => "2026 12",
        "HOME" => HOME,
        _ => "",
    }
}

/// What a command prints, for `$( )`. The model knows `ls`.
fn output(command: &str) -> String {
    match command.trim() {
        "ls" => FILES.join("\n"),
        _ => String::new(),
    }
}

/// How a piece of a word is quoted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quote {
    Bare,
    Single,
    Double,
    /// One character after a backslash.
    Escaped,
}

/// Where a piece's text came from, which decides what may still happen to
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// As typed: still to be expanded.
    Typed,
    /// Put in by a variable, a command or arithmetic: cut and globbed if
    /// it is bare, and never expanded again.
    Grown,
    /// Put in by a tilde or a glob: final.
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    text: String,
    quote: Quote,
    origin: Origin,
}

impl Piece {
    fn new(text: impl Into<String>, quote: Quote, origin: Origin) -> Self {
        Self {
            text: text.into(),
            quote,
            origin,
        }
    }
}

/// What a word of the line is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// A word that will be an argument.
    Word,
    /// A redirection operator.
    Operator,
    /// The word after one: the file it names.
    Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Word {
    pieces: Vec<Piece>,
    role: Role,
}

impl Word {
    /// The word with its quotes off: what a program would receive.
    fn plain(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect()
    }

    /// The word as the shell still holds it, quotes and all.
    fn shown(&self) -> String {
        let mut out = String::new();
        let mut in_double = false;
        for piece in &self.pieces {
            let double = piece.quote == Quote::Double;
            if double != in_double {
                out.push('"');
                in_double = double;
            }
            match piece.quote {
                Quote::Bare | Quote::Double => out.push_str(&piece.text),
                Quote::Single => {
                    out.push('\'');
                    out.push_str(&piece.text);
                    out.push('\'');
                }
                Quote::Escaped => {
                    out.push('\\');
                    out.push_str(&piece.text);
                }
            }
        }
        if in_double {
            out.push('"');
        }
        out
    }

    fn any(&self, holds: impl Fn(&Piece) -> bool) -> bool {
        self.pieces.iter().any(holds)
    }
}

/// A newline written so that it can be seen in one line of a drawing.
fn visible(text: &str) -> String {
    text.replace('\n', "\\n")
}

/// The index of the bracket that closes the one at `open`, or of the last
/// character when none does.
fn closing(chars: &[char], open: usize) -> usize {
    let mut depth = 0_usize;
    for (at, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    chars.len().saturating_sub(1)
}

/// Stage 1: the line cut into words and redirection operators at its
/// bare blanks. Quotes, a backslash and `$( )` hold a word together.
fn tokens(line: &str) -> Vec<Word> {
    struct Lexer {
        words: Vec<Word>,
        pieces: Vec<Piece>,
        bare: String,
        role: Role,
    }
    impl Lexer {
        fn flush(&mut self) {
            if !self.bare.is_empty() {
                let text = take(&mut self.bare);
                self.pieces
                    .push(Piece::new(text, Quote::Bare, Origin::Typed));
            }
        }
        fn end(&mut self) {
            self.flush();
            if !self.pieces.is_empty() {
                self.words.push(Word {
                    pieces: take(&mut self.pieces),
                    role: self.role,
                });
                self.role = Role::Word;
            }
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let mut lexer = Lexer {
        words: Vec::new(),
        pieces: Vec::new(),
        bare: String::new(),
        role: Role::Word,
    };
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        match c {
            ' ' | '\t' => {
                lexer.end();
                at += 1;
            }
            '\'' => {
                lexer.flush();
                let close = (at + 1..chars.len())
                    .find(|i| chars[*i] == '\'')
                    .unwrap_or(chars.len());
                let text: String = chars[at + 1..close].iter().collect();
                lexer
                    .pieces
                    .push(Piece::new(text, Quote::Single, Origin::Typed));
                at = close + 1;
            }
            '"' => {
                lexer.flush();
                let mut text = String::new();
                let mut i = at + 1;
                while i < chars.len() && chars[i] != '"' {
                    // A quote inside $( ) belongs to the inner command.
                    let end = if chars[i] == '$' && chars.get(i + 1) == Some(&'(') {
                        closing(&chars, i + 1)
                    } else {
                        i
                    };
                    text.extend(&chars[i..=end]);
                    i = end + 1;
                }
                lexer
                    .pieces
                    .push(Piece::new(text, Quote::Double, Origin::Typed));
                at = i + 1;
            }
            '\\' => {
                lexer.flush();
                if let Some(next) = chars.get(at + 1) {
                    lexer
                        .pieces
                        .push(Piece::new(*next, Quote::Escaped, Origin::Typed));
                }
                at += 2;
            }
            '$' if chars.get(at + 1) == Some(&'(') => {
                let end = closing(&chars, at + 1);
                lexer.bare.extend(&chars[at..=end]);
                at = end + 1;
            }
            '>' | '<' => {
                // A number glued in front names the descriptor: 2>.
                let glued = lexer.pieces.is_empty()
                    && !lexer.bare.is_empty()
                    && lexer.bare.chars().all(|d| d.is_ascii_digit());
                let mut operator = if glued {
                    take(&mut lexer.bare)
                } else {
                    String::new()
                };
                lexer.end();
                operator.push(c);
                if c == '>' && chars.get(at + 1) == Some(&'>') {
                    operator.push('>');
                    at += 1;
                }
                lexer.words.push(Word {
                    pieces: vec![Piece::new(operator, Quote::Bare, Origin::Typed)],
                    role: Role::Operator,
                });
                lexer.role = Role::Target;
                at += 1;
            }
            _ => {
                lexer.bare.push(c);
                at += 1;
            }
        }
    }
    lexer.end();
    lexer.words
}

/// The first brace expression of `text`: where it opens and closes, and
/// the texts it stands for. `${` opens a variable, not a brace.
fn brace_in(text: &str) -> Option<(usize, usize, Vec<String>)> {
    let mut from = 0;
    while let Some(open) = text[from..].find('{').map(|i| i + from) {
        from = open + 1;
        if text[..open].ends_with('$') {
            continue;
        }
        let close = text[open..].find('}').map(|i| i + open)?;
        let inside = &text[open + 1..close];
        if let Some((first, last)) = inside.split_once("..")
            && let (Ok(first), Ok(last)) = (first.parse::<i64>(), last.parse::<i64>())
            && (first - last).abs() < 100
        {
            let list: Vec<String> = if first <= last {
                (first..=last).map(|n| n.to_string()).collect()
            } else {
                (last..=first).rev().map(|n| n.to_string()).collect()
            };
            return Some((open, close, list));
        }
        if inside.contains(',') {
            return Some((open, close, inside.split(',').map(str::to_owned).collect()));
        }
    }
    None
}

/// Stage 2: bare braces written out, the leftmost first. It is text only:
/// no file is looked at.
fn braces(words: Vec<Word>) -> Vec<Word> {
    fn expand(word: Word, out: &mut Vec<Word>) {
        for (at, piece) in word.pieces.iter().enumerate() {
            if piece.quote != Quote::Bare || piece.origin != Origin::Typed {
                continue;
            }
            if let Some((open, close, list)) = brace_in(&piece.text) {
                for item in list {
                    let mut next = word.clone();
                    next.pieces[at].text =
                        format!("{}{item}{}", &piece.text[..open], &piece.text[close + 1..]);
                    expand(next, out);
                }
                return;
            }
        }
        out.push(word);
    }
    let mut out = Vec::new();
    for word in words {
        if word.role == Role::Operator {
            out.push(word);
        } else {
            expand(word, &mut out);
        }
    }
    out
}

/// Whole-number arithmetic with `+ - * / %` and brackets, as `$(( ))`
/// does it. `None` when the text is not such a sum.
fn arithmetic(text: &str) -> Option<i64> {
    fn atom(chars: &[char], at: &mut usize) -> Option<i64> {
        match chars.get(*at)? {
            '(' => {
                *at += 1;
                let value = sum(chars, at)?;
                (chars.get(*at) == Some(&')')).then(|| *at += 1)?;
                Some(value)
            }
            '-' => {
                *at += 1;
                atom(chars, at)?.checked_neg()
            }
            _ => {
                let start = *at;
                while chars.get(*at).is_some_and(char::is_ascii_digit) {
                    *at += 1;
                }
                chars[start..*at].iter().collect::<String>().parse().ok()
            }
        }
    }
    fn product(chars: &[char], at: &mut usize) -> Option<i64> {
        let mut value = atom(chars, at)?;
        while let Some(op @ ('*' | '/' | '%')) = chars.get(*at).copied() {
            *at += 1;
            let right = atom(chars, at)?;
            value = match op {
                '*' => value.checked_mul(right)?,
                '/' => value.checked_div(right)?,
                _ => value.checked_rem(right)?,
            };
        }
        Some(value)
    }
    fn sum(chars: &[char], at: &mut usize) -> Option<i64> {
        let mut value = product(chars, at)?;
        while let Some(op @ ('+' | '-')) = chars.get(*at).copied() {
            *at += 1;
            let right = product(chars, at)?;
            value = if op == '+' {
                value.checked_add(right)?
            } else {
                value.checked_sub(right)?
            };
        }
        Some(value)
    }
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut at = 0;
    let value = sum(&chars, &mut at)?;
    (at == chars.len()).then_some(value)
}

/// What stands after a `$` at the start of `after`: its value, and how
/// many bytes of `after` it took. `None` when the `$` is a plain one.
fn dollar(after: &str) -> Option<(String, usize)> {
    if after.starts_with('(') {
        let chars: Vec<char> = after.chars().collect();
        let end = closing(&chars, 0);
        let used: usize = chars[..=end].iter().map(|c| c.len_utf8()).sum();
        let inside = &after[1..used - 1];
        if let Some(sum) = inside
            .strip_prefix('(')
            .and_then(|sum| sum.strip_suffix(')'))
        {
            return Some((arithmetic(sum).unwrap_or(0).to_string(), used));
        }
        // A command's output, without the newlines at its end.
        return Some((output(inside).trim_end_matches('\n').to_owned(), used));
    }
    if let Some(named) = after.strip_prefix('{') {
        let end = named.find('}')?;
        return Some((variable(&named[..end]).to_owned(), end + 2));
    }
    let name = after
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(after.len());
    let starts = after
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    starts.then(|| (variable(&after[..name]).to_owned(), name))
}

/// Stage 3: a tilde that opens a bare word, and every `$…` that is bare
/// or in double quotes, replaced by its value. `log` is told what became
/// what.
fn dollars(words: Vec<Word>, log: &mut Vec<(String, String)>) -> Vec<Word> {
    let mut out = Vec::new();
    for word in words {
        if word.role == Role::Operator {
            out.push(word);
            continue;
        }
        let mut pieces = Vec::new();
        for (at, piece) in word.pieces.into_iter().enumerate() {
            let live =
                piece.origin == Origin::Typed && matches!(piece.quote, Quote::Bare | Quote::Double);
            if !live || piece.text.is_empty() {
                pieces.push(piece);
                continue;
            }
            let mut rest = piece.text.as_str();
            if at == 0 && piece.quote == Quote::Bare && (rest == "~" || rest.starts_with("~/")) {
                pieces.push(Piece::new(HOME, Quote::Bare, Origin::Fixed));
                log.push(("~".to_owned(), HOME.to_owned()));
                rest = &rest[1..];
            }
            let mut plain = String::new();
            while let Some(found) = rest.find('$') {
                plain.push_str(&rest[..found]);
                let after = &rest[found + 1..];
                match dollar(after) {
                    Some((value, used)) => {
                        if !plain.is_empty() {
                            pieces.push(Piece::new(take(&mut plain), piece.quote, Origin::Typed));
                        }
                        log.push((format!("${}", &after[..used]), value.clone()));
                        pieces.push(Piece::new(value, piece.quote, Origin::Grown));
                        rest = &after[used..];
                    }
                    None => {
                        plain.push('$');
                        rest = after;
                    }
                }
            }
            plain.push_str(rest);
            if !plain.is_empty() {
                pieces.push(Piece::new(plain, piece.quote, Origin::Typed));
            }
        }
        out.push(Word {
            pieces,
            role: word.role,
        });
    }
    out
}

/// Stage 4: what stage 3 put in outside quotes is cut at its blanks and
/// newlines. A word left with nothing in it is dropped; a quoted nothing
/// is kept.
fn split(words: Vec<Word>) -> Vec<Word> {
    let mut out = Vec::new();
    for word in words {
        let role = word.role;
        let mut current: Vec<Piece> = Vec::new();
        let mut end = |current: &mut Vec<Piece>| {
            if !current.is_empty() {
                out.push(Word {
                    pieces: take(current),
                    role,
                });
            }
        };
        for piece in word.pieces {
            if piece.origin != Origin::Grown || piece.quote != Quote::Bare {
                current.push(piece);
                continue;
            }
            if piece.text.starts_with(char::is_whitespace) {
                end(&mut current);
            }
            let mut fields = piece.text.split_whitespace().peekable();
            while let Some(field) = fields.next() {
                current.push(Piece::new(field, Quote::Bare, Origin::Grown));
                if fields.peek().is_some() {
                    end(&mut current);
                }
            }
            if piece.text.ends_with(char::is_whitespace) {
                end(&mut current);
            }
        }
        end(&mut current);
    }
    out
}

/// Whether `name` matches `pattern`, whose characters are each either
/// plain or a wildcard (`*` any run, `?` any one).
fn matches(pattern: &[(char, bool)], name: &[char]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((('*', true), rest)) => (0..=name.len()).any(|skip| matches(rest, &name[skip..])),
        Some(((c, wild), rest)) => name
            .split_first()
            .is_some_and(|(first, tail)| (*wild || first == c) && matches(rest, tail)),
    }
}

/// Stage 5: a word with a bare `*` or `?` is replaced by the names in the
/// directory that match it, sorted. One that matches nothing stays as it
/// is. `log` is told each pattern and how many names it matched.
fn glob(words: Vec<Word>, log: &mut Vec<(String, usize)>) -> Vec<Word> {
    let mut out = Vec::new();
    for word in words {
        let pattern: Vec<(char, bool)> = word
            .pieces
            .iter()
            .flat_map(|piece| {
                let live = piece.quote == Quote::Bare && piece.origin != Origin::Fixed;
                piece
                    .text
                    .chars()
                    .map(move |c| (c, live && matches!(c, '*' | '?')))
            })
            .collect();
        if word.role != Role::Word || !pattern.iter().any(|(_, wild)| *wild) {
            out.push(word);
            continue;
        }
        // A name that starts with a dot is matched only by a typed dot.
        let dotted = pattern.first() == Some(&('.', false));
        let mut names: Vec<&str> = FILES
            .into_iter()
            .filter(|name| dotted || !name.starts_with('.'))
            .filter(|name| matches(&pattern, &name.chars().collect::<Vec<_>>()))
            .collect();
        names.sort_unstable();
        log.push((word.shown(), names.len()));
        if names.is_empty() {
            out.push(word);
        }
        for name in names {
            out.push(Word {
                pieces: vec![Piece::new(name, Quote::Bare, Origin::Fixed)],
                role: Role::Word,
            });
        }
    }
    out
}

/// A line taken through every stage.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    /// The words after stages 1 to 5.
    stages: [Vec<Word>; 5],
    /// Stage 6: what the program receives.
    argv: Vec<String>,
    /// The redirections the shell sets up itself: operator and file.
    redirects: Vec<(String, String)>,
    /// What stage 3 replaced, and by what.
    replaced: Vec<(String, String)>,
    /// The patterns stage 5 tried, and how many names each matched.
    globbed: Vec<(String, usize)>,
}

fn run(line: &str) -> Run {
    let mut replaced = Vec::new();
    let mut globbed = Vec::new();
    let cut = tokens(line);
    let braced = braces(cut.clone());
    let grown = dollars(braced.clone(), &mut replaced);
    let parted = split(grown.clone());
    let matched = glob(parted.clone(), &mut globbed);
    let argv = matched
        .iter()
        .filter(|w| w.role == Role::Word)
        .map(Word::plain)
        .collect();
    let redirects = matched
        .windows(2)
        .filter(|pair| pair[0].role == Role::Operator && pair[1].role == Role::Target)
        .map(|pair| (pair[0].plain(), pair[1].plain()))
        .collect();
    Run {
        stages: [cut, braced, grown, parted, matched],
        argv,
        redirects,
        replaced,
        globbed,
    }
}

/// A line the figure offers: what stands before the part that can be
/// quoted, that part, and what stands after it.
#[derive(Clone, Copy, Debug)]
struct Preset {
    key: &'static str,
    label: &'static str,
    before: &'static str,
    part: &'static str,
    after: &'static str,
}

const PRESETS: [Preset; 5] = [
    Preset {
        key: "var",
        label: "rm $f",
        before: "rm ",
        part: "$f",
        after: "",
    },
    Preset {
        key: "glob",
        label: "ls *.csv",
        before: "ls ",
        part: "*.csv",
        after: "",
    },
    Preset {
        key: "brace",
        label: "touch run{1..3}.log",
        before: "touch ",
        part: "run{1..3}.log",
        after: "",
    },
    Preset {
        key: "subst",
        label: "wc -l $(ls)",
        before: "wc -l ",
        part: "$(ls)",
        after: "",
    },
    Preset {
        key: "redirect",
        label: "head … > ~/top.txt",
        before: "head -n $((2 * 5)) ",
        part: "$f",
        after: " > ~/top.txt",
    },
];

/// The quoting of the part: its name in a goal, and the mark.
const QUOTINGS: [(&str, &str); 3] = [("none", ""), ("double", "\""), ("single", "'")];

/// The stages: the short name on the track, and the full one.
const STAGES: [(&str, &str); 6] = [
    ("1 words", "the line is cut into words"),
    ("2 braces", "brace expansion"),
    ("3 $ and ~", "variables, $( ), $(( )) and ~"),
    ("4 split", "word splitting"),
    ("5 glob", "pathname expansion"),
    ("6 argv", "quotes off, and the program starts"),
];

/// A box of the drawing: one word, where it sits and what it is.
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    text: String,
    label: String,
    class: &'static str,
    x: f64,
    row: usize,
    width: f64,
    flash: bool,
}

/// A command line taken through the shell's stages, one at a time, to the
/// argv the program receives.
#[derive(Clone, Debug)]
pub struct Expand {
    line: usize,
    quoting: usize,
    /// 0 is the line as typed; 1 to 6 the stages done so far.
    stage: usize,
}

impl Expand {
    /// `line` is a preset's key (`var`, `glob`, `brace`, `subst`,
    /// `redirect`), `quote` is `none`, `double` or `single`, and `stage`
    /// 0 to 6.
    pub fn new(spec: &FigureSpec) -> Self {
        let line = PRESETS
            .iter()
            .position(|p| p.key == spec.text("line", "var"))
            .unwrap_or(0);
        let quoting = QUOTINGS
            .iter()
            .position(|q| q.0 == spec.text("quote", "none"))
            .unwrap_or(0);
        Self {
            line,
            quoting,
            stage: usize::try_from(spec.whole("stage", 0).clamp(0, 6)).unwrap_or(0),
        }
    }

    /// The part that can be quoted, with the chosen quotes round it.
    fn part(&self) -> String {
        let mark = QUOTINGS[self.quoting].1;
        format!("{mark}{}{mark}", PRESETS[self.line].part)
    }

    /// The line as typed.
    fn typed(&self) -> String {
        let preset = PRESETS[self.line];
        format!("{}{}{}", preset.before, self.part(), preset.after)
    }

    fn run(&self) -> Run {
        run(&self.typed())
    }

    /// The boxes of the stage shown, laid out in rows.
    fn cells(&self, run: &Run) -> Vec<Cell> {
        if self.stage == 0 {
            return Vec::new();
        }
        let last = &run.stages[4];
        let (words, before): (Vec<(String, Role)>, Vec<String>) = if self.stage == 6 {
            (
                last.iter()
                    .filter(|w| w.role == Role::Word)
                    .map(|w| (w.plain(), w.role))
                    .collect(),
                last.iter().map(Word::shown).collect(),
            )
        } else {
            (
                run.stages[self.stage - 1]
                    .iter()
                    .map(|w| (w.shown(), w.role))
                    .collect(),
                self.stage
                    .checked_sub(2)
                    .map(|s| run.stages[s].iter().map(Word::shown).collect())
                    .unwrap_or_default(),
            )
        };
        let mut cells = Vec::new();
        let (mut x, mut row, mut index) = (4.0, 0, 0);
        for (text, role) in words {
            let flash = self.stage > 1 && !before.contains(&text);
            let text = visible(&text);
            let floor = if role == Role::Word { 28.0 } else { 52.0 };
            let width = (text.chars().count() as f64 * 7.9 + 14.0).max(floor);
            if x > 4.0 && x + width > 396.0 {
                row += 1;
                x = 4.0;
            }
            let (label, class) = match role {
                Role::Word => {
                    index += 1;
                    (
                        (index - 1).to_string(),
                        if index == 1 { "lf-c1" } else { "lf-c2" },
                    )
                }
                Role::Operator => ("operator".to_owned(), "lf-c4"),
                Role::Target => ("its file".to_owned(), "lf-c4"),
            };
            cells.push(Cell {
                text,
                label,
                class,
                x,
                row,
                width,
                flash,
            });
            x += width + 6.0;
        }
        cells
    }

    /// What the stage shown did to this line.
    fn told(&self, run: &Run) -> String {
        let quoted = |words: &[Word], mark: &[char]| {
            words
                .iter()
                .any(|w| w.any(|p| p.quote != Quote::Bare && p.text.contains(mark)))
        };
        let more = |now: usize, before: usize| counted(now - before, "more word", "more words");
        match self.stage {
            0 => "The line as you typed it. The shell has not touched it yet: press Next stage."
                .to_owned(),
            1 => {
                let now = &run.stages[0];
                let operators = now.iter().filter(|w| w.role == Role::Operator).count();
                let mut told = format!(
                    "Cut at the bare spaces: {}",
                    counted(now.len() - operators, "word", "words")
                );
                if operators > 0 {
                    told.push_str(&format!(
                        " and {}",
                        counted(operators, "operator", "operators")
                    ));
                }
                told.push('.');
                if now.iter().any(|w| w.plain().contains(' ')) {
                    told.push_str(" A space inside quotes or $(( )) does not end a word.");
                }
                told
            }
            2 => {
                let (before, now) = (&run.stages[0], &run.stages[1]);
                if now.len() > before.len() {
                    format!(
                        "The braces are written out, and no file is looked at: {}.",
                        more(now.len(), before.len())
                    )
                } else if quoted(before, &['{']) {
                    "The braces are inside quotes, so they are plain characters: nothing to do."
                        .to_owned()
                } else {
                    "No braces on this line: nothing to do.".to_owned()
                }
            }
            3 => {
                let now = &run.stages[2];
                if !run.replaced.is_empty() {
                    let list: Vec<String> = run
                        .replaced
                        .iter()
                        .map(|(from, to)| format!("{from} became {}", visible(to)))
                        .collect();
                    let double = now
                        .iter()
                        .any(|w| w.any(|p| p.origin == Origin::Grown && p.quote == Quote::Double));
                    format!(
                        "{}.{}",
                        list.join(", "),
                        if double {
                            " Double quotes do not stop this."
                        } else {
                            ""
                        }
                    )
                } else if quoted(now, &['$']) {
                    "Inside single quotes nothing is replaced: the $ is a plain character."
                        .to_owned()
                } else {
                    "No $ or ~ on this line: nothing to do.".to_owned()
                }
            }
            4 => {
                let (before, now) = (&run.stages[2], &run.stages[3]);
                let grown = |quote: Quote| {
                    before
                        .iter()
                        .any(|w| w.any(|p| p.origin == Origin::Grown && p.quote == quote))
                };
                if now.len() > before.len() {
                    format!(
                        "The value came in outside quotes, so it is cut at its spaces and newlines: {}.",
                        more(now.len(), before.len())
                    )
                } else if grown(Quote::Double) {
                    "The value came in inside double quotes: it is not cut, spaces and all."
                        .to_owned()
                } else if grown(Quote::Bare) {
                    "What stage 3 put in has no space in it: nothing to cut.".to_owned()
                } else {
                    "Stage 3 put nothing in, so there is nothing to cut. The spaces you typed were dealt with in stage 1."
                        .to_owned()
                }
            }
            5 => {
                if let Some((pattern, found)) = run.globbed.first() {
                    if *found > 0 {
                        format!(
                            "{pattern} matched {} in the directory. A name is not cut again: splitting is over.",
                            counted(*found, "name", "names")
                        )
                    } else {
                        format!("{pattern} matches no name here, so bash leaves it as typed.")
                    }
                } else if quoted(&run.stages[4], &['*', '?']) {
                    "The * is quoted: a plain character, not a pattern.".to_owned()
                } else {
                    "No bare * or ? on this line: nothing to match.".to_owned()
                }
            }
            _ => {
                let mut told = String::from("The quotes come off: they were for the shell. ");
                for (operator, file) in &run.redirects {
                    told.push_str(&format!(
                        "The shell itself opens {file} for {operator}, and neither is an argument. "
                    ));
                }
                told.push_str(&self.ending(run));
                told.push('.');
                told
            }
        }
    }

    /// "rm starts with 2 arguments".
    fn ending(&self, run: &Run) -> String {
        format!(
            "{} starts with {}",
            run.argv.first().map_or("nothing", String::as_str),
            counted(run.argv.len().saturating_sub(1), "argument", "arguments")
        )
    }
}

impl Figure for Expand {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.run();
        // What the shell knows: the directory and the variable.
        svg.text((4.0, 18.0), "lf-small lf-muted", "directory");
        let mut x = 60.0;
        for name in FILES {
            let width = name.len() as f64 * 6.7 + 12.0;
            svg.rect((x, 4.0, width, 20.0), 4.0, "lf-box");
            svg.text((x + width / 2.0, 18.0), "lf-mid lf-small lf-mono", name);
            x += width + 4.0;
        }
        svg.text((x + 8.0, 18.0), "lf-small lf-muted", "f holds");
        let value = variable("f");
        let width = value.len() as f64 * 6.7 + 12.0;
        svg.rect((396.0 - width, 4.0, width, 20.0), 4.0, "lf-box");
        svg.text(
            (396.0 - width / 2.0, 18.0),
            "lf-mid lf-small lf-mono",
            value,
        );
        // The line as typed, the part that can be quoted in colour.
        let preset = PRESETS[self.line];
        svg.text((4.0, 42.0), "lf-small lf-muted", "you type");
        svg.rect((4.0, 48.0, 392.0, 30.0), 6.0, "lf-soft");
        svg.raw(&format!(
            r#"<text x="14" y="68" class="lf-text lf-mono">{}<tspan class="lf-accent lf-bold">{}</tspan>{}</text>"#,
            esc(preset.before),
            esc(&self.part()),
            esc(preset.after)
        ));
        // The track of stages: press one to go there.
        for (i, (short, long)) in STAGES.iter().enumerate() {
            let stage = i + 1;
            let x = 4.0 + 66.0 * i as f64;
            let here = stage == self.stage;
            svg.hit(
                &format!("stage:{stage}"),
                &format!("Go to stage {stage}: {long}"),
                |s| {
                    s.rect(
                        (x, 88.0, 62.0, 24.0),
                        5.0,
                        if here { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + 31.0, 104.0),
                        if here {
                            "lf-mid lf-small lf-on-ink"
                        } else if stage < self.stage {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-muted"
                        },
                        short,
                    );
                },
            );
        }
        let title = match self.stage {
            0 => "Before stage 1".to_owned(),
            6 => format!("After stage 6: {}", self.ending(&run)),
            stage => format!("After stage {stage}: {}", STAGES[stage - 1].1),
        };
        svg.text((4.0, 132.0), "lf-bold", &title);
        for cell in self.cells(&run) {
            let y = 140.0 + 46.0 * cell.row as f64;
            svg.text((cell.x + 2.0, y + 10.0), "lf-small lf-muted", &cell.label);
            svg.rect(
                (cell.x, y + 14.0, cell.width, 28.0),
                5.0,
                &if cell.flash {
                    format!("{} lf-flash", cell.class)
                } else {
                    cell.class.to_owned()
                },
            );
            svg.text(
                (cell.x + cell.width / 2.0, y + 33.0),
                "lf-mid lf-mono",
                &cell.text,
            );
        }
        note(&mut svg, 248.0, &self.told(&run));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels: Vec<&str> = PRESETS.iter().map(|p| p.label).collect();
        vec![
            pick("line", "Line", &labels, self.line),
            pick(
                "quote",
                "Quotes round the coloured part",
                &["none", "\"double\"", "'single'"],
                self.quoting,
            ),
            button("next", "Next stage", self.stage < 6),
            button("back", "Back to the typed line", self.stage > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(line) = action.picked("line") {
            self.line = line.min(PRESETS.len() - 1);
            self.stage = 0;
        }
        if let Some(quoting) = action.picked("quote") {
            self.quoting = quoting.min(QUOTINGS.len() - 1);
        }
        match action.pressed() {
            Some("next") => self.stage = (self.stage + 1).min(6),
            Some("back") => self.stage = 0,
            _ => {}
        }
        if let Some(stage) = action.hit("stage:").and_then(|s| s.parse::<usize>().ok())
            && (1..=6).contains(&stage)
        {
            self.stage = stage;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        let typed = self.typed();
        let listed = |words: Vec<String>| {
            words
                .iter()
                .map(|w| format!("[{}]", visible(w)))
                .collect::<Vec<_>>()
                .join(" ")
        };
        match self.stage {
            0 => format!("The line {typed} as typed, before any of the shell's 6 stages."),
            6 => format!(
                "The line {typed} after all 6 stages: {}: {}.",
                self.ending(&run),
                listed(run.argv.clone())
            ),
            stage => {
                let words = &run.stages[stage - 1];
                format!(
                    "The line {typed} after stage {stage} of 6, {}: {}: {}.",
                    STAGES[stage - 1].1,
                    counted(words.len(), "word", "words"),
                    listed(words.iter().map(Word::shown).collect())
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "line" => want == PRESETS[self.line].key,
            "quote" => want == QUOTINGS[self.quoting].0,
            "stage" => want.parse() == Ok(self.stage),
            "args" => want.parse() == Ok(run.argv.len().saturating_sub(1)),
            _ => key
                .strip_prefix("arg")
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|n| run.argv.get(n))
                .is_some_and(|arg| arg == want),
        })
    }
}

// One process's file descriptors.

/// What a file descriptor can point to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Terminal,
    File,
    Null,
    Input,
    Pipe,
}

impl Open {
    /// Its name in a goal.
    fn key(self) -> &'static str {
        match self {
            Self::Terminal => "tty",
            Self::File => "file",
            Self::Null => "null",
            Self::Input => "in",
            Self::Pipe => "pipe",
        }
    }

    /// Its name in a sentence.
    fn name(self) -> &'static str {
        match self {
            Self::Terminal => "the terminal",
            Self::File => "out.txt",
            Self::Null => "/dev/null",
            Self::Input => "in.txt",
            Self::Pipe => "the pipe to less",
        }
    }

    /// Its name on its box, and what it is.
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Terminal => ("terminal", "/dev/pts/0"),
            Self::File => ("out.txt", "a file"),
            Self::Null => ("/dev/null", "discards"),
            Self::Input => ("in.txt", "a file"),
            Self::Pipe => ("pipe", "to less"),
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Terminal => "lf-c1",
            Self::File => "lf-c2",
            Self::Null => "lf-c6",
            Self::Input => "lf-c4",
            Self::Pipe => "lf-c5",
        }
    }
}

/// A redirection the figure offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redirect {
    Out,
    ErrToOut,
    OutToErr,
    ErrToNull,
    In,
}

impl Redirect {
    const ALL: [Self; 5] = [
        Self::Out,
        Self::ErrToOut,
        Self::OutToErr,
        Self::ErrToNull,
        Self::In,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Out => "out",
            Self::ErrToOut => "2to1",
            Self::OutToErr => "1to2",
            Self::ErrToNull => "null",
            Self::In => "in",
        }
    }

    /// As it is typed.
    fn text(self) -> &'static str {
        match self {
            Self::Out => "> out.txt",
            Self::ErrToOut => "2>&1",
            Self::OutToErr => ">&2",
            Self::ErrToNull => "2> /dev/null",
            Self::In => "< in.txt",
        }
    }

    /// What it does to the table: only ever one entry, and a copy takes
    /// what the other entry holds now.
    fn apply(self, table: &mut [Open; 3]) {
        match self {
            Self::Out => table[1] = Open::File,
            Self::ErrToOut => table[2] = table[1],
            Self::OutToErr => table[1] = table[2],
            Self::ErrToNull => table[2] = Open::Null,
            Self::In => table[0] = Open::Input,
        }
    }

    /// The descriptor it changes.
    fn changes(self) -> usize {
        match self {
            Self::Out | Self::OutToErr => 1,
            Self::ErrToOut | Self::ErrToNull => 2,
            Self::In => 0,
        }
    }
}

/// The longest command line the figure takes before `| less`, in
/// characters: what its box holds.
const LINE_ROOM: usize = 38;

/// One process's file descriptors 0, 1 and 2, and the redirections
/// applied to them in the order they were pressed.
#[derive(Clone, Debug)]
pub struct Fds {
    /// The command is the left side of `cmd | less`.
    piped: bool,
    applied: Vec<Redirect>,
}

impl Fds {
    /// `start` set to `wrong` begins with `2>&1 > out.txt`; `pipe` runs
    /// the command as `cmd | less`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            piped: spec.flag("pipe"),
            applied: if spec.text("start", "") == "wrong" {
                vec![Redirect::ErrToOut, Redirect::Out]
            } else {
                Vec::new()
            },
        }
    }

    /// The table after the first `count` redirections.
    fn table_after(&self, count: usize) -> [Open; 3] {
        let mut table = [
            Open::Terminal,
            if self.piped {
                Open::Pipe
            } else {
                Open::Terminal
            },
            Open::Terminal,
        ];
        for redirect in self.applied.iter().take(count) {
            redirect.apply(&mut table);
        }
        table
    }

    fn table(&self) -> [Open; 3] {
        self.table_after(self.applied.len())
    }

    /// Whether the line has room for one more `redirect`.
    fn room(&self, redirect: Redirect) -> bool {
        let taken: usize = self.applied.iter().map(|r| r.text().len() + 1).sum();
        "cmd".len() + taken + 1 + redirect.text().len() <= LINE_ROOM
    }

    /// The command line so far.
    fn line(&self) -> String {
        let mut line = String::from("cmd");
        for redirect in &self.applied {
            line.push(' ');
            line.push_str(redirect.text());
        }
        if self.piped {
            line.push_str(" | less");
        }
        line
    }

    /// What the last redirection did.
    fn told(&self) -> String {
        let Some(last) = self.applied.last().copied() else {
            return if self.piped {
                "The shell pointed 1 at the pipe before anything else. Press a redirection to apply it."
                    .to_owned()
            } else {
                "No redirection yet: all three point to the terminal the shell runs on. Press one to apply it."
                    .to_owned()
            };
        };
        let before = self.table_after(self.applied.len() - 1);
        let now = self.table();
        match last {
            Redirect::Out => {
                // The last thing done to 2 was to copy 1 into it.
                let copied = self.applied[..self.applied.len() - 1]
                    .iter()
                    .rev()
                    .find(|r| r.changes() == 2)
                    == Some(&Redirect::ErrToOut);
                if copied && now[2] != Open::File {
                    format!(
                        "> out.txt points 1 at the file. 2 stays on {}: 2>&1 copied where 1 pointed then, and did not tie 2 to 1.",
                        now[2].name()
                    )
                } else {
                    "> out.txt opens the file, emptied, and points 1 at it. Nothing else moves."
                        .to_owned()
                }
            }
            Redirect::ErrToOut => format!(
                "2>&1 is dup2(1, 2): 2 now points where 1 points at this moment, {}.",
                before[1].name()
            ),
            Redirect::OutToErr => format!(
                ">&2 is dup2(2, 1): 1 now points where 2 points at this moment, {}.",
                before[2].name()
            ),
            Redirect::ErrToNull => {
                "2> /dev/null points 2 at a device that throws away whatever is written to it."
                    .to_owned()
            }
            Redirect::In => "< in.txt opens the file for reading and points 0 at it.".to_owned(),
        }
    }
}

impl Figure for Fds {
    fn size(&self) -> (u32, u32) {
        (400, 338)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let table = self.table();
        svg.rect((4.0, 4.0, 392.0, 30.0), 6.0, "lf-soft");
        svg.text((14.0, 24.0), "lf-mono", &format!("$ {}", self.line()));
        // The things a descriptor can point to, on the right.
        let mut targets = vec![Open::Terminal, Open::File, Open::Null, Open::Input];
        if self.piped {
            targets.push(Open::Pipe);
        }
        let pitch = 176.0 / targets.len() as f64;
        let target_y = |open: Open| {
            let at = targets.iter().position(|t| *t == open).unwrap_or(0);
            58.0 + pitch * at as f64
        };
        svg.text((4.0, 50.0), "lf-small lf-muted", "file descriptors of cmd");
        svg.text((312.0, 50.0), "lf-mid lf-small lf-muted", "what is open");
        for open in &targets {
            let y = target_y(*open);
            let used = table.contains(open);
            let (name, what) = open.label();
            svg.rect(
                (228.0, y, 168.0, pitch - 6.0),
                6.0,
                if used { open.class() } else { "lf-box" },
            );
            let middle = y + (pitch - 6.0) / 2.0;
            svg.text(
                (238.0, middle + 4.5),
                if used { "lf-mono" } else { "lf-mono lf-muted" },
                name,
            );
            svg.text((388.0, middle + 4.0), "lf-end lf-small lf-muted", what);
        }
        // The table, on the left, each entry with its arrow.
        let changed = self.applied.last().map(|r| r.changes());
        for (fd, (name, does)) in [
            ("stdin", "reads"),
            ("stdout", "writes"),
            ("stderr", "writes"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 64.0 + 58.0 * fd as f64;
            svg.rect((4.0, y, 124.0, 44.0), 6.0, table[fd].class());
            svg.text((24.0, y + 30.0), "lf-mid lf-digit", &fd.to_string());
            svg.text((44.0, y + 19.0), "lf-bold", name);
            svg.text((44.0, y + 35.0), "lf-small lf-muted", does);
            let to = target_y(table[fd]) + (pitch - 6.0) / 2.0;
            svg.arrow(
                (128.0, y + 22.0),
                (226.0, to),
                if changed == Some(fd) {
                    "lf-accent-line"
                } else {
                    "lf-line"
                },
            );
        }
        note(&mut svg, 250.0, &self.told());
        // The redirections to press.
        for (i, redirect) in Redirect::ALL.into_iter().enumerate() {
            let at = if i < 3 {
                (4.0 + 132.0 * i as f64, 274.0, 128.0, 28.0)
            } else {
                (4.0 + 198.0 * (i - 3) as f64, 306.0, 194.0, 28.0)
            };
            let say = if self.room(redirect) {
                format!("Add the redirection {}", redirect.text())
            } else {
                format!("{}: the line is full, undo one first", redirect.text())
            };
            chip(
                &mut svg,
                &format!("add:{}", redirect.key()),
                &say,
                redirect.text(),
                at,
                true,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("undo", "Undo the last", !self.applied.is_empty()),
            button("clear", "Start again", !self.applied.is_empty()),
            pick(
                "as",
                "Run it as",
                &["cmd", "cmd | less"],
                usize::from(self.piped),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("add:")
            && let Some(redirect) = Redirect::ALL.into_iter().find(|r| r.key() == key)
            && self.room(redirect)
        {
            self.applied.push(redirect);
        }
        match action.pressed() {
            Some("undo") => {
                self.applied.pop();
            }
            Some("clear") => self.applied.clear(),
            _ => {}
        }
        if let Some(piped) = action.picked("as") {
            self.piped = piped == 1;
        }
    }

    fn readout(&self) -> String {
        let table = self.table();
        format!(
            "After {}: descriptor 0 reads from {}, 1 writes to {} and 2 writes to {}.",
            self.line(),
            table[0].name(),
            table[1].name(),
            table[2].name()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let table = self.table();
        all_wanted(goal, |key, want| match key {
            "0" => want == table[0].key(),
            "1" => want == table[1].key(),
            "2" => want == table[2].key(),
            "count" => want.parse() == Ok(self.applied.len()),
            "pipe" => (want == "1") == self.piped,
            _ => false,
        })
    }
}

// A pipe between a writer and a reader.

/// What a pipe holds on Linux by default, in KiB: 16 pages of 4 KiB.
const PIPE_KIB: u32 = 64;

/// The simulation's steps in a second. At 128, a rate of 128 KiB/s moves
/// one whole KiB a step.
const STEPS_A_SECOND: u32 = 128;

/// The fastest either side can go, in KiB a step: 2 MiB/s.
const TOP_RATE: u32 = 16;

/// The signal a writer gets when its pipe has no reader, and the status
/// the shell reports for a process a signal killed.
const SIGPIPE: u32 = 13;
const KILLED_BASE: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writer {
    Running,
    /// Asleep in `write`: the pipe is full.
    Blocked,
    /// Killed by SIGPIPE: it wrote with no reader left.
    Killed,
    /// It wrote everything and closed its end.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reader {
    Reading,
    /// Asleep in `read`: the pipe is empty.
    Waiting,
    /// It left before the input was over.
    Exited,
    /// It read the end of the input and finished.
    Finished,
}

impl Reader {
    fn alive(self) -> bool {
        matches!(self, Self::Reading | Self::Waiting)
    }
}

/// A writer, a bounded pipe and a reader, stepped in time.
#[derive(Clone, Debug)]
pub struct Pipe {
    /// How much the writer has to send, in KiB.
    total: u32,
    /// What each side moves in a step when nothing holds it, in KiB.
    write_rate: u32,
    read_rate: u32,
    written: u32,
    taken: u32,
    buffered: u32,
    /// What was in the pipe when its reader left, and can never be read.
    lost: u32,
    steps: u32,
    writer: Writer,
    reader: Reader,
    /// What the last step wrote and read.
    moved: (u32, u32),
    /// The step after which the writer first found the pipe full.
    full_at: Option<u32>,
    playing: bool,
}

impl Pipe {
    /// `writer` and `reader` are speeds in KiB/s (0 to 2048, in steps of
    /// 128), `total` what the writer has to send in KiB.
    pub fn new(spec: &FigureSpec) -> Self {
        let rate = |name: &str, default: i64| {
            u32::try_from(
                spec.whole(name, default)
                    .clamp(0, i64::from(TOP_RATE) * 128)
                    / 128,
            )
            .unwrap_or(0)
        };
        let mut me = Self {
            total: u32::try_from(spec.whole("total", 256).clamp(1, 4096)).unwrap_or(256),
            write_rate: rate("writer", 1024),
            read_rate: rate("reader", 512),
            written: 0,
            taken: 0,
            buffered: 0,
            lost: 0,
            steps: 0,
            writer: Writer::Running,
            reader: Reader::Reading,
            moved: (0, 0),
            full_at: None,
            playing: false,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.written = 0;
        self.taken = 0;
        self.buffered = 0;
        self.lost = 0;
        self.steps = 0;
        self.writer = Writer::Running;
        self.reader = Reader::Reading;
        self.moved = (0, 0);
        self.full_at = None;
        self.playing = false;
    }

    /// Nothing more can happen to this run.
    fn ended(&self) -> bool {
        self.writer == Writer::Killed || (self.writer == Writer::Done && !self.reader.alive())
    }

    /// One step of time: the reader takes what is there, then the writer
    /// adds what fits. Says whether anything changed; when nothing did,
    /// no time is counted.
    fn step(&mut self) -> bool {
        let before = (
            self.written,
            self.taken,
            self.buffered,
            self.writer,
            self.reader,
        );
        let (mut wrote, mut got) = (0, 0);
        if self.reader.alive() && self.read_rate > 0 {
            got = self.read_rate.min(self.buffered);
            self.buffered -= got;
            self.taken += got;
            self.reader = if self.buffered == 0 && self.writer == Writer::Done {
                // An empty pipe with no writer: read returns nothing.
                Reader::Finished
            } else if got < self.read_rate {
                Reader::Waiting
            } else {
                Reader::Reading
            };
        }
        if matches!(self.writer, Writer::Running | Writer::Blocked) {
            if self.write_rate == 0 {
                self.writer = Writer::Running;
            } else if !self.reader.alive() {
                // A write with no reader: the kernel sends SIGPIPE.
                self.writer = Writer::Killed;
            } else {
                wrote = self
                    .write_rate
                    .min(self.total - self.written)
                    .min(PIPE_KIB - self.buffered);
                self.written += wrote;
                self.buffered += wrote;
                self.writer = if self.written == self.total {
                    Writer::Done
                } else if self.buffered == PIPE_KIB {
                    Writer::Blocked
                } else {
                    Writer::Running
                };
            }
        }
        let after = (
            self.written,
            self.taken,
            self.buffered,
            self.writer,
            self.reader,
        );
        if after == before {
            return false;
        }
        self.steps += 1;
        self.moved = (wrote, got);
        if self.writer == Writer::Blocked && self.full_at.is_none() {
            self.full_at = Some(self.steps);
        }
        true
    }

    /// The reader leaves: what the pipe holds is lost with it.
    fn reader_exits(&mut self) {
        if self.reader.alive() {
            self.reader = Reader::Exited;
            self.lost = self.buffered;
            self.buffered = 0;
            self.moved = (0, 0);
        }
    }

    fn told(&self) -> String {
        let kib = |n: u32| format!("{n} KiB");
        match (self.writer, self.reader) {
            (Writer::Killed, _) => format!(
                "The write had no reader: the kernel sent SIGPIPE and the writer was killed, status {} + {} = {}. {} in the pipe were thrown away.",
                KILLED_BASE,
                SIGPIPE,
                KILLED_BASE + SIGPIPE,
                kib(self.lost)
            ),
            (Writer::Done, Reader::Finished) => format!(
                "The writer closed its end. The reader drained the pipe, read the end of the input and finished: all {} arrived, after {} ms.",
                kib(self.taken),
                millis(self.steps)
            ),
            (Writer::Done, Reader::Exited) => format!(
                "The writer had finished before the reader left, so no signal was sent. {} in the pipe were never read.",
                kib(self.lost)
            ),
            (_, Reader::Exited) => format!(
                "The reader has exited, and {} in the pipe can never be read. The writer does not know yet: it finds out at its next write.",
                kib(self.lost)
            ),
            (Writer::Done, _) => format!(
                "The writer has sent everything and closed its end. The reader has {} left to drain before it reads the end of the input.",
                kib(self.buffered)
            ),
            (Writer::Blocked, _) if self.read_rate == 0 => format!(
                "The pipe is full and the reader takes nothing: the writer is asleep inside write(), {} ms after it started. Nothing moves until the reader reads.",
                millis(self.full_at.unwrap_or(self.steps))
            ),
            (Writer::Blocked, _) => format!(
                "The pipe is full: the writer sleeps inside write() until the reader makes room, so it is held to the reader's {}.",
                rate_text(self.read_rate)
            ),
            _ if self.steps == 0 => {
                "Nothing has moved yet. Play, or press Step to move 1/128 of a second.".to_owned()
            }
            _ if self.write_rate == 0 && self.read_rate == 0 => {
                "Neither side is moving. Raise a speed.".to_owned()
            }
            _ if self.write_rate == 0 => {
                "The writer writes nothing, so the reader sleeps inside read() until something arrives."
                    .to_owned()
            }
            _ if self.write_rate > self.read_rate => format!(
                "The writer is faster by {}, so the pipe is filling.",
                rate_text(self.write_rate - self.read_rate)
            ),
            (_, Reader::Waiting) => format!(
                "The reader is the faster one: it empties the pipe and sleeps inside read() until more arrives. Both move at the writer's {}.",
                rate_text(self.write_rate)
            ),
            _ => "What goes in comes out at once: neither side has to wait.".to_owned(),
        }
    }

    fn writer_says(&self) -> (&'static str, &'static str, &'static str) {
        match self.writer {
            Writer::Running if self.write_rate == 0 => ("not writing", "", "lf-muted"),
            Writer::Running => ("writing", "", "lf-good"),
            Writer::Blocked => ("asleep in write()", "the pipe is full", "lf-warn"),
            Writer::Killed => ("killed by SIGPIPE", "status 141", "lf-bad"),
            Writer::Done => ("finished", "its end is closed", "lf-muted"),
        }
    }

    fn reader_says(&self) -> (&'static str, &'static str, &'static str) {
        match self.reader {
            Reader::Reading | Reader::Waiting if self.read_rate == 0 => {
                ("not reading", "stalled", "lf-warn")
            }
            Reader::Reading => ("reading", "", "lf-good"),
            Reader::Waiting => ("asleep in read()", "the pipe is empty", "lf-warn"),
            Reader::Exited => ("exited early", "its end is closed", "lf-bad"),
            Reader::Finished => ("read end of input", "and finished", "lf-muted"),
        }
    }
}

/// A count of steps as milliseconds ("62.5").
fn millis(steps: u32) -> String {
    tidy(f64::from(steps) * 1000.0 / f64::from(STEPS_A_SECOND))
}

/// A rate in KiB a step, as people say it ("1 MiB/s", "512 KiB/s").
fn rate_text(rate: u32) -> String {
    let kib = rate * STEPS_A_SECOND;
    if kib == 0 {
        "0, stalled".to_owned()
    } else if kib.is_multiple_of(1024) {
        format!("{} MiB/s", kib / 1024)
    } else {
        format!("{} KiB/s", grouped(u128::from(kib)))
    }
}

/// A slider's value in KiB/s as a rate in KiB a step.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rate_of(value: f64) -> u32 {
    if value.is_nan() {
        return 0;
    }
    ((value / 128.0).round().clamp(0.0, f64::from(TOP_RATE))) as u32
}

impl Figure for Pipe {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} KiB to send through a pipe of {PIPE_KIB} KiB",
                self.total
            ),
        );
        let side =
            |svg: &mut Svg, x: f64, name: &str, fd: &str, says: (&str, &str, &str), class: &str| {
                svg.rect((x, 26.0, 118.0, 82.0), 8.0, class);
                svg.text((x + 59.0, 46.0), "lf-mid lf-bold", name);
                svg.text((x + 59.0, 61.0), "lf-mid lf-small lf-muted", fd);
                svg.text(
                    (x + 59.0, 82.0),
                    &format!("lf-mid lf-small lf-bold {}", says.2),
                    says.0,
                );
                svg.text((x + 59.0, 97.0), "lf-mid lf-small", says.1);
            };
        side(
            &mut svg,
            4.0,
            "writer",
            "its descriptor 1",
            self.writer_says(),
            if self.writer == Writer::Killed {
                "lf-fill-bad"
            } else {
                "lf-c1"
            },
        );
        side(
            &mut svg,
            278.0,
            "reader",
            "its descriptor 0",
            self.reader_says(),
            if self.reader == Reader::Exited {
                "lf-fill-bad"
            } else {
                "lf-c5"
            },
        );
        // The pipe: a bar that fills.
        svg.text(
            (200.0, 38.0),
            "lf-mid lf-small lf-muted",
            "pipe: a kernel buffer",
        );
        svg.rect((146.0, 44.0, 108.0, 46.0), 6.0, "lf-box");
        let held = if self.lost > 0 {
            self.lost
        } else {
            self.buffered
        };
        if held > 0 {
            svg.rect(
                (
                    146.0,
                    44.0,
                    108.0 * f64::from(held) / f64::from(PIPE_KIB),
                    46.0,
                ),
                6.0,
                if self.lost > 0 {
                    "lf-fill-bad"
                } else if held == PIPE_KIB {
                    "lf-fill-warn"
                } else {
                    "lf-c2"
                },
            );
        }
        svg.text(
            (200.0, 73.0),
            "lf-mid lf-big",
            &format!("{} KiB", self.buffered),
        );
        svg.text(
            (200.0, 104.0),
            "lf-mid lf-small",
            &if self.lost > 0 {
                format!("{} KiB thrown away", self.lost)
            } else if self.buffered == PIPE_KIB {
                format!("full: {PIPE_KIB} of {PIPE_KIB} KiB")
            } else {
                format!("of {PIPE_KIB} KiB")
            },
        );
        let flow = |moved: u32| {
            if moved > 0 {
                "lf-live"
            } else {
                "lf-line lf-dash"
            }
        };
        svg.arrow(
            (122.0, 67.0),
            (146.0, 67.0),
            if self.writer == Writer::Killed {
                "lf-bad-line"
            } else {
                flow(self.moved.0)
            },
        );
        svg.arrow((254.0, 67.0), (278.0, 67.0), flow(self.moved.1));
        svg.text(
            (4.0, 124.0),
            "lf-small",
            &format!("wrote {} of {} KiB", self.written, self.total),
        );
        svg.text(
            (396.0, 124.0),
            "lf-end lf-small",
            &format!("read {} KiB", self.taken),
        );
        svg.text(
            (200.0, 150.0),
            "lf-mid lf-big",
            &format!("after {} ms", millis(self.steps)),
        );
        note(&mut svg, 174.0, &self.told());
        chip(
            &mut svg,
            "step",
            "Step 1/128 of a second",
            "Step 1/128 s",
            (136.0, 228.0, 128.0, 30.0),
            false,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let top = f64::from(TOP_RATE * STEPS_A_SECOND);
        vec![
            slider(
                "writer",
                "Writer's speed",
                (0.0, top, 128.0),
                f64::from(self.write_rate * STEPS_A_SECOND),
                rate_text(self.write_rate),
            ),
            slider(
                "reader",
                "Reader's speed",
                (0.0, top, 128.0),
                f64::from(self.read_rate * STEPS_A_SECOND),
                rate_text(self.read_rate),
            ),
            button("exit", "Reader exits", self.reader.alive()),
            button(
                "play",
                if self.ended() {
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
        if let Some(value) = action.set("writer") {
            self.write_rate = rate_of(value);
        }
        if let Some(value) = action.set("reader") {
            self.read_rate = rate_of(value);
        }
        if action.hit("step") == Some("") {
            self.playing = false;
            self.step();
        }
        match action.pressed() {
            Some("exit") => self.reader_exits(),
            Some("play") if self.ended() => self.reset(),
            Some("play") => self.playing = !self.playing,
            _ => {}
        }
        if *action == Action::Tick && self.playing {
            // It stops by itself when nothing can move any more.
            self.playing = self.step() && !self.ended();
        }
    }

    fn readout(&self) -> String {
        format!(
            "After {} ms the writer has written {} of {} KiB and the reader has read {}; the pipe holds {} of {PIPE_KIB} KiB{}. The writer, at {}, is {}; the reader, at {}, is {}.",
            millis(self.steps),
            self.written,
            self.total,
            self.taken,
            self.buffered,
            if self.lost > 0 {
                format!(" and {} KiB were thrown away", self.lost)
            } else {
                String::new()
            },
            rate_text(self.write_rate),
            self.writer_says().0,
            rate_text(self.read_rate),
            self.reader_says().0
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "writer" => {
                want == match self.writer {
                    Writer::Running => "running",
                    Writer::Blocked => "blocked",
                    Writer::Killed => "sigpipe",
                    Writer::Done => "done",
                }
            }
            "reader" => {
                want == match self.reader {
                    Reader::Reading => "reading",
                    Reader::Waiting => "waiting",
                    Reader::Exited => "exited",
                    Reader::Finished => "finished",
                }
            }
            "buffered" => want.parse() == Ok(self.buffered),
            "lost" => want.parse() == Ok(self.lost),
            "written" => want.parse() == Ok(self.written),
            "read" => want.parse() == Ok(self.taken),
            "steps" => want.parse() == Ok(self.steps),
            "ended" => (want == "1") == self.ended(),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        self.playing.then_some(160)
    }
}

// The shell's job control.

/// The process groups of the figure, and the job's command line.
const SHELL_GROUP: u32 = 3001;
const JOB_GROUP: u32 = 4242;
const JOB_LINE: &str = "python train.py > out.log 2>&1";

/// Where the one job of the figure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    /// No job is running.
    None,
    Foreground,
    Stopped,
    Background,
    /// Running, and off the shell's table.
    Disowned,
    /// Off the shell's table while still stopped.
    DisownedStopped,
}

impl Job {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Foreground => "foreground",
            Self::Stopped => "stopped",
            Self::Background => "background",
            Self::Disowned => "disowned",
            Self::DisownedStopped => "disowned-stopped",
        }
    }

    /// The shell still has it in its table.
    fn listed(self) -> bool {
        matches!(self, Self::Foreground | Self::Stopped | Self::Background)
    }
}

/// What can be pressed: a way to start the job, a key, or a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Run,
    RunBackground,
    RunNohup,
    CtrlC,
    CtrlZ,
    Close,
    Fg,
    Bg,
    Kill,
    Disown,
}

impl Press {
    const ALL: [Self; 10] = [
        Self::Run,
        Self::RunBackground,
        Self::RunNohup,
        Self::CtrlC,
        Self::CtrlZ,
        Self::Close,
        Self::Fg,
        Self::Bg,
        Self::Kill,
        Self::Disown,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::RunBackground => "runbg",
            Self::RunNohup => "nohup",
            Self::CtrlC => "ctrlc",
            Self::CtrlZ => "ctrlz",
            Self::Close => "close",
            Self::Fg => "fg",
            Self::Bg => "bg",
            Self::Kill => "kill",
            Self::Disown => "disown",
        }
    }

    /// What is written on it.
    fn label(self) -> &'static str {
        match self {
            Self::Run => "start it",
            Self::RunBackground => "start it with &",
            Self::RunNohup => "nohup … &",
            Self::CtrlC => "Ctrl-C",
            Self::CtrlZ => "Ctrl-Z",
            Self::Close => "close terminal",
            Self::Fg => "fg",
            Self::Bg => "bg",
            Self::Kill => "kill %1",
            Self::Disown => "disown",
        }
    }

    /// It is typed at the prompt, so only the shell can act on it.
    fn typed(self) -> bool {
        !matches!(self, Self::CtrlC | Self::CtrlZ | Self::Close)
    }

    /// The command as bash names it in an error.
    fn command(self) -> &'static str {
        match self {
            Self::Fg => "fg: current",
            Self::Bg => "bg: current",
            Self::Disown => "disown: current",
            _ => "kill: %1",
        }
    }
}

/// What the last press did, for the note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Idle,
    Running,
    Started,
    StartedBackground,
    StartedNohup,
    Interrupted,
    Suspended,
    /// A key that went to the shell itself.
    ToShell(Press),
    Foregrounded {
        woken: bool,
    },
    Continued,
    AlreadyBackground,
    Killed {
        woken: bool,
    },
    Disowned,
    DisownedStopped,
    NoSuchJob(Press),
    NotReading(Press),
    OneJob,
    Closed {
        was: Job,
        alive: bool,
    },
    Gone,
}

/// Whether a job in the state `job` is alive after its terminal has
/// gone. Checked on bash 5.3 by logging the signals a job received:
///
/// - in the foreground: SIGHUP from the kernel and again from bash;
/// - in the background: SIGHUP from bash;
/// - stopped: SIGHUP from bash, then SIGTERM and SIGCONT as bash exits,
///   so that `nohup` does not save it;
/// - disowned: nothing at all;
/// - disowned while stopped: SIGHUP and SIGCONT from the kernel, because
///   its group is orphaned with a stopped process in it.
fn survives(job: Job, nohup: bool) -> bool {
    match job {
        Job::None | Job::Stopped => false,
        Job::Foreground | Job::Background | Job::DisownedStopped => nohup,
        Job::Disowned => true,
    }
}

/// The shell, one job and the terminal: who owns the terminal, and what
/// each key and command does to the job.
#[derive(Clone, Debug)]
pub struct Jobs {
    /// Where the job is when the figure starts, and starts again.
    start: Job,
    job: Job,
    /// The job was started under `nohup`: it ignores SIGHUP.
    nohup: bool,
    /// The terminal is still there.
    open: bool,
    /// How many times a job was started by a press.
    starts: u32,
    said: Said,
}

impl Jobs {
    /// `start` is `fg`, `bg` or `stopped` to begin with the job already
    /// there.
    pub fn new(spec: &FigureSpec) -> Self {
        let job = match spec.text("start", "") {
            "fg" => Job::Foreground,
            "bg" => Job::Background,
            "stopped" => Job::Stopped,
            _ => Job::None,
        };
        Self::starting(job)
    }

    /// The figure as it starts, with the job in the state `job`.
    fn starting(job: Job) -> Self {
        Self {
            start: job,
            job,
            nohup: false,
            open: true,
            starts: 0,
            said: if job == Job::None {
                Said::Idle
            } else {
                Said::Running
            },
        }
    }

    /// The terminal's foreground process group is the job's.
    fn job_owns(&self) -> bool {
        self.open && self.job == Job::Foreground
    }

    fn press(&mut self, press: Press) {
        if !self.open {
            self.said = Said::Gone;
            return;
        }
        if press == Press::Close {
            let alive = survives(self.job, self.nohup);
            self.said = Said::Closed {
                was: self.job,
                alive,
            };
            self.job = if alive { Job::Disowned } else { Job::None };
            self.open = false;
            return;
        }
        if press.typed() && self.job == Job::Foreground {
            self.said = Said::NotReading(press);
            return;
        }
        let (job, said) = match (press, self.job) {
            (Press::Run, Job::None) => (Job::Foreground, Said::Started),
            (Press::RunBackground, Job::None) => (Job::Background, Said::StartedBackground),
            (Press::RunNohup, Job::None) => (Job::Background, Said::StartedNohup),
            (Press::Run | Press::RunBackground | Press::RunNohup, job) => (job, Said::OneJob),
            (Press::CtrlC, Job::Foreground) => (Job::None, Said::Interrupted),
            (Press::CtrlZ, Job::Foreground) => (Job::Stopped, Said::Suspended),
            (Press::CtrlC | Press::CtrlZ, job) => (job, Said::ToShell(press)),
            (Press::Fg, Job::Stopped) => (Job::Foreground, Said::Foregrounded { woken: true }),
            (Press::Fg, Job::Background) => (Job::Foreground, Said::Foregrounded { woken: false }),
            (Press::Bg, Job::Stopped) => (Job::Background, Said::Continued),
            (Press::Bg, Job::Background) => (Job::Background, Said::AlreadyBackground),
            (Press::Kill, Job::Stopped) => (Job::None, Said::Killed { woken: true }),
            (Press::Kill, Job::Background) => (Job::None, Said::Killed { woken: false }),
            (Press::Disown, Job::Background) => (Job::Disowned, Said::Disowned),
            (Press::Disown, Job::Stopped) => (Job::DisownedStopped, Said::DisownedStopped),
            (_, job) => (job, Said::NoSuchJob(press)),
        };
        if job != self.job && self.job == Job::None {
            self.starts += 1;
            self.nohup = press == Press::RunNohup;
        }
        self.job = job;
        self.said = said;
    }

    /// The job's line in the shell's table, as `jobs` prints it.
    fn table(&self) -> Option<String> {
        if !self.open {
            return None;
        }
        let nohup = if self.nohup { "nohup " } else { "" };
        match self.job {
            Job::Foreground => Some(format!("[1]+ Running {nohup}{JOB_LINE}")),
            Job::Background => Some(format!("[1]+ Running {nohup}{JOB_LINE} &")),
            Job::Stopped => Some(format!("[1]+ Stopped {nohup}{JOB_LINE}")),
            _ => None,
        }
    }

    fn job_state(&self) -> (&'static str, &'static str) {
        match (self.job, self.open) {
            (Job::None, _) => ("no job", "lf-muted"),
            (Job::Foreground, _) => ("running, in the foreground", "lf-good"),
            (Job::Stopped, _) => ("stopped: frozen in memory", "lf-warn"),
            (Job::Background, _) => ("running, in the background", "lf-good"),
            (Job::Disowned, true) => ("running, off bash's table", "lf-good"),
            (Job::Disowned, false) => ("still running, no terminal", "lf-good"),
            (Job::DisownedStopped, _) => ("stopped, off bash's table", "lf-warn"),
        }
    }

    fn shell_state(&self) -> &'static str {
        if !self.open {
            "gone: it got SIGHUP"
        } else if self.job == Job::Foreground {
            "waiting for the job"
        } else {
            "reading what you type"
        }
    }

    fn told(&self) -> String {
        let nohup = if self.nohup {
            " It ignores SIGHUP, as nohup arranged."
        } else {
            ""
        };
        match self.said {
            Said::Idle => {
                "Nothing is running: the shell's own group owns the terminal, and bash reads what you type. Start the job."
                    .to_owned()
            }
            Said::Running => format!(
                "The job is running in group {JOB_GROUP}. Press a key or a command and watch who owns the terminal."
            ),
            Said::Started => format!(
                "bash started the job in a group of its own, {JOB_GROUP}, made that the terminal's foreground group, and now waits. Your keys reach the job, not bash."
            ),
            Said::StartedBackground => format!(
                "bash printed [1] {JOB_GROUP} and kept the terminal: the job runs in group {JOB_GROUP} while you type."
            ),
            Said::StartedNohup => format!(
                "As with &, but nohup set SIGHUP to ignored before it started python. bash printed [1] {JOB_GROUP} and kept the terminal."
            ),
            Said::Interrupted => format!(
                "The terminal turned Ctrl-C into SIGINT for its foreground group, {JOB_GROUP}. The job died of it, and bash set $? to 130, which is 128 + 2."
            ),
            Said::Suspended => format!(
                "The terminal turned Ctrl-Z into SIGTSTP for group {JOB_GROUP}. The job is frozen, bash took the terminal back, and $? is 148, which is 128 + 20."
            ),
            Said::ToShell(press) => {
                let other = if self.job == Job::None {
                    ""
                } else {
                    " The job is in another group and never sees it."
                };
                format!(
                    "{} goes to the foreground group, and that is the shell's own, {SHELL_GROUP}. bash at its prompt does not die of it.{other}",
                    press.label()
                )
            }
            Said::Foregrounded { woken } => format!(
                "fg made group {JOB_GROUP} the terminal's foreground group{}. bash waits again, and your keys reach the job.",
                if woken {
                    " and woke it with SIGCONT"
                } else {
                    ""
                }
            ),
            Said::Continued => format!(
                "bg sent SIGCONT to group {JOB_GROUP} and left the terminal with bash. The job runs on while you type."
            ),
            Said::AlreadyBackground => {
                "bash: bg: job 1 already in background. Nothing changed.".to_owned()
            }
            Said::Killed { woken } => format!(
                "kill %1 sent SIGTERM to group {JOB_GROUP}{}. bash reports [1]+ Terminated: status 143, which is 128 + 15.",
                if woken {
                    ", then SIGCONT, because a frozen job cannot act on a signal"
                } else {
                    ""
                }
            ),
            Said::Disowned => format!(
                "The job left bash's table, not the machine: it still runs in group {JOB_GROUP}. bash will not send it SIGHUP, and %1 no longer names it.{nohup}"
            ),
            Said::DisownedStopped => format!(
                "bash: warning: deleting stopped job 1 with process group {JOB_GROUP}. The job is off the table and still frozen."
            ),
            Said::NoSuchJob(press) => format!(
                "bash: {}: no such job.{}",
                press.command(),
                if self.job == Job::None {
                    " The table is empty."
                } else {
                    " The disowned job is not in the table: only its process id reaches it now."
                }
            ),
            Said::NotReading(press) => format!(
                "You typed {}, but bash is not reading: the job's group owns the terminal. Only Ctrl-C and Ctrl-Z act now, because the terminal itself turns them into signals.",
                if matches!(press, Press::Fg | Press::Bg | Press::Kill | Press::Disown) {
                    press.label()
                } else {
                    "a command"
                }
            ),
            Said::OneJob => {
                "This model keeps to one job. End this one first, or start again.".to_owned()
            }
            Said::Closed { was, alive } => match (was, alive) {
                (Job::None, _) => {
                    "The kernel sent SIGHUP to bash, which exited. No job was running.".to_owned()
                }
                (Job::Foreground, false) => {
                    "The kernel sent SIGHUP to bash and to the foreground group, and bash passed it on once more. The job died of it."
                        .to_owned()
                }
                (Job::Background, false) => {
                    "The kernel sent SIGHUP to bash. Before it exited, bash sent SIGHUP to every job in its table, and the job died of it."
                        .to_owned()
                }
                (Job::Stopped, _) => format!(
                    "bash got SIGHUP and passed it on. On its way out it also ends a stopped job: SIGTERM, then SIGCONT. The job died.{}",
                    if self.nohup {
                        " nohup only covers SIGHUP."
                    } else {
                        ""
                    }
                ),
                (Job::DisownedStopped, false) => {
                    "With bash gone, the job's group was orphaned while stopped. The kernel sends such a group SIGHUP and SIGCONT: the job woke and died."
                        .to_owned()
                }
                (Job::Disowned, _) => {
                    "bash got SIGHUP and exited. The job is not in its table, so nothing was sent to it: python runs on, writing to out.log."
                        .to_owned()
                }
                (Job::DisownedStopped, true) => {
                    "The kernel sent the orphaned, stopped group SIGHUP and SIGCONT. The job ignores SIGHUP, so it woke and runs on."
                        .to_owned()
                }
                (_, true) => {
                    "SIGHUP reached the job, and nohup had set it to ignored: python runs on, writing to out.log. bash is gone."
                        .to_owned()
                }
            },
            Said::Gone => {
                "The terminal is closed: there is nothing to type into. Press Start again."
                    .to_owned()
            }
        }
    }
}

impl Figure for Jobs {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let job_owns = self.job_owns();
        // The terminal, and the group that owns it.
        svg.rect(
            (4.0, 4.0, 392.0, 44.0),
            8.0,
            if self.open { "lf-c3" } else { "lf-fill-bad" },
        );
        svg.text((14.0, 22.0), "lf-bold", "terminal /dev/pts/0");
        svg.text(
            (14.0, 39.0),
            "lf-small",
            &if !self.open {
                "closed: the connection is gone".to_owned()
            } else if job_owns {
                format!("foreground process group: {JOB_GROUP}, the job")
            } else {
                format!("foreground process group: {SHELL_GROUP}, the shell")
            },
        );
        if self.open {
            let x = if job_owns { 281.0 } else { 79.0 };
            svg.arrow((x, 48.0), (x, 66.0), "lf-accent-line");
            svg.text((x + 8.0, 62.0), "lf-small lf-accent", "keys go here");
        }
        // The shell and the job.
        let owned = |owns: bool, class: &str| {
            if owns {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            }
        };
        svg.rect(
            (4.0, 68.0, 150.0, 62.0),
            8.0,
            &if self.open {
                owned(!job_owns, "lf-c1")
            } else {
                "lf-box".to_owned()
            },
        );
        svg.text((14.0, 87.0), "lf-bold", "bash, the shell");
        svg.text(
            (14.0, 103.0),
            "lf-small lf-muted",
            &format!("process group {SHELL_GROUP}"),
        );
        svg.text((14.0, 120.0), "lf-small", self.shell_state());
        let (state, colour) = self.job_state();
        svg.rect(
            (166.0, 68.0, 230.0, 62.0),
            8.0,
            &if self.job == Job::None {
                "lf-box".to_owned()
            } else {
                owned(job_owns, "lf-c2")
            },
        );
        svg.text(
            (176.0, 87.0),
            if self.job == Job::None {
                "lf-small lf-mono lf-muted"
            } else {
                "lf-small lf-mono lf-bold"
            },
            JOB_LINE,
        );
        svg.text(
            (176.0, 103.0),
            "lf-small lf-muted",
            &if self.job == Job::None {
                "the job".to_owned()
            } else {
                format!("the job, process group {JOB_GROUP}")
            },
        );
        svg.text((176.0, 120.0), &format!("lf-small lf-bold {colour}"), state);
        // The shell's table.
        svg.text((4.0, 150.0), "lf-small lf-muted", "jobs");
        svg.text(
            (36.0, 150.0),
            "lf-small lf-mono",
            &self.table().unwrap_or_else(|| {
                if self.open {
                    "(bash's table is empty)".to_owned()
                } else {
                    "(bash is gone)".to_owned()
                }
            }),
        );
        note(&mut svg, 172.0, &self.told());
        // What can be pressed, in three rows.
        let rows: [(&str, &[Press]); 3] = [
            ("start", &Press::ALL[0..3]),
            ("keys", &Press::ALL[3..6]),
            ("type", &Press::ALL[6..10]),
        ];
        for (row, (name, presses)) in rows.into_iter().enumerate() {
            let y = 224.0 + 35.0 * row as f64;
            svg.text((4.0, y + 19.0), "lf-small lf-muted", name);
            let width = (356.0 - 6.0 * (presses.len() as f64 - 1.0)) / presses.len() as f64;
            for (i, press) in presses.iter().enumerate() {
                chip(
                    &mut svg,
                    &format!("do:{}", press.key()),
                    press.label(),
                    press.label(),
                    (40.0 + (width + 6.0) * i as f64, y, width, 29.0),
                    row > 0 && *press != Press::Close,
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("again", "Start again", true)]
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("do:")
            && let Some(press) = Press::ALL.into_iter().find(|p| p.key() == key)
        {
            self.press(press);
        }
        if action.pressed() == Some("again") {
            *self = Self::starting(self.start);
        }
    }

    fn readout(&self) -> String {
        let job = match (self.job, self.open) {
            (Job::None, _) => "No job is running".to_owned(),
            (_, _) => format!(
                "The job, process group {JOB_GROUP}, is {}",
                self.job_state().0
            ),
        };
        let terminal = if !self.open {
            "the terminal is closed and bash is gone".to_owned()
        } else if self.job_owns() {
            format!("the terminal's foreground process group is {JOB_GROUP}, the job's")
        } else {
            format!("the terminal's foreground process group is {SHELL_GROUP}, the shell's")
        };
        format!("{job}; {terminal}.")
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "job" => want == self.job.key(),
            "terminal" => (want == "open") == self.open,
            "owner" => {
                want == if !self.open {
                    "nobody"
                } else if self.job_owns() {
                    "job"
                } else {
                    "shell"
                }
            }
            "alive" => (want == "1") == (self.job != Job::None),
            "listed" => (want == "1") == (self.open && self.job.listed()),
            "nohup" => (want == "1") == self.nohup,
            "starts" => want.parse() == Ok(self.starts),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.shell.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.shell.{key}");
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

    /// A note fits the lines its drawing leaves for it.
    fn fits(told: &str, lines: usize) {
        let wrapped = wrapped(told, NOTE_WIDTH);
        assert!(
            !told.is_empty() && wrapped.len() <= lines,
            "{} lines: {told}",
            wrapped.len()
        );
        assert!(wrapped.iter().all(|l| l.chars().count() <= NOTE_WIDTH));
    }

    // The lesson.

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = shell();
        assert_eq!(lesson.id, "linux.shell");
        assert_eq!(lesson.steps.len(), 24);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 5));
        // Never more than two text steps in a row, and a figure is
        // followed by a question.
        for three in lesson.steps.windows(3) {
            assert!(!three.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let used: BTreeSet<String> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            used.into_iter().collect::<Vec<_>>(),
            ["sh-expand", "sh-fds", "sh-jobs", "sh-pipe"]
        );
        assert!(matches!(
            lesson.steps.last(),
            Some(Step::Text { body }) if body.starts_with("**What you can do now**")
                && body.ends_with("Next: files, permissions and what an inode is.")
        ));
        // No em dash, and no combining mark, anywhere in it.
        let all = format!("{lesson:?}");
        assert!(!all.contains('—'));
        assert!(!all.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        assert!(figure(&fig("sh-nothing")).is_none());
    }

    /// What the app's markup leaves as plain text in one line, and what it
    /// makes bold: the same reading as `spans` in the UI's `rich.rs`.
    fn read_markup(line: &str) -> (String, Vec<String>) {
        let (mut plain, mut bold) = (String::new(), Vec::new());
        let mut rest = line;
        while !rest.is_empty() {
            let found = ["**", "`", "*"].into_iter().find_map(|mark| {
                let inner = rest.strip_prefix(mark)?;
                let end = inner.find(mark)?;
                (end > 0).then_some((mark, &inner[..end], &inner[end + mark.len()..]))
            });
            match found {
                Some((mark, inner, after)) => {
                    if mark == "**" {
                        bold.push(inner.to_owned());
                    }
                    rest = after;
                }
                None => {
                    let mut chars = rest.chars();
                    plain.extend(chars.next());
                    rest = chars.as_str();
                }
            }
        }
        (plain, bold)
    }

    /// A shell lesson is full of `*`, `$` and backticks. None of them may
    /// be read as markup: every one sits in a code span or a fenced block.
    #[test]
    fn no_shell_character_is_read_as_markup() {
        let lesson = shell();
        let mut marked: Vec<String> = Vec::new();
        let mut plain: Vec<String> = Vec::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => marked.push(body.clone()),
                Step::Figure { caption, .. } => plain.push(caption.clone()),
                Step::Question(q) => {
                    marked.push(q.prompt.clone());
                    marked.push(q.explain.clone());
                    plain.push(q.hint.clone());
                    if let Answer::Choice { options, .. } = &q.answer {
                        marked.extend(options.iter().cloned());
                    }
                }
            }
        }
        // Hints and captions are shown as they are.
        for text in plain {
            assert!(!text.contains(['`', '*']), "{text}");
        }
        let mut fences = 0;
        for text in marked {
            let mut fenced = false;
            for line in text.lines() {
                if line.trim_start().starts_with("```") {
                    fenced = !fenced;
                    fences += 1;
                    continue;
                }
                if fenced {
                    continue;
                }
                let (left, bold) = read_markup(line.trim());
                assert!(!left.contains(['`', '*']), "{line}");
                assert!(bold.iter().all(|b| !b.contains(['`', '*'])), "{line}");
            }
            assert!(!fenced, "a fence is left open");
        }
        assert!(fences >= 20 && fences % 2 == 0, "{fences}");
        assert_eq!(
            read_markup("a **b** `*.csv` c *d*"),
            ("a   c ".to_owned(), vec!["b".to_owned()])
        );
    }

    /// The status of commands joined by `&&` and `||`, read as bash reads
    /// them: equal precedence, from the left. A command is `true` or
    /// `false`.
    fn list_status(first: bool, rest: &[(&str, bool)]) -> u32 {
        let mut status = u32::from(!first);
        for (operator, succeeds) in rest {
            let runs = match *operator {
                "&&" => status == 0,
                _ => status != 0,
            };
            if runs {
                status = u32::from(!succeeds);
            }
        }
        status
    }

    /// The status of a pipeline whose stages ended with `statuses`.
    fn pipeline_status(statuses: &[u32], pipefail: bool) -> u32 {
        let last_failed = statuses.iter().rev().find(|s| **s != 0);
        match (pipefail, last_failed) {
            (true, Some(status)) => *status,
            _ => statuses.last().copied().unwrap_or(0),
        }
    }

    /// Each of these was also run in bash 5.3: `true || false && false`
    /// gives 1, `false && true || false` gives 1, `(exit 3) | (exit 5) |
    /// true` gives 0 and, under pipefail, 5; `yes | head -n 1` gives 141
    /// and 0 as its statuses.
    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = shell();
        // true || false && false
        let chain = list_status(true, &[("||", false), ("&&", false)]);
        assert_eq!(chain, 1);
        assert_eq!(asked(&lesson, "chain"), f64::from(chain));
        assert_eq!(list_status(false, &[("&&", true), ("||", false)]), 1);
        assert_eq!(list_status(false, &[("&&", true), ("||", true)]), 0);
        // A stage killed by SIGPIPE, then one that succeeded.
        let killed = KILLED_BASE + SIGPIPE;
        assert_eq!(pipeline_status(&[killed, 0], true), 141);
        assert_eq!(pipeline_status(&[killed, 0], false), 0);
        assert_eq!(pipeline_status(&[3, 5, 0], true), 5);
        assert_eq!(pipeline_status(&[3, 5, 0], false), 0);
        assert_eq!(pipeline_status(&[3, 0, 0], true), 3);
        assert_eq!(
            asked(&lesson, "pipestatus"),
            f64::from(pipeline_status(&[killed, 0], true))
        );
        // The arguments of the touch line, on the expander.
        let touched = run(ARGCOUNT_LINE);
        assert_eq!(
            touched.argv,
            [
                "touch",
                "2026 12.csv",
                "log-2026",
                "12.txt",
                "$d",
                "a2026",
                "12",
                "b2026",
                "12"
            ]
        );
        assert_eq!(asked(&lesson, "argcount"), (touched.argv.len() - 1) as f64);
        // One process a stage, and one zcat for each of the four files.
        let stages = PROCS_LINE.split(" | ").count();
        assert_eq!(stages, 3);
        assert!(PROCS_LINE.contains("xargs -0 -n 1 zcat"));
        assert_eq!(asked(&lesson, "procs"), (stages + 4) as f64);
        // A full pipe, in milliseconds, at 1 MiB/s.
        let stall = f64::from(PIPE_KIB) / 1024.0 * 1000.0;
        assert_eq!(asked(&lesson, "stall"), stall);
        assert_eq!(stall, 62.5);
    }

    // The expander.

    /// What bash 5.3 hands a program for each line, with `f`, `d` and
    /// `HOME` set as here and the same three files in the directory
    /// (printed by `printf '<%s>'` in place of the command).
    #[test]
    fn a_line_expands_as_bash_does() {
        let cases: &[(&str, &[&str])] = &[
            ("rm $f", &["rm", "my", "file.txt"]),
            (r#"rm "$f""#, &["rm", "my file.txt"]),
            ("rm '$f'", &["rm", "$f"]),
            ("ls *.csv", &["ls", "a.csv", "b.csv"]),
            (r#"ls "*.csv""#, &["ls", "*.csv"]),
            ("ls '*.csv'", &["ls", "*.csv"]),
            ("ls *", &["ls", "a.csv", "b.csv", "my file.txt"]),
            ("ls *.parquet", &["ls", "*.parquet"]),
            ("ls ?.csv", &["ls", "a.csv", "b.csv"]),
            ("ls my*", &["ls", "my file.txt"]),
            (
                "touch run{1..3}.log",
                &["touch", "run1.log", "run2.log", "run3.log"],
            ),
            (r#"touch "run{1..3}.log""#, &["touch", "run{1..3}.log"]),
            ("touch 'run{1..3}.log'", &["touch", "run{1..3}.log"]),
            (
                "touch report{1..3}.{csv,json}",
                &[
                    "touch",
                    "report1.csv",
                    "report1.json",
                    "report2.csv",
                    "report2.json",
                    "report3.csv",
                    "report3.json",
                ],
            ),
            ("touch {3..1}", &["touch", "3", "2", "1"]),
            (
                "wc -l $(ls)",
                &["wc", "-l", "a.csv", "b.csv", "my", "file.txt"],
            ),
            (
                r#"wc -l "$(ls)""#,
                &["wc", "-l", "a.csv\nb.csv\nmy file.txt"],
            ),
            ("wc -l '$(ls)'", &["wc", "-l", "$(ls)"]),
            (
                "head -n $((2 * 5)) $f",
                &["head", "-n", "10", "my", "file.txt"],
            ),
            (
                r#"head -n $((2 * 5)) "$f""#,
                &["head", "-n", "10", "my file.txt"],
            ),
            ("head -n $((2 * 5)) '$f'", &["head", "-n", "10", "$f"]),
            (
                r#"echo ~/top.txt "~/top.txt" $HOME '$HOME' "$HOME" ~"#,
                &[
                    "echo",
                    "/home/you/top.txt",
                    "~/top.txt",
                    "/home/you",
                    "$HOME",
                    "/home/you",
                    "/home/you",
                ],
            ),
            (
                r#"echo "$f" $f '$f' \$f"#,
                &["echo", "my file.txt", "my", "file.txt", "$f", "$f"],
            ),
            ("echo $nope", &["echo"]),
            (r#"echo "$nope""#, &["echo", ""]),
            (r#"echo a$nope """#, &["echo", "a", ""]),
            (
                r#"echo ${f}s "${f}s""#,
                &["echo", "my", "file.txts", "my file.txts"],
            ),
            (r#"echo "a b"c d\ e"#, &["echo", "a bc", "d e"]),
            (
                "echo $((2 + 3 * 4)) $(( (2 + 3) * 4 )) $((7 / 2)) $((7 % 4 - 5))",
                &["echo", "14", "20", "3", "-2"],
            ),
            (
                "echo {a,b}$f",
                &["echo", "amy", "file.txt", "bmy", "file.txt"],
            ),
            ("echo x{1..$nope}", &["echo", "x{1..}"]),
            (
                r#"echo "$f"/*.csv $f*"#,
                &["echo", "my file.txt/*.csv", "my", "file.txt*"],
            ),
            (r#"echo "* $f ~""#, &["echo", "* my file.txt ~"]),
        ];
        for (line, want) in cases {
            assert_eq!(run(line).argv, *want, "{line}");
        }
    }

    #[test]
    fn each_stage_does_its_own_part() {
        let shown = |words: &[Word]| words.iter().map(Word::shown).collect::<Vec<_>>();
        let bare = run("rm $f");
        assert_eq!(shown(&bare.stages[0]), ["rm", "$f"]);
        assert_eq!(shown(&bare.stages[1]), ["rm", "$f"]);
        assert_eq!(shown(&bare.stages[2]), ["rm", "my file.txt"]);
        assert_eq!(shown(&bare.stages[3]), ["rm", "my", "file.txt"]);
        assert_eq!(bare.stages[3], bare.stages[4]);
        assert_eq!(bare.replaced, [("$f".to_owned(), "my file.txt".to_owned())]);
        // In double quotes the value comes in and is not cut; the quotes
        // stay on until the end.
        let double = run(r#"rm "$f""#);
        assert_eq!(shown(&double.stages[0]), ["rm", r#""$f""#]);
        assert_eq!(shown(&double.stages[4]), ["rm", r#""my file.txt""#]);
        assert_eq!(double.argv, ["rm", "my file.txt"]);
        let single = run("rm '$f'");
        assert!(single.replaced.is_empty());
        assert_eq!(shown(&single.stages[4]), ["rm", "'$f'"]);
        // Braces before variables, and names from a glob are not cut.
        let braced = run("touch run{1..3}.log");
        assert_eq!(braced.stages[0].len(), 2);
        assert_eq!(braced.stages[1].len(), 4);
        let star = run("ls *");
        assert_eq!(star.stages[3].len(), 2);
        assert_eq!(star.globbed, [("*".to_owned(), 3)]);
        assert_eq!(star.argv[3], "my file.txt");
        assert_eq!(run("ls *.parquet").globbed, [("*.parquet".to_owned(), 0)]);
        assert!(run(r#"ls "*.csv""#).globbed.is_empty());
        // Redirections are the shell's: they are not arguments.
        let head = run("head -n $((2 * 5)) $f > ~/top.txt");
        assert_eq!(head.argv, ["head", "-n", "10", "my", "file.txt"]);
        assert_eq!(
            head.redirects,
            [(">".to_owned(), "/home/you/top.txt".to_owned())]
        );
        assert_eq!(
            head.replaced
                .iter()
                .map(|(from, _)| from.as_str())
                .collect::<Vec<_>>(),
            ["$((2 * 5))", "$f", "~"]
        );
        let sort = run("sort < in.txt 2> err.log >> out.txt");
        assert_eq!(sort.argv, ["sort"]);
        assert_eq!(
            sort.redirects,
            [
                ("<".to_owned(), "in.txt".to_owned()),
                ("2>".to_owned(), "err.log".to_owned()),
                (">>".to_owned(), "out.txt".to_owned()),
            ]
        );
        assert_eq!(arithmetic("2 * (3 + 4) - 1"), Some(13));
        assert_eq!(arithmetic("1 / 0"), None);
        assert_eq!(arithmetic("2 +"), None);
    }

    /// The choice `subst`: only the right option gives `wc` the three
    /// names.
    #[test]
    fn only_the_glob_names_each_file_once() {
        let lesson = shell();
        let question = lesson
            .questions()
            .find(|q| q.id == "linux.shell.subst")
            .expect("the question");
        let Answer::Choice { options, correct } = &question.answer else {
            panic!("not a choice");
        };
        for (at, option) in options.iter().enumerate() {
            let argv = run(option.trim_matches('`')).argv;
            assert_eq!(argv[..2], ["wc", "-l"]);
            assert_eq!(argv[2..] == FILES, at == *correct, "{option}");
        }
    }

    #[test]
    fn the_expander_steps_and_quotes() {
        let mut figure = Expand::new(&fig("sh-expand"));
        assert!(figure.reached("line=var&quote=none&stage=0&args=2"));
        assert!(figure.readout().contains("as typed"));
        assert!(!figure.draw().contains("lf-c1"), "no words before stage 1");
        for stage in 1..=6 {
            figure.act(&press("next"));
            assert!(figure.reached(&format!("stage={stage}")));
        }
        figure.act(&press("next"));
        assert!(figure.reached("stage=6&arg1=my&arg2=file.txt"));
        assert!(
            figure
                .readout()
                .contains("rm starts with 2 arguments: [rm] [my] [file.txt]"),
            "{}",
            figure.readout()
        );
        let drawn = figure.draw();
        assert!(drawn.contains("After stage 6: rm starts with 2 arguments"));
        assert!(drawn.contains(r#"data-hit="stage:4""#));
        assert!(drawn.contains(r#"<tspan class="lf-accent lf-bold">$f</tspan>"#));
        // The quoting changes the line and keeps the stage.
        figure.act(&choose("quote", 2));
        assert!(figure.reached("quote=single&stage=6&args=1&arg1=$f"));
        figure.act(&hit("stage:3"));
        assert!(figure.reached("stage=3"));
        assert!(
            figure
                .draw()
                .contains("Inside single quotes nothing is replaced")
        );
        figure.act(&hit("stage:9"));
        assert!(figure.reached("stage=3"));
        // Another line starts from the typed line again.
        figure.act(&choose("line", 3));
        assert!(figure.reached("line=subst&quote=single&stage=0&args=2&arg2=$(ls)"));
        figure.act(&choose("quote", 1));
        figure.act(&hit("stage:3"));
        assert!(figure.draw().contains(r"a.csv\nb.csv\nmy file.txt"));
        figure.act(&press("back"));
        assert!(figure.reached("stage=0"));
        let brace = Expand::new(
            &fig("sh-expand")
                .set("line", "brace")
                .set("quote", "double")
                .set("stage", 2),
        );
        assert!(brace.reached("line=brace&quote=double&stage=2&args=1"));
        assert!(brace.draw().contains("inside quotes"));
    }

    #[test]
    fn the_expander_tells_each_stage_and_fits() {
        let mut said = BTreeSet::new();
        for line in 0..PRESETS.len() {
            for quoting in 0..QUOTINGS.len() {
                for stage in 0..=6 {
                    let figure = Expand {
                        line,
                        quoting,
                        stage,
                    };
                    let run = figure.run();
                    let told = figure.told(&run);
                    fits(&told, NOTE_LINES);
                    said.insert(told);
                    let cells = figure.cells(&run);
                    assert!(cells.iter().all(|c| c.row <= 1), "{}", figure.typed());
                    assert!(
                        cells.iter().all(|c| c.x + c.width <= 396.5),
                        "{} at stage {stage}",
                        figure.typed()
                    );
                    assert!(!figure.draw().is_empty() && figure.readout().ends_with('.'));
                }
            }
        }
        for want in [
            "Cut at the bare spaces: 2 words.",
            "Cut at the bare spaces: 5 words and 1 operator. A space inside quotes or $(( )) does not end a word.",
            "The braces are written out, and no file is looked at: 2 more words.",
            "$f became my file.txt.",
            "$f became my file.txt. Double quotes do not stop this.",
            "The value came in outside quotes, so it is cut at its spaces and newlines: 1 more word.",
            "The value came in outside quotes, so it is cut at its spaces and newlines: 3 more words.",
            "The value came in inside double quotes: it is not cut, spaces and all.",
            "*.csv matched 2 names in the directory. A name is not cut again: splitting is over.",
            "The * is quoted: a plain character, not a pattern.",
            "The quotes come off: they were for the shell. rm starts with 1 argument.",
            "The quotes come off: they were for the shell. The shell itself opens /home/you/top.txt for >, and neither is an argument. head starts with 4 arguments.",
        ] {
            assert!(said.contains(want), "never said: {want}");
        }
    }

    #[test]
    fn one_argument_is_reached_with_double_quotes() {
        let lesson = shell();
        let (mut figure, goal) = goal(&lesson, "onearg");
        assert!(!figure.reached(&goal));
        figure.act(&choose("quote", 2));
        assert!(!figure.reached(&goal), "single quotes give $f itself");
        figure.act(&choose("quote", 1));
        assert!(figure.reached(&goal), "{}", figure.readout());
    }

    // The file descriptors.

    #[test]
    fn redirections_apply_from_left_to_right() {
        let table = |piped: bool, applied: &[Redirect]| {
            Fds {
                piped,
                applied: applied.to_vec(),
            }
            .table()
        };
        use Open::{File, Input, Null, Pipe as ToPipe, Terminal};
        use Redirect::{ErrToNull, ErrToOut, In, Out, OutToErr};
        assert_eq!(table(false, &[]), [Terminal, Terminal, Terminal]);
        // cmd > out.txt 2>&1 against cmd 2>&1 > out.txt, as bash does it.
        assert_eq!(table(false, &[Out, ErrToOut]), [Terminal, File, File]);
        assert_eq!(table(false, &[ErrToOut, Out]), [Terminal, File, Terminal]);
        assert_eq!(table(false, &[Out, ErrToNull]), [Terminal, File, Null]);
        assert_eq!(table(false, &[In, OutToErr]), [Input, Terminal, Terminal]);
        assert_eq!(table(false, &[ErrToNull, OutToErr]), [Terminal, Null, Null]);
        // In a pipeline 1 is the pipe before any redirection is applied.
        assert_eq!(table(true, &[]), [Terminal, ToPipe, Terminal]);
        assert_eq!(table(true, &[ErrToOut]), [Terminal, ToPipe, ToPipe]);
        assert_eq!(table(true, &[ErrToOut, Out]), [Terminal, File, ToPipe]);
    }

    #[test]
    fn the_descriptor_table_takes_presses() {
        let mut figure = Fds::new(&fig("sh-fds"));
        assert!(figure.reached("0=tty&1=tty&2=tty&count=0&pipe=0"));
        assert!(
            figure
                .readout()
                .starts_with("After cmd: descriptor 0 reads")
        );
        figure.act(&hit("add:out"));
        figure.act(&hit("add:2to1"));
        assert!(figure.reached("1=file&2=file&count=2"));
        assert_eq!(
            figure.readout(),
            "After cmd > out.txt 2>&1: descriptor 0 reads from the terminal, 1 writes to out.txt and 2 writes to out.txt."
        );
        let drawn = figure.draw();
        assert!(drawn.contains("$ cmd &gt; out.txt 2&gt;&amp;1"));
        assert!(drawn.contains("dup2(1, 2)") && drawn.contains("lf-accent-line"));
        assert!(drawn.contains(r#"data-hit="add:null""#));
        figure.act(&press("undo"));
        assert!(figure.reached("1=file&2=tty&count=1"));
        figure.act(&press("clear"));
        figure.act(&hit("add:2to1"));
        figure.act(&hit("add:out"));
        assert!(figure.reached("1=file&2=tty"));
        assert!(figure.told().contains("2 stays on the terminal"));
        // A 2 sent elsewhere since then is not a copy any more.
        let mut moved = Fds::new(&fig("sh-fds"));
        for id in ["add:2to1", "add:null", "add:out"] {
            moved.act(&hit(id));
        }
        assert!(moved.reached("1=file&2=null"));
        assert!(moved.told().ends_with("Nothing else moves."));
        figure.act(&hit("add:in"));
        assert!(figure.reached("0=in&1=file&2=tty&count=3"));
        // The line's box is nearly full: a long one no longer fits.
        figure.act(&hit("add:null"));
        assert!(figure.reached("2=tty&count=3"));
        assert!(figure.draw().contains("the line is full"));
        figure.act(&hit("add:1to2"));
        assert!(figure.reached("0=in&1=tty&2=tty&count=4"));
        figure.act(&hit("add:nothing"));
        assert!(figure.reached("count=4"));
        // As the left side of a pipe.
        let mut piped = Fds::new(&fig("sh-fds").set("pipe", 1));
        assert!(piped.reached("1=pipe&2=tty&pipe=1"));
        piped.act(&hit("add:2to1"));
        piped.act(&hit("add:out"));
        assert!(piped.reached("1=file&2=pipe"));
        assert!(piped.draw().contains("to less"));
        piped.act(&choose("as", 0));
        assert!(piped.reached("1=file&2=tty&pipe=0"));
    }

    #[test]
    fn every_descriptor_note_fits_two_lines() {
        // Every line the presses can build, alone and in a pipe.
        let mut lines: Vec<Vec<Redirect>> = vec![Vec::new()];
        let mut at = 0;
        while at < lines.len() {
            let figure = Fds {
                piped: false,
                applied: lines[at].clone(),
            };
            for redirect in Redirect::ALL {
                if figure.room(redirect) {
                    let mut longer = lines[at].clone();
                    longer.push(redirect);
                    lines.push(longer);
                }
            }
            at += 1;
        }
        assert!(lines.len() > 1000, "{}", lines.len());
        assert!(lines.iter().any(|l| l.len() == 7), "seven of 2>&1 fit");
        for applied in lines {
            for piped in [false, true] {
                let figure = Fds {
                    piped,
                    applied: applied.clone(),
                };
                fits(&figure.told(), 2);
                // "$ ", the line and "| less" in a box of 392 units, in
                // monospace of 13 units.
                assert!(figure.line().chars().count() <= 45, "{}", figure.line());
            }
        }
    }

    #[test]
    fn both_streams_reach_the_file_in_the_right_order() {
        let lesson = shell();
        let (mut figure, goal) = goal(&lesson, "both");
        assert!(figure.reached("1=file&2=tty&count=2"), "the wrong order");
        assert!(!figure.reached(&goal));
        figure.act(&press("clear"));
        figure.act(&hit("add:2to1"));
        figure.act(&hit("add:out"));
        assert!(!figure.reached(&goal));
        figure.act(&press("clear"));
        figure.act(&hit("add:out"));
        assert!(!figure.reached(&goal));
        figure.act(&hit("add:2to1"));
        assert!(figure.reached(&goal), "{}", figure.readout());
    }

    // The pipe.

    /// Plays a figure until it stops by itself.
    fn play(figure: &mut dyn Figure) -> u32 {
        figure.act(&press("play"));
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 2000, "it never stops");
        }
        ticks
    }

    #[test]
    fn a_stalled_reader_blocks_the_writer_after_a_sixteenth_of_a_second() {
        let lesson = shell();
        let mut pipe = Pipe::new(&fig("sh-pipe").set("writer", 1024).set("reader", 0));
        assert!(pipe.reached("writer=running&reader=reading&buffered=0&steps=0"));
        for step in 1..=8 {
            assert!(pipe.step());
            assert_eq!(pipe.buffered, 8 * step);
        }
        assert!(pipe.reached("writer=blocked&buffered=64&written=64&read=0&steps=8"));
        assert_eq!(pipe.full_at, Some(8));
        assert_eq!(millis(8), "62.5");
        assert_eq!(
            asked(&lesson, "stall"),
            f64::from(pipe.steps) * 1000.0 / f64::from(STEPS_A_SECOND)
        );
        // Nothing more moves, and no time is counted.
        assert!(!pipe.step());
        assert!(pipe.reached("steps=8&ended=0"));
        assert!(
            pipe.told()
                .contains("asleep inside write(), 62.5 ms after it started")
        );
        assert!(pipe.draw().contains("full: 64 of 64 KiB"));
        // Playing it stops by itself at the same place.
        let mut played = Pipe::new(&fig("sh-pipe").set("writer", 1024).set("reader", 0));
        assert_eq!(play(&mut played), 9);
        assert!(played.reached("writer=blocked&steps=8"));
        // The reader starts again and everything arrives.
        played.act(&set("reader", 2048.0));
        play(&mut played);
        assert!(played.reached("writer=done&reader=finished&read=256&buffered=0&ended=1"));
    }

    #[test]
    fn the_slower_side_sets_the_pace() {
        // A reader half as fast: the pipe fills, then the writer is held.
        let mut pipe = Pipe::new(&fig("sh-pipe"));
        assert_eq!((pipe.write_rate, pipe.read_rate, pipe.total), (8, 4, 256));
        pipe.step();
        assert!(
            pipe.told().contains("faster by 512 KiB/s"),
            "{}",
            pipe.told()
        );
        while pipe.writer == Writer::Running {
            pipe.step();
        }
        // 8 KiB, then 4 more a step: full after 1 + 56 / 4 steps.
        assert!(pipe.reached("writer=blocked&buffered=64&steps=15"));
        pipe.step();
        assert_eq!(pipe.moved, (4, 4), "held to the reader's speed");
        assert!(pipe.told().contains("held to the reader's 512 KiB/s"));
        play(&mut pipe);
        assert!(pipe.reached("writer=done&reader=finished&written=256&read=256&ended=1"));
        assert!(pipe.told().contains("all 256 KiB arrived"));
        // The whole run moves at the reader's 4 KiB a step.
        assert!(pipe.steps >= 256 / 4);
        // A faster reader waits instead, and the pipe stays nearly empty.
        let mut fast = Pipe::new(&fig("sh-pipe").set("writer", 512).set("reader", 2048));
        for _ in 0..10 {
            fast.step();
            assert!(fast.buffered <= 4);
        }
        assert!(fast.reached("reader=waiting&writer=running"));
        assert!(fast.told().contains("Both move at the writer's 512 KiB/s"));
        play(&mut fast);
        assert!(fast.reached("ended=1&read=256"));
        assert_eq!(fast.steps, 256 / 4 + 1);
        // At the end the play button starts again, with the same speeds.
        fast.act(&press("play"));
        assert!(fast.reached("steps=0&written=0&writer=running&reader=reading"));
        assert_eq!(fast.ticking(), None);
        assert_eq!((fast.write_rate, fast.read_rate), (4, 16));
    }

    #[test]
    fn a_writer_without_a_reader_dies_of_sigpipe() {
        let lesson = shell();
        let (mut figure, goal) = goal(&lesson, "sigpipe");
        assert!(!figure.reached(&goal));
        play(figure.as_mut());
        assert!(figure.reached("writer=blocked&buffered=64"));
        figure.act(&press("exit"));
        assert!(figure.reached("reader=exited&lost=64&buffered=0&writer=blocked"));
        assert!(!figure.reached(&goal), "the writer has not written yet");
        figure.act(&hit("step"));
        assert!(figure.reached(&goal), "{}", figure.readout());
        assert!(figure.reached("ended=1&steps=9"));
        let drawn = figure.draw();
        assert!(drawn.contains("killed by SIGPIPE") && drawn.contains("status 141"));
        assert!(drawn.contains("64 KiB thrown away") && drawn.contains("128 + 13 = 141"));
        assert_eq!(KILLED_BASE + SIGPIPE, 141);
        // The exit button is spent, and a second press changes nothing.
        assert!(figure.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "exit",
                enabled: false,
                ..
            }
        )));
        figure.act(&press("exit"));
        assert!(figure.reached(&goal));
        // A reader that leaves an idle writer: no signal until it writes.
        let mut idle = Pipe::new(&fig("sh-pipe").set("writer", 0).set("reader", 512));
        idle.act(&press("exit"));
        idle.act(&hit("step"));
        assert!(idle.reached("writer=running&reader=exited&lost=0"));
        idle.act(&set("writer", 128.0));
        idle.act(&hit("step"));
        assert!(idle.reached("writer=sigpipe&written=0"));
        // A writer that had finished is not signalled.
        let mut done = Pipe::new(
            &fig("sh-pipe")
                .set("writer", 2048)
                .set("reader", 0)
                .set("total", 32),
        );
        done.act(&hit("step"));
        done.act(&hit("step"));
        assert!(done.reached("writer=done&buffered=32"));
        done.act(&press("exit"));
        assert!(done.reached("writer=done&reader=exited&lost=32&ended=1"));
        assert!(done.told().contains("no signal was sent"));
    }

    /// Whatever the two speeds, nothing is made or lost, the run stops by
    /// itself, and it moves at the slower side's speed.
    #[test]
    fn every_pair_of_speeds_ends_and_keeps_count() {
        for writer in 0..=TOP_RATE {
            for reader in 0..=TOP_RATE {
                let mut pipe = Pipe::new(
                    &fig("sh-pipe")
                        .set("writer", writer * 128)
                        .set("reader", reader * 128),
                );
                assert_eq!((pipe.write_rate, pipe.read_rate), (writer, reader));
                pipe.act(&press("play"));
                let mut ticks = 0;
                while pipe.ticking().is_some() {
                    pipe.act(&Action::Tick);
                    ticks += 1;
                    assert!(ticks <= 600, "{writer} and {reader} never stop");
                    assert_eq!(pipe.written, pipe.taken + pipe.buffered + pipe.lost);
                    assert!(pipe.buffered <= PIPE_KIB);
                    fits(&pipe.told(), NOTE_LINES);
                }
                fits(&pipe.told(), NOTE_LINES);
                assert!(pipe.readout().ends_with('.') && !pipe.draw().is_empty());
                match (writer, reader) {
                    (0, _) => assert!(pipe.reached("written=0&ended=0")),
                    (_, 0) => assert!(pipe.reached("writer=blocked&written=64&read=0")),
                    _ => {
                        assert!(pipe.reached("writer=done&reader=finished&read=256"));
                        let slower = writer.min(reader);
                        assert!(pipe.steps >= 256 / slower);
                        assert!(pipe.steps <= 256 / slower + PIPE_KIB / slower + 2);
                    }
                }
            }
        }
        assert_eq!(rate_text(8), "1 MiB/s");
        assert_eq!(rate_text(9), "1\u{202f}152 KiB/s");
        assert_eq!(rate_text(0), "0, stalled");
        assert_eq!(rate_of(1090.0), 9);
        assert_eq!(rate_of(f64::NAN), 0);
        assert_eq!(rate_of(1e9), TOP_RATE);
    }

    // Job control.

    fn act(jobs: &mut Jobs, presses: &[&str]) {
        for key in presses {
            jobs.act(&hit(&format!("do:{key}")));
        }
    }

    #[test]
    fn keys_and_commands_move_the_job() {
        let mut jobs = Jobs::new(&fig("sh-jobs"));
        assert!(jobs.reached("job=none&terminal=open&owner=shell&alive=0&starts=0"));
        // Nothing to act on yet: bash's own messages.
        act(&mut jobs, &["fg"]);
        assert!(jobs.told().starts_with("bash: fg: current: no such job."));
        act(&mut jobs, &["kill"]);
        assert!(jobs.told().starts_with("bash: kill: %1: no such job."));
        act(&mut jobs, &["ctrlc"]);
        assert!(jobs.reached("job=none&owner=shell"));
        // In the foreground the job's group owns the terminal.
        act(&mut jobs, &["run"]);
        assert!(jobs.reached("job=foreground&owner=job&listed=1&starts=1"));
        assert!(
            jobs.draw()
                .contains("foreground process group: 4242, the job")
        );
        act(&mut jobs, &["bg"]);
        assert!(jobs.reached("job=foreground"), "bash is not reading");
        assert!(
            jobs.told()
                .starts_with("You typed bg, but bash is not reading")
        );
        act(&mut jobs, &["ctrlz"]);
        assert!(jobs.reached("job=stopped&owner=shell&listed=1"));
        assert!(jobs.told().contains("$? is 148"));
        assert_eq!(
            jobs.table().as_deref(),
            Some("[1]+ Stopped python train.py > out.log 2>&1")
        );
        // Ctrl-C at the prompt does not reach a job in another group.
        act(&mut jobs, &["ctrlc"]);
        assert!(jobs.reached("job=stopped"));
        act(&mut jobs, &["bg"]);
        assert!(jobs.reached("job=background&owner=shell"));
        assert!(jobs.table().is_some_and(|line| line.ends_with(" &")));
        act(&mut jobs, &["bg"]);
        assert!(jobs.told().contains("job 1 already in background"));
        act(&mut jobs, &["run"]);
        assert!(jobs.reached("job=background&starts=1"), "one job only");
        act(&mut jobs, &["fg"]);
        assert!(jobs.reached("job=foreground&owner=job"));
        act(&mut jobs, &["ctrlc"]);
        assert!(jobs.reached("job=none&alive=0&owner=shell"));
        assert!(jobs.told().contains("130, which is 128 + 2"));
        // Started in the background, then killed, also while stopped.
        act(&mut jobs, &["runbg", "kill"]);
        assert!(jobs.reached("job=none&starts=2"));
        assert!(jobs.told().contains("143, which is 128 + 15"));
        act(&mut jobs, &["run", "ctrlz", "kill"]);
        assert!(jobs.reached("job=none&starts=3"));
        assert!(jobs.told().contains("then SIGCONT"));
        // Disowned, it is out of reach of %1.
        act(&mut jobs, &["runbg", "disown"]);
        assert!(jobs.reached("job=disowned&alive=1&listed=0&owner=shell"));
        assert_eq!(jobs.table(), None);
        act(&mut jobs, &["kill"]);
        assert!(jobs.reached("job=disowned"));
        assert!(jobs.told().contains("only its process id reaches it now"));
        jobs.act(&press("again"));
        assert!(jobs.reached("job=none&terminal=open&starts=0"));
        assert_eq!(
            jobs.readout(),
            "No job is running; the terminal's foreground process group is 3001, the shell's."
        );
        let drawn = jobs.draw();
        for id in Press::ALL {
            assert!(drawn.contains(&format!(r#"data-hit="do:{}""#, id.key())));
        }
        assert!(drawn.contains("foreground process group: 3001, the shell"));
    }

    /// What is left of a job after the terminal has gone, as measured on
    /// bash 5.3 (see `survives`).
    #[test]
    fn a_hang_up_kills_what_bash_still_lists() {
        let cases: [(&[&str], bool); 10] = [
            (&["run"], false),
            (&["runbg"], false),
            (&["run", "ctrlz"], false),
            (&["runbg", "disown"], true),
            (&["run", "ctrlz", "disown"], false),
            (&["nohup"], true),
            (&["nohup", "fg"], true),
            (&["nohup", "fg", "ctrlz"], false),
            (&["nohup", "fg", "ctrlz", "disown"], true),
            (&[], false),
        ];
        for (presses, alive) in cases {
            let mut jobs = Jobs::new(&fig("sh-jobs"));
            act(&mut jobs, presses);
            act(&mut jobs, &["close"]);
            assert!(
                jobs.reached(&format!(
                    "terminal=closed&owner=nobody&alive={}",
                    u8::from(alive)
                )),
                "{presses:?}: {}",
                jobs.readout()
            );
            assert_eq!(jobs.table(), None);
            // Nothing can be typed into a terminal that is gone.
            let closed = jobs.readout();
            assert!(closed.ends_with("the terminal is closed and bash is gone."));
            act(&mut jobs, &["run", "fg", "ctrlc"]);
            assert!(jobs.told().starts_with("The terminal is closed"));
            assert_eq!(closed, jobs.readout());
            assert!(jobs.reached(&format!("alive={}", u8::from(alive))));
        }
    }

    #[test]
    fn the_job_survives_once_it_is_off_the_table() {
        let lesson = shell();
        let (mut figure, goal) = goal(&lesson, "survive");
        assert!(figure.reached("job=foreground&owner=job&starts=0"));
        assert!(!figure.reached(&goal));
        for key in ["do:ctrlz", "do:bg", "do:disown"] {
            figure.act(&hit(key));
            assert!(!figure.reached(&goal));
        }
        figure.act(&hit("do:close"));
        assert!(figure.reached(&goal), "{}", figure.readout());
        assert!(figure.draw().contains("still running, no terminal"));
        // Killing it and starting again under nohup is not the answer.
        let (mut again, goal) = self::goal(&lesson, "survive");
        for key in ["do:ctrlc", "do:nohup", "do:close"] {
            again.act(&hit(key));
        }
        assert!(again.reached("terminal=closed&alive=1&starts=1"));
        assert!(!again.reached(&goal));
        // Start again puts the job back in the foreground, so the goal
        // can still be reached.
        again.act(&press("again"));
        assert!(again.reached("job=foreground&terminal=open&starts=0"));
        for key in ["do:ctrlz", "do:bg", "do:disown", "do:close"] {
            again.act(&hit(key));
        }
        assert!(again.reached(&goal));
        // Nor is closing at once, or leaving it stopped or on the table.
        for presses in [
            &[][..],
            &["ctrlz"][..],
            &["ctrlz", "bg"][..],
            &["ctrlz", "disown"][..],
        ] {
            let mut jobs = Jobs::new(&fig("sh-jobs").set("start", "fg"));
            act(&mut jobs, presses);
            act(&mut jobs, &["close"]);
            assert!(!jobs.reached(&goal), "{presses:?}");
        }
    }

    /// Every state the presses can reach says something that fits.
    #[test]
    fn every_job_note_fits() {
        let mut seen = BTreeSet::new();
        let mut queue = vec![Jobs::new(&fig("sh-jobs"))];
        while let Some(jobs) = queue.pop() {
            let state = format!("{:?}", (jobs.job, jobs.nohup, jobs.open, jobs.said));
            if !seen.insert(state) {
                continue;
            }
            fits(&jobs.told(), NOTE_LINES);
            assert!(jobs.readout().ends_with('.') && !jobs.draw().is_empty());
            if let Some(line) = jobs.table() {
                assert!(line.chars().count() <= 52, "{line}");
            }
            for press in Press::ALL {
                let mut next = jobs.clone();
                next.press(press);
                next.starts = 0;
                queue.push(next);
            }
        }
        assert!(seen.len() > 60, "{}", seen.len());
    }
}
