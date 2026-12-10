//! Lesson 6: autoscaling and cold starts.
//!
//! Its figures: the HorizontalPodAutoscaler's formula with its tolerance
//! band, for replicas, a metric, a target and a tolerance the reader sets;
//! ninety minutes of the help desk's morning, autoscaled a second at a time
//! by the HPA's algorithm, with a stabilisation window, a cold start and a
//! target the reader sets; the stages of one cold start, with sizes and
//! rates the reader changes; and a whole day, autoscaled with a floor kept
//! by a schedule, against a fixed fleet sized for the peak.
//!
//! Sources, all read on 9 and 10 December 2026: Kubernetes v1.37.4,
//! `pkg/controller/podautoscaler/replica_calculator.go` (the formula, the
//! tolerance, starting and missing pods), `horizontal.go` (the
//! stabilisation window and the scaling policies),
//! `config/v1alpha1/defaults.go` (the defaults) and `pkg/features/kube_features.go`
//! (HPAConfigurableTolerance, HPAScaleToZero); the Kubernetes pages
//! "Horizontal Pod Autoscaling" and "ReplicaSet" (the version 1.37 site);
//! KEDA 2.21, the pages "ScaledObject specification", "Scaling Deployments,
//! StatefulSets & Custom Resources", and the Prometheus and Cron scalers;
//! Knative Serving 1.24 (the docs' release-1.24 branch), the pages
//! "Configuring scale to zero", "Additional autoscaling configuration for
//! Knative Pod Autoscaler" and "Knative Serving Architecture"; vLLM v0.34.0,
//! `vllm/v1/metrics/loggers.py` (metric names), `vllm/config/load.py`
//! (`load_format`), `vllm/config/model.py` (`enforce_eager`,
//! `enable_sleep_mode`); safetensors v0.8.0, its README; NVIDIA's NVML API
//! reference, `nvmlUtilization_t` (updated 11 November 2026). Every rate,
//! size and time of the help desk is the example's choice; every number
//! of a run is the simulation's, from its seed.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![autoscaling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "auto-formula" => Box::new(Formula::new(spec)),
        "auto-loop" => Box::new(Loop::new(spec)),
        "auto-cold" => Box::new(Cold::new(spec)),
        "auto-cost" => Box::new(Cost::new(spec)),
        _ => return None,
    })
}

/// The part of the simulation the lesson prints: the HPA's arithmetic.
const PROGRAM: &str = r#"/// The replicas the HPA computes for a per-pod metric, as
/// `calcPlainMetricReplicas` in Kubernetes v1.37: `avg` is the mean over the
/// ready replicas, `starting` replicas have no metric yet.
pub fn hpa_desired(
    current: u32,
    ready: u32,
    starting: u32,
    avg: f64,
    target: f64,
    tol: f64,
) -> u32 {
    let within = |r: f64| (1.0 - tol) <= r && r <= 1.0 + tol;
    let ratio = avg / target;
    if starting > 0 && ratio > 1.0 {
        // On a scale-up the starting replicas count as using nothing.
        let all = f64::from(ready + starting);
        let fresh = avg * f64::from(ready) / (target * all);
        if within(fresh) || fresh < 1.0 {
            return current;
        }
        let n = (fresh * all).ceil() as u32;
        return n.max(current);
    }
    if within(ratio) {
        return current;
    }
    (ratio * f64::from(ready)).ceil() as u32
}"#;

/// The stabilisation and the policies, as the simulation applies them every
/// 15 s.
const PROGRAM_STEP: &str = r#"            let desired = hpa_desired(current, ready, starting, avg, setup.target, TOLERANCE);
            // The scale-down stabilisation window: the highest recommendation
            // within it (the scale-up window is 0, the default).
            recs.retain(|(at, _)| at + setup.window > t);
            let down = recs.iter().map(|(_, r)| *r).fold(desired, u32::max);
            recs.push((t, desired));
            let mut rec = current.max(desired).min(down);
            // Default scale-up policies: double, or add 4, each 15 s.
            rec = rec.min((current * 2).max(current + 4));
            next = rec.clamp(floor, MAX_REPLICAS);"#;

/// What `auto.rs` printed: this file's simulation, built with rustc 1.99.1
/// `-O` and run on the server.
const RUN: &str = "seed 1; target 4.5 in flight a replica; 90 minutes from 08:00
load    window  cold  arrived  unmet  unmet%   rep-min     turns
steady       0    30     6277    119   1.90%       348        74
steady       0   150     6277    188   3.00%       344        58
steady       0   300     6277    354   5.64%       347        56
steady     300    30     6277     59   0.94%       394         4
steady     300   150     6277    185   2.95%       393         4
steady     300   300     6277    351   5.59%       408         4
spike        0    30     6094    158   2.59%       336        54
spike        0   150     6094    886  14.54%       383        34
spike        0   300     6094   2143  35.17%       479        28
spike      300    30     6094     60   0.98%       434         7
spike      300   150     6094    439   7.20%       501         7
spike      300   300     6094    925  15.18%       524         5
ramp         0    30     7987     83   1.04%       412        45
ramp         0   150     7987    162   2.03%       432        39
ramp         0   300     7987    450   5.63%       447        27
ramp       300    30     7987      1   0.01%       428         0
ramp       300   150     7987     42   0.53%       447         2
ramp       300   300     7987    161   2.02%       468         2

the day: cold start 300 s          GPU-hours   unmet%
fixed fleet of 6                       144.0    0.00%
autoscaled, no floor, keep one          72.0    0.93%
autoscaled, floor 4, keep one           71.6    0.01%
autoscaled, floor 4, scale to zero      68.2    0.08%";

/// The help desk's model: Mistral-7B-Instruct-v0.3's parameters, as the
/// quantisation lesson computed them from its config.json.
const PARAMS: f64 = 7_248_023_552.0;
/// The headroom question: requests a second, their growth a second each
/// second, and the seconds from the rise to a new replica serving.
const HEAD_RATE: f64 = 1.5;
const HEAD_GROWTH: f64 = 0.002;
const HEAD_DELAY: f64 = 180.0;
/// The formula question: replicas, metric and target.
const Q_REPLICAS: u32 = 4;
const Q_METRIC: f64 = 7.2;
const Q_TARGET: f64 = 5.0;

// --- core start
/// SplitMix64: the same numbers from the same seed, on every machine.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A Poisson draw with mean `mean` (Knuth's method; the mean is small).
    pub fn poisson(&mut self, mean: f64) -> u32 {
        let limit = (-mean).exp();
        let mut k = 0;
        let mut p = 1.0;
        loop {
            p *= self.next();
            if p <= limit {
                return k;
            }
            k += 1;
        }
    }
}

/// Answers one replica generates at once.
pub const SLOTS: u32 = 6;
/// Seconds one answer takes.
pub const SERVICE: usize = 12;
/// Requests the queue holds for each ready replica (at least one replica's
/// worth, also at zero, where the activator holds them).
pub const QUEUE_EACH: u32 = 12;
/// A request that waits longer than this, in seconds, is late.
pub const WAIT_OK: u32 = 5;
/// Seconds over which the metric is averaged before the autoscaler reads it.
pub const METRIC_WINDOW: usize = 30;
/// The HPA's sync period and its default tolerance (Kubernetes v1.37).
pub const SYNC: u32 = 15;
pub const TOLERANCE: f64 = 0.1;
/// KEDA's default cooldownPeriod: idle seconds before scaling to zero.
pub const COOLDOWN: u32 = 300;
/// KEDA's default pollingInterval: how often it checks a trigger at zero.
pub const ACTIVATE: u32 = 30;
/// The most replicas the autoscaler may ask for.
pub const MAX_REPLICAS: u32 = 20;

/// The shape of the load: requests a second at second `t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 08:00 to 09:30: 0.3 a second, rising to 2 between 08:10 and 08:40.
    Ramp,
    /// 1 a second, 2 a second from 08:30 to 08:45.
    Spike,
    /// A steady 1.2 a second.
    Steady,
    /// A whole office day, from midnight.
    Day,
}

impl Shape {
    pub fn seconds(self) -> u32 {
        match self {
            Self::Day => 86_400,
            _ => 5_400,
        }
    }

    pub fn rate(self, t: u32) -> f64 {
        let m = f64::from(t) / 60.0;
        match self {
            Self::Ramp => {
                if m < 10.0 {
                    0.3
                } else if m < 40.0 {
                    0.3 + 1.7 * (m - 10.0) / 30.0
                } else {
                    2.0
                }
            }
            Self::Spike => {
                if (30.0..45.0).contains(&m) {
                    2.0
                } else {
                    1.0
                }
            }
            Self::Steady => 1.2,
            Self::Day => day_rate(m / 60.0),
        }
    }
}

/// The help desk's day: requests a second at hour `h` (0 to 24).
pub fn day_rate(h: f64) -> f64 {
    let lerp = |a: f64, b: f64, h0: f64, h1: f64| a + (b - a) * (h - h0) / (h1 - h0);
    if h < 7.0 {
        0.002
    } else if h < 8.5 {
        lerp(0.002, 0.3, 7.0, 8.5)
    } else if h < 8.55 {
        lerp(0.3, 1.8, 8.5, 8.55)
    } else if h < 10.0 {
        lerp(1.8, 2.0, 8.55, 10.0)
    } else if h < 12.0 {
        2.0
    } else if h < 13.0 {
        1.2
    } else if h < 16.0 {
        1.8
    } else if h < 18.0 {
        lerp(1.8, 0.2, 16.0, 18.0)
    } else if h < 23.0 {
        lerp(0.2, 0.002, 18.0, 23.0)
    } else {
        0.002
    }
}

/// How an autoscaled run is set up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub shape: Shape,
    /// Target requests in flight (running and waiting) a ready replica.
    pub target: f64,
    /// The scale-down stabilisation window, s.
    pub window: u32,
    /// Seconds from "one more replica" to serving.
    pub cold: u32,
    /// Fewest replicas; 0 scales to zero after `COOLDOWN` idle seconds.
    pub min: u32,
    /// Replicas kept from 08:00 to 17:00 by a schedule (the day only).
    pub office: u32,
    /// A fixed fleet of `min` replicas: no autoscaling.
    pub fixed: bool,
    pub seed: u64,
}

/// What a run did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub arrived: u64,
    /// Refused because the queue was full.
    pub refused: u64,
    /// Served after waiting longer than `WAIT_OK`.
    pub late: u64,
    /// Replica-seconds paid for: every replica asked for, starting or ready.
    pub paid: u64,
    /// Times the replicas asked for turned from rising to falling or back.
    pub flaps: u32,
    /// At each sync: the replicas asked for and those ready.
    pub wanted: Vec<u32>,
    pub ready: Vec<u32>,
    /// At each sync: the requests refused or late since the last one.
    pub unmet_at: Vec<u32>,
    pub peak: u32,
}

impl Run {
    pub fn unmet(&self) -> u64 {
        self.refused + self.late
    }

    pub fn share(&self) -> f64 {
        self.unmet() as f64 / self.arrived.max(1) as f64
    }

    pub fn replica_minutes(&self) -> f64 {
        self.paid as f64 / 60.0
    }

    pub fn gpu_hours(&self) -> f64 {
        self.paid as f64 / 3600.0
    }
}

/// The replicas the HPA computes for a per-pod metric, as
/// `calcPlainMetricReplicas` in Kubernetes v1.37: `avg` is the mean over the
/// ready replicas, `starting` replicas have no metric yet.
pub fn hpa_desired(
    current: u32,
    ready: u32,
    starting: u32,
    avg: f64,
    target: f64,
    tol: f64,
) -> u32 {
    let within = |r: f64| (1.0 - tol) <= r && r <= 1.0 + tol;
    let ratio = avg / target;
    if starting > 0 && ratio > 1.0 {
        // On a scale-up the starting replicas count as using nothing.
        let all = f64::from(ready + starting);
        let fresh = avg * f64::from(ready) / (target * all);
        if within(fresh) || fresh < 1.0 {
            return current;
        }
        let n = (fresh * all).ceil() as u32;
        return n.max(current);
    }
    if within(ratio) {
        return current;
    }
    (ratio * f64::from(ready)).ceil() as u32
}

/// One autoscaled run, a second at a time.
#[allow(clippy::too_many_lines)]
pub fn simulate(setup: &Setup) -> Run {
    let mut rng = Rng(setup.seed);
    let mut run = Run::default();
    // Each replica asked for: the second it is ready. A run starts with
    // what its first load needs at the target.
    let first = (setup.shape.rate(0) * SERVICE as f64 / setup.target).ceil() as u32;
    let start = if setup.fixed {
        setup.min
    } else {
        first.max(setup.min).max(1)
    };
    let mut pods: Vec<u32> = vec![0; start as usize];
    let mut finishing = [0u32; SERVICE];
    let mut running: u32 = 0;
    let mut waiting: std::collections::VecDeque<(u32, u32)> = std::collections::VecDeque::new();
    let mut queued: u32 = 0;
    let mut samples = [f64::NAN; METRIC_WINDOW];
    let mut recs: Vec<(u32, u32)> = Vec::new();
    let mut idle: u32 = 0;
    let mut last_dir: i32 = 0;
    let mut unmet_since: u32 = 0;
    for t in 0..setup.shape.seconds() {
        let ready = pods.iter().filter(|r| **r <= t).count() as u32;
        // Answers that finish now.
        let slot = t as usize % SERVICE;
        running -= finishing[slot];
        finishing[slot] = 0;
        // Arrivals, into the queue while it has room.
        let n = rng.poisson(setup.shape.rate(t));
        run.arrived += u64::from(n);
        let room = (ready.max(1) * QUEUE_EACH).saturating_sub(queued);
        let take = n.min(room);
        run.refused += u64::from(n - take);
        unmet_since += n - take;
        if take > 0 {
            waiting.push_back((t, take));
            queued += take;
        }
        // Free slots take the oldest waiting requests.
        let mut free = (ready * SLOTS).saturating_sub(running);
        while free > 0 {
            let Some(front) = waiting.front_mut() else {
                break;
            };
            let k = front.1.min(free);
            if t - front.0 > WAIT_OK {
                run.late += u64::from(k);
                unmet_since += k;
            }
            front.1 -= k;
            if front.1 == 0 {
                waiting.pop_front();
            }
            free -= k;
            queued -= k;
            running += k;
            finishing[slot] += k;
        }
        // The metric: requests in flight for each ready replica.
        let inflight = running + queued;
        samples[t as usize % METRIC_WINDOW] = if ready > 0 {
            f64::from(inflight) / f64::from(ready)
        } else {
            f64::NAN
        };
        idle = if inflight == 0 { idle + 1 } else { 0 };
        run.paid += pods.len() as u64;
        if t % SYNC != 0 {
            continue;
        }
        let current = pods.len() as u32;
        if setup.fixed {
            run.wanted.push(current);
            run.ready.push(ready);
            run.unmet_at.push(unmet_since);
            unmet_since = 0;
            run.peak = run.peak.max(current);
            continue;
        }
        let office = setup.shape == Shape::Day && (8 * 3600..17 * 3600).contains(&t);
        let least = if office {
            setup.min.max(setup.office)
        } else {
            setup.min
        };
        let floor = least.max(1);
        let starting = current - ready;
        let seen: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite()).collect();
        let mut next = current.max(least);
        if current == 0 {
            // Scaled to zero: one replica as soon as anything waits, or the
            // schedule's floor.
            if queued > 0 && t % ACTIVATE == 0 {
                next = 1;
            }
            next = next.max(least);
        } else if least == 0 && idle >= COOLDOWN {
            next = 0;
        } else if ready > 0 && !seen.is_empty() {
            let avg = seen.iter().sum::<f64>() / seen.len() as f64;
            let desired = hpa_desired(current, ready, starting, avg, setup.target, TOLERANCE);
            // The scale-down stabilisation window: the highest recommendation
            // within it (the scale-up window is 0, the default).
            recs.retain(|(at, _)| at + setup.window > t);
            let down = recs.iter().map(|(_, r)| *r).fold(desired, u32::max);
            recs.push((t, desired));
            let mut rec = current.max(desired).min(down);
            // Default scale-up policies: double, or add 4, each 15 s.
            rec = rec.min((current * 2).max(current + 4));
            next = rec.clamp(floor, MAX_REPLICAS);
        }
        if next > current {
            pods.extend(std::iter::repeat_n(
                t + setup.cold,
                (next - current) as usize,
            ));
        } else if next < current {
            // Starting replicas go first, the newest of them first.
            pods.sort_unstable();
            pods.truncate(next as usize);
        }
        let dir = (i64::from(next) - i64::from(current)).signum() as i32;
        if dir != 0 {
            if last_dir != 0 && dir != last_dir {
                run.flaps += 1;
            }
            last_dir = dir;
        }
        run.peak = run.peak.max(next);
        run.wanted.push(next);
        run.ready
            .push(pods.iter().filter(|r| **r <= t).count() as u32);
        run.unmet_at.push(unmet_since);
        unmet_since = 0;
    }
    run
}

/// One line of the printed table.
/// (Called by the program that printed `RUN`, and by the tests.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn row(label: &str, window: u32, cold: u32, r: &Run) -> String {
    format!(
        "{label:<7} {window:>6} {cold:>5} {:>8} {:>6} {:>6.2}% {:>9.0} {:>9}",
        r.arrived,
        r.unmet(),
        100.0 * r.share(),
        r.replica_minutes(),
        r.flaps
    )
}

/// One line of the day's table.
/// (Called by the program that printed `RUN`, and by the tests.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn day_row(label: &str, r: &Run) -> String {
    format!(
        "{label:<34} {:>9.1} {:>7.2}%",
        r.gpu_hours(),
        100.0 * r.share()
    )
}
// --- core end

/// A morning run at the help desk's defaults, with seed 1.
fn morning(shape: Shape, target: f64, window: u32, cold: u32) -> Setup {
    Setup {
        shape,
        target,
        window,
        cold,
        min: 1,
        office: 0,
        fixed: false,
        seed: 1,
    }
}

/// A day's run, with seed 1.
fn day(target: f64, cold: u32, min: u32, office: u32) -> Setup {
    Setup {
        shape: Shape::Day,
        target,
        window: 300,
        cold,
        min,
        office,
        fixed: false,
        seed: 1,
    }
}

/// The fixed fleet a target gives at the day's peak of 2 a second.
fn fleet_for_peak(target: f64) -> u32 {
    (2.0 * SERVICE as f64 / target).ceil() as u32
}

/// A fixed fleet for the day.
fn fixed_day(replicas: u32) -> Setup {
    Setup {
        shape: Shape::Day,
        target: 4.5,
        window: 300,
        cold: 300,
        min: replicas,
        office: 0,
        fixed: true,
        seed: 1,
    }
}

/// The weights' bytes at `bits` a parameter.
fn weight_bytes(bits: f64) -> f64 {
    PARAMS * bits / 8.0
}

#[allow(clippy::too_many_lines)]
fn autoscaling() -> Lesson {
    let peak_need = 2.0 / (0.5 * 0.75);
    let q_ratio = Q_METRIC / Q_TARGET;
    let q_answer = hpa_desired(Q_REPLICAS, Q_REPLICAS, 0, Q_METRIC, Q_TARGET, TOLERANCE);
    let load_s = weight_bytes(16.0) * 8.0 / 1e9;
    let head = HEAD_RATE / (HEAD_RATE + HEAD_GROWTH * HEAD_DELAY);
    let steady0 = simulate(&morning(Shape::Steady, 4.5, 0, 150));
    let steady300 = simulate(&morning(Shape::Steady, 4.5, 300, 150));
    let spike30 = simulate(&morning(Shape::Spike, 4.5, 300, 30));
    let spike300 = simulate(&morning(Shape::Spike, 4.5, 300, 300));
    let ramp_start = simulate(&morning(Shape::Ramp, 4.5, 300, 150));
    let ramp_good = simulate(&morning(Shape::Ramp, 4.0, 300, 150));
    let ramp_rich = simulate(&morning(Shape::Ramp, 3.0, 300, 150));
    let ramp_short = simulate(&morning(Shape::Ramp, 4.0, 120, 150));
    let day_plain = simulate(&day(4.5, 300, 1, 0));
    let day_floor = simulate(&day(4.5, 300, 1, 4));
    let day_three = simulate(&day(4.5, 300, 1, 3));
    let day_zero = simulate(&day(4.5, 300, 0, 4));
    let fleet = fleet_for_peak(4.5);
    let fixed = simulate(&fixed_day(fleet));
    let cold_start = Cold::new(&fig("auto-cold"));
    Lesson::new("serving", "autoscaling", "Autoscaling and cold starts", 25)
    .summary("Size a fleet from the load and a target, compute what Kubernetes' HorizontalPodAutoscaler will do with its formula, tolerance, stabilisation window and policies, choose a metric a GPU model server should scale on, add up a cold start from its stages and set the headroom that covers it, stop an autoscaler from oscillating, and weigh scale to zero, warm floors and a fixed fleet in GPU-hours.")
    .text(&format!(
        r#"
*Queues, admission and backpressure* ended with a full queue that sheds what it cannot serve in time, so that the requests it keeps still meet their deadline. Shedding buys time while capacity is on its way. This lesson is about that capacity: how many replicas of the model to run, when to add one, and why the one you add arrives late.

The help desk's load follows the office day: about 2 questions a second at the busiest hour, a handful an hour at night. The example's replica (its choices, not a measurement) is one GPU running the model with 6 answers in progress at once, each taking about 12 s, so it finishes **μ = 6 ÷ 12 = 0.5** answers a second. The size of a fleet for a load λ at a **target utilisation** u is

```
replicas = ⌈λ ÷ (μ × u)⌉
```

At the peak, with u = 0.75: 2 ÷ (0.5 × 0.75) = {} → 6 replicas. At night one replica is 0.4% busy and the other five would be idle. *Latency, throughput and the percentiles that matter* showed why u stays well below 1: the wait grows as ρ ÷ (1 − ρ). The gap between u and 1 is the **headroom**, and this lesson will find a second reason for it.

An **autoscaler** is a control loop: measure a metric, compare it with a target, act (ask for more or fewer replicas), wait, and measure again. Three things make it hard. The metric is averaged over a past window, so it is stale. The replica it asks for serves minutes later. And the load is noisy, so a loop that reacts to every wiggle chases its own tail.
"#,
        tidy(peak_need, 2),
    ))
    .text(
        r#"
**Kubernetes' Horizontal Pod Autoscaler (HPA)** is the worked case; everything here is from Kubernetes v1.37 (the source at tag v1.37.4 and the version-1.37 documentation). Its loop runs every **15 s**, "set by the `--horizontal-pod-autoscaler-sync-period` parameter to the `kube-controller-manager`". At each run, for each metric:

```
desiredReplicas = ⌈currentReplicas × currentMetricValue ÷ desiredMetricValue⌉
```

where the current value is the mean over the pods. "The control plane skips any scaling action if the ratio is sufficiently close to 1.0 (within a configurable tolerance, 0.1 by default)." In the source (`replica_calculator.go`) the test is `(1.0-t.scaleDown) <= usageRatio && usageRatio <= (1.0+t.scaleUp)`: both ends count as inside, so a ratio of exactly 1.1 changes nothing. The default of 0.1 is the controller's flag `--horizontal-pod-autoscaler-tolerance`; each HPA may set its own `tolerance` for scaling up and for scaling down (feature gate `HPAConfigurableTolerance`: alpha in 1.33, beta and on by default in 1.35, GA and locked on in 1.37). Two details of the source matter below. The count the ratio multiplies is the number of pods that are running and report the metric (for CPU, also ready), not the number asked for. And with several metrics, the HPA computes a count for each and takes the largest.
"#,
    )
    .figure(
        fig("auto-formula"),
        "The HPA's formula for one metric, with no pod starting. The axis is the ratio of the current metric to the target; the shaded band is the tolerance, inside which nothing changes. The rows are the replicas now and the replicas the formula asks for; the last line is the most the default scale-up policies allow in one 15-second period.",
    )
    .goal(
        "nochange",
        "Set the target to 6 requests in flight a replica, keep the default tolerance of 0.1, and find the largest metric (in steps of 0.1) that leaves the replicas as they are.",
        fig("auto-formula"),
        "target=6&tol=10&edge=1",
        "6.6: the ratio 6.6 ÷ 6 = 1.1 is still inside, because the source's test is `usageRatio <= (1.0+t.scaleUp)`, with the equals sign. At 6.7 the ratio is 1.117 and the formula gives ⌈4 × 1.117⌉ = 5.

The band is in ratio, not in replicas, so its width in replicas grows with the fleet. With 4 replicas a ratio of 1.1 would have asked for ⌈4.4⌉ = 5, one more, and the tolerance hides it; with 20 replicas the same band hides 2. The tempting reading, that the tolerance only swallows rounding, is wrong: it hides real load, up to 10% more per replica than the target, and that is headroom you thought you had.",
    )
    .hint("Within means 0.9 ≤ ratio ≤ 1.1, both ends included. What metric gives a ratio of exactly 1.1 at a target of 6?")
    .number(
        "formula",
        &format!(
            "An HPA targets {} requests in flight a replica. {} replicas are ready, none is starting, and the mean is {}. How many replicas does it ask for?",
            tidy(Q_TARGET, 0),
            Q_REPLICAS,
            tidy(Q_METRIC, 1),
        ),
        f64::from(q_answer),
        "replicas",
        &format!(
            "The ratio is {} ÷ {} = {}, outside 0.9 to 1.1, so ⌈{} × {}⌉ = ⌈{}⌉ = **{}**. The default policies would allow up to 8 in this period (double, or 4 more, whichever is larger), so nothing limits it.

Rounding up is on purpose: {} replicas at the target would carry the load exactly, and a fraction of a replica does not exist. The tempting {} (rounding down) leaves each replica over the target. Had the mean been 5.4, the ratio 1.08 would be inside the tolerance, and the answer {}, not ⌈4.32⌉ = 5.",
            tidy(Q_METRIC, 1),
            tidy(Q_TARGET, 0),
            tidy(q_ratio, 2),
            Q_REPLICAS,
            tidy(q_ratio, 2),
            tidy(f64::from(Q_REPLICAS) * q_ratio, 2),
            q_answer,
            tidy(f64::from(Q_REPLICAS) * q_ratio, 2),
            (f64::from(Q_REPLICAS) * q_ratio).floor(),
            Q_REPLICAS,
        ),
    )
    .text(
        r#"
**Pods that are starting, and the brakes.** A replica asked for is not yet serving. The source handles it in `calcPlainMetricReplicas`: a pod still `Pending` (waiting for a node, pulling its image) or without a metric yet is set aside. On a scale-up, the HPA then counts those pods as using 0 of the metric and recomputes, so pods already on their way damp the next step; if the recomputed ratio falls inside the tolerance, or below 1, it keeps the count it has. On a scale-down, pending pods are left out and missing metrics are counted as exactly the target. The `ReplicaSet` page gives the order pods are removed in: "Pending (and unschedulable) pods are scaled down first", and the newer before the older.

Two brakes act after the formula. The **stabilisation window**: "the scale recommendation is recorded. The controller considers all recommendations within a configurable window choosing the highest recommendation from within that window", 300 s for scaling down by default (`--horizontal-pod-autoscaler-downscale-stabilization`). So the HPA scales down only to the highest count it wanted in the last five minutes. The **scaling policies** limit the change in a period. The documented defaults:

```yaml
behavior:
  scaleDown:
    stabilizationWindowSeconds: 300
    policies:
    - type: Percent
      value: 100
      periodSeconds: 15
  scaleUp:
    stabilizationWindowSeconds: 0
    policies:
    - type: Percent
      value: 100
      periodSeconds: 15
    - type: Pods
      value: 4
      periodSeconds: 15
    selectPolicy: Max
```

Up: no window, and per 15 s at most double or 4 more, whichever is larger (`selectPolicy: Max`). Down: anything the window allows. `selectPolicy: Min` picks the policy that changes least, `Disabled` turns a direction off, and `periodSeconds` is at most 1 800.
"#,
    )
    .text(
        r#"
**What to scale on.** The HPA's classic metric is CPU utilisation, "a percentage of the equivalent resource request" of the pod's containers. For a model server it says little: the CPU tokenises, schedules and copies, and the work is on the GPU. GPU utilisation is not much better. NVML, which `nvidia-smi` reads, defines it as the "Percent of time over the past sample period during which one or more kernels was executing on the GPU" (`nvmlUtilization_t`): a server running one small decode step after another is at 100% with a batch of 1 and with a batch of 60, so the number cannot tell a quiet server from a full one.

Scale on what the engine knows about its own load. vLLM v0.34.0 exports (`vllm/v1/metrics/loggers.py`) the gauges `vllm:num_requests_running` ("Number of requests in model execution batches"), `vllm:num_requests_waiting` ("Number of requests waiting to be processed") and `vllm:kv_cache_usage_perc` ("KV-cache usage. 1 means 100 percent usage."), the counter `vllm:generation_tokens` (a Prometheus client counter, so scraped as `vllm:generation_tokens_total`) and the histograms `vllm:time_to_first_token_seconds` and `vllm:request_queue_time_seconds`. Requests in flight per replica, running plus waiting, is the simulation's metric below: it rises with the load before the latency does, and its target says directly how many answers a replica should carry. The waiting gauge alone, or the TTFT's p95, are honest alarms but late ones.

The HPA reads such a number through the custom or external metrics API, from an adapter, or through **KEDA**, which creates the HPA for you. A `ScaledObject` for the help desk with KEDA 2.21's Prometheus scaler (NOT RUN: there is no cluster here or on the laptops yet):

```yaml
apiVersion: keda.sh/v1alpha1
kind: ScaledObject
metadata:
  name: helpdesk-llm
spec:
  scaleTargetRef:
    name: helpdesk-llm
  minReplicaCount: 1
  maxReplicaCount: 8
  triggers:
  - type: prometheus
    metadata:
      serverAddress: http://prometheus.monitoring:9090
      query: sum(vllm:num_requests_running) + sum(vllm:num_requests_waiting)
      threshold: '4.5'
```

A trigger's `metricType` defaults to `AverageValue`, so the HPA divides the sum by the target: in the source (`GetExternalPerPodMetricReplicas`) that is ⌈sum ÷ 4.5⌉, compared against every replica asked for, ready or not, where the per-pod path above uses only the ready ones.
"#,
    )
    .choice(
        "signal",
        "The help desk's replicas show GPU utilisation between 97 and 100% all morning, while the waiting gauge climbs from 0 to 40 on two of them. What should the autoscaler have used?",
        &[
            "GPU utilisation, with a target of 80%: it was simply set too high",
            "CPU utilisation of the pods, which follows the requests the server parses",
            "Requests in flight a replica (running plus waiting), from the engine's own gauges",
            "The p99 of the end-to-end time, so that the users' experience drives scaling",
        ],
        2,
        "Requests in flight per replica rise with the load and say how full a replica is, which is what a target should express: at 6 answers at once a replica is full, and 4.5 leaves a quarter spare.

GPU utilisation is the share of time a kernel runs, so a busy decode loop shows near 100% at any batch size: with a target of 80% the autoscaler would add replicas all day, at night too. CPU utilisation of a GPU server measures the tokeniser and the scheduler, not the model. The p99 of the end-to-end time is what you promise, but it is the slowest signal of all: it needs many requests (the first lesson's samples question), it moves only after the queue has grown, and it includes answer lengths that have nothing to do with load.",
    )
    .text(&format!(
        r#"
**A simulation of the loop.** This file holds a model of the help desk, a second at a time, run here and drawn by the next figures. Requests arrive at random (a Poisson draw each second, seeded) at the rate of a load shape; a replica runs 6 answers of 12 s at once; the queue holds 12 requests per ready replica and refuses more (the last lesson's bounded queue); a request that waited more than 5 s is late. Refused and late requests together are **unmet**. The metric is requests in flight per ready replica, averaged over 30 s; every 15 s the HPA's arithmetic runs on it, as the source does it:

```rust
{PROGRAM}
```

and then the window and the default policies:

```rust
{PROGRAM_STEP}
```

A new replica is paid for from the moment it is asked for and serves after the cold start. Built with `rustc -O` (1.99.1) and run on this server, from seed 1 (target 4.5 in flight a replica; the morning shapes run 90 minutes from 08:00):

```
{RUN}
```

Read it by rows. With a window of 0 the steady load, which never changes, made the fleet turn round {} times in 90 minutes; with 300 s, {}. The run with the 15-minute spike from 1 to 2 a second left {} of its 90 minutes' requests unmet with a 30 s cold start and {} with 300 s: the same loop, the same target, and the arrival of capacity alone decided it. Even the steady load leaves more unmet as the cold start grows: in its quiet minutes the fleet shrinks from 4 replicas to 3, which are 80% busy, and when a burst comes the replica asked back arrives a cold start later.
"#,
        steady0.flaps,
        steady300.flaps,
        pct(spike30.share()),
        pct(spike300.share()),
    ))
    .figure(
        fig("auto-loop").set("shape", "steady"),
        "The simulation of this file, drawn: 90 minutes of the help desk from 08:00, 15-second syncs. The thin dashed line is the replicas the load would fill at 100%; the accent line is the replicas the HPA asks for; the dark line, those ready. Marks under the axis are unmet requests (refused by a full queue, or waiting over 5 s). The replica's size, the queue, the 30 s metric window and the tolerance of 0.1 are the model's choices, stated above.",
    )
    .goal(
        "flap",
        "On the steady load, make the fleet oscillate: 20 or more turns from rising to falling or back in the 90 minutes.",
        fig("auto-loop").set("shape", "steady"),
        "shape=steady&flap=1",
        &format!(
            "Set the stabilisation window to 0 (with a cold start of 150 s the run turns {} times). The load never changes, yet the metric does: a 30-second mean of a Poisson stream wanders by more than the tolerance. Without a window, every low reading removes a replica at once, often one still starting; the next high reading asks for it back, and it arrives a cold start later. With the default 300 s the HPA keeps the highest count of the last five minutes and the run turns {} times.

Oscillation costs twice: replicas paid for while they start and are then removed, and requests unmet in the dips. The cure is in the asymmetry of the defaults: scale up at once, scale down slowly. A loop should never act faster than the system it controls can answer; here the answer takes a cold start.",
            steady0.flaps,
            steady300.flaps,
        ),
    )
    .hint("Which control makes the HPA forget its recent recommendations?")
    .text(&format!(
        r#"
**A cold start, stage by stage.** From "one more replica" to "serving" the stages run one after another:

1. **A node.** If no GPU node is free, a cluster autoscaler asks the cloud for one, and it boots and joins: minutes, which depend on the provider and its stock; measure yours (the course "Schedulers" covers node pools and GPU device plugins).
2. **The image.** A serving image with CUDA, PyTorch and the engine is many gigabytes. The example's: 10 GB at 1 Gbit/s, 80 s; none if the node has it already.
3. **The weights.** The help desk's model, Mistral-7B-Instruct-v0.3, has {} parameters (the quantisation lesson computed them from its `config.json`), so {} GB in 16 bits. At the bandwidth of the slowest stage on their way: object storage at 1 Gbit/s, a local NVMe disk, or memory if the file is in the page cache (*Virtual memory and the page cache*). Then a copy into GPU memory: safetensors' README (v0.8.0) notes that "on GPU there is not such disk cache, so a copy is always required".
4. **Warming up.** By default vLLM v0.34.0 runs the model through `torch.compile` and CUDA graphs, which it prepares while it starts; `--enforce-eager` "disables both `torch.compile` and CUDA graphs", starting sooner and running slower. The example gives this stage 20 s.

Then the pod reports ready, and the HPA's metric counts it from its next sample. Real cold starts are seldom published with their stages; one that is: safetensors' README says that for BLOOM its loading "enabled to load the model on 8 GPUs from 10mn with regular PyTorch weights down to 45s".
"#,
        grouped(PARAMS as u128),
        tidy(weight_bytes(16.0) / 1e9, 2),
    ))
    .about(
        "loadtime",
        &format!(
            "How long do the help desk's {} GB of 16-bit weights take to read from object storage at 1 Gbit/s, in seconds?",
            tidy(weight_bytes(16.0) / 1e9, 2),
        ),
        load_s.round(),
        1.0,
        "s",
        &format!(
            "1 Gbit/s is 10⁹ bits a second, 0.125 GB/s: {} GB × 8 = {} Gbit, so **{} s**, about two minutes.

The tempting answer is {} s, treating the gigabit as a gigabyte: network rates are in bits, file sizes in bytes. The same file from a local NVMe disk at 2 GB/s takes {} s, and from the page cache less still. Bytes over the bandwidth of the slowest stage is the whole arithmetic of loading; so to load faster, find that stage and change it, or make the bytes fewer: in 4 bits a weight and a half the file is {} GB.",
            tidy(weight_bytes(16.0) / 1e9, 2),
            tidy(weight_bytes(16.0) * 8.0 / 1e9, 1),
            tidy(load_s, 0),
            tidy(weight_bytes(16.0) / 1e9, 1),
            tidy(weight_bytes(16.0) / 2e9, 2),
            tidy(weight_bytes(4.5) / 1e9, 2),
        ),
    )
    .hint("Convert 1 Gbit/s into GB a second first.")
    .figure(
        fig("auto-cold"),
        "One replica's cold start as its stages, one after another, on a scale of 400 s; the dashed line is one minute. Every size and rate is the example's choice: a new GPU node 180 s, an image of 10 GB, Mistral-7B's weights in 16 or 4.5 bits a weight, object storage at 1 or 10 Gbit/s, an NVMe disk at 2 GB/s, the page cache at 10 GB/s, the copy into the GPU at 10 GB/s, and 20 s of warm-up. Under it, the load that arrives meanwhile at 08:30, when the help desk's load is 1.5 a second and rising by 0.12 a second each minute.",
    )
    .goal(
        "cold",
        "Bring this replica's start under a minute by changing one stage.",
        fig("auto-cold"),
        "under60=1&one=1",
        &format!(
            "It starts at {} s, and the weights from object storage at 1 Gbit/s are {} s of it. Any change to that stage does it: the weights from a local NVMe disk, from the page cache, over 10 Gbit/s, or in 4.5 bits a weight. Caching the image or skipping the warm-up does not: they are not the slowest stage.

A start in a minute still lets {} requests arrive while it happens, at 08:30. Every stage you can keep warm in advance (a node already in the pool, the image on its disk, the weights on its disk or in its memory) comes off the cold start, and the stages you cannot are what the headroom must cover.",
            tidy(cold_start.total(), 0),
            tidy(cold_start.stages()[2].1, 0),
            tidy(Cold::arrivals(60.0), 0),
        ),
    )
    .hint("Find the longest bar.")
    .text(
        r#"
**Headroom must cover the cold start.** The autoscaler acts on stale information and its capacity arrives late. From the moment the load rises, the metric's window and the sync period delay the decision (up to 30 + 15 s here), and the cold start delays the capacity. Over that whole delay T the replicas you have must carry the load that comes. If the load grows by g requests a second each second, it grows by g × T before help arrives, so the fleet must be sized now for λ + g × T:

```
u ≤ λ ÷ (λ + g × T)
```

That is the second reason for headroom: not only the queue's knee, but the growth during one cold start. Meanwhile the queue fills, and once it is full it sheds (*Queues, admission and backpressure*): the shed requests are the price of a cold start, paid in unmet requests rather than in GPU-hours.
"#,
    )
    .about(
        "headroom",
        &format!(
            "Take a morning on which, at 08:30, the help desk gets {} questions a second, rising by {} a second every minute (the example's numbers, steeper than the ramp of the figures). From the rise to a new replica serving takes {} s (the metric's window, a sync, and a cold start of 135 s). What is the highest target utilisation, in percent, that still covers the growth until help arrives?",
            tidy(HEAD_RATE, 1),
            tidy(HEAD_GROWTH * 60.0, 2),
            tidy(HEAD_DELAY, 0),
        ),
        (head * 100.0 * 10.0).round() / 10.0,
        1.0,
        "%",
        &format!(
            "g = {} ÷ 60 = {} a second each second; over {} s the load grows by {} × {} = {}, to {}. The fleet sized for {} must carry {}: u ≤ {} ÷ {} = **{}**.

In the help desk's terms, a replica full at 6 answers should target {} in flight, not 6 × 0.9 = 5.4. The tempting answer, a fixed 'keep 20% spare', is right only by luck: the headroom grows with the growth rate and with the delay, so halving the cold start (weights from a local disk) buys back much of it.",
            tidy(HEAD_GROWTH * 60.0, 2),
            tidy(HEAD_GROWTH, 3),
            tidy(HEAD_DELAY, 0),
            tidy(HEAD_GROWTH, 3),
            tidy(HEAD_DELAY, 0),
            tidy(HEAD_GROWTH * HEAD_DELAY, 2),
            tidy(HEAD_RATE + HEAD_GROWTH * HEAD_DELAY, 2),
            tidy(HEAD_RATE, 1),
            tidy(HEAD_RATE + HEAD_GROWTH * HEAD_DELAY, 2),
            tidy(HEAD_RATE, 1),
            tidy(HEAD_RATE + HEAD_GROWTH * HEAD_DELAY, 2),
            pct(head),
            tidy(6.0 * head, 1),
        ),
    )
    .hint("First the growth during the delay, g × T; then the share of λ + g × T that λ is.")
    .goal(
        "ramp",
        "The morning ramp from 0.3 to 2 a second, with a cold start of 150 s. Leave no request unmet, and pay under 500 replica-minutes for the 90 minutes.",
        fig("auto-loop").set("shape", "ramp").set("cold", 150),
        "shape=ramp&cold=150&unmet=0&cheap=1",
        &format!(
            "In this run, a target of 4 with the default window of 300 s: no request unmet, for {} replica-minutes. At the default target of 4.5 the ramp outruns the cold start and {} are unmet; at 3 none are, but the run pays {} replica-minutes, {} more for capacity that idles.

The target is the headroom of the last question, made concrete: 4 of 6 is u = 0.67. The window matters too: at 4 with a window of 120 s, {} are unmet, because the fleet shrinks in the noise between the ramp's rises and the next rise finds it short by a cold start. Another seed moves these counts by tens of requests, so read them as this run's and not as a law; what holds across seeds is the direction: a lower target and a longer window leave fewer unmet and cost more.",
            tidy(ramp_good.replica_minutes(), 0),
            requests(ramp_start.unmet()),
            tidy(ramp_rich.replica_minutes(), 0),
            pct(ramp_rich.replica_minutes() / ramp_good.replica_minutes() - 1.0),
            requests(ramp_short.unmet()),
        ),
    )
    .hint("Lower the target in steps of 0.5 until nothing is unmet, then check the window.")
    .text(
        r#"
**Scale to zero, and keeping warm.** At night one replica serves a handful of questions an hour. KEDA 2.21 can remove it: `minReplicaCount` defaults to 0, and KEDA itself handles the step between 0 and 1 (its "activation phase"), leaving 1 to N to the HPA. It checks the trigger every `pollingInterval` (default 30 s) and scales to zero after `cooldownPeriod` (default 300 s) without activity. KEDA moves replicas; core KEDA does not hold a request while none runs. Knative Serving 1.24 does: its **activator** "is responsible to queue incoming requests (if a Knative Service is scaled-to-zero). It communicates with the autoscaler to bring scaled-to-zero Services back up and forward the queued requests." Knative removes the last replica only "after there has not been any traffic to the Revision for the entire duration of the stable window" (default 60 s). Either way the first question of the morning waits a whole cold start, minutes, for an answer promised in a second. Kubernetes 1.37 also lets an HPA itself go to `minReplicas: 0` for object or external metrics (`HPAScaleToZero`, beta and on by default since 1.37).

What saves the cold start instead:

- **A floor**: a minimum of warm replicas, or a schedule that raises it before the office opens. The day's shape is known, so this is **predictive scaling** at its simplest; KEDA's `cron` scaler sets `desiredReplicas` between a `start` and an `end` in a time zone such as `Europe/Amsterdam`. The next figure tries it.
- **Weights near the GPU**: on the node's own disk, or still in its page cache from the last start. vLLM v0.34.0's `--load-format` names faster loaders (`runai_streamer`, `instanttensor`, `tensorizer`, and `ipc_cache`, which maps weights from a local cache daemon "for fast engine restarts"), and `--enable-sleep-mode` lets an engine "temporarily release most GPU memory used by a model, including model weights and KV cache, without stopping the server", and wake "without full model reload" (`docs/features/sleep_mode.md`).
- **Several models on one GPU**: multi-model serving, adapters on one base model, time slicing and NVIDIA's MPS; the GPU course shows what they share and what they cost.
"#,
    )
    .figure(
        fig("auto-cost"),
        "The help desk's whole day, a second at a time, autoscaled with a window of 300 s; a schedule keeps the floor you set from 08:00 to 17:00, when the desk opens at 08:30 and the load jumps from 0.3 to 1.8 a second within three minutes. At night the fleet keeps one replica or scales to zero. The lines are as in the morning figure; the dashed level is the fixed fleet sized for the peak of 2 a second at the target. GPU-hours count every replica asked for, starting or ready.",
    )
    .goal(
        "minimum",
        "With a cold start of 300 s, one replica kept at night and the target at 4.5, find the lowest office-hours floor that keeps the unmet requests under one in a thousand.",
        fig("auto-cost"),
        "cold=300&night=1&target=4.5&under=1&fewest=1",
        &format!(
            "A floor of 4: {} unmet, for {} GPU-hours in the day. With 3 the opening at 08:30 still needs more replicas than are warm, and {} are unmet; with no floor at all, {}. (In this run; with other seeds the line falls between 4 and 5, because the unmet requests come from the few minutes after 08:30.)

The floor costs little because the HPA would have run about that many in office hours anyway; what it changes is when they start: at 08:00, half an hour before they are needed, instead of after the queue has filled. Scaling to zero at night as well saves {} GPU-hours and makes the night's few questions wait a cold start each: {} unmet. The fixed fleet of {} replicas meets everything for {} GPU-hours.",
            pct(day_floor.share()),
            tidy(day_floor.gpu_hours(), 1),
            pct(day_three.share()),
            pct(day_plain.share()),
            tidy(day_floor.gpu_hours() - day_zero.gpu_hours(), 1),
            pct(day_zero.share()),
            fleet,
            tidy(fixed.gpu_hours(), 0),
        ),
    )
    .hint("Raise the floor one at a time and read the unmet share.")
    .number(
        "gpuhours",
        "A fixed fleet for the help desk is sized for its peak of 2 questions a second, at 0.5 a second per replica and a target utilisation of 0.75, and runs all day. How many GPU-hours a day is that?",
        f64::from(fleet) * 24.0,
        "GPU-hours",
        &format!(
            "⌈2 ÷ (0.5 × 0.75)⌉ = ⌈{}⌉ = {} replicas, × 24 h = **{} GPU-hours**, at c euros an hour {} × c a day.

The autoscaled day of the figure, with a floor of 4 in office hours, used {} GPU-hours, so autoscaling saves about {} a day. The saving is the night and the evening; the cost is the risk at every rise, which the floor and the headroom buy back. Do not round 5.33 down to 5: at the peak five replicas would sit at 80% of their capacity, above the target.",
            tidy(peak_need, 2),
            fleet,
            tidy(f64::from(fleet) * 24.0, 0),
            tidy(f64::from(fleet) * 24.0, 0),
            tidy(day_floor.gpu_hours(), 1),
            pct(1.0 - day_floor.gpu_hours() / (f64::from(fleet) * 24.0)),
        ),
    )
    .task(
        r#"
Measure a cold start on laptopone (RTX 3050 Ti, 4 GB), with the vLLM virtual environment of the first lesson and its model `HuggingFaceTB/SmolLM2-360M-Instruct`. First with an empty page cache, then again at once, when the weights are still in memory:

```bash
source .venv/bin/activate
sync; echo 3 | sudo tee /proc/sys/vm/drop_caches
start=$(date +%s.%N)
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct > serve.log 2>&1 &
pid=$!
until curl -sf localhost:8000/v1/completions -H 'Content-Type: application/json' \
  -d '{"model": "HuggingFaceTB/SmolLM2-360M-Instruct", "prompt": "Hallo", "max_tokens": 1}' > /dev/null; do
  sleep 0.5
done
python3 -c "import time; print(round(time.time() - $start, 1), 's to the first answer')"
kill $pid; wait $pid
```

Run it three times: cold, warm (without the `drop_caches` line), and warm with `--enforce-eager` added to `vllm serve`. vLLM keeps its compiled graphs in `~/.cache/vllm/torch_compile_cache` (its design page on `torch.compile`), which `drop_caches` does not empty, so the compile stage shows only if you move that folder aside. Read `serve.log` for the lines that report the loading of the weights and the compiling and capturing of CUDA graphs, with their seconds, and write down which stage dominates each run. Then compute what that cold start would need as headroom at the help desk's 08:30.
"#,
    )
    .text(
        r#"
**What you can do now**

- Size a fleet from the load, the capacity of a replica and a target utilisation, ⌈λ ÷ (μ × u)⌉.
- Compute what Kubernetes' HPA does: ⌈current × metric ÷ target⌉ over the pods that report the metric, nothing inside the tolerance (both ends included), starting pods as zero on a scale-up, the 300 s scale-down window and the default policies.
- Choose a metric for a GPU model server (requests in flight, the queue, the cache) and say why CPU and GPU utilisation mislead; wire it through custom metrics or KEDA.
- Add up a cold start from its stages, bytes over the slowest bandwidth for each, and find the one to change.
- Set the headroom that covers the growth during one cold start, u ≤ λ ÷ (λ + g × T), and stop an autoscaler from oscillating with a window and a slow scale-down.
- Weigh scale to zero, a scheduled floor and a fixed fleet in GPU-hours against unmet requests.

Next: Load testing and capacity planning.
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

/// `value` to three significant digits.
fn sig(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "0".to_owned();
    }
    let places = (2.0 - value.abs().log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value * (1.0 + 1e-12), places)
}

/// A share as a percentage to three significant digits: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", sig(share * 100.0))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A count of requests with its noun.
fn requests(n: u64) -> String {
    if n == 1 {
        "1 request".to_owned()
    } else {
        format!("{} requests", grouped(u128::from(n)))
    }
}

/// A polyline through `points` as a path.
fn polyline(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        d.push_str(if i == 0 { "M" } else { " L" });
        d.push_str(&format!("{} {}", tidy(*x, 1), tidy(*y, 1)));
    }
    d
}

/// Where a run's chart sits.
const PX0: f64 = 40.0;
const PX1: f64 = 388.0;
const PY0: f64 = 52.0;
const PY1: f64 = 226.0;

/// A run drawn: the load's replicas at 100%, those asked for and those
/// ready, unmet marks, axes; `every` syncs to a point, `hours` labels.
fn chart(svg: &mut Svg, run: &Run, shape: Shape, every: usize, labels: &[(f64, &str)]) {
    let n = run.wanted.len().max(1);
    let top = run
        .wanted
        .iter()
        .copied()
        .max()
        .unwrap_or(1)
        .max(8)
        .div_ceil(4)
        * 4;
    let x = |k: f64| PX0 + (PX1 - PX0) * k / n as f64;
    let y = |v: f64| PY1 - (PY1 - PY0) * (v / f64::from(top)).clamp(0.0, 1.0);
    // Grid and the replica axis.
    for v in (0..=top).step_by((top / 4) as usize) {
        let yy = y(f64::from(v));
        svg.line((PX0, yy), (PX1, yy), "lf-rule");
        svg.text(
            (PX0 - 5.0, yy + 4.0),
            "lf-end lf-small lf-muted",
            &v.to_string(),
        );
    }
    svg.line((PX0, PY1), (PX1, PY1), "lf-line");
    for (at, label) in labels {
        let xx = PX0 + (PX1 - PX0) * at;
        svg.line((xx, PY1), (xx, PY1 + 4.0), "lf-line");
        let class = if *at <= 0.0 {
            "lf-small"
        } else if *at >= 1.0 {
            "lf-end lf-small"
        } else {
            "lf-mid lf-small"
        };
        svg.text((xx, PY1 + 30.0), class, label);
    }
    // The load, in replicas it fills at 100%.
    let need: Vec<(f64, f64)> = (0..n)
        .step_by(every)
        .map(|k| {
            let t = k as u32 * SYNC;
            let v = shape.rate(t) * SERVICE as f64 / f64::from(SLOTS);
            (x(k as f64), y(v))
        })
        .collect();
    svg.path(&polyline(&need), "lf-none lf-line lf-thin lf-dash");
    let series = |values: &[u32]| -> String {
        let mut pts = Vec::new();
        let mut k = 0;
        while k < values.len() {
            let v = f64::from(values[k]);
            pts.push((x(k as f64), y(v)));
            let next = (k + every).min(values.len());
            pts.push((x(next as f64), y(v)));
            k = next;
        }
        polyline(&pts)
    };
    svg.path(&series(&run.ready), "lf-none lf-line");
    svg.path(&series(&run.wanted), "lf-none lf-accent-line");
    // Unmet, in bins of `every` syncs.
    let mut k = 0;
    while k < run.unmet_at.len() {
        let next = (k + every).min(run.unmet_at.len());
        let sum: u32 = run.unmet_at[k..next].iter().sum();
        if sum > 0 {
            let h = (f64::from(sum).sqrt() * 2.0).clamp(2.0, 12.0);
            let w = (x(next as f64) - x(k as f64)).max(1.5);
            svg.rect((x(k as f64), PY1 + 2.0, w, h), 0.0, "lf-fill-bad");
        }
        k = next;
    }
}

/// The legend under a chart, at `y`.
fn legend(svg: &mut Svg, y: f64) {
    svg.line((8.0, y - 4.0), (26.0, y - 4.0), "lf-accent-line");
    svg.text((30.0, y), "lf-small", "asked for");
    svg.line((100.0, y - 4.0), (118.0, y - 4.0), "lf-line");
    svg.text((122.0, y), "lf-small", "ready");
    svg.line(
        (166.0, y - 4.0),
        (184.0, y - 4.0),
        "lf-line lf-thin lf-dash",
    );
    svg.text((188.0, y), "lf-small", "load at 100%");
    svg.rect((278.0, y - 9.0, 8.0, 9.0), 0.0, "lf-fill-bad");
    svg.text((290.0, y), "lf-small", "unmet");
}

// The formula: `auto-formula`.

/// The HPA's formula for one metric.
#[derive(Clone, Debug)]
pub struct Formula {
    replicas: u32,
    /// The metric and the target, in thousandths (Kubernetes' milli-values).
    metric: u32,
    target: u32,
    /// The tolerance in hundredths.
    tol: u32,
}

impl Formula {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            replicas: stop(spec.number("replicas", 4.0), 1, 10),
            metric: stop(spec.number("metric", 5.4) * 10.0, 0, 200) * 100,
            target: stop(spec.number("target", 5.0) * 2.0, 2, 20) * 500,
            tol: stop(spec.number("tol", 0.1) * 100.0, 0, 30),
        }
    }

    fn ratio_of(&self, metric: u32) -> f64 {
        f64::from(metric) / f64::from(self.target)
    }

    pub fn ratio(&self) -> f64 {
        self.ratio_of(self.metric)
    }

    fn tolerance(&self) -> f64 {
        f64::from(self.tol) / 100.0
    }

    fn desired_at(&self, metric: u32) -> u32 {
        hpa_desired(
            self.replicas,
            self.replicas,
            0,
            f64::from(metric),
            f64::from(self.target),
            self.tolerance(),
        )
    }

    pub fn desired(&self) -> u32 {
        self.desired_at(self.metric)
    }

    /// The most the default policies allow in one period.
    pub fn allowed(&self) -> u32 {
        (self.replicas * 2).max(self.replicas + 4)
    }

    pub fn within(&self) -> bool {
        let r = self.ratio();
        (1.0 - self.tolerance()) <= r && r <= 1.0 + self.tolerance()
    }
}

impl Figure for Formula {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let d = self.desired();
        let (m, t) = (
            f64::from(self.metric) / 1000.0,
            f64::from(self.target) / 1000.0,
        );
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "{} replicas, metric {} a replica, target {}",
                self.replicas,
                tidy(m, 1),
                tidy(t, 1)
            ),
        );
        let line = if self.within() {
            format!(
                "ratio {} is within 1 ± {}: keep {}",
                tidy(self.ratio(), 3),
                tidy(self.tolerance(), 2),
                self.replicas
            )
        } else {
            format!(
                "⌈{} × {} ÷ {}⌉ = ⌈{}⌉ = {}",
                self.replicas,
                tidy(m, 1),
                tidy(t, 1),
                tidy(f64::from(self.replicas) * self.ratio(), 3),
                d
            )
        };
        svg.text((8.0, 38.0), "lf-small", &line);
        // The ratio axis, 0 to 3.
        let (x0, x1, ay) = (24.0, 380.0, 110.0);
        let rx = |r: f64| x0 + (x1 - x0) * (r / 3.0).clamp(0.0, 1.0);
        let lo = rx(1.0 - self.tolerance());
        let hi = rx(1.0 + self.tolerance());
        svg.rect((lo, ay - 26.0, (hi - lo).max(1.0), 26.0), 0.0, "lf-soft");
        svg.text(
            ((lo + hi) / 2.0, ay - 32.0),
            "lf-mid lf-small lf-muted",
            "no change",
        );
        svg.line((x0, ay), (x1, ay), "lf-line");
        for k in 0..=6 {
            let r = f64::from(k) * 0.5;
            let xx = rx(r);
            svg.line((xx, ay), (xx, ay + 4.0), "lf-line");
            svg.text((xx, ay + 18.0), "lf-mid lf-small", &tidy(r, 1));
        }
        svg.text(
            (x1, ay + 34.0),
            "lf-end lf-small lf-muted",
            "ratio of metric to target",
        );
        let mx = rx(self.ratio());
        svg.circle(
            (mx, ay - 10.0),
            5.0,
            if self.within() { "lf-dot" } else { "lf-on" },
        );
        // Rows of replicas.
        let boxes = |svg: &mut Svg, y: f64, n: u32, label: &str, class: &str| {
            svg.text((8.0, y + 13.0), "lf-small", label);
            let shown = n.min(14);
            for i in 0..shown {
                svg.rect((90.0 + f64::from(i) * 18.0, y, 14.0, 18.0), 2.0, class);
            }
            if n > shown {
                svg.text(
                    (90.0 + 14.0 * 18.0 + 4.0, y + 13.0),
                    "lf-small",
                    &format!("+{}", n - shown),
                );
            }
        };
        boxes(&mut svg, 168.0, self.replicas, "now", "lf-c1");
        boxes(&mut svg, 200.0, d, "asked for", "lf-c2");
        svg.text(
            (8.0, 252.0),
            "lf-small",
            &format!("now {}, asked for {}", self.replicas, d),
        );
        let capped = d.min(self.allowed());
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            &format!(
                "default policies allow up to {} in 15 s: {}",
                self.allowed(),
                if d > self.allowed() {
                    format!("this sync gives {capped}")
                } else {
                    "no limit here".to_owned()
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let m = f64::from(self.metric) / 1000.0;
        let t = f64::from(self.target) / 1000.0;
        vec![
            slider(
                "replicas",
                "Replicas now",
                (1.0, 10.0, 1.0),
                f64::from(self.replicas),
                self.replicas.to_string(),
            ),
            slider("metric", "Metric", (0.0, 20.0, 0.1), m, tidy(m, 1)),
            slider("target", "Target", (1.0, 10.0, 0.5), t, tidy(t, 1)),
            slider(
                "tol",
                "Tolerance",
                (0.0, 0.3, 0.01),
                self.tolerance(),
                tidy(self.tolerance(), 2),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("replicas") {
            self.replicas = stop(v, 1, 10);
        }
        if let Some(v) = action.set("metric") {
            self.metric = stop(v * 10.0, 0, 200) * 100;
        }
        if let Some(v) = action.set("target") {
            self.target = stop(v * 2.0, 2, 20) * 500;
        }
        if let Some(v) = action.set("tol") {
            self.tol = stop(v * 100.0, 0, 30);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} replicas, a metric of {} against a target of {}, the ratio is {}; the tolerance is {}, so the HPA asks for {}.",
            self.replicas,
            tidy(f64::from(self.metric) / 1000.0, 1),
            tidy(f64::from(self.target) / 1000.0, 1),
            tidy(self.ratio(), 3),
            tidy(self.tolerance(), 2),
            counted(self.desired(), "replica", "replicas"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "target" => is(want, f64::from(self.target) / 1000.0),
            "tol" => is(want, f64::from(self.tol)),
            "same" => flag(want, self.desired() == self.replicas),
            "edge" => flag(
                want,
                self.desired() == self.replicas
                    && self.desired_at(self.metric + 100) != self.replicas,
            ),
            "double" => flag(want, self.desired() == 2 * self.replicas),
            _ => false,
        })
    }
}

/// A count with its noun, for u32.
fn counted(n: u32, one: &str, many: &str) -> String {
    crate::kit::counted(n as usize, one, many)
}

// The morning loop: `auto-loop`.

const SHAPES: [Shape; 3] = [Shape::Ramp, Shape::Spike, Shape::Steady];
const SHAPE_NAMES: [&str; 3] = ["Ramp", "Spike", "Steady"];

/// Ninety minutes of the morning, autoscaled.
#[derive(Clone, Debug)]
pub struct Loop {
    shape: usize,
    window: u32,
    cold: u32,
    /// The target in halves.
    target: u32,
    run: Run,
}

impl Loop {
    pub fn new(spec: &FigureSpec) -> Self {
        let shape = match spec.text("shape", "ramp") {
            "spike" => 1,
            "steady" => 2,
            _ => 0,
        };
        let mut f = Self {
            shape,
            window: stop(spec.number("window", 300.0) / 15.0, 0, 40) * 15,
            cold: stop(spec.number("cold", 150.0) / 15.0, 1, 40) * 15,
            target: stop(spec.number("target", 4.5) * 2.0, 4, 12),
            run: Run::default(),
        };
        f.rerun();
        f
    }

    fn setup(&self) -> Setup {
        morning(
            SHAPES[self.shape],
            f64::from(self.target) / 2.0,
            self.window,
            self.cold,
        )
    }

    fn rerun(&mut self) {
        self.run = simulate(&self.setup());
    }
}

impl Figure for Loop {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = &self.run;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} unmet of {} ({})",
                SHAPE_NAMES[self.shape],
                grouped(u128::from(r.unmet())),
                grouped(u128::from(r.arrived)),
                pct(r.share())
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "{} replica-minutes, {} turns, at most {} asked for",
                tidy(r.replica_minutes(), 0),
                r.flaps,
                r.peak
            ),
        );
        chart(
            &mut svg,
            r,
            SHAPES[self.shape],
            1,
            &[
                (0.0, "08:00"),
                (1.0 / 3.0, "08:30"),
                (2.0 / 3.0, "09:00"),
                (1.0, "09:30"),
            ],
        );
        legend(&mut svg, 284.0);
        svg.text(
            (8.0, 308.0),
            "lf-small lf-muted",
            &format!(
                "target {}, window {} s, cold start {} s",
                tidy(f64::from(self.target) / 2.0, 1),
                self.window,
                self.cold
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("shape", "Load", &SHAPE_NAMES, self.shape),
            slider(
                "window",
                "Scale-down window",
                (0.0, 600.0, 15.0),
                f64::from(self.window),
                format!("{} s", self.window),
            ),
            slider(
                "cold",
                "Cold start",
                (15.0, 600.0, 15.0),
                f64::from(self.cold),
                format!("{} s", self.cold),
            ),
            slider(
                "target",
                "Target in flight",
                (2.0, 6.0, 0.5),
                f64::from(self.target) / 2.0,
                tidy(f64::from(self.target) / 2.0, 1),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let before = (self.shape, self.window, self.cold, self.target);
        if let Some(v) = action.picked("shape") {
            self.shape = v.min(2);
        }
        if let Some(v) = action.set("window") {
            self.window = stop(v / 15.0, 0, 40) * 15;
        }
        if let Some(v) = action.set("cold") {
            self.cold = stop(v / 15.0, 1, 40) * 15;
        }
        if let Some(v) = action.set("target") {
            self.target = stop(v * 2.0, 4, 12);
        }
        if before != (self.shape, self.window, self.cold, self.target) {
            self.rerun();
        }
    }

    fn readout(&self) -> String {
        let r = &self.run;
        format!(
            "{} load, target {} in flight a replica, window {} s, cold start {} s: {} of {} unmet ({}), {} replica-minutes, {} and at most {} asked for.",
            SHAPE_NAMES[self.shape],
            tidy(f64::from(self.target) / 2.0, 1),
            self.window,
            self.cold,
            requests(r.unmet()),
            grouped(u128::from(r.arrived)),
            pct(r.share()),
            tidy(r.replica_minutes(), 0),
            counted(r.flaps, "turn", "turns"),
            counted(r.peak, "replica", "replicas"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = &self.run;
        all_wanted(goal, |key, want| match key {
            "shape" => want == SHAPE_NAMES[self.shape].to_lowercase(),
            "cold" => is(want, f64::from(self.cold)),
            "flap" => flag(want, r.flaps >= 20),
            "unmet" => is(want, r.unmet() as f64),
            "cheap" => flag(want, r.replica_minutes() < 500.0),
            _ => false,
        })
    }
}

// A cold start's stages: `auto-cold`.

/// A new GPU node, in seconds: the example's choice.
const NODE_S: f64 = 180.0;
/// The image, in bytes, and the network it is pulled over.
const IMAGE_BYTES: f64 = 10e9;
const GBIT: f64 = 1e9 / 8.0;
/// Copy into GPU memory, bytes a second, and the warm-up, seconds.
const TO_GPU: f64 = 10e9;
const WARM_S: f64 = 20.0;
/// Where the weights come from, and at what rate in bytes a second.
const SOURCES: [(&str, f64); 4] = [
    ("Object store 1 Gbit/s", GBIT),
    ("Object store 10 Gbit/s", 10.0 * GBIT),
    ("Local NVMe", 2e9),
    ("Page cache", 10e9),
];
const SOURCE_NAMES: [&str; 4] = ["1 Gbit/s", "10 Gbit/s", "NVMe", "Page cache"];
/// The help desk's load at 08:30, a second, and its growth a second each
/// second.
const RISE_RATE: f64 = 1.5;
const RISE_GROWTH: f64 = 0.002;

/// One replica's cold start.
#[derive(Clone, Debug)]
pub struct Cold {
    node: bool,
    pull: bool,
    source: usize,
    four_bit: bool,
}

impl Cold {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            node: spec.flag("node"),
            pull: spec.flag("pull"),
            source: stop(spec.number("source", 0.0), 0, 3) as usize,
            four_bit: spec.flag("four"),
        }
    }

    fn bytes(&self) -> f64 {
        weight_bytes(if self.four_bit { 4.5 } else { 16.0 })
    }

    /// The stages: name and seconds.
    pub fn stages(&self) -> [(&'static str, f64); 5] {
        [
            ("Node", if self.node { NODE_S } else { 0.0 }),
            ("Image", if self.pull { IMAGE_BYTES / GBIT } else { 0.0 }),
            ("Weights", self.bytes() / SOURCES[self.source].1),
            ("To GPU", self.bytes() / TO_GPU),
            ("Warm-up", WARM_S),
        ]
    }

    pub fn total(&self) -> f64 {
        self.stages().iter().map(|(_, s)| s).sum()
    }

    /// Requests that arrive during `t` seconds from 08:30.
    pub fn arrivals(t: f64) -> f64 {
        RISE_RATE * t + RISE_GROWTH * t * t / 2.0
    }

    /// How many of the controls differ from the start.
    fn changed(&self) -> usize {
        usize::from(self.node)
            + usize::from(self.pull)
            + usize::from(self.source != 0)
            + usize::from(self.four_bit)
    }
}

impl Figure for Cold {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let total = self.total();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!("cold start: {} s", tidy(total, 1)),
        );
        let (x0, x1, by) = (12.0, 388.0, 34.0);
        let sx = |s: f64| (x1 - x0) * (s / 400.0).clamp(0.0, 1.0);
        let mut x = x0;
        let classes = ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5"];
        for (i, (_, s)) in self.stages().iter().enumerate() {
            let w = sx(*s);
            if w > 0.0 {
                svg.rect((x, by, w.max(1.0), 26.0), 0.0, classes[i]);
            }
            x += w;
        }
        let minute = x0 + sx(60.0);
        svg.line((minute, by - 4.0), (minute, by + 32.0), "lf-line lf-dash");
        svg.text((minute + 3.0, by + 44.0), "lf-small lf-muted", "1 minute");
        svg.text((x1, by + 44.0), "lf-end lf-small lf-muted", "400 s");
        // One row a stage.
        let rows = [
            if self.node {
                "a new GPU node".to_owned()
            } else {
                "a node already in the pool".to_owned()
            },
            if self.pull {
                "10 GB at 1 Gbit/s".to_owned()
            } else {
                "cached on the node".to_owned()
            },
            format!(
                "{} GB from {}",
                tidy(self.bytes() / 1e9, 2),
                SOURCES[self.source].0
            ),
            format!("{} GB at 10 GB/s", tidy(self.bytes() / 1e9, 2)),
            "compile, capture graphs".to_owned(),
        ];
        for (i, ((name, s), what)) in self.stages().iter().zip(rows.iter()).enumerate() {
            let y = 112.0 + i as f64 * 26.0;
            svg.rect((12.0, y - 11.0, 12.0, 12.0), 2.0, classes[i]);
            svg.text((30.0, y), "lf-small lf-bold", name);
            svg.text((96.0, y), "lf-small", what);
            svg.text((388.0, y), "lf-end lf-small", &format!("{} s", tidy(*s, 1)));
        }
        svg.text(
            (8.0, 260.0),
            "lf-small",
            &format!(
                "from 08:30, {} requests arrive meanwhile;",
                tidy(Self::arrivals(total), 0)
            ),
        );
        svg.text(
            (8.0, 280.0),
            "lf-small",
            &format!(
                "the load grows by {} a second: {} replicas",
                tidy(RISE_GROWTH * total, 2),
                tidy(RISE_GROWTH * total / 0.5, 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("node", "New GPU node", self.node),
            toggle("pull", "Pull the image", self.pull),
            pick("source", "Weights from", &SOURCE_NAMES, self.source),
            toggle("four", "4.5 bits a weight", self.four_bit),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("node") => self.node = !self.node,
            Some("pull") => self.pull = !self.pull,
            Some("four") => self.four_bit = !self.four_bit,
            _ => {}
        }
        if let Some(v) = action.picked("source") {
            self.source = v.min(3);
        }
    }

    fn readout(&self) -> String {
        let s = self.stages();
        format!(
            "The cold start takes {} s: node {} s, image {} s, weights {} s, copy to the GPU {} s and warm-up {} s; {} requests arrive meanwhile from 08:30.",
            tidy(self.total(), 1),
            tidy(s[0].1, 0),
            tidy(s[1].1, 0),
            tidy(s[2].1, 1),
            tidy(s[3].1, 1),
            tidy(s[4].1, 0),
            tidy(Self::arrivals(self.total()), 0),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "under60" => flag(want, self.total() < 60.0),
            "one" => flag(want, self.changed() == 1),
            _ => false,
        })
    }
}

// The day: `auto-cost`.

const NIGHT_NAMES: [&str; 2] = ["Scale to zero", "Keep one"];

/// A whole day, autoscaled, against a fixed fleet.
#[derive(Clone, Debug)]
pub struct Cost {
    office: u32,
    night: usize,
    cold: u32,
    /// The target in halves.
    target: u32,
    run: Run,
    fixed: Run,
}

impl Cost {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            office: stop(spec.number("office", 0.0), 0, 8),
            night: stop(spec.number("night", 1.0), 0, 1) as usize,
            cold: stop(spec.number("cold", 300.0) / 30.0, 1, 20) * 30,
            target: stop(spec.number("target", 4.5) * 2.0, 6, 12),
            run: Run::default(),
            fixed: Run::default(),
        };
        f.rerun();
        f
    }

    fn target(&self) -> f64 {
        f64::from(self.target) / 2.0
    }

    fn setup_with(&self, office: u32) -> Setup {
        day(self.target(), self.cold, self.night as u32, office)
    }

    fn rerun(&mut self) {
        self.run = simulate(&self.setup_with(self.office));
        let mut fixed = fixed_day(fleet_for_peak(self.target()));
        fixed.target = self.target();
        self.fixed = simulate(&fixed);
    }

    fn fewest(&self) -> bool {
        self.office == 0 || simulate(&self.setup_with(self.office - 1)).share() >= 0.001
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = &self.run;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "autoscaled: {} GPU-hours, {} unmet",
                tidy(r.gpu_hours(), 1),
                pct(r.share())
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "fixed fleet of {}: {} GPU-hours, {} unmet",
                fleet_for_peak(self.target()),
                tidy(self.fixed.gpu_hours(), 1),
                pct(self.fixed.share())
            ),
        );
        chart(
            &mut svg,
            r,
            Shape::Day,
            8,
            &[
                (0.0, "00:00"),
                (0.25, "06:00"),
                (0.5, "12:00"),
                (0.75, "18:00"),
                (1.0, "24:00"),
            ],
        );
        // The fixed fleet's level.
        let top = r
            .wanted
            .iter()
            .copied()
            .max()
            .unwrap_or(1)
            .max(8)
            .div_ceil(4)
            * 4;
        let fy = PY1
            - (PY1 - PY0) * (f64::from(fleet_for_peak(self.target())) / f64::from(top)).min(1.0);
        svg.line((PX0, fy), (PX1, fy), "lf-bad-line lf-dash lf-thin");
        legend(&mut svg, 284.0);
        svg.text(
            (8.0, 308.0),
            "lf-small lf-muted",
            &format!(
                "floor {} from 08:00 to 17:00, night: {}, cold start {} s",
                self.office,
                NIGHT_NAMES[self.night].to_lowercase(),
                self.cold
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "office",
                "Office-hours floor",
                (0.0, 8.0, 1.0),
                f64::from(self.office),
                self.office.to_string(),
            ),
            pick("night", "At night", &NIGHT_NAMES, self.night),
            slider(
                "cold",
                "Cold start",
                (30.0, 600.0, 30.0),
                f64::from(self.cold),
                format!("{} s", self.cold),
            ),
            slider(
                "target",
                "Target in flight",
                (3.0, 6.0, 0.5),
                self.target(),
                tidy(self.target(), 1),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let before = (self.office, self.night, self.cold, self.target);
        if let Some(v) = action.set("office") {
            self.office = stop(v, 0, 8);
        }
        if let Some(v) = action.picked("night") {
            self.night = v.min(1);
        }
        if let Some(v) = action.set("cold") {
            self.cold = stop(v / 30.0, 1, 20) * 30;
        }
        if let Some(v) = action.set("target") {
            self.target = stop(v * 2.0, 6, 12);
        }
        if before != (self.office, self.night, self.cold, self.target) {
            self.rerun();
        }
    }

    fn readout(&self) -> String {
        let r = &self.run;
        format!(
            "With a floor of {} in office hours, {} at night, a cold start of {} s and a target of {}, the day takes {} GPU-hours and leaves {} of {} unmet ({}); a fixed fleet of {} takes {} GPU-hours and leaves {} unmet.",
            self.office,
            NIGHT_NAMES[self.night].to_lowercase(),
            self.cold,
            tidy(self.target(), 1),
            tidy(r.gpu_hours(), 1),
            requests(r.unmet()),
            grouped(u128::from(r.arrived)),
            pct(r.share()),
            fleet_for_peak(self.target()),
            tidy(self.fixed.gpu_hours(), 1),
            pct(self.fixed.share()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cold" => is(want, f64::from(self.cold)),
            "night" => is(want, self.night as f64),
            "target" => is(want, self.target()),
            "under" => flag(want, self.run.share() < 0.001),
            "fewest" => flag(want, self.fewest()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = autoscaling();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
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
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert_eq!(number(".formula"), Some(6.0));
        assert_eq!(number(".loadtime"), Some(116.0));
        assert_eq!(number(".headroom"), Some(80.6));
        assert_eq!(number(".gpuhours"), Some(144.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("{RUN}") && !all.contains("{PROGRAM"));
        assert!(!all.contains("PLACEHOLDER"));
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: Load testing and capacity planning."));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // Fleet size at the peak.
        assert_eq!(fleet_for_peak(4.5), 6);
        assert!((2.0_f64 / (0.5 * 0.75) - 5.333).abs() < 0.001);
        // The formula question: 7.2 ÷ 5 = 1.44, ⌈5.76⌉ = 6; 5.4 is inside.
        assert_eq!(hpa_desired(4, 4, 0, 7.2, 5.0, 0.1), 6);
        assert_eq!(hpa_desired(4, 4, 0, 5.4, 5.0, 0.1), 4);
        // The tolerance includes its ends, as `isWithin` does.
        assert_eq!(hpa_desired(4, 4, 0, 6600.0, 6000.0, 0.1), 4);
        assert_eq!(hpa_desired(4, 4, 0, 6700.0, 6000.0, 0.1), 5);
        assert_eq!(hpa_desired(10, 10, 0, 5400.0, 6000.0, 0.1), 10);
        assert_eq!(hpa_desired(10, 10, 0, 5300.0, 6000.0, 0.1), 9);
        // Starting pods count as zero on a scale-up: 4 ready at 1.5 times
        // the target with 2 starting give 6 × 1 = 6, no change.
        assert_eq!(hpa_desired(6, 4, 2, 7.5, 5.0, 0.1), 6);
        assert_eq!(hpa_desired(4, 4, 0, 7.5, 5.0, 0.1), 6);
        assert_eq!(hpa_desired(6, 4, 2, 10.0, 5.0, 0.1), 8);
        // Loading: 14.5 GB at 1 Gbit/s.
        let bytes = weight_bytes(16.0);
        assert!((bytes - 14_496_047_104.0).abs() < 1.0);
        assert!((bytes * 8.0 / 1e9 - 115.97).abs() < 0.01);
        assert!((weight_bytes(4.5) / 1e9 - 4.077).abs() < 0.001);
        // Headroom: 1.5 ÷ (1.5 + 0.36) = 0.806.
        let head = HEAD_RATE / (HEAD_RATE + HEAD_GROWTH * HEAD_DELAY);
        assert!((head - 0.8065).abs() < 0.0001);
        // The program shown is the program run.
        let source = include_str!("autoscaling.rs");
        assert!(source.matches(PROGRAM).count() >= 2);
        assert!(source.matches(PROGRAM_STEP).count() >= 2);
    }

    #[test]
    fn the_run_is_this_files_simulation() {
        for (label, shape) in [
            ("steady", Shape::Steady),
            ("spike", Shape::Spike),
            ("ramp", Shape::Ramp),
        ] {
            for window in [0, 300] {
                for cold in [30, 150, 300] {
                    let r = simulate(&morning(shape, 4.5, window, cold));
                    let line = row(label, window, cold, &r);
                    assert!(RUN.contains(&line), "{line}");
                }
            }
        }
        assert!(RUN.contains(&day_row("fixed fleet of 6", &simulate(&fixed_day(6)))));
        assert!(RUN.contains(&day_row(
            "autoscaled, floor 4, keep one",
            &simulate(&day(4.5, 300, 1, 4))
        )));
    }

    #[test]
    fn the_simulation_behaves() {
        // Same seed, same run.
        let a = simulate(&morning(Shape::Spike, 4.5, 300, 150));
        assert_eq!(a, simulate(&morning(Shape::Spike, 4.5, 300, 150)));
        // A short window oscillates; the default does not.
        let s0 = simulate(&morning(Shape::Steady, 4.5, 0, 150));
        let s300 = simulate(&morning(Shape::Steady, 4.5, 300, 150));
        assert!(
            s0.flaps >= 20 && s300.flaps < 10,
            "{} {}",
            s0.flaps,
            s300.flaps
        );
        let s_slow = simulate(&morning(Shape::Steady, 4.5, 300, 300));
        assert_eq!((1.2 * SERVICE as f64 / 4.5_f64).ceil(), 4.0);
        assert!(s_slow.wanted.contains(&3));
        assert!(s_slow.unmet() > s300.unmet());
        // A longer cold start leaves more unmet on the spike.
        let fast = simulate(&morning(Shape::Spike, 4.5, 300, 30));
        let slow = simulate(&morning(Shape::Spike, 4.5, 300, 300));
        assert!(slow.unmet() > 5 * fast.unmet());
        // The scale-up policy: never more than double or 4 more a sync.
        for w in slow.wanted.windows(2) {
            assert!(w[1] <= (w[0] * 2).max(w[0] + 4));
        }
        // Scaling to zero saves GPU-hours and costs unmet requests.
        let keep = simulate(&day(4.5, 300, 1, 4));
        let zero = simulate(&day(4.5, 300, 0, 4));
        assert!(zero.gpu_hours() < keep.gpu_hours());
        assert!(zero.unmet() > keep.unmet());
        assert!(zero.wanted.contains(&0));
        // The fixed fleet sized for the peak meets every request.
        let fixed = simulate(&fixed_day(6));
        assert_eq!(fixed.unmet(), 0);
        assert!((fixed.gpu_hours() - 144.0).abs() < 1e-9);
    }

    #[test]
    fn the_formula_figure() {
        let mut f = Formula::new(&fig("auto-formula"));
        assert_eq!(f.desired(), 4);
        assert!(!f.reached("target=6&tol=10&edge=1"));
        f.act(&set("target", 6.0));
        f.act(&set("metric", 6.6));
        assert!(f.reached("target=6&tol=10&edge=1"), "{}", f.readout());
        f.act(&set("metric", 6.5));
        assert!(!f.reached("edge=1") && f.reached("same=1"));
        f.act(&set("metric", 6.7));
        assert_eq!(f.desired(), 5);
        f.act(&set("metric", 12.0));
        assert!(f.reached("double=1"));
        f.act(&set("metric", 20.0));
        f.act(&set("replicas", 10.0));
        assert_eq!(f.desired(), 34);
        assert!(f.draw().contains("+20"));
        assert!(f.draw().contains("default policies allow up to 20"));
        assert!(f.readout().contains("34 replicas"));
    }

    #[test]
    fn the_loop_figure() {
        let mut f = Loop::new(&fig("auto-loop").set("shape", "steady"));
        assert!(!f.reached("shape=steady&flap=1"));
        f.act(&set("window", 0.0));
        assert!(f.reached("shape=steady&flap=1"), "{}", f.readout());
        let mut g = Loop::new(&fig("auto-loop").set("shape", "ramp").set("cold", 150));
        let goal = "shape=ramp&cold=150&unmet=0&cheap=1";
        assert!(!g.reached(goal));
        g.act(&set("target", 4.0));
        assert!(g.reached(goal), "{}", g.readout());
        g.act(&set("target", 3.0));
        assert!(!g.reached(goal), "too dear");
        g.act(&set("target", 4.0));
        g.act(&set("window", 120.0));
        assert!(!g.reached(goal), "{}", g.readout());
        assert!(g.run.unmet() > 0);
        assert_eq!(simulate(&morning(Shape::Ramp, 3.0, 300, 150)).unmet(), 0);
        let d = g.draw();
        assert!(d.contains("08:30") && d.contains("unmet") && d.contains("asked for"));
        g.act(&choose("shape", 1));
        assert!(g.readout().starts_with("Spike"));
    }

    #[test]
    fn the_cold_figure() {
        let mut f = Cold::new(&fig("auto-cold"));
        assert!(
            (f.total() - (115.968 + 1.4496 + 20.0)).abs() < 0.01,
            "{}",
            f.total()
        );
        assert!(!f.reached("under60=1&one=1"));
        for source in 1..4 {
            f.act(&choose("source", source));
            assert!(f.reached("under60=1&one=1"), "{}", f.readout());
        }
        f.act(&choose("source", 0));
        f.act(&press("four"));
        assert!(f.reached("under60=1&one=1"), "{}", f.readout());
        f.act(&press("four"));
        f.act(&press("pull"));
        assert!(!f.reached("under60=1"));
        f.act(&press("node"));
        assert!((f.total() - (180.0 + 80.0 + 115.968 + 1.4496 + 20.0)).abs() < 0.01);
        assert!(f.draw().contains("a new GPU node"));
        assert!(f.draw().contains("1 minute"));
    }

    #[test]
    fn the_cost_figure() {
        let mut f = Cost::new(&fig("auto-cost"));
        let goal = "cold=300&night=1&target=4.5&under=1&fewest=1";
        assert!(!f.reached(goal));
        f.act(&set("office", 3.0));
        assert!(!f.reached(goal));
        f.act(&set("office", 4.0));
        assert!(f.reached(goal), "{}", f.readout());
        f.act(&set("office", 5.0));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("fixed fleet of 6"));
        f.act(&choose("night", 0));
        assert!(f.readout().contains("scale to zero"));
    }
}
