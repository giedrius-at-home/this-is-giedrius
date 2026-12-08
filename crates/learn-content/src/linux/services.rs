//! Lesson 7: systemd, logs and services that stay up.
//!
//! Its figures: a unit's dependencies started in order, a service whose
//! process dies and is restarted or not, a timer's calendar, and a small
//! journal to filter.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![services()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sd-order" => Box::new(Order::new(spec)),
        "sd-restart" => Box::new(Restarts::new(spec)),
        "sd-calendar" => Box::new(Calendar::new(spec)),
        "sd-journal" => Box::new(Journal::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn services() -> Lesson {
    Lesson::new("linux", "services", "Services that stay up", 22)
        .summary("Write a unit file for a model server or a worker, make it survive crashes and reboots, and find out from systemd and the journal why it died.")
        .text(
            "A training run you start from a shell lives as long as that shell, or as long as the tmux session that holds it. A model server, a queue worker or a metrics exporter needs more: to start at boot with nobody logged in, to come back when it crashes, and to leave a record of why it died. On Linux that is the work of the first process.

The kernel starts exactly one process itself, **PID 1**. Every other process descends from it, and when a process's parent dies, PID 1 adopts the orphan, as the processes lesson showed. On nearly every Linux distribution PID 1 is **systemd**:

```bash
ps -p 1 -o pid,comm
```

```
    PID COMMAND
      1 systemd
```

systemd manages **units**: things it knows how to start, stop and watch. The ending of a unit's name says what kind it is:

- `.service`: a process, or a group of them, to keep running;
- `.socket`: a socket systemd listens on, starting a service at the first connection;
- `.timer`: a schedule that starts a service;
- `.target`: a named group of units, such as `multi-user.target`, \"the machine is up\";
- `.mount`: a filesystem to mount;
- `.slice` and `.scope`: groups of processes for resource limits. A scope holds processes that something else started.

The app you are reading this in is one of them: on your server it runs as `this-is-giedrius-server.service`.

> macOS has no systemd. Its PID 1 is `launchd`, driven by `launchctl`. Do this lesson's commands on the server.",
        )
        .text(
            "A service is described by a **unit file**: plain text, `Key=Value` lines in three sections. Your own go in `/etc/systemd/system/`. This is `/etc/systemd/system/model.service`, for a model server:

```
[Unit]
Description=Model server
Wants=network-online.target
After=network-online.target

[Service]
Type=exec
User=model
Group=model
WorkingDirectory=/srv/model
Environment=MODEL_PATH=/srv/model/weights/v7.safetensors
EnvironmentFile=/etc/model.env
ExecStart=/srv/model/.venv/bin/uvicorn serve:app --host 127.0.0.1 --port 8000
Restart=on-failure
RestartSec=2
TimeoutStopSec=30

[Install]
WantedBy=multi-user.target
```

`[Unit]` says what it is and how it relates to other units. `[Install]` says what `enable` hooks it to. Both come below. `[Service]`, line by line:

- `ExecStart=` is the command. systemd runs it **directly, with no shell**: `>`, `|`, `&&` and `~` mean nothing there, and would reach the program as arguments. Give the program's absolute path. A bare name is looked up only in a fixed list of system directories, never in your shell's `PATH`, so a binary in a virtualenv or in `~/.cargo/bin` is not found. If you do need a shell, ask for one: `ExecStart=/bin/sh -c '...'`.
- `User=` and `Group=`: who it runs as. Without them a system service runs as root.
- `WorkingDirectory=`: its current directory.
- `Environment=` sets one variable. `EnvironmentFile=` reads `KEY=value` lines from a file, which is where secrets go: readable by root only, and out of git.

`Type=` says when the service counts as **started**, which matters to whatever waits for it:

- `simple` (the default): as soon as the process is forked, before the program has even been loaded;
- `exec`: once the program has been executed, so a wrong path fails the start itself;
- `notify`: when the program tells systemd it is ready (`sd_notify`), for instance after the weights are loaded;
- `oneshot`: when the process has *finished*: for a job that runs and exits;
- `forking`: when the started process exits, leaving behind a daemon it forked. The old style; avoid it in new units.

`Restart=`, `RestartSec=` and `TimeoutStopSec=` have their own steps further on.",
        )
        .task(
            "**Read a real one.** This app is a systemd service on your own server. Over ssh, print its unit:

```bash
systemctl cat this-is-giedrius-server.service
```

Among its lines you will find:

```
EnvironmentFile=/etc/this-is-giedrius-server.env
EnvironmentFile=-/etc/this-is-giedrius-access.env
ExecStart=/opt/this-is-giedrius/this-is-giedrius-server
Restart=always
RestartSec=5
```

An absolute path, no shell, and the secrets in `/etc`, not in the repository. The `-` before the second path means \"if this file does not exist, carry on without it\".

Then ask what systemd knows about it at this moment:

```bash
systemctl status this-is-giedrius-server.service
```

Find the `Loaded:` line (which file, and the word `enabled`), the `Active:` line, `Main PID:`, `Tasks:` and `Memory:`. The rest of the lesson explains each of them. Neither command needs `sudo`, and neither changes anything.",
        )
        .text(
            "`[Unit]` relates a unit to others. It keeps apart two questions that are easy to mix up: *must the other unit be started too?* and *which of the two goes first?*

- `Wants=db.service`: starting this unit also starts `db.service`. If the database fails, this unit carries on without it.
- `Requires=db.service`: the same, but bound: if the database is later stopped, this unit is stopped with it. And if the database fails to start *and this unit is ordered after it*, this unit is not started: \"Dependency failed\".
- `After=db.service`: **order only**. If both units are being started, this one waits until the other's start has ended, well or badly. It starts nothing: if nothing pulls `db.service` in, `After=` has no effect at all.

Without `After=`, units started together are started **at the same moment**, in parallel. So `Requires=` alone cannot hold a unit back: by the time the database has failed, the unit is already running. You nearly always write a pair: `Requires=` with `After=`, or `Wants=` with `After=`.

What \"the start has ended\" means is set by the other unit's `Type=`. After a `Type=simple` database, it means only that a process was forked. After a `Type=notify` one, it means the database said it is ready. That is what `Type=` buys everyone downstream.

The usual example is the network. `network-online.target` is reached when the machine has a configured address, but nothing waits for it unless it asks. Your server's unit asks, with both halves:

```
Wants=network-online.target tailscaled.service
After=network-online.target tailscaled.service
```",
        )
        .figure(
            fig("sd-order"),
            "Three lines of model.service and the units they name. The database needs 2 s to be ready, the exporter 3 s. Predict first: with After= alone on db.service, is the database started? Set it, press start, and see. Then try each line and each thing that can go wrong.",
        )
        .goal(
            "guard",
            "Write the dependencies of `model.service`. It must wait for the database and must not be started when the database fails. The exporter must be started along with it, but the model server must be started when the exporter fails, and must keep running when someone stops the exporter later.",
            fig("sd-order"),
            "ordered=1&guarded=1&pulled=1&spared=1",
            "`Requires=db.service` with `After=db.service`, and `Wants=exporter.service`.

For the database both halves are needed. `After=` alone starts no database. `Requires=` alone starts the two at 0 s together, and the model server is up before the database has had time to fail. Together, the model server waits 2 s, and a failed database ends its start with \"Dependency failed\".

For the exporter, `Wants=` is the right strength: it is pulled in, and whatever happens to it, the model server stays. `Requires=` there would hand the exporter a kill switch: stop it, and the server stops too. `After=exporter.service` is allowed but costs time: the model server would wait 3 s for a unit it does not need.

Which of two units starts first is decided by `After=` and `Before=` and by nothing else. Without them, the answer is \"both, at once\".",
        )
        .hint("Give db.service both halves, a pull-in and an order. The exporter needs the weaker pull-in. Run each of the four cases to check.")
        .text(
            "A unit has two separate properties: whether it is **running** now, and whether it is **enabled**, which means started at boot.

- `sudo systemctl start model`: now. It lasts until a stop or the next reboot.
- `sudo systemctl enable model`: at every boot. It does not start it now.
- `sudo systemctl enable --now model`: both.

`enable` reads `[Install]`. `WantedBy=multi-user.target` makes it create one symbolic link, and nothing more. On your server the app's link is

```
/etc/systemd/system/multi-user.target.wants/this-is-giedrius-server.service
```

pointing at the unit file. That directory *is* the list of what `multi-user.target` wants: the same `Wants=` as before, written as a link. At boot systemd starts the target and with it everything linked there. `disable` removes the link.

The other commands of every day:

- `systemctl status model`: its state, PID, memory and last ten log lines;
- `sudo systemctl stop model` and `sudo systemctl restart model` (a stop, then a start);
- `sudo systemctl reload model`: ask the service to reread its configuration without stopping. It works only if the unit defines `ExecReload=`;
- `systemctl cat model`: the unit as systemd sees it, overrides included;
- `sudo systemctl daemon-reload`: systemd keeps units in memory. After you edit a unit file by hand, this makes it read them again. Without it, `restart` runs the old definition;
- `sudo systemctl edit model`: opens an editor on a **drop-in**, `/etc/systemd/system/model.service.d/override.conf`, whose lines override the unit's, and reloads for you. This is how to change a unit that a package installed, so that an upgrade does not undo it;
- `systemctl list-units --failed`: every unit in the failed state;
- `systemctl is-active model` and `systemctl is-enabled model`: one word and an exit status, for scripts.",
        )
        .text(
            "`systemctl stop` does what the schedulers in the processes lesson do to a job: it asks first, then forces.

1. systemd sends **SIGTERM** to the service. `KillSignal=` picks another signal, such as SIGINT.
2. It waits up to `TimeoutStopSec=` for the service's processes to exit. The default is 90 s.
3. Whatever is still there gets **SIGKILL**, which cannot be caught.

The signals go to every process of the unit, not only the first one, so a server's worker processes are not left behind. (systemd knows which they are because each service has its own cgroup. More on that below.)

A program that handles SIGTERM, by finishing the request in hand and exiting, stops in milliseconds and its unit ends `inactive`. One that ignores SIGTERM costs the whole timeout, every time, and ends like this:

```
     Active: failed (Result: timeout)
   Main PID: 2211 (code=killed, signal=KILL)
```

`restart` is a stop and then a start, so every deploy pays the same wait. So does a reboot, which stops every unit this way.",
        )
        .number(
            "stopwait",
            "A deploy script restarts three services with one `systemctl restart` after another, and each call waits until the old process is gone. `api` exits 2 s after SIGTERM. `model` has `TimeoutStopSec=30` and would need 45 s to drain its queue. `worker` ignores SIGTERM and has no `TimeoutStopSec=` line. How many seconds does the script spend waiting for the three old processes to go?",
            122.0,
            "s",
            "2 + 30 + 90 = 122 s. `api` is gone as soon as it exits: the timeout is a limit, not a delay. `model` gets SIGKILL at 30 s, with 15 s of its queue undone: `TimeoutStopSec=` must be longer than the longest clean shutdown you intend to allow. `worker` has the default of 90 s and uses all of it.

Most of the two minutes is one process that does not listen. The cure is in the program, a SIGTERM handler, not in a shorter timeout.",
        )
        .hint("A stop takes as long as the process needs, but never longer than the timeout. What is the timeout when the unit does not set one?")
        .text(
            "A process that ends by itself, not through `systemctl stop`, has ended in one of two ways, and the `Main PID` line of `systemctl status` says which:

```
   Main PID: 2211 (code=exited, status=0/SUCCESS)
   Main PID: 2211 (code=exited, status=1/FAILURE)
   Main PID: 2211 (code=killed, signal=KILL)
```

`code=exited` means the program returned, with that exit status. `code=killed` means a signal ended it. A shell folds the two into one number, 128 + 9 = 137 for SIGKILL; systemd keeps them apart.

`Restart=` decides what systemd does next:

- `no` (the default): nothing. The unit ends `inactive` after status 0 and `failed` after anything else.
- `on-failure`: start it again after a non-zero exit status, a death by signal or a timeout. A clean exit stays down. SIGTERM, SIGINT, SIGHUP and SIGPIPE count as clean.
- `always`: start it again, whatever the reason.

None of them overrules you: after `systemctl stop` the service stays stopped.

Before the new start systemd waits `RestartSec=`, 100 ms unless you set it. During the wait the unit is neither up nor failed:

```
     Active: activating (auto-restart) (Result: exit-code)
```

The kernel's OOM killer ends a process with SIGKILL, so the `Main PID` line cannot tell it from a `kill -9`. The `Active` line can: it says `Result: oom-kill`.",
        )
        .goal(
            "policy",
            "This service has `Restart=no`. Choose settings so that it comes back after a crash but stays down after a clean exit, and show both: make the process exit with status 1, then with status 0.",
            fig("sd-restart"),
            "revived=1&rested=1",
            "`Restart=on-failure`. After `exit 1` the unit passes through `activating (auto-restart)` and a new process is running `RestartSec` later. After `exit 0` it is `inactive (dead)` and stays so.

`always` brings it back after status 0 as well. That is right for a server, which has no good reason to exit: it is what this app's unit uses. It is wrong for a worker that exits 0 to say \"the queue is empty, I am done\".

Press **OOM kill** with `on-failure` too. The service comes back, and a process that needed more memory than the machine has will need it again. A restart policy keeps a service up through accidents. It does not repair a cause.",
        )
        .hint("Three settings of Restart=. One of them tells a clean exit from a failure.")
        .text(
            "A service that dies the moment it starts, because of a typo in a path or a weights file that is not there, would be restarted ten times a second for ever. So systemd counts **starts**. By default a unit may be started `StartLimitBurst=5` times within `StartLimitIntervalSec=10s` (both are `[Unit]` settings). The window opens at a start. A start that would be the sixth inside the window is refused, the unit is left `failed`, and its log says:

```
model.service: Start request repeated too quickly.
```

After that nothing restarts it. Fix the cause, then clear the count and start it yourself:

```bash
sudo systemctl reset-failed model
```

```bash
sudo systemctl start model
```

Notice what the limit measures: starts per window, not crashes. With 100 ms between restarts, five starts take under half a second and the sixth is refused. With `RestartSec=3` the starts come at 0, 3, 6 and 9 s: four in the window. The next, at 12 s, is more than 10 s after the window opened, so it opens a new one.

> The times here are exact. A real systemd is a little late with each restart, about a quarter of a second when it was measured on your server. That changes no outcome in this lesson.",
        )
        .goal(
            "survive",
            "This service has `Restart=on-failure` and the default limit. Press **crash loop**: now the process dies the instant it starts, every time, and the start limit ends the loop. Change one setting so that systemd is still restarting it 30 s later.",
            fig("sd-restart").set("restart", "on-failure"),
            "looping=1",
            "`RestartSec=3s` or `5s`. Then fewer than five starts fall in any 10 s window, the count never reaches the limit, and the loop goes on. Raising `StartLimitBurst=` as far as the slider goes does not do it: at one start a second, even seven fit in the window.

Your app's unit makes this choice on purpose:

```
# The tailnet address may not exist yet at boot: try again.
Restart=always
RestartSec=5
```

Starts 5 s apart can never be five in 10 s, so the server keeps trying until the address is there. The price is that a truly broken binary also loops for ever, quietly. `systemctl status` then shows `activating (auto-restart)`, and `systemctl show model -p NRestarts` counts the restarts.

`StartLimitIntervalSec=0` switches the limit off altogether.",
        )
        .hint("The limit counts starts inside a window of 10 s. Space the starts out.")
        .number(
            "loop",
            "A worker's unit has `Restart=on-failure` and `RestartSec=4`, with the default limit of 5 starts in 10 s. A bad deploy makes it crash the instant it starts. Take every restart to come exactly 4 s after the crash. How many times is the worker started in the first 30 seconds?",
            8.0,
            "starts",
            "Eight: at 0, 4, 8, 12, 16, 20, 24 and 28 s. The limit is never reached. The first window opens at 0 s and sees three starts (0, 4, 8). The start at 12 s comes more than 10 s after that window opened, so it opens a new one, which again sees three.

The tempting answer is 5, \"then systemd gives up\". It gives up only on a loop that is fast enough: with `RestartSec=1` the starts come at 0, 1, 2, 3 and 4 s, and the sixth, at 5 s, is refused. A slow crash loop is not caught by the limit. You catch it yourself, in `systemctl status` and the journal, or with an alert on the restart count.",
        )
        .hint("Write down the time of each start. Then check each against the window: at most 5 starts within 10 s of the window's first one.")
        .choice(
            "status",
            "After a deploy, `systemctl status model` shows:

```
     Active: failed (Result: exit-code)
    Process: 2291 ExecStart=/srv/model/.venv/bin/uvicorn serve:app (code=exited, status=203/EXEC)
   Main PID: 2291 (code=exited, status=203/EXEC)
```

What happened?",
            &[
                "uvicorn started, found a problem in serve.py and returned exit status 203.",
                "systemd could not execute /srv/model/.venv/bin/uvicorn: the file is missing, is not executable, or its first line names an interpreter that is not there.",
                "The process was killed by signal 203.",
                "The start limit was reached: 203 counts the starts.",
            ],
            1,
            "Statuses from 200 up are systemd's own. The child it forks sets them when a step fails *before* your program runs, and the name after the slash is the step: `203/EXEC` could not execute the file, `200/CHDIR` could not enter `WorkingDirectory=`, `217/USER` could not become `User=`. Your program never ran, so it cannot have returned anything, and a signal would read `code=killed`.

With a virtualenv the usual cause is the third one. The scripts in `.venv/bin` begin with `#!` and the absolute path of the Python they were installed with. Move or rebuild the environment and that path is gone: the kernel reports \"No such file or directory\" for a file you can plainly see. The journal has the line: `Failed at step EXEC spawning /srv/model/.venv/bin/uvicorn: No such file or directory`.

`Type=exec` earns its keep here: `systemctl start` itself reports the failure. With `Type=simple` it says nothing, and the unit fails a moment later.",
        )
        .text(
            r#"Where did the service's output go? It needs no log file. systemd connects its stdout and stderr to **journald**, which stores every line with what it knows about it: the unit, the PID, the time, a priority. You read it with `journalctl`:

- `journalctl -u model`: everything from the unit, oldest first;
- `journalctl -u model -n 50`: the last 50 lines;
- `journalctl -u model -f`: follow, printing new lines as they arrive;
- `journalctl -u model --since "10 min ago"`: also `--since today`, or a time such as `--since 14:00`;
- `journalctl -u model -p err`: priority `err` and worse;
- `journalctl -u model -b`: since this boot;
- `journalctl -k`: the kernel's messages. This is where an OOM kill is recorded, with the name of the process and how much memory it held;
- `journalctl -u model -o json`: one JSON object per line, with every field.

The filters combine. `-u` also shows what systemd itself said about the unit: started, exited, failed.

Priorities are syslog's, from 0 (`emerg`) to 7 (`debug`): `err` is 3, `warning` 4, `notice` 5, `info` 6. A plain line on stdout **or stderr** is stored as `info`. So `-p err` will not find a Python traceback unless the program marks its lines: with a logging handler that writes to the journal, or by starting a line with `<3>`, which journald reads as priority 3 and removes.

Why not write your own log file? Because then rotation, a full disk, file permissions and the format of the timestamps are yours to get right, and the lines a service prints while it crashes at start-up, before its logging is set up, are the ones you lose. Print to stdout and let journald keep, rotate and index.

> As an ordinary user you see only your own lines. For system units use `sudo journalctl`, or join the group `adm` or `systemd-journal`."#,
        )
        .word(
            "follow",
            "You are about to restart `model.service` in one tmux pane. Write the command for the other pane that prints the unit's log lines as they arrive.",
            &[
                "journalctl -u model -f",
                "journalctl -f -u model",
                "journalctl -fu model",
                "journalctl -u model --follow",
                "journalctl --follow -u model",
                "journalctl -u model.service -f",
                "journalctl -f -u model.service",
                "journalctl -fu model.service",
                "journalctl -u model.service --follow",
                "journalctl --follow -u model.service",
                "sudo journalctl -u model -f",
                "sudo journalctl -f -u model",
                "sudo journalctl -fu model",
                "sudo journalctl -u model --follow",
                "sudo journalctl --follow -u model",
                "sudo journalctl -u model.service -f",
                "sudo journalctl -f -u model.service",
                "sudo journalctl -fu model.service",
                "sudo journalctl -u model.service --follow",
                "sudo journalctl --follow -u model.service",
            ],
            "`-u model` picks the unit and `-f` follows, as `tail -f` does for a file. It first prints the last ten lines, then waits. `Ctrl-C` ends it. With `-n 0` in front of `-f` it starts empty, which is handy when only the next start interests you.",
        )
        .hint("One option names the unit, one follows.")
        .goal(
            "cause",
            "It is 14:05 and `model.service` has just failed. The journal holds 12 lines from three units. Filter until exactly one line is printed: the one that says why.",
            fig("sd-journal"),
            "shown=1&cause=1",
            r#"`journalctl -u model -p err --since "10 min ago"` (an hour ago works too). Each filter removes a different kind of noise. `-u model` drops the other units: the exporter's errors are loud, but they are a consequence. `-p err` drops the routine lines. `--since` drops this morning's error, which has nothing to do with the failure.

Look at the two lines systemd wrote about the unit, at `notice` and `warning`. They say *that* the process died and how: `status=1/FAILURE`. Only the program's own line says *why*, and `-p err` found it because the program marked it as an error.

In practice start wide and narrow down. `systemctl status model` prints the last ten lines of the unit, and that is often enough."#,
        )
        .hint("Three kinds of noise: other units, routine lines, old lines. One filter for each.")
        .text(
            r#"A job on a schedule, a nightly retrain or a sync every quarter of an hour, used to be a line in cron. With systemd it is two units of the same name: a `.service` that does the work once, and a `.timer` that starts it.

`/etc/systemd/system/retrain.service`:

```
[Unit]
Description=Retrain the model

[Service]
Type=oneshot
User=model
ExecStart=/srv/model/.venv/bin/python /srv/model/retrain.py
```

`/etc/systemd/system/retrain.timer`:

```
[Unit]
Description=Retrain every night

[Timer]
OnCalendar=daily
Persistent=true

[Install]
WantedBy=timers.target
```

You enable the *timer*, not the service: `sudo systemctl enable --now retrain.timer`. What you gain over cron: the job's output is in the journal, a failed run shows in `systemctl list-units --failed`, the job can carry limits like any service, and a run that is still going is not started a second time.

`OnCalendar=` takes `weekday year-month-day hour:minute:second`. Parts may be left out, `*` means every, `a..b` is a range, `a,b` a list, and `a/n` means "from a, every n":

- `daily` is `*-*-* 00:00:00`, and `hourly` is `*-*-* *:00:00`;
- `Mon..Fri 08:00` is 08:00 on working days;
- `*:0/15` is minutes 0, 15, 30 and 45 of every hour.

Check an expression before you trust it:

```bash
systemd-analyze calendar "Mon..Fri 08:00"
```

```
  Original form: Mon..Fri 08:00
Normalized form: Mon..Fri *-*-* 08:00:00
    Next elapse: Wed 2026-12-09 08:00:00 UTC
       From now: 13h left
```

`systemctl list-timers` lists every timer with its next and its last run.

A timer fires only while the machine is up. `Persistent=true` keeps the time of the last run on disk. If a run was missed while the machine was off, the job is started once, straight after boot."#,
        )
        .goal(
            "weekdays",
            "It is Friday 11 December 2026, 23:20. A sync must run every 15 minutes, from Monday to Friday. Pick its `OnCalendar=` expression, and check what the list does over the weekend.",
            fig("sd-calendar"),
            "step=15&days=weekdays",
            "`Mon..Fri *:0/15`. After Friday 23:45 the next run is Monday 00:00. `*:0/15` alone runs through the weekend, and `Mon..Fri 08:00` runs once a day.

Now switch the machine off for the night, with and without `Persistent=true`. Two runs are missed, 23:30 and 23:45. Without `Persistent=` they are simply gone. With it, the job runs once at boot on Saturday 09:10: once, however many runs were missed, and on a Saturday, although the expression names no Saturday. A catch-up answers \"a run was missed\", not \"it is time\".

For a job every 15 minutes that hardly matters. For the nightly retrain on a machine that is sometimes off at midnight, it is the difference between a model from last night and one from last week.",
        )
        .hint("You need both a weekday part and a minute part with a step.")
        .text(
            "systemd puts every service in its own **cgroup**: a kernel group holding the service's processes and everything they fork. That is how `stop` finds every process, and how `status` prints totals for the whole service. These two lines are from this app's own status on the day this was written:

```
      Tasks: 12 (limit: 13008)
     Memory: 350.1M (peak: 2.6G)
```

The same group takes limits, as lines in `[Service]`:

- `MemoryMax=8G`: a hard ceiling on the group's memory. Going over it brings the OOM killer into this cgroup only: the service dies with `Result: oom-kill`, and the rest of the machine is untouched.
- `CPUQuota=200%`: CPU time per second of the clock, where 100% is one whole core. 200% is two cores' worth, however many threads share it.
- `TasksMax=512`: the most processes and threads it may have at once, a fence against a fork bomb or a leak of threads. A PyTorch `DataLoader` with 8 workers counts as 8 processes, plus their threads.

To watch the groups, there is a `top` with one line per cgroup:

```bash
systemd-cgtop
```

A limit and a restart policy work together. A server with a slow leak, `MemoryMax=` and `Restart=on-failure` is killed at its ceiling and is back in seconds. Without the limit it takes the machine's memory first, and the OOM killer then picks a victim among everything that runs.

Limits on a cgroup, together with namespaces, are what a container is made of. That is the next lesson.",
        )
        .number(
            "quota",
            "A batch worker on a 4-core machine may use at most one and a half cores, however many threads it starts. What number goes into `CPUQuota=…%`?",
            150.0,
            "%",
            "`CPUQuota=150%`. The percentage is of **one core**, not of the machine, so the number of cores does not enter: 37.5, a share of four cores, would hold the worker to three eighths of one core.

systemd passes it to the kernel as the cgroup's `cpu.max`, which then reads `150000 100000`: in every period of 100 ms the group may run for 150 ms of CPU time, summed over all its threads. Six busy threads get a quarter of a core each. When the 150 ms are used up the whole group is held until the next period, which shows as latency and not as an error.",
        )
        .hint("100% is one whole core.")
        .text(
            "All of this has a twin that needs no root. Each user has a systemd of their own, and `systemctl --user` talks to it:

- your units go in `~/.config/systemd/user/`;
- `systemctl --user enable --now sync.timer`, `systemctl --user status sync`, `journalctl --user -u sync`;
- a user unit has no `User=` line, since it runs as you, and its `[Install]` says `WantedBy=default.target`.

Your systemd starts at your first login and stops when your last session ends, and its services stop with it: the same trap as a job in a bare ssh session. One command makes it start at boot and stay:

```bash
loginctl enable-linger
```

And for a single command there is no need for a unit file. `systemd-run` makes a unit on the spot:

```bash
systemd-run --user --scope -p MemoryMax=1G python3 preprocess.py
```

`--scope` runs the command in your terminal as usual, but in a cgroup of its own with the limit applied. It is a quick way to learn what a job does at 1 GiB before a scheduler or a container enforces that for you. Without `--scope` the command runs in the background as a service: add `--unit=prep`, and read its output with `journalctl --user -u prep`.",
        )
        .text(
            "**What you can do now**

- Write a unit file: an absolute `ExecStart=` with no shell, the `Type=` that fits, a user, an environment file, and `WantedBy=` for boot.
- Keep requirement and order apart: `Wants=` and `Requires=` pull a unit in, `After=` only orders.
- Tell running from enabled, and apply a change with `daemon-reload` or `systemctl edit`.
- Predict a stop (SIGTERM, `TimeoutStopSec=`, SIGKILL) and a restart (`Restart=`, `RestartSec=`, five starts in 10 s).
- Read why a service died from `systemctl status` (an exit status, a signal, `203/EXEC`, `oom-kill`) and find the line that explains it with `journalctl -u … -p … --since …`.
- Run a job on a schedule with a timer, cap a service's memory, CPU and tasks, and do all of it as yourself with `--user`.

Next: namespaces and cgroups, what a container is made of.",
        )
}

// The order of a start.

/// How a unit names another in its `[Unit]` section, besides `After=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pull {
    None,
    Wants,
    Requires,
}

impl Pull {
    const ALL: [Self; 3] = [Self::None, Self::Wants, Self::Requires];

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Wants => "wants",
            Self::Requires => "requires",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.key() == key)
            .unwrap_or(Self::None)
    }

    fn next(self) -> Self {
        match self {
            Self::None => Self::Wants,
            Self::Wants => Self::Requires,
            Self::Requires => Self::None,
        }
    }

    /// The line as the unit file has it, or what stands for its absence.
    fn chip(self) -> &'static str {
        match self {
            Self::None => "no Wants=",
            Self::Wants => "Wants=",
            Self::Requires => "Requires=",
        }
    }
}

/// The lines of `model.service` that name one other unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dep {
    pull: Pull,
    after: bool,
}

impl Dep {
    /// The lines in words, for the readout.
    fn told(self, unit: &str) -> String {
        match (self.pull, self.after) {
            (Pull::None, false) => format!("no line for {unit}"),
            (Pull::None, true) => format!("only After= for {unit}"),
            (pull, false) => format!("{} for {unit}", pull.chip()),
            (pull, true) => format!("{} and After= for {unit}", pull.chip()),
        }
    }
}

/// What goes wrong in a run of the order figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    Nothing,
    DbFails,
    ExporterFails,
    ExporterStopped,
}

impl Trouble {
    const ALL: [Self; 4] = [
        Self::Nothing,
        Self::DbFails,
        Self::ExporterFails,
        Self::ExporterStopped,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::DbFails => "db",
            Self::ExporterFails => "exporter",
            Self::ExporterStopped => "stop",
        }
    }

    fn told(self) -> &'static str {
        match self {
            Self::Nothing => "nothing going wrong",
            Self::DbFails => "the database failing to start",
            Self::ExporterFails => "the exporter failing to start",
            Self::ExporterStopped => "the exporter stopped by hand later",
        }
    }
}

/// Seconds the database and the exporter take to be ready (or to fail).
const DB_READY: u32 = 2;
const EXPORTER_READY: u32 = 3;

/// What became of a unit that `model.service` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Nothing pulled it in: it was not started.
    Left,
    Ready(u32),
    Failed(u32),
    /// Ready at that second, and stopped by hand later.
    Stopped(u32),
}

/// What became of `model.service`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelFate {
    /// Started at that second, and running.
    Started(u32),
    /// Not started: the unit it requires, and is ordered after, failed.
    Blocked(&'static str, u32),
    /// Started at that second, and later stopped with the exporter.
    StoppedWith(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Outcome {
    db: Fate,
    exporter: Fate,
    model: ModelFate,
}

/// What `systemctl start model` does, by systemd's rules: `Wants=` and
/// `Requires=` put the other unit's start in the same transaction;
/// `After=` makes the model's start wait for that start to end, well or
/// badly; a failed start reaches the model only through `Requires=` with
/// `After=`; and a later stop reaches it through `Requires=` alone.
fn outcome(db: Dep, exporter: Dep, trouble: Trouble) -> Outcome {
    let fate = |dep: Dep, ready: u32, fails: bool| match dep.pull {
        Pull::None => Fate::Left,
        _ if fails => Fate::Failed(ready),
        _ => Fate::Ready(ready),
    };
    let db_fate = fate(db, DB_READY, trouble == Trouble::DbFails);
    let mut exporter_fate = fate(exporter, EXPORTER_READY, trouble == Trouble::ExporterFails);
    let wait = |dep: Dep, fate: Fate| match fate {
        Fate::Ready(at) | Fate::Failed(at) if dep.after => at,
        _ => 0,
    };
    let begin = wait(db, db_fate).max(wait(exporter, exporter_fate));
    let blocks = |dep: Dep, fate: Fate| match fate {
        Fate::Failed(at) if dep.pull == Pull::Requires && dep.after => Some(at),
        _ => None,
    };
    let model = if let Some(at) = blocks(db, db_fate) {
        ModelFate::Blocked("db.service", at)
    } else if let Some(at) = blocks(exporter, exporter_fate) {
        ModelFate::Blocked("exporter.service", at)
    } else if let (Trouble::ExporterStopped, Fate::Ready(at)) = (trouble, exporter_fate) {
        exporter_fate = Fate::Stopped(at);
        if exporter.pull == Pull::Requires {
            ModelFate::StoppedWith(begin)
        } else {
            ModelFate::Started(begin)
        }
    } else {
        ModelFate::Started(begin)
    };
    Outcome {
        db: db_fate,
        exporter: exporter_fate,
        model,
    }
}

/// `model.service`'s dependencies, and what starting it does.
#[derive(Clone, Debug)]
pub struct Order {
    db: Dep,
    exporter: Dep,
    trouble: Trouble,
    /// `systemctl start model` has been run with these lines.
    ran: bool,
}

impl Order {
    /// `db` and `exporter` are `none`, `wants` or `requires`; `db_after`
    /// and `exporter_after` set `After=`; `trouble` is `db`, `exporter`
    /// or `stop`; `ran` starts it at once.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            db: Dep {
                pull: Pull::from_key(spec.text("db", "none")),
                after: spec.flag("db_after"),
            },
            exporter: Dep {
                pull: Pull::from_key(spec.text("exporter", "none")),
                after: spec.flag("exporter_after"),
            },
            trouble: Trouble::ALL
                .into_iter()
                .find(|t| t.key() == spec.text("trouble", "nothing"))
                .unwrap_or(Trouble::Nothing),
            ran: spec.flag("ran"),
        }
    }

    fn run(&self, trouble: Trouble) -> Outcome {
        outcome(self.db, self.exporter, trouble)
    }

    /// What happened in the run shown, a line for each moment.
    fn story(&self) -> Vec<String> {
        let out = self.run(self.trouble);
        let mut events: Vec<(u32, String)> = Vec::new();
        for (name, fate) in [("db", out.db), ("exporter", out.exporter)] {
            match fate {
                Fate::Left => {}
                Fate::Ready(at) | Fate::Stopped(at) => {
                    events.push((0, format!("{name} starts")));
                    events.push((at, format!("{name} is ready")));
                }
                Fate::Failed(at) => {
                    events.push((0, format!("{name} starts")));
                    events.push((at, format!("{name} fails")));
                }
            }
        }
        match out.model {
            ModelFate::Started(at) | ModelFate::StoppedWith(at) => {
                events.push((at, "model starts".to_owned()));
            }
            ModelFate::Blocked(_, at) => {
                events.push((at, "model is not started".to_owned()));
            }
        }
        events.sort_by_key(|(at, _)| *at);
        let mut lines: Vec<String> = Vec::new();
        let mut last = None;
        for (at, what) in events {
            if last == Some(at) {
                if let Some(line) = lines.last_mut() {
                    line.push_str(", ");
                    line.push_str(&what);
                }
            } else {
                lines.push(format!("{at} s: {what}"));
                last = Some(at);
            }
        }
        if matches!(out.exporter, Fate::Stopped(_)) {
            lines.push(match out.model {
                ModelFate::StoppedWith(_) => {
                    "later: exporter is stopped by hand, and model with it".to_owned()
                }
                _ => "later: exporter is stopped by hand, model runs on".to_owned(),
            });
        }
        lines
    }

    fn draw_dep(svg: &mut Svg, row: usize, name: &str, kind: &str, dep: Dep, fate: Option<Fate>) {
        let y = 76.0 + 46.0 * row as f64;
        let key = name.split('.').next().unwrap_or(name);
        let chip = |s: &mut Svg, x: f64, on: bool, text: &str| {
            s.rect(
                (x, y + 6.0, 84.0, 28.0),
                6.0,
                if on { "lf-bit lf-on" } else { "lf-bit" },
            );
            s.text(
                (x + 42.0, y + 24.0),
                if on {
                    "lf-mid lf-small lf-mono lf-on-ink"
                } else {
                    "lf-mid lf-small lf-mono lf-muted"
                },
                text,
            );
        };
        svg.hit(
            &format!("pull:{key}"),
            &format!(
                "{name}: {}. Press for the next of no line, Wants= and Requires=",
                dep.pull.chip()
            ),
            |s| chip(s, 8.0, dep.pull != Pull::None, dep.pull.chip()),
        );
        svg.hit(
            &format!("after:{key}"),
            &format!(
                "{name}: {}. Press to switch After=",
                if dep.after { "After=" } else { "no After=" }
            ),
            |s| {
                chip(
                    s,
                    96.0,
                    dep.after,
                    if dep.after { "After=" } else { "no After=" },
                );
            },
        );
        let (class, state) = match fate {
            None => ("lf-box", "inactive".to_owned()),
            Some(Fate::Left) => ("lf-box", "not pulled in: left alone".to_owned()),
            Some(Fate::Ready(at)) => ("lf-fill-good", format!("active: ready at {at} s")),
            Some(Fate::Failed(at)) => ("lf-fill-bad", format!("failed at {at} s")),
            Some(Fate::Stopped(_)) => ("lf-fill-warn", "stopped by hand later".to_owned()),
        };
        Self::draw_unit(svg, y, name, kind, class, &state);
    }

    fn draw_unit(svg: &mut Svg, y: f64, name: &str, kind: &str, class: &str, state: &str) {
        svg.arrow((184.0, y + 20.0), (208.0, y + 20.0), "lf-line");
        svg.rect((210.0, y, 182.0, 40.0), 6.0, class);
        svg.text((218.0, y + 16.0), "lf-small lf-mono lf-bold", name);
        svg.text((384.0, y + 16.0), "lf-end lf-small lf-muted", kind);
        svg.text((218.0, y + 32.0), "lf-small", state);
    }
}

impl Figure for Order {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let out = self.ran.then(|| self.run(self.trouble));
        let (class, state) = match out.map(|o| o.model) {
            None => ("lf-box", "inactive (dead): not started yet".to_owned()),
            Some(ModelFate::Started(at)) => (
                "lf-fill-good",
                format!("active (running): started at {at} s"),
            ),
            Some(ModelFate::Blocked(by, at)) => (
                "lf-fill-bad",
                format!("not started: dependency {by} failed at {at} s"),
            ),
            Some(ModelFate::StoppedWith(at)) => (
                "lf-fill-warn",
                format!("started at {at} s, then stopped with exporter.service"),
            ),
        };
        svg.rect((8.0, 6.0, 384.0, 44.0), 6.0, class);
        svg.text((18.0, 24.0), "lf-mono lf-bold", "model.service");
        svg.text(
            (382.0, 24.0),
            "lf-end lf-small lf-muted",
            "the unit you start",
        );
        svg.text((18.0, 42.0), "lf-small", &state);
        svg.text(
            (8.0, 68.0),
            "lf-small lf-muted",
            "its [Unit] lines: press to change",
        );
        svg.text((392.0, 68.0), "lf-end lf-small lf-muted", "the unit named");

        // The network: the usual pair, and reached long before.
        let y = 76.0;
        for (x, text) in [(8.0, "Wants="), (96.0, "After=")] {
            svg.rect((x, y + 6.0, 84.0, 28.0), 6.0, "lf-soft");
            svg.text((x + 42.0, y + 24.0), "lf-mid lf-small lf-mono", text);
        }
        Self::draw_unit(
            &mut svg,
            y,
            "network-online.target",
            "",
            "lf-fill-good",
            "active: reached at boot",
        );
        Self::draw_dep(
            &mut svg,
            1,
            "db.service",
            "database",
            self.db,
            out.map(|o| o.db),
        );
        Self::draw_dep(
            &mut svg,
            2,
            "exporter.service",
            "metrics",
            self.exporter,
            out.map(|o| o.exporter),
        );

        svg.text(
            (8.0, 232.0),
            "lf-small lf-muted",
            &format!("systemctl start model, with {}:", self.trouble.told()),
        );
        if self.ran {
            for (i, line) in self.story().iter().enumerate() {
                svg.text((8.0, 249.0 + 15.0 * i as f64), "lf-small", line);
            }
        } else {
            svg.text(
                (8.0, 249.0),
                "lf-small",
                "not run yet: press the button below",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let trouble = Trouble::ALL
            .iter()
            .position(|t| *t == self.trouble)
            .unwrap_or(0);
        vec![
            pick(
                "trouble",
                "What goes wrong",
                &["Nothing", "db fails", "exporter fails", "exporter stopped"],
                trouble,
            ),
            button("start", "systemctl start model", !self.ran),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(trouble) = action.picked("trouble") {
            self.trouble = Trouble::ALL[trouble.min(Trouble::ALL.len() - 1)];
            self.ran = false;
        }
        if action.pressed() == Some("start") {
            self.ran = true;
        }
        for (key, dep) in [("db", &mut self.db), ("exporter", &mut self.exporter)] {
            if action.hit("pull:") == Some(key) {
                dep.pull = dep.pull.next();
                self.ran = false;
            }
            if action.hit("after:") == Some(key) {
                dep.after = !dep.after;
                self.ran = false;
            }
        }
    }

    fn readout(&self) -> String {
        let lines = format!(
            "{} and {}",
            self.db.told("db.service"),
            self.exporter.told("exporter.service")
        );
        if !self.ran {
            return format!(
                "model.service has {lines}; it has not been started yet, with {}.",
                self.trouble.told()
            );
        }
        let out = self.run(self.trouble);
        let dep = |name: &str, fate: Fate| match fate {
            Fate::Left => format!("{name} is not started"),
            Fate::Ready(at) => format!("{name} is ready at {at} s"),
            Fate::Failed(at) => format!("{name} fails at {at} s"),
            Fate::Stopped(at) => format!("{name} is ready at {at} s and stopped by hand later"),
        };
        let model = match out.model {
            ModelFate::Started(at) => format!("is started at {at} s and runs"),
            ModelFate::Blocked(by, at) => {
                format!(
                    "is not started, because {by}, which it requires and comes after, failed at {at} s"
                )
            }
            ModelFate::StoppedWith(at) => {
                format!("is started at {at} s and later stopped together with exporter.service")
            }
        };
        format!(
            "With {lines}, and {}: {}, {}, and model.service {model}.",
            self.trouble.told(),
            dep("db.service", out.db),
            dep("exporter.service", out.exporter),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let clean = self.run(Trouble::Nothing);
        let running = |trouble: Trouble| matches!(self.run(trouble).model, ModelFate::Started(_));
        all_wanted(goal, |key, want| match key {
            // The database is ready before the model server starts.
            "ordered" => {
                (want == "1")
                    == matches!(
                        (clean.db, clean.model),
                        (Fate::Ready(ready), ModelFate::Started(at)) if at >= ready
                    )
            }
            // A database that fails keeps the model server from starting.
            "guarded" => {
                (want == "1") == matches!(self.run(Trouble::DbFails).model, ModelFate::Blocked(..))
            }
            // The exporter is started along with the model server.
            "pulled" => (want == "1") == matches!(clean.exporter, Fate::Ready(_)),
            // Whatever happens to the exporter, the model server runs.
            "spared" => {
                (want == "1")
                    == (running(Trouble::ExporterFails) && running(Trouble::ExporterStopped))
            }
            "ran" => (want == "1") == self.ran,
            "db" => want == self.db.pull.key(),
            "db_after" => (want == "1") == self.db.after,
            "exporter" => want == self.exporter.pull.key(),
            "exporter_after" => (want == "1") == self.exporter.after,
            "trouble" => want == self.trouble.key(),
            "model" => {
                self.ran
                    && want
                        == match self.run(self.trouble).model {
                            ModelFate::Started(_) => "active",
                            ModelFate::Blocked(..) => "blocked",
                            ModelFate::StoppedWith(_) => "stopped",
                        }
            }
            _ => false,
        })
    }
}

// Restarts and the start limit.

/// A time in milliseconds, as seconds: "0 s", "0.4 s", "12 s".
fn secs(ms: u32) -> String {
    if ms.is_multiple_of(1000) {
        format!("{} s", ms / 1000)
    } else {
        format!("{}.{} s", ms / 1000, (ms % 1000) / 100)
    }
}

/// A delay as it is said: "100 ms", "3 s".
fn delay(ms: u32) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        secs(ms)
    }
}

/// systemd's limit on starts: a window that opens at a start and lets
/// `burst` starts through, the one that opened it included. A start that
/// comes more than `interval` after the window opened opens a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartLimit {
    burst: u32,
    /// The window's length, in milliseconds.
    interval: u32,
    opened: Option<u32>,
    count: u32,
}

impl StartLimit {
    pub fn new(burst: u32, interval: u32) -> Self {
        Self {
            burst,
            interval,
            opened: None,
            count: 0,
        }
    }

    /// Whether a start at `now` (milliseconds) is let through. It is
    /// counted when it is.
    pub fn allow(&mut self, now: u32) -> bool {
        match self.opened {
            Some(opened) if now.saturating_sub(opened) <= self.interval => {
                if self.count < self.burst {
                    self.count += 1;
                    true
                } else {
                    false
                }
            }
            _ => {
                self.opened = Some(now);
                self.count = 1;
                true
            }
        }
    }
}

/// `Restart=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    No,
    OnFailure,
    Always,
}

impl Policy {
    const ALL: [Self; 3] = [Self::No, Self::OnFailure, Self::Always];

    fn key(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::OnFailure => "on-failure",
            Self::Always => "always",
        }
    }

    /// Whether a process that died this way is started again.
    fn restarts(self, death: Death) -> bool {
        match self {
            Self::No => false,
            Self::OnFailure => death != Death::Clean,
            Self::Always => true,
        }
    }
}

/// How a service's process ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Death {
    Clean,
    Exit1,
    Killed,
    Oom,
}

impl Death {
    const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Clean, "exit0", "exit 0"),
        (Self::Exit1, "exit1", "exit 1"),
        (Self::Killed, "kill", "kill -9"),
        (Self::Oom, "oom", "OOM kill"),
    ];

    fn short(self) -> &'static str {
        match self {
            Self::Clean => "exit 0",
            Self::Exit1 => "exit 1",
            Self::Killed => "SIGKILL",
            Self::Oom => "OOM kill",
        }
    }

    fn said(self) -> &'static str {
        match self {
            Self::Clean => "exited with status 0",
            Self::Exit1 => "exited with status 1",
            Self::Killed => "was killed by SIGKILL",
            Self::Oom => "was killed by the OOM killer",
        }
    }

    /// The bracket of the `Main PID` line.
    fn code(self) -> &'static str {
        match self {
            Self::Clean => "code=exited, status=0/SUCCESS",
            Self::Exit1 => "code=exited, status=1/FAILURE",
            Self::Killed | Self::Oom => "code=killed, signal=KILL",
        }
    }

    /// The `Result:` of the `Active` line.
    fn result(self) -> &'static str {
        match self {
            Self::Clean => "success",
            Self::Exit1 => "exit-code",
            Self::Killed => "signal",
            Self::Oom => "oom-kill",
        }
    }
}

/// What systemd did when a process ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// It has not ended.
    Running,
    /// A new start was scheduled after this many milliseconds.
    Restart(u32),
    /// It was left down.
    Down,
}

/// One life of the service's process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    number: u32,
    began: u32,
    end: Option<(u32, Death)>,
    then: Then,
}

/// What `systemctl status` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Running,
    Inactive,
    Failed,
    /// The start at this time was refused by the limit.
    Refused(u32),
    /// The crash loop is still going where the figure stops watching.
    Looping,
}

/// The choices of `RestartSec=`, in milliseconds.
const RESTART_SEC: [u32; 4] = [100, 1000, 3000, 5000];
/// `StartLimitIntervalSec=`, in milliseconds: the default.
const LIMIT_INTERVAL: u32 = 10_000;
/// How long a process has run when one of the buttons ends it.
const UPTIME: u32 = 20_000;
/// How long the figure watches a crash loop.
const HORIZON: u32 = 30_000;

/// A service whose process ends in ways the owner picks, and what
/// systemd does about it.
#[derive(Clone, Debug)]
pub struct Restarts {
    policy: Policy,
    /// Which of [`RESTART_SEC`].
    sec: usize,
    burst: u32,
    limit: StartLimit,
    runs: Vec<Run>,
    state: State,
    /// With these settings a failure was followed by a new start.
    revived: bool,
    /// With these settings a clean exit was left down.
    rested: bool,
}

impl Restarts {
    /// `restart` is `no`, `on-failure` or `always`; `sec` is `RestartSec=`
    /// in milliseconds (100, 1000, 3000 or 5000); `burst` is
    /// `StartLimitBurst=` (4 to 7: within those, no outcome hangs on a
    /// start that falls on the very edge of the window).
    pub fn new(spec: &FigureSpec) -> Self {
        let policy = Policy::ALL
            .into_iter()
            .find(|p| p.key() == spec.text("restart", "no"))
            .unwrap_or(Policy::No);
        let sec = RESTART_SEC
            .iter()
            .position(|ms| i64::from(*ms) == spec.whole("sec", 100))
            .unwrap_or(0);
        let burst = u32::try_from(spec.whole("burst", 5).clamp(4, 7)).unwrap_or(5);
        let mut me = Self {
            policy,
            sec,
            burst,
            limit: StartLimit::new(burst, LIMIT_INTERVAL),
            runs: Vec::new(),
            state: State::Running,
            revived: false,
            rested: false,
        };
        me.fresh();
        me
    }

    fn restart_sec(&self) -> u32 {
        RESTART_SEC[self.sec]
    }

    /// `systemctl reset-failed`, then `start`: a new count, a new process.
    fn fresh(&mut self) {
        self.limit = StartLimit::new(self.burst, LIMIT_INTERVAL);
        self.limit.allow(0);
        self.runs = vec![Run {
            number: 1,
            began: 0,
            end: None,
            then: Then::Running,
        }];
        self.state = State::Running;
    }

    /// The settings changed: the unit is started afresh, and what was
    /// seen under the old settings no longer counts.
    fn changed(&mut self) {
        self.revived = false;
        self.rested = false;
        self.fresh();
    }

    /// The running process ends `uptime` milliseconds after it began.
    fn die(&mut self, death: Death, uptime: u32) {
        if self.state != State::Running {
            return;
        }
        let wait = self.restart_sec();
        let again = self.policy.restarts(death);
        let Some(run) = self.runs.last_mut() else {
            return;
        };
        let at = run.began + uptime;
        run.end = Some((at, death));
        if !again {
            run.then = Then::Down;
            if death == Death::Clean {
                self.state = State::Inactive;
                self.rested = true;
            } else {
                self.state = State::Failed;
            }
            return;
        }
        run.then = Then::Restart(wait);
        let number = run.number + 1;
        let start = at + wait;
        if self.limit.allow(start) {
            self.runs.push(Run {
                number,
                began: start,
                end: None,
                then: Then::Running,
            });
            if death != Death::Clean {
                self.revived = true;
            }
        } else {
            self.state = State::Refused(start);
        }
    }

    /// A process that dies the instant it starts, every time, from a
    /// fresh start: until systemd gives up or the figure stops watching.
    fn crash_loop(&mut self) {
        self.fresh();
        loop {
            self.die(Death::Exit1, 0);
            if self.state != State::Running {
                break;
            }
            if let Some(run) = self.runs.last_mut()
                && run.began >= HORIZON
            {
                // Still going: this one dies as the others did.
                run.end = Some((run.began, Death::Exit1));
                run.then = Then::Restart(RESTART_SEC[self.sec]);
                self.state = State::Looping;
                break;
            }
        }
    }

    fn last_death(&self) -> Option<(u32, Death)> {
        self.runs.iter().rev().find_map(|run| run.end)
    }

    fn pid(run: &Run) -> u32 {
        4242 + 13 * (run.number - 1)
    }

    /// The `Active:` line of `systemctl status`.
    fn active(&self) -> String {
        let result = self.last_death().map_or("success", |(_, d)| d.result());
        match self.state {
            State::Running => "Active: active (running)".to_owned(),
            State::Inactive => "Active: inactive (dead)".to_owned(),
            State::Failed | State::Refused(_) => format!("Active: failed (Result: {result})"),
            State::Looping => {
                format!("Active: activating (auto-restart) (Result: {result})")
            }
        }
    }

    /// The `Main PID:` line of `systemctl status`.
    fn main_pid(&self) -> String {
        match self.runs.last() {
            Some(run) => match run.end {
                Some((_, death)) => format!("Main PID: {} ({})", Self::pid(run), death.code()),
                None => format!("Main PID: {} (uvicorn)", Self::pid(run)),
            },
            None => "Main PID: none".to_owned(),
        }
    }

    fn settings(&self) -> String {
        format!(
            "Restart={}, RestartSec={} and at most {} starts in 10 s",
            self.policy.key(),
            delay(self.restart_sec()).replace(' ', ""),
            self.burst
        )
    }

    fn draw_runs(&self, svg: &mut Svg) {
        for (x, head) in [
            (10.0, "start"),
            (52.0, "began"),
            (112.0, "ended"),
            (172.0, "how"),
            (250.0, "then systemd"),
        ] {
            svg.text((x, 76.0), "lf-small lf-muted", head);
        }
        svg.line((8.0, 81.0), (392.0, 81.0), "lf-rule");
        let refused = matches!(self.state, State::Refused(_));
        // Seven rows: the newest runs, with a row for those left out and
        // one for a start that was refused.
        let room = if refused { 6 } else { 7 };
        let skipped = if self.runs.len() > room {
            self.runs.len() - (room - 1)
        } else {
            0
        };
        let mut row = 0.0;
        let mut y = || {
            row += 1.0;
            78.0 + 18.0 * row
        };
        if skipped > 0 {
            svg.text(
                (10.0, y()),
                "lf-small lf-muted",
                &format!("… {} before these", counted(skipped, "start", "starts")),
            );
        }
        for run in self.runs.iter().skip(skipped) {
            let y = y();
            svg.text((10.0, y), "lf-small lf-bold", &run.number.to_string());
            svg.text((52.0, y), "lf-small", &secs(run.began));
            match run.end {
                Some((at, death)) => {
                    svg.text((112.0, y), "lf-small", &secs(at));
                    svg.text(
                        (172.0, y),
                        if death == Death::Clean {
                            "lf-small"
                        } else {
                            "lf-small lf-bad"
                        },
                        death.short(),
                    );
                }
                None => {
                    svg.text((172.0, y), "lf-small lf-good", "still running");
                }
            }
            match run.then {
                Then::Running => {}
                Then::Restart(wait) => {
                    svg.text(
                        (250.0, y),
                        "lf-small",
                        &format!("restart in {}", delay(wait)),
                    );
                }
                Then::Down => {
                    svg.text((250.0, y), "lf-small", "leaves it down");
                }
            }
        }
        if let State::Refused(at) = self.state {
            let y = y();
            svg.text((10.0, y), "lf-small lf-bold lf-bad", "no");
            svg.text((52.0, y), "lf-small", &secs(at));
            svg.text(
                (112.0, y),
                "lf-small lf-bad",
                &format!("start refused: {} in 10 s already", self.burst),
            );
        }
    }
}

impl Figure for Restarts {
    fn size(&self) -> (u32, u32) {
        (400, 314)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-mono lf-bold",
            &format!(
                "Restart={}  RestartSec={}",
                self.policy.key(),
                delay(self.restart_sec()).replace(' ', "")
            ),
        );
        svg.text(
            (8.0, 30.0),
            "lf-small lf-mono lf-bold",
            &format!("StartLimitBurst={}  StartLimitIntervalSec=10s", self.burst),
        );
        // The window of the start limit, a slot for each start it allows.
        let opened = self.limit.opened.unwrap_or(0);
        svg.text(
            (8.0, 54.0),
            "lf-small",
            &format!(
                "window opened at {}: {} of {} used",
                secs(opened),
                counted(self.limit.count as usize, "start", "starts"),
                self.burst
            ),
        );
        for slot in 0..self.burst {
            let x = 392.0 - 17.0 * f64::from(self.burst - slot);
            svg.rect(
                (x, 42.0, 14.0, 16.0),
                3.0,
                if slot < self.limit.count {
                    "lf-on"
                } else {
                    "lf-box"
                },
            );
        }
        self.draw_runs(&mut svg);

        let alive = self.state == State::Running;
        svg.text(
            (8.0, 220.0),
            "lf-small lf-muted",
            if alive {
                "after 20 s of running, the process ends by:"
            } else {
                "nothing is running: start again, or run the crash loop"
            },
        );
        let mut x = 8.0;
        for (_, key, label) in Death::ALL {
            svg.hit(
                &format!("die:{key}"),
                &format!("End the process: {label}"),
                |s| {
                    s.rect(
                        (x, 226.0, 72.0, 28.0),
                        6.0,
                        if alive { "lf-bit" } else { "lf-box" },
                    );
                    s.text(
                        (x + 36.0, 244.0),
                        if alive {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-muted"
                        },
                        label,
                    );
                },
            );
            x += 78.0;
        }
        svg.hit(
            "loop",
            "Crash loop: from a fresh start, the process dies at once, every time",
            |s| {
                s.rect((x, 226.0, 72.0, 28.0), 6.0, "lf-bit");
                s.text((x + 36.0, 244.0), "lf-mid lf-small", "crash loop");
            },
        );

        let colour = match self.state {
            State::Running => "lf-good",
            State::Inactive => "lf-muted",
            State::Failed | State::Refused(_) => "lf-bad",
            State::Looping => "lf-warn",
        };
        svg.text(
            (8.0, 274.0),
            &format!("lf-small lf-mono lf-bold {colour}"),
            &self.active(),
        );
        svg.text((8.0, 290.0), "lf-small lf-mono", &self.main_pid());
        if matches!(self.state, State::Refused(_)) {
            svg.text(
                (8.0, 306.0),
                "lf-small lf-mono",
                "model.service: Start request repeated too quickly.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let policy = Policy::ALL
            .iter()
            .position(|p| *p == self.policy)
            .unwrap_or(0);
        vec![
            pick(
                "restart",
                "Restart=",
                &["no", "on-failure", "always"],
                policy,
            ),
            pick("sec", "RestartSec=", &["100ms", "1s", "3s", "5s"], self.sec),
            slider(
                "burst",
                "StartLimitBurst=",
                (4.0, 7.0, 1.0),
                f64::from(self.burst),
                format!("{} starts in 10 s", self.burst),
            ),
            button("again", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(policy) = action.picked("restart") {
            self.policy = Policy::ALL[policy.min(Policy::ALL.len() - 1)];
            self.changed();
        }
        if let Some(sec) = action.picked("sec") {
            self.sec = sec.min(RESTART_SEC.len() - 1);
            self.changed();
        }
        if let Some(burst) = action.set("burst") {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let burst = if burst.is_nan() {
                5
            } else {
                burst.round().clamp(4.0, 7.0) as u32
            };
            if burst != self.burst {
                self.burst = burst;
                self.changed();
            }
        }
        if action.pressed() == Some("again") {
            self.fresh();
        }
        if let Some(key) = action.hit("die:")
            && let Some((death, ..)) = Death::ALL.into_iter().find(|(_, k, _)| *k == key)
        {
            self.die(death, UPTIME);
        }
        if action.hit("loop") == Some("") {
            self.crash_loop();
        }
    }

    fn readout(&self) -> String {
        let settings = self.settings();
        let starts = counted(self.runs.len(), "start", "starts");
        let last = self
            .last_death()
            .map(|(at, death)| format!("the process {} at {}", death.said(), secs(at)));
        match (self.state, last) {
            (State::Running, None) => {
                format!("{settings}: the service is active (running), on its first start.")
            }
            (State::Running, Some(last)) => format!(
                "{settings}: {last}, systemd started it again {} later, and the service is active (running) after {starts}.",
                delay(self.restart_sec())
            ),
            (State::Inactive, Some(last)) => {
                format!("{settings}: {last} and systemd left it down, inactive (dead).")
            }
            (State::Failed, Some(last)) => {
                format!("{settings}: {last} and systemd left it down, failed.")
            }
            (State::Refused(at), _) => format!(
                "{settings}: the process crashed at once on each of {starts}, the next start, at {}, was refused because the window was full, and the unit is left failed.",
                secs(at)
            ),
            (State::Looping, _) => format!(
                "{settings}: the process crashes at once every time, and after {} systemd is still restarting it, {starts} so far, because the limit is never reached.",
                secs(HORIZON)
            ),
            (State::Inactive | State::Failed, None) => {
                format!("{settings}: the service is down.")
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "revived" => (want == "1") == self.revived,
            "rested" => (want == "1") == self.rested,
            "looping" => (want == "1") == (self.state == State::Looping),
            "state" => {
                want == match self.state {
                    State::Running => "running",
                    State::Inactive => "inactive",
                    State::Failed => "failed",
                    State::Refused(_) => "refused",
                    State::Looping => "looping",
                }
            }
            "starts" => want.parse() == Ok(self.runs.len()),
            "restart" => want == self.policy.key(),
            "sec" => want.parse() == Ok(self.restart_sec()),
            "burst" => want.parse() == Ok(self.burst),
            _ => false,
        })
    }
}

// A timer's calendar.

/// Minutes since 1970-01-01 00:00.
type Stamp = i64;

const DAY: i64 = 24 * 60;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Days since 1970-01-01 of a date of the Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year, month and day of a count of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The day of the week of a count of days: 0 is Monday.
fn weekday(days: i64) -> usize {
    // 1970-01-01 was a Thursday.
    usize::try_from((days + 3).rem_euclid(7)).unwrap_or(0)
}

fn stamp(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Stamp {
    days_from_civil(year, month, day) * DAY + hour * 60 + minute
}

/// A moment as `systemd-analyze calendar` writes it, without the seconds:
/// "Sat 2026-12-12 00:00".
fn moment(at: Stamp) -> String {
    let days = at.div_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    let minute = at.rem_euclid(DAY);
    format!(
        "{} {year}-{month:02}-{day:02} {:02}:{:02}",
        WEEKDAYS[weekday(days)],
        minute / 60,
        minute % 60
    )
}

/// A moment within the week at hand: "Sat 09:10".
fn brief(at: Stamp) -> String {
    let minute = at.rem_euclid(DAY);
    format!(
        "{} {:02}:{:02}",
        WEEKDAYS[weekday(at.div_euclid(DAY))],
        minute / 60,
        minute % 60
    )
}

/// A stretch of minutes: "10 min", "8 h 40 min", "2 d 8 h".
fn stretch(minutes: i64) -> String {
    let (days, hours, mins) = (minutes / DAY, minutes % DAY / 60, minutes % 60);
    match (days, hours, mins) {
        (0, 0, m) => format!("{m} min"),
        (0, h, 0) => format!("{h} h"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, 0, _) => format!("{d} d"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

/// An `OnCalendar=` expression: which days, and which minutes of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct When {
    /// As it is written in the timer.
    text: &'static str,
    /// As `systemd-analyze calendar` normalises it.
    normal: &'static str,
    means: &'static str,
    /// The days of the week it holds on: bit 0 is Monday.
    days: u8,
    /// The day of the month, when it names one.
    dom: Option<i64>,
    /// The hour, or every hour.
    hour: Option<i64>,
    /// Minute 0 and every `step` minutes after it, or minute 0 alone.
    step: Option<i64>,
}

const EVERY_DAY: u8 = 0b111_1111;
const WORKING_DAYS: u8 = 0b001_1111;
const SUNDAY: u8 = 0b100_0000;

const EXPRESSIONS: [When; 6] = [
    When {
        text: "daily",
        normal: "*-*-* 00:00:00",
        means: "every day at midnight",
        days: EVERY_DAY,
        dom: None,
        hour: Some(0),
        step: None,
    },
    When {
        text: "Mon..Fri 08:00",
        normal: "Mon..Fri *-*-* 08:00:00",
        means: "at 08:00, Monday to Friday",
        days: WORKING_DAYS,
        dom: None,
        hour: Some(8),
        step: None,
    },
    When {
        text: "*:0/15",
        normal: "*-*-* *:00/15:00",
        means: "every 15 minutes, every day",
        days: EVERY_DAY,
        dom: None,
        hour: None,
        step: Some(15),
    },
    When {
        text: "Mon..Fri *:0/15",
        normal: "Mon..Fri *-*-* *:00/15:00",
        means: "every 15 minutes, Monday to Friday",
        days: WORKING_DAYS,
        dom: None,
        hour: None,
        step: Some(15),
    },
    When {
        text: "Sun 03:00",
        normal: "Sun *-*-* 03:00:00",
        means: "on Sundays at 03:00",
        days: SUNDAY,
        dom: None,
        hour: Some(3),
        step: None,
    },
    When {
        text: "*-*-01 03:00",
        normal: "*-*-01 03:00:00",
        means: "on the first of each month at 03:00",
        days: EVERY_DAY,
        dom: Some(1),
        hour: Some(3),
        step: None,
    },
];

impl When {
    fn on(&self, days: i64) -> bool {
        self.days >> weekday(days) & 1 == 1
            && self.dom.is_none_or(|dom| civil_from_days(days).2 == dom)
    }

    /// The first time it elapses after `after`.
    fn next(&self, after: Stamp) -> Stamp {
        let first = after.div_euclid(DAY);
        let hours = self.hour.map_or(0..24, |hour| hour..hour + 1);
        let step = self.step.unwrap_or(60);
        // Every expression here elapses at least once a month.
        for days in first..first + 62 {
            if !self.on(days) {
                continue;
            }
            for hour in hours.clone() {
                let mut minute = 0;
                while minute < 60 {
                    let at = days * DAY + hour * 60 + minute;
                    if at > after {
                        return at;
                    }
                    minute += step;
                }
            }
        }
        after + 62 * DAY
    }

    /// The next `count` times it elapses after `after`.
    fn following(&self, after: Stamp, count: usize) -> Vec<Stamp> {
        let mut at = after;
        (0..count)
            .map(|_| {
                at = self.next(at);
                at
            })
            .collect()
    }
}

/// A line of the calendar figure's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Runs(Stamp),
    Missed(Stamp),
    /// So many more were missed than are listed.
    More(usize),
    /// The machine boots, having missed so many runs; whether the job
    /// then runs once to catch up.
    Boot {
        at: Stamp,
        missed: usize,
        catch_up: bool,
    },
}

/// The next runs of a timer, with the machine up or switched off for a
/// night.
#[derive(Clone, Debug)]
pub struct Calendar {
    /// Which of [`EXPRESSIONS`].
    expr: usize,
    off: bool,
    persistent: bool,
}

impl Calendar {
    /// `expr` is the expression's place in the list (0 to 5); `off`
    /// switches the machine off for the night; `persistent` sets
    /// `Persistent=true`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            expr: usize::try_from(spec.whole("expr", 0))
                .unwrap_or(0)
                .min(EXPRESSIONS.len() - 1),
            off: spec.flag("off"),
            persistent: spec.flag("persistent"),
        }
    }

    /// Friday 11 December 2026, 23:20.
    fn now() -> Stamp {
        stamp(2026, 12, 11, 23, 20)
    }

    /// The machine is off from Friday 23:25 until Saturday 09:10.
    fn outage() -> (Stamp, Stamp) {
        (stamp(2026, 12, 11, 23, 25), stamp(2026, 12, 12, 9, 10))
    }

    fn when(&self) -> &'static When {
        &EXPRESSIONS[self.expr]
    }

    /// The runs that fall while the machine is off.
    fn missed(&self) -> Vec<Stamp> {
        if !self.off {
            return Vec::new();
        }
        let (from, to) = Self::outage();
        let mut missed = Vec::new();
        let mut at = self.when().next(from - 1);
        while at < to {
            missed.push(at);
            at = self.when().next(at);
        }
        missed
    }

    fn slots(&self) -> Vec<Slot> {
        let when = self.when();
        if !self.off {
            return when
                .following(Self::now(), 5)
                .into_iter()
                .map(Slot::Runs)
                .collect();
        }
        let (from, to) = Self::outage();
        let mut slots = Vec::new();
        let mut at = when.next(Self::now());
        while at < from && slots.len() < 3 {
            slots.push(Slot::Runs(at));
            at = when.next(at);
        }
        let missed = self.missed();
        slots.extend(missed.iter().take(2).map(|at| Slot::Missed(*at)));
        if missed.len() > 2 {
            slots.push(Slot::More(missed.len() - 2));
        }
        slots.push(Slot::Boot {
            at: to,
            missed: missed.len(),
            catch_up: self.persistent && !missed.is_empty(),
        });
        let mut at = to - 1;
        while slots.len() < 7 {
            at = when.next(at);
            slots.push(Slot::Runs(at));
        }
        slots
    }

    fn sum(&self) -> String {
        let missed = self.missed().len();
        let runs = counted(missed, "run", "runs");
        match (self.off, missed, self.persistent) {
            (false, ..) => "A timer fires only while the machine is up.".to_owned(),
            (true, 0, _) => "No run was due while the machine was off.".to_owned(),
            (true, _, true) => {
                format!("{runs} missed. Persistent=true: the job runs once at boot.")
            }
            (true, _, false) => {
                format!("{runs} missed and lost: without Persistent= nothing catches up.")
            }
        }
    }
}

impl Figure for Calendar {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let when = self.when();
        svg.text(
            (8.0, 18.0),
            "lf-mono lf-bold",
            &format!("OnCalendar={}", when.text),
        );
        if self.persistent {
            svg.text((392.0, 18.0), "lf-end lf-small lf-mono", "Persistent=true");
        }
        svg.text(
            (8.0, 36.0),
            "lf-small lf-muted",
            &format!("normalised: {}", when.normal),
        );
        svg.text((8.0, 54.0), "lf-small", when.means);
        svg.text(
            (8.0, 78.0),
            "lf-small lf-bold",
            &format!("now: {}", moment(Self::now())),
        );
        if self.off {
            let (from, to) = Self::outage();
            svg.text(
                (392.0, 78.0),
                "lf-end lf-small lf-bad",
                &format!("off {} to {}", brief(from), brief(to)),
            );
        }
        for (row, slot) in self.slots().into_iter().enumerate() {
            let top = 86.0 + 24.0 * row as f64;
            let base = top + 15.0;
            let (class, at, note) = match slot {
                Slot::Runs(at) => ("lf-soft", Some(at), "runs".to_owned()),
                Slot::Missed(at) => ("lf-fill-bad", Some(at), "missed: machine off".to_owned()),
                Slot::More(count) => ("lf-fill-bad", None, format!("… and {count} more missed")),
                Slot::Boot {
                    at,
                    missed,
                    catch_up,
                } => match (missed, catch_up) {
                    (0, _) => ("lf-box", Some(at), "boot: nothing was missed".to_owned()),
                    (_, true) => (
                        "lf-fill-good",
                        Some(at),
                        "boot: one catch-up run".to_owned(),
                    ),
                    (_, false) => ("lf-fill-warn", Some(at), "boot: nothing runs".to_owned()),
                },
            };
            svg.rect((8.0, top, 384.0, 21.0), 4.0, class);
            match at {
                Some(at) => {
                    svg.text((14.0, base), "lf-small lf-mono", &moment(at));
                    svg.text(
                        (156.0, base),
                        "lf-small lf-muted",
                        &format!("in {}", stretch(at - Self::now())),
                    );
                    svg.text((386.0, base), "lf-end lf-small", &note);
                }
                None => {
                    svg.text((14.0, base), "lf-small", &note);
                }
            }
        }
        svg.text((8.0, 286.0), "lf-small", &self.sum());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let texts: Vec<&str> = EXPRESSIONS.iter().map(|w| w.text).collect();
        vec![
            pick("expr", "OnCalendar=", &texts, self.expr),
            toggle("off", "Machine off Fri 23:25 to Sat 09:10", self.off),
            toggle("persistent", "Persistent=true", self.persistent),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(expr) = action.picked("expr") {
            self.expr = expr.min(EXPRESSIONS.len() - 1);
        }
        match action.pressed() {
            Some("off") => self.off = !self.off,
            Some("persistent") => self.persistent = !self.persistent,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let when = self.when();
        let next = when.next(Self::now());
        let head = format!(
            "OnCalendar={} means {}: from {} the next run is due {}, in {}",
            when.text,
            when.means,
            moment(Self::now()),
            moment(next),
            stretch(next - Self::now())
        );
        if !self.off {
            return format!("{head}.");
        }
        let (from, to) = Self::outage();
        let missed = self.missed().len();
        let tail = match (missed, self.persistent) {
            (0, _) => "no run is missed".to_owned(),
            (_, true) => format!(
                "{} missed, and Persistent=true runs the job once at boot",
                counted(missed, "run is", "runs are")
            ),
            (_, false) => format!(
                "{} missed and nothing catches up",
                counted(missed, "run is", "runs are")
            ),
        };
        format!(
            "{head}; with the machine off from {} to {}, {tail}.",
            brief(from),
            brief(to)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let when = self.when();
        let missed = self.missed().len();
        all_wanted(goal, |key, want| match key {
            "expr" => want.parse() == Ok(self.expr),
            "step" => want.parse() == Ok(when.step.unwrap_or(0)),
            "days" => {
                want == match when.days {
                    EVERY_DAY => "all",
                    WORKING_DAYS => "weekdays",
                    _ => "other",
                }
            }
            "off" => (want == "1") == self.off,
            "persistent" => (want == "1") == self.persistent,
            "missed" => want.parse() == Ok(missed),
            "catchup" => (want == "1") == (self.off && self.persistent && missed > 0),
            _ => false,
        })
    }
}

// The journal.

/// A line of the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    /// The minute of the day it was written.
    minute: u32,
    /// Which of [`UNITS`] it belongs to.
    unit: usize,
    /// Its syslog priority: 3 is `err`, 6 is `info`.
    priority: u8,
    text: &'static str,
    /// The line that explains the failure.
    cause: bool,
}

const UNITS: [&str; 3] = ["model", "db", "exporter"];

/// The journal figure's clock: 14:05.
const JOURNAL_NOW: u32 = 14 * 60 + 5;

const fn entry(hour: u32, minute: u32, unit: usize, priority: u8, text: &'static str) -> Entry {
    Entry {
        minute: hour * 60 + minute,
        unit,
        priority,
        text,
        cause: false,
    }
}

const JOURNAL: [Entry; 12] = [
    entry(9, 12, 0, 3, "request 8841 failed: client went away"),
    entry(12, 40, 1, 4, "checkpoints are coming too often"),
    entry(13, 20, 2, 4, "scrape of 127.0.0.1:8000 took 2.1 s"),
    entry(13, 31, 0, 6, "request 9120 served in 48 ms"),
    entry(13, 58, 1, 6, "checkpoint complete"),
    entry(14, 1, 0, 6, "reloading weights: v8.safetensors"),
    Entry {
        minute: 14 * 60 + 1,
        unit: 0,
        priority: 3,
        text: "cannot open v8.safetensors: no such file",
        cause: true,
    },
    entry(14, 1, 0, 5, "systemd: exited, status=1/FAILURE"),
    entry(14, 1, 0, 4, "systemd: Failed with result 'exit-code'."),
    entry(14, 2, 2, 3, "scrape failed: connection refused"),
    entry(14, 3, 1, 6, "connection closed by client"),
    entry(14, 4, 2, 3, "scrape failed: connection refused"),
];

fn priority_name(priority: u8) -> &'static str {
    match priority {
        0 => "emerg",
        1 => "alert",
        2 => "crit",
        3 => "err",
        4 => "warning",
        5 => "notice",
        6 => "info",
        _ => "debug",
    }
}

/// The choices of `-p`: nothing, `warning`, `err`, as the highest
/// priority number let through.
const PRIORITIES: [(&str, u8); 3] = [("all", 7), ("warning", 4), ("err", 3)];
/// The choices of `--since`, as minutes before now.
const SINCE: [(&str, Option<u32>); 3] = [
    ("all", None),
    ("1 hour ago", Some(60)),
    ("10 min ago", Some(10)),
];

/// A small journal, and the `journalctl` filters that cut it down.
#[derive(Clone, Debug)]
pub struct Journal {
    /// 0 for every unit, or one more than the unit's place in [`UNITS`].
    unit: usize,
    /// Which of [`PRIORITIES`].
    priority: usize,
    /// Which of [`SINCE`].
    since: usize,
}

impl Journal {
    /// `unit` is `model`, `db` or `exporter`; `prio` is `warning` or
    /// `err`; `since` is 1 (an hour ago) or 2 (ten minutes ago).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            unit: UNITS
                .iter()
                .position(|u| *u == spec.text("unit", ""))
                .map_or(0, |at| at + 1),
            priority: PRIORITIES
                .iter()
                .position(|(name, _)| *name == spec.text("prio", "all"))
                .unwrap_or(0),
            since: usize::try_from(spec.whole("since", 0))
                .unwrap_or(0)
                .min(SINCE.len() - 1),
        }
    }

    fn prints(&self, entry: &Entry) -> bool {
        (self.unit == 0 || entry.unit + 1 == self.unit)
            && entry.priority <= PRIORITIES[self.priority].1
            && SINCE[self.since]
                .1
                .is_none_or(|back| entry.minute + back >= JOURNAL_NOW)
    }

    fn printed(&self) -> Vec<&'static Entry> {
        JOURNAL.iter().filter(|e| self.prints(e)).collect()
    }

    /// The command that prints these lines.
    fn command(&self) -> String {
        let mut command = "journalctl".to_owned();
        if self.unit > 0 {
            command.push_str(&format!(" -u {}", UNITS[self.unit - 1]));
        }
        if self.priority > 0 {
            command.push_str(&format!(" -p {}", PRIORITIES[self.priority].0));
        }
        if self.since > 0 {
            command.push_str(&format!(" --since \"{}\"", SINCE[self.since].0));
        }
        command
    }
}

/// A minute of the day as a clock shows it.
fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

impl Figure for Journal {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "the journal at {}: the lines your command prints are dark",
                clock(JOURNAL_NOW)
            ),
        );
        for (row, entry) in JOURNAL.iter().enumerate() {
            let base = 34.0 + 17.0 * row as f64;
            let shown = self.prints(entry);
            if shown {
                svg.rect((4.0, base - 12.0, 392.0, 16.0), 3.0, "lf-soft");
            }
            let ink = |class: &str| {
                if shown {
                    class.to_owned()
                } else {
                    format!("{class} lf-muted")
                }
            };
            svg.text((8.0, base), &ink("lf-small lf-mono"), &clock(entry.minute));
            svg.text((48.0, base), &ink("lf-small"), UNITS[entry.unit]);
            svg.text(
                (98.0, base),
                &if shown && entry.priority <= 3 {
                    "lf-small lf-bold".to_owned()
                } else {
                    ink("lf-small")
                },
                priority_name(entry.priority),
            );
            svg.text((142.0, base), &ink("lf-small"), entry.text);
        }
        svg.text((8.0, 248.0), "lf-small lf-mono lf-bold", &self.command());
        let printed = self.printed().len();
        svg.text(
            (8.0, 266.0),
            "lf-small",
            &if printed == JOURNAL.len() {
                format!("prints all {} lines", JOURNAL.len())
            } else {
                format!("prints {printed} of {} lines", JOURNAL.len())
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "unit",
                "-u (unit)",
                &["all units", "model", "db", "exporter"],
                self.unit,
            ),
            pick(
                "prio",
                "-p (priority)",
                &["all", "warning", "err"],
                self.priority,
            ),
            pick(
                "since",
                "--since",
                &["all", "1 hour ago", "10 min ago"],
                self.since,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(unit) = action.picked("unit") {
            self.unit = unit.min(UNITS.len());
        }
        if let Some(priority) = action.picked("prio") {
            self.priority = priority.min(PRIORITIES.len() - 1);
        }
        if let Some(since) = action.picked("since") {
            self.since = since.min(SINCE.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let printed = self.printed();
        let head = format!(
            "{} prints {} of {} lines",
            self.command(),
            printed.len(),
            JOURNAL.len()
        );
        match printed.as_slice() {
            [] => format!("{head}: nothing matches."),
            [only] => format!(
                "{head}: at {}, {} said, at priority {}, \"{}\".",
                clock(only.minute),
                UNITS[only.unit],
                priority_name(only.priority),
                only.text.trim_end_matches('.')
            ),
            many => {
                let errors = many.iter().filter(|e| e.priority <= 3).count();
                format!("{head}, {errors} of them at priority err.")
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let printed = self.printed();
        all_wanted(goal, |key, want| match key {
            "shown" => want.parse() == Ok(printed.len()),
            "cause" => (want == "1") == printed.iter().any(|e| e.cause),
            "unit" => want == self.unit.checked_sub(1).map_or("all", |at| UNITS[at]),
            "prio" => want == PRIORITIES[self.priority].0,
            "since" => want.parse() == Ok(self.since),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    /// The times, in milliseconds, at which a process that dies the
    /// instant it starts is started, up to and including `until`: a
    /// restart comes `restart_sec` after each death, for as long as
    /// `limit` lets it. Worked out on the limit alone, to check the
    /// figure and the lesson's numbers against.
    fn crash_loop_starts(mut limit: StartLimit, restart_sec: u32, until: u32) -> Vec<u32> {
        let mut starts = Vec::new();
        let mut now = 0;
        while now <= until && limit.allow(now) {
            starts.push(now);
            now += restart_sec.max(1);
        }
        starts
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.services.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.services.{key}");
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

    /// Every text of a drawing, with where it sits and how wide it is,
    /// by a rough width for each letter: nothing may leave the drawing.
    fn assert_text_fits(name: &str, drawn: &str, width: f64) {
        for piece in drawn.split("<text ").skip(1) {
            let (head, rest) = piece.split_once('>').expect("a text has an end");
            let text = rest.split("</text>").next().unwrap_or_default();
            let attr = |key: &str| {
                head.split(&format!("{key}=\""))
                    .nth(1)
                    .and_then(|v| v.split('"').next())
                    .unwrap_or_default()
            };
            let x: f64 = attr("x").parse().expect("a text has an x");
            let class = attr("class");
            let size = if class.contains("lf-tiny") {
                9.5
            } else if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-big") {
                17.0
            } else {
                13.0
            };
            let letters = text
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .chars()
                .count() as f64;
            let each = if class.contains("lf-mono") { 0.6 } else { 0.55 };
            let wide = letters * size * each;
            let (left, right) = if class.contains("lf-mid") {
                (x - wide / 2.0, x + wide / 2.0)
            } else if class.contains("lf-end") {
                (x - wide, x)
            } else {
                (x, x + wide)
            };
            assert!(
                left >= 0.0 && right <= width,
                "{name}: \"{text}\" runs from {left:.0} to {right:.0}"
            );
        }
    }

    #[test]
    fn after_orders_and_only_requires_with_after_guards() {
        let dep = |pull, after| Dep { pull, after };
        let none = dep(Pull::None, false);
        // After= alone starts nothing, and the model starts at once.
        let out = outcome(dep(Pull::None, true), none, Trouble::DbFails);
        assert_eq!((out.db, out.model), (Fate::Left, ModelFate::Started(0)));
        // Wants= alone: both at 0 s, in parallel.
        let out = outcome(dep(Pull::Wants, false), none, Trouble::Nothing);
        assert_eq!((out.db, out.model), (Fate::Ready(2), ModelFate::Started(0)));
        // Wants= and After=: the model waits, and starts although it failed.
        let out = outcome(dep(Pull::Wants, true), none, Trouble::DbFails);
        assert_eq!(
            (out.db, out.model),
            (Fate::Failed(2), ModelFate::Started(2))
        );
        // Requires= alone cannot hold it back.
        let out = outcome(dep(Pull::Requires, false), none, Trouble::DbFails);
        assert_eq!(
            (out.db, out.model),
            (Fate::Failed(2), ModelFate::Started(0))
        );
        // Requires= and After=: a dependency failed.
        let out = outcome(dep(Pull::Requires, true), none, Trouble::DbFails);
        assert_eq!(out.model, ModelFate::Blocked("db.service", 2));
        // The exporter still runs: its start was in the transaction.
        let out = outcome(
            dep(Pull::Requires, true),
            dep(Pull::Wants, false),
            Trouble::DbFails,
        );
        assert_eq!(out.exporter, Fate::Ready(3));
        // An After= that is not needed costs the exporter's 3 s.
        let out = outcome(
            dep(Pull::Requires, true),
            dep(Pull::Wants, true),
            Trouble::Nothing,
        );
        assert_eq!(out.model, ModelFate::Started(3));
        // A stop reaches through Requires=, with After= or without.
        for after in [false, true] {
            let out = outcome(none, dep(Pull::Requires, after), Trouble::ExporterStopped);
            assert_eq!(out.exporter, Fate::Stopped(3));
            assert!(matches!(out.model, ModelFate::StoppedWith(_)));
            let out = outcome(none, dep(Pull::Wants, after), Trouble::ExporterStopped);
            assert!(matches!(out.model, ModelFate::Started(_)));
        }
        // Nothing to stop when nothing pulled the exporter in.
        let out = outcome(none, none, Trouble::ExporterStopped);
        assert_eq!(
            (out.exporter, out.model),
            (Fate::Left, ModelFate::Started(0))
        );
    }

    #[test]
    fn the_order_figure_runs_what_its_lines_say() {
        let mut order = Order::new(&fig("sd-order"));
        assert!(order.reached("ran=0&db=none&exporter=none&trouble=nothing"));
        assert!(order.readout().contains("not been started yet"));
        assert!(order.draw().contains("not run yet"));
        // After= alone: the database is left alone.
        order.act(&hit("after:db"));
        order.act(&press("start"));
        assert!(order.reached("ran=1&model=active&db_after=1&ordered=0"));
        assert!(order.draw().contains("not pulled in: left alone"));
        assert!(order.readout().contains("db.service is not started"));
        // A change of a line needs a new start.
        order.act(&hit("pull:db"));
        assert!(order.reached("ran=0&db=wants"));
        order.act(&hit("pull:db"));
        order.act(&choose("trouble", 1));
        order.act(&press("start"));
        assert!(order.reached("db=requires&model=blocked&guarded=1&ordered=1"));
        let drawn = order.draw();
        assert!(drawn.contains("dependency db.service failed at 2 s"));
        assert!(drawn.contains("2 s: db fails, model is not started"));
        assert!(drawn.contains("data-hit=\"pull:exporter\""));
        // Requires= on the exporter: a stop takes the model down.
        order.act(&hit("pull:exporter"));
        order.act(&hit("pull:exporter"));
        order.act(&choose("trouble", 3));
        order.act(&press("start"));
        assert!(order.reached("exporter=requires&model=stopped&spared=0&pulled=1"));
        assert!(order.draw().contains("and model with it"));
        // Back to nothing, by way of the third press.
        order.act(&hit("pull:exporter"));
        assert!(order.reached("exporter=none&pulled=0"));
        // Every state of the drawing fits.
        for db in Pull::ALL {
            for exporter in Pull::ALL {
                for trouble in Trouble::ALL {
                    for after in [0, 1] {
                        let drawn = Order::new(
                            &fig("sd-order")
                                .set("db", db.key())
                                .set("exporter", exporter.key())
                                .set("db_after", after)
                                .set("exporter_after", after)
                                .set("trouble", trouble.key())
                                .set("ran", 1),
                        );
                        assert_text_fits("sd-order", &drawn.draw(), 400.0);
                        assert!(drawn.readout().ends_with('.'));
                        assert!(drawn.story().len() <= 4, "{:?}", drawn.story());
                    }
                }
            }
        }
    }

    #[test]
    fn the_start_limit_is_a_window() {
        // The defaults, with 100 ms between restarts: five starts, and
        // the sixth is refused. Seen on systemd 259.
        let defaults = StartLimit::new(5, 10_000);
        assert_eq!(
            crash_loop_starts(defaults, 100, 60_000),
            [0, 100, 200, 300, 400]
        );
        // One second apart: the same five.
        assert_eq!(
            crash_loop_starts(defaults, 1000, 60_000),
            [0, 1000, 2000, 3000, 4000]
        );
        // Three seconds apart: four in a window, and it never ends.
        let slow = crash_loop_starts(defaults, 3000, 60_000);
        assert_eq!(slow.len(), 21);
        assert_eq!(slow[..5], [0, 3000, 6000, 9000, 12_000]);
        // The app's own unit: five seconds apart.
        assert_eq!(crash_loop_starts(defaults, 5000, 60_000).len(), 13);
        // A window opens at a start and counts that start.
        let mut limit = StartLimit::new(2, 10_000);
        assert!(limit.allow(0) && limit.allow(10_000) && !limit.allow(10_000));
        assert!(limit.allow(20_001) && limit.allow(20_002) && !limit.allow(30_000));
    }

    #[test]
    fn a_service_is_restarted_as_its_policy_says() {
        // Restart=no: a failure and a clean exit both stay down.
        let mut service = Restarts::new(&fig("sd-restart"));
        assert!(service.reached("state=running&starts=1&restart=no&sec=100&burst=5"));
        assert!(service.draw().contains("Main PID: 4242 (uvicorn)"));
        service.act(&hit("die:exit1"));
        assert!(service.reached("state=failed&starts=1&revived=0"));
        let drawn = service.draw();
        assert!(drawn.contains("Active: failed (Result: exit-code)"));
        assert!(drawn.contains("Main PID: 4242 (code=exited, status=1/FAILURE)"));
        // Nothing runs, so nothing can die.
        service.act(&hit("die:kill"));
        assert!(service.reached("state=failed&starts=1"));
        service.act(&press("again"));
        service.act(&hit("die:exit0"));
        assert!(service.reached("state=inactive&rested=1&revived=0"));
        assert!(service.draw().contains("Active: inactive (dead)"));

        // on-failure: back after a kill and an OOM kill, down after 0.
        service.act(&choose("restart", 1));
        assert!(service.reached("state=running&starts=1&rested=0"));
        service.act(&hit("die:kill"));
        assert!(service.reached("state=running&starts=2&revived=1"));
        assert!(service.readout().contains("was killed by SIGKILL at 20 s"));
        assert!(service.draw().contains("restart in 100 ms"));
        service.act(&hit("die:oom"));
        assert!(service.reached("state=running&starts=3"));
        service.act(&hit("die:exit0"));
        assert!(service.reached("state=inactive&starts=3&rested=1&revived=1"));
        assert!(
            service
                .draw()
                .contains("Main PID: 4268 (code=exited, status=0/SUCCESS)")
        );

        // always: back after a clean exit too.
        service.act(&choose("restart", 2));
        service.act(&hit("die:exit0"));
        assert!(service.reached("state=running&starts=2&rested=0&revived=0"));

        // Restart=no and an OOM kill: the result says which it was.
        let mut service = Restarts::new(&fig("sd-restart"));
        service.act(&hit("die:oom"));
        let drawn = service.draw();
        assert!(drawn.contains("Active: failed (Result: oom-kill)"));
        assert!(drawn.contains("(code=killed, signal=KILL)"));
        service.act(&press("again"));
        service.act(&hit("die:kill"));
        assert!(service.draw().contains("Active: failed (Result: signal)"));
    }

    #[test]
    fn a_crash_loop_ends_at_the_limit_or_never() {
        let mut service = Restarts::new(&fig("sd-restart").set("restart", "on-failure"));
        service.act(&hit("loop"));
        assert!(service.reached("state=refused&starts=5&looping=0"));
        let drawn = service.draw();
        assert!(drawn.contains("Start request repeated too quickly."));
        assert!(drawn.contains("start refused: 5 in 10 s already"));
        assert!(drawn.contains("Active: failed (Result: exit-code)"));
        assert!(service.readout().contains("at 0.5 s, was refused"));
        // A bigger burst lets more through, and still ends it.
        service.act(&set("burst", 7.0));
        service.act(&hit("loop"));
        assert!(service.reached("state=refused&starts=7&burst=7"));
        service.act(&choose("sec", 1));
        service.act(&hit("loop"));
        assert!(service.reached("state=refused&starts=7&sec=1000"));
        assert!(service.readout().contains("at 7 s, was refused"));
        // Three seconds apart: the window never fills.
        service.act(&choose("sec", 2));
        service.act(&hit("loop"));
        assert!(service.reached("state=looping&starts=11&looping=1&revived=1"));
        let drawn = service.draw();
        assert!(drawn.contains("Active: activating (auto-restart) (Result: exit-code)"));
        assert!(drawn.contains("before these"));
        assert!(service.readout().contains("the limit is never reached"));
        // The slider's least changes the count of a fast loop, and no
        // more: the slow one goes on.
        service.act(&set("burst", 4.0));
        service.act(&hit("loop"));
        assert!(service.reached("state=looping&starts=11&burst=4"));
        service.act(&choose("sec", 1));
        service.act(&hit("loop"));
        assert!(service.reached("state=refused&starts=4"));
        service.act(&choose("sec", 3));
        service.act(&hit("loop"));
        assert!(service.reached("state=looping&starts=7"));
        // The figure and the bare limit agree, for every setting, and a
        // quarter of a second's lateness in each restart (as measured)
        // changes no outcome.
        for (at, sec) in RESTART_SEC.into_iter().enumerate() {
            for burst in 4..=7 {
                // A loop the limit ended has a next start, inside the
                // time watched, that was refused.
                let ended = |step: u32| {
                    crash_loop_starts(StartLimit::new(burst, 10_000), step, HORIZON)
                        .last()
                        .is_some_and(|last| last + step <= HORIZON)
                };
                assert_eq!(
                    ended(sec),
                    ended(sec + 250),
                    "{sec} ms, {burst}: lateness decides"
                );
                let mut service = Restarts::new(
                    &fig("sd-restart")
                        .set("restart", "always")
                        .set("sec", sec)
                        .set("burst", burst),
                );
                assert_eq!(service.sec, at);
                service.act(&hit("loop"));
                let starts = crash_loop_starts(StartLimit::new(burst, 10_000), sec, HORIZON);
                assert_eq!(service.runs.len(), starts.len(), "{sec} ms, {burst}");
                assert_eq!(
                    service.state == State::Looping,
                    starts.last() == Some(&HORIZON),
                    "{sec} ms, {burst}"
                );
                assert_text_fits("sd-restart", &service.draw(), 400.0);
                assert!(service.readout().ends_with('.'));
            }
        }
        // Without a restart policy there is no loop to end.
        let mut service = Restarts::new(&fig("sd-restart"));
        service.act(&hit("loop"));
        assert!(service.reached("state=failed&starts=1"));
        // Many deaths by hand never fill a window: they are 20 s apart.
        let mut service = Restarts::new(&fig("sd-restart").set("restart", "always"));
        for _ in 0..12 {
            service.act(&hit("die:exit1"));
            assert_text_fits("sd-restart", &service.draw(), 400.0);
        }
        assert!(service.reached("state=running&starts=13"));
    }

    #[test]
    fn dates_are_counted_as_the_calendar_has_them() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(weekday(0), 3, "a Thursday");
        let friday = days_from_civil(2026, 12, 11);
        assert_eq!(weekday(friday), 4);
        assert_eq!(civil_from_days(friday + 21), (2027, 1, 1));
        assert_eq!(civil_from_days(days_from_civil(2028, 2, 29)), (2028, 2, 29));
        assert_eq!(moment(Calendar::now()), "Fri 2026-12-11 23:20");
        assert_eq!(brief(Calendar::outage().1), "Sat 09:10");
        assert_eq!(stretch(10), "10 min");
        assert_eq!(stretch(590), "9 h 50 min");
        assert_eq!(stretch(2 * DAY + 8 * 60 + 40), "2 d 8 h");
    }

    /// What `systemd-analyze calendar --base-time="2026-12-11 23:20 UTC"
    /// --iterations=5` printed for each expression, on systemd 259.
    #[test]
    fn the_calendar_agrees_with_systemd_analyze() {
        let printed: [(&str, [&str; 5]); 6] = [
            (
                "*-*-* 00:00:00",
                [
                    "Sat 2026-12-12 00:00",
                    "Sun 2026-12-13 00:00",
                    "Mon 2026-12-14 00:00",
                    "Tue 2026-12-15 00:00",
                    "Wed 2026-12-16 00:00",
                ],
            ),
            (
                "Mon..Fri *-*-* 08:00:00",
                [
                    "Mon 2026-12-14 08:00",
                    "Tue 2026-12-15 08:00",
                    "Wed 2026-12-16 08:00",
                    "Thu 2026-12-17 08:00",
                    "Fri 2026-12-18 08:00",
                ],
            ),
            (
                "*-*-* *:00/15:00",
                [
                    "Fri 2026-12-11 23:30",
                    "Fri 2026-12-11 23:45",
                    "Sat 2026-12-12 00:00",
                    "Sat 2026-12-12 00:15",
                    "Sat 2026-12-12 00:30",
                ],
            ),
            (
                "Mon..Fri *-*-* *:00/15:00",
                [
                    "Fri 2026-12-11 23:30",
                    "Fri 2026-12-11 23:45",
                    "Mon 2026-12-14 00:00",
                    "Mon 2026-12-14 00:15",
                    "Mon 2026-12-14 00:30",
                ],
            ),
            (
                "Sun *-*-* 03:00:00",
                [
                    "Sun 2026-12-13 03:00",
                    "Sun 2026-12-20 03:00",
                    "Sun 2026-12-27 03:00",
                    "Sun 2027-01-03 03:00",
                    "Sun 2027-01-10 03:00",
                ],
            ),
            (
                "*-*-01 03:00:00",
                [
                    "Fri 2027-01-01 03:00",
                    "Mon 2027-02-01 03:00",
                    "Mon 2027-03-01 03:00",
                    "Thu 2027-04-01 03:00",
                    "Sat 2027-05-01 03:00",
                ],
            ),
        ];
        for (when, (normal, times)) in EXPRESSIONS.iter().zip(printed) {
            assert_eq!(when.normal, normal);
            let ours: Vec<String> = when
                .following(Calendar::now(), 5)
                .into_iter()
                .map(moment)
                .collect();
            assert_eq!(ours, times, "{}", when.text);
        }
    }

    #[test]
    fn a_timer_misses_runs_and_catches_up_once() {
        let mut calendar = Calendar::new(&fig("sd-calendar"));
        assert!(calendar.reached("expr=0&step=0&days=all&off=0&persistent=0&missed=0"));
        assert!(calendar.draw().contains("Sat 2026-12-12 00:00"));
        assert!(calendar.readout().ends_with("in 40 min."));
        // Off over midnight: the nightly run is lost, or caught up.
        calendar.act(&press("off"));
        assert!(calendar.reached("missed=1&catchup=0"));
        let drawn = calendar.draw();
        assert!(drawn.contains("missed: machine off") && drawn.contains("boot: nothing runs"));
        assert!(drawn.contains("off Fri 23:25 to Sat 09:10"));
        calendar.act(&press("persistent"));
        assert!(calendar.reached("missed=1&catchup=1&persistent=1"));
        let drawn = calendar.draw();
        assert!(drawn.contains("boot: one catch-up run"));
        assert!(drawn.contains("Persistent=true"));
        assert!(calendar.readout().contains("1 run is missed"));
        // What each expression loses in that night.
        let lost: Vec<usize> = (0..EXPRESSIONS.len())
            .map(|expr| {
                Calendar::new(&fig("sd-calendar").set("expr", expr).set("off", 1))
                    .missed()
                    .len()
            })
            .collect();
        assert_eq!(lost, [1, 0, 39, 2, 0, 0]);
        // The weekday quarter-hours: two lost, one catch-up, on a Saturday.
        calendar.act(&choose("expr", 3));
        assert!(calendar.reached("step=15&days=weekdays&missed=2&catchup=1"));
        assert_eq!(
            calendar.slots(),
            [
                Slot::Missed(stamp(2026, 12, 11, 23, 30)),
                Slot::Missed(stamp(2026, 12, 11, 23, 45)),
                Slot::Boot {
                    at: stamp(2026, 12, 12, 9, 10),
                    missed: 2,
                    catch_up: true
                },
                Slot::Runs(stamp(2026, 12, 14, 0, 0)),
                Slot::Runs(stamp(2026, 12, 14, 0, 15)),
                Slot::Runs(stamp(2026, 12, 14, 0, 30)),
                Slot::Runs(stamp(2026, 12, 14, 0, 45)),
            ]
        );
        // Nothing due in the night: nothing to catch up.
        calendar.act(&choose("expr", 1));
        assert!(calendar.reached("missed=0&catchup=0&days=weekdays&step=0"));
        assert!(calendar.draw().contains("boot: nothing was missed"));
        // Every quarter of an hour: 39 lost, and still one catch-up.
        calendar.act(&choose("expr", 2));
        assert!(calendar.draw().contains("… and 37 more missed"));
        assert!(calendar.readout().contains("39 runs are missed"));
        for expr in 0..EXPRESSIONS.len() {
            for (off, persistent) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let calendar = Calendar::new(
                    &fig("sd-calendar")
                        .set("expr", expr)
                        .set("off", off)
                        .set("persistent", persistent),
                );
                assert!(calendar.slots().len() <= 7);
                assert_text_fits("sd-calendar", &calendar.draw(), 400.0);
                assert!(calendar.readout().ends_with('.'));
            }
        }
    }

    #[test]
    fn the_journal_is_cut_down_by_its_filters() {
        let mut journal = Journal::new(&fig("sd-journal"));
        assert!(journal.reached("shown=12&cause=1&unit=all&prio=all&since=0"));
        assert_eq!(journal.command(), "journalctl");
        assert!(journal.draw().contains("prints all 12 lines"));
        // No two filters are enough.
        journal.act(&choose("unit", 1));
        journal.act(&choose("prio", 2));
        assert!(journal.reached("shown=2&cause=1"));
        assert_eq!(journal.command(), "journalctl -u model -p err");
        journal.act(&choose("unit", 0));
        journal.act(&choose("since", 2));
        assert!(journal.reached("shown=3&cause=1"));
        journal.act(&choose("unit", 1));
        journal.act(&choose("prio", 0));
        assert!(journal.reached("shown=4&cause=1"));
        // systemd's own lines about the unit are under -u, at notice and
        // warning.
        journal.act(&choose("prio", 1));
        assert!(journal.reached("shown=2&unit=model&prio=warning"));
        // All three leave the one line.
        journal.act(&choose("prio", 2));
        assert!(journal.reached("shown=1&cause=1&since=2"));
        assert_eq!(
            journal.command(),
            "journalctl -u model -p err --since \"10 min ago\""
        );
        assert!(journal.readout().contains("cannot open v8.safetensors"));
        assert!(journal.draw().contains("prints 1 of 12 lines"));
        journal.act(&choose("since", 1));
        assert!(journal.reached("shown=1&cause=1"));
        // Another unit's errors are not the cause.
        journal.act(&choose("unit", 3));
        assert!(journal.reached("shown=2&cause=0&unit=exporter"));
        journal.act(&choose("unit", 2));
        assert!(journal.reached("shown=0"));
        assert!(journal.readout().ends_with("nothing matches."));
        assert_eq!(JOURNAL.iter().filter(|e| e.cause).count(), 1);
        assert!(JOURNAL.windows(2).all(|w| w[0].minute <= w[1].minute));
        for unit in 0..=UNITS.len() {
            for prio in 0..PRIORITIES.len() {
                for since in 0..SINCE.len() {
                    let mut journal = Journal::new(&fig("sd-journal"));
                    journal.act(&choose("unit", unit));
                    journal.act(&choose("prio", prio));
                    journal.act(&choose("since", since));
                    assert_text_fits("sd-journal", &journal.draw(), 400.0);
                    assert!(journal.readout().ends_with('.'));
                }
            }
        }
        assert!(
            Journal::new(&fig("sd-journal").set("unit", "db").set("prio", "warning"))
                .reached("unit=db&prio=warning&shown=1")
        );
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = services();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["guard", "policy", "survive", "cause", "weekdays"]);

        // The pair for the database, the weaker pull for the exporter.
        let (mut guard, want) = goal(&lesson, "guard");
        guard.act(&hit("pull:db"));
        guard.act(&hit("pull:db"));
        assert!(!guard.reached(&want), "Requires= alone guards nothing");
        guard.act(&hit("after:db"));
        assert!(!guard.reached(&want), "the exporter is not pulled in");
        guard.act(&hit("pull:exporter"));
        assert!(guard.reached(&want), "{}", guard.readout());
        guard.act(&hit("after:exporter"));
        assert!(guard.reached(&want), "After= on the exporter is allowed");
        guard.act(&hit("pull:exporter"));
        assert!(!guard.reached(&want), "Requires= ties it to the exporter");
        guard.act(&hit("after:exporter"));
        assert!(!guard.reached(&want), "a stop still reaches it");
        // Wants= for the database orders but does not guard.
        let mut weak = Order::new(
            &fig("sd-order")
                .set("db", "wants")
                .set("db_after", 1)
                .set("exporter", "wants"),
        );
        assert!(weak.reached("ordered=1&guarded=0&pulled=1&spared=1"));
        weak.act(&press("start"));
        assert!(!weak.reached(&want));

        // on-failure, a crash and a clean exit.
        let (mut policy, want) = goal(&lesson, "policy");
        policy.act(&hit("die:exit1"));
        policy.act(&press("again"));
        policy.act(&hit("die:exit0"));
        assert!(!policy.reached(&want), "Restart=no revives nothing");
        policy.act(&choose("restart", 2));
        policy.act(&hit("die:exit1"));
        policy.act(&hit("die:exit0"));
        assert!(!policy.reached(&want), "always does not rest");
        policy.act(&choose("restart", 1));
        assert!(!policy.reached(&want));
        policy.act(&hit("die:exit1"));
        assert!(!policy.reached(&want));
        policy.act(&hit("die:exit0"));
        assert!(policy.reached(&want), "{}", policy.readout());

        // A slower loop outlives the limit; a bigger burst does not.
        let (mut survive, want) = goal(&lesson, "survive");
        survive.act(&hit("loop"));
        assert!(survive.reached("state=refused&starts=5") && !survive.reached(&want));
        survive.act(&set("burst", 7.0));
        survive.act(&hit("loop"));
        assert!(!survive.reached(&want));
        survive.act(&set("burst", 5.0));
        survive.act(&choose("sec", 1));
        survive.act(&hit("loop"));
        assert!(!survive.reached(&want));
        survive.act(&choose("sec", 2));
        assert!(!survive.reached(&want), "not before the loop has run");
        survive.act(&hit("loop"));
        assert!(survive.reached(&want), "{}", survive.readout());
        survive.act(&choose("sec", 3));
        survive.act(&hit("loop"));
        assert!(survive.reached(&want), "{}", survive.readout());

        // The unit, the priority and the time, all three.
        let (mut cause, want) = goal(&lesson, "cause");
        cause.act(&choose("unit", 1));
        cause.act(&choose("prio", 2));
        assert!(!cause.reached(&want));
        cause.act(&choose("since", 2));
        assert!(cause.reached(&want), "{}", cause.readout());

        let (mut weekdays, want) = goal(&lesson, "weekdays");
        for wrong in [1, 2, 4, 5] {
            weekdays.act(&choose("expr", wrong));
            assert!(!weekdays.reached(&want));
        }
        weekdays.act(&choose("expr", 3));
        assert!(weekdays.reached(&want), "{}", weekdays.readout());
    }

    /// The lesson's markup is drawn a block at a time: lines with no
    /// empty line between them are a list only if every one is an item,
    /// and a note only if every one starts with `> `. A block that mixes
    /// them would be drawn as one paragraph, markers and all.
    fn assert_blocks_are_whole(text: &str) {
        let is_item = |line: &str| {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            line.starts_with("- ") || (digits > 0 && line[digits..].starts_with(". "))
        };
        let check = |block: &[&str]| {
            let items = block.iter().filter(|l| is_item(l)).count();
            let notes = block.iter().filter(|l| l.starts_with("> ")).count();
            for marked in [items, notes] {
                assert!(
                    marked == 0 || marked == block.len(),
                    "a block mixes marked and plain lines: {block:?}"
                );
            }
        };
        let mut block: Vec<&str> = Vec::new();
        let mut fenced = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("```") {
                fenced = !fenced;
                check(&block);
                block.clear();
            } else if fenced {
            } else if line.is_empty() {
                check(&block);
                block.clear();
            } else {
                block.push(line);
            }
        }
        check(&block);
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = services();
        assert_eq!(lesson.id, "linux.services");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        // Never more than two texts running, and a figure is followed by
        // a question.
        for run in lesson.steps.windows(3) {
            assert!(!run.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let (spec, texts): (Option<&FigureSpec>, Vec<&str>) = match step {
                Step::Text { body } => (None, vec![body]),
                Step::Do { body } => {
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    (None, vec![body])
                }
                Step::Figure { figure, caption } => {
                    assert!(!caption.contains('`'), "a caption is plain: {caption}");
                    (Some(figure), vec![caption])
                }
                Step::Question(q) => {
                    assert!(!q.hint.contains('`'), "a hint is plain: {}", q.hint);
                    (q.figure.as_ref(), vec![&q.prompt, &q.explain, &q.hint])
                }
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("sd-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.readout().ends_with('.'), "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                assert_text_fits(&spec.id, &drawn.draw(), f64::from(width));
                assert!(!drawn.draw().contains("lf-tiny"), "{}", spec.id);
                figures.insert(spec.id.clone());
            }
            for text in texts {
                assert!(!text.contains('—'), "an em dash in: {text}");
                assert!(
                    text.matches("```").count().is_multiple_of(2),
                    "an open fence in: {text}"
                );
                assert_blocks_are_whole(text);
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("sd-nothing")).is_none());

        // The numbers asked for, worked out here.
        // A stop takes what the process needs, up to its timeout; the
        // default timeout is 90 s.
        let stop = |needs: u32, timeout: u32| needs.min(timeout);
        let default_timeout = 90;
        let waits = stop(2, default_timeout) + stop(45, 30) + stop(u32::MAX, default_timeout);
        assert_eq!(asked(&lesson, "stopwait"), f64::from(waits));
        // Four seconds apart under the default limit: never refused.
        let starts = crash_loop_starts(StartLimit::new(5, 10_000), 4000, 30_000);
        assert_eq!(
            starts,
            [0, 4000, 8000, 12_000, 16_000, 20_000, 24_000, 28_000]
        );
        assert_eq!(asked(&lesson, "loop"), starts.len() as f64);
        // One and a half cores, as a percentage of one core, and as the
        // kernel's cpu.max with its period of 100 000 µs.
        let quota = 1.5 * 100.0;
        assert_eq!(asked(&lesson, "quota"), quota);
        assert_eq!(quota / 100.0 * 100_000.0, 150_000.0);
        assert_eq!(1.5 / 4.0 * 100.0, 37.5);
        assert_eq!(150.0 / 6.0, 25.0, "six threads, a quarter of a core each");
        // And the ones the text states.
        assert_eq!(128 + 9, 137);
        assert_eq!(
            crash_loop_starts(StartLimit::new(5, 10_000), 3000, 12_000),
            [0, 3000, 6000, 9000, 12_000]
        );
        assert_eq!(
            crash_loop_starts(StartLimit::new(5, 10_000), 5000, 10_000).len(),
            3,
            "two starts in 10 s, and a third at its very end"
        );
        // Seven starts, one a second, fit in a window: the slider's most.
        assert_eq!(
            crash_loop_starts(StartLimit::new(7, 10_000), 1000, 60_000).len(),
            7
        );
    }
}
