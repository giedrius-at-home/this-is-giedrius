//! Lesson 6: checkpoints, restarts and preemption.
//!
//! Its figures: a small model trained with momentum, a stepped learning
//! rate, dropout from a generator and an order from seed + epoch, crashed
//! where he chooses and resumed from a checkpoint that holds the items he
//! picks, against the uninterrupted run; a checkpoint written in steps,
//! overwritten in place or through a temporary name, with a crash and a
//! power cut he places, and what is on disk afterwards; the waste of a
//! 48-hour job against its checkpoint interval, by the expectation for
//! exponential failures and by a seeded simulation, beside Young's
//! interval; and a Slurm job at its time limit or pre-empted, with the
//! signal, the grace time and the handler's step and write.
//!
//! Sources, all read on 10 December 2026: PyTorch 2.15.0 (pages under
//! docs.pytorch.org/docs/2.15 whose source links point at tag v2.15.0):
//! `torch.load`, the note "Serialization semantics", the note
//! "Reproducibility", `torch.get_rng_state`, `torch.cuda.get_rng_state_all`,
//! `torch.utils.data`, `torch.distributed.checkpoint`, `torchrun` (and
//! `torch/distributed/run.py` and `torch/amp/grad_scaler.py` at v2.15.0);
//! the tutorials "Saving and Loading Models" and "Getting Started with
//! Distributed Data Parallel" (headed v2.15.0+cu132); Slurm 25.11.2 (the
//! archived pages `sbatch`, `slurm.conf`, `scontrol` and "Preemption");
//! the LUMI documentation's page "Slurm partitions"; Aupy, Robert, Vivien
//! and Zaidouni, "Checkpointing algorithms and fault prediction" (arXiv
//! 1302.3752, in its ar5iv rendering), for Young's and Daly's intervals;
//! the Llama Team, "The Llama 3 Herd of Models" (arXiv 2407.21783 v3),
//! section 3.3.4; Amazon EC2's page "Spot Instance interruption notices";
//! Python 3.15's page on `signal`; Linux man-pages 6.19, `fsync(2)` and
//! `rename(2)`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, bytes, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![checkpoints()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "save-resume" => Box::new(Resume::new(spec)),
        "save-atomic" => Box::new(Atomic::new(spec)),
        "save-interval" => Box::new(Interval::new(spec)),
        "save-signal" => Box::new(Signal::new(spec)),
        _ => return None,
    })
}

/// The heart of `ckpt.rs`, built with rustc 1.99.1 `-O` and run on the
/// server.
const CKPT_CODE: &str = r#"/// Everything a resume needs (and a ledger of tickets used, not state).
struct State { t: u64, sched: u64, rng: u64, w: [f32; D + 1], v: [f32; D + 1], seen: Vec<u16> }

/// "CKPT", the payload's length, the payload, FNV-1a of the payload.
fn encode(s: &State) -> Vec<u8> { /* ... */ }

/// Write to a temporary name, fsync it, rename it over the old one, fsync the directory.
fn save(dir: &Path, s: &State) {
    let tmp = dir.join("ckpt.tmp");
    let mut f = File::create(&tmp).unwrap();
    f.write_all(&encode(s)).unwrap();
    f.sync_all().unwrap();
    drop(f);
    fs::rename(&tmp, dir.join("ckpt")).unwrap();
    File::open(dir).unwrap().sync_all().unwrap();
}

// On resume, leave out one item to see what it does:
match omit {
    "rng" => s.rng = 42,               // the generator back to its seed
    "momentum" => s.v = [0.0; D + 1],  // the optimiser's state from zero
    "position" => s.t = 0,             // the loop from epoch 0, offset 0
    "sched" => s.sched = 0,            // the learning rate back to its start
    _ => {}
}"#;

/// What `./ckpt` printed (lines of the parent's report, in order).
const CKPT_RUN: &str = "4096 tickets, 8 features, batch 64, 192 steps, SGD momentum 0.9, lr 0.5 halved every epoch, dropout keeps 0.9, checkpoint every 25 steps
uninterrupted: loss 0.250353  weights bf65efce c0826bf9 4061de68 3f503ced becc5b19 c0068c7e bee17747 bfbfeeba 3d0b1324
    none: child 2233577 killed after step 70: signal Some(9); checkpoint holds step 50
    none: resumed at step 50; 0 of 9 weights differ in their bits (most 0e0); loss 0.250353; samples not seen 3 times 0, seen more 0; scheduler steps 192
     rng: resumed at step 50; 9 of 9 weights differ in their bits (most 1.6780925e-1); loss 0.252858; samples not seen 3 times 0, seen more 0; scheduler steps 192
momentum: resumed at step 50; 9 of 9 weights differ in their bits (most 1.58391e-2); loss 0.250114; samples not seen 3 times 0, seen more 0; scheduler steps 192
position: resumed at step 0; 9 of 9 weights differ in their bits (most 1.5557146e-1); loss 0.251395; samples not seen 3 times 3200, seen more 3200; scheduler steps 242
   sched: resumed at step 50; 9 of 9 weights differ in their bits (most 1.4182806e-1); loss 0.250337; samples not seen 3 times 0, seen more 0; scheduler steps 142";

/// What `./ckpt torn` printed.
const TORN_RUN: &str = "checkpoint 8308 bytes; loads: true
cut to 4154 bytes: 4154 bytes, the header promises 8308
cut to 8307 bytes: 8307 bytes, the header promises 8308
one bit flipped: checksum differs";

/// What `./sim` printed.
const SIM_RUN: &str = "M = 11135 s (3.09 h), delta = 60 s, work 48 h
Young sqrt(2 delta M) = 1156 s; least expected time at 1115 s (1 s steps)
no checkpoints: expected 6.114e10 s
interval   exact   seeds 1, 2, 3 (2000 runs each)   failures a run
   150 s  41.33%  41.33%  41.34%  41.34%   22.0
   300 s  21.96%  21.96%  21.95%  21.96%   18.9
   600 s  13.33%  13.31%  13.34%  13.31%   17.6
   900 s  11.40%  11.38%  11.40%  11.35%   17.2
  1050 s  11.17%  11.16%  11.17%  11.12%   17.2
  1150 s  11.17%  11.14%  11.19%  11.15%   17.2
  1250 s  11.23%  11.21%  11.24%  11.24%   17.2
  1400 s  11.44%  11.40%  11.41%  11.40%   17.2
  1800 s  12.47%  12.43%  12.45%  12.47%   17.4
  2400 s  14.70%  14.68%  14.72%  14.82%   17.8
  3600 s  20.37%  20.37%  20.35%  20.31%   18.6
  7200 s  42.18%  42.02%  42.11%  42.38%   22.1";

/// The handler run on the server, Python 3.14.4.
const HANDLER_PY: &str = r#"stop = False

def on_term(signum, frame):
    global stop
    stop = True  # only a flag: the loop saves at the end of its step

signal.signal(signal.SIGTERM, on_term)
for step in range(1, 61):
    time.sleep(0.05)  # one training step
    print(f"step {step}", flush=True)
    if stop:
        with open(path + ".tmp", "w") as f:
            json.dump({"step": step}, f)
            f.flush()
            os.fsync(f.fileno())
        os.replace(path + ".tmp", path)
        sys.exit(99)"#;

/// The wrappers, as the files `plain.sh`, `fgtrap.sh`, `fwd.sh`, `execd.sh`.
const WRAPPERS: &str = r#"# plain.sh
python3 train.py "$1"
echo "wrapper: python ended with $?"

# fgtrap.sh
trap 'echo "wrapper: trap runs"; kill -TERM "$child" 2>/dev/null' TERM   # $child is never set here
python3 train.py "$1"
echo "wrapper: python ended with $?"

# fwd.sh
trap 'echo "wrapper: TERM, forwarding it"; kill -TERM "$child"' TERM
python3 train.py "$1" &
child=$!
wait "$child"
wait "$child"
status=$?
echo "wrapper: python ended with $status"
exit "$status"

# execd.sh
exec python3 train.py "$1""#;

/// What `timeout 20 python3 drive.py` printed: the driver starts each
/// launcher as its child and sends SIGTERM to that child's pid after it
/// prints step 5.
const HANDLER_RUN: &str = r#"$ python3 train.py ck-train.py.json  -> exit status 99; last step printed: step 5; checkpoint: {"step": 5}
    [SIGTERM sent to pid 2234216 after step 5]
    python: SIGTERM seen, step 5 finished, saved in 2.8 ms, exit 99
$ bash plain.sh ck-plain.sh.json  -> exit status -15; last step printed: step 60; checkpoint: none
    python 2234225 starts
    [SIGTERM sent to pid 2234224 after step 5]
    python: ran all 60 steps, no signal seen
$ bash fgtrap.sh ck-fgtrap.sh.json  -> exit status 0; last step printed: step 60; checkpoint: none
    [SIGTERM sent to pid 2234244 after step 5]
    python: ran all 60 steps, no signal seen
    wrapper: trap runs
    wrapper: python ended with 0
$ bash fwd.sh ck-fwd.sh.json  -> exit status 99; last step printed: step 5; checkpoint: {"step": 5}
    [SIGTERM sent to pid 2234269 after step 5]
    wrapper: TERM, forwarding it
    python: SIGTERM seen, step 5 finished, saved in 4.9 ms, exit 99
    wrapper: python ended with 99
$ bash execd.sh ck-execd.sh.json  -> exit status 99; last step printed: step 5; checkpoint: {"step": 5}
    python 2234271 starts
    [SIGTERM sent to pid 2234271 after step 5]
    python: SIGTERM seen, step 5 finished, saved in 2.3 ms, exit 99"#;

/// Saving and loading under DDP, from PyTorch 2.15.0's pages. NOT RUN.
const TORCH_CODE: &str = r#"import os, random
import torch
import torch.distributed as dist

def save(path, ddp_model, opt, sched, scaler, epoch, step):
    rank = dist.get_rank()
    if rank == 0:                                  # one writer for what all ranks share
        state = {
            "model": ddp_model.module.state_dict(),   # keys without "module."
            "optimizer": opt.state_dict(),
            "scheduler": sched.state_dict(),
            "scaler": scaler.state_dict(),
            "epoch": epoch, "step": step,
        }
        torch.save(state, path + ".tmp")
        with open(path + ".tmp", "rb") as f:
            os.fsync(f.fileno())
        os.replace(path + ".tmp", path)             # and fsync the directory, as below
    # every rank keeps its own generators: they need not be equal across ranks
    rng = {"python": random.getstate(), "cpu": torch.get_rng_state(),
           "cuda": torch.cuda.get_rng_state_all()}
    torch.save(rng, f"{path}.rng{rank}")
    dist.barrier()                                 # nobody goes on before the files exist

def load(path, model, opt, sched, scaler, sampler, device):
    state = torch.load(path, map_location=device, weights_only=True)
    model.load_state_dict(state["model"])          # the plain model, before DDP wraps it
    opt.load_state_dict(state["optimizer"])
    sched.load_state_dict(state["scheduler"])
    scaler.load_state_dict(state["scaler"])
    rng = torch.load(f"{path}.rng{dist.get_rank()}", weights_only=False)  # our own file
    random.setstate(rng["python"])
    torch.set_rng_state(rng["cpu"])
    torch.cuda.set_rng_state_all(rng["cuda"])
    sampler.set_epoch(state["epoch"])              # then skip state["step"] batches
    return state["epoch"], state["step"]"#;

/// A batch script for the laptops' Slurm 25.11.2. NOT RUN.
const SBATCH: &str = r#"#!/bin/bash
#SBATCH --job-name=desk
#SBATCH --ntasks=1
#SBATCH --time=00:05:00
#SBATCH --nodelist=laptopthree
#SBATCH --signal=USR1@120
#SBATCH --requeue
#SBATCH --open-mode=append
#SBATCH --output=desk-%j.out

echo "start: restart count ${SLURM_RESTART_COUNT:-0}"
srun python3 train.py "$HOME/ckpt/desk.pt"
status=$?
if [ "$status" -eq 99 ]; then
    scontrol requeue "$SLURM_JOB_ID"
fi"#;

/// The training script the batch script runs, PyTorch 2.15.0 on a CPU.
/// NOT RUN.
const TRAIN_PY: &str = r#"import os, signal, sys, time

path, stop = sys.argv[1], False

def on_signal(signum, frame):
    global stop
    stop = True

signal.signal(signal.SIGUSR1, on_signal)                # before the slow import
signal.signal(signal.SIGTERM, on_signal)

import torch
from torch import nn

torch.set_num_threads(1)                                 # the same order of additions everywhere
torch.manual_seed(0)
model = nn.Sequential(nn.Linear(64, 128), nn.ReLU(), nn.Dropout(0.1), nn.Linear(128, 8))
opt = torch.optim.SGD(model.parameters(), lr=0.1, momentum=0.9)
sched = torch.optim.lr_scheduler.StepLR(opt, step_size=1000, gamma=0.5)
g = torch.Generator().manual_seed(1)
x, y = torch.randn(4096, 64, generator=g), torch.randint(0, 8, (4096,), generator=g)
step, total = 0, 6000

if os.path.exists(path):
    ck = torch.load(path, weights_only=True)
    model.load_state_dict(ck["model"])
    opt.load_state_dict(ck["optimizer"])
    sched.load_state_dict(ck["scheduler"])
    torch.set_rng_state(ck["rng"])
    step = ck["step"]
    print(f"resumed at step {step}", flush=True)

def save():
    ck = {"model": model.state_dict(), "optimizer": opt.state_dict(),
          "scheduler": sched.state_dict(), "rng": torch.get_rng_state(), "step": step}
    torch.save(ck, path + ".tmp")
    with open(path + ".tmp", "rb") as f:
        os.fsync(f.fileno())
    os.replace(path + ".tmp", path)
    fd = os.open(os.path.dirname(path) or ".", os.O_RDONLY)
    os.fsync(fd)                                          # the rename itself, made durable
    os.close(fd)

while step < total:
    order = torch.randperm(4096, generator=torch.Generator().manual_seed(1000 + step // 64))
    idx = order[(step % 64) * 64:(step % 64 + 1) * 64]   # the order from seed + epoch
    loss = nn.functional.cross_entropy(model(x[idx]), y[idx])
    opt.zero_grad()
    loss.backward()
    opt.step()
    sched.step()
    step += 1
    time.sleep(0.05)                                     # a longer step, to be interrupted
    if step % 500 == 0 or stop:
        save()
    if stop:
        print(f"signal: saved at step {step}", flush=True)
        sys.exit(99)
print("done:", " ".join(f"{p.sum().item():.9g}" for p in model.parameters()))"#;

// The running examples.

const GB: f64 = 1e9;
const HOUR: f64 = 3600.0;
/// The help desk's model: 475 MiB of f32.
const DESK_PARAMS: f64 = 124_518_400.0;
/// Its step on one GPU, in ms (40 + 87 + 5, lesson 3's model).
const STEP_MS: f64 = 132.0;
/// The second example: 7.5 billion parameters, mixed-precision Adam.
const BIG_PARAMS: f64 = 7.5e9;
/// The file system's rate for one job's checkpoint: the model's choice.
const FS_RATE: f64 = 2e9;
/// The disk the help desk's model is saved to: the model's choice.
const DISK_RATE: f64 = 1e9;
/// Llama 3, section 3.3.4: 419 unexpected interruptions in 54 days, on
/// up to "16K" GPUs.
const LLAMA_DAYS: f64 = 54.0;
const LLAMA_FAILS: f64 = 419.0;
const LLAMA_GPUS: f64 = 16_000.0;
/// A GPU's mean time between failures, rounded from Llama 3's: the
/// model's choice, and a node of 8.
const GPU_MTBF_H: f64 = 50_000.0;
const GPUS_A_NODE: f64 = 8.0;
/// The job: LUMI's standard-g limit, "2 days".
const WORK_H: f64 = 48.0;
/// Slurm's default `KillWait`.
const KILL_WAIT: f64 = 30.0;
/// A step of the 7.5-billion-parameter fine-tune, the model's choice.
const BIG_STEP_S: f64 = 4.0;
/// The handler question: `--signal=USR1@180`.
const HANDLER_SIG: f64 = 180.0;
/// The goal of the signal figure: a write of 180 s.
const GOAL_WRITE: u32 = 180;

fn node_mtbf_h() -> f64 {
    GPU_MTBF_H / GPUS_A_NODE
}

fn llama_mtbf_h() -> f64 {
    LLAMA_DAYS * 24.0 / LLAMA_FAILS
}

fn desk_ckpt_bytes() -> f64 {
    DESK_PARAMS * 4.0 * 3.0
}

fn big_ckpt_bytes() -> f64 {
    BIG_PARAMS * 4.0 * 3.0
}

/// Young's interval, √(2 δ M), in seconds.
fn young(delta: f64, m: f64) -> f64 {
    (2.0 * delta * m).sqrt()
}

#[allow(clippy::too_many_lines)]
fn checkpoints() -> Lesson {
    let llama = llama_mtbf_h();
    let per_gpu = llama * LLAMA_GPUS;
    let desk = desk_ckpt_bytes();
    let desk_s = desk / DISK_RATE;
    let big = big_ckpt_bytes();
    let big_s = big / FS_RATE;
    let m64 = node_mtbf_h() / 64.0 * HOUR;
    let young64 = young(big_s, m64);
    let none_p = (-WORK_H / (node_mtbf_h() / 64.0)).exp();
    let handler = HANDLER_SIG + KILL_WAIT - BIG_STEP_S;
    let latest = Signal::latest_for(GOAL_WRITE);
    let start = Resume::new(&fig("save-resume"));
    let start_out = start.outcome();
    let near = Interval::new(&fig("save-interval"));
    let best64 = near.best();
    let lost_h = (young64 / 2.0) / HOUR;
    Lesson::new("training", "checkpoints", "Checkpoints, restarts and preemption", 25)
    .summary("Compute a job's mean time between failures and Young's checkpoint interval, list what a checkpoint must hold for a resume that is exact to the bit, write it so that no crash can leave you without one, and make a Slurm job save, exit and requeue itself before its time limit or a pre-emption kills it.")
    .text(&format!(
        r#"
*All-reduce and the network under it* ended with a rank that dies: torchrun stops every worker, starts them all again, and its page says "Make sure to checkpoint your progress". *Processes, signals and the scheduler* gave you SIGTERM, a grace period and SIGKILL, and a handler that only sets a flag; *State, checkpoints and recovery* chose Flink's checkpoint interval from a day's arithmetic. This lesson does all three for a training run, where the state is gigabytes and the run is stopped for three reasons.

- **A time limit.** Every partition of a cluster has one. The LUMI documentation's page "Slurm partitions" (read today): `standard-g`, the partition for whole GPU nodes, allows "2 days" and up to "1024 nodes" a job; `small-g` "3 days" and 4 nodes. A fine-tune of a week does not fit: it must stop and continue.
- **Failures.** If one node fails on average once in M hours, a job on N nodes sees a failure every M/N hours, if the nodes fail independently. Aupy, Robert, Vivien and Zaidouni ("Checkpointing algorithms and fault prediction", arXiv 1302.3752) write it μ = μ_ind/N, and add: "This result is true regardless of the fault distribution law." A real one, from the Llama Team's "The Llama 3 Herd of Models" (arXiv 2407.21783 v3, section 3.3.4): during "a 54-day snapshot period of pre-training" of the 405-billion-parameter model on up to 16K H100 GPUs there were 466 interruptions; "The remaining 419 were unexpected interruptions", and "Approximately 78% of the unexpected interruptions are attributed to confirmed hardware issues."
- **Pre-emption.** A scheduler may take nodes back for more urgent work, and cheap capacity is cheap because it can be taken back: Amazon's page "Spot Instance interruption notices" says the notice "is issued two minutes before Amazon EC2 stops or terminates your Spot Instance".

The help desk's model is not where this bites: an epoch of its {} tickets is {} steps of {} ms, under half an hour on one GPU. It bites the second example, the 7.5-billion-parameter fine-tune on LUMI-G nodes, and anything larger.
"#,
        grouped(3_000_000),
        grouped(11_719),
        tidy(STEP_MS, 0),
    ))
    .about(
        "mtbf",
        "From Llama 3's numbers: 419 unexpected interruptions in 54 days. What was the training job's mean time between unexpected interruptions, in hours?",
        llama,
        0.02,
        "h",
        &format!(
            "54 days × 24 h ÷ 419 = {} h: about one every three hours, around the clock, for eight weeks.\n\nTurn it round to see what one GPU did. If the interruptions came from about 16 000 GPUs failing independently (the paper says \"16K\", and not all were GPUs), one GPU's mean time between failures was about 16 000 × {} h ≈ {} h, about {} years. Each GPU is reliable; sixteen thousand of them are not. The same arithmetic on a smaller job: with 50 000 h a GPU (this lesson's round figure from Llama's), a LUMI-G node of 8 GCDs fails once in {} h, and a job on 64 such nodes once in {} h. The chance that it runs its 48 hours without a failure is e^(−48/{}) = {}, if failures come at random (exponentially spaced gaps, the usual model).",
            tidy(llama, 3),
            tidy(llama, 2),
            grouped(per_gpu.round() as u128),
            tidy(per_gpu / (24.0 * 365.0), 1),
            grouped(node_mtbf_h() as u128),
            tidy(node_mtbf_h() / 64.0, 2),
            tidy(node_mtbf_h() / 64.0, 2),
            pct(none_p),
        ),
    )
    .hint("Hours in 54 days, divided by the number of interruptions.")
    .text(
        r#"
**What a checkpoint must hold to resume exactly.** PyTorch's tutorial "Saving and Loading Models" (headed v2.15.0) saves a "general checkpoint" as a dictionary with `epoch`, `model_state_dict`, `optimizer_state_dict` and `loss`, and says why the optimiser is in it: "it is important to also save the optimizer's state_dict, as this contains buffers and parameters that are updated as the model trains"; such a checkpoint is "often 2~3 times larger than the model alone". That is enough to go on training. To go on with the run you would have had, bit for bit, everything that decides the next step must be in it:

1. **The weights**: `model.state_dict()`.
2. **The optimiser's state**: momentum buffers, Adam's two moments and its step count (Adam's bias correction depends on the step). Left out: they start from zero and the next steps differ. No error.
3. **The learning-rate scheduler**: `scheduler.state_dict()`, which holds its count. Left out: the schedule starts again, so a decayed rate jumps back to its start, or the warm-up runs twice.
4. **The gradient scaler** of mixed precision (lesson 7): `GradScaler.state_dict()`, which returns (source at v2.15.0), among its five entries, the current `scale` and its `_growth_tracker`, the count of steps since the scale last changed. Left out: the scale starts again from its initial value.
5. **The epoch and the step.**
6. **The random number generators**: Python's `random`, NumPy's, PyTorch's on the CPU (`torch.get_rng_state()`, which "Returns the random number generator state as a torch.ByteTensor") and on each GPU (`torch.cuda.get_rng_state_all()`, "Return a list of ByteTensor representing the random number states of all devices"). Dropout masks, augmentation and a shuffled order are drawn from them. Left out: other masks, another order. No error.
7. **The position in the data**: the sampler's epoch and how far into it you were. The 2.15.0 page of `torch.utils.data` documents no `state_dict` for a DataLoader or its samplers, so you save the epoch and the step yourself, call `set_epoch(epoch)` (*Data loading as the usual bottleneck*: the order comes from seed + epoch) and skip the batches already done. Skipping restores the order exactly; any randomness in the dataset or its workers is drawn again from another state, so an exact resume in the middle of an epoch also needs loading without randomness, or you resume at epoch boundaries. Left out: the epoch starts again, and the tickets before the checkpoint are trained on twice. No error.

Seven items, and only the first stops you when it is missing. Try them on a real small model.
"#,
    )
    .figure(
        fig("save-resume"),
        "A real small model, computed in the figure: logistic regression on 24 tickets of 2 features in f32, batches of 4, 6 steps an epoch, 3 epochs (18 steps); SGD with momentum 0.9; a learning rate of 0.5 halved every epoch by a scheduler with its own count; dropout on the features from a generator; each epoch's order from seed + epoch, as DistributedSampler draws it. A checkpoint is written after every 4th step. Press an item to put it in the checkpoint or leave it out (the weights are always in); slide the crash. The dashed curve is the uninterrupted run's loss on all 24 tickets, the solid one the run that crashed and resumed; the cells count how often each ticket was trained on in the run that produced the final weights.",
    )
    .goal(
        "exact",
        "The checkpoint as it stands leaves the generator out. Make the resumed run end with exactly the uninterrupted run's weights, bit for bit, with the crash after step 10.",
        fig("save-resume"),
        "crash=10&exact=1",
        &format!(
            "Put the generator in. With all four items restored, the resumed run makes the same steps from step 8 that the uninterrupted run made: same weights, same momentum, same learning rate, the same dropout masks and the same tickets, so the same bits. Without the generator, the masks of steps 9 to 18 are drawn from a generator back at its seed: {} of 3 weights differ, by up to {}, and nothing reports it.\n\nNow leave out the data position instead: the loop starts again at epoch 0, the 32 tickets of the first 8 steps' batches are trained on again, so every ticket counts 4 or 5 (the cells turn), the run is 8 steps longer, and still no error. That is the silent failure to fear most: a run that replays or skips data looks like a run.",
            start_out.differ(),
            sci(start_out.most()),
        ),
    )
    .hint("Press the item marked out.")
    .text(&format!(
        r#"
**Run here: kill a run and resume it.** The same experiment at full size, in plain Rust: lesson 3's kind of data (4 096 tickets, 8 features, logistic regression in `f32`), batches of 64, 3 epochs of 64 steps, SGD with momentum 0.9, a learning rate of 0.5 halved every epoch, dropout from a generator, the order from seed + epoch. A checkpoint every 25 steps, written to a temporary name, `fsync`ed and renamed. The parent starts the program as its child, lets it go one step at a time, and after step 70 kills it with `Child::kill` (the status shows signal 9, SIGKILL: a crash, with no chance to save); then it starts it again, which resumes from what is on disk. The heart of it:

```rust
{CKPT_CODE}
```

Built with `rustc -O --edition 2024` (1.99.1) and run on the server, once without an omission and once for each:

```
{CKPT_RUN}
```

Killed after steps 26, 130 and 191 too, the full resume gave the same bits each time, and leaving out the generator changed all 9 weights each time. Then the same file cut short and changed:

```
{TORN_RUN}
```

A length in the header and a checksum over the payload catch a torn file before a single weight is read from it.
"#
    ))
    .multi(
        "omitted",
        "Which of these did the run show? Choose all that hold.",
        &[
            "With everything saved, the resumed run's weights were the uninterrupted run's, bit for bit.",
            "Leaving out the generator changed every weight, though every ticket was still trained on exactly 3 times.",
            "Leaving out the data position stopped the run with an error.",
            "Leaving out the data position trained 3 200 tickets a fourth time.",
            "Leaving out the momentum changed nothing, because momentum builds up again within a few steps.",
        ],
        &[0, 1, 3],
        "The full resume gave 0 differing weights, killed after step 26, 70, 130 or 191. Without the generator, the dropout masks after step 50 were others, so all 9 weights differ (by up to 0.17), although the order and the counts were right. Without the position, the loop went back to step 0 from the weights of step 50: the 50 × 64 = 3 200 tickets of the first 50 steps were seen 4 times, the scheduler counted 242 steps, and the program never complained.\n\nMomentum does build up again, but not to the same bits: all 9 weights differ, by up to 0.016. A small difference is still a different run, and you cannot tell whether a change you make next is the cause of what you see.",
    )
    .hint("Read the line for each omission: how many weights differ, and how many tickets were seen more than 3 times.")
    .text(&format!(
        r#"
**In PyTorch.** `torch.save` pickles a dictionary, and `torch.load` unpickles it. Its signature at 2.15.0: `torch.load(f, map_location=None, pickle_module=pickle, *, weights_only=True, mmap=None, **pickle_load_args)`. The note "Serialization semantics": "Starting in version 2.6, torch.load will use weights_only=True if the pickle_module argument is not passed", because unpickling can run code from the file, and "weights_only=True narrows the surface of remote code execution attacks": the restricted unpickler "is not allowed to dynamically import anything during unpickling" and loads (the `torch.load` page's words) "only tensors, primitive types, dictionaries" and what you allow with `add_safe_globals`. The `torch.load` page: "Never load data from an untrusted source." Weights you share or download belong in **safetensors** instead, the format the serving course loads in *Autoscaling and cold starts*, which holds tensors and a header and no code.

Under **DDP** every rank holds the same weights and optimiser state, so one rank writes them. The tutorial "Getting Started with Distributed Data Parallel" (v2.15.0): "save the model in only one process and then load it on all processes", and "make sure no process starts loading before the saving is finished", which its code does with `dist.barrier()`; on loading "you need to provide an appropriate map_location argument", or every rank loads the tensors onto the GPU they were saved from. Two more things. `ddp_model.state_dict()` names every key with a `module.` prefix, the wrapped model's attribute; save `ddp_model.module.state_dict()` (the tutorial's advice for DataParallel: "save the model.module.state_dict()") and the file loads into a plain model too. And the generators need not be the same on every rank (seed each rank with its rank and each draws its own dropout masks), so each rank saves its own. NOT RUN, written from those pages:

```python
{TORCH_CODE}
```

**Bit for bit, and its limits.** PyTorch's note "Reproducibility": "Completely reproducible results are not guaranteed across PyTorch releases, individual commits, or different platforms." On one machine and one release, a GPU run is repeatable only if its kernels are: `torch.use_deterministic_algorithms(True)` "lets you configure PyTorch to use deterministic algorithms instead of nondeterministic ones where available", and raises an error for an operation that has none; `torch.backends.cudnn.benchmark = False` makes cuDNN choose its algorithm the same way each time. And *All-reduce and the network under it* showed that the order of a sum changes its bits: resume on another number of GPUs and the sums are another order. An exact resume is a test you can pass on one setup, not a promise across setups.
"#
    ))
    .choice(
        "prefix",
        "A DDP run saved `ddp_model.state_dict()` from rank 0. For an evaluation on your laptop you build the plain model and call `model.load_state_dict(torch.load(path, map_location=\"cpu\", weights_only=True))`. What happens?",
        &[
            "It loads: a DDP model's state_dict is its model's.",
            "load_state_dict refuses it: every key in the file starts with module., so none matches the plain model's keys.",
            "torch.load refuses the file, because weights_only=True does not allow anything saved by DDP.",
            "It loads, but every tensor lands on the GPU the rank used.",
        ],
        1,
        "The wrapper keeps your model as its attribute `module`, so its state_dict names `module.0.weight` where the plain model has `0.weight`. `load_state_dict` matches by name and, strict by default, reports the missing and unexpected keys instead of loading. Save `ddp_model.module.state_dict()` and the problem never arises; for files already written, strip the prefix from the keys.\n\nThe file itself is only tensors in a dictionary, which `weights_only=True` accepts. And `map_location=\"cpu\"` is exactly what puts the tensors on the CPU: without it they would go back to the device they were saved from, which on a laptop without that GPU fails.",
    )
    .hint("Print the keys of what you loaded, and the keys of model.state_dict().")
    .text(&format!(
        r#"
**Writing it so that a crash cannot cost you the old one.** *Names, inodes and permissions* gave you the habit: write to a temporary name in the same directory, then rename it over the old one. `rename(2)` (man-pages 6.19): "If newpath already exists, it will be atomically replaced, so that there is no point at which another process attempting to access newpath will find it missing." *Virtual memory and the page cache* added that a write is first only in memory, and `fsync` pushes it to the device. Both are needed, and one more: `fsync(2)`: "Calling fsync() does not necessarily ensure that the entry in the directory containing the file has also reached disk. For that an explicit fsync() on a file descriptor for the directory is also needed." So: write the temporary file, `fsync` it, rename, `fsync` the directory. In Python, `os.replace` is the rename.

On an object store there is no rename (*Files on object storage: ranges, sizes and small files*): a copy and a delete. But one key is replaced atomically, so write each checkpoint under a new key, whole, and then a small object naming the latest one.

Two more habits. **Keep the last k**: a checkpoint that was written whole can still hold a run that had already gone wrong (a loss that became NaN), and the one before it is your way back. **Verify on load**: a length and a checksum, as the run above, so that a torn file is refused, not half-read.

**How big, and how long.** A checkpoint is the weights plus the optimiser's state: bytes = parameters × bytes a value × (1 + the optimiser's share). Adam keeps two values a parameter, so in fp32 the help desk's model is {} × 4 × 3 = {} bytes, {}: three times the 475 MiB of weights. At 1 GB/s, the model's choice for a local NVMe disk, that is {} s, the time of {} steps. For the 7.5-billion-parameter model in mixed precision, the fp16 weights can be rebuilt from the fp32 master copy, so what must be saved is the master weights and Adam's two moments, 12 bytes a parameter.

Under ZeRO or FSDP (lesson 5) every rank holds a shard of that, and every rank writes its shard: a **sharded checkpoint**. PyTorch's `torch.distributed.checkpoint` (DCP) "supports loading and saving models from multiple ranks in parallel", and "It handles load-time resharding which enables saving in one cluster topology and loading into another." Its `async_save` (marked experimental at 2.15) "first de-stages the state_dict on to the staging storage (defaults to CPU memory)" and writes from there while training goes on: an **asynchronous checkpoint** costs the step only the copy to the CPU. Where it all goes is a parallel file system that every job on the machine shares, so your job's rate is a share that changes with what the others do. This lesson takes 2 GB/s for it: the model's choice, not LUMI's figure.
"#,
        grouped(DESK_PARAMS as u128),
        grouped(desk as u128),
        bytes(desk),
        tidy(desk_s, 2),
        tidy(desk_s * 1000.0 / STEP_MS, 0),
    ))
    .figure(
        fig("save-atomic"),
        "A model of one save of a checkpoint in 4 parts, over an old checkpoint already on disk as ckpt.pt. Choose how it is written and after which step it crashes. A killed process leaves the page cache to the kernel, which writes it out later: what was written is there. A power cut loses what only the page cache held: data reaches the disk only through fsync. The model takes the worst order for metadata: a truncation, a new file or a rename is on disk at once, before the data it refers to, which nothing forbids without fsync. After the crash the loader reads ckpt.pt and checks its length and checksum.",
    )
    .goal(
        "nousable",
        "Find a way of writing and a crash that leaves no usable checkpoint at all: neither the old one nor the new one.",
        fig("save-atomic"),
        "usable=0",
        "Overwrite in place and crash after the truncation and before the end: ckpt.pt holds part of the new checkpoint, or nothing, and the old one is gone. The checksum refuses it, and you start from scratch. Or rename without fsync and cut the power after the rename: the name points at the new file, whose data never reached the disk.\n\nThrough a temporary file with both fsyncs, no crash at any step does that: before the rename ckpt.pt is the old file, whole; after it, the new one, whole, because its data was on disk before the name moved. The price is room for two checkpoints on disk for a moment, and one fsync.",
    )
    .hint("Try overwriting in place first, with the crash in the middle of the writes.")
    .about(
        "bytes",
        "The 7.5-billion-parameter fine-tune saves its fp32 master weights and Adam's two moments. How many seconds does one checkpoint take at 2 GB/s (2 × 10⁹ bytes a second)?",
        big_s,
        0.5,
        "s",
        &format!(
            "7.5 × 10⁹ × 4 bytes × (1 + 2) = {} GB, and {} GB ÷ 2 GB/s = {} s.\n\nThe tempting answers: 15 s, the fp32 weights alone (30 GB), which resume nothing exactly; or 60 s with the fp16 weights added (2 more bytes a parameter, 120 GB), which is what you write if you save every tensor the GPUs hold, and is 16 bytes a parameter, the ZeRO paper's model states. On 8 ranks with sharding each writes an eighth, but they share the same file system, so the {} s is spent anyway if the file system is the limit.",
            tidy(big / GB, 0),
            tidy(big / GB, 0),
            tidy(big_s, 0),
            tidy(big_s, 0),
        ),
    )
    .hint("Parameters × 4 bytes × 3, divided by the rate.")
    .text(&format!(
        r#"
**How often.** Checkpoint every τ seconds of work, each costing δ seconds, with failures every M seconds on average. The checkpoints cost δ/τ of the time; a failure costs, on average, half an interval of work done again. So the share of time wasted is about δ/τ + τ/(2M), least where the two terms' slopes cancel, at

τ = √(2 δ M).

That is **Young's interval** (J. W. Young, "A first order approximation to the optimum checkpoint interval", 1974), the formula *State, checkpoints and recovery* derived in a day's terms. Aupy and others write the period with the checkpoint C included, T = √(2μC) + C, and with Daly's refinement for a restart time R, T = √(2(μ + R)C) + C (J. T. Daly, 2006, who also derives higher-order terms): "The former expression is the well-known Young's formula, while the latter is due to Daly." It is a first-order rule: it assumes δ is small beside M, and that failures arrive one at a time at random.

For failures with exponentially spaced gaps there is an exact expectation to test it against. A stretch of τ seconds of work and its δ seconds of saving passes only if no failure falls in it; since such failures have no memory, each try is a fresh chance, and the expected time to get the stretch through is M(e^((τ+δ)/M) − 1). A Rust program on the server simulates it: a job of 48 h of work, δ = 60 s, and M from Llama 3's figure, {} h; failures drawn with exponential gaps; 2 000 runs a seed at each interval; the waste is the time beyond 48 h:

```
{SIM_RUN}
```

The three seeds agree with the expectation to 0.2 percentage point at most, and all have their least waste near 1 050 to 1 150 s; Young says 1 156 s, 4% above the exact optimum, and the curve is so flat there that the difference costs nothing. Note also how lopsided it is: a quarter of the best interval wastes twice as much, four times it nearly as much. Without checkpoints this job would expect 6 × 10¹⁰ s, about 1 900 years.
"#,
        tidy(llama, 2),
    ))
    .figure(
        fig("save-interval"),
        &format!(
            "A model of a job of 48 h of work, LUMI's standard-g limit, on nodes that each fail once in {} h on average (8 GPUs of 50 000 h, this lesson's round figure from Llama 3), independently, with exponentially spaced gaps and no restart time. The curve is the waste, the expected time beyond 48 h as a share of it, M(e^((τ+δ)/M) − 1) a stretch, against the interval on a logarithmic scale; the dashed line is Young's √(2δM). The ring is the mean of 64 simulated runs at your interval (one fixed seed). Switch checkpoints off to see the chance of getting through in one go.",
            grouped(node_mtbf_h() as u128),
        ),
    )
    .goal(
        "near",
        "With 64 nodes and a 45 s checkpoint, choose an interval within 10% of the one with the least waste.",
        fig("save-interval"),
        "nodes=64&write=45&near=1",
        &format!(
            "The least waste is at about {} ({}); Young's √(2 × 45 × {}) = {} s, {} min, is within it, and so is any interval from about {} to {} min. The waste there is {}, against {} at the 32 minutes you started from: more than a third of that was spent on checkpoints that saved little.\n\nEach failure costs on average half an interval: at Young's interval {} h of work on 64 × 8 = 512 GPUs, {} GPU-hours, plus the restart. That is the bill the interval balances against δ/τ.",
            dur(best64),
            pct(near.waste_at(best64)),
            grouped(m64 as u128),
            tidy(young64, 0),
            tidy(young64 / 60.0, 2),
            tidy(best64 * 0.9 / 60.0, 0),
            tidy(best64 * 1.1 / 60.0, 0),
            pct(near.waste_at(young64)),
            pct(near.waste_at(near.tau())),
            tidy(lost_h, 2),
            tidy(lost_h * 512.0, 0),
        ),
    )
    .hint("Watch the waste in the readout as you move the interval: find its least value, then stay within a tenth of that interval.")
    .number(
        "young",
        "A job on 64 nodes whose nodes fail once in 6 250 h each, checkpoints of 45 s. What is Young's interval, in minutes?",
        young64 / 60.0,
        "min",
        &format!(
            "M = 6 250 h ÷ 64 = {} h = {} s. √(2 × 45 × {}) = √{} = {} s = {} min.\n\nTwo slips to watch. Mixing units: δ in seconds with M in hours gives √(2 × 45 × 97.66) = 93.75, which happens to be the answer in minutes, because √3600 = 60; with M in days the same slip gives nonsense, so keep both in seconds. And the M of one node, 22 500 000 s, gives √(2 × 45 × 22 500 000) = 45 000 s, 12.5 h: right for a job on one node only.",
            tidy(m64 / HOUR, 5),
            grouped(m64 as u128),
            tidy(m64, 1),
            grouped((2.0 * 45.0 * m64) as u128),
            tidy(young64, 0),
            tidy(young64 / 60.0, 2),
        ),
    )
    .with(fig("save-interval"))
    .hint("M of the job is M of a node divided by the nodes; keep both δ and M in seconds.")
    .text(
        r#"
**Slurm at its limit, and when it pre-empts.** From Slurm 25.11.2's pages. `sbatch --time`: "When the time limit is reached, each task in each job step is sent SIGTERM followed by SIGKILL. The interval between signals is specified by the Slurm configuration parameter KillWait." `slurm.conf`: `KillWait` is "The interval, in seconds, given to a job's processes between the SIGTERM and SIGKILL signals upon reaching its time limit", and "The default value is 30 seconds". Thirty seconds is too little to write 90 GB. So ask to be told earlier:

- `--signal=[{R|B}:]<sig_num>[@sig_time]`: "When a job is within sig_time seconds of its end time, send it the signal sig_num." "Due to the resolution of event handling by Slurm, the signal may be sent up to 60 seconds earlier than specified." "sig_time must have an integer value between 0 and 65535", and "If a sig_num is specified without any sig_time, the default time will be 60 seconds." To whom: "By default all job steps will be signaled, but not the batch shell itself"; "Use the "B:" option to signal only the batch shell, none of the other processes will be signaled."

**Pre-emption** is the administrators' choice per partition (`PreemptMode`: `OFF`, the default, `CANCEL`, `REQUEUE`, `SUSPEND`, `GANG`). The page "Preemption": "The job is immediately sent SIGCONT and SIGTERM signals in order to provide notification of its imminent termination", after which it has the partition's `GraceTime`, "a time period for a job to execute after it is selected to be preempted"; "the default value is zero". "This is followed by the SIGCONT, SIGTERM and SIGKILL signal sequence upon reaching its new end time." Your `--signal` comes at pre-emption only if the site sets `PreemptParameters=send_user_signal`.

**Coming back.** `--requeue`: the job "may be requeued explicitly by a system administrator, after node failure, or upon preemption by a higher priority job", and "When a job is requeued, the batch script is initiated from its beginning with the same job ID." (`JobRequeue` decides the default; "The default value is 1".) A job can also requeue itself: `scontrol requeue <jobid>` will "Requeue a running, suspended or finished Slurm batch job into pending state", and a site can set `RequeueExit` to requeue batch jobs "which exit with the specified values". Either way the restarted script finds `SLURM_RESTART_COUNT` "set to the number of times the job has been restarted", and the newest checkpoint on disk.
"#,
    )
    .figure(
        fig("save-signal"),
        &format!(
            "A model of the end of a Slurm job, times in seconds from its end time or from the moment it is selected for pre-emption. KillWait is the default {} s; at pre-emption the model adds it after the grace time too, as the sequence at a time limit. The handler sets a flag on the first signal; the step in progress then finishes (the model takes the worst case, a whole step of {} s, the fine-tune's step and the model's choice), then the checkpoint is written for the time you set, and the program exits. Slurm may send --signal up to 60 s earlier than asked, which only helps; the model sends it on time.",
            tidy(KILL_WAIT, 0),
            tidy(BIG_STEP_S, 0),
        ),
    )
    .goal(
        "latest",
        &format!("At the time limit, with a write of {GOAL_WRITE} s, set --signal to the latest moment that still lets the save finish (the smallest time before the end, in steps of 10 s)."),
        fig("save-signal"),
        &format!("mode=limit&write={GOAL_WRITE}&latest=1"),
        &format!(
            "{latest} s. The handler hears the signal {latest} s before the end, finishes its step {} s later and writes for {GOAL_WRITE} s, done {} s after the end, inside the {} s of KillWait. At {} s it would end {} s after the end, past SIGKILL. In general: sig_time ≥ step + write − KillWait.\n\nIn practice give it room: the write's rate is a share of a shared file system and can halve on a busy day, so set the signal for a slow write, not a typical one. Asking early costs little: the job loses at most sig_time of its allocation.",
            tidy(BIG_STEP_S, 0),
            tidy(f64::from(GOAL_WRITE) + BIG_STEP_S - f64::from(latest), 0),
            tidy(KILL_WAIT, 0),
            latest - 10,
            tidy(f64::from(GOAL_WRITE) + BIG_STEP_S - f64::from(latest - 10), 0),
        ),
    )
    .hint("Try 200 s, then come down in steps of 10 until the write is cut off.")
    .text(&format!(
        r#"
**The signal has to reach Python.** The handler is the one from *Processes, signals and the scheduler*, with a save: Python's documentation (3.15) says why a flag is all it should set: "the low-level signal handler sets a flag which tells the virtual machine to execute the corresponding Python signal handler at a later point". Run here, with Python 3.14.4: a training loop of 60 steps of 50 ms,

```python
{HANDLER_PY}
```

started five ways by a driver that sends SIGTERM to its own child's pid after step 5. The wrappers:

```bash
{WRAPPERS}
```

What it printed (some lines of each left out):

```
{HANDLER_RUN}
```

Python alone saved at step 5 and exited 99. Behind a plain bash script, bash died of the signal (−15) and Python, which never heard of it, ran all 60 steps. That is what happens wherever only one process is signalled: with `--signal=B:…`, which signals the batch shell alone, or to the first process of a container; when the time limit's SIGKILL follows, nothing was saved. (A job step started by `srun` is signalled as a whole, by Slurm's documentation of `--signal`: "By default all job steps will be signaled, but not the batch shell itself".) A trap on a foreground child is no better: bash runs the trap only after the child ends. What works: `exec`, so that Python *is* the process signalled (same pid, 2234271), or the child in the background with `wait`, whose trap forwards the signal at once. Under Slurm the simplest is to run Python as a job step with `srun`, which `--signal` without `B:` reaches directly.

**Restarts without a scheduler.** torchrun can restart the workers itself: `--max-restarts`, "Maximum number of worker group restarts before failing", default 0 in `torch/distributed/run.py` at v2.15.0, and "if k<=n workers fail all workers are stopped and restarted up to max_restarts"; `TORCHELASTIC_RESTART_COUNT` is "The number of worker group restarts so far". Every restart begins at your script's start, so the script must load the newest checkpoint first, as its page shows. Kubernetes does the same with pods (*Schedulers: Slurm and Kubernetes*).

**And what you did twice.** The steps between the checkpoint and the crash run again: every log line, metric and evaluation in them is written twice. Key them by step and write them idempotently, as *Exactly once: what it means and what it costs* did for a sink, or the curve you read will have a kink where the job restarted.
"#
    ))
    .number(
        "handler",
        &format!("A job runs `srun python train.py` with `--signal=USR1@{}`, KillWait at its default, and steps of 4 s. At the time limit, what is the longest checkpoint write, in seconds, that is sure to finish before SIGKILL?", tidy(HANDLER_SIG, 0)),
        handler,
        "s",
        &format!(
            "USR1 comes {} s (or up to 60 s more) before the end; SIGTERM at the end, SIGKILL {} s later. From USR1 to SIGKILL: {} s. The handler waits for the step in progress, up to 4 s: {} + {} − 4 = {} s.\n\nThe tempting answer is {}: it forgets the step that is running when the signal lands, and that a handler cannot save in the middle of one. The SIGTERM at the end changes nothing; the flag is already set. The 60 s that Slurm may add are a gift you cannot count on.",
            tidy(HANDLER_SIG, 0),
            tidy(KILL_WAIT, 0),
            tidy(HANDLER_SIG + KILL_WAIT, 0),
            tidy(HANDLER_SIG, 0),
            tidy(KILL_WAIT, 0),
            tidy(handler, 0),
            tidy(HANDLER_SIG + KILL_WAIT, 0),
        ),
    )
    .hint("From the signal to SIGKILL, less the step that is running.")
    .task(&format!(
        r#"
Make a job save, exit and requeue itself on your laptops. NOT RUN: written from PyTorch 2.15.0's and Slurm 25.11.2's documentation. Slurm 25.11.2 is installed on the laptops from Ubuntu's packages; run this only once your cluster's controller and a node are up (`sinfo` lists a partition in state `idle`).

1. On the node that will run it (laptopthree, no GPU needed, which the script names with `--nodelist`), install PyTorch's CPU wheel as in the earlier lessons (`python3 -m venv .venv`, `. .venv/bin/activate`, then `pip3 install torch --index-url https://download.pytorch.org/whl/cpu`), make `mkdir -p ~/ckpt`, and save this as `train.py`:

```python
{TRAIN_PY}
```

2. Run it once without Slurm to get the uninterrupted answer: `python3 train.py /tmp/ref.pt`, and note the line `done:`. Then `rm /tmp/ref.pt*`.
3. Save this as `desk.sh` and submit it with `sbatch desk.sh` from the shell in which the virtual environment is active (sbatch passes your environment on, so `python3` finds torch):

```bash
{SBATCH}
```

4. Predict, then watch with `squeue --me` and `cat desk-*.out`: USR1 comes 120 s before the end of the 5 minutes, or up to 60 s earlier (Slurm's resolution), so two to three minutes in; `signal: saved at step …`, exit 99, `scontrol requeue`, and the job pending again with the same id, for about two minutes (slurm.conf's `cred_expire`, 120 s by default, "also controls how long a requeued job must wait before starting again"). The 6 000 steps need at least five minutes of running, so expect `start: restart count 1`, `resumed at step …`, perhaps a `2`, and at the end the same `done:` line as step 2, to the last digit, if everything that decides a step was saved (the script uses one thread so that the run outside Slurm and the runs inside add in the same order; PyTorch does not promise equal bits across machines). `scontrol show job <id>` shows its `Restarts=`.
5. Then break it on purpose: take `"rng": torch.get_rng_state()` out of `save()` and the `set_rng_state` line out of the load, and run steps 2 to 4 again. Dropout masks after the restart are other ones: predict whether the `done:` line still matches.
"#
    ))
    .text(
        r#"
**What you can do now**

- Compute a job's mean time between failures as M/N, and its chance of running through without one.
- List what a checkpoint must hold for an exact resume (weights, optimiser, scheduler, scaler, epoch and step, every generator, the data position) and say what each omission does, silently.
- Save and load in PyTorch with `weights_only`, from rank 0 under DDP without the `module.` prefix, with `map_location` and a barrier, and say where bit-for-bit stops being promised.
- Write a checkpoint so that no crash leaves you without one: temporary file, fsync, rename, fsync of the directory; keep the last k; verify a length and checksum on load.
- Size a checkpoint and its write, and choose its interval by Young's √(2δM).
- Make a Slurm job hear its end in time with `--signal`, forward the signal to Python, save, exit and requeue itself, and know what `KillWait`, `GraceTime` and `SLURM_RESTART_COUNT` mean.

Next: Mixed precision and gradient accumulation.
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

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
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

/// A share as a percentage, to one decimal: "2.6%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A small number in the form 1.2 × 10⁻³.
fn sci(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let exp = value.abs().log10().floor() as i32;
    let mant = value / 10f64.powi(exp);
    let sup: String = exp
        .to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect();
    format!("{} × 10{sup}", tidy(mant, 1))
}

/// Seconds in the unit that reads best.
fn dur(s: f64) -> String {
    if s < 120.0 {
        format!("{} s", tidy(s, 0))
    } else if s < 2.0 * HOUR {
        format!("{} min", tidy(s / 60.0, 1))
    } else {
        format!("{} h", tidy(s / HOUR, 1))
    }
}

/// Whether a goal's `value` is the number `x`.
fn is(value: &str, x: f64) -> bool {
    value.parse::<f64>().is_ok_and(|v| (v - x).abs() < 1e-9)
}

/// Whether a goal's `value` ("1" or "0") says `holds`.
fn flag(value: &str, holds: bool) -> bool {
    (value == "1") == holds
}

/// SplitMix64: a small fixed generator.
#[derive(Clone, Copy)]
struct Mix(u64);

impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

// The resume: a small model, crashed and resumed.

const RN: usize = 24;
const RD: usize = 2;
const RB: usize = 4;
const R_PER: usize = RN / RB;
const R_EPOCHS: usize = 3;
const R_T: usize = R_PER * R_EPOCHS;
const R_K: usize = 4;
const R_KEEP: f64 = 0.75;
const R_LR: f32 = 0.5;
const R_BETA: f32 = 0.9;
const R_SEED: u64 = 5;
/// The items a checkpoint may hold besides the weights: key and name.
const ITEMS: [(&str, &str); 4] = [
    ("momentum", "momentum"),
    ("scheduler", "scheduler"),
    ("generator", "generator"),
    ("position", "data position"),
];

type Xs = [[f32; RD]; RN];

/// The tickets: two features, a label from a noisy line.
#[allow(clippy::needless_range_loop)]
fn r_data() -> (Xs, [f32; RN]) {
    let mut r = Mix(3);
    let mut x = [[0f32; RD]; RN];
    let mut y = [0f32; RN];
    for i in 0..RN {
        let a = (r.unit() * 2.0 - 1.0) as f32;
        let b = (r.unit() * 2.0 - 1.0) as f32;
        let noise = (r.unit() - 0.5) as f32 * 0.6;
        x[i] = [a, b];
        y[i] = if a - 0.5 * b + noise > 0.0 { 1.0 } else { 0.0 };
    }
    (x, y)
}

/// An epoch's order from seed + epoch.
fn r_order(epoch: usize) -> [usize; RN] {
    let mut p = [0usize; RN];
    for (i, v) in p.iter_mut().enumerate() {
        *v = i;
    }
    let mut r = Mix(100 + epoch as u64);
    for i in (1..RN).rev() {
        let j = (r.next() % (i as u64 + 1)) as usize;
        p.swap(i, j);
    }
    p
}

#[derive(Clone)]
struct RState {
    t: usize,
    sched: usize,
    rng: u64,
    w: [f32; RD + 1],
    v: [f32; RD + 1],
    seen: [u8; RN],
}

fn r_fresh() -> RState {
    RState {
        t: 0,
        sched: 0,
        rng: R_SEED,
        w: [0.0; RD + 1],
        v: [0.0; RD + 1],
        seen: [0; RN],
    }
}

#[allow(clippy::needless_range_loop)]
fn r_step(s: &mut RState, x: &Xs, y: &[f32; RN]) {
    let order = r_order(s.t / R_PER);
    let off = s.t % R_PER;
    let mut r = Mix(s.rng);
    let mask: Vec<f32> = (0..RD)
        .map(|_| {
            if r.unit() < R_KEEP {
                (1.0 / R_KEEP) as f32
            } else {
                0.0
            }
        })
        .collect();
    s.rng = r.0;
    let mut g = [0f32; RD + 1];
    for &i in &order[off * RB..(off + 1) * RB] {
        let mut z = s.w[RD];
        for k in 0..RD {
            z += s.w[k] * x[i][k] * mask[k];
        }
        let e = 1.0 / (1.0 + (-z).exp()) - y[i];
        for k in 0..RD {
            g[k] += e * x[i][k] * mask[k];
        }
        g[RD] += e;
        s.seen[i] += 1;
    }
    let lr = R_LR * 0.5f32.powi((s.sched / R_PER) as i32);
    for k in 0..=RD {
        s.v[k] = R_BETA * s.v[k] + g[k] / RB as f32;
        s.w[k] -= lr * s.v[k];
    }
    s.t += 1;
    s.sched += 1;
}

#[allow(clippy::needless_range_loop)]
fn r_loss(w: &[f32; RD + 1], x: &Xs, y: &[f32; RN]) -> f64 {
    let mut l = 0.0;
    for i in 0..RN {
        let mut z = f64::from(w[RD]);
        for k in 0..RD {
            z += f64::from(w[k]) * f64::from(x[i][k]);
        }
        let p = 1.0 / (1.0 + (-z).exp());
        l -= if y[i] > 0.5 { p.ln() } else { (1.0 - p).ln() };
    }
    l / RN as f64
}

/// Both runs, for drawing and checking.
struct Outcome {
    ref_loss: Vec<f64>,
    ref_w: [f32; RD + 1],
    from: usize,
    res_loss: Vec<f64>,
    res_w: [f32; RD + 1],
    seen: [u8; RN],
}

impl Outcome {
    fn differ(&self) -> usize {
        (0..=RD)
            .filter(|&k| self.ref_w[k].to_bits() != self.res_w[k].to_bits())
            .count()
    }

    fn most(&self) -> f64 {
        (0..=RD)
            .map(|k| f64::from((self.ref_w[k] - self.res_w[k]).abs()))
            .fold(0.0, f64::max)
    }

    fn twice(&self) -> usize {
        self.seen
            .iter()
            .filter(|c| usize::from(**c) > R_EPOCHS)
            .count()
    }
}

#[derive(Debug)]
pub struct Resume {
    crash: u32,
    keep: [bool; 4],
}

impl Resume {
    pub fn new(spec: &FigureSpec) -> Self {
        let omit = spec.text("omit", "generator");
        let mut keep = [true; 4];
        for (k, (key, _)) in ITEMS.iter().enumerate() {
            if *key == omit {
                keep[k] = false;
            }
        }
        Self {
            crash: stop(spec.number("crash", 10.0), 5, (R_T - 1) as u32),
            keep,
        }
    }

    fn from(&self) -> usize {
        self.crash as usize / R_K * R_K
    }

    fn outcome(&self) -> Outcome {
        let (x, y) = r_data();
        let from = self.from();
        let mut s = r_fresh();
        let mut ref_loss = vec![r_loss(&s.w, &x, &y)];
        let mut saved = None;
        while s.t < R_T {
            r_step(&mut s, &x, &y);
            ref_loss.push(r_loss(&s.w, &x, &y));
            if s.t == from {
                saved = Some(s.clone());
            }
        }
        let mut r = saved.unwrap_or_else(r_fresh);
        if !self.keep[0] {
            r.v = [0.0; RD + 1];
        }
        if !self.keep[1] {
            r.sched = 0;
        }
        if !self.keep[2] {
            r.rng = R_SEED;
        }
        if !self.keep[3] {
            r.t = 0;
        }
        let mut res_loss = ref_loss[..=from].to_vec();
        while r.t < R_T {
            r_step(&mut r, &x, &y);
            res_loss.push(r_loss(&r.w, &x, &y));
        }
        Outcome {
            ref_loss,
            ref_w: s.w,
            from,
            res_loss,
            res_w: r.w,
            seen: r.seen,
        }
    }

    fn kept_text(&self, kept: bool) -> String {
        let names: Vec<&str> = ITEMS
            .iter()
            .zip(self.keep)
            .filter(|(_, k)| *k == kept)
            .map(|((_, n), _)| *n)
            .collect();
        match names.len() {
            0 => "none".to_owned(),
            1 => names[0].to_owned(),
            n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
        }
    }
}

impl Figure for Resume {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let o = self.outcome();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "crash after step {}, resumed from the checkpoint of step {}",
                self.crash, o.from
            ),
        );
        svg.text((8.0, 38.0), "lf-small lf-muted", "in the checkpoint");
        svg.rect((8.0, 46.0, 124.0, 26.0), 4.0, "lf-on");
        svg.text((70.0, 63.0), "lf-mid lf-small lf-on-ink", "weights: always");
        for (k, (key, name)) in ITEMS.iter().enumerate() {
            let y = 78.0 + 32.0 * k as f64;
            let kept = self.keep[k];
            let label = format!("{name}: {}", if kept { "in" } else { "out" });
            svg.hit(
                &format!("item:{key}"),
                &format!("{name}, {}", if kept { "saved" } else { "left out" }),
                |s| {
                    s.rect(
                        (8.0, y, 124.0, 26.0),
                        4.0,
                        if kept { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (70.0, y + 17.0),
                        if kept {
                            "lf-mid lf-small lf-on-ink"
                        } else {
                            "lf-mid lf-small lf-muted"
                        },
                        &label,
                    );
                },
            );
        }
        // The loss curves.
        let (x0, x1, y0, y1) = (154.0, 392.0, 52.0, 180.0);
        let steps = o.ref_loss.len().max(o.res_loss.len()) - 1;
        let all = o.ref_loss.iter().chain(&o.res_loss);
        let lo = all.clone().copied().fold(f64::INFINITY, f64::min);
        let hi = all.copied().fold(f64::NEG_INFINITY, f64::max);
        let span = (hi - lo).max(1e-6);
        let px = |i: usize| x0 + (x1 - x0) * i as f64 / steps as f64;
        let py = |l: f64| y1 - (y1 - y0) * (l - lo) / span;
        svg.text(
            (x0, 30.0),
            "lf-tiny lf-muted",
            "dashed: uninterrupted; solid: resumed",
        );
        svg.text((x0, 44.0), "lf-tiny lf-muted", "loss on all 24 tickets");
        svg.line((x0, y1), (x1, y1), "lf-rule");
        svg.line((x0, y0), (x0, y1), "lf-rule");
        svg.text((x0, y1 + 12.0), "lf-mid lf-tiny lf-muted", "0");
        let path = |ls: &[f64]| {
            ls.iter()
                .enumerate()
                .map(|(i, l)| format!("{}{} {}", if i == 0 { "M" } else { "L" }, px(i), py(*l)))
                .collect::<String>()
        };
        let cx = px(self.crash as usize);
        svg.line((cx, y0), (cx, y1 + 14.0), "lf-bad-line lf-thin lf-dash");
        svg.text((cx, y1 + 24.0), "lf-mid lf-tiny lf-bad", "crash");
        let fx = px(o.from);
        svg.line((fx, y0), (fx, y1), "lf-accent-line lf-thin");
        svg.text((fx, y1 + 12.0), "lf-mid lf-tiny lf-accent", "saved");
        svg.path(&path(&o.res_loss), "lf-none lf-accent-line");
        svg.path(&path(&o.ref_loss), "lf-none lf-line lf-dash");
        // The tickets.
        svg.text(
            (8.0, 226.0),
            "lf-small lf-muted",
            "times each ticket was trained on (3 is right)",
        );
        for (i, c) in o.seen.iter().enumerate() {
            let x = 8.0 + 16.0 * i as f64;
            let off = usize::from(*c) != R_EPOCHS;
            svg.rect(
                (x, 234.0, 15.0, 22.0),
                2.0,
                if off { "lf-fill-bad" } else { "lf-box" },
            );
            svg.text((x + 7.5, 249.0), "lf-mid lf-small", &c.to_string());
        }
        let verdict = if o.differ() == 0 {
            "final weights: equal to the uninterrupted run's, bit for bit".to_owned()
        } else {
            format!(
                "final weights: {} of 3 differ, by up to {}",
                o.differ(),
                tidy(o.most(), 4)
            )
        };
        svg.text(
            (8.0, 284.0),
            if o.differ() == 0 {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "crash",
            "Crash after step",
            (5.0, (R_T - 1) as f64, 1.0),
            f64::from(self.crash),
            format!("step {}", self.crash),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("crash") {
            self.crash = stop(v, 5, (R_T - 1) as u32);
        }
        if let Some(key) = action.hit("item:")
            && let Some(k) = ITEMS.iter().position(|(k, _)| *k == key)
        {
            self.keep[k] = !self.keep[k];
        }
    }

    fn readout(&self) -> String {
        let o = self.outcome();
        format!(
            "Crash after step {}, resumed from step {} with {} restored and {} left out: {} of 3 weights differ from the uninterrupted run's (by up to {}), and {} trained on more than 3 times.",
            self.crash,
            o.from,
            self.kept_text(true),
            self.kept_text(false),
            o.differ(),
            tidy(o.most(), 4),
            crate::kit::counted(o.twice(), "ticket was", "tickets were"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let o = self.outcome();
        all_wanted(goal, |key, value| match key {
            "crash" => is(value, f64::from(self.crash)),
            "exact" => flag(value, o.differ() == 0),
            "twice" => flag(value, o.twice() > 0),
            _ => false,
        })
    }
}

// The atomic write: what a crash leaves on disk.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Old(u8),
    New(u8),
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    OpenTrunc,
    OpenTmp,
    Write(u8),
    Fsync,
    Close,
    Rename,
    FsyncDir,
}

const PARTS: u8 = 4;
const METHODS: [&str; 3] = ["in place", "rename", "rename, no fsync"];
const METHOD_KEYS: [&str; 3] = ["inplace", "rename", "nofsync"];

fn ops(method: usize) -> Vec<Op> {
    let writes = (1..=PARTS).map(Op::Write);
    match method {
        0 => [Op::OpenTrunc]
            .into_iter()
            .chain(writes)
            .chain([Op::Fsync, Op::Close])
            .collect(),
        1 => [Op::OpenTmp]
            .into_iter()
            .chain(writes)
            .chain([Op::Fsync, Op::Close, Op::Rename, Op::FsyncDir])
            .collect(),
        _ => [Op::OpenTmp]
            .into_iter()
            .chain(writes)
            .chain([Op::Close, Op::Rename])
            .collect(),
    }
}

fn op_text(op: Op) -> String {
    match op {
        Op::OpenTrunc => "open ckpt.pt, truncating it".to_owned(),
        Op::OpenTmp => "create ckpt.tmp".to_owned(),
        Op::Write(i) => format!("write part {i}"),
        Op::Fsync => "fsync the file".to_owned(),
        Op::Close => "close it".to_owned(),
        Op::Rename => "rename ckpt.tmp to ckpt.pt".to_owned(),
        Op::FsyncDir => "fsync the directory".to_owned(),
    }
}

/// A file: what the page cache holds, and what the disk holds.
#[derive(Clone, Default)]
struct Held {
    cache: Vec<Part>,
    disk: Vec<Part>,
}

#[derive(Debug)]
pub struct Atomic {
    method: usize,
    crash: u32,
    power: bool,
}

impl Atomic {
    pub fn new(spec: &FigureSpec) -> Self {
        let method = METHOD_KEYS
            .iter()
            .position(|k| *k == spec.text("method", "rename"))
            .unwrap_or(1);
        Self {
            method,
            crash: stop(spec.number("crash", 3.0), 0, 9),
            power: spec.flag("power"),
        }
    }

    fn steps(&self) -> usize {
        ops(self.method).len()
    }

    fn done(&self) -> usize {
        (self.crash as usize).min(self.steps())
    }

    /// ckpt.pt and ckpt.tmp after the crash, as the loader would read them.
    fn after(&self) -> (Option<Vec<Part>>, Option<Vec<Part>>) {
        let old: Vec<Part> = (1..=PARTS).map(Part::Old).collect();
        let mut pt = Some(Held {
            cache: old.clone(),
            disk: old,
        });
        let mut tmp: Option<Held> = None;
        let in_place = self.method == 0;
        for op in ops(self.method).into_iter().take(self.done()) {
            if op == Op::Rename {
                pt = tmp.take();
                continue;
            }
            let target = if in_place { &mut pt } else { &mut tmp };
            match op {
                Op::OpenTrunc | Op::OpenTmp => *target = Some(Held::default()),
                Op::Write(i) => {
                    if let Some(h) = target.as_mut() {
                        h.cache.push(Part::New(i));
                    }
                }
                Op::Fsync => {
                    if let Some(h) = target.as_mut() {
                        h.disk = h.cache.clone();
                    }
                }
                Op::Close | Op::FsyncDir | Op::Rename => {}
            }
        }
        let read = |h: Option<Held>| h.map(|h| if self.power { h.disk } else { h.cache });
        (read(pt), read(tmp))
    }

    /// Which checkpoint ckpt.pt holds whole, if any.
    fn whole(pt: Option<&Vec<Part>>) -> Option<&'static str> {
        let pt = pt?;
        let all = |f: fn(u8) -> Part| {
            pt.len() == PARTS as usize && (1..=PARTS).all(|i| pt[i as usize - 1] == f(i))
        };
        if all(Part::Old) {
            Some("old")
        } else if all(Part::New) {
            Some("new")
        } else {
            None
        }
    }

    fn usable(&self) -> bool {
        Self::whole(self.after().0.as_ref()).is_some()
    }

    fn crash_text(&self) -> String {
        let ops = ops(self.method);
        match self.done() {
            0 => "before the first step".to_owned(),
            d if d >= ops.len() => "after the last step".to_owned(),
            d => format!("after step {d}, {}", op_text(ops[d - 1])),
        }
    }

    fn verdict(&self) -> String {
        let (pt, _) = self.after();
        match (Self::whole(pt.as_ref()), pt) {
            (Some(which), _) => format!("ckpt.pt holds the {which} checkpoint, whole: usable"),
            (None, None) => "there is no ckpt.pt: no usable checkpoint".to_owned(),
            (None, Some(p)) if p.is_empty() => "ckpt.pt is empty: no usable checkpoint".to_owned(),
            (None, Some(p)) => format!(
                "ckpt.pt holds {} of {PARTS} parts: the checksum fails, no usable checkpoint",
                p.len()
            ),
        }
    }
}

fn part_text(p: Part) -> String {
    match p {
        Part::Old(i) => format!("old {i}"),
        Part::New(i) => format!("new {i}"),
    }
}

impl Figure for Atomic {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ops = ops(self.method);
        let done = self.done();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}: {}",
                if self.power {
                    "power cut"
                } else {
                    "process killed"
                },
                self.crash_text()
            ),
        );
        for (i, op) in ops.iter().enumerate() {
            let y = 40.0 + 22.0 * i as f64;
            let class = if i < done {
                "lf-small"
            } else {
                "lf-small lf-muted"
            };
            svg.text((8.0, y), class, &format!("{} {}", i + 1, op_text(*op)));
        }
        let cy = 40.0 + 22.0 * done as f64 - 15.0;
        svg.line((4.0, cy), (196.0, cy), "lf-bad-line");
        svg.text((196.0, cy - 3.0), "lf-end lf-tiny lf-bad", "crash");
        let (pt, tmp) = self.after();
        svg.text(
            (212.0, 40.0),
            "lf-small lf-muted",
            "on disk after the crash",
        );
        let mut file = |name: &str, y: f64, parts: Option<&Vec<Part>>| {
            svg.text((212.0, y), "lf-small lf-bold", name);
            match parts {
                None => {
                    svg.text((212.0, y + 22.0), "lf-small lf-muted", "no such file");
                }
                Some(p) => {
                    for i in 0..PARTS as usize {
                        let x = 212.0 + 45.0 * i as f64;
                        match p.get(i) {
                            Some(part) => {
                                let class = match part {
                                    Part::Old(_) => "lf-c1",
                                    Part::New(_) => "lf-c2",
                                };
                                svg.rect((x, y + 8.0, 42.0, 24.0), 3.0, class);
                                svg.text(
                                    (x + 21.0, y + 24.0),
                                    "lf-mid lf-small",
                                    &part_text(*part),
                                );
                            }
                            None => {
                                svg.rect((x, y + 8.0, 42.0, 24.0), 3.0, "lf-box lf-dash");
                                svg.text((x + 21.0, y + 24.0), "lf-mid lf-tiny lf-muted", "empty");
                            }
                        }
                    }
                }
            }
        };
        file("ckpt.pt", 70.0, pt.as_ref());
        file("ckpt.tmp", 130.0, tmp.as_ref());
        let ok = self.usable();
        let verdict = self.verdict();
        let (first, second) = match verdict.split_once(": ") {
            Some((a, b)) => (format!("{a}:"), b.to_owned()),
            None => (verdict.clone(), String::new()),
        };
        let class = if ok {
            "lf-small lf-good"
        } else {
            "lf-small lf-bad"
        };
        svg.text((8.0, 252.0), class, &first);
        svg.text((8.0, 270.0), class, &second);
        svg.text(
            (8.0, 290.0),
            "lf-small lf-muted",
            &format!("writing: {}", METHODS[self.method]),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("method", "How it is written", &METHODS, self.method),
            slider(
                "crash",
                "Crash after step",
                (0.0, 9.0, 1.0),
                f64::from(self.crash),
                if self.done() >= self.steps() {
                    "after the last".to_owned()
                } else {
                    format!("step {}", self.done())
                },
            ),
            toggle("power", "Power cut (page cache lost)", self.power),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("method") {
            self.method = i.min(METHODS.len() - 1);
        }
        if let Some(v) = action.set("crash") {
            self.crash = stop(v, 0, 9);
        }
        if action.pressed() == Some("power") {
            self.power = !self.power;
        }
    }

    fn readout(&self) -> String {
        format!(
            "Writing {} with a {} {}: {}.",
            match self.method {
                0 => "over ckpt.pt in place",
                1 => "to ckpt.tmp with fsync, then renaming",
                _ => "to ckpt.tmp without fsync, then renaming",
            },
            if self.power { "power cut" } else { "kill" },
            self.crash_text(),
            self.verdict()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "usable" => flag(value, self.usable()),
            "method" => value == METHOD_KEYS[self.method],
            "power" => flag(value, self.power),
            _ => false,
        })
    }
}

// The interval: waste against the checkpoint interval.

const WRITES: [f64; 8] = [10.0, 20.0, 30.0, 45.0, 60.0, 120.0, 300.0, 600.0];
const TAU_STOPS: u32 = 36;
const MAX_NODES: u32 = 128;
const SIM_RUNS: u32 = 64;
const SIM_SEED: u64 = 11;
const Y_MAX: f64 = 0.3;

/// The interval at stop `k`: 1 min × 2^(k/4).
fn tau_at(k: u32) -> f64 {
    60.0 * 2f64.powf(f64::from(k) / 4.0)
}

#[derive(Debug)]
pub struct Interval {
    k: u32,
    nodes: u32,
    write: usize,
    on: bool,
}

impl Interval {
    pub fn new(spec: &FigureSpec) -> Self {
        let w = spec.number("write", 45.0);
        Self {
            k: stop(spec.number("k", 20.0), 0, TAU_STOPS),
            nodes: stop(spec.number("nodes", 64.0), 1, MAX_NODES),
            write: WRITES
                .iter()
                .position(|x| (*x - w).abs() < 1e-9)
                .unwrap_or(3),
            on: !spec.flag("off"),
        }
    }

    fn tau(&self) -> f64 {
        tau_at(self.k)
    }

    fn delta(&self) -> f64 {
        WRITES[self.write]
    }

    /// The job's mean time between failures, in seconds.
    fn m(&self) -> f64 {
        node_mtbf_h() / f64::from(self.nodes) * HOUR
    }

    /// The expected time to do the work in stretches of `tau`.
    fn expected(tau: f64, delta: f64, m: f64) -> f64 {
        let w = WORK_H * HOUR;
        let n = (w / tau).floor();
        let rest = w - n * tau;
        let one = |s: f64| m * ((s + delta) / m).exp_m1();
        let mut e = n * one(tau);
        if rest > 1e-9 {
            e += one(rest);
        }
        e
    }

    fn waste_at(&self, tau: f64) -> f64 {
        Self::expected(tau, self.delta(), self.m()) / (WORK_H * HOUR) - 1.0
    }

    /// The interval with the least expected waste, to a second.
    fn best(&self) -> f64 {
        let (mut lo, mut hi) = (1.0f64, 2.0 * WORK_H * HOUR);
        for _ in 0..200 {
            let a = lo + (hi - lo) / 3.0;
            let b = hi - (hi - lo) / 3.0;
            if self.waste_at(a) < self.waste_at(b) {
                hi = b;
            } else {
                lo = a;
            }
        }
        (lo + hi) / 2.0
    }

    /// The mean waste of `SIM_RUNS` simulated runs at the chosen interval.
    fn simulated(&self) -> f64 {
        let (tau, delta, m) = (self.tau(), self.delta(), self.m());
        let w = WORK_H * HOUR;
        let mut r = Mix(SIM_SEED);
        let mut total = 0.0;
        for _ in 0..SIM_RUNS {
            let mut done = 0.0;
            let mut time = 0.0;
            while done < w - 1e-9 {
                let seg = tau.min(w - done);
                let mut tries = 0;
                loop {
                    let gap = -m * (1.0 - r.unit()).ln();
                    tries += 1;
                    if gap >= seg + delta || tries > 100_000 {
                        time += seg + delta;
                        break;
                    }
                    time += gap;
                }
                done += seg;
            }
            total += time;
        }
        total / f64::from(SIM_RUNS) / w - 1.0
    }

    /// The chance that the job runs its 48 h with no failure.
    fn through(&self) -> f64 {
        (-WORK_H * HOUR / self.m()).exp()
    }

    fn near(&self) -> bool {
        let best = self.best();
        self.on && (self.tau() - best).abs() <= 0.1 * best
    }
}

impl Figure for Interval {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = self.m();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} nodes: a failure every {} h; checkpoint {} s",
                self.nodes,
                tidy(m / HOUR, 1),
                tidy(self.delta(), 0)
            ),
        );
        let (x0, x1, y0, y1) = (40.0, 388.0, 40.0, 220.0);
        let lx = |tau: f64| x0 + (x1 - x0) * (tau / 60.0).log2() / (f64::from(TAU_STOPS) / 4.0);
        let ly = |w: f64| y1 - (y1 - y0) * w.clamp(0.0, Y_MAX) / Y_MAX;
        svg.line((x0, y1), (x1, y1), "lf-rule");
        svg.line((x0, y0), (x0, y1), "lf-rule");
        for (v, name) in [(0.0, "0%"), (0.1, "10%"), (0.2, "20%"), (0.3, "30%")] {
            svg.text((x0 - 4.0, ly(v) + 4.0), "lf-end lf-tiny lf-muted", name);
        }
        for (t, name) in [
            (60.0, "1 min"),
            (600.0, "10 min"),
            (3600.0, "1 h"),
            (28_800.0, "8 h"),
        ] {
            svg.line((lx(t), y1), (lx(t), y1 + 4.0), "lf-rule");
            svg.text((lx(t), y1 + 16.0), "lf-mid lf-tiny lf-muted", name);
        }
        svg.text(
            (x1, y1 + 30.0),
            "lf-end lf-tiny lf-muted",
            "interval of work between checkpoints",
        );
        let d: String = (0..=TAU_STOPS * 2)
            .map(|i| {
                let t = 60.0 * 2f64.powf(f64::from(i) / 8.0);
                format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { "L" },
                    lx(t),
                    ly(self.waste_at(t))
                )
            })
            .collect();
        svg.path(&d, "lf-none lf-line");
        let yg = young(self.delta(), m);
        if yg <= tau_at(TAU_STOPS) {
            svg.line((lx(yg), y0), (lx(yg), y1), "lf-accent-line lf-dash");
            svg.text((lx(yg) + 3.0, y0 + 10.0), "lf-tiny lf-accent", "Young");
        }
        let t = self.tau();
        if self.on {
            let w = self.waste_at(t);
            svg.line((lx(t), y0), (lx(t), y1), "lf-line lf-thin");
            svg.circle((lx(t), ly(w)), 4.0, "lf-dot");
            svg.circle((lx(t), ly(self.simulated())), 7.0, "lf-none lf-accent-line");
            svg.text(
                (8.0, 272.0),
                "lf-small",
                &format!(
                    "every {}: waste {} expected, {} in {SIM_RUNS} simulated runs",
                    dur(t),
                    pct(w),
                    pct(self.simulated())
                ),
            );
            let best = self.best();
            svg.text(
                (8.0, 290.0),
                "lf-small lf-muted",
                &format!(
                    "least {} at {}; Young's √(2δM) = {}",
                    pct(self.waste_at(best)),
                    dur(best),
                    dur(yg)
                ),
            );
        } else {
            svg.rect((60.0, 80.0, 300.0, 70.0), 6.0, "lf-soft");
            svg.text((210.0, 104.0), "lf-mid lf-small lf-bold", "no checkpoints");
            svg.text(
                (210.0, 124.0),
                "lf-mid lf-small",
                &format!("48 h without a failure: chance {}", pct(self.through())),
            );
            svg.text(
                (210.0, 142.0),
                "lf-mid lf-small",
                &format!(
                    "expected time to finish: {}",
                    dur(m * (WORK_H * HOUR / m).exp_m1())
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "k",
                "Interval",
                (0.0, f64::from(TAU_STOPS), 1.0),
                f64::from(self.k),
                dur(self.tau()),
            ),
            slider(
                "nodes",
                "Nodes",
                (1.0, f64::from(MAX_NODES), 1.0),
                f64::from(self.nodes),
                format!("{} nodes", self.nodes),
            ),
            slider(
                "write",
                "Checkpoint takes",
                (0.0, (WRITES.len() - 1) as f64, 1.0),
                self.write as f64,
                format!("{} s", tidy(self.delta(), 0)),
            ),
            toggle("on", "Checkpoints", self.on),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("k") {
            self.k = stop(v, 0, TAU_STOPS);
        }
        if let Some(v) = action.set("nodes") {
            self.nodes = stop(v, 1, MAX_NODES);
        }
        if let Some(v) = action.set("write") {
            self.write = stop(v, 0, (WRITES.len() - 1) as u32) as usize;
        }
        if action.pressed() == Some("on") {
            self.on = !self.on;
        }
    }

    fn readout(&self) -> String {
        let m = self.m();
        if self.on {
            format!(
                "On {} nodes the job fails every {} h on average; checkpoints of {} s every {} waste {} of its 48 h ({} in {SIM_RUNS} simulated runs), and the least waste, {}, is at {}, where Young's interval is {}.",
                self.nodes,
                tidy(m / HOUR, 1),
                tidy(self.delta(), 0),
                dur(self.tau()),
                pct(self.waste_at(self.tau())),
                pct(self.simulated()),
                pct(self.waste_at(self.best())),
                dur(self.best()),
                dur(young(self.delta(), m)),
            )
        } else {
            format!(
                "On {} nodes without checkpoints, the job runs its 48 h without a failure with a chance of {}, and expects to finish after {}.",
                self.nodes,
                pct(self.through()),
                dur(m * (WORK_H * HOUR / m).exp_m1()),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "nodes" => is(value, f64::from(self.nodes)),
            "write" => is(value, self.delta()),
            "near" => flag(value, self.near()),
            "through" => flag(value, !self.on && self.through() >= 0.5),
            _ => false,
        })
    }
}

// The signal: a Slurm job at its end.

const EVENTS: [&str; 2] = ["time limit", "pre-emption"];

/// When things happen, in seconds from the end time or the pre-emption.
struct Timeline {
    notice: f64,
    notice_name: &'static str,
    terms: Vec<f64>,
    kill: f64,
    step_end: f64,
    done: f64,
}

impl Timeline {
    fn saved(&self) -> bool {
        self.done <= self.kill
    }
}

#[derive(Debug)]
pub struct Signal {
    preempt: bool,
    write: u32,
    sig: u32,
    grace: u32,
}

impl Signal {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            preempt: spec.text("mode", "limit") == "preempt",
            write: stop(spec.number("write", 60.0) / 5.0, 2, 60) * 5,
            sig: stop(spec.number("sig", 0.0) / 10.0, 0, 60) * 10,
            grace: stop(spec.number("grace", 0.0) / 30.0, 0, 10) * 30,
        }
    }

    fn timeline_of(preempt: bool, write: u32, sig: u32, grace: u32) -> Timeline {
        let (notice, notice_name, terms, kill) = if preempt {
            let g = f64::from(grace);
            (0.0, "TERM", vec![0.0, g], g + KILL_WAIT)
        } else if sig > 0 {
            (-f64::from(sig), "USR1", vec![0.0], KILL_WAIT)
        } else {
            (0.0, "TERM", vec![0.0], KILL_WAIT)
        };
        let step_end = notice + BIG_STEP_S;
        Timeline {
            notice,
            notice_name,
            terms,
            kill,
            step_end,
            done: step_end + f64::from(write),
        }
    }

    fn timeline(&self) -> Timeline {
        Self::timeline_of(self.preempt, self.write, self.sig, self.grace)
    }

    /// The smallest --signal time, in steps of 10 s, that saves a write.
    fn latest_for(write: u32) -> u32 {
        (0..=60)
            .map(|s| s * 10)
            .find(|&s| Self::timeline_of(false, write, s, 0).saved())
            .unwrap_or(600)
    }

    fn latest(&self) -> bool {
        !self.preempt && self.timeline().saved() && self.sig == Self::latest_for(self.write)
    }
}

impl Figure for Signal {
    fn size(&self) -> (u32, u32) {
        (400, 240)
    }

    fn draw(&self) -> String {
        let tl = self.timeline();
        let mut svg = Svg::new();
        let lo = (tl.notice.min(0.0) - 20.0).min(-40.0);
        let hi = tl.kill.max(tl.done.min(tl.kill + 200.0)) + 30.0;
        let (x0, x1) = (16.0, 384.0);
        let tx = |t: f64| x0 + (x1 - x0) * (t - lo) / (hi - lo);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &if self.preempt {
                format!("pre-empted, GraceTime {} s, KillWait 30 s", self.grace)
            } else if self.sig > 0 {
                format!("time limit, --signal=USR1@{}, KillWait 30 s", self.sig)
            } else {
                "time limit, no --signal, KillWait 30 s".to_owned()
            },
        );
        svg.text((8.0, 36.0), "lf-tiny lf-muted", "Slurm sends");
        let mut marks: Vec<(f64, String)> = Vec::new();
        if tl.notice_name == "USR1" {
            marks.push((tl.notice, "USR1".to_owned()));
        }
        for t in &tl.terms {
            marks.push((*t, "TERM".to_owned()));
        }
        marks.push((tl.kill, "KILL".to_owned()));
        for (i, (t, name)) in marks.iter().enumerate() {
            let x = tx(*t);
            let y = 52.0 + 14.0 * (i % 2) as f64;
            svg.arrow(
                (x, y + 4.0),
                (x, 92.0),
                if name == "KILL" {
                    "lf-bad-line"
                } else {
                    "lf-line"
                },
            );
            svg.text((x, y), "lf-mid lf-tiny", name);
        }
        // The job's row.
        svg.text((8.0, 112.0), "lf-tiny lf-muted", "the job");
        let jy = 118.0;
        svg.rect(
            (
                tx(tl.notice),
                jy,
                (tx(tl.step_end) - tx(tl.notice)).max(2.0),
                24.0,
            ),
            2.0,
            "lf-c2",
        );
        let end = tl.done.min(tl.kill);
        let saved = tl.saved();
        svg.rect(
            (
                tx(tl.step_end),
                jy,
                (tx(end) - tx(tl.step_end)).max(2.0),
                24.0,
            ),
            2.0,
            if saved { "lf-fill-good" } else { "lf-fill-bad" },
        );
        let label = format!("write {} s", self.write);
        let mid = (tx(tl.step_end) + tx(end)) / 2.0;
        if tx(end) - tx(tl.step_end) > 70.0 {
            svg.text((mid, jy + 16.0), "lf-mid lf-small", &label);
        } else {
            svg.text((tx(end) + 4.0, jy + 16.0), "lf-small", &label);
        }
        svg.text(
            (tx(tl.notice), jy + 38.0),
            "lf-tiny lf-muted",
            "step ends, then write",
        );
        // The axis.
        let ay = 186.0;
        svg.line((x0, ay), (x1, ay), "lf-rule");
        svg.line((tx(0.0), ay - 4.0), (tx(0.0), ay + 4.0), "lf-line");
        svg.text(
            (tx(0.0), ay + 16.0),
            "lf-mid lf-tiny",
            if self.preempt {
                "pre-empted"
            } else {
                "end time"
            },
        );
        svg.text(
            (x0, ay + 16.0),
            "lf-tiny lf-muted",
            &format!("{} s", tidy(lo, 0)),
        );
        svg.text(
            (x1, ay + 16.0),
            "lf-end lf-tiny lf-muted",
            &format!("+{} s", tidy(hi, 0)),
        );
        let verdict = if saved {
            format!("saved {} s before SIGKILL", tidy(tl.kill - tl.done, 0))
        } else {
            format!(
                "killed with {} s of the write left: nothing new saved",
                tidy(tl.done - tl.kill, 0)
            )
        };
        svg.text(
            (8.0, 228.0),
            if saved {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("mode", "The end", &EVENTS, usize::from(self.preempt)),
            slider(
                "write",
                "Checkpoint write",
                (10.0, 300.0, 5.0),
                f64::from(self.write),
                format!("{} s", self.write),
            ),
            slider(
                "sig",
                "--signal time",
                (0.0, 600.0, 10.0),
                f64::from(self.sig),
                if self.sig == 0 {
                    "not set".to_owned()
                } else {
                    format!("{} s", self.sig)
                },
            ),
            slider(
                "grace",
                "GraceTime",
                (0.0, 300.0, 30.0),
                f64::from(self.grace),
                format!("{} s", self.grace),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.preempt = i == 1;
        }
        if let Some(v) = action.set("write") {
            self.write = stop(v / 5.0, 2, 60) * 5;
        }
        if let Some(v) = action.set("sig") {
            self.sig = stop(v / 10.0, 0, 60) * 10;
        }
        if let Some(v) = action.set("grace") {
            self.grace = stop(v / 30.0, 0, 10) * 30;
        }
    }

    fn readout(&self) -> String {
        let tl = self.timeline();
        let when = if tl.notice < 0.0 {
            format!("{} s before the end", tidy(-tl.notice, 0))
        } else if self.preempt {
            "at the pre-emption".to_owned()
        } else {
            "at the end".to_owned()
        };
        format!(
            "{}: the handler hears {} {when}, finishes its step {} s later and writes for {} s; SIGKILL comes {} s after {}, so {}.",
            if self.preempt {
                "Pre-empted"
            } else {
                "At the time limit"
            },
            tl.notice_name,
            tidy(BIG_STEP_S, 0),
            self.write,
            tidy(tl.kill, 0),
            if self.preempt {
                "the pre-emption"
            } else {
                "the end"
            },
            if tl.saved() {
                format!(
                    "the checkpoint is saved {} s before it",
                    tidy(tl.kill - tl.done, 0)
                )
            } else {
                format!(
                    "the write is cut off {} s short",
                    tidy(tl.done - tl.kill, 0)
                )
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "mode" => value == if self.preempt { "preempt" } else { "limit" },
            "write" => is(value, f64::from(self.write)),
            "saved" => flag(value, self.timeline().saved()),
            "latest" => flag(value, self.latest()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: f64 = 1024.0 * 1024.0;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = checkpoints();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 24);
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. } | Step::Do { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert!((number(".mtbf").unwrap() - 3.093_078).abs() < 1e-5);
        assert_eq!(number(".bytes"), Some(45.0));
        assert!((number(".young").unwrap() - 93.75).abs() < 1e-9);
        assert_eq!(number(".handler"), Some(206.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(all.contains("Next: Mixed precision and gradient accumulation."));
        assert!(!all.contains('—'), "an em dash");
        assert!(
            all.contains("1 494 220 800") || all.contains("1\u{202f}494\u{202f}220\u{202f}800")
        );
    }

    #[test]
    fn the_numbers_in_the_text() {
        assert!((llama_mtbf_h() - 1296.0 / 419.0).abs() < 1e-12);
        assert_eq!(node_mtbf_h(), 6250.0);
        assert_eq!(desk_ckpt_bytes(), 1_494_220_800.0);
        assert!((desk_ckpt_bytes() / MIB - 1425.0).abs() < 1e-9);
        assert_eq!(big_ckpt_bytes(), 90e9);
        let m = node_mtbf_h() / 64.0 * HOUR;
        assert_eq!(m, 351_562.5);
        assert_eq!(young(45.0, m), 5625.0);
        // The chance of 48 h without a failure on 64 nodes.
        let p = (-WORK_H / (node_mtbf_h() / 64.0)).exp();
        assert_eq!(pct(p), "61.2%");
        // Llama 3, turned round: one GPU, about 5.6 years.
        let per = llama_mtbf_h() * LLAMA_GPUS;
        assert_eq!(per.round(), 49_489.0);
        assert_eq!(tidy(per / (24.0 * 365.0), 1), "5.6");
        // The simulation's job with Llama's M: Young and the exact optimum.
        let mm = 54.0 * 24.0 * HOUR / 419.0;
        assert_eq!(young(60.0, mm).round(), 1156.0);
        assert_eq!(sci(0.0123), "1.2 × 10⁻²");
    }

    #[test]
    fn a_full_checkpoint_resumes_bit_for_bit() {
        let mut f = Resume::new(&fig("save-resume"));
        let o = f.outcome();
        assert_eq!(o.from, 8);
        assert_eq!(o.differ(), 3, "without the generator the weights differ");
        assert_eq!(o.twice(), 0);
        assert!(!f.reached("crash=10&exact=1"));
        f.act(&hit("item:generator"));
        assert!(f.reached("crash=10&exact=1"));
        assert!(f.draw().contains("bit for bit"));
        // At every crash, the full checkpoint is exact.
        for c in 5..18 {
            f.act(&set("crash", f64::from(c)));
            assert_eq!(f.outcome().differ(), 0, "crash {c}");
        }
        // Each item left out alone changes the weights.
        for item in ITEMS.map(|i| i.0) {
            let mut g = Resume::new(&fig("save-resume").set("omit", item).set("crash", 10));
            assert!(g.outcome().differ() > 0, "{item}");
            g.act(&hit(&format!("item:{item}")));
            assert_eq!(g.outcome().differ(), 0, "{item}");
        }
    }

    #[test]
    fn leaving_out_the_position_trains_on_tickets_twice() {
        let f = Resume::new(&fig("save-resume").set("omit", "position"));
        let o = f.outcome();
        // The first 8 steps' 32 tickets: every ticket once in steps 1 to 6,
        // and 8 of them again in steps 7 and 8.
        assert_eq!(o.twice(), RN);
        assert_eq!(o.res_loss.len(), 8 + R_T + 1);
        assert!(f.reached("twice=1"));
        assert!(
            f.readout()
                .contains("24 tickets were trained on more than 3 times")
        );
        let g = Resume::new(&fig("save-resume").set("omit", "position").set("crash", 5));
        assert_eq!(g.outcome().twice(), 16);
        assert!(g.draw().contains("lf-fill-bad"));
    }

    #[test]
    fn the_atomic_write() {
        let mut f = Atomic::new(&fig("save-atomic"));
        assert!(f.usable());
        assert!(!f.reached("usable=0"));
        // Through a temporary file with fsync, nothing breaks it.
        for power in [false, true] {
            for c in 0..=9 {
                let g = Atomic {
                    method: 1,
                    crash: c,
                    power,
                };
                assert!(g.usable(), "rename, crash {c}, power {power}");
            }
        }
        // In place, a crash in the middle of the writes leaves nothing.
        f.act(&Action::Pick("method".to_owned(), 0));
        assert!(!f.usable());
        assert!(f.reached("usable=0"));
        assert!(f.verdict().contains("2 of 4 parts"));
        // In place, killed after the close: the new one, whole.
        f.act(&set("crash", 9.0));
        assert!(f.usable());
        assert!(f.verdict().contains("new"));
        // Rename without fsync and a power cut after the rename.
        let g = Atomic {
            method: 2,
            crash: 9,
            power: true,
        };
        assert!(!g.usable());
        assert!(g.verdict().contains("empty"));
        let h = Atomic {
            method: 2,
            crash: 9,
            power: false,
        };
        assert!(h.usable());
        // Before the rename, the old one stays.
        let k = Atomic {
            method: 2,
            crash: 5,
            power: true,
        };
        assert_eq!(
            k.verdict(),
            "ckpt.pt holds the old checkpoint, whole: usable"
        );
        assert!(f.draw().contains("ckpt.tmp"));
    }

    #[test]
    fn the_interval_and_young() {
        let mut f = Interval::new(&fig("save-interval"));
        assert_eq!(f.tau(), 1920.0);
        assert!(!f.near());
        let best = f.best();
        // Young is within 5% of the exact optimum here.
        let yg = young(45.0, f.m());
        assert!((yg - best).abs() / best < 0.05, "{yg} {best}");
        // Every stop is within 10% of some optimum: reach it.
        f.act(&set("k", 26.0));
        assert!(
            f.reached("nodes=64&write=45&near=1"),
            "{} {}",
            f.tau(),
            best
        );
        // Nearby stops: 25 is just outside, 27 too.
        f.act(&set("k", 25.0));
        assert!(!f.near());
        f.act(&set("k", 27.0));
        assert!(!f.near());
        // The simulation agrees with the expectation within a point.
        for (k, nodes, w) in [(20, 64, 3), (26, 64, 3), (12, 128, 6), (30, 8, 0)] {
            let g = Interval {
                k,
                nodes,
                write: w,
                on: true,
            };
            let (e, s) = (g.waste_at(g.tau()), g.simulated());
            assert!((e - s).abs() < 0.01, "{k} {nodes} {w}: {e} {s}");
        }
        // The waste at the start: 2.6%.
        assert_eq!(pct(f.waste_at(1920.0)), "2.6%");
        assert!(f.draw().contains("Young"));
        f.act(&Action::Press("on".to_owned()));
        assert!(f.readout().contains("61.2%"));
        assert!(f.reached("through=1"));
        f.act(&set("nodes", 91.0));
        assert!(!f.reached("through=1"));
        f.act(&set("nodes", 90.0));
        assert!(f.reached("through=1"));
    }

    #[test]
    fn the_signal_timeline() {
        let mut f = Signal::new(&fig("save-signal"));
        assert!(!f.timeline().saved());
        assert!(!f.reached(&format!("mode=limit&write={GOAL_WRITE}&latest=1")));
        assert_eq!(Signal::latest_for(GOAL_WRITE), 160);
        f.act(&set("write", f64::from(GOAL_WRITE)));
        f.act(&set("sig", 160.0));
        assert!(f.reached(&format!("mode=limit&write={GOAL_WRITE}&latest=1")));
        f.act(&set("sig", 150.0));
        assert!(!f.timeline().saved());
        f.act(&set("sig", 300.0));
        assert!(f.timeline().saved() && !f.latest());
        // Pre-empted with no grace: 30 s, not enough for 180 s.
        f.act(&Action::Pick("mode".to_owned(), 1));
        assert!(!f.timeline().saved());
        f.act(&set("grace", 180.0));
        assert!(f.timeline().saved());
        assert!(f.reached("mode=preempt&saved=1"));
        assert!(f.readout().contains("Pre-empted"));
        // The handler question: 180 + 30 − 4.
        let t = Signal::timeline_of(false, 206, 180, 0);
        assert!(t.saved());
        assert!(!Signal::timeline_of(false, 207, 180, 0).saved());
        assert!(f.draw().contains("KILL"));
    }
}
