//! Milestone 6: continuous batching.
//!
//! A static batch of generation requests holds every slot until its
//! longest answer ends; a finished answer's slot sits idle. Continuous
//! batching, Orca's iteration-level scheduling in the lesson *Batching:
//! static, dynamic, continuous*, decides the batch again at every
//! decoding step: finished sequences leave, waiting ones join while
//! blocks remain, the new ones run their prefill and the rest one decode
//! step, all in the same step. The cache is the paged pool of milestone
//! 3, and the waiting room the queue of milestone 4.
//!
//! **A step**, by [`Scheduler::step`], in this order:
//!
//! 1. **Expire.** Waiting requests past their deadline are set aside and
//!    reported; they never reach the model.
//! 2. **Room for the running.** Each running sequence will decode one
//!    token, and may need a block for it ([`BlockPool::blocks_to_grow`]).
//!    While the pool has fewer free blocks than they need together, the
//!    sequence admitted **last** is **preempted**: its blocks are freed,
//!    and it goes to the front of the waiting line, keeping the tokens it
//!    has generated. That is vLLM's rule (`self.running[-1]`) in the
//!    lesson *The key-value cache in text generation*.
//! 3. **Admit.** Unless a sequence was preempted in this step: while
//!    fewer than `max_seqs` run, take the next waiting one (preempted
//!    ones first, in the order they were admitted, then the queue's
//!    [`Queue::peek`]) if the blocks its prefill needs are free after the
//!    running ones' needs. Stop at the first that does not fit: a later,
//!    smaller request never jumps it, so none starves. In
//!    [`Mode::Static`] admit only when nothing runs, and then up to
//!    `max_seqs`: a static batch.
//! 4. **Compute.** One decode for every running sequence, in the order
//!    they were admitted, of its latest token; then one prefill for every
//!    admitted one, in the order admitted, of its prompt (and, for a
//!    preempted one, the tokens it had generated: recomputed, as vLLM
//!    does). Each gives one new token, greedily.
//! 5. **Retire.** A sequence with `max_new` tokens is finished: its blocks
//!    are freed and it is reported.
//!
//! A request of `max_new` tokens takes `max_new` steps when it never
//! waits: one prefill and `max_new` − 1 decodes. Its tokens are a solo
//! run's, to the bit, however it was batched, preempted and recomputed.

use std::collections::VecDeque;

use crate::model::{MAX_CONTEXT, Macs, Model, Token, greedy};
use crate::paged::{BlockPool, BlockTable, decode_paged, prefill_paged};
use crate::queue::{Queue, Refusal, Request};

/// When waiting sequences may join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Only when nothing runs: a batch runs until its last answer ends.
    Static,
    /// At every step.
    Continuous,
}

/// The scheduler's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchedConfig {
    pub mode: Mode,
    /// The most sequences in a step: the slots.
    pub max_seqs: usize,
}

/// A request with all its tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub request: Request,
    /// The `max_new` tokens generated.
    pub tokens: Vec<Token>,
    /// The step that gave the last of them.
    pub step: u64,
}

/// What one step did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// The step's number, counting from 1 the steps that computed
    /// anything; 0 when this one computed nothing.
    pub number: u64,
    /// The sequences prefilled, in the order admitted.
    pub prefill: Vec<u64>,
    /// The sequences decoded, in the order they were admitted.
    pub decode: Vec<u64>,
    /// Each sequence's new token: the decoded first, then the prefilled.
    pub tokens: Vec<(u64, Token)>,
    /// The sequences preempted, in the order they were preempted.
    pub preempted: Vec<u64>,
    /// The waiting requests that expired.
    pub expired: Vec<Request>,
    /// The sequences that finished, in the order they were admitted.
    pub finished: Vec<Finished>,
    /// The blocks in use after computing, before retiring.
    pub blocks_used: usize,
}

impl Step {
    /// The sequences that computed a token.
    pub fn computed(&self) -> usize {
        self.prefill.len() + self.decode.len()
    }
}

/// A batch decided again at every step, over a paged pool and a queue.
#[derive(Debug)]
pub struct Scheduler {
    config: SchedConfig,
    pool: BlockPool,
    queue: Queue,
    running: Vec<Seq>,
    preempted: VecDeque<Seq>,
    steps: u64,
}

/// A sequence: its request, its blocks and its tokens so far.
#[derive(Debug)]
struct Seq {
    request: Request,
    table: BlockTable,
    tokens: Vec<Token>,
}

impl Seq {
    /// What a prefill of it runs: the prompt and any tokens generated.
    fn context(&self) -> Vec<Token> {
        let mut all = self.request.prompt.clone();
        all.extend(&self.tokens);
        all
    }
}

impl Scheduler {
    /// A scheduler with nothing running.
    ///
    /// # Panics
    ///
    /// When `max_seqs` is 0.
    pub fn new(config: SchedConfig, pool: BlockPool, queue: Queue) -> Scheduler {
        assert!(config.max_seqs > 0, "a scheduler with no slots");
        Scheduler {
            config,
            pool,
            queue,
            running: Vec::new(),
            preempted: VecDeque::new(),
            steps: 0,
        }
    }

    /// Lets `request` in at `now`, or refuses it, checked in this order:
    /// [`Refusal::Invalid`] for an empty prompt or a `max_new` of 0, as
    /// the queue checks it; then [`Refusal::TooLarge`] when its tokens
    /// are more than the pool's slots or [`MAX_CONTEXT`], the smaller (it
    /// could never run); then the queue's rules, in their order.
    pub fn submit(&mut self, request: Request, now: u64) -> Result<(), Refusal> {
        let limit = MAX_CONTEXT.min(self.pool.capacity() * self.pool.block_size());
        let tokens = request.tokens();
        if tokens > limit && !request.prompt.is_empty() && request.max_new > 0 {
            return Err(Refusal::TooLarge { tokens, limit });
        }
        self.queue.push(request, now)
    }

    /// One step at `now`, by the five rules above.
    pub fn step(&mut self, model: &Model, now: u64, macs: &mut Macs) -> Step {
        let mut step = Step::default();
        self.queue.expire(now);

        // Room for the running: preempt the last admitted until it fits.
        let need = loop {
            let need: usize = self
                .running
                .iter()
                .map(|s| self.pool.blocks_to_grow(&s.table, 1))
                .sum();
            if need <= self.pool.free_blocks() {
                break need;
            }
            let mut victim = self.running.pop().expect("a need with no one running");
            self.pool.free(&mut victim.table);
            step.preempted.push(victim.request.id);
            self.preempted.push_front(victim);
        };

        // Admit.
        let mut admitted = Vec::new();
        let may_admit = match self.config.mode {
            Mode::Continuous => true,
            Mode::Static => self.running.is_empty(),
        };
        if step.preempted.is_empty() && may_admit {
            let mut free = self.pool.free_blocks() - need;
            while self.running.len() + admitted.len() < self.config.max_seqs {
                let tokens = if let Some(seq) = self.preempted.front() {
                    seq.request.prompt.len() + seq.tokens.len()
                } else if let Some(request) = self.queue.peek(now) {
                    request.prompt.len()
                } else {
                    break;
                };
                let blocks = self.pool.blocks_for(tokens);
                if blocks > free {
                    break;
                }
                free -= blocks;
                let seq = match self.preempted.pop_front() {
                    Some(seq) => seq,
                    None => Seq {
                        request: self.queue.pop(now).expect("the request peeked at"),
                        table: BlockTable::new(),
                        tokens: Vec::new(),
                    },
                };
                admitted.push(seq);
            }
        }
        step.expired = self.queue.take_expired();

        // Compute: decodes, then prefills.
        for seq in &mut self.running {
            let last = *seq.tokens.last().expect("a running sequence has a token");
            let logits = decode_paged(model, &mut self.pool, &mut seq.table, last, macs)
                .expect("the blocks were counted");
            let token = greedy(&logits);
            seq.tokens.push(token);
            step.decode.push(seq.request.id);
            step.tokens.push((seq.request.id, token));
        }
        for mut seq in admitted {
            let context = seq.context();
            let logits = prefill_paged(model, &mut self.pool, &mut seq.table, &context, macs)
                .expect("the blocks were counted");
            let token = greedy(&logits);
            seq.tokens.push(token);
            step.prefill.push(seq.request.id);
            step.tokens.push((seq.request.id, token));
            self.running.push(seq);
        }
        step.blocks_used = self.pool.used_blocks();
        if step.computed() > 0 {
            self.steps += 1;
            step.number = self.steps;
        }

        // Retire.
        let mut still = Vec::with_capacity(self.running.len());
        for mut seq in self.running.drain(..) {
            if seq.tokens.len() == seq.request.max_new {
                self.pool.free(&mut seq.table);
                step.finished.push(Finished {
                    request: seq.request,
                    tokens: seq.tokens,
                    step: step.number,
                });
            } else {
                still.push(seq);
            }
        }
        self.running = still;
        step
    }

    /// Whether nothing runs, nothing was preempted and nothing waits.
    pub fn is_idle(&self) -> bool {
        self.running.is_empty() && self.preempted.is_empty() && self.queue.is_empty()
    }

    /// The running sequences, in the order they were admitted.
    pub fn running(&self) -> Vec<u64> {
        self.running.iter().map(|s| s.request.id).collect()
    }

    /// The sequences waiting: preempted ones and the queue's.
    pub fn waiting(&self) -> usize {
        self.preempted.len() + self.queue.len()
    }

    /// The pool.
    pub fn pool(&self) -> &BlockPool {
        &self.pool
    }

    /// The steps that computed anything so far.
    pub fn steps(&self) -> u64 {
        self.steps
    }
}
