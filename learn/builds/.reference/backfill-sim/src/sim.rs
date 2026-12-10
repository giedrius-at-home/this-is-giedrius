//! Milestones 1 to 7: the simulator.
//!
//! [`Sim`] holds the cluster, the queue and the time. It moves from one
//! instant to the next at which something happens, and at each it does,
//! in this order:
//!
//! 1. every event of that second, in the order of [`EventQueue`]: jobs
//!    that finish (their run is over, or their limit is reached), wakes,
//!    then jobs that arrive;
//! 2. if fair share is on (milestone 6) and the second is a multiple of
//!    `PriorityCalcPeriod`: the charge and decay of usage;
//! 3. one scheduling pass, if a job is waiting and an event happened in
//!    that second or the second is a multiple of `bf_interval`.
//!
//! The instants are the events' times, the multiples of `bf_interval`
//! while a job waits, and the multiples of `PriorityCalcPeriod` while fair
//! share is on. Under `Conservative`, the start of every reservation a job
//! is given is a wake too. Slurm runs its main scheduler at events and its backfill
//! scheduler every `bf_interval`, independently; this simulator runs one
//! pass of the configured policy at each such instant.
//!
//! # The queue
//!
//! At each pass the waiting jobs are sorted: jobs that ask for an advance
//! reservation first, then the higher priority, then the earlier
//! submission, then the lower job id. With every weight 0, the default,
//! every priority is 1, and the queue is first in, first out.
//!
//! # A pass
//!
//! The pass builds a [`Profile`] from now: every running job holds what it
//! takes on its nodes from its start until r(start + limit). r rounds up
//! to `bf_resolution` for the backfill policies; for `Fcfs` it is exact.
//! Then it takes the waiting jobs in queue order and, for each, asks the
//! profile for its earliest start (on the job's eligible nodes, lowest
//! first). A job whose earliest start is now starts now, on those nodes,
//! and is inserted. Otherwise, by policy:
//!
//! - `Fcfs`: nothing is planned; the job's partition is closed for the
//!   rest of the pass (a job with a reservation never closes it). Only
//!   jobs that fit now are looked at.
//! - `Easy`: the first job of each partition that cannot start gets a
//!   reservation (inserted), if its earliest start is within `bf_window`
//!   minutes; the others get none. Reservations are made afresh at every
//!   pass.
//! - `Replan`: every job that cannot start gets a reservation, if its
//!   earliest start is within `bf_window` minutes. Made afresh at every
//!   pass, in queue order.
//! - `Conservative`: as `Replan`, but a job keeps its reservation from pass
//!   to pass: the pass inserts every kept reservation first; then, when it
//!   comes to a job that holds one, it removes it, asks again, and takes
//!   the new earliest start, which can only be the same or sooner.
//!
//! The backfill policies test the first `bf_max_job_test` jobs of the
//! queue; the rest wait for a later pass. `Conservative` also tests, past
//! that depth, every job that holds a kept reservation, so that no kept
//! reservation goes stale: a job given a reservation never starts later
//! than it. A reservation holds its nodes over [t, r(t + limit)).
//!
//! A job that starts runs until start + min(run, limit). If its run is
//! longer than its limit it ends at the limit as `Timeout`; a run equal to
//! the limit completes.
//!
//! # Advance reservations (milestone 7)
//!
//! A reservation's nodes are blocked, for every job that does not ask for
//! it, over its window, widened to the resolution for the backfill
//! policies (start rounded down, end up). A job that asks for it runs only
//! on its nodes (and its partition's), starts no earlier than its start,
//! and must end, by its limit, no later than its end, exactly: "The job
//! must be contained completely within the named reservation"
//! (`reservations.html`). Its start and its end are wakes.

use std::collections::{BTreeMap, BTreeSet};

use crate::Time;
use crate::cluster::{Admitted, Refusal, admit};
use crate::config::{Algorithm, Config, Policy};
use crate::event::{Event, EventQueue, Kind};
use crate::model::{Cluster, Job, Reservation};
use crate::priority::{self, Assoc, Factors};
use crate::profile::{Block, Profile};

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Submitted (or to be submitted at its submit time), not started.
    Pending,
    Running,
    /// Ended within its limit.
    Completed,
    /// Ended at its limit, its run unfinished.
    Timeout,
}

/// What the simulator knows of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRecord {
    pub job: Job,
    /// The limit it runs under (see [`admit`]).
    pub limit: Time,
    pub state: State,
    pub start: Option<Time>,
    pub end: Option<Time>,
    /// The nodes it runs on, from its start; empty before.
    pub nodes: Vec<usize>,
    /// Cores it holds, over all its nodes, from its start; 0 before.
    pub cores: u64,
    /// While it waits: the start of the reservation it holds now, if any.
    pub planned: Option<Time>,
    /// The nodes of that reservation.
    pub planned_nodes: Vec<usize>,
    /// The start of the first reservation it was ever given.
    pub first_planned: Option<Time>,
}

/// Why an advance reservation is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResvError {
    /// Its end is not after its start, or it has no nodes.
    Empty,
    /// A node index the cluster does not have.
    UnknownNode(usize),
    /// It starts before now.
    Past,
    /// A reservation of that name exists.
    Duplicate(String),
    /// It shares a node and some time with this reservation.
    Overlaps(String),
    /// This running job may still be on one of its nodes when it starts
    /// (its limit ends after the start).
    Busy(u64),
}

#[derive(Clone, Debug)]
struct Entry {
    record: JobRecord,
    admitted: Admitted,
    /// Index into the reservations, if it asks for one.
    resv: Option<usize>,
}

/// The simulator.
#[derive(Clone, Debug)]
pub struct Sim {
    cluster: Cluster,
    config: Config,
    now: Time,
    events: EventQueue,
    jobs: BTreeMap<u64, Entry>,
    waiting: BTreeSet<u64>,
    running: BTreeSet<u64>,
    resvs: Vec<Reservation>,
    usage: BTreeMap<Assoc, f64>,
    fresh: BTreeMap<Assoc, f64>,
    last_calc: Time,
    passes: Vec<Time>,
    /// The wakes queued at kept reservations' starts.
    wakes: BTreeSet<Time>,
}

impl Sim {
    /// A simulation of `cluster` under `config`, at time 0, with nothing
    /// submitted.
    pub fn new(cluster: Cluster, config: Config) -> Sim {
        Sim {
            cluster,
            config,
            now: 0,
            events: EventQueue::new(),
            jobs: BTreeMap::new(),
            waiting: BTreeSet::new(),
            running: BTreeSet::new(),
            resvs: Vec::new(),
            usage: BTreeMap::new(),
            fresh: BTreeMap::new(),
            last_calc: 0,
            passes: Vec::new(),
            wakes: BTreeSet::new(),
        }
    }

    pub fn now(&self) -> Time {
        self.now
    }

    pub fn cluster(&self) -> &Cluster {
        &self.cluster
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Hands `job` to the simulator, to arrive at its submit time. Refused
    /// as [`admit`] says, and also when its id was used already, its submit
    /// time is before now, its association is not in a fair-share tree
    /// that has accounts (milestone 6), or its reservation does not exist,
    /// is not for its account, or is shorter than its limit (milestone 7).
    /// A refused job leaves no record.
    pub fn submit(&mut self, job: Job) -> Result<(), Refusal> {
        if self.jobs.contains_key(&job.id) {
            return Err(Refusal::DuplicateId(job.id));
        }
        if job.submit < self.now {
            return Err(Refusal::Late {
                submit: job.submit,
                now: self.now,
            });
        }
        let mut admitted = admit(&self.cluster, &job)?;
        let accounts = &self.config.priority.accounts;
        if !accounts.is_empty()
            && !accounts
                .iter()
                .any(|a| a.name == job.account && a.users.iter().any(|(u, _)| *u == job.user))
        {
            return Err(Refusal::NoAssociation {
                account: job.account.clone(),
                user: job.user.clone(),
            });
        }
        let resv = match &job.reservation {
            None => None,
            Some(name) => {
                let at = self
                    .resvs
                    .iter()
                    .position(|r| r.name == *name)
                    .ok_or_else(|| Refusal::NoSuchReservation(name.clone()))?;
                let r = &self.resvs[at];
                if !r.accounts.contains(&job.account) {
                    return Err(Refusal::NotPermitted(name.clone()));
                }
                if admitted.limit > r.end - r.start {
                    return Err(Refusal::OutlastsReservation(name.clone()));
                }
                admitted.eligible.retain(|n| r.nodes.contains(n));
                if admitted.eligible.len() < job.nodes as usize {
                    return Err(Refusal::TooBig {
                        asked: job.nodes,
                        eligible: admitted.eligible.len(),
                    });
                }
                Some(at)
            }
        };
        self.events.push(Event {
            time: job.submit,
            kind: Kind::Submit,
            job: job.id,
        });
        let record = JobRecord {
            limit: admitted.limit,
            job,
            state: State::Pending,
            start: None,
            end: None,
            nodes: Vec::new(),
            cores: 0,
            planned: None,
            planned_nodes: Vec::new(),
            first_planned: None,
        };
        self.jobs.insert(
            record.job.id,
            Entry {
                record,
                admitted,
                resv,
            },
        );
        Ok(())
    }

    /// Adds an advance reservation, refused as [`ResvError`] says. Its
    /// start and end become wakes.
    pub fn reserve(&mut self, resv: Reservation) -> Result<(), ResvError> {
        if resv.end <= resv.start || resv.nodes.is_empty() {
            return Err(ResvError::Empty);
        }
        if let Some(&n) = resv.nodes.iter().find(|&&n| n >= self.cluster.nodes.len()) {
            return Err(ResvError::UnknownNode(n));
        }
        if resv.start < self.now {
            return Err(ResvError::Past);
        }
        for other in &self.resvs {
            if other.name == resv.name {
                return Err(ResvError::Duplicate(resv.name));
            }
            if other.start < resv.end
                && other.end > resv.start
                && other.nodes.iter().any(|n| resv.nodes.contains(n))
            {
                return Err(ResvError::Overlaps(other.name.clone()));
            }
        }
        for id in &self.running {
            let r = &self.jobs[id].record;
            let ends = r.start.unwrap_or(0) + r.limit;
            if ends > resv.start && r.nodes.iter().any(|n| resv.nodes.contains(n)) {
                return Err(ResvError::Busy(*id));
            }
        }
        // Its start and end, and the same widened to the resolution, so that
        // a pass runs when its nodes change hands.
        let res = self.resolution();
        let times = [
            resv.start / res * res,
            resv.start,
            resv.end,
            resv.end.div_ceil(res) * res,
        ];
        for time in times.into_iter().filter(|&t| t >= self.now) {
            self.events.push(Event {
                time,
                kind: Kind::Wake,
                job: 0,
            });
        }
        self.resvs.push(resv);
        Ok(())
    }

    /// The next instant at which something happens, if any.
    fn next_instant(&self) -> Option<Time> {
        let after = |period: Time| (self.now / period + 1) * period;
        let mut next = self.events.peek_time();
        let interval = self.config.bf_interval;
        if interval > 0 && !self.waiting.is_empty() {
            next = Some(next.map_or(after(interval), |t| t.min(after(interval))));
        }
        if self.fair_share_on() {
            let calc = after(self.config.priority.calc_period);
            next = Some(next.map_or(calc, |t| t.min(calc)));
        }
        next
    }

    fn fair_share_on(&self) -> bool {
        !self.config.priority.accounts.is_empty() && self.config.priority.calc_period > 0
    }

    /// Moves to the next instant and does what is due there (see the
    /// module's documentation). Returns that instant, or `None` (and does
    /// nothing) if nothing is left to happen.
    pub fn step(&mut self) -> Option<Time> {
        let t = self.next_instant()?;
        self.now = t;
        let mut happened = false;
        while self.events.peek_time() == Some(t) {
            let Some(event) = self.events.pop() else {
                break;
            };
            happened = true;
            match event.kind {
                Kind::Finish => self.finish(event.job),
                Kind::Wake => {}
                Kind::Submit => {
                    self.waiting.insert(event.job);
                }
            }
        }
        if self.fair_share_on() && t % self.config.priority.calc_period == 0 {
            self.calc();
        }
        let tick = self.config.bf_interval > 0 && t % self.config.bf_interval == 0;
        if (happened || tick) && !self.waiting.is_empty() {
            self.pass();
        }
        Some(t)
    }

    /// Does everything due up to and including `t`, then sets the time
    /// to `t` (if it is later than now).
    pub fn run_until(&mut self, t: Time) {
        while self.next_instant().is_some_and(|next| next <= t) {
            self.step();
        }
        self.now = self.now.max(t);
    }

    /// Runs until no event is left and no job runs. The cluster then stays
    /// as it is, and the last pass tested the first `bf_max_job_test` jobs
    /// and every job holding a kept reservation: a job still waiting then
    /// waits for good.
    pub fn run(&mut self) {
        while !self.events.is_empty() || !self.running.is_empty() {
            self.step();
        }
    }

    pub fn job(&self, id: u64) -> Option<&JobRecord> {
        self.jobs.get(&id).map(|e| &e.record)
    }

    /// Every job's record, by id.
    pub fn records(&self) -> Vec<&JobRecord> {
        self.jobs.values().map(|e| &e.record).collect()
    }

    /// The instants at which a pass ran, in order.
    pub fn passes(&self) -> &[Time] {
        &self.passes
    }

    /// The waiting jobs (arrived, not started) in queue order, now.
    pub fn queue(&self) -> Vec<u64> {
        let fair = self.fair_share();
        let mut keyed: Vec<(bool, u32, Time, u64)> = self
            .waiting
            .iter()
            .map(|&id| {
                let e = &self.jobs[&id];
                let p = priority::priority(
                    &self.factors_with(id, &fair),
                    &self.config.priority.weights,
                );
                (e.resv.is_none(), u32::MAX - p, e.record.job.submit, id)
            })
            .collect();
        keyed.sort_unstable();
        keyed.into_iter().map(|k| k.3).collect()
    }

    /// The decayed usage of an association, in core-seconds, as of the
    /// last `PriorityCalcPeriod`.
    pub fn usage(&self, account: &str, user: &str) -> f64 {
        self.usage
            .get(&(account.to_owned(), user.to_owned()))
            .copied()
            .unwrap_or(0.0)
    }

    /// The fair-share factor of an association, now.
    pub fn fairshare(&self, account: &str, user: &str) -> f64 {
        self.fair_share()
            .get(&(account.to_owned(), user.to_owned()))
            .copied()
            .unwrap_or(0.0)
    }

    /// The factors of a job that has arrived and not started, now.
    pub fn factors(&self, id: u64) -> Option<Factors> {
        self.waiting
            .contains(&id)
            .then(|| self.factors_with(id, &self.fair_share()))
    }

    /// The priority of a job that has arrived and not started, now.
    pub fn priority(&self, id: u64) -> Option<u32> {
        self.factors(id)
            .map(|f| priority::priority(&f, &self.config.priority.weights))
    }

    fn fair_share(&self) -> BTreeMap<Assoc, f64> {
        let p = &self.config.priority;
        match p.algorithm {
            Algorithm::FairTree => priority::fair_tree(&p.accounts, &self.usage),
            Algorithm::Classic => priority::classic(&p.accounts, &self.usage),
        }
    }

    fn factors_with(&self, id: u64, fair: &BTreeMap<Assoc, f64>) -> Factors {
        let e = &self.jobs[&id];
        let job = &e.record.job;
        let nodes = &self.cluster.nodes;
        let cores: u64 = e.admitted.eligible[..job.nodes as usize]
            .iter()
            .map(|&n| u64::from(e.admitted.ask.take_on(&nodes[n]).cores))
            .sum();
        let max_factor = self.cluster.partitions.iter().map(|p| p.job_factor).max();
        Factors {
            age: priority::age_factor(self.now - job.submit, self.config.priority.max_age),
            fairshare: fair
                .get(&(job.account.clone(), job.user.clone()))
                .copied()
                .unwrap_or(0.0),
            job_size: priority::size_factor(
                u64::from(job.nodes),
                cores,
                nodes.len() as u64,
                self.cluster.total_cores(),
            ),
            partition: priority::partition_factor(
                self.cluster.partitions[e.admitted.partition].job_factor,
                max_factor.unwrap_or(0),
            ),
        }
    }

    /// Charges the core-seconds a job used since the last calc.
    fn charge(&mut self, id: u64, until: Time) {
        let r = &self.jobs[&id].record;
        let from = r.start.unwrap_or(until).max(self.last_calc);
        let used = r.cores as f64 * until.saturating_sub(from) as f64;
        let key = (r.job.account.clone(), r.job.user.clone());
        *self.fresh.entry(key).or_insert(0.0) += used;
    }

    /// The charge and decay at a `PriorityCalcPeriod`: every association's
    /// usage becomes (usage + what was used since the last calc) decayed
    /// over the time since then.
    fn calc(&mut self) {
        let ids: Vec<u64> = self.running.iter().copied().collect();
        for id in ids {
            self.charge(id, self.now);
        }
        let elapsed = self.now - self.last_calc;
        let half_life = self.config.priority.half_life;
        let mut keys: BTreeSet<Assoc> = self.usage.keys().cloned().collect();
        keys.extend(self.fresh.keys().cloned());
        for key in keys {
            let fresh = self.fresh.remove(&key).unwrap_or(0.0);
            let old = self.usage.get(&key).copied().unwrap_or(0.0);
            self.usage
                .insert(key, priority::decay(old + fresh, elapsed, half_life));
        }
        self.last_calc = self.now;
    }

    fn finish(&mut self, id: u64) {
        if self.fair_share_on() {
            self.charge(id, self.now);
        }
        self.running.remove(&id);
        let r = &mut self.jobs.get_mut(&id).expect("a finishing job").record;
        r.end = Some(self.now);
        r.state = if r.job.run > r.limit {
            State::Timeout
        } else {
            State::Completed
        };
    }

    /// The resolution this pass plans at: 1 for `Fcfs`.
    fn resolution(&self) -> Time {
        match self.config.policy {
            Policy::Fcfs => 1,
            _ => self.config.bf_resolution.max(1),
        }
    }

    /// Inserts or removes a job's hold on its nodes over [from, r(from +
    /// limit)).
    fn hold(&self, profile: &mut Profile, id: u64, from: Time, nodes: &[usize], add: bool) {
        let e = &self.jobs[&id];
        let to = profile.round(from + e.record.limit);
        for &n in nodes {
            let take = e.admitted.ask.take_on(&self.cluster.nodes[n]);
            if add {
                profile.insert(from, to, n, take);
            } else {
                profile.remove(from, to, n, take);
            }
        }
    }

    fn pass(&mut self) {
        self.passes.push(self.now);
        let policy = self.config.policy;
        let now = self.now;
        let mut profile = Profile::new(&self.cluster.nodes, now, self.resolution());
        for &id in &self.running {
            let r = &self.jobs[&id].record;
            let start = r.start.unwrap_or(now);
            self.hold(&mut profile, id, start, &r.nodes, true);
        }
        let blocks: Vec<Block> = self
            .resvs
            .iter()
            .map(|r| {
                let res = self.resolution();
                Block {
                    from: r.start / res * res,
                    to: profile.round(r.end),
                    nodes: r.nodes.clone(),
                }
            })
            .collect();
        let order = self.queue();
        for &id in &order {
            let r = &self.jobs[&id].record;
            match (policy, r.planned) {
                (Policy::Conservative, Some(t)) => {
                    self.hold(&mut profile, id, t, &r.planned_nodes, true);
                }
                _ => self.unplan(id),
            }
        }
        let latest = match policy {
            Policy::Fcfs => now,
            _ => now + self.config.bf_window * 60,
        };
        // Partitions closed by FCFS, and partitions where EASY has made its
        // reservation.
        let mut closed: BTreeSet<usize> = BTreeSet::new();
        let mut reserved: BTreeSet<usize> = BTreeSet::new();
        for (k, &id) in order.iter().enumerate() {
            let e = &self.jobs[&id];
            // Past the depth only a job that holds a kept reservation is
            // tested (only `Conservative` keeps them).
            if policy != Policy::Fcfs
                && k >= self.config.bf_max_job_test
                && e.record.planned.is_none()
            {
                continue;
            }
            let part = e.admitted.partition;
            if closed.contains(&part) {
                continue;
            }
            if let Some(t) = e.record.planned {
                let nodes = e.record.planned_nodes.clone();
                self.hold(&mut profile, id, t, &nodes, false);
                self.unplan(id);
            }
            let e = &self.jobs[&id];
            let (after, own) = match e.resv {
                Some(at) => (now.max(self.resvs[at].start), Some(at)),
                None => (now, None),
            };
            let others: Vec<Block> = blocks
                .iter()
                .enumerate()
                .filter(|&(i, _)| Some(i) != own)
                .map(|(_, b)| b.clone())
                .collect();
            let found = profile
                .earliest(
                    &e.admitted.ask,
                    e.record.limit,
                    &e.admitted.eligible,
                    after,
                    latest,
                    &others,
                )
                .filter(|(t, _)| own.is_none_or(|at| t + e.record.limit <= self.resvs[at].end));
            match found {
                Some((t, nodes)) if t == now => {
                    self.hold(&mut profile, id, now, &nodes, true);
                    self.start(id, nodes);
                }
                _ if policy == Policy::Fcfs => {
                    if own.is_none() {
                        closed.insert(part);
                    }
                }
                // EASY: only the first job of a partition that cannot start
                // may hold a reservation, whether or not it gets one.
                _ if policy == Policy::Easy && !reserved.insert(part) => {}
                Some((t, nodes)) => {
                    self.hold(&mut profile, id, t, &nodes, true);
                    let r = &mut self.jobs.get_mut(&id).expect("a waiting job").record;
                    r.planned = Some(t);
                    r.planned_nodes = nodes;
                    r.first_planned.get_or_insert(t);
                    if policy == Policy::Conservative && self.wakes.insert(t) {
                        self.events.push(Event {
                            time: t,
                            kind: Kind::Wake,
                            job: 0,
                        });
                    }
                }
                None => {}
            }
        }
    }

    /// Forgets a job's reservation.
    fn unplan(&mut self, id: u64) {
        let r = &mut self.jobs.get_mut(&id).expect("a waiting job").record;
        r.planned = None;
        r.planned_nodes.clear();
    }

    fn start(&mut self, id: u64, nodes: Vec<usize>) {
        let now = self.now;
        self.waiting.remove(&id);
        self.running.insert(id);
        let e = self.jobs.get_mut(&id).expect("a waiting job");
        let cores = nodes
            .iter()
            .map(|&n| u64::from(e.admitted.ask.take_on(&self.cluster.nodes[n]).cores))
            .sum();
        let r = &mut e.record;
        r.state = State::Running;
        r.start = Some(now);
        r.nodes = nodes;
        r.cores = cores;
        r.planned = None;
        r.planned_nodes.clear();
        self.events.push(Event {
            time: now + r.job.run.min(r.limit),
            kind: Kind::Finish,
            job: id,
        });
    }
}
