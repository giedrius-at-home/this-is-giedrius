//! GIVEN: the driver that runs a whole cluster in virtual time. You do not
//! write this module.
//!
//! A [`Cluster`] is one metadata server ([`Mds`]), one storage server
//! ([`Storage`]) for each target with its own [`Disk`], and clients
//! ([`Client`]), joined by a [`Network`]. Your code is the servers' and
//! the client's; this module moves the frames between them and the time.
//!
//! **Operations.** [`Cluster::submit`] gives a client an [`Op`]; each
//! client runs its operations one at a time, in the order given, and all
//! clients at once. [`Cluster::call`] submits one and runs the cluster
//! until it is done; [`Cluster::run`] runs until nothing is left to do.
//! Every finished operation is in [`Cluster::log`], with the virtual times
//! it started and finished.
//!
//! **A batch.** When a client's `start` or `resume` gives
//! [`Step::Send`], every request of the batch is encoded with your
//! [`encode`] and sent at once. At its server it is decoded with your
//! [`decode`] and handled: the metadata server takes one request at a time,
//! each costing [`ClusterConfig::mds_op`], so it completes at most one in
//! `mds_op` (50 000 a second by default); a storage server answers when
//! its `handle` says, which is when its disk is done. The reply goes back
//! over the network, and when every request of the batch has its reply
//! the client's `resume` is called with them, in order.
//!
//! **Damage.** With [`ClusterConfig::damage`] above zero, each frame sent
//! has that chance of one bit flipped on the way. Your `decode` must refuse
//! it; the frame is then sent again by the same machine, as a link layer
//! would. A damaged frame that decodes anyway is counted in
//! [`Stats::missed`] and delivered as it decoded: the tests ask for none.
//!
//! **Failures.** [`Fault::Drop`] powers a target's server off: it answers
//! nothing more, its disk loses every write that was not done
//! ([`Disk::crash`]), and the management service marks it
//! [`TargetState::Offline`]. Every request to it that has no reply yet,
//! and every request sent to it while it is offline, is answered
//! [`Reply::Unavailable`] after [`ClusterConfig::detect`]: the time a
//! heartbeat takes to miss. [`Fault::Restore`] powers it on again with its
//! disk as it was, and [`Fault::Replace`] with a new, blank disk
//! ([`Disk::wipe`]). Either way its server starts again with
//! [`Storage::back`], which serves no object until a rebuild confirms it;
//! the target comes back [`TargetState::Syncing`], and the driver gives
//! client [`ClusterConfig::repair_client`] an [`Op::Rebuild`] of it. The
//! metadata server and the clients do not fail.
//!
//! **Resyncs.** When the rebuild of a target ends, the target becomes
//! [`TargetState::Online`], whatever it lost: its server serves every
//! object the rebuild confirmed, and answers `Unavailable` for the others.
//! Which copy is newest is decided by the rebuild from the versions the
//! copies hold and the metadata server witnessed, not by the driver: the
//! driver keeps no clock of who was up when. A target whose last rebuild
//! left files unconfirmed ([`crate::client::Rebuilt::lost`] above 0) is
//! given a rebuild again whenever another target comes back, and whenever
//! another's rebuild ends having confirmed more than before: the newest
//! copy it waited for may be in reach. One whose last rebuild lost
//! nothing has its disk marked whole again ([`Disk::label`]), which only
//! saves remembering each object: a disk that lost files still vouches
//! for every object a rebuild confirmed on it ([`Disk::vouch`]). A rebuild
//! asked for while one of the same target runs (it went down and came
//! back) runs after it.
//!
//! Nothing here reads a clock or a random number not drawn from the seed,
//! so a run is the same on every machine.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use crate::client::{Answer, Client, Op, Reply, Step, TargetState};
use crate::disk::{Disk, DiskConfig};
use crate::mds::Mds;
use crate::network::{Addr, NetConfig, Network};
use crate::rng::Rng;
use crate::storage::Storage;
use crate::time::Time;
use crate::wire::{FsError, Msg, decode, encode};

/// The cluster's size and speeds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClusterConfig {
    /// Storage servers, one target each, numbered from 0.
    pub targets: u16,
    /// Clients, numbered from 0.
    pub clients: u16,
    pub net: NetConfig,
    pub disk: DiskConfig,
    /// The metadata server's time for one request.
    pub mds_op: Duration,
    /// The time from a server going down to the requests waiting on it
    /// being answered `Unavailable`.
    pub detect: Duration,
    /// The chance that a frame has one bit flipped on the way.
    pub damage: f64,
    /// The seed of the generator that decides the damage.
    pub seed: u64,
    /// The client that runs the rebuild of a target that comes back.
    pub repair_client: u16,
    /// A run that processes more events than this panics: an operation
    /// that never ends.
    pub max_events: u64,
}

impl Default for ClusterConfig {
    /// Eight targets and four clients; the network's and the disk's own
    /// defaults; 20 µs a metadata request (50 000 a second, the rate of the
    /// lesson on parallel filesystems); 1 ms to notice a failure; no damage.
    fn default() -> ClusterConfig {
        ClusterConfig {
            targets: 8,
            clients: 4,
            net: NetConfig::default(),
            disk: DiskConfig::default(),
            mds_op: Duration::from_micros(20),
            detect: Duration::from_millis(1),
            damage: 0.0,
            seed: 1,
            repair_client: 0,
            max_events: 20_000_000,
        }
    }
}

/// Something that happens to a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Power off.
    Drop(u16),
    /// Power on, with the disk as it was; then a rebuild.
    Restore(u16),
    /// A new, empty disk, powered on; then a rebuild.
    Replace(u16),
    /// Each pair of neighbouring blocks of an object on the target's disk
    /// trade places at this one moment, each keeping its CRC and version,
    /// so that no block's CRC can catch it. The target stays up.
    Misdirect(u16),
}

/// Which operation.
pub type OpId = u64;

/// An operation that is over.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub id: OpId,
    pub client: u16,
    /// [`Op::name`].
    pub op: &'static str,
    pub started: Time,
    pub finished: Time,
    pub result: Result<Answer, FsError>,
}

/// What the driver saw on the wire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Requests sent, by message name ([`Msg::name`]), resends not counted.
    pub requests: BTreeMap<&'static str, u64>,
    /// Frames sent, resends included.
    pub frames: u64,
    pub client_to_storage: u64,
    pub storage_to_client: u64,
    pub client_to_mds: u64,
    pub mds_to_client: u64,
    /// Requests the metadata server handled.
    pub mds_ops: u64,
    /// Frames damaged on the way.
    pub damaged: u64,
    /// Damaged frames your decode refused, and that were sent again.
    pub caught: u64,
    /// Damaged frames your decode let through.
    pub missed: u64,
    /// Replies of [`Reply::Unavailable`].
    pub unavailable: u64,
}

impl Stats {
    /// Every byte every card sent, frames sent again included.
    pub fn network_bytes(&self) -> u64 {
        self.client_to_storage + self.storage_to_client + self.client_to_mds + self.mds_to_client
    }

    /// Requests sent of one kind.
    pub fn sent(&self, name: &str) -> u64 {
        self.requests.get(name).copied().unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
enum Event {
    Start(u16),
    Request {
        client: u16,
        batch: u64,
        slot: usize,
        to: Addr,
        frame: Vec<u8>,
        incarnation: u64,
        flip: Option<u64>,
    },
    Reply {
        client: u16,
        batch: u64,
        slot: usize,
        from: Addr,
        frame: Vec<u8>,
        incarnation: u64,
        flip: Option<u64>,
    },
    Unavailable {
        client: u16,
        batch: u64,
        slot: usize,
    },
    Fault(Fault),
}

#[derive(Clone, Debug)]
struct Running {
    id: OpId,
    op: &'static str,
    started: Time,
    batch: u64,
    dest: Vec<Addr>,
    replies: Vec<Option<Reply>>,
    doomed: Vec<bool>,
    missing: usize,
}

#[derive(Clone, Debug)]
struct Slot {
    client: Client,
    queue: VecDeque<(OpId, Op)>,
    running: Option<Running>,
    batches: u64,
}

/// A whole cluster in virtual time.
#[derive(Clone, Debug)]
pub struct Cluster {
    config: ClusterConfig,
    now: Time,
    seq: u64,
    events: BTreeMap<(Time, u64), Event>,
    net: Network,
    mds: Mds,
    mds_free: Time,
    storages: Vec<Storage>,
    disks: Vec<Disk>,
    states: Vec<TargetState>,
    incarnations: Vec<u64>,
    slots: Vec<Slot>,
    next_op: OpId,
    done: BTreeMap<OpId, usize>,
    log: Vec<Finished>,
    syncs: BTreeMap<OpId, u16>,
    /// Whether each target is to be rebuilt again once its rebuild ends.
    again: Vec<bool>,
    /// The files each target's last rebuild left unconfirmed.
    lost: Vec<u64>,
    /// Faults to apply once so many operations have finished.
    after_ops: Vec<(usize, Fault)>,
    rng: Rng,
    stats: Stats,
    processed: u64,
}

impl Cluster {
    pub fn new(config: ClusterConfig) -> Cluster {
        let targets = usize::from(config.targets);
        Cluster {
            config,
            now: Time::ZERO,
            seq: 0,
            events: BTreeMap::new(),
            net: Network::new(config.net, config.targets, config.clients),
            mds: Mds::new(config.targets),
            mds_free: Time::ZERO,
            storages: (0..config.targets).map(Storage::new).collect(),
            disks: vec![Disk::new(config.disk); targets],
            states: vec![TargetState::Online; targets],
            incarnations: vec![0; targets],
            slots: (0..config.clients)
                .map(|c| Slot {
                    client: Client::new(c),
                    queue: VecDeque::new(),
                    running: None,
                    batches: 0,
                })
                .collect(),
            next_op: 0,
            done: BTreeMap::new(),
            log: Vec::new(),
            syncs: BTreeMap::new(),
            again: vec![false; targets],
            lost: vec![0; targets],
            after_ops: Vec::new(),
            rng: Rng::new(config.seed),
            stats: Stats::default(),
            processed: 0,
        }
    }

    pub fn config(&self) -> &ClusterConfig {
        &self.config
    }

    /// The virtual time now.
    pub fn now(&self) -> Time {
        self.now
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    pub fn mds(&self) -> &Mds {
        &self.mds
    }

    pub fn client(&self, client: u16) -> &Client {
        &self.slots[usize::from(client)].client
    }

    pub fn disk(&self, target: u16) -> &Disk {
        &self.disks[usize::from(target)]
    }

    /// The disk, to damage it.
    pub fn disk_mut(&mut self, target: u16) -> &mut Disk {
        &mut self.disks[usize::from(target)]
    }

    pub fn state(&self, target: u16) -> TargetState {
        self.states[usize::from(target)]
    }

    /// A target's storage server.
    pub fn storage(&self, target: u16) -> &Storage {
        &self.storages[usize::from(target)]
    }

    /// Whether a rebuild of a target is running or waiting.
    pub fn rebuilding(&self, target: u16) -> bool {
        self.syncs.values().any(|&t| t == target)
    }

    /// The files a target's last rebuild left unconfirmed.
    pub fn lost(&self, target: u16) -> u64 {
        self.lost[usize::from(target)]
    }

    /// The events processed so far.
    pub fn processed(&self) -> u64 {
        self.processed
    }

    /// Whether nothing is left to do.
    pub fn idle(&self) -> bool {
        self.events.is_empty()
    }

    /// Every operation finished, in the order they finished.
    pub fn log(&self) -> &[Finished] {
        &self.log
    }

    /// An operation, if it is over.
    pub fn finished(&self, id: OpId) -> Option<&Finished> {
        self.done.get(&id).map(|&i| &self.log[i])
    }

    fn schedule(&mut self, at: Time, event: Event) {
        self.seq += 1;
        self.events.insert((at.max(self.now), self.seq), event);
    }

    /// Gives a client an operation, to run after those it has.
    pub fn submit(&mut self, client: u16, op: Op) -> OpId {
        assert!(client < self.config.clients, "there is no client {client}");
        let id = self.next_op;
        self.next_op += 1;
        let slot = &mut self.slots[usize::from(client)];
        slot.queue.push_back((id, op));
        if slot.running.is_none() && slot.queue.len() == 1 {
            self.schedule(self.now, Event::Start(client));
        }
        id
    }

    /// Submits an operation and runs the cluster until it is over.
    ///
    /// # Panics
    ///
    /// If the cluster has nothing left to do and the operation is not over.
    pub fn call(&mut self, client: u16, op: Op) -> Result<Answer, FsError> {
        let name = op.name();
        let id = self.submit(client, op);
        loop {
            if let Some(finished) = self.finished(id) {
                return finished.result.clone();
            }
            assert!(
                self.step(),
                "the cluster stopped with a {name} of client {client} unfinished"
            );
        }
    }

    /// Something happens to a target now.
    pub fn fault(&mut self, fault: Fault) {
        self.apply(fault);
    }

    /// Something happens to a target at a time to come.
    pub fn fault_at(&mut self, at: Time, fault: Fault) {
        self.schedule(at, Event::Fault(fault));
    }

    /// Something happens to a target as soon as `ops` operations in all
    /// have finished ([`Cluster::log`] holds that many): between two
    /// operations of a run that this test cannot step through.
    pub fn fault_after_ops(&mut self, ops: usize, fault: Fault) {
        self.after_ops.push((ops, fault));
    }

    /// Runs until nothing is left to do.
    pub fn run(&mut self) {
        while self.step() {}
    }

    /// Runs until nothing is left to do or the next event is after `until`.
    pub fn run_until(&mut self, until: Time) {
        while self
            .events
            .first_key_value()
            .is_some_and(|((at, _), _)| *at <= until)
        {
            self.step();
        }
        self.now = self.now.max(until);
    }

    /// Processes the next event; false if there is none.
    ///
    /// # Panics
    ///
    /// After [`ClusterConfig::max_events`] events.
    pub fn step(&mut self) -> bool {
        let Some(((at, _), event)) = self.events.pop_first() else {
            return false;
        };
        self.now = at;
        self.processed += 1;
        assert!(
            self.processed <= self.config.max_events,
            "{} events processed: an operation that never ends?",
            self.processed
        );
        match event {
            Event::Start(client) => self.start_next(client),
            Event::Request {
                client,
                batch,
                slot,
                to,
                frame,
                incarnation,
                flip,
            } => self.arrive(client, batch, slot, to, frame, incarnation, flip),
            Event::Reply {
                client,
                batch,
                slot,
                from,
                frame,
                incarnation,
                flip,
            } => {
                if let Addr::Storage(t) = from
                    && self.incarnations[usize::from(t)] != incarnation
                {
                    return true; // lost with the server that sent it
                }
                if !self.waiting(client, batch, slot) {
                    return true;
                }
                match self.receive(&frame, flip) {
                    Some(msg) => self.fill(client, slot, Reply::Msg(msg)),
                    None => {
                        self.send_reply(client, batch, slot, from, frame, self.now, incarnation)
                    }
                }
            }
            Event::Unavailable {
                client,
                batch,
                slot,
            } => {
                if self.waiting(client, batch, slot) {
                    self.stats.unavailable += 1;
                    self.fill(client, slot, Reply::Unavailable);
                }
            }
            Event::Fault(fault) => self.apply(fault),
        }
        true
    }

    fn waiting(&self, client: u16, batch: u64, slot: usize) -> bool {
        self.slots[usize::from(client)]
            .running
            .as_ref()
            .is_some_and(|r| r.batch == batch && r.replies[slot].is_none())
    }

    /// A frame as it arrives, decoded; `None` if it was damaged and your
    /// decode refused it.
    fn receive(&mut self, frame: &[u8], flip: Option<u64>) -> Option<Msg> {
        match flip {
            None => Some(
                decode(frame)
                    .unwrap_or_else(|e| panic!("a frame your encode made does not decode: {e}")),
            ),
            Some(bit) => {
                let mut bad = frame.to_vec();
                bad[(bit / 8) as usize] ^= 1 << (bit % 8);
                match decode(&bad) {
                    Err(_) => {
                        self.stats.caught += 1;
                        None
                    }
                    Ok(msg) => {
                        self.stats.missed += 1;
                        Some(msg)
                    }
                }
            }
        }
    }

    /// Whether to flip a bit of a frame of `len` bytes, and which.
    fn roll(&mut self, len: usize) -> Option<u64> {
        if self.config.damage > 0.0 && len > 0 && self.rng.chance(self.config.damage) {
            self.stats.damaged += 1;
            Some(self.rng.below(len as u64 * 8))
        } else {
            None
        }
    }

    fn start_next(&mut self, client: u16) {
        let slot = &mut self.slots[usize::from(client)];
        if slot.running.is_some() {
            return;
        }
        let Some((id, op)) = slot.queue.pop_front() else {
            return;
        };
        let name = op.name();
        let step = slot.client.start(op, &self.states);
        self.take_step(client, id, name, self.now, step);
    }

    fn take_step(&mut self, client: u16, id: OpId, op: &'static str, started: Time, step: Step) {
        match step {
            Step::Done(result) => {
                self.slots[usize::from(client)].running = None;
                if let Some(target) = self.syncs.remove(&id) {
                    self.synced(target, &result);
                }
                self.done.insert(id, self.log.len());
                self.log.push(Finished {
                    id,
                    client,
                    op,
                    started,
                    finished: self.now,
                    result,
                });
                self.schedule(self.now, Event::Start(client));
                let ops = self.log.len();
                let due: Vec<Fault> = self
                    .after_ops
                    .iter()
                    .filter(|(n, _)| *n == ops)
                    .map(|(_, f)| *f)
                    .collect();
                for fault in due {
                    self.apply(fault);
                }
            }
            Step::Send(requests) => {
                assert!(
                    !requests.is_empty(),
                    "Step::Send with no requests: give Step::Done instead"
                );
                let slot = &mut self.slots[usize::from(client)];
                slot.batches += 1;
                let batch = slot.batches;
                slot.running = Some(Running {
                    id,
                    op,
                    started,
                    batch,
                    dest: requests.iter().map(|r| r.to).collect(),
                    replies: vec![None; requests.len()],
                    doomed: vec![false; requests.len()],
                    missing: requests.len(),
                });
                for (i, request) in requests.into_iter().enumerate() {
                    *self.stats.requests.entry(request.msg.name()).or_default() += 1;
                    self.send_request(client, batch, i, request.to, encode(&request.msg), self.now);
                }
            }
        }
    }

    fn send_request(
        &mut self,
        client: u16,
        batch: u64,
        slot: usize,
        to: Addr,
        frame: Vec<u8>,
        at: Time,
    ) {
        let incarnation = match to {
            Addr::Mds => 0,
            Addr::Storage(t) => {
                assert!(t < self.config.targets, "there is no target {t}");
                if self.states[usize::from(t)] == TargetState::Offline {
                    self.doom(client, slot);
                    return;
                }
                self.incarnations[usize::from(t)]
            }
            Addr::Client(_) => panic!("a client sends requests to servers only"),
        };
        let arrives = self.net.transmit(Addr::Client(client), to, frame.len(), at);
        self.stats.frames += 1;
        match to {
            Addr::Mds => self.stats.client_to_mds += frame.len() as u64,
            _ => self.stats.client_to_storage += frame.len() as u64,
        }
        let flip = self.roll(frame.len());
        self.schedule(
            arrives,
            Event::Request {
                client,
                batch,
                slot,
                to,
                frame,
                incarnation,
                flip,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn send_reply(
        &mut self,
        client: u16,
        batch: u64,
        slot: usize,
        from: Addr,
        frame: Vec<u8>,
        at: Time,
        incarnation: u64,
    ) {
        let arrives = self
            .net
            .transmit(from, Addr::Client(client), frame.len(), at);
        self.stats.frames += 1;
        match from {
            Addr::Mds => self.stats.mds_to_client += frame.len() as u64,
            _ => self.stats.storage_to_client += frame.len() as u64,
        }
        let flip = self.roll(frame.len());
        self.schedule(
            arrives,
            Event::Reply {
                client,
                batch,
                slot,
                from,
                frame,
                incarnation,
                flip,
            },
        );
    }

    /// A request answered `Unavailable` once the failure is noticed.
    fn doom(&mut self, client: u16, slot: usize) {
        let Some(running) = self.slots[usize::from(client)].running.as_mut() else {
            return;
        };
        if running.doomed[slot] || running.replies[slot].is_some() {
            return;
        }
        running.doomed[slot] = true;
        let batch = running.batch;
        self.schedule(
            self.now + self.config.detect,
            Event::Unavailable {
                client,
                batch,
                slot,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn arrive(
        &mut self,
        client: u16,
        batch: u64,
        slot: usize,
        to: Addr,
        frame: Vec<u8>,
        incarnation: u64,
        flip: Option<u64>,
    ) {
        if let Addr::Storage(t) = to {
            let t = usize::from(t);
            if self.states[t] == TargetState::Offline || self.incarnations[t] != incarnation {
                return; // lost; the client hears `Unavailable`
            }
        }
        let Some(msg) = self.receive(&frame, flip) else {
            // Sent again by the client.
            self.send_request(client, batch, slot, to, frame, self.now);
            return;
        };
        let (reply, ready) = match to {
            Addr::Mds => {
                self.stats.mds_ops += 1;
                let done = self.now.max(self.mds_free) + self.config.mds_op;
                self.mds_free = done;
                (self.mds.handle(msg), done)
            }
            Addr::Storage(t) => {
                let t = usize::from(t);
                let (reply, ready) = self.storages[t].handle(msg, self.now, &mut self.disks[t]);
                (reply, ready.max(self.now))
            }
            Addr::Client(_) => unreachable!("checked when sent"),
        };
        self.send_reply(client, batch, slot, to, encode(&reply), ready, incarnation);
    }

    fn fill(&mut self, client: u16, slot: usize, reply: Reply) {
        let c = usize::from(client);
        let running = self.slots[c].running.as_mut().expect("a batch is waiting");
        running.replies[slot] = Some(reply);
        running.missing -= 1;
        if running.missing > 0 {
            return;
        }
        let running = self.slots[c].running.take().expect("a batch is waiting");
        let replies = running
            .replies
            .into_iter()
            .map(|r| r.expect("every reply is in"))
            .collect();
        let step = self.slots[c].client.resume(replies, &self.states);
        self.take_step(client, running.id, running.op, running.started, step);
    }

    fn apply(&mut self, fault: Fault) {
        match fault {
            Fault::Drop(t) => self.drop_target(t),
            Fault::Restore(t) => self.restore(t),
            Fault::Replace(t) => {
                self.drop_target(t);
                self.disks[usize::from(t)].wipe();
                self.restore(t);
            }
            Fault::Misdirect(t) => self.disks[usize::from(t)].misdirect(),
        }
    }

    fn drop_target(&mut self, target: u16) {
        let t = usize::from(target);
        if self.states[t] == TargetState::Offline {
            return;
        }
        self.states[t] = TargetState::Offline;
        self.incarnations[t] += 1;
        self.disks[t].crash(self.now);
        // Every request waiting on it is answered `Unavailable`.
        let mut waiting = Vec::new();
        for (c, slot) in self.slots.iter().enumerate() {
            if let Some(running) = &slot.running {
                for (i, dest) in running.dest.iter().enumerate() {
                    if *dest == Addr::Storage(target) && running.replies[i].is_none() {
                        waiting.push((c as u16, i));
                    }
                }
            }
        }
        for (client, slot) in waiting {
            self.doom(client, slot);
        }
    }

    fn restore(&mut self, target: u16) {
        let t = usize::from(target);
        if self.states[t] != TargetState::Offline {
            return;
        }
        self.storages[t] = Storage::back(target, self.disks[t].blank());
        self.states[t] = TargetState::Syncing;
        self.resync(target);
        self.retry_others(target);
    }

    /// Gives the repair client a rebuild of `target`, or, if one is
    /// running, another after it.
    fn resync(&mut self, target: u16) {
        if self.rebuilding(target) {
            self.again[usize::from(target)] = true;
            return;
        }
        let id = self.submit(self.config.repair_client, Op::Rebuild { target });
        self.syncs.insert(id, target);
    }

    /// Every other target that is up and lost files is rebuilt again.
    fn retry_others(&mut self, target: u16) {
        for u in 0..self.config.targets {
            let i = usize::from(u);
            if u != target && self.states[i] != TargetState::Offline && self.lost[i] > 0 {
                self.resync(u);
            }
        }
    }

    /// A rebuild of `target` is over.
    fn synced(&mut self, target: u16, result: &Result<Answer, FsError>) {
        let t = usize::from(target);
        if self.states[t] == TargetState::Offline {
            self.again[t] = false;
            return; // it went down while it was rebuilt
        }
        if std::mem::take(&mut self.again[t]) {
            self.resync(target);
            return;
        }
        let lost = match result {
            Ok(Answer::Rebuilt(r)) => r.lost,
            _ => u64::MAX,
        };
        let more = self.states[t] == TargetState::Syncing || lost < self.lost[t];
        self.states[t] = TargetState::Online;
        self.lost[t] = lost;
        if lost == 0 {
            self.disks[t].label();
        }
        if more {
            self.retry_others(target);
        }
    }
}
