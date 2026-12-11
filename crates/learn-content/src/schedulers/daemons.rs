//! Lesson 4: Slurm from the inside: daemons and their state.
//!
//! Its figures: one batch job's life as the numbered messages between
//! Slurm's daemons, with one part broken at a moment you pick; a node that
//! stops answering, on a time line of the controller's ping passes; the
//! controller's state files and what a restart at a moment you pick makes
//! of them; and three daemons at releases you pick, with the pairs that may
//! talk.
//!
//! Slurm's rules, defaults and messages are from the documentation of
//! Slurm 26.11 (`quickstart_admin`, `job_launch`, `slurm.conf`,
//! `slurmdbd.conf`, `accounting`, `authentication`, `configless_slurm`,
//! `upgrades`, `network`, `scontrol`, `sinfo`, `sdiag`) and from the source
//! at tag `slurm-26-11-0-1` (`src/slurmctld/controller.c`, `slurmctld.h`,
//! `ping_nodes.c`, `agent.c`, `job_mgr.c`, `node_mgr.c`, `state_save.c`,
//! `src/slurmd/slurmstepd/mgr.c`, `src/api/step_launch.c`,
//! `src/slurmdbd/proc_req.c`,
//! `src/plugins/accounting_storage/slurmdbd/slurmdbd_agent.c`,
//! `src/common/slurm_protocol_common.h`, `msg_type.h`,
//! `slurm_protocol_api.c`), read on 9 December 2026. No Slurm runs on the
//! machine this was written on; the figures run those rules as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![daemons()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "slurm-life" => Box::new(Life::new(spec)),
        "slurm-down" => Box::new(Down::new(spec)),
        "slurm-state" => Box::new(State::new(spec)),
        "slurm-upgrade" => Box::new(Upgrade::new(spec)),
        _ => return None,
    })
}

// The numbers of the text.

/// Seconds between the controller's ping passes: `SlurmdTimeout / 3`,
/// as `controller.c` sets `ping_interval`.
fn ping_interval(timeout: u32) -> u32 {
    (timeout / 3).max(1)
}

/// Seconds after a ping that its answer is recorded. `ping_nodes()` takes
/// its `now` before the pings go out through the agent, and
/// `_node_did_resp()` in `node_mgr.c` sets `last_response = time(NULL)`
/// when the reply is processed: later, here by one second.
const ANSWER_LAG: u32 = 1;

/// When the controller flags a node not responding, and when it marks it
/// DOWN, for a node whose registration at 0 and answers to every ping sent
/// before `silent` are recorded [`ANSWER_LAG`] after the ping, by the rules
/// of `ping_nodes.c`: a pass every `ping_interval`; a node is pinged only if
/// its last answer is older than the pass's time minus one interval
/// (`still_live_time`); an unanswered ping flags it after `msg` seconds
/// (`MessageTimeout`); a pass marks it DOWN if its last answer is no later
/// than the previous pass's time minus `SlurmdTimeout` (`node_dead_time`).
fn ping_times(timeout: u32, msg: u32, silent: u32) -> (u32, u32) {
    pings(timeout, msg, silent, ANSWER_LAG)
}

/// [`ping_times`] with answers recorded `lag` seconds after their ping.
fn pings(timeout: u32, msg: u32, silent: u32, lag: u32) -> (u32, u32) {
    let step = ping_interval(timeout);
    let mut last: u32 = lag;
    let mut prev: u32 = 0;
    let mut flagged: Option<u32> = None;
    for k in 1..100_000 {
        let pass = k * step;
        if i64::from(last) <= i64::from(prev) - i64::from(timeout) {
            return (flagged.unwrap_or(pass).min(pass), pass);
        }
        if last + step < pass {
            if pass < silent {
                last = pass + lag;
            } else if flagged.is_none() {
                flagged = Some(pass + msg);
            }
        }
        prev = pass;
    }
    (u32::MAX, u32::MAX)
}

/// The pass at `pass` and what it did to the node: 0 skipped, 1 answered,
/// 2 not answered. The same rules as [`ping_times`].
fn passes(timeout: u32, silent: u32, until: u32) -> Vec<(u32, u8)> {
    let step = ping_interval(timeout);
    let mut last: u32 = ANSWER_LAG;
    let mut out = vec![(0, 1)];
    let mut pass = step;
    while pass <= until {
        if last + step < pass {
            if pass < silent {
                last = pass + ANSWER_LAG;
                out.push((pass, 1));
            } else {
                out.push((pass, 2));
            }
        } else {
            out.push((pass, 0));
        }
        pass += step;
    }
    out
}

/// Seconds from going silent to being marked DOWN, at its shortest and
/// longest over every whole second a node may go silent in a cycle.
fn delays(timeout: u32) -> (u32, u32) {
    delays_after(timeout, ANSWER_LAG)
}

/// [`delays`] if answers were recorded in the second of their ping.
fn delays_same_second(timeout: u32) -> (u32, u32) {
    delays_after(timeout, 0)
}

fn delays_after(timeout: u32, lag: u32) -> (u32, u32) {
    let step = ping_interval(timeout);
    let mut least = u32::MAX;
    let mut most = 0;
    for silent in 1..=6 * step {
        let (_, down) = pings(timeout, 10, silent, lag);
        least = least.min(down - silent);
        most = most.max(down - silent);
    }
    (least, most)
}

/// `MaxDBDMsgs` when it is not set: "10000, or MaxJobCount * 2 + Node
/// Count * 4, whichever is greater" (`slurmdbd_agent.c` agrees).
fn max_dbd_msgs(max_jobs: u32, nodes: u32) -> u32 {
    (2 * max_jobs + 4 * nodes).max(10_000)
}

/// slurmstepd processes a batch job starts: one for the batch step, and
/// one on each node for each of its steps.
fn stepds(steps: u32, nodes: u32) -> u32 {
    1 + steps * nodes
}

/// Releases a daemon of release index `newer` accepts: its own and the
/// three before it (`SLURM_MIN_PROTOCOL_VERSION`), and none after it.
fn talks(older: usize, newer: usize) -> bool {
    older <= newer && newer - older <= 3
}

/// The dbd question: hours until the queue is full, and until it is full
/// of job records alone (step records are purged at the limit).
fn dbd_hours(limit: u32, jobs_an_hour: u32, records: u32, job_records: u32) -> (f64, f64) {
    (
        f64::from(limit) / f64::from(jobs_an_hour * records),
        f64::from(limit) / f64::from(jobs_an_hour * job_records),
    )
}

#[allow(clippy::too_many_lines)]
fn daemons() -> Lesson {
    let (least, most) = delays(300);
    let (_, down_q) = ping_times(300, 10, 90);
    let (_, worst105) = delays(105);
    let (_, worst120) = delays(120);
    let (least0, most0) = delays_same_second(300);
    let limit = max_dbd_msgs(10_000, 200);
    let (full, jobs_full) = dbd_hours(limit, 400, 7, 3);
    let steps = stepds(3, 2);
    Lesson::new("schedulers", "daemons", "Slurm from the inside: daemons and their state", 30)
        .summary("Follow a job through Slurm's daemons message by message, say what each failure stops and what it does not, compute when a silent node is marked DOWN and how long accounting survives without its database, and upgrade a cluster in an order that never breaks it.")
        .text(
            r##"
*Resources: cores, memory, GPUs, cgroups* ended at the machinery. So far you have used Slurm from the outside: `sbatch`, `squeue`, `sacct`. This lesson opens it. Slurm is a handful of daemons on different machines, talking over TCP, each owning one part of the cluster's state, and a job is a conversation between them. Know who owns what, and every failure has a consequence you can predict: which jobs run on, which wait, which are requeued, and which records are lost.

The parts, in the words of Slurm 26.11's `quickstart_admin.html` and `job_launch.html`:

- **slurmctld**, the controller, one a cluster (with optional backups): "It orchestrates Slurm activities, including queuing of jobs, monitoring node states, and allocating resources to jobs." It holds the queue, the node table and the scheduling loops of *Priority, fair share and backfill*, and writes them to disk.
- **slurmd** "executes on every compute node". It registers the node, answers the controller's pings and starts what it is asked to start.
- **slurmstepd**, started by slurmd, one for each job step on each node. It "Creates a container for the job step using a proctrack plugin", changes to your user ID and forks your tasks: the parent of your processes and the keeper of the step's cgroup, the `slurmstepd.scope` tree of the last lesson.
- **slurmdbd**, the database daemon, usually on a host of its own in front of MySQL or MariaDB (`accounting.html`: "MySQL or MariaDB is the preferred database"). It keeps what outlives a job: the associations (account, user and their limits, which `sacctmgr` edits), the usage behind fair share, and every job's record for `sacct`.
- **slurmrestd** "can be deployed to provide a REST API that can be used to interact with the Slurm cluster programmatically".

Each is a systemd unit (`systemctl enable slurmctld`, `slurmdbd` or `slurmd` on the hosts that run them), started and restarted as *Services that stay up* showed. No Slurm runs on the machine this lesson was written on: every command here is **not run**, and the figures run the documented rules as models.
"##,
        )
        .text(
            r##"
**One configuration, four ports, one key.** Every daemon and command reads the same `slurm.conf`. Either a copy sits on every host, kept identical, or the cluster runs **configless**: with `SlurmctldParameters=enable_configless`, "the slurmd will be permitted to retrieve config files" from the controller, started as `slurmd --conf-server slurmctl-primary:6817` or pointed there by a DNS SRV record, and `scontrol reconfigure` pushes changed files out.

The daemons listen on ports from `slurm.conf` and `slurmdbd.conf`, with these 26.11 defaults:

- `SlurmctldPort`, 6817: the controller, for commands, `srun` and every slurmd.
- `SlurmdPort`, 6818: each slurmd, for the controller's pings and launches and for `srun`.
- `AccountingStoragePort` in `slurm.conf` and `DbdPort` in `slurmdbd.conf`, 6819: slurmdbd ("This value must be equal to the AccountingStoragePort parameter").
- `StoragePort`, 3306: where slurmdbd reaches the database.

Every message carries a credential. `AuthType=auth/munge` is the default: a `munged` on every host, every host with the same `munge.key`, and "MUNGE does require clocks to be synchronized throughout the cluster, usually done by NTP." Since 23.11 Slurm has its own `auth/slurm` too, with one shared key (`dd if=/dev/random of=/etc/slurm/slurm.key bs=1024 count=1`, owned by `SlurmUser`, mode 600; since 24.05 a `slurm.jwks` of several keys lets you rotate them "as the cluster does not need to be restarted at once") and `sackd` on login nodes. Which does 26.11 recommend? `quickstart_admin.html`: "MUNGE is currently the default and recommended option." A credential lives for `AuthInfo`'s `ttl`: for MUNGE "typically 300 seconds", for auth/slurm 60.
"##,
        )
        .multi(
            "ports",
            "A cluster has a login node, a controller host, a database host (slurmdbd and MariaDB) and compute nodes, with the default ports. Which connections must its firewalls allow for a batch job to be submitted, run and recorded? Tick all.",
            &[
                "Login node to controller host, TCP 6817",
                "Controller host to every compute node, TCP 6818",
                "Compute nodes to controller host, TCP 6817",
                "Controller host to database host, TCP 6819",
                "Compute nodes to database host, TCP 3306, to write their job records",
                "Database host to every compute node, TCP 6818",
            ],
            &[0, 1, 2, 3],
            "The first four of these six. `sbatch` talks to the controller (6817); the controller pings and launches through each slurmd (6818); the nodes report back, slurmstepd's completions and slurmd's registrations, to the controller (6817); and only the controller sends job records to slurmdbd (6819).
\nNo compute node talks to the database: slurmdbd is the only client of MariaDB (3306), and the controller is the only one that writes job records through it, which is why a dead slurmdbd is a problem of the controller's memory and not of the nodes. Nor does slurmdbd ever call a node.
\nFirewalls inside the cluster need more than these four. The compute nodes reach each other's slurmd (6818) for the forwarding tree; slurmstepd connects back to `srun`'s own ports (random, or `SrunPortRange`); `sacct` and `sacctmgr` on the login node reach slurmdbd on 6819; and slurmdbd connects to the controller to push account changes. `network.html` prints 6819 for that last one, which looks like a slip: the controller registers its own `SlurmctldPort` with slurmdbd (`register_ctld_msg->port` in `src/slurmdbd/proc_req.c`), 6817 by default. And the page asks for \"IP connectivity bidirectionally between all hosts in each cluster\".",
        )
        .hint("Draw who sends what to whom during a job. Which daemon is the database's only client?")
        .text(
            r##"
**A batch job, message by message.** `job_launch.html` describes the conversation; the message names are those of `src/common/msg_type.h` at tag `slurm-26-11-0-1`. For a job on two nodes, c1 and c2, whose script runs one `srun` of two tasks:

1. `sbatch` sends `REQUEST_SUBMIT_BATCH_JOB`; the controller answers with the job's id. The job is PENDING, and its record goes to slurmdbd.
2. The scheduler gives it c1 and c2: RUNNING.
3. The controller sends `REQUEST_BATCH_JOB_LAUNCH` to slurmd on the first node, which starts a slurmstepd for the batch step, which runs your script.
4. `srun` asks the controller for a step (`REQUEST_JOB_STEP_CREATE`) and gets back "a digitally signed credential (by the cred plugin)".
5. `srun` sends `REQUEST_LAUNCH_TASKS` to "the slurmd daemon on node zero", which "forwards the request to the slurmd daemons on other nodes" along a tree `TreeWidth` wide (16 by default). Each slurmd checks the credential and "spawns a slurmstepd program to manage the job step". "Note that the slurmctld daemon is not directly involved in task launch."
6. When the tasks end, the step's completion goes to the controller as `REQUEST_STEP_COMPLETE`. The page says `srun` notifies the controller; in the source it is slurmstepd: each node's slurmstepd reports to its parent in a tree, the first node's reports to slurmctld, and `src/slurmd/slurmstepd/mgr.c` retries that "indefinitely" to "Prevent orphan job step if slurmctld is down". `srun` sends `REQUEST_STEP_COMPLETE` itself only for nodes whose launch failed.
7. The script ends; the batch slurmstepd sends `REQUEST_COMPLETE_BATCH_SCRIPT`, retrying every 15 s. The controller records the job COMPLETED and sends its end record to slurmdbd; `squeue` shows it CG while the nodes clean up.
8. The controller sends `REQUEST_TERMINATE_JOB` to each node; slurmd kills what is left (SIGTERM, `KillWait`, SIGKILL), runs the `Epilog` and answers `MESSAGE_EPILOG_COMPLETE`, and the nodes are free.

All the while the controller pings every slurmd (`REQUEST_PING`). The figure plays this one message at a time, and lets you break one part whenever you like.
"##,
        )
        .figure(
            fig("slurm-life"),
            "Slurm's daemons as a model, and job 4242 (two nodes, one `srun` of two tasks that run 20 minutes) as 12 numbered messages: press **Next message**. **Break** stops one part at the moment you pick it; picking **nothing** repairs it. The consequences are the documented ones: a client gives up on a silent controller after `MessageTimeout` (10 s); slurmstepd retries its completions; the controller pings every 100 s and marks a silent node DOWN by the source's rule for `SlurmdTimeout=300`; a requeued job waits 120 s (`requeue_delay`, which defaults to `cred_expire`); with `ReturnToService=0` a DOWN node stays DOWN until you press it to resume it. The clock and the job's sizes are the model's, and it allows one fault at a time.",
        )
        .goal(
            "ctlddown",
            "Stop slurmctld while the job runs, and still have the job end COMPLETED.",
            fig("slurm-life"),
            "gap=1&state=COMPLETED",
            "Let the tasks start (message 8), pick **slurmctld**, press on, then pick **nothing**. While the tasks run nothing needs the controller: `srun` already holds its credential and slurmstepd runs the tasks. What does need it waits: slurmstepd retries the step's completion every 60 s and the script's every 15 s, `squeue` and `sinfo` fail, and nothing new is scheduled. Restarted, slurmctld reloads its state from disk, takes the held completions and ends the job: COMPLETED.
\nTwo moments are not harmless. Stopped before message 1, `sbatch` gives up after `MessageTimeout` and no job exists. Stopped just before message 6, `srun` cannot create its step, `Unable to create step for job 4242: Unable to contact slurm controller (connect failure)`, the script ends with that error, and the job is FAILED with nothing wrong in it. The step's request is not one `srun` retries (`launch_step_retry_errno()` in the source lists the errors it does).",
        )
        .hint("The tasks must already be running when you stop it. Then repair it before the end.")
        .goal(
            "requeue",
            "Now make the job requeued.",
            fig("slurm-life"),
            "requeued=1",
            "Stop slurmd on c2, or set c2's clock wrong, while the tasks run, and keep pressing. The tasks on c2 go on (slurmstepd does not need slurmd), but c2 no longer answers pings. It is flagged not responding (`sinfo` shows `alloc*`), then marked DOWN, here 300 to 499 s after it went quiet. Marking a node DOWN kills its jobs: 4242 is a batch job and `JobRequeue=1` is the default, so it is killed on c1 as well and goes back to PENDING; `sacct -D` shows the run that ended `NODE_FAIL`. It may start again after `SchedulerParameters=requeue_delay`, which \"Defaults to the AuthInfo=cred_expire setting, which itself defaults to 120 seconds\", but not on c2: with `ReturnToService=0` the node stays DOWN after slurmd returns, until an administrator resumes it.
\nThe clock fault is the nastier one: `systemctl status slurmd` on c2 says active, and only its log says `Munge decode failed` and `Check for out of sync clocks`. And repair either fault before the node is marked, and nothing is lost: slurmd registers, reports the steps it still runs, and the job finishes. That is how a site restarts slurmd under running jobs.",
        )
        .hint("Which part, if it stops answering, does the controller notice by itself after a while?")
        .text(
            r##"
**What each failure stops.** The documentation states the rules the figure followed, in `upgrades.html` and `accounting.html` of 26.11:

- **Controller down**: "job submissions are not accepted, queued jobs are not scheduled, and information about completing jobs is held." Running jobs run on. A command cycles through all the `SlurmctldHost` lines for `MessageTimeout` (10 s) in total, then fails with `Unable to contact slurm controller (connect failure)` (`_open_controller()` in `slurm_protocol_api.c`).
- **slurmd down**: "Upgrades will not interrupt running jobs as long as SlurmdTimeout is not reached during the process. However, while the slurmd is down for upgrades, new jobs will not be started and finishing jobs will wait to report back to the controller until it comes back online."
- **slurmdbd down**: "slurmctld will utilize an internal cache until SlurmDBD is returned to service", and "if SlurmDBD is down long enough for the number of queued records to exceed the maximum queue size then messages will begin to be dropped." `sacct` and `sacctmgr`, which ask slurmdbd, fail; jobs do not notice. One exception: "SlurmDBD must be responding when slurmctld is first started since no cache of this critical data will be available."
- **MUNGE broken** (keys that differ, a `munged` that is not running, a clock off by more than a credential's lifetime): that host's messages are refused, and to the controller it is a silent node.

So the cluster degrades piece by piece, and the piece whose loss you notice last, slurmdbd, is the one whose cache can overflow. Where the work runs, under slurmstepd, is the part most failures leave alone.
"##,
        )
        .number(
            "stepds",
            "A batch job on 2 nodes runs a script with three `srun` lines one after another, each of 2 tasks, one on each node. The site runs no extern step. How many slurmstepd processes does the job start over its life?",
            f64::from(steps),
            "",
            &format!(
                "{steps}. One for the batch step, on the first node; then each `srun` is a step, and each step has a slurmstepd on each of its nodes: 3 × 2 = 6. In all 1 + 6 = {steps}, never more than 3 at once.
\nThe same count gives the messages that grow with the job: each step costs one `REQUEST_JOB_STEP_CREATE` to the controller, one launch that the tree delivers to both slurmd, and completions that the nodes gather up the tree, one of which reaches the controller; and `sacct` shows five lines, the job, `.batch`, `.0`, `.1` and `.2`. Sites that set `PrologFlags=Contain` (for `pam_slurm_adopt`, so that an `ssh` into the node lands in the job's cgroup) add an extern step, one more slurmstepd on each node; `PrologFlags=X11` and `RunInJob` imply `Contain`."
            ),
        )
        .hint("Each step has one slurmstepd on each node it runs on. Is the script itself a step?")
        .text(&format!(
            r##"
**When is a silent node DOWN?** `slurm.conf` says `SlurmdTimeout` is "The interval, in seconds, that the Slurm controller waits for slurmd to respond before configuring that node's state to DOWN", 300 by default. The source is more exact, and the difference is minutes:

- `controller.c` runs a ping pass every `SlurmdTimeout / 3` seconds: "We ping nodes that haven't responded in SlurmdTimeout/3". At the default, every 100 s.
- In `ping_nodes.c` a pass pings a node only if its last answer is older than that; a node that answered at the previous pass is skipped. A healthy node is asked every other pass.
- An answer counts from when the controller processes it: `last_response = time(NULL)` in `node_mgr.c`, a moment after the pass that sent the ping. The figure and the numbers here take one second.
- A ping that gets no answer flags the node not responding, and `sinfo` adds a `*` to its state: "The node is presently not responding and will not be allocated any new work." A host that hangs has `MessageTimeout` to answer; a stopped slurmd refuses the connection, and the controller tries again every second for `MessageTimeout`, at most 10 s (`slurm_send_addr_recv_msgs()` in `slurm_protocol_api.c`).
- A pass marks a node DOWN ("Not responding") if its last answer is no later than the previous pass's time minus `SlurmdTimeout`.

So a node is marked one or two passes after `SlurmdTimeout` has passed since its last answer was recorded. At the default, take an answer to the ping of 200 s, recorded at 201 s. The 300 s run out at 501 s, just after the pass of 500 s; the first pass whose previous pass is that late is the one at 700 s, 500 s after the ping. Were the answer recorded in the ping's own second, the pass of 500 s would already count, and DOWN would come one pass earlier, at 600 s. Counted from the moment the node really went silent, anything from {least} s to {most} s ({least0} s to {most0} s in the same-second case), depending on where in the cycle it fell silent. `MessageTimeout` decides when the `*` appears, not when DOWN does.
"##
        ))
        .figure(
            fig("slurm-down"),
            "Node c2 runs batch job 4300 on the model's time line, from 0, when c2 registered, to 1400 s. The controller's ping passes follow the source's rules for the `SlurmdTimeout` you set; c2 answers every ping until the moment it goes silent (hangs), and each answer is recorded a second after its ping. On the ping row, a filled dot is an answer, a hollow dot a ping not answered, a short tick a pass that skipped c2. **The job** picks its fate at DOWN: requeued, Slurm's default for a batch job, or ended with `--no-requeue`.",
        )
        .goal(
            "threemin",
            "A site wants a node that hangs to be marked DOWN within three minutes, however unlucky the moment it hangs. Find the largest `SlurmdTimeout`, in the slider's steps of 15 s, that guarantees it.",
            fig("slurm-down"),
            "largest=1",
            &format!(
                "105 s. Its passes are 35 s apart, and the unluckiest node hangs one second after answering a ping: its answer is recorded a second after the ping, the 105 s run out just after a pass, and it is marked two passes later, 105 + 2 × 35 = 175 s after that ping, {worst105} s after it hung. At 120 s the worst case is {worst120} s. The worst case is always just under 5/3 of `SlurmdTimeout`, and the best `SlurmdTimeout` itself. Were answers recorded in the ping's own second, DOWN would come a pass sooner and 135 s would do; the source's order, ping first and answer after, costs that pass.
\nA short timeout has a price: a node that stalls for a minute (a job swapping, a file system that hangs) is marked DOWN and its jobs killed for nothing; the `MessageTimeout` entry of `slurm.conf` warns that on shared nodes \"the slurmd daemon could be paged out\". That is why the default is 300, and why `upgrades.html` raises `SlurmdTimeout` before a long slurmd restart."
            ),
        )
        .hint("Move the silence to just after an answered ping, then lower the timeout until DOWN comes within 180 s of it.")
        .number(
            "downat",
            "Defaults: `SlurmdTimeout=300`, `MessageTimeout=10`. The controller's passes run at 12:00:00, 12:01:40, 12:03:20 and every 100 s after; c2 answered the ping of 12:00:00, and the controller recorded the answer at 12:00:01. Its slurmd hangs at 12:01:30. How many seconds after 12:00:00 is c2 marked DOWN?",
            f64::from(down_q),
            "s",
            &format!(
                "{down_q}, at 12:08:20. The pass at 12:01:40 skips c2, whose answer is younger than 100 s. The pass at 12:03:20 pings it and gets no answer: at 12:03:30 it is flagged not responding. A pass marks it when the last answer is no later than the previous pass minus 300 s. At 12:05:00 that is 11:58:20; at 12:06:40 it is 12:00:00, and the answer, 12:00:01, is a second later: not yet. At 12:08:20 it is 12:01:40: DOWN.
\nThat is {} s after the hang. Had the answer been recorded at 12:00:00 itself, the pass at 12:06:40 would have marked it, 400 s after the ping. The tempting 300 s after the hang, 12:06:30, is what the sentence in `slurm.conf` suggests; the source counts from the last answer, at passes only.",
                down_q - 90
            ),
        )
        .with(fig("slurm-down"))
        .hint("Go pass by pass. Which passes ping c2, and at which one is the previous pass 300 s after its last answer?")
        .text(
            r##"
**After DOWN.** A node marked DOWN stays DOWN by default, even when its slurmd comes back. `ReturnToService`, 0 by default: "A node will remain in the DOWN state until a system administrator explicitly changes its state (even if the slurmd daemon registers and resumes communications)." With 1, "A DOWN node will become available for use upon registration with a valid configuration only if it was set DOWN due to being non-responsive"; with 2, whatever the reason. With 1, a node that was rebooted while DOWN (the usual cure for a hung node) does not come back by itself: it is set DOWN again as "Node unexpectedly rebooted". The default is the careful one: a node that vanished may have a failing disk or memory module, and must earn its jobs back.

A node that reboots *before* the timeout is a separate case: it registers with a new boot time, and the controller sets it DOWN as "Node unexpectedly rebooted" and kills its jobs (`node_mgr.c`); only `ReturnToService=2` returns it to service by itself. So after a maintenance reboot, by hand (**not run**):

```
sinfo -R                                   # nodes that are down or drained, with the reason
scontrol show node c2                      # its State and Reason
scontrol update NodeName=c2 State=RESUME   # back to IDLE once it registers
```

`RESUME` changes "a node state from DRAIN, DRAINING, DOWN or REBOOT to IDLE and NoResp", and the controller then asks slurmd to register.
"##,
        )
        .text(
            r##"
**The controller's state.** What slurmctld knows lives in memory and, within seconds, in files under `StateSaveLocation` (default `/var/spool`; "Since all running and pending job information is stored here, the use of a reliable file system (e.g. RAID) is recommended"). In the source: `job_state`, `node_state`, `part_state`, `resv_state` and `trigger_state`, each written whole; every job's script and environment under `hash.N/job.ID/`; and `dbd.messages`, the accounting records still waiting for slurmdbd.

They are written often, not at once. `quickstart_admin.html`: "Slurmctld writes state frequently (every five seconds by default)", and "Any time the slurmctld daemon or hardware fails before state information reaches disk can result in lost state". The source's rule, in `state_save.c`, is not a five-second clock: a save starts as soon as a change is pending, provided at least `SAVE_MAX_WAIT` (5 s) has passed since the previous save began. A lone change is written at once; one that follows another within 5 s waits for the rest of those 5 s. `controller.c` also saves everything every `PERIODIC_CHECKPOINT` (300 s). A clean stop, `systemctl stop slurmctld`, writes everything. A crash keeps the last save, and `job_mgr.c` decides what to do where the files and the nodes disagree: a job a node runs that the controller does not know is an "Orphan", killed; one it believes PENDING that a node runs is killed and queued again; one it believes RUNNING that its batch node no longer has is requeued, "not found BatchStartTime after startup", to run a second time. And "If a controller comes up without access to the state information, queued and running jobs will be cancelled."

A **backup controller** is a second `SlurmctldHost` line: "If the primary host fails, the first backup will change from standby to primary", after `SlurmctldTimeout` (120 s), reading the same `StateSaveLocation`, which must be "readable and writable by both systems". That directory is the cluster's memory: shared storage for it is the price of high availability, and a backup that cannot read it is the third way to stop in the figure.
"##,
        )
        .figure(
            fig("slurm-state"),
            "Forty seconds of the controller's changes, as a model: job 4300 ends, 4301 and 4302 are submitted and start, 4301 ends, 4303 is submitted. A change waits at most 5 s: slurmctld starts a save as soon as something changed, but never sooner than 5 s after the last one began. Pick how slurmctld stops and when; on the right, what the restarted controller and the nodes make of the files, by the rules of `job_mgr.c` above. The toggle keeps slurmdbd down all along, so every change's accounting record (one each, in the model) waits in the controller. The jobs and times are the model's.",
        )
        .goal(
            "nolost",
            "The figure starts with a crash at 23 s, which costs job 4302 a restart. Find a moment at which slurmctld can crash and come back without a job lost, killed or run twice.",
            fig("slurm-state"),
            "kind=crash&harm=0",
            "Any moment with no change waiting for a save: 1 to 6 s, 9, 14 to 21, 24 to 33, or 36 to 40. A lone change is saved at once; trouble comes from a change that follows another within 5 s. At 23 s, 4302's start (at 22 s) waits for the save at 24 s, 5 s after the one its submission started at 19 s: the restarted controller thinks it PENDING, c2's slurmd reports it running, and it is killed and queued again. At 7 s, 4301's submission waits for the save at 9 s and is lost altogether: `sbatch` printed a job id that no longer exists. At 35 s, 4301's end waits for the save at 36 s, so the controller looks for a running job that is gone and requeues it: the work is done twice.
\nNo moment is safe for accounting. Switch slurmdbd off: a crash loses the queue itself, because `dbd.messages` is written when slurmctld shuts down (`slurmdbd_agent_fini()`), not as records arrive. The step records and node events are gone, and only the jobs still in `job_state` get their start records sent again when slurmctld comes back (`job_mgr.c`: \"make sure we have started this job in accounting\"), and the finished ones among them their end records. A clean stop loses nothing at any moment, which is why an upgrade stops the controller rather than killing it.",
        )
        .hint("The files lag the truth by up to 5 s, and only after a change that came soon after another. When do they agree with it?")
        .text(
            r##"
**The accounting queue.** While slurmdbd is away, its records wait in slurmctld's memory, up to `MaxDBDMsgs`: "The default value is 10000, or MaxJobCount * 2 + Node Count * 4, whichever is greater." `slurmdbd_agent.c` shows what follows. From half of it, every 120 s: `agent queue filling (...), MaxDBDMsgs=..., RESTART SLURMDBD NOW`. At the limit, with the default `SlurmctldParameters=max_dbd_msg_action=discard`, it throws away every queued step record ("purge %d step records") to keep the jobs' own, and does so again each time the count reaches `MaxDBDMsgs - 1`. When the queue is full of job records, `slurm.conf` says the job start records go next; the source at the tag purges only step records, and then discards each new record (`agent queue is full (...), discarding`). `max_dbd_msg_action=exit` instead saves the queue and stops slurmctld.

`sdiag`, the scheduler's own statistics (**not run**), shows the queue as `DBD Agent queue size`: "If this number begins to grow more than half of the max queue size, the slurmdbd and the database should be investigated immediately." It shows the loops of *Priority, fair share and backfill* too: for the main scheduler `Last cycle` and `Mean depth cycle`; for backfill `Total backfilled jobs (since last slurm start)`, `Last cycle` in microseconds and `Last depth cycle`, the jobs the last pass looked at, to set against `bf_max_job_test` and `bf_interval`.
"##,
        )
        .about(
            "dbdhours",
            "slurmdbd's host fails on Friday at 18:00. The cluster has 200 nodes and the default `MaxJobCount` (10 000), and `MaxDBDMsgs` is not set. Jobs finish at 400 an hour, and in this model each sends 7 records, as job 4242 did in the first figure: one at submission (it did not start at once), its start and its end, and the start and end of its two steps (the batch step and one `srun`). After how many hours is the queue full?",
            full,
            0.05,
            "hours",
            &format!(
                "{full:.2}. `MaxDBDMsgs` is the larger of 10 000 and 2 × 10 000 + 4 × 200 = {}, so {}. The jobs send 400 × 7 = 2 800 records an hour: {} ÷ 2 800 = {full:.2} hours, about {} on Saturday. The warning starts at half, {}, after {:.2} hours.
\nThat is not yet the loss of job records. At the limit the step records, 4 of every 7, are purged; the jobs' own, 3 × 400 = 1 200 an hour, keep coming, and fill the queue alone after {} ÷ 1 200 = {jobs_full:.1} hours, Saturday at {}. From then each new record is discarded, and those jobs never reach `sacct` or fair share. A weekend without slurmdbd is survivable for the jobs, not for the books.",
                grouped(u128::from(limit)),
                grouped(u128::from(limit)),
                grouped(u128::from(limit)),
                time_of_day(18.0 + full),
                grouped(u128::from(limit / 2)),
                f64::from(limit / 2) / 2800.0,
                grouped(u128::from(limit)),
                time_of_day(18.0 + jobs_full)
            ),
        )
        .hint("First the limit: the larger of 10 000 and twice the job count plus four times the nodes. Then the records an hour.")
        .text(
            r##"
**Changing a running cluster.** `systemctl restart slurmd` restarts the daemon, not your jobs, whose slurmstepd processes live on. For a changed `slurm.conf` there is `scontrol reconfigure`: "Instruct all slurmctld and slurmd daemons to re-read the configuration file", without interrupting running jobs; since 23.11 by "creating new processes for the daemons, then passing control to the new processes when or if they start up successfully", so a broken file leaves the old configuration running. It "will not be able to change the daemons' listening TCP port settings or authentication mechanism": those need a restart.

Upgrades follow `upgrades.html`. A major release comes every six months (25.05, 25.11, 26.05, 26.11), and "Starting with version 24.11, Slurm is compatible with the three previous major releases": 26.11 talks to 26.05, 25.11 and 25.05. The source agrees: `SLURM_MIN_PROTOCOL_VERSION` is `DEC_SLURM_VER(SLURM_PROTOCOL_VERSION, 3)`. The order follows from who may be older than whom: slurmdbd "must be at the same or higher major release number as the slurmctld daemon(s)", and "Rolling upgrades are also possible if the slurmctld is upgraded first". So slurmdbd, then slurmctld, then the slurmd daemons, then the login nodes' commands. "Reverting an upgrade (or downgrading) is not supported once any of the Slurm daemons have been started": each converts its state files or database on its first start, and slurmdbd "may be unresponsive for tens of minutes while it updates the database to the new schema", a wait the controller's queue must outlast.
"##,
        )
        .figure(
            fig("slurm-upgrade"),
            "A cluster at Slurm 24.11, as a model. Pick a release for slurmdbd, slurmctld and slurmd; the model upgrades the login node's commands with the compute nodes. A line joins two parts that must talk, checked by `upgrades.html`'s rules: the side allowed to be newer (slurmdbd towards slurmctld and the commands, slurmctld towards slurmd and the commands) may be the same release or up to three newer, never older. A downgrade is refused. Below, the steps you took, and whether any of them broke a line. The model has no jobs: on a real cluster, between the hops, wait until every job started under 24.11 has ended.",
        )
        .goal(
            "rolling",
            "Upgrade the whole cluster from 24.11 to 26.11, one daemon at a time, without ever breaking a line.",
            fig("slurm-upgrade"),
            "done=1&clean=1",
            "Two hops. 26.11 accepts 26.05, 25.11 and 25.05, not 24.11, so the cluster must stop at a release in between that still accepts 24.11: 25.05, 25.11 or 26.05. For example slurmdbd to 26.05, then slurmctld, then slurmd; then slurmdbd to 26.11, slurmctld, slurmd. In each hop slurmdbd goes first because it must never be older than the controller, and the controller before the nodes for the same reason. `upgrades.html`: \"It is required to perform upgrades from incompatible prior versions in steps\".
\nBetween the hops, wait until every job started under 24.11 has ended. Its slurmstepd processes stay at 24.11 after slurmd is upgraded, and the page says: \"Before considering the upgrade complete, wait for all jobs that were already running to finish\", and \"upgrading outside of their compatibility window will result in the jobs being killed and job accounting being lost.\"
\nThe traps the figure shows: the controller first leaves it newer than slurmdbd, and its records pile up in the queue of the last step; slurmdbd straight to 26.11 is four releases ahead of a 24.11 controller; and the login node left behind at 24.11 cannot run `sacct` against a 26.11 slurmdbd.",
        )
        .hint("Which releases does 26.11 accept? Find one in between that also accepts 24.11, and go there first, database first.")
        .order(
            "upgradeorder",
            "Put a major upgrade of a running cluster in the order `upgrades.html` gives.",
            &[
                "Back up the accounting database and StateSaveLocation",
                "Upgrade and start slurmdbd",
                "Raise SlurmdTimeout and SlurmctldTimeout, and run scontrol reconfigure",
                "Upgrade and restart slurmctld",
                "Upgrade and restart slurmd on the compute nodes",
                "Restore the timeouts, and run scontrol reconfigure",
                "Upgrade the login nodes' commands",
            ],
            "Backups first, because a downgrade is not supported once a daemon has started: the page's procedure begins with \"Create backups\". Then slurmdbd, which must never be older than the controller and may take tens of minutes to convert the database while the controller queues its records.
\nAfter slurmdbd, before the controller stops: raise the timeouts. It is step 1 of the page's slurmctld procedure (\"Increase configured SlurmdTimeout and SlurmctldTimeout values and execute scontrol reconfig\"), because \"If the timeout is reached, nodes may be marked DOWN and their jobs killed\", and a slurmd restart that takes longer than the time it takes to mark a node is exactly that, as the second figure showed. Then slurmctld, which must never be older than the slurmd daemons; then the nodes. Restoring the timeouts is the last step of that same procedure and closes the window in which a truly dead node would go unnoticed for long. The login nodes' commands come after the core daemons: \"After core Slurm components have been upgraded, upgrade additional components along with their systemd unit files (if used) and client commands\".",
        )
        .hint("Each daemon must be at least as new as everything that talks to it. And when must the timeouts be raised: before what stops, and after what?")
        .text(
            "**What you can do now**

- Name Slurm's daemons, what each owns, their ports, and how they authenticate, and say why MUNGE needs synchronised clocks.
- Follow a batch job through its messages, from `REQUEST_SUBMIT_BATCH_JOB` to the end record in slurmdbd, and count the slurmstepd processes of a job.
- Say what a dead controller, slurmd, slurmdbd or MUNGE stops, and what runs on regardless.
- Compute when a silent node is flagged and marked DOWN from `SlurmdTimeout`, and why it stays DOWN.
- Say which jobs a controller crash loses, kills or runs twice, and why a clean stop loses none.
- Compute how long the controller can queue accounting records, and read `sdiag`.
- Upgrade a cluster in an order that never breaks it, and know when it takes two hops.

Next: the other kind of scheduler, in which the control loop, not a queue, is the centre: Kubernetes.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// Seconds as a clock: "0:20:04".
fn clock(seconds: u32) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The time of day `hours` after midnight, past days dropped, to the
/// nearest minute, as "hh:mm".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn time_of_day(hours: f64) -> String {
    let minutes = (hours * 60.0).round() as u32 % (24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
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

// One job's life as messages between the daemons.

/// What may be broken in the job's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Ctld,
    Dbd,
    Slurmd,
    Clock,
}

const FAULTS: [Fault; 5] = [
    Fault::None,
    Fault::Ctld,
    Fault::Dbd,
    Fault::Slurmd,
    Fault::Clock,
];
const FAULT_NAMES: [&str; 5] = [
    "nothing",
    "slurmctld",
    "slurmdbd",
    "slurmd on c2",
    "c2's clock",
];

/// Where a message starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Login,
    Ctld,
    Dbd,
    C1,
    C2,
}

/// One message of the job's life.
struct Msg {
    /// Who sends to whom.
    arrows: &'static [(Place, Place)],
    /// What happens, in a sentence.
    text: &'static str,
    /// How many accounting records it sends to slurmdbd.
    records: u32,
    /// Seconds after the previous message that it happens.
    after: u32,
}

const MSGS: [Msg; 12] = [
    Msg {
        arrows: &[(Place::Login, Place::Ctld)],
        text: "sbatch sends REQUEST_SUBMIT_BATCH_JOB; slurmctld answers with job 4242, PENDING.",
        records: 0,
        after: 0,
    },
    Msg {
        arrows: &[(Place::Ctld, Place::Dbd)],
        text: "slurmctld sends the pending job's record to slurmdbd.",
        records: 1,
        after: 0,
    },
    Msg {
        arrows: &[(Place::Ctld, Place::Dbd)],
        text: "The scheduler gives 4242 c1 and c2: RUNNING. Its start record goes to slurmdbd.",
        records: 1,
        after: 1,
    },
    Msg {
        arrows: &[(Place::Ctld, Place::C1)],
        text: "slurmctld sends REQUEST_BATCH_JOB_LAUNCH to slurmd on c1, the first node.",
        records: 0,
        after: 0,
    },
    Msg {
        arrows: &[],
        text: "slurmd on c1 starts slurmstepd for 4242.batch, which runs the script as you.",
        records: 1,
        after: 1,
    },
    Msg {
        arrows: &[(Place::C1, Place::Ctld)],
        text: "srun sends REQUEST_JOB_STEP_CREATE; slurmctld answers with step 4242.0 and a signed credential.",
        records: 0,
        after: 1,
    },
    Msg {
        arrows: &[(Place::C1, Place::C2)],
        text: "srun sends REQUEST_LAUNCH_TASKS to slurmd on c1, which forwards it to c2.",
        records: 0,
        after: 0,
    },
    Msg {
        arrows: &[],
        text: "Each slurmd starts slurmstepd for 4242.0; it makes the step's cgroup and forks the task. The tasks run 20 minutes.",
        records: 1,
        after: 1,
    },
    Msg {
        arrows: &[(Place::C2, Place::C1), (Place::C1, Place::Ctld)],
        text: "The tasks end; c2's slurmstepd reports to c1's, which sends REQUEST_STEP_COMPLETE to slurmctld.",
        records: 1,
        after: 1200,
    },
    Msg {
        arrows: &[(Place::C1, Place::Ctld), (Place::Ctld, Place::Dbd)],
        text: "The script ends: REQUEST_COMPLETE_BATCH_SCRIPT. slurmctld records 4242 COMPLETED and sends its end records (batch step, job) to slurmdbd; squeue shows CG.",
        records: 2,
        after: 1,
    },
    Msg {
        arrows: &[(Place::Ctld, Place::C1), (Place::Ctld, Place::C2)],
        text: "slurmctld sends REQUEST_TERMINATE_JOB to both slurmd; each kills what is left and runs the epilog.",
        records: 0,
        after: 0,
    },
    Msg {
        arrows: &[(Place::C1, Place::Ctld), (Place::C2, Place::Ctld)],
        text: "Both slurmd answer MESSAGE_EPILOG_COMPLETE: c1 and c2 are free.",
        records: 0,
        after: 1,
    },
];

/// The model's `SlurmdTimeout`, `MessageTimeout` and `requeue_delay` (by
/// default `cred_expire`).
const LIFE_TIMEOUT: u32 = 300;
const LIFE_MSG: u32 = 10;
const CRED_EXPIRE: u32 = 120;

/// One job's life through the daemons, with one part broken at a time.
#[derive(Clone, Debug)]
pub struct Life {
    /// The next message, 0 to 11; 12 when the job is over.
    next: usize,
    clock: u32,
    /// When the next message is due.
    due: u32,
    fault: Fault,
    /// When c2 stopped answering, while it does not.
    silent: Option<u32>,
    flagged: bool,
    down: bool,
    failed: bool,
    requeues: u32,
    /// The controller was down while the job held nodes.
    gap: bool,
    queued: u32,
    stored: u32,
    /// The arrows of the last thing that happened, and whether it failed.
    shown: Vec<(Place, Place)>,
    bad: bool,
    said: String,
}

impl Life {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            next: 0,
            clock: 0,
            due: 0,
            fault: Fault::None,
            silent: None,
            flagged: false,
            down: false,
            failed: false,
            requeues: 0,
            gap: false,
            queued: 0,
            stored: 0,
            shown: Vec::new(),
            bad: false,
            said: "Press Next message to submit job 4242.".to_owned(),
        }
    }

    fn holds_nodes(&self) -> bool {
        (3..=11).contains(&self.next)
    }

    /// The job's state as the controller records it: COMPLETED (or FAILED)
    /// from the batch script's completion, while the nodes still clean up.
    fn state(&self) -> &'static str {
        match self.next {
            0 => "not submitted",
            1 | 2 => "PENDING",
            3..=9 => "RUNNING",
            _ if self.failed => "FAILED",
            _ => "COMPLETED",
        }
    }

    /// What `squeue` shows: CG until the epilogs are done.
    fn short_state(&self) -> &'static str {
        match self.next {
            0 => "",
            1 | 2 => "PD",
            3..=9 => "R",
            10 | 11 => "CG",
            _ => "done",
        }
    }

    fn c2_silent(&self) -> bool {
        self.silent.is_some()
    }

    /// Whether the next message needs the controller.
    fn needs_ctld(&self) -> bool {
        !matches!(self.next, 4 | 6 | 7)
    }

    /// Whether the next message waits for c2 to answer.
    fn waits_for_c2(&self) -> bool {
        self.c2_silent()
            && !self.down
            && match self.next {
                8 => self.fault == Fault::Clock,
                10 | 11 => true,
                _ => false,
            }
    }

    fn record(&mut self, n: u32) -> String {
        if self.fault == Fault::Dbd {
            self.queued += n;
            format!(
                " slurmdbd is down: {} in slurmctld ({} queued).",
                if n == 1 {
                    "the record waits"
                } else {
                    "the records wait"
                },
                self.queued
            )
        } else {
            self.stored += n;
            String::new()
        }
    }

    /// The controller marks c2 DOWN, and what that does to the job.
    fn mark_down(&mut self, at: u32) {
        self.clock = self.clock.max(at);
        self.down = true;
        self.flagged = true;
        self.bad = true;
        self.shown = vec![(Place::Ctld, Place::C2)];
        if (3..=9).contains(&self.next) {
            self.requeues += 1;
            self.next = 2;
            self.failed = false;
            self.due = self.clock + CRED_EXPIRE;
            self.said = format!(
                "At {} slurmctld marks c2 DOWN (Not responding). Job 4242 is killed on both nodes and requeued: PENDING again, eligible in {CRED_EXPIRE} s; sacct -D shows the run as NODE_FAIL.",
                clock(self.clock)
            );
        } else if self.holds_nodes() {
            self.said = format!(
                "At {} slurmctld marks c2 DOWN (Not responding); the job, already ending, completes without it.",
                clock(self.clock)
            );
        } else {
            self.said = format!(
                "At {} slurmctld marks c2 DOWN (Not responding).",
                clock(self.clock)
            );
        }
    }

    #[allow(clippy::too_many_lines)]
    fn step(&mut self) {
        if self.next >= MSGS.len() {
            self.said = "The job is over: press Start again to play it once more.".to_owned();
            return;
        }
        self.shown.clear();
        self.bad = false;
        let n = self.next + 1;
        // The controller's pings, while c2 is silent.
        if let Some(silent) = self.silent
            && !self.down
        {
            let (flag_at, down_at) = ping_times(LIFE_TIMEOUT, LIFE_MSG, silent);
            let waiting = self.waits_for_c2();
            if !self.flagged && (flag_at <= self.due || waiting) {
                self.clock = self.clock.max(flag_at);
                self.flagged = true;
                self.bad = true;
                self.shown = vec![(Place::Ctld, Place::C2)];
                self.said = format!(
                    "At {} a ping to c2 has had no answer for MessageTimeout: c2 is flagged not responding, and sinfo adds a *.",
                    clock(self.clock)
                );
                return;
            }
            if down_at <= self.due || waiting {
                self.mark_down(down_at);
                return;
            }
        }
        let at = self.clock.max(self.due);
        if self.fault == Fault::Ctld && self.needs_ctld() {
            self.bad = true;
            self.shown = MSGS[self.next].arrows.to_vec();
            match self.next {
                0 => {
                    self.clock = at + LIFE_MSG;
                    self.said = "sbatch tries for MessageTimeout (10 s) and fails: Unable to contact slurm controller (connect failure). No job exists.".to_owned();
                }
                5 => {
                    self.clock = at + LIFE_MSG;
                    self.failed = true;
                    self.next = 9;
                    self.due = self.clock + 1;
                    self.said = "srun cannot reach slurmctld: Unable to create step for job 4242: Unable to contact slurm controller (connect failure). The script ends with that error.".to_owned();
                }
                8 => {
                    self.clock = if self.clock < self.due { at } else { at + 60 };
                    self.said = format!(
                        "At {} the tasks are done, but slurmctld does not answer: slurmstepd retries REQUEST_STEP_COMPLETE every 60 s.",
                        clock(self.clock)
                    );
                }
                9 => {
                    self.clock = if self.clock < self.due { at } else { at + 15 };
                    self.said = format!(
                        "At {} the script is done, but slurmctld does not answer: slurmstepd retries REQUEST_COMPLETE_BATCH_SCRIPT every 15 s.",
                        clock(self.clock)
                    );
                }
                _ => {
                    self.clock = at + 60;
                    self.said = format!(
                        "Message {n} waits: slurmctld is down, so nothing is scheduled, launched or ended. It is {} now.",
                        clock(self.clock)
                    );
                }
            }
            return;
        }
        if self.next == 6 && self.c2_silent() {
            self.clock = at;
            self.bad = true;
            self.shown = MSGS[6].arrows.to_vec();
            self.failed = true;
            self.next = 9;
            self.due = self.clock + 1;
            self.said = "c2 does not take the launch: srun reports the launch failed on c2, ends step 4242.0, and the script ends with srun's error.".to_owned();
            return;
        }
        if self.next == 2 && self.down {
            self.clock = at + 60;
            self.bad = true;
            self.said = format!(
                "4242 waits for two nodes: c2 is DOWN and stays DOWN (ReturnToService=0). Press c2 to resume it. It is {} now.",
                clock(self.clock)
            );
            return;
        }
        if self.waits_for_c2() {
            // Only reached when DOWN lies past the due time: wait for it.
            self.clock = at;
            return;
        }
        // The message happens.
        self.clock = at;
        let msg = &MSGS[self.next];
        self.shown = msg
            .arrows
            .iter()
            .copied()
            .filter(|&(a, b)| !(self.down && (a == Place::C2 || b == Place::C2)))
            .collect();
        let mut said = format!("{n}. {}", msg.text);
        if self.next == 9 && self.failed {
            said = format!(
                "{n}. The script ends with srun's error: REQUEST_COMPLETE_BATCH_SCRIPT. slurmctld records 4242 FAILED and sends its end records to slurmdbd."
            );
        }
        if msg.records > 0 {
            said.push_str(&self.record(msg.records));
        }
        self.said = said;
        self.next += 1;
        if let Some(next) = MSGS.get(self.next) {
            self.due = self.clock + next.after;
        }
    }

    fn set_fault(&mut self, to: Fault) {
        if to == self.fault {
            return;
        }
        let mut said = String::new();
        match self.fault {
            Fault::None => {}
            Fault::Ctld => {
                said =
                    "slurmctld restarts and reloads its state from StateSaveLocation.".to_owned();
            }
            Fault::Dbd => {
                said = format!(
                    "slurmdbd is back; slurmctld sends it the {} queued.",
                    if self.queued == 1 {
                        "1 record".to_owned()
                    } else {
                        format!("{} records", self.queued)
                    }
                );
                self.stored += self.queued;
                self.queued = 0;
            }
            Fault::Slurmd | Fault::Clock => {
                self.silent = None;
                if self.down {
                    said = "c2 answers again, but stays DOWN (ReturnToService=0) until an administrator resumes it: press c2.".to_owned();
                } else {
                    self.flagged = false;
                    said = "c2 answers again before it was marked DOWN: slurmd registers, reports its running steps, and nothing is lost.".to_owned();
                }
            }
        }
        self.fault = to;
        let now = match to {
            Fault::None => String::new(),
            Fault::Ctld => {
                if self.holds_nodes() {
                    self.gap = true;
                }
                "slurmctld is stopped. Running tasks run on.".to_owned()
            }
            Fault::Dbd => "slurmdbd is stopped. Jobs do not notice; sacct does.".to_owned(),
            Fault::Slurmd => {
                if !self.down {
                    self.silent = Some(self.clock);
                }
                "slurmd on c2 is stopped. Its slurmstepd processes, and your tasks, run on."
                    .to_owned()
            }
            Fault::Clock => {
                if !self.down {
                    self.silent = Some(self.clock);
                }
                "c2's clock is 10 minutes slow: MUNGE refuses its credentials, and c2 refuses the others'."
                    .to_owned()
            }
        };
        self.said = [said, now]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.shown.clear();
        self.bad = false;
    }

    fn resume(&mut self) {
        if !self.down {
            self.said = "c2 is not DOWN; there is nothing to resume.".to_owned();
        } else if self.c2_silent() {
            self.said = "scontrol update NodeName=c2 State=RESUME: c2 must register first, and it does not answer. Repair it, then resume it.".to_owned();
        } else {
            self.down = false;
            self.flagged = false;
            self.said = "scontrol update NodeName=c2 State=RESUME: c2 registers and is IDLE again."
                .to_owned();
        }
    }

    fn node_state(&self, c2: bool) -> String {
        let base = if c2 && self.down {
            "down"
        } else if self.holds_nodes() {
            "alloc"
        } else {
            "idle"
        };
        let star = c2 && self.flagged && (self.down || self.c2_silent());
        format!("{base}{}", if star { "*" } else { "" })
    }

    fn squeue(&self) -> String {
        if self.fault == Fault::Ctld {
            "squeue: error, slurmctld does not answer".to_owned()
        } else if self.next == 0 {
            "squeue: no job yet".to_owned()
        } else if self.next >= MSGS.len() {
            format!(
                "squeue: 4242 gone (after MinJobAge); it ended {}",
                self.state()
            )
        } else if self.holds_nodes() {
            format!("squeue: 4242 {} on c[1-2]", self.short_state())
        } else {
            format!(
                "squeue: 4242 PD{}",
                if self.requeues > 0 { ", requeued" } else { "" }
            )
        }
    }

    fn sinfo(&self) -> String {
        if self.fault == Fault::Ctld {
            "sinfo: error, slurmctld does not answer".to_owned()
        } else {
            format!(
                "sinfo: c1 {}, c2 {}",
                self.node_state(false),
                self.node_state(true)
            )
        }
    }

    fn sacct(&self) -> String {
        if self.fault == Fault::Dbd {
            format!(
                "sacct: error, no slurmdbd ({} queued in slurmctld)",
                self.queued
            )
        } else {
            format!(
                "sacct: {} records stored{}",
                self.stored,
                if self.requeues > 0 {
                    "; -D shows a NODE_FAIL run"
                } else {
                    ""
                }
            )
        }
    }
}

/// Where an arrow between two places runs.
fn ends(from: Place, to: Place) -> ((f64, f64), (f64, f64)) {
    match (from, to) {
        (Place::Login, Place::Ctld) => ((122.0, 52.0), (140.0, 52.0)),
        (Place::Ctld, Place::Dbd) => ((260.0, 52.0), (278.0, 52.0)),
        (Place::Ctld, Place::C1) => ((176.0, 80.0), (110.0, 122.0)),
        (Place::C1, Place::Ctld) => ((110.0, 122.0), (176.0, 80.0)),
        (Place::Ctld, Place::C2) => ((224.0, 80.0), (290.0, 122.0)),
        (Place::C2, Place::Ctld) => ((290.0, 122.0), (224.0, 80.0)),
        (Place::C1, Place::C2) => ((178.0, 166.0), (222.0, 166.0)),
        (Place::C2, Place::C1) => ((222.0, 180.0), (178.0, 180.0)),
        _ => ((200.0, 100.0), (200.0, 100.0)),
    }
}

impl Figure for Life {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let shown_n = if self.next >= MSGS.len() {
            "all 12 messages done".to_owned()
        } else {
            format!("next: message {} of 12", self.next + 1)
        };
        svg.text(
            (4.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "Job 4242, {}, at {}; {shown_n}",
                self.state(),
                clock(self.clock)
            ),
        );
        // The hosts at the top.
        let tops: [(f64, &str, Vec<String>, bool); 3] = [
            (
                4.0,
                "login node",
                vec!["sbatch, srun".to_owned(), "squeue, sacct".to_owned()],
                false,
            ),
            (
                142.0,
                "controller",
                vec![
                    "slurmctld :6817".to_owned(),
                    if self.fault == Fault::Ctld {
                        "STOPPED".to_owned()
                    } else {
                        "state on disk".to_owned()
                    },
                ],
                self.fault == Fault::Ctld,
            ),
            (
                280.0,
                "database host",
                vec![
                    if self.fault == Fault::Dbd {
                        "slurmdbd STOPPED".to_owned()
                    } else {
                        "slurmdbd :6819".to_owned()
                    },
                    "MariaDB :3306".to_owned(),
                ],
                self.fault == Fault::Dbd,
            ),
        ];
        for (x, name, lines, broken) in &tops {
            let class = if *broken { "lf-fill-bad" } else { "lf-box" };
            svg.rect((*x, 24.0, 116.0, 56.0), 4.0, class);
            svg.text((*x + 8.0, 40.0), "lf-small lf-bold", name);
            for (i, line) in lines.iter().enumerate() {
                svg.text((*x + 8.0, 56.0 + 14.0 * i as f64), "lf-small", line);
            }
        }
        // The compute nodes.
        for (i, x) in [4.0, 224.0].into_iter().enumerate() {
            let c2 = i == 1;
            let broken = c2 && self.c2_silent();
            let class = if c2 && self.down {
                "lf-fill-bad"
            } else if broken {
                "lf-fill-warn"
            } else {
                "lf-box"
            };
            let name = if c2 { "c2" } else { "c1" };
            let mut lines = vec![if c2 && self.fault == Fault::Slurmd {
                "slurmd STOPPED".to_owned()
            } else {
                "slurmd :6818".to_owned()
            }];
            if c2 && self.fault == Fault::Clock {
                lines.push("clock 10 min slow".to_owned());
            }
            if !c2 && (5..=9).contains(&self.next) {
                lines.push("slurmstepd 4242.batch".to_owned());
            }
            if self.next == 8 {
                lines.push("slurmstepd 4242.0".to_owned());
                lines.push("  task running".to_owned());
            }
            let state = self.node_state(c2);
            let draw_node = |s: &mut Svg| {
                s.rect((x, 124.0, 172.0, 96.0), 4.0, class);
                s.text((x + 8.0, 140.0), "lf-small lf-bold", name);
                s.text((x + 164.0, 140.0), "lf-end lf-small", &state);
                for (k, line) in lines.iter().enumerate() {
                    s.text((x + 8.0, 158.0 + 14.0 * k as f64), "lf-small lf-mono", line);
                }
            };
            if c2 {
                svg.hit("resume", "Resume c2 with scontrol update", draw_node);
            } else {
                draw_node(&mut svg);
            }
        }
        // The last messages.
        let class = if self.bad {
            "lf-bad-line lf-dash"
        } else {
            "lf-accent-line"
        };
        for &(from, to) in &self.shown {
            let (a, b) = ends(from, to);
            svg.arrow(a, b, class);
        }
        // What the commands would say.
        let lines = wrap(&self.said, 62);
        for (i, line) in lines.iter().take(4).enumerate() {
            svg.text((4.0, 236.0 + 14.0 * i as f64), "lf-small", line);
        }
        svg.text((4.0, 298.0), "lf-small lf-muted", &self.squeue());
        svg.text((4.0, 314.0), "lf-small lf-muted", &self.sinfo());
        svg.text((4.0, 330.0), "lf-small lf-muted", &self.sacct());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = FAULTS.iter().position(|f| *f == self.fault).unwrap_or(0);
        vec![
            button("next", "Next message", true),
            pick("break", "Break", &FAULT_NAMES, chosen),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("break")
            && let Some(&f) = FAULTS.get(i)
        {
            self.set_fault(f);
        }
        if action.hit("resume").is_some() {
            self.resume();
        }
        match action.pressed() {
            Some("next") => self.step(),
            Some("reset") => *self = Self::new(&fig("slurm-life")),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "At {}, job 4242 is {}; {}; {}; {}; {}",
            clock(self.clock),
            self.state(),
            if self.fault == Fault::None {
                "nothing is broken".to_owned()
            } else {
                format!(
                    "{} is broken",
                    FAULT_NAMES[FAULTS.iter().position(|f| *f == self.fault).unwrap_or(0)]
                )
            },
            self.squeue(),
            self.sinfo(),
            self.said
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gap" => flag(want, self.gap),
            "state" => want == self.state(),
            "requeued" => flag(want, self.requeues > 0),
            "down" => flag(want, self.down),
            _ => false,
        })
    }
}

// A node that stops answering.

const DOWN_SPAN: u32 = 1400;
const DOWN_X0: f64 = 34.0;
const DOWN_SCALE: f64 = 0.2525;

fn dx(t: u32) -> f64 {
    DOWN_X0 + f64::from(t.min(DOWN_SPAN)) * DOWN_SCALE
}

/// A silent node on the controller's ping time line.
#[derive(Clone, Debug)]
pub struct Down {
    timeout: u32,
    msg: u32,
    silent: u32,
    requeue: bool,
}

impl Down {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            timeout: 300,
            msg: 10,
            silent: 250,
            requeue: true,
        }
    }

    fn times(&self) -> (u32, u32) {
        ping_times(self.timeout, self.msg, self.silent)
    }

    fn last_answer(&self) -> u32 {
        passes(self.timeout, self.silent, self.silent)
            .iter()
            .filter(|p| p.1 == 1)
            .map(|p| p.0)
            .max()
            .unwrap_or(0)
    }

    fn fate(&self) -> String {
        let (_, down) = self.times();
        if self.requeue {
            format!(
                "Job 4300 requeued at {down} s; may start again at {} s.",
                down + CRED_EXPIRE
            )
        } else {
            format!("Job 4300 ends NODE_FAIL at {down} s, ExitCode 1:0.")
        }
    }
}

impl Figure for Down {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (flag_at, down) = self.times();
        let step = ping_interval(self.timeout);
        svg.text(
            (4.0, 13.0),
            "lf-small lf-muted",
            "Seconds since c2 registered",
        );
        // The axis.
        svg.line((DOWN_X0, 32.0), (dx(DOWN_SPAN), 32.0), "lf-rule");
        for t in (0..=DOWN_SPAN).step_by(200) {
            svg.line((dx(t), 28.0), (dx(t), 36.0), "lf-rule");
            // The last label ends at its tick, inside the figure.
            let (x, class) = if t == DOWN_SPAN {
                (dx(t) + 2.0, "lf-end lf-small lf-muted")
            } else {
                (dx(t), "lf-mid lf-small lf-muted")
            };
            svg.text((x, 26.0), class, &t.to_string());
        }
        // The ping passes.
        svg.text((4.0, 58.0), "lf-small", "pings");
        for (t, what) in passes(self.timeout, self.silent, down.min(DOWN_SPAN)) {
            let x = dx(t);
            match what {
                1 => {
                    svg.circle((x, 54.0), 3.0, "lf-dot");
                }
                2 => {
                    svg.circle((x, 54.0), 3.0, "lf-box lf-bad-line");
                }
                _ => {
                    svg.line((x, 51.0), (x, 57.0), "lf-rule");
                }
            }
        }
        // The node.
        svg.text((4.0, 84.0), "lf-small", "c2");
        let segments = [
            (0, self.silent, "lf-fill-good", "answers"),
            (self.silent, down, "lf-fill-warn", "silent"),
            (down, DOWN_SPAN, "lf-fill-bad", "DOWN"),
        ];
        for (a, b, class, word) in segments {
            if a >= b {
                continue;
            }
            let w = dx(b) - dx(a);
            svg.rect((dx(a), 74.0, w, 14.0), 2.0, class);
            if w > 50.0 {
                svg.text((dx(a) + 4.0, 85.0), "lf-small", word);
            }
        }
        // The job.
        svg.text((4.0, 112.0), "lf-small", "job");
        svg.rect((DOWN_X0, 102.0, dx(down) - DOWN_X0, 14.0), 2.0, "lf-c1");
        if down < DOWN_SPAN {
            let (class, word) = if self.requeue {
                ("lf-soft", "PENDING")
            } else {
                ("lf-fill-bad", "NODE_FAIL")
            };
            let w = dx(DOWN_SPAN) - dx(down);
            svg.rect((dx(down), 102.0, w, 14.0), 2.0, class);
            if w > 60.0 {
                svg.text((dx(down) + 4.0, 113.0), "lf-small", word);
            }
        }
        if dx(down) - DOWN_X0 > 70.0 {
            svg.text((DOWN_X0 + 4.0, 113.0), "lf-small", "RUNNING 4300");
        }
        // The moments.
        let marks = [
            (self.silent, "lf-line lf-dash"),
            (flag_at, "lf-accent-line lf-dash"),
            (down, "lf-bad-line"),
        ];
        for (t, class) in marks {
            if t <= DOWN_SPAN {
                svg.line((dx(t), 42.0), (dx(t), 68.0), class);
            }
        }
        if flag_at <= DOWN_SPAN {
            svg.text((dx(flag_at) + 3.0, 47.0), "lf-small lf-accent", "*");
        }
        // The legend.
        svg.circle((40.0, 140.0), 3.0, "lf-dot");
        svg.text((48.0, 144.0), "lf-small", "answered");
        svg.circle((128.0, 140.0), 3.0, "lf-box lf-bad-line");
        svg.text((136.0, 144.0), "lf-small", "no answer");
        svg.line((222.0, 137.0), (222.0, 143.0), "lf-rule");
        svg.text((230.0, 144.0), "lf-small", "pass skipped c2");
        // The story in words.
        let lines = [
            format!("A pass every SlurmdTimeout/3 = {step} s; c2 is pinged"),
            format!("only when its last answer is more than {step} s old."),
            format!(
                "c2 answered the ping of {} s (recorded 1 s later);",
                self.last_answer()
            ),
            format!("it went silent at {} s.", self.silent),
            format!(
                "MessageTimeout {} s: flagged not responding at {flag_at} s.",
                self.msg
            ),
            format!(
                "Marked DOWN at {down} s, {} s after it went silent.",
                down - self.silent
            ),
            self.fate(),
            {
                let (least, most) = delays(self.timeout);
                format!("Silent to DOWN at this SlurmdTimeout: {least} s to {most} s.")
            },
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((4.0, 166.0 + 17.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "timeout",
                "SlurmdTimeout",
                (30.0, 600.0, 15.0),
                f64::from(self.timeout),
                format!("{} s", self.timeout),
            ),
            slider(
                "msg",
                "MessageTimeout",
                (5.0, 60.0, 5.0),
                f64::from(self.msg),
                format!("{} s", self.msg),
            ),
            slider(
                "silent",
                "c2 goes silent at",
                (10.0, 400.0, 10.0),
                f64::from(self.silent),
                format!("{} s", self.silent),
            ),
            pick(
                "policy",
                "The job",
                &["requeue (default)", "--no-requeue"],
                usize::from(!self.requeue),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("timeout") {
            self.timeout = stop(v / 15.0, 2, 40) * 15;
        }
        if let Some(v) = action.set("msg") {
            self.msg = stop(v / 5.0, 1, 12) * 5;
        }
        if let Some(v) = action.set("silent") {
            self.silent = stop(v / 10.0, 1, 40) * 10;
        }
        if let Some(i) = action.picked("policy") {
            self.requeue = i == 0;
        }
    }

    fn readout(&self) -> String {
        let (flag_at, down) = self.times();
        let (_, most) = delays(self.timeout);
        format!(
            "With SlurmdTimeout {} s the controller pings every {} s; c2, silent from {} s, is flagged not responding at {flag_at} s and marked DOWN at {down} s, {} s later, and at worst {most} s after going silent. {}",
            self.timeout,
            ping_interval(self.timeout),
            self.silent,
            down - self.silent,
            self.fate()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "largest" => flag(
                want,
                delays(self.timeout).1 <= 180 && delays(self.timeout + 15).1 > 180,
            ),
            "timeout" => is(want, f64::from(self.timeout)),
            "within" => flag(want, self.times().1 - self.silent <= 180),
            _ => false,
        })
    }
}

// The controller's state, and a restart at a moment.

/// A change the controller makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    Submit,
    Start(&'static str),
    End,
}

const JOBS: [u32; 4] = [4300, 4301, 4302, 4303];
/// Second, job (an index of `JOBS`), change.
const EVENTS: [(u32, usize, Ev); 7] = [
    (4, 0, Ev::End),
    (7, 1, Ev::Submit),
    (10, 1, Ev::Start("c1")),
    (19, 2, Ev::Submit),
    (22, 2, Ev::Start("c2")),
    (31, 3, Ev::Submit),
    (34, 1, Ev::End),
];
const STATE_SPAN: u32 = 40;
/// `SAVE_MAX_WAIT`, seconds.
const SAVE_WAIT: u32 = 5;

/// A job's state as some set of changes has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Js {
    None,
    Pending,
    Running(&'static str),
    Done,
}

/// What the restarted controller makes of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Absent,
    Fine(Js),
    /// Submitted after the last save: the id sbatch printed is gone.
    Lost,
    /// Started, unknown to the files: killed on its node as an orphan.
    Orphan,
    /// Running, PENDING in the files: killed, queued again.
    Rerun,
    /// Ended, RUNNING in the files: requeued, run a second time.
    Twice,
    /// No state at all.
    Cancelled,
}

/// The moments the controller's state-save thread starts a save, by the
/// rule of `slurmctld_state_save()`: as soon as a change is pending, but no
/// sooner than `SAVE_MAX_WAIT` after the previous save began. The model's
/// last save before 0 is long past, and a save takes no time.
fn save_times() -> Vec<u32> {
    let mut out = Vec::new();
    let mut pending: Option<u32> = None;
    let mut last: Option<u32> = None;
    for &(t, _, _) in &EVENTS {
        if pending.is_some_and(|p| t <= p) {
            continue;
        }
        if let Some(p) = pending {
            out.push(p);
            last = Some(p);
        }
        pending = Some(last.map_or(t, |l| t.max(l + SAVE_WAIT)));
    }
    out.extend(pending);
    out
}

/// When a change made at `t` reaches the files.
fn saved_at(t: u32) -> u32 {
    save_times()
        .into_iter()
        .find(|&s| s >= t)
        .unwrap_or(u32::MAX)
}

fn job_state(job: usize, included: impl Fn(u32) -> bool) -> Js {
    let mut s = if job == 0 {
        Js::Running("c1")
    } else {
        Js::None
    };
    for &(t, j, ev) in &EVENTS {
        if j == job && included(t) {
            s = match ev {
                Ev::Submit => Js::Pending,
                Ev::Start(node) => Js::Running(node),
                Ev::End => Js::Done,
            };
        }
    }
    s
}

const KINDS: [&str; 3] = ["clean stop", "crash", "empty state"];

/// slurmctld's state files, stopped at a moment.
#[derive(Clone, Debug)]
pub struct State {
    at: u32,
    kind: usize,
    dbd_down: bool,
}

impl State {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            at: 23,
            kind: 1,
            dbd_down: false,
        }
    }

    fn real(&self, job: usize) -> Js {
        job_state(job, |t| t <= self.at)
    }

    fn saved(&self, job: usize) -> Js {
        if self.kind == 0 {
            self.real(job)
        } else {
            job_state(job, |t| saved_at(t) <= self.at)
        }
    }

    /// The last save begun by the stop; 0 for the one before the model.
    fn last_save(&self) -> u32 {
        save_times()
            .into_iter()
            .filter(|&s| s <= self.at)
            .max()
            .unwrap_or(0)
    }

    fn fate(&self, job: usize) -> Fate {
        let real = self.real(job);
        if self.kind == 2 {
            return match real {
                Js::None => Fate::Absent,
                Js::Done => Fate::Fine(Js::Done),
                _ => Fate::Cancelled,
            };
        }
        match (self.saved(job), real) {
            (Js::None, Js::None) => Fate::Absent,
            (a, b) if a == b => Fate::Fine(b),
            (Js::None, Js::Running(_)) => Fate::Orphan,
            (Js::None, _) => Fate::Lost,
            (Js::Pending, Js::Running(_)) => Fate::Rerun,
            (Js::Running(_) | Js::Pending, Js::Done) => Fate::Twice,
            (_, b) => Fate::Fine(b),
        }
    }

    fn harm(&self) -> usize {
        (0..JOBS.len())
            .filter(|&j| !matches!(self.fate(j), Fate::Absent | Fate::Fine(_)))
            .count()
    }

    /// Accounting records made by the stop: one a change.
    fn records(&self) -> u32 {
        EVENTS.iter().filter(|e| e.0 <= self.at).count() as u32
    }

    fn records_kept(&self) -> bool {
        !self.dbd_down || self.kind == 0
    }

    fn js_text(s: Js) -> String {
        match s {
            Js::None => "none".to_owned(),
            Js::Pending => "PENDING".to_owned(),
            Js::Running(n) => format!("RUNNING {n}"),
            Js::Done => "COMPLETED".to_owned(),
        }
    }

    fn fate_text(&self, job: usize) -> String {
        match self.fate(job) {
            Fate::Absent => "not submitted yet".to_owned(),
            Fate::Fine(Js::Done) => "done, as it was".to_owned(),
            Fate::Fine(s) => format!("{}, as it was", Self::js_text(s)),
            Fate::Lost => "lost: its id is gone".to_owned(),
            Fate::Orphan => "orphan: killed, gone".to_owned(),
            Fate::Rerun => "killed, queued again".to_owned(),
            Fate::Twice => "requeued: runs twice".to_owned(),
            Fate::Cancelled => "cancelled".to_owned(),
        }
    }

    fn dbd_text(&self) -> String {
        let n = self.records();
        if !self.dbd_down {
            format!("slurmdbd up: its {n} records were sent as they came.")
        } else if self.kind == 0 {
            format!("dbd.messages keeps the {n} queued records for slurmdbd.")
        } else {
            format!("The {n} queued records died with slurmctld's memory.")
        }
    }
}

const SX0: f64 = 50.0;
const SSCALE: f64 = 8.5;

fn sx(t: u32) -> f64 {
    SX0 + f64::from(t) * SSCALE
}

impl Figure for State {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-muted",
            "The controller's changes, in seconds; a save waits up to 5 s",
        );
        svg.line((SX0, 32.0), (sx(STATE_SPAN), 32.0), "lf-rule");
        for t in (0..=STATE_SPAN).step_by(5) {
            svg.line((sx(t), 28.0), (sx(t), 36.0), "lf-rule");
            svg.text((sx(t), 26.0), "lf-mid lf-small lf-muted", &t.to_string());
        }
        // The saves, as short marks under the axis.
        for s in save_times() {
            svg.line((sx(s), 34.0), (sx(s), 40.0), "lf-accent-line");
        }
        // A bar for each job, as it really went.
        for (j, id) in JOBS.iter().enumerate() {
            let y = 42.0 + 18.0 * j as f64;
            svg.text((4.0, y + 11.0), "lf-small", &id.to_string());
            let mut from = 0;
            let mut s = job_state(j, |_| false);
            let mut segments = Vec::new();
            for &(t, jj, _) in &EVENTS {
                if jj == j {
                    segments.push((from, t, s));
                    from = t;
                    s = job_state(j, |u| u <= t);
                }
            }
            segments.push((from, STATE_SPAN, s));
            for (a, b, s) in segments {
                let (class, word) = match s {
                    Js::Pending => ("lf-soft", "PD".to_owned()),
                    Js::Running(n) => ("lf-c1", format!("R {n}")),
                    _ => continue,
                };
                let w = sx(b) - sx(a);
                svg.rect((sx(a), y, w, 14.0), 2.0, class);
                if w >= 26.0 {
                    svg.text((sx(a) + 3.0, y + 11.0), "lf-small", &word);
                }
            }
        }
        // When it stopped, and the last save.
        if self.kind != 0 {
            svg.line(
                (sx(self.last_save()), 38.0),
                (sx(self.last_save()), 116.0),
                "lf-accent-line lf-dash",
            );
        }
        svg.line((sx(self.at), 38.0), (sx(self.at), 116.0), "lf-bad-line");
        // The files, and what the restart makes of them.
        let left = if self.kind == 0 {
            format!("job_state written at {} s", self.at)
        } else if self.kind == 1 {
            format!("job_state saved at {} s", self.last_save())
        } else {
            "StateSaveLocation: empty".to_owned()
        };
        svg.rect((4.0, 126.0, 194.0, 98.0), 4.0, "lf-box");
        svg.rect((202.0, 126.0, 194.0, 98.0), 4.0, "lf-box");
        svg.text((10.0, 141.0), "lf-small lf-bold", "On disk");
        svg.text((208.0, 141.0), "lf-small lf-bold", "After the restart");
        svg.text((10.0, 156.0), "lf-small lf-muted", &left);
        for (j, id) in JOBS.iter().enumerate() {
            let y = 172.0 + 14.0 * j as f64;
            let saved = if self.kind == 2 {
                Js::None
            } else {
                self.saved(j)
            };
            if saved != Js::None {
                svg.text(
                    (10.0, y),
                    "lf-small lf-mono",
                    &format!("{id} {}", Self::js_text(saved)),
                );
            }
            let fate = self.fate(j);
            let class = match fate {
                Fate::Absent | Fate::Fine(_) => "lf-small",
                _ => "lf-small lf-bad",
            };
            svg.text((208.0, y), class, &format!("{id} {}", self.fate_text(j)));
        }
        // Accounting, and a summary.
        svg.text((4.0, 246.0), "lf-small", &self.dbd_text());
        let harm = self.harm();
        let summary = if harm == 0 {
            format!(
                "{} at {} s: no job lost, killed or run twice.",
                KINDS[self.kind], self.at
            )
        } else {
            format!(
                "{} at {} s: {} lost, killed or run twice.",
                KINDS[self.kind],
                self.at,
                if harm == 1 {
                    "1 job".to_owned()
                } else {
                    format!("{harm} jobs")
                }
            )
        };
        svg.text(
            (4.0, 266.0),
            if harm == 0 {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &summary,
        );
        let note = match self.kind {
            0 => "A clean stop writes every file, dbd.messages included.",
            1 => "A crash keeps only the last save; the nodes report the rest.",
            _ => "Without its files the controller cancels its jobs.",
        };
        svg.text((4.0, 286.0), "lf-small lf-muted", note);
        svg.text(
            (4.0, 306.0),
            "lf-small lf-muted",
            "Red: the stop. Dashed: the last save before it. Ticks: saves.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "at",
                "Stop at",
                (1.0, 40.0, 1.0),
                f64::from(self.at),
                format!("{} s", self.at),
            ),
            pick("kind", "How it stops", &KINDS, self.kind),
            toggle("dbd", "slurmdbd down all along", self.dbd_down),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("at") {
            self.at = stop(v, 1, STATE_SPAN);
        }
        if let Some(i) = action.picked("kind")
            && i < KINDS.len()
        {
            self.kind = i;
        }
        if action.pressed() == Some("dbd") {
            self.dbd_down = !self.dbd_down;
        }
    }

    fn readout(&self) -> String {
        let fates: Vec<String> = (0..JOBS.len())
            .filter(|&j| self.fate(j) != Fate::Absent)
            .map(|j| format!("{} {}", JOBS[j], self.fate_text(j)))
            .collect();
        format!(
            "A {} at {} s{}: {}. {}",
            KINDS[self.kind],
            self.at,
            if self.kind == 1 {
                format!(", last save at {} s", self.last_save())
            } else {
                String::new()
            },
            fates.join("; "),
            self.dbd_text()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kind" => {
                KINDS
                    .iter()
                    .position(|k| k.split(' ').next() == Some(want) || *k == want)
                    == Some(self.kind)
            }
            "harm" => is(want, self.harm() as f64),
            "kept" => flag(want, self.records_kept()),
            _ => false,
        })
    }
}

// Three daemons at releases.

const RELEASES: [&str; 5] = ["24.11", "25.05", "25.11", "26.05", "26.11"];
const DAEMONS: [&str; 3] = ["slurmdbd", "slurmctld", "slurmd"];

/// The four lines that must work: (newer side, older side, name).
const LINKS: [(usize, usize, &str); 4] = [
    (0, 1, "slurmdbd and slurmctld"),
    (1, 2, "slurmctld and slurmd"),
    (1, 3, "slurmctld and the commands"),
    (0, 3, "slurmdbd and the commands"),
];

/// slurmdbd, slurmctld and slurmd at releases, upgraded one at a time.
#[derive(Clone, Debug)]
pub struct Upgrade {
    /// Release index of slurmdbd, slurmctld and slurmd.
    at: [usize; 3],
    steps: Vec<String>,
    broke: bool,
    said: String,
}

impl Upgrade {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            at: [0; 3],
            steps: Vec::new(),
            broke: false,
            said: "Everything runs 24.11. Pick a release for one daemon.".to_owned(),
        }
    }

    /// The release of each part: slurmdbd, slurmctld, slurmd, commands.
    fn part(&self, i: usize) -> usize {
        if i == 3 { self.at[2] } else { self.at[i] }
    }

    fn link_ok(&self, l: usize) -> bool {
        let (newer, older, _) = LINKS[l];
        talks(self.part(older), self.part(newer))
    }

    fn why(&self, l: usize) -> &'static str {
        let (newer, older, _) = LINKS[l];
        if self.part(older) > self.part(newer) {
            "wrong side newer"
        } else if self.part(newer) - self.part(older) > 3 {
            "4 releases apart"
        } else {
            "ok"
        }
    }

    fn broken(&self) -> Vec<usize> {
        (0..LINKS.len()).filter(|&l| !self.link_ok(l)).collect()
    }

    fn set(&mut self, d: usize, to: usize) {
        if to == self.at[d] {
            return;
        }
        if to < self.at[d] {
            self.said = format!(
                "{} {} refused: a downgrade is not supported once it has started at {}.",
                DAEMONS[d], RELEASES[to], RELEASES[self.at[d]]
            );
            return;
        }
        self.at[d] = to;
        let broken = self.broken();
        let what = if broken.is_empty() {
            "all lines ok".to_owned()
        } else {
            self.broke = true;
            format!("broken: {}", LINKS[broken[0]].2)
        };
        self.steps
            .push(format!("{} to {}: {what}", DAEMONS[d], RELEASES[to]));
        self.said = format!("{} is now {}; {what}.", DAEMONS[d], RELEASES[to]);
    }

    fn done(&self) -> bool {
        self.at.iter().all(|&v| v == RELEASES.len() - 1)
    }
}

impl Figure for Upgrade {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let boxes: [(f64, f64, f64, &str, &str); 4] = [
            (130.0, 6.0, 140.0, "database host", "slurmdbd"),
            (130.0, 104.0, 140.0, "controller", "slurmctld"),
            (8.0, 202.0, 176.0, "compute nodes", "slurmd"),
            (216.0, 202.0, 176.0, "login node", "sbatch, sacct"),
        ];
        // The lines first, under the boxes.
        type Point = (f64, f64);
        let paths: [(Point, Point, Point); 4] = [
            ((200.0, 50.0), (200.0, 104.0), (206.0, 80.0)),
            ((160.0, 148.0), (96.0, 202.0), (6.0, 178.0)),
            ((240.0, 148.0), (304.0, 202.0), (288.0, 178.0)),
            ((270.0, 28.0), (370.0, 202.0), (278.0, 22.0)),
        ];
        for (l, (a, b, label)) in paths.iter().enumerate() {
            let ok = self.link_ok(l);
            let class = if ok {
                "lf-good-line"
            } else {
                "lf-bad-line lf-dash"
            };
            if l == 3 {
                svg.path(
                    &format!("M{} {} H{} V{}", a.0, a.1, b.0, b.1),
                    &format!("lf-none {class}"),
                );
            } else {
                svg.line(*a, *b, class);
            }
            svg.text(
                *label,
                if ok {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                self.why(l),
            );
        }
        for (i, (x, y, w, host, name)) in boxes.iter().enumerate() {
            let release = RELEASES[self.part(i)];
            let bad = self
                .broken()
                .iter()
                .any(|&l| LINKS[l].0 == i || LINKS[l].1 == i);
            svg.rect(
                (*x, *y, *w, 44.0),
                4.0,
                if bad { "lf-fill-warn" } else { "lf-box" },
            );
            svg.text((*x + 8.0, *y + 16.0), "lf-small lf-muted", host);
            svg.text(
                (*x + 8.0, *y + 34.0),
                "lf-bold",
                &format!("{name} {release}"),
            );
        }
        // The steps taken.
        svg.text((4.0, 266.0), "lf-small lf-bold", "Steps taken");
        let start = self.steps.len().saturating_sub(3);
        if self.steps.is_empty() {
            svg.text((4.0, 282.0), "lf-small lf-muted", "none yet");
        }
        for (i, s) in self.steps.iter().skip(start).enumerate() {
            svg.text(
                (4.0, 282.0 + 14.0 * i as f64),
                "lf-small",
                &format!("{}. {s}", start + i + 1),
            );
        }
        let status = if self.broke {
            "A line has broken on the way."
        } else if self.done() {
            "All at 26.11, and no line ever broke."
        } else {
            "No line has broken so far."
        };
        svg.text(
            (4.0, 334.0),
            if self.broke {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            status,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("dbd", "slurmdbd", &RELEASES, self.at[0]),
            pick("ctld", "slurmctld", &RELEASES, self.at[1]),
            pick("slurmd", "slurmd and commands", &RELEASES, self.at[2]),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (d, id) in ["dbd", "ctld", "slurmd"].into_iter().enumerate() {
            if let Some(i) = action.picked(id)
                && i < RELEASES.len()
            {
                self.set(d, i);
            }
        }
        if action.pressed() == Some("reset") {
            *self = Self::new(&fig("slurm-upgrade"));
        }
    }

    fn readout(&self) -> String {
        let broken = self.broken();
        format!(
            "slurmdbd {}, slurmctld {}, slurmd and commands {}; {}; {} {}",
            RELEASES[self.at[0]],
            RELEASES[self.at[1]],
            RELEASES[self.at[2]],
            if broken.is_empty() {
                "every pair can talk".to_owned()
            } else {
                format!(
                    "cannot talk: {}",
                    broken
                        .iter()
                        .map(|&l| LINKS[l].2)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            if self.broke {
                "a line broke on the way."
            } else {
                "no line has broken on the way."
            },
            self.said
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => flag(want, self.done()),
            "clean" => flag(want, !self.broke),
            "broke" => flag(want, self.broke),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(ping_interval(300), 100);
        // Silent at 250 after answering the ping of 200 (recorded at 201):
        // flagged at 410, DOWN at 700.
        assert_eq!(ping_times(300, 10, 250), (410, 700));
        // Recorded in the ping's own second, one pass earlier.
        assert_eq!(pings(300, 10, 250, 0), (410, 600));
        // The question: hangs at 90 s, DOWN at 500 s, 410 s after the hang;
        // 400 s in the same-second case.
        assert_eq!(ping_times(300, 10, 90), (210, 500));
        assert_eq!(pings(300, 10, 90, 0).1, 400);
        assert_eq!(delays(300), (300, 499));
        assert_eq!(delays_same_second(300), (200, 399));
        // The three-minute question: 105 s, not 120 s; 135 s if same-second.
        assert_eq!(delays(105).1, 174);
        assert_eq!(delays(120).1, 199);
        assert_eq!(delays_same_second(135).1, 179);
        assert_eq!(delays_same_second(150).1, 199);
        // DOWN comes SlurmdTimeout + 2 x SlurmdTimeout/3 after the ping.
        let (_, down) = ping_times(300, 10, 201);
        assert_eq!(down - 200, 500);
        assert_eq!(max_dbd_msgs(10_000, 200), 20_800);
        assert_eq!(max_dbd_msgs(1_000, 10), 10_000);
        let (full, jobs) = dbd_hours(20_800, 400, 7, 3);
        assert!((full - 7.428_571).abs() < 1e-5);
        assert!((jobs - 17.333_333).abs() < 1e-5);
        assert!((10_400.0_f64 / 2800.0 - 3.714).abs() < 1e-3);
        assert_eq!(time_of_day(18.0 + full), "01:26");
        assert_eq!(time_of_day(18.0 + jobs), "11:20");
        assert_eq!(stepds(3, 2), 7);
        // 26.11 talks to 26.05, 25.11 and 25.05, not 24.11.
        assert!(talks(1, 4) && talks(3, 4) && !talks(0, 4) && !talks(4, 3));
        assert_eq!(clock(1204), "0:20:04");
        assert_eq!(wrap("a bb ccc dd", 6), vec!["a bb", "ccc dd"]);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = daemons();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            match step {
                learn_types::Step::Figure { .. } => {
                    run = 0;
                    assert!(matches!(
                        lesson.steps.get(i + 1),
                        Some(learn_types::Step::Question(_))
                    ));
                }
                learn_types::Step::Question(_) => run = 0,
                _ => {
                    run += 1;
                    assert!(run <= 2, "three text steps at {i}");
                }
            }
        }
    }

    /// Presses Next until the job's next message is `next`.
    fn until(f: &mut Life, next: usize) {
        for _ in 0..40 {
            if f.next == next {
                return;
            }
            f.act(&press("next"));
        }
        panic!("never reached message {next}: {}", f.said);
    }

    fn finish(f: &mut Life) {
        for _ in 0..80 {
            if f.next >= MSGS.len() {
                return;
            }
            f.act(&press("next"));
        }
        panic!("the job never ended: {}", f.said);
    }

    #[test]
    fn a_job_lives_through_its_messages() {
        let mut f = Life::new(&fig("slurm-life"));
        assert!(!f.reached("gap=1&state=COMPLETED"));
        assert!(!f.reached("requeued=1"));
        assert_eq!(f.state(), "not submitted");
        f.act(&press("next"));
        assert_eq!(f.state(), "PENDING");
        until(&mut f, 3);
        assert_eq!(f.state(), "RUNNING");
        assert!(f.squeue().contains("4242 R on c[1-2]"));
        until(&mut f, 10);
        assert_eq!(f.state(), "COMPLETED");
        assert_eq!(f.stored, 7);
        assert!(f.squeue().contains("4242 CG on c[1-2]"));
        assert!(f.said.contains("records 4242 COMPLETED"));
        finish(&mut f);
        assert_eq!(f.state(), "COMPLETED");
        assert_eq!(f.clock, 1206);
        assert_eq!(f.stored, 7);
        assert!(f.draw().contains("sacct: 7 records stored"));
        assert!(f.draw().contains("all 12 messages done"));
    }

    #[test]
    fn the_controller_can_stop_under_a_running_job() {
        let mut f = Life::new(&fig("slurm-life"));
        until(&mut f, 8);
        f.act(&choose("break", 1));
        assert!(f.gap);
        f.act(&press("next"));
        assert_eq!(f.clock, 1204);
        assert!(f.said.contains("retries REQUEST_STEP_COMPLETE every 60 s"));
        f.act(&press("next"));
        assert_eq!(f.clock, 1264);
        assert!(f.draw().contains("squeue: error"));
        f.act(&choose("break", 0));
        assert!(f.said.contains("reloads its state"));
        finish(&mut f);
        assert!(f.reached("gap=1&state=COMPLETED"));
        // Stopped before srun asks for its step: the job fails.
        let mut g = Life::new(&fig("slurm-life"));
        until(&mut g, 5);
        g.act(&choose("break", 1));
        g.act(&press("next"));
        assert!(g.failed && g.said.contains("Unable to create step"));
        g.act(&choose("break", 0));
        g.act(&press("next"));
        assert!(g.said.contains("records 4242 FAILED"));
        finish(&mut g);
        assert!(g.reached("gap=1&state=FAILED"));
        assert!(!g.reached("state=COMPLETED"));
        // Stopped before the submission: no job.
        let mut h = Life::new(&fig("slurm-life"));
        h.act(&choose("break", 1));
        h.act(&press("next"));
        assert_eq!(h.next, 0);
        assert!(h.said.contains("connect failure"));
    }

    #[test]
    fn a_silent_node_gets_the_job_requeued() {
        let mut f = Life::new(&fig("slurm-life"));
        until(&mut f, 8);
        let at = f.clock;
        f.act(&choose("break", 3));
        assert_eq!(f.silent, Some(at));
        // Flagged, then DOWN, long before the tasks would end.
        f.act(&press("next"));
        assert!(f.flagged && f.sinfo().contains("c2 alloc*"));
        f.act(&press("next"));
        assert!(f.down);
        assert!(f.reached("requeued=1"));
        assert_eq!(f.state(), "PENDING");
        let (_, down) = ping_times(LIFE_TIMEOUT, LIFE_MSG, at);
        assert_eq!(f.clock, down);
        assert!((300..500).contains(&(down - at)));
        assert!(f.said.contains("NODE_FAIL"));
        // It waits for c2; repairing slurmd is not enough.
        f.act(&press("next"));
        assert!(f.said.contains("c2 is DOWN"));
        f.act(&Action::Hit("resume".into()));
        assert!(f.down);
        f.act(&choose("break", 0));
        assert!(f.said.contains("stays DOWN"));
        f.act(&Action::Hit("resume".into()));
        assert!(!f.down);
        finish(&mut f);
        assert_eq!(f.state(), "COMPLETED");
        assert!(f.sacct().contains("NODE_FAIL"));
    }

    #[test]
    fn a_quick_repair_loses_nothing_and_a_bad_clock_is_silence() {
        let mut f = Life::new(&fig("slurm-life"));
        until(&mut f, 8);
        f.act(&choose("break", 3));
        f.act(&press("next"));
        f.act(&choose("break", 0));
        assert!(f.said.contains("nothing is lost"));
        finish(&mut f);
        assert!(f.reached("state=COMPLETED&requeued=0"));
        // A bad clock at launch: the step fails at once.
        let mut g = Life::new(&fig("slurm-life"));
        until(&mut g, 6);
        g.act(&choose("break", 4));
        g.act(&press("next"));
        assert!(g.failed && g.said.contains("launch failed on c2"));
        // slurmdbd down: records queue, then are delivered.
        let mut h = Life::new(&fig("slurm-life"));
        h.act(&choose("break", 2));
        finish(&mut h);
        assert_eq!(h.queued, 7);
        assert!(h.sacct().contains("7 queued"));
        h.act(&choose("break", 0));
        assert_eq!((h.queued, h.stored), (0, 7));
        assert_eq!(h.state(), "COMPLETED");
        // slurmdbd down from the batch script's end: the end records wait.
        let mut m = Life::new(&fig("slurm-life"));
        until(&mut m, 9);
        m.act(&choose("break", 2));
        m.act(&press("next"));
        assert_eq!((m.stored, m.queued), (5, 2));
        assert!(m.said.contains("the records wait"));
        // A node silent while the job ends: it completes without c2.
        let mut k = Life::new(&fig("slurm-life"));
        until(&mut k, 10);
        k.act(&choose("break", 3));
        finish(&mut k);
        assert!(k.down && k.reached("state=COMPLETED&requeued=0"));
    }

    #[test]
    fn the_down_figure_follows_the_ping_rules() {
        let mut f = Down::new(&fig("slurm-down"));
        assert!(!f.reached("largest=1"));
        assert_eq!(f.times(), (410, 700));
        assert_eq!(f.last_answer(), 200);
        assert!(f.readout().contains("marked DOWN at 700 s, 450 s later"));
        assert!(
            f.draw()
                .contains("Silent to DOWN at this SlurmdTimeout: 300 s to 499 s.")
        );
        // MessageTimeout moves the star, not DOWN.
        f.act(&set("msg", 60.0));
        assert_eq!(f.times(), (460, 700));
        f.act(&set("timeout", 120.0));
        assert!(!f.reached("largest=1"));
        f.act(&set("timeout", 105.0));
        assert!(f.reached("largest=1&timeout=105"));
        f.act(&set("timeout", 90.0));
        assert!(!f.reached("largest=1"));
        // No requeue: NODE_FAIL.
        f.act(&choose("policy", 1));
        assert!(f.draw().contains("NODE_FAIL"));
        // The question's node.
        let mut g = Down::new(&fig("slurm-down"));
        g.act(&set("silent", 90.0));
        assert_eq!(g.times().1, 500);
        assert!(g.draw().contains("c2 answered the ping of 0 s"));
        // The slider stops at 400 s.
        g.act(&set("timeout", 600.0));
        g.act(&set("silent", 410.0));
        assert_eq!(g.silent, 400);
        assert_eq!(g.times().1, 1000);
        assert!(g.reached("within=0"));
        // The latest DOWN over every setting fits the axis.
        let latest = (2..=40)
            .flat_map(|t| (1..=40).map(move |s| ping_times(t * 15, 60, s * 10).1))
            .max();
        assert_eq!(latest, Some(1365));
        assert!(latest.is_some_and(|t| t <= DOWN_SPAN));
    }

    #[test]
    fn a_restart_keeps_what_was_saved() {
        let mut f = State::new(&fig("slurm-state"));
        assert!(!f.reached("kind=crash&harm=0"));
        assert_eq!(save_times(), vec![4, 9, 14, 19, 24, 31, 36]);
        assert_eq!(f.fate(2), Fate::Rerun);
        assert!(f.readout().contains("4302 killed, queued again"));
        assert!(f.draw().contains("job_state saved at 19 s"));
        let safe: Vec<u32> = (1..=40)
            .filter(|&t| {
                f.act(&set("at", f64::from(t)));
                f.reached("kind=crash&harm=0")
            })
            .collect();
        assert_eq!(
            safe,
            vec![
                1, 2, 3, 4, 5, 6, 9, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 29, 30,
                31, 32, 33, 36, 37, 38, 39, 40
            ]
        );
        f.act(&set("at", 7.0));
        assert_eq!(f.fate(1), Fate::Lost);
        f.act(&set("at", 35.0));
        assert_eq!(f.fate(1), Fate::Twice);
        f.act(&set("at", 4.0));
        assert_eq!(f.fate(0), Fate::Fine(Js::Done));
        f.act(&set("at", 12.0));
        assert_eq!(f.fate(1), Fate::Rerun);
        // A clean stop never harms.
        f.act(&choose("kind", 0));
        assert!((1..=40).all(|t| {
            f.act(&set("at", f64::from(t)));
            f.harm() == 0
        }));
        // No state: queued and running jobs cancelled.
        f.act(&choose("kind", 2));
        f.act(&set("at", 23.0));
        assert_eq!(f.harm(), 2);
        assert!(f.draw().contains("StateSaveLocation: empty"));
        // Accounting: kept by a clean stop only.
        f.act(&press("dbd"));
        assert!(f.reached("kept=0"));
        assert_eq!(f.records(), 5);
        f.act(&choose("kind", 0));
        assert!(f.reached("kept=1"));
        assert!(f.draw().contains("dbd.messages keeps the 5 queued records"));
    }

    #[test]
    fn an_upgrade_in_two_hops() {
        let mut f = Upgrade::new(&fig("slurm-upgrade"));
        assert!(!f.reached("done=1&clean=1"));
        // Straight to 26.11: four releases apart.
        f.act(&choose("dbd", 4));
        assert!(f.reached("broke=1"));
        assert!(f.draw().contains("4 releases apart"));
        // The controller first: the wrong side newer.
        f.act(&press("reset"));
        f.act(&choose("ctld", 1));
        assert!(f.reached("broke=1"));
        assert_eq!(f.why(0), "wrong side newer");
        // The right way, through 26.05.
        f.act(&press("reset"));
        for to in [3, 4] {
            for d in ["dbd", "ctld", "slurmd"] {
                f.act(&choose(d, to));
            }
        }
        assert!(f.reached("done=1&clean=1"));
        assert!(f.draw().contains("All at 26.11, and no line ever broke."));
        // A downgrade is refused.
        f.act(&choose("slurmd", 2));
        assert_eq!(f.at[2], 4);
        assert!(f.said.contains("refused"));
        // Through 25.05 works too.
        let mut g = Upgrade::new(&fig("slurm-upgrade"));
        for to in [1, 4] {
            for d in ["dbd", "ctld", "slurmd"] {
                g.act(&choose(d, to));
            }
        }
        assert!(g.reached("done=1&clean=1"));
        // A login node left behind cannot reach a slurmdbd four ahead.
        let mut h = Upgrade::new(&fig("slurm-upgrade"));
        h.act(&choose("dbd", 3));
        h.act(&choose("ctld", 3));
        h.act(&choose("dbd", 4));
        assert!(!h.link_ok(3) && h.link_ok(0) && h.link_ok(1));
    }

    #[test]
    fn every_figure_draws_with_hits_and_labels() {
        let life = Life::new(&fig("slurm-life")).draw();
        assert!(life.contains(r#"data-hit="resume""#));
        assert!(life.contains("slurmctld :6817") && life.contains("MariaDB :3306"));
        assert!(life.contains("slurmd :6818"));
        let down = Down::new(&fig("slurm-down")).draw();
        assert!(down.contains("pass skipped c2") && down.contains("RUNNING 4300"));
        let state = State::new(&fig("slurm-state")).draw();
        assert!(state.contains("After the restart") && state.contains("4302 PENDING"));
        let up = Upgrade::new(&fig("slurm-upgrade")).draw();
        assert!(up.contains("slurmdbd 24.11") && up.contains("none yet"));
    }
}
