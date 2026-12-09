# Assignments: "Inference serving" (course id `serving`)

Seven lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
parameter name, default and formula yourself against a primary source
of ONE named release, which you look up and name in the lesson:

- vLLM's documentation and source at a named release tag (the engine
  arguments, continuous batching, the block-based key-value cache,
  prefix caching, its metrics); the vLLM paper (Kwon and others, SOSP
  2023) for PagedAttention;
- NVIDIA Triton Inference Server's documentation at a named release
  for dynamic batching (`max_batch_size`, `dynamic_batching`,
  `preferred_batch_size`, `max_queue_delay_microseconds`, queue
  policies, instance groups);
- Hugging Face Text Generation Inference and llama.cpp (a named
  release or commit) where a lesson shows their flags; the GGUF
  documentation in the llama.cpp or ggml repository for quantisation
  types;
- the papers, for what is theirs: "Attention Is All You Need" (the
  attention equations), Orca (Yu and others, OSDI 2022: continuous
  batching under the name iteration-level scheduling), Clipper (Crankshaw
  and others, NSDI 2017: adaptive batching), GPTQ and AWQ (quantisation),
  Dean and Barroso "The Tail at Scale" (CACM 2013);
- a model's own published configuration for every model dimension
  (layers, hidden size, heads, key-value heads, vocabulary, context):
  prefer a European model whose `config.json` is public (a Mistral
  model on Hugging Face) and read the file, do not recall it;
- Kubernetes' documentation at a named version for the Horizontal Pod
  Autoscaler (the formula, the tolerance, the stabilisation window and
  the sync period with their defaults), KEDA's and Knative's
  documentation at named versions for scale to zero;
- for load testing: the documentation of ONE open-loop generator at a
  named release (k6, Vegeta or wrk2) and of Locust, HdrHistogram's
  documentation, and Gil Tene's account of coordinated omission.

Where an outline and a source disagree, the source wins; say so in
your report. GPU throughput and latency numbers are exactly what must
not come from memory: a number is quoted with its source, date and
hardware, or it is a figure's model with stated assumptions, or it is
absent.

This is the course of the stage "Compute at scale" about the other
half of a model's life. He knows ML at the level of using it, and has
called a model behind an HTTP endpoint; he has not run an inference
server. Lean, by id and without re-teaching, on: `parallel.scaling`
and `performance.measuring` (measuring honestly), `rust.threads` and
`rust.futures` (threads, channels, async), `linux.networking`
(sockets), `streaming.backpressure` if that lesson exists under that
name (read `crates/learn-content/src/streaming/mod.rs` and use the
real id) and `performance.precision` (floating point). The course
"GPUs" comes after this one in his route on this branch's order of
writing but before it in the map: you may say "the GPU course shows
why" and no more. After this course he can read a latency histogram
and say what a p99 promises, size a batch and a queue for a latency
target, compute the memory a key-value cache takes for a model and a
context, say what quantising a model buys and costs, design admission
and backpressure, set an autoscaler without oscillation, and run a
load test that does not lie.

## What can be run on this machine, and what cannot

Here: Rust 1.99.1 with the standard library, Python 3 standard
library, 2 shared cores, no GPU. No PyTorch, no vLLM, no Triton, no
llama.cpp, no load generator (k6, Vegeta, wrk, Locust), no Kubernetes,
and nothing may be installed.

- CAN run: small std-Rust or Python programs on 127.0.0.1 (a toy
  server with a sleep or a small matrix product as its "model", an
  open-loop and a closed-loop client, a histogram), queueing
  simulations, the arithmetic of every memory and latency formula.
  Show their real output; timings are "about, on two shared cores".
- CANNOT run (flag NOT RUN, write from the named release's
  documentation, give the learner's commands): every real inference
  server and model, every GPU number, every external load generator,
  every Kubernetes object. For his laptops: the Acers with Nvidia GPUs
  can run `vllm serve <model>` or llama.cpp's `llama-server` with a
  small model; the Mac can run llama.cpp with Metal. Give install
  commands from the projects' own documentation (a Python virtual
  environment and `pip install vllm` on Linux with an Nvidia GPU; `brew
  install llama.cpp` on macOS), a model small enough for a laptop GPU
  (say how you chose it and its licence), and say what he should look
  at in the output, without inventing the output.

Files are `crates/learn-content/src/serving/<file>.rs`; lesson ids are
`serving.<name>` (`Lesson::new("serving", "<name>", ...)`).

The running example is a text-generation service for a Dutch
municipality's help desk: requests arrive at a rate that follows the
office day, each a prompt of some hundreds of tokens and an answer of
some hundreds, served by one model on a small pool of GPUs, with a
target for time to first token and for the whole answer. Give its
numbers as the example's choices, not as anyone's measurements. Use it
where it fits.

## 1. latency.rs · `serving.latency` · prefix `lat-` · "Latency, throughput and the percentiles that matter"

Cover: the two numbers and why they pull apart: latency (one
request's time) and throughput (requests or tokens a second for all);
latency is a distribution: the mean hides the tail, percentiles
(p50, p95, p99, p99.9) and how many requests it takes before a
percentile means anything (the 1 000th-slowest of a million); why the
tail matters more as a page fans out: with n calls each at p99 = t,
the chance that at least one exceeds t is 1 − 0.99ⁿ (Dean and
Barroso: quote their example from the paper); percentiles cannot be
averaged across machines or minutes (show it with two small sets),
histograms can be merged: fixed buckets (Prometheus-style, and the
error a bucket's width causes) against log-linear ones (HdrHistogram:
significant digits and its memory), by their documentation; where
latency comes from: service time against waiting time; utilisation ρ
= λ·s; the single-server queue M/M/1 as the first model: mean time in
system s/(1−ρ), labelled as a model with its assumptions (Poisson
arrivals, exponential service) and why real service is closer to
deterministic for a model on a GPU (M/D/1 waits half as long in the
queue: give the Pollaczek-Khinchine formula and derive the M/D/1
case); the knee: at ρ = 0.5, 0.8, 0.9, 0.95 the multiples of s;
Little's law L = λW with a use; the metrics of a text-generation
service: time to first token (TTFT), time per output token or
inter-token latency, tokens a second per request against per server,
end-to-end time = TTFT + (n−1)·ITL, and which one a user reading a
stream feels; service-level objectives: an SLO as a percentile over a
window with a budget, an SLA as the contract; goodput (throughput of
requests that met their objective) as the number to optimise; closed
against open measurement in one paragraph, because lesson 7 owns it.
Run here: a Python or Rust program that draws service times and
arrival times from a seed, simulates one server and prints mean, p50,
p99 at four utilisations beside the formulas; the two-set example of
averaging percentiles; real output.
Figures, for example: `lat-hist` (1 000 latencies from a model he
shapes with a slow fraction and a slow factor: the histogram, mean and
percentiles; goals: a set whose mean is under 100 ms and p99 over a
second; the percentile at which a stated slow fraction first shows);
`lat-fan` (calls per page and the per-call percentile against the
share of pages that meet a target; goal: the per-call percentile
needed for 99 percent of pages at 30 calls); `lat-queue` (a single
server stepped in time with arrivals he rates: the queue's length and
each request's wait and service, with the formula beside the
simulation; goals: a utilisation at which mean wait equals service
time; double the p99 by raising load 5 points); `lat-merge` (two
servers' latencies: the average of their p99s against the p99 of the
merged histogram, with bucket widths he picks; goal: a case where the
average is wrong by a factor of two).
Calculations: 1 − 0.99ⁿ for stated n; M/M/1 and M/D/1 time at stated
ρ and s; Little's law for a stated queue; end-to-end time from TTFT,
ITL and tokens; requests needed to estimate p99.9 with a stated count
in the tail.
Next: serving several requests in one pass.

## 2. batching.rs · `serving.batching` · prefix `batch-` · "Batching: static, dynamic, continuous"

Cover: why a batch: a forward pass for b inputs costs far less than b
passes, because the accelerator's fixed costs and idle lanes are
shared: the cost model t(b) = t0 + t1·b, labelled a model, with
throughput b/t(b) and its limit 1/t1; static batching (wait for b
requests) and why it is wrong for a service (at low load the first
request waits for ever); dynamic batching: a maximum batch size and a
maximum queue delay, whichever comes first, exactly as Triton's
dynamic batcher documents it (`max_batch_size`, `preferred_batch_size`,
`max_queue_delay_microseconds`, with defaults FROM THE NAMED RELEASE'S
DOCUMENTATION) and as Clipper did it adaptively; the trade: the delay
adds to every request's latency at low load and buys throughput at
high load; the latency of a request = time waiting for the batch to
form + time waiting for the server + t(b); choosing b for a latency
objective: the largest b with t(b) + delay under the budget, then
checking the queue of lesson 1; padding: sequences of different
lengths in one batch are padded to the longest, the wasted share, and
bucketing by length; text generation breaks the picture: a request is
hundreds of forward passes (one per output token) and requests finish
at different steps; a static batch for generation holds finished
sequences' slots idle until the longest ends and makes new arrivals
wait for the whole batch; continuous batching (iteration-level
scheduling, from Orca, as vLLM and TGI do it: cite the pages): after
each decoding step, finished sequences leave and waiting ones join;
what joins is a prefill (the whole prompt in one pass) and how that
pass delays the running sequences' next token; the knobs a real
engine exposes for this (vLLM's engine arguments for the maximum
number of sequences and batched tokens: names and defaults FROM THE
NAMED RELEASE); chunked prefill by name, if that release documents it;
fairness and starvation in one paragraph; batch size against memory
(lesson 3 gives the key-value cache's share).
Run here: a discrete-event simulation in Rust or Python, seeded, of
static against dynamic batching under Poisson arrivals with a stated
t0 and t1: throughput, mean and p99 at three loads; and of static
against continuous batching for generation with output lengths from a
stated distribution: the idle slot-steps of each. Real output,
labelled as the simulation's.
Figures, for example: `batch-dynamic` (arrivals on a time line he
rates, maximum batch and maximum delay as sliders, the model t0 +
t1·b: batches formed, each request's wait, throughput and p99; goals:
meet a stated p99 at a stated load; the delay that is pure loss at a
low load); `batch-curve` (b against latency t(b) and throughput
b/t(b) for the model; goal: the largest b under a stated latency
budget including the delay); `batch-pad` (eight sequences with
lengths he edits, batched as they come against bucketed: padded
tokens as a share; goal: a bucketing with under 10 percent padding);
`batch-continuous` (six generation requests with output lengths,
static against continuous: a grid of slots against decoding steps,
with idle slots marked and each request's finish; goals: the
steps saved by continuous batching for a stated set, predicted; a set
for which the two are equal).
Calculations: throughput and latency at b under stated t0 and t1; the
largest b for a budget; padding waste for stated lengths; slot-steps
idle in a static batch; a request's latency from its three parts.
Next: why generation gets cheaper per token, and what it costs in
memory.

## 3. kvcache.rs · `serving.kvcache` · prefix `kv-` · "The key-value cache in text generation"

Cover: generation is autoregressive: token t+1 needs a pass over
tokens 1..t; in a decoder, attention at position t uses the keys and
values of all earlier positions (the equations FROM "ATTENTION IS ALL
YOU NEED": softmax(QKᵀ/√d_k)V), and with a causal mask the keys and
values of earlier positions do not change when a token is appended;
so keep them: with the cache, a step computes one new position's
query, key and value per layer and attends over the stored ones;
without it a step recomputes everything: per-step work ∝ t² against t
for the attention part, and for n tokens ∝ n³ against n² (count the
operations exactly for a small case and let a test assert them);
prefill against decode: the prompt is processed in one parallel pass
that fills the cache (compute-bound, sets the time to first token),
then each output token is one small pass that reads the whole cache
(memory-bound, sets the inter-token latency): the tie to lesson 1's
metrics; the size, as a formula he can use: bytes = 2 (keys and
values) × layers × key-value heads × head dimension × tokens × bytes
per element × batch, with every dimension READ FROM A NAMED MODEL'S
PUBLISHED `config.json` (a Mistral model: number of layers, hidden
size, attention heads, key-value heads if it uses grouped-query
attention, and say what grouped-query attention does to the formula),
worked for a stated context and batch in half precision; so the cache
and not the weights bounds how many sequences fit: sequences =
(memory − weights) / cache per sequence; how an engine manages that
memory: the naive way reserves the maximum context for every sequence
(internal fragmentation: compute the waste for stated lengths); vLLM's
PagedAttention (FROM THE PAPER AND THE DOCUMENTATION AT THE NAMED
RELEASE): fixed-size blocks of tokens, a block table per sequence,
blocks allocated as the sequence grows: the analogy with virtual
memory's pages (lean on `linux.memory` or the real id of that lesson:
read `crates/learn-content/src/linux/mod.rs`), block size FROM THE
SOURCE; sharing: sequences with the same prefix share its blocks
(a system prompt; several samples from one prompt) with copy-on-write;
prefix caching across requests (the engine's flag at the named
release and what must be identical for a hit: the token ids from the
first token on); what happens when memory runs out: pre-emption of a
sequence by recomputation or swapping, as that release documents it;
what the cache does not help: the first token, and anything that
changes an early token; context length limits and sliding windows in
a paragraph; cached-token pricing at API providers by name only if
you cite a provider's page, as the same mechanism seen from outside.
Run here: a tiny single-head, two-layer decoder in plain Rust or
Python with fixed seeded weights, generating 16 tokens with and
without a cache: identical tokens (asserted), and the count of
multiply-adds of each printed; the size formula evaluated for the
named model. Real output.
Figures, for example: `kv-steps` (a sequence growing token by token:
the attention matrix with cells computed this step against cells
reused, with and without the cache, and running totals; goals: the
step at which the cache has saved ten times the work; the total for
n = 32 predicted); `kv-size` (layers, key-value heads, head dimension,
context, precision and batch as controls, pre-set to the named model:
gibibytes of cache against a stated GPU memory less weights; goals:
the batch that fits at a stated context; the context at which the
cache passes the weights); `kv-blocks` (a pool of blocks and
sequences that grow, finish and fork from a shared prefix: block
tables, reference counts and free blocks by a real allocator; goals:
serve a stated set that contiguous reservation could not; a
copy-on-write on a shared block); `kv-prefix` (requests with a common
system prompt arriving in order: tokens prefilled with and without
prefix caching; goal: the share of prefill saved for a stated mix).
Calculations: operations with and without the cache for n tokens; the
cache's bytes for the named model at stated context and batch;
sequences that fit in stated memory; waste of contiguous reservation
for stated lengths; blocks used by sequences sharing a prefix.
Next: making the model itself smaller.

## 4. quantisation.rs · `serving.quantisation` · prefix `quant-` · "Quantisation and what it costs in quality"

Cover: the weights dominate a model's memory: parameters × bytes each;
half precision as the baseline (lean on `bits.floats` or the real id
of the floating-point lesson of the first course and on
`performance.precision`); quantising to integers: the affine map
q = round(x/s) + z with scale s and zero point z, symmetric against
asymmetric, per tensor against per channel, and the error it adds:
uniform in ±s/2, so a mean squared error of s²/12 (derive it, and
compute it for a stated range and bit width in a test); the range
problem: one outlier stretches s for everyone: clipping, and why
per-channel scales help; post-training quantisation against
quantisation-aware training in a paragraph; weights only against
weights and activations (calibration data for the latter); 8 bits
against 4 bits: where the quality falls off, stated ONLY with a
source (a paper's table with its model and metric, or a model card's
own numbers; if you find no number you can cite, give the mechanism
and say that the cost must be measured per model and task); the
methods he will meet as names on a model page, one honest paragraph
each from its paper: GPTQ (layer by layer, minimising the layer's
output error using second-order information), AWQ (scaling by
activation statistics so that the weights that matter keep precision),
bitsandbytes' 4-bit NF4 and 8-bit loading, GGUF's types as llama.cpp
documents them (what a name such as `Q4_K_M` encodes: from the
llama.cpp documentation or source, cited; and bits a weight as the
honest measure, since block formats store scales too); what
quantisation buys when serving: memory (so a model fits a smaller GPU,
or more cache and a larger batch fit beside it: tie to lesson 3),
memory bandwidth per token for the decode phase (lean on
`performance.bandwidth`: decode reads every weight per token, so
bytes of weights over bandwidth is a floor for the time a token on a
memory-bound machine: derive the bound, label it a bound, and do not
claim a measured speed), and what it does not buy by itself
(arithmetic on integers needs kernels that use them; many 4-bit
formats dequantise to floating point on the fly); how to measure the
cost in quality: perplexity on held-out text, a task benchmark, and a
side-by-side on his own prompts, with the warning that a perplexity
change does not say which answers changed; the key-value cache and
activations usually stay in half precision; distillation and pruning
by name as the other ways to shrink.
Run here: a Rust or Python program that quantises a seeded vector of
weights drawn from a normal distribution to 8 and 4 bits, symmetric,
per tensor and in blocks, and prints the measured mean squared error
beside s²/12, then again with one outlier added; the memory of a
named model's weights at 16, 8 and about 4.5 bits from its published
parameter count. Real output.
Figures, for example: `quant-line` (a number line of weights, bit
width, range and symmetric or asymmetric as controls: the grid of
representable values, each weight's rounded value and the error;
goals: under a stated error with 4 bits by clipping; an outlier that
doubles everyone's error); `quant-error` (bits against the measured
error of a seeded set and s²/12; per tensor against per block; goal:
the bit width at which the error passes a stated share of the
weights' spread); `quant-fit` (a model's parameters and a GPU's
memory: weights at each precision, plus cache per sequence from
lesson 3: sequences that fit; goals: the precision at which a stated
model fits a stated laptop GPU with 8 sequences; the bits a weight of
a stated file size); `quant-floor` (a model, labelled: bytes of
weights and a memory bandwidth against the ceiling on tokens a second
for one sequence in decode; goal: the precision that lifts the
ceiling above a stated rate).
Calculations: q for a stated x, s and z, and back; s for a range and
bit width; s²/12; a model's gigabytes at stated bits a weight; bits a
weight from a file size and parameter count; the bandwidth ceiling on
tokens a second.
Next: what to do when more requests arrive than fit.

## 5. queues.rs · `serving.queues` · prefix `queue-` · "Queues, admission and backpressure"

Cover: a server under more load than it can serve has three choices:
queue, refuse or slow the sender; an unbounded queue is the wrong
default: latency grows without limit, memory follows, and the work
done is for clients that have already given up (the goodput of lesson
1 falls to zero while throughput stays at the maximum); bound the
queue: by length and by time: a request carries a deadline (the
client's timeout, propagated), a request past its deadline is dropped
before it costs a GPU pass, and queue length × service time is the
wait it implies (Little's law again); admission control: refuse
early and cheaply (HTTP 429 with `Retry-After`, 503; gRPC
`RESOURCE_EXHAUSTED`: from the RFC and gRPC's status-code page), on
queue length, on estimated wait, or on tokens in flight for a
generation service (a request's cost is its prompt plus its maximum
output, not 1); rate limiting per client: the token bucket (rate and
burst) and what it guarantees; fairness between tenants in a
paragraph; load shedding policies: newest first (LIFO under overload
serves requests whose clients still wait), priorities; backpressure:
making the sender slow down, by a bounded channel between stages
(lean on `rust.threads` and on the streaming course's lesson on
backpressure by its real id), by TCP's own window (lean on
`linux.networking`), by HTTP/2 flow control, and for a token stream:
a slow reader of a streamed answer holds a batch slot (what an engine
does about it: say only what the named release's documentation says);
retries: a client that retries at once on a 503 turns an overload
into a larger one: exponential back-off with jitter, a retry budget,
and the metastable failure in one paragraph with its paper (Bronson
and others, HotOS 2021) by name; timeouts chosen from percentiles;
cancellation: when a client disconnects, stop generating (how vLLM's
or TGI's server treats a dropped connection, from its documentation
or source at the named release; if you cannot find it, say it is to
be checked); what Triton's queue policy offers (default timeout,
`timeout_action`, maximum queue size, priorities: names FROM THE
DOCUMENTATION); concurrency limits against rate limits, and adaptive
concurrency (AIMD, as in TCP) by name.
Run here: a seeded simulation of an overloaded server with (a) an
unbounded queue, (b) a bounded queue, (c) deadlines, (d) LIFO under
overload: throughput, goodput and p99 of each; a token bucket in
twenty lines with its admitted counts for a stated burst; two std
threads and a `sync_channel` of capacity 4 showing the producer
blocked. Real output.
Figures, for example: `queue-overload` (arrival rate against
capacity over two minutes with a burst he places; policy: unbounded,
bounded, deadline, LIFO: queue length, goodput and the wait of the
last request; goals: a policy with full goodput after the burst ends
within ten seconds; the unbounded queue's recovery time predicted);
`queue-bucket` (a token bucket with rate and burst, arrivals he taps
or a pattern: admitted and refused, and the bucket's level; goals:
admit a burst of exactly the burst size; the long-run admitted rate);
`queue-retry` (clients that retry at once, with back-off, with
back-off and jitter, against a server that recovers at a stated time:
offered load over time; goal: the policy under which the server
recovers); `queue-tokens` (admission by request count against by
tokens for a mix of short and long generation requests and a batch
budget: memory in use and refusals; goal: a mix that overflows under
request counting and fits under token counting).
Calculations: wait implied by a queue length and service time; the
time for a stated backlog to drain at stated rates; requests admitted
by a bucket over a window; load multiplied by r retries; the queue
bound for a latency objective.
Next: adding and removing servers.

## 6. autoscaling.rs · `serving.autoscaling` · prefix `auto-` · "Autoscaling and cold starts"

Cover: load follows the day (the running example), so capacity
should: replicas = load / capacity each, with headroom; the control
loop: measure, compare with a target, act, wait; Kubernetes'
Horizontal Pod Autoscaler as the worked case, EXACTLY from its
documentation at the named version: desiredReplicas =
ceil(currentReplicas × currentMetric / desiredMetric), the tolerance
inside which it does nothing, the sync period, the scale-down
stabilisation window, scaling policies and behaviours, with defaults
and the version they hold for; what to scale on: CPU utilisation is
the wrong signal for a GPU model server (a GPU at 100 percent
utilisation may be at any load, and CPU says little): queue length,
requests in flight per replica, tokens a second, time to first token
(the metrics a named engine exports: vLLM's Prometheus metrics by
their real names at the named release), through custom or external
metrics, or KEDA's scalers (by its documentation); cold starts: the
time from "one more replica" to "serving": a node for the pod (a GPU
node from a cloud's pool: minutes, to be cited or left as "minutes,
measure it"), pulling an image of many gigabytes, loading tens of
gigabytes of weights from disk or object storage into GPU memory
(bytes over the bandwidth of the slowest stage: compute it for a
stated model and stated disk and network rates, labelled as the
example's), warming up; so the autoscaler acts on stale information
and the capacity arrives late: what the queue does meanwhile (lesson
5), and why headroom must cover the cold start: the load that can
arrive in one cold-start time; oscillation: scaling up and down in
turn when the loop is faster than the cold start or the metric is
noisy: stabilisation windows, cool-downs and a scale-down slower than
scale-up; scale to zero: what it saves and the first request's wait
(Knative's or KEDA's activator in a paragraph from its
documentation); keeping models warm: a pool of minimum replicas,
weights on a local disk or in the page cache (lean on `linux.memory`
by its real id), snapshots and faster loading formats (safetensors'
memory mapping, from its documentation) by name; several models on
one GPU by name (multi-model serving, adapters, time slicing and MPS:
the GPU course); predictive scaling from the day's shape in a
paragraph; the cost side: GPU-hours of a fixed fleet against an
autoscaled one for the example's day, with a price only if you cite a
provider's page and date (prefer a European provider such as
Scaleway, OVHcloud or Nebius; otherwise use "c euros an hour" as a
symbol). GPU scheduling on Kubernetes itself (the device plugin, node
pools) belongs to the course "Schedulers": name it only.
Run here: a seeded simulation of the HPA formula against a day-shaped
load with a stated cold start, with and without a stabilisation
window: replicas over time, requests queued, GPU-hours; the
cold-start arithmetic. Real output, labelled as the simulation's.
All Kubernetes YAML and `kubectl` commands: NOT RUN, from the
documentation, kept short.
Figures, for example: `auto-loop` (a load curve he draws from three
shapes, target metric, tolerance, sync period, stabilisation window
and cold start as controls: replicas wanted and ready over time, and
the unmet load; goals: no unmet load on the stated ramp with the
fewest replica-minutes; an oscillation); `auto-formula` (current
replicas and metric against the desired count by the documented
formula, with the tolerance band drawn; goals: the largest metric
that causes no change; a metric that doubles the fleet);
`auto-cold` (the stages of a cold start with sizes and rates he sets:
seconds each and in total, and the load that arrives meanwhile at a
stated growth; goal: bring a stated start under a minute by changing
one stage); `auto-cost` (a day's load: fixed fleet sized for the peak
against autoscaled with a minimum and headroom: GPU-hours and the
share of requests that waited; goal: the minimum replicas that keep
waiting under 1 percent).
Calculations: desiredReplicas for stated values, with the tolerance;
seconds to load stated gigabytes at a stated rate; the headroom
needed for a stated growth and cold start; GPU-hours of two fleets
over the example's day; replicas for a stated load, capacity and
target utilisation.
Next: finding the capacity of one replica.

## 7. loadtest.rs · `serving.loadtest` · prefix `load-` · "Load testing and capacity planning"

Cover: the question a load test answers: the highest rate at which
the service still meets its objective, and what happens beyond it;
closed-loop generators (n users, each sending when the last answer
came: the arrival rate falls as the server slows, so the test is kind
to a slow server) against open-loop (arrivals at a set rate whatever
the server does: what the Internet does); coordinated omission (Gil
Tene's term): a closed-loop or a naively written generator fails to
send, or to time, the requests that would have arrived during a
stall, so the percentiles miss exactly the bad period: work an
example by hand (one 10-second stall in a 100-second run at 100
requests a second: the measured against the true p99), and the two
repairs: send on schedule and measure from the INTENDED send time, or
correct the histogram (HdrHistogram's expected-interval correction,
from its documentation); which tools are which, EACH FROM ITS OWN
DOCUMENTATION AT A NAMED RELEASE: wrk2 (constant throughput and
corrected latency), Vegeta (constant rate), k6 (closed-loop executors
and the open-loop `constant-arrival-rate` and `ramping-arrival-rate`),
Locust (users, closed-loop by default); for language models: the
units are tokens, and a test must fix the distribution of prompt and
output lengths (a test with short prompts flatters the server), draw
them from logged traffic or a stated distribution, and report TTFT,
inter-token latency and end-to-end percentiles and tokens a second
against concurrency or rate; tools by name with their pages (the
benchmark scripts vLLM ships at the named release; GenAI-Perf or its
successor in NVIDIA's documentation; say what each measures and do
not show output); the shape of a test: warm-up, steps or a ramp, a
hold long enough for the percentile you report (the count from lesson
1), a soak for leaks, a spike for the queue and the autoscaler; the
generator itself as the bottleneck (its own CPU, connections and
clock: how to tell); the throughput-latency curve and its knee; from
the curve to a plan: the capacity of one replica at the objective,
the peak rate with its growth, headroom for a failed replica (N+1)
and for the cold start (lesson 6): replicas = ceil(peak / (capacity ×
target utilisation)) + spare; the Universal Scalability Law by name
with its paper if you fit a curve, otherwise leave it out; testing in
production: shadow traffic and canaries by name; reporting honestly:
hardware, model, precision, engine version and flags, the length
distributions, open or closed loop, the date (lean on
`parallel.scaling`'s checklist).
Run here: a toy server in std Rust or Python on 127.0.0.1 (a fixed
service time with one injected stall) and two clients written for the
lesson, closed-loop and open-loop measuring from intended send time:
the two sets of percentiles from the same run, real output; the
hand example computed in a test.
Figures, for example: `load-omission` (a time line of intended sends
and a server stall he places and sizes; closed-loop, open-loop and
corrected measurement: the recorded latencies and the p99 of each;
goals: a stall the closed-loop test does not see at p99; the true p99
predicted); `load-curve` (offered rate against throughput and p99 for
a model server with a stated capacity and queue policy from lesson 5;
he sweeps the rate; goals: the highest rate meeting a stated
objective; the rate at which throughput stops rising); `load-mix`
(prompt and output length distributions against tokens a second and
TTFT under the cost model of lesson 2, labelled a model; goal: two
mixes with the same request rate and a twofold difference in GPU
time); `load-plan` (peak rate, capacity a replica, target
utilisation, spare for failure and cold start: replicas and the
utilisation on a normal day; goals: a plan that survives one replica
lost at peak; the cheapest that does).
Calculations: the measured and the true p99 of the stall example;
requests a closed-loop test sends with n users at a stated latency;
replicas for a stated peak; the duration a hold needs for a
percentile; GPU-seconds a request from token counts under a stated
model.
Next: the lab, where he load-tests a server of his own.

## Lab. lab.rs · `serving.lab` · "Serve, batch, overload, measure"

(Follow `brief-lab-data.md`.) Material: `learn/labs/serving/`, a
crate outside the workspace with no dependencies (std only) and a
README.

Part one, std Rust on 127.0.0.1, every command run here by you with
real output (two shared cores: say so), machine-specific parts
neutralised: (1) `toy-server`: a small HTTP/1.1 server whose "model"
has a service time t0 + t1·b (a sleep or a fixed amount of
arithmetic), with flags for the maximum batch, the maximum delay, the
queue bound and deadlines; he reads it, starts it and sends one
request with `curl`; (2) `loadgen closed` with n users: the
percentiles; then `loadgen open` at a rate: the percentiles; he
predicts which is larger past the knee and why; (3) a stall injected
by a flag: the closed-loop report against the open-loop one
(coordinated omission seen); (4) batching off against on at a low
and a high rate: he predicts which loses at each; (5) overload with
an unbounded queue: latency over time; then with the bound and
deadlines: the 429s counted and the goodput; (6) the knee: a rate
sweep into a CSV, and the highest rate meeting an objective he is
given; (7) `kvsim`: the lab's tiny decoder generating with and
without the cache, with operation counts, and the size formula for a
model he looks up himself on its model page.

Part two, on his own machines, NOT RUN here, from the documentation
of named releases, no output shown that was not seen: (8) on an Acer
with an Nvidia GPU: a Python virtual environment, `pip install vllm`,
`vllm serve` with a small openly licensed model (say how to choose
one that fits his GPU's memory using lesson 4's arithmetic), one
request to the OpenAI-compatible endpoint with `curl`, and the
`/metrics` page: find the queue and time-to-first-token metrics by
the names the documentation gives; on the Mac instead: `brew install
llama.cpp` and `llama-server` with a GGUF file; (9) an open-loop test
against it with a generator he installs (the one the lesson named, at
its release), at three rates, with fixed prompt and output lengths;
(10) the same at two values of the engine's maximum concurrent
sequences, and what moved; (11) optional: a 4-bit against an 8-bit
file of the same model in llama.cpp: memory, tokens a second as the
server prints it, and five of his own prompts side by side. Say in a
text step which parts were run when the lab was written and which
were not.
Next: the build.

## Build. build.rs · "A batching inference server"

(Follow `brief-build-data.md`.) Starter `learn/builds/batch-server/`,
reference `learn/builds/.reference/batch-server/`, build id `serve`.
Standard library only, no `unsafe`. An inference server for a small
deterministic text-generation model that the starter GIVES (a
two-layer, single-head decoder over a tiny vocabulary with seeded
fixed weights, in plain Rust with `f32`, complete and tested: the
model is not the subject, and the README says it generates nonsense
by design). Time is a trait (`Clock`) with a real and a virtual
implementation, so that every scheduling test is deterministic. About
seven milestones:
1. a latency histogram: log-linear buckets with a stated relative
   error, record, merge, percentile; tests against exact percentiles
   of known sets and for merging; record-with-expected-interval
   (the coordinated-omission correction of lesson 7);
2. the key-value cache: generation through the given model with a
   cache he writes, token for token equal to the given cache-free
   forward pass, with the operation counts lesson 3 predicts asserted;
3. a paged cache: fixed-size blocks, a block table per sequence,
   allocate on growth, free on finish, fork with shared prefix blocks
   and copy-on-write; tests on exhaustion, reuse and reference counts;
4. the queue: bounded, with deadlines and admission by tokens;
   typed refusals; expired requests never reach the model; FIFO, with
   LIFO under overload as a stretch;
5. the dynamic batcher: maximum batch and maximum delay over the
   virtual clock; tests fix exactly which requests form which batch
   at which instant for stated arrivals;
6. continuous batching: a scheduler that, each decoding step, retires
   finished sequences, admits waiting ones while blocks remain, runs
   a prefill for the new and one decode step for the rest; tests
   assert the per-step batch composition for stated requests, that
   every sequence's tokens equal a solo run's, and no starvation;
7. the server and the load test: a small HTTP/1.1 front (one POST
   route and a metrics route) over `std::net` on 127.0.0.1 with a
   worker thread owning the model, and an open-loop load generator
   binary that sends on schedule, measures from intended send time and
   prints percentiles from his histogram; the tests cover the protocol
   and the arithmetic, not timings.
Measures (he predicts first): the throughput-latency curve of his
server with batching off and on; p99 with and without the
coordinated-omission correction around an injected stall; slot-steps
saved by continuous against static batching on a stated mix; blocks
in use against contiguous reservation on the same mix. Numbers from
this machine are "two shared cores" and never a claim about a GPU.
