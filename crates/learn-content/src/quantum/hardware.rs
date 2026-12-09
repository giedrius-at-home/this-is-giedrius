//! Lesson 6 of the quantum course: the kinds of qubit a computing centre
//! is offered, how to read a data sheet, a first estimate of whether a
//! circuit runs, what a machine asks of the hall, how a centre puts a
//! quantum processor beside a supercomputer, and which machines Europe
//! hosts.
//!
//! Its figures: a circuit's width and depth against three data sheets, with
//! the product of the fidelities and the gate time against T2*; logical
//! qubits and a code distance turned into physical qubits, systems, floor
//! area and power beside a rack of GPU servers; a variational job's wall
//! time split into QPU, waiting and classical parts at IT4Innovations'
//! published accounting; and a queue of hybrid and classical jobs on the
//! node that drives a QPU which calibrates at set times.
//!
//! Sources, all read on 9 December 2026: the EuroHPC JU's page "Our quantum
//! computers" and its press releases of 4 October 2022, 22 October 2024,
//! 23 June 2025, 23 September 2025, 13 November 2025, 12 February 2026,
//! 14 April 2026, 28 May 2026, 11 June 2026, 25 June 2026 and 23 July 2026,
//! and its tender page for the Euro-SSQ quantum computer; SURF's news of
//! 12 September 2025 and its page on quantum computing; Quantum Inspire's
//! pages on its backends, the transmons and the QX emulator, and the
//! documentation of qiskit-quantuminspire 0.18.6; IQM's page on IQM
//! Radiance; AQT's page on IBEX Q1; Pasqal's documentation of its QPUs
//! (updated 1 December 2026) and its page for HPC centres; Bluefors' page
//! on the XLD dilution refrigerator; NVIDIA's page on DGX B200; the
//! technical specification for the LUMI-Q quantum computer (VSB-TUO for the
//! EuroHPC JU, 4 July 2023); IT4Innovations' documentation of VLQ (access
//! and consumption guide); CSC's documentation of quantum jobs from LUMI
//! (19 November 2026) and of VTT Q50 (5 November 2026); Jülich's page on
//! JUNIQ's systems (24 August 2026); Cross, Bishop, Sheldon, Nation and
//! Gambetta, arXiv:1811.12926 (Physical Review A 100, 032328, 2019).
//! Every probability, count and time the lesson states is computed in the
//! tests.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![hardware()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "qhw-run" => Box::new(Run::new(spec)),
        "qhw-hall" => Box::new(Hall::new(spec)),
        "qhw-hybrid" => Box::new(Hybrid::new(spec)),
        "qhw-sched" => Box::new(Sched::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn hardware() -> Lesson {
    Lesson::new(
        "quantum",
        "hardware",
        "Quantum hardware in a computing centre",
        35,
    )
    .summary("Read a quantum processor's data sheet, estimate from its fidelities and times whether a circuit will run, say what the machine asks of the hall in floor, power, cooling and calm, split a hybrid job's wall time into its parts, schedule around calibration, and say which machines Europe's centres host as of December 2026.")
    .text(
        r"
*What quantum computers may be good for, and what not* ended with **error correction**: a logical qubit made of hundreds of physical ones, and estimates for machines of a million physical qubits that nobody has built. This lesson is about the machines that do exist, and about the people who run them: the computing centres that buy a quantum processor, put it in a hall beside a supercomputer and give users a queue to it.

Everything here that names a machine, a centre or a status was read on the operator's own page on 9 December 2026, and is given **as of December 2026**. This field moves by the month: read it as a snapshot with a date on it, and check the page again before you rely on it.
",
    )
    .text(
        r"
**Europe's machines.** The EuroHPC Joint Undertaking (the JU), which buys Europe's shared supercomputers, chose six sites to host its first quantum computers on 4 October 2022: IT4Innovations (Czechia), LRZ (Germany), BSC (Spain), GENCI with CEA (France), CINECA (Italy) and PCSS in Poznań (Poland). Two more followed in October 2024: SURF in the Netherlands and LuxProvide in Luxembourg. By the JU's own press releases, as of December 2026:

- **Piast-Q**, PCSS, Poznań: trapped ions, by AQT (Innsbruck), 20 physical qubits. Inaugurated 23 June 2025.
- **VLQ**, IT4Innovations, Ostrava: superconducting, by IQM (Finland), 24 physical qubits in a star around a central resonator, coupled with the supercomputer Karolina. Inaugurated 23 September 2025.
- **Jade** at Jülich and **Ruby** at CEA's TGCC near Paris: neutral atoms, by Pasqal (France), each 'capable of controlling more than 100 qubits' by the press release (100 on Pasqal's documentation and the JU's overview page), from the JU-funded project HPCQS. Inaugurated 13 November 2025.
- **Euro-Q-Exa**, LRZ, Munich: superconducting, by IQM, 54 physical qubits, an upgrade to 150 planned for the end of 2026 (a quote on the same page says early 2027). Inaugurated 12 February 2026.
- **Lucy**, TGCC, Bruyères-le-Châtel: photonic, Quandela's MOSAIQ-12, up to 12 physical qubits. Inaugurated 14 April 2026.
- **EuroQCS-Spain**, BSC, Barcelona: an analogue machine for quantum annealing, by Qilimanjaro, 10 physical qubits. Inaugurated 28 May 2026, then in final calibration.
- **SOL**, CINECA, Bologna: neutral atoms, by Pasqal, at least 140 qubits in analogue mode, coupled with Leonardo. Inaugurated 11 June 2026, calibrating, with users expected by autumn.
- **Netherlands**: a machine of semiconductor **spin qubits**, at least 16 physical qubits, to be hosted by SURF at Amsterdam Science Park and integrated with Snellius. The JU's tender closed on 24 October 2025; its page names no supplier. Tender closed, no award published, not installed.
- **Luxembourg**: MeluXina-Q, at least 10 spin qubits, to be hosted by LuxProvide beside MeluXina. Tender launched 23 July 2026, closing 1 September 2026.

On 25 June 2026 the JU opened a pilot call for access, free of charge, with monthly cut-offs; the first, on 1 August 2026, offered Euro-Q-Exa, Lucy, Piast-Q and VLQ. Beside these, Jülich's own JUNIQ lists one system as open for applications: JUPSI, a D-Wave Advantage2 annealer.
",
    )
    .multi(
        "europe",
        "Which of these hold, by the operators' pages as of December 2026?",
        &[
            "The EuroHPC machine for the Netherlands will use semiconductor spin qubits and be hosted by SURF",
            "The Dutch EuroHPC machine is running at Amsterdam Science Park",
            "Two of the inaugurated EuroHPC machines use neutral atoms from Pasqal at a single site",
            "Euro-Q-Exa in Munich and VLQ in Ostrava are superconducting machines from IQM",
            "EuroQCS-Spain runs gate-based circuits on 10 qubits",
            "Piast-Q in Poznań is a trapped-ion machine",
        ],
        &[0, 3, 5],
        "The JU's pages give SURF as host, Amsterdam Science Park as place and spin qubits as technology, and its tender page lists the procurement as closed, with no supplier named: a procurement, not a machine. Saying 'running' turns a plan into a fact, the mistake this lesson asks you never to make.

Jade and Ruby are both Pasqal's, but at two sites, Jülich and TGCC; SOL at CINECA is a third. EuroQCS-Spain is, in the JU's words, an analogue quantum computer for quantum annealing routines: it does not run circuits of gates at all.",
    )
    .hint("For each, find the line of the list above and read its status word and its technology.")
    .text(
        r"
**The kinds of qubit**, each with numbers from a named page:

- **Superconducting circuits** (IQM, the Tuna chips of QuTech): a qubit is a small circuit on a chip, cooled in a **dilution refrigerator**. Bluefors, a maker of them, gives a base temperature below 10 mK (10 mK guaranteed) for its XLD1000sl and more than 30 µW of cooling at 20 mK. IQM's page on IQM Radiance gives typical median fidelities of 99.9% for a one-qubit gate and 99.3% for its two-qubit CZ gate, with typical durations of 40 ns and 60 ns. Each qubit talks only to its neighbours on the chip: a square lattice on Radiance, a star on VLQ.
- **Trapped ions** (AQT): charged atoms held in a vacuum by electric fields and driven by lasers. AQT's IBEX Q1 has 12 fully connected qubits, any pair can share a gate, at 99.97% for one qubit and 98.7% for two, and runs more than 20 000 circuits an hour, depending on depth: slow beside a chip, at room temperature, in two standard 19-inch racks. Its page gives no coherence time and no gate duration.
- **Neutral atoms** (Pasqal): atoms held in a pattern by focused laser beams, **optical tweezers**. Pasqal's documentation lists its machines in analogue mode, up to 100 atoms on Orion Beta and 200 on Orion Gamma, at most 500 shots a job and sequences of at most 6 000 ns. Its page for HPC centres says they need no dilution refrigerator.
- **Spins in silicon**, the Delft speciality: one electron's spin in a quantum dot, on a chip much like a transistor's. The JU's Dutch tender asks for at least 16 qubits, an average two-qubit fidelity of 99.0% and a relaxation time of at least 100 µs. Quantum Inspire's own spin processor, Spin-2+, is listed as taken offline.
- **Photons** (Quandela's Lucy): qubits carried by single photons through linear optics, up to 12.
- **Annealers** (EuroQCS-Spain, D-Wave's JUPSI) are a different kind of machine: they do not run a circuit of gates, they let a system of qubits settle towards the low-energy states of a problem you encode in its couplings. Nothing in the previous lessons runs on one.
",
    )
    .choice(
        "kinds",
        "Your centre is offered a machine whose data sheet says: 12 qubits, any pair can interact, room temperature, two 19-inch racks, under 2 kW. Which kind is it most likely to be?",
        &[
            "Trapped ions",
            "Superconducting circuits",
            "A quantum annealer",
            "Spins in silicon",
        ],
        0,
        "It is AQT's IBEX Q1, read off its page: 12 fully connected qubits, two 19-inch racks, under 2 kW from a single plug, at 22 °C. Ions in one trap can all be reached by the lasers, which is why any pair can share a gate.

A superconducting chip needs a dilution refrigerator at about 10 mK, and IQM's Radiance draws 24 to 26 kW; its qubits have fixed neighbours. Spin qubits also sit on a chip with neighbours and need cooling. An annealer does not run gates at all, so 'any pair can interact' in a gate sense is not its language.",
    )
    .text(
        r"
**Reading a data sheet.** The numbers a vendor gives, and what each says:

- **Qubit count**: how many qubits, and how many meet the rest of the sheet.
- **T1**, the relaxation time: how long a |1⟩ lasts before it decays to |0⟩. **T2**, the dephasing time: how long the angle between |0⟩ and |1⟩ in a superposition stays known; measured without echo pulses it is called T2*, usually the shorter.
- **Gate fidelity**, one- and two-qubit: one minus the error of a gate, averaged. **Read-out fidelity**: how often a measurement returns the state that was there.
- **Connectivity**: which pairs can share a two-qubit gate. On a lattice, a gate between distant qubits needs SWAP gates, three two-qubit gates each, to bring them together.
- **Gate time**, and **shots a second**: how fast circuits run, with the overhead between shots.

A real one, from the technical specification VSB-TUO wrote for the EuroHPC JU's market consultation on LUMI-Q, the machine that became VLQ (its file is dated 4 July 2023), where at least 10 of 12 qubits had to meet the expected values:

```
T1 relaxation time            average ~40 µs; minimum for all qubits: 15 µs
T2* dephasing time            average ~20 µs; minimum for all qubits: 15 µs
Native single-qubit gate time < 50 ns
Two-qubit gate time: CZ       < 120 ns
Single-qubit gate fidelity    > 99.7%
Two-qubit gate fidelity: CZ   > 99%
Readout fidelity              > 95%
```
",
    )
    .text(
        r"
**A first estimate.** Treat every gate as succeeding with its fidelity and failing otherwise, independently. Then a circuit succeeds with about the **product** of the fidelities of its gates and read-outs. This is a rough model: errors are not independent, some cancel, some spread, and error mitigation recovers part of the loss. But it tells you within a factor which circuits are hopeless.

Take the LUMI-Q values and a circuit of 4 qubits and 10 layers, each layer a one-qubit gate on every qubit and two CZ gates. That is 40 one-qubit gates, 20 CZ and 4 read-outs:

0.997⁴⁰ × 0.99²⁰ × 0.95⁴ = 0.887 × 0.818 × 0.815 = 0.591

A second check is time. A layer takes one gate of each kind, 50 + 120 = 170 ns, so 10 layers take 1.7 µs, 8.5% of a T2* of 20 µs. And 20 µs ÷ 120 ns is about 166 CZ gates in a row: the time scale on which a qubit loses its phase. A circuit much longer than that fails whatever its gate fidelities say.
",
    )
    .figure(
        fig("qhw-run"),
        "A circuit of a chosen width and depth: every layer puts a one-qubit gate on every qubit and a two-qubit gate on each neighbouring pair. Three data sheets as presets: the LUMI-Q specification's expected values, the typical values on IQM's page for Radiance, and AQT's page for IBEX Q1. The success estimate is the product of the gate and read-out fidelities, a rough model; where a page gives no read-out fidelity, gate time or T2, the figure says so and leaves it out. The bar below is the circuit's gate time against T2*, where a page gives both.",
    )
    .goal(
        "deepest",
        "With the LUMI-Q values and 4 qubits, find the deepest circuit whose estimated success is still at least one half.",
        fig("qhw-run"),
        "device=0&width=4&deepest=1",
        "Depth 15: the estimate is 0.503, and at depth 16 it falls to 0.487. Each layer multiplies it by 0.997⁴ × 0.99² = 0.968, and the four read-outs start it at 0.815 before any gate.

Now look at the time bar: 15 layers take 2.55 µs, under 13% of T2*. In this model the gate errors end the circuit long before decoherence does. Switch to 12 qubits and even one layer is below one half: twelve read-outs alone give 0.95¹² = 0.54. The same depth on IQM's typical values reaches 31 layers, on AQT's 25 (its page gives no read-out fidelity, so that one counts gates only).",
    )
    .hint("Set 4 qubits, then raise the depth one step at a time until the estimate drops under 0.5.")
    .about(
        "success",
        "A circuit has 100 CZ gates at IQM's typical median of 99.3%, and you ignore everything else. By the product model, what is its estimated success?",
        0.495,
        0.005,
        "",
        "0.993¹⁰⁰ = e^(100 × ln 0.993) = e^(−0.7025) = 0.495: a coin toss, after only a hundred two-qubit gates on a good chip.

Subtracting the errors, 1 − 100 × 0.007 = 0.30, is the tempting wrong answer: errors multiply, they do not add, and the difference grows with the count. Turned round, a circuit of 1 000 gates that should succeed half the time needs 0.5^(1/1000) = 0.999 307 a gate, an error of 0.07%. That is why the previous lesson's algorithms need error correction, not better chips alone.",
    )
    .hint("Raise 0.993 to the power 100, with a calculator or as e^(100 ln 0.993).")
    .text(
        r"
**Why the qubit count alone says little.** 150 qubits at 99% a CZ gate run a smaller useful circuit than 20 at 99.9%: by the product model, the first loses half its success in about 69 two-qubit gates, the second in about 693. The count says how wide a circuit could be; the fidelities say how deep, and the connectivity how many extra SWAPs the width costs.

**Quantum volume** tries to fold these into one number. Cross, Bishop, Sheldon, Nation and Gambetta (Physical Review A 100, 032328, 2019) define it by the largest random circuit of equal width and depth that the computer successfully implements; a quantum volume of 2ⁿ means that square circuits of n qubits and n layers pass their test. IQM's page gives 64 (n = 6) for its 54-qubit Radiance and 32 (n = 5) for its 20-qubit machine; AQT's gives 128 (n = 7) for its 12 qubits. Its limits: it grows only with square circuits, so a machine good at shallow wide circuits or narrow deep ones is not credited; it says nothing about speed; and once a machine's qubit count is above n, the rest of the chip does not show in it. Vendors add other measures, which IQM's page lists beside it: CLOPS for circuits a second, and the largest GHZ state with a fidelity above one half.
",
    )
    .choice(
        "qv",
        "Machine A has 54 qubits and a quantum volume of 64; machine B has 12 qubits and a quantum volume of 128. What do these numbers let you say?",
        &[
            "B ran a random square circuit of 7 qubits and depth 7 successfully, where A managed 6 by 6",
            "B is faster than A, because its quantum volume is twice A's",
            "A can run no circuit on more than 6 qubits",
            "B is better than A at every circuit",
        ],
        0,
        "64 = 2⁶ and 128 = 2⁷: the largest square circuits each machine passed are 6 × 6 and 7 × 7. Nothing more.

Quantum volume says nothing about speed: AQT's page gives more than 20 000 circuits an hour, IQM's a CLOPS of 2 550 for its 54 qubits, different measures of different things. A runs circuits much wider than 6 qubits, only not of depth 6 with success, and for a wide, shallow circuit its 54 qubits are worth more than B's 12. No single number ranks machines for every circuit.",
    )
    .text(
        r"
**What the machine asks of the hall.** VSB-TUO's LUMI-Q specification says what the hall in Ostrava offered, next to Karolina: about 25 m² of floor with a ceiling of 3.2 m, three-phase 32 A power from two independent circuits, chilled water below 12 °C, a room at 24 °C held within ±1 °C, humidity of 25 to 45%, and calm: vibration up to 10 µm/s and magnetic noise up to 100 nT, peak to peak on each axis. It also says the network to the system should have a latency around 130 µs, 250 µs for a round trip.

The machine itself, by the vendors' pages:

- **IQM Radiance**: a floor footprint of 130 × 526 cm, a ceiling of at least 290 cm, a floor that bears 1 000 kg/m², and a typical mean power of 26 kW (a second block on the page gives 24 kW; the page does not tie them clearly to sizes). Almost none of it can be spent at the chip: the coldest stage of a Bluefors XLD1000sl is guaranteed to remove more than 30 µW at 20 mK, not kilowatts. Bluefors lists three-phase power, cooling water and compressed air as its basic needs, and its pulse-tube coolers work without liquid cryogens. Neither page gives a cool-down time as a number.
- **AQT IBEX Q1**: 2 m², two racks, under 2 kW, 22.0 ± 1.5 °C.
- **Pasqal**, for HPC centres: an average of 3.5 kW, about 10 kW at peak, about 4 000 kg.
- Beside them, an **NVIDIA DGX B200** of eight GPUs: about 14.3 kW at most, in 10 rack units, air-cooled. Four in a rack, this lesson's choice, are 57.2 kW.
",
    )
    .figure(
        fig("qhw-hall"),
        "Logical qubits wanted, turned into physical qubits by the surface code patch of the last lesson, 2d² − 1 a logical qubit, patches only. Systems are counted at 150 qubits for IQM Radiance (its largest offer) or 12 for AQT's IBEX Q1, each with its page's floor footprint and power (26 kW for Radiance, the higher of its page's two figures; 2 kW for IBEX Q1, its stated upper bound). The room is the 25 m² of the LUMI-Q specification, counted by area only. The power is set beside racks of four DGX B200 at 57.2 kW. All of it is the model's arithmetic, not a plan for a machine: nobody sells systems that join up this way.",
    )
    .number(
        "systems",
        "With IQM Radiance systems of 150 qubits each, you want 10 logical qubits at code distance 7. How many systems does the model need?",
        7.0,
        "systems",
        "One patch of distance 7 is 2 × 7² − 1 = 97 physical qubits, so 10 logical qubits take 970, and 970 ÷ 150 = 6.5, rounded up to 7 systems. They cover 7 × 1.30 × 5.26 = 47.9 m², nearly twice the 25 m² room, and draw 7 × 26 = 182 kW, about as much as 3.2 racks of four DGX B200.

6 rounds down: six systems hold only 900 qubits, 70 short; 1 counts the logical qubits as physical ones. And distance 7 is small: the last lesson's model gives a logical error per cycle of 10⁻⁵ there at a physical error of 0.1%, and Radiance's typical CZ error is 0.7%, which is near this model's threshold of 1%.",
    )
    .with(fig("qhw-hall").set("logical", 10).set("d", 7))
    .hint("Physical qubits: logical × (2d² − 1). Then divide by 150 and round up.")
    .text(
        r"
**How a centre uses it.** A quantum processor in a computing centre is an **accelerator**: a job's classical part runs on the cluster and sends circuits to the QPU, as it would send a kernel to a GPU, except that the QPU is a separate machine on the network, shared by everyone, and returns samples rather than numbers. Simulators on the supercomputer are where a circuit is developed first, at the sizes of *Simulating a quantum computer on a classical one*; SURF lists 'classical high memory nodes for quantum emulation' among its quantum services.

**Hybrid** algorithms loop between the two. In a **variational** algorithm, a classical optimiser on the cluster chooses the angles of a circuit, the QPU runs it S times, the counts come back as an estimate, and the optimiser chooses new angles: I iterations of S shots. Where the wall time goes depends on the overhead per shot and per job. IT4Innovations documents it for VLQ: a shot is billed for the circuit, up to 50 µs, and about 350 µs of postprocessing, so 400 µs is the worst case; a job is billed at least 0.9 s; and each submission adds 3 to 15 seconds of queuing, scheduling and result retrieval, which is not billed.
",
    )
    .figure(
        fig("qhw-hybrid"),
        "A variational job: iterations, shots an iteration, the wait for each submission, and the classical optimiser's time an iteration. Each iteration is one job on the QPU, billed at VLQ's published worst case of 400 µs a shot and at least 0.9 s a job. The bar is one iteration split into its parts; below, the whole job's wall time and the QPU seconds billed. The waits and the classical times are the inputs you set, not measurements.",
    )
    .goal(
        "queue",
        "Make the wait for each submission the largest part of an iteration.",
        fig("qhw-hybrid"),
        "queue_largest=1",
        "Any wait over 8 s does it, the QPU's 20 000 × 400 µs = 8 s, and IT4Innovations' own range of 3 to 15 seconds reaches it. At 9 s the iteration is 8 + 9 + 2 = 19 s, and the job of 200 iterations takes 63 minutes, of which only 27 are on the QPU.

The cures are on the waiting side, not the quantum one: the guide advises submitting asynchronously, so that the latencies of several jobs overlap, and fewer, larger jobs pay the wait fewer times. A faster QPU would not shorten this job by much.",
    )
    .hint("The QPU's part is shots × 400 µs. Raise the wait above it.")
    .about(
        "walltime",
        "A variational job runs 200 iterations of 20 000 shots on VLQ's worst case of 400 µs a shot, waits 3 s for each submission and spends 2 s in the classical optimiser each iteration. How many minutes is its wall time?",
        43.3,
        0.2,
        "minutes",
        "Each iteration: 20 000 × 400 µs = 8 s on the QPU, then 3 s waiting and 2 s classical, 13 s. Times 200: 2 600 s, 43.3 minutes. The QPU seconds billed are 200 × 8 = 1 600, 62% of the wall time.

26.7 minutes counts only the QPU's 1 600 s, the number on the bill and not on the clock. And 20 000 shots pin each estimated probability to within about ±1/√20 000 ≈ ±0.007 (two standard errors at p = ½, the worst case): halving the shots halves the QPU's part but widens that error by √2, which an optimiser may pay back in extra iterations.",
    )
    .hint("Add the three parts of one iteration, multiply by 200, divide by 60.")
    .text(
        r#"
**Access**, as named centres document it. CSC, which runs LUMI in Kajaani, documents quantum jobs as ordinary Slurm jobs submitted from LUMI (page of 19 November 2026). They reach Aalto Q20 and VTT Q50 (53 superconducting qubits by IQM, operated by VTT); VLQ is reached another way. The batch script:

```bash
#!/bin/bash

#SBATCH --job-name=quantumjob   # Job name
#SBATCH --account=project_<id>  # Project for billing (slurm_job_account)
#SBATCH --partition=small    # Partition (queue) name
#SBATCH --ntasks=1              # One task (process)
#SBATCH --mem-per-cpu=2G        # Memory allocation
#SBATCH --cpus-per-task=1       # Number of cores (threads)
#SBATCH --time=00:05:00         # Run time (hh:mm:ss)

module use /appl/local/quantum/modulefiles

# uncomment the correct line:
# module load fiqci-qiskit
# or
# module load fiqci-cirq

export DEVICES=("<DEVICE_VALUE>")
source $RUN_SETUP

python -u your_python_script.py # your quantum code lives in this python file
```

IT4Innovations documents VLQ as reached through a Python API from anywhere, a compute node of LUMI, Karolina, Vega or MeluXina or your laptop, after a login with MyAccessID on its LEXIS portal, with the allocation counted in QPU seconds. In the Netherlands, **Quantum Inspire**, QuTech's platform (QuTech was founded by TU Delft and TNO), offers three transmon chips designed in Delft, Tuna-5, Tuna-9 and Tuna-17, available since May 2025, December 2025 and April 2026, and the QX emulator of up to 26 qubits. With qiskit-quantuminspire 0.18.6 you install it, log in, and send a circuit:

```bash
pip install qiskit-quantuminspire
pipx install quantuminspire   # the QI tool, which provides qi
qi login
```

```python
from qiskit import QuantumCircuit
from qiskit_quantuminspire.qi_provider import QIProvider

provider = QIProvider()
print(provider.backends())
simulator_backend = provider.get_backend("QX emulator")

qc = QuantumCircuit(2, 2)
qc.h(0)
qc.cx(0, 1)
qc.measure([0, 1], [0, 1])
job = simulator_backend.run(qc)
result = job.result()
print(result.get_counts())
```

The plugin turns the circuit into cQASM 3.0, Quantum Inspire's own circuit language.
"#,
    )
    .text(
        r"
**Calibration** is the machine's own maintenance: the frequencies, pulse shapes and read-out thresholds of a superconducting chip drift, and are measured and set again, during which no user circuit runs. The LUMI-Q specification counts calibration cycles inside availability, and asked for more than 75% a month in the first three months, more than 80% in the first year and more than 90% after, with scheduled maintenance of not more than 20 days a year. IT4Innovations' documentation says that jobs run on the `default` calibration set unless told otherwise.

For a scheduler that means a resource that vanishes at known times. A hybrid job that holds cluster nodes and reaches its QPU part during a calibration waits, with its nodes idle. Neither VSB-TUO's specification nor IT4Innovations' pages give how often or how long calibration takes, so the next figure's windows are the model's choice: 10 minutes at half past each hour.
",
    )
    .figure(
        fig("qhw-sched"),
        "Five jobs, run one after another on the node that drives the QPU: hybrid jobs need the QPU for their whole length, classical ones do not. The QPU calibrates from minute 30 to 40 and from 90 to 100, the model's choice. A hybrid job that would overlap a calibration waits for its end. Press a job in the queue to move it to the front; Reset restores the order A to E.",
    )
    .goal(
        "nowait",
        "Find an order in which no job waits for the QPU.",
        fig("qhw-sched"),
        "waits=0",
        "One such order is A, D, C, B, E: A and D fill the first 30 minutes with the QPU, the classical C runs through the calibration from 30 to 40, and B and E follow. The whole queue ends at minute 70 instead of 90, and the QPU is busy 45 of those 70 minutes, 64%, against 50%.

The rule a scheduler can follow: put work that does not need the QPU into the calibration window, and fit hybrid jobs between windows. It is backfilling, as a batch scheduler does around a reservation, with the QPU's calibration as the reservation.",
    )
    .hint("A hybrid job that must finish before minute 30 has to start early enough. Which classical job is exactly as long as the calibration?")
    .about(
        "duty",
        "A QPU calibrates for 10 minutes every hour and is down for 20 days a year of scheduled maintenance, the LUMI-Q specification's ceiling. What percentage of the year is it available for jobs?",
        78.8,
        0.3,
        "%",
        "345 of 365 days are left after maintenance, 94.5%, and 50 of every 60 minutes after calibration, 83.3%: 0.945 × 0.833 = 0.788, or 78.8%.

Subtracting both losses from the whole, 100% − 16.67% − 5.48% = 77.85%, counts calibration also on the maintenance days when nothing runs anyway; multiplying is right in this model, where calibration happens only on the days the machine is up. The specification's target of more than 90% a month after the first year is a different measure: it counts calibration cycles inside availability and scheduled maintenance apart, so this schedule could meet it while users get only 78.8% of the year. Read which hours a contract counts before you compare.",
    )
    .hint("Multiply the fraction of days left by the fraction of each hour left.")
    .text(
        r"
**What you can do now**

- Say for each kind of qubit, superconducting, trapped ion, neutral atom, spin, photon, what it is held in and what its data sheet looks like, and that an annealer does not run circuits.
- Read T1, T2*, gate and read-out fidelities, connectivity and gate time off a data sheet, and say which numbers a sheet leaves out.
- Estimate a circuit's success as the product of its fidelities, and its duration against T2*, and say why that is a rough model.
- Say what quantum volume measures and what it does not.
- List what the hall must provide: floor, power, chilled water, calm against vibration and magnetic fields, and network latency; and set the power beside a GPU rack.
- Split a variational job's wall time into QPU, waiting and classical parts, and schedule hybrid jobs around calibration.
- Name Europe's quantum machines with their hosts and status, and say what SURF and Quantum Inspire offer in the Netherlands, each with the date you read it.

Next: the lab, a simulator at a terminal.
",
    )
}

// What the figures share.

/// `value` to at most `places` decimals, with no trailing zeros and a
/// real minus sign.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.replace('-', "−")
    }
}

fn percent(fraction: f64) -> String {
    format!("{}%", tidy(fraction * 100.0, 2))
}

fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

fn yes(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// A whole number of seconds or more, as people say it.
fn clock(seconds: f64) -> String {
    if seconds < 120.0 {
        format!("{} s", tidy(seconds, 1))
    } else if seconds < 7_200.0 {
        format!("{} min", tidy(seconds / 60.0, 1))
    } else {
        format!("{} h", tidy(seconds / 3_600.0, 1))
    }
}

/// A slider's value as a whole number within its bounds.
fn whole(value: f64, low: u32, high: u32) -> u32 {
    (value.round().max(0.0) as u32).clamp(low, high)
}

// A circuit against a data sheet.

/// A data sheet: what its page gives, and nothing more.
struct Sheet {
    name: &'static str,
    one: f64,
    two: f64,
    read: Option<f64>,
    /// One- and two-qubit gate times in ns.
    times: Option<(f64, f64)>,
    /// T2* in µs.
    t2: Option<f64>,
}

const SHEETS: [Sheet; 3] = [
    // VSB-TUO's technical specification for LUMI-Q, Table 1 (4 July 2023):
    // the expected values.
    Sheet {
        name: "LUMI-Q specification",
        one: 0.997,
        two: 0.99,
        read: Some(0.95),
        times: Some((50.0, 120.0)),
        t2: Some(20.0),
    },
    // IQM's page on IQM Radiance: typical medians.
    Sheet {
        name: "IQM Radiance, typical",
        one: 0.999,
        two: 0.993,
        read: Some(0.97),
        times: Some((40.0, 60.0)),
        t2: None,
    },
    // AQT's page on IBEX Q1.
    Sheet {
        name: "AQT IBEX Q1",
        one: 0.9997,
        two: 0.987,
        read: None,
        times: None,
        t2: None,
    },
];

const FEWEST_WIDTH: u32 = 2;
const MOST_WIDTH: u32 = 12;
const MOST_DEPTH: u32 = 80;

/// A circuit's success and time on a data sheet.
#[derive(Clone, Debug)]
pub struct Run {
    device: usize,
    width: u32,
    depth: u32,
}

impl Run {
    /// `device` (0 to 2), `width` (2 to 12 qubits, 4 by default), `depth`
    /// (1 to 80 layers, 10 by default).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            device: usize::try_from(spec.whole("device", 0))
                .unwrap_or(0)
                .min(SHEETS.len() - 1),
            width: u32::try_from(spec.whole("width", 4))
                .unwrap_or(4)
                .clamp(FEWEST_WIDTH, MOST_WIDTH),
            depth: u32::try_from(spec.whole("depth", 10))
                .unwrap_or(10)
                .clamp(1, MOST_DEPTH),
        }
    }

    fn sheet(&self) -> &'static Sheet {
        &SHEETS[self.device]
    }

    fn ones(&self) -> u32 {
        self.width * self.depth
    }

    fn twos(&self) -> u32 {
        self.width / 2 * self.depth
    }

    fn reads(&self) -> f64 {
        self.sheet().read.map_or(1.0, |r| r.powi(self.width as i32))
    }

    fn success_at(&self, depth: u32) -> f64 {
        let s = self.sheet();
        let layer = s.one.powi(self.width as i32) * s.two.powi((self.width / 2) as i32);
        layer.powi(depth as i32) * self.reads()
    }

    fn success(&self) -> f64 {
        self.success_at(self.depth)
    }

    /// The deepest circuit at this width whose success is at least one
    /// half (0 when even the read-outs fall below it).
    fn deepest(&self) -> u32 {
        (1..=1000)
            .take_while(|d| self.success_at(*d) >= 0.5)
            .last()
            .unwrap_or(0)
    }

    /// The gates' time in ns, where the sheet gives gate times.
    fn duration(&self) -> Option<f64> {
        self.sheet()
            .times
            .map(|(a, b)| f64::from(self.depth) * (a + b))
    }
}

impl Figure for Run {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = self.sheet();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("{}: {} qubits, depth {}", s.name, self.width, self.depth),
        );
        // The circuit: wires, and the first layers drawn.
        let (x0, x1, y0, y1) = (20.0, 390.0, 30.0, 120.0);
        let w = self.width as usize;
        let gap = (y1 - y0) / (w.max(2) - 1) as f64;
        let wire = |q: usize| y0 + gap * q as f64;
        for q in 0..w {
            svg.line((x0, wire(q)), (x1, wire(q)), "lf-wire");
        }
        let shown = self.depth.min(10) as usize;
        let step = (x1 - x0 - 20.0) / 10.0;
        for layer in 0..shown {
            let x = x0 + 14.0 + step * layer as f64;
            for q in 0..w {
                svg.rect((x - 3.5, wire(q) - 3.5, 7.0, 7.0), 1.5, "lf-c1");
            }
            let x2 = x + step / 2.0;
            for pair in 0..w / 2 {
                let (a, b) = (wire(2 * pair), wire(2 * pair + 1));
                svg.line((x2, a), (x2, b), "lf-line");
                svg.circle((x2, a), 2.5, "lf-on");
                svg.circle((x2, b), 2.5, "lf-on");
            }
        }
        if self.depth > 10 {
            svg.text(
                (x1 - 4.0, y1 + 14.0),
                "lf-small lf-end lf-muted",
                &format!("first 10 of {} layers", self.depth),
            );
        }
        // The success bar.
        let p = self.success();
        let (bx, bw, by) = (20.0, 370.0, 152.0);
        svg.rect((bx, by, bw, 18.0), 3.0, "lf-box");
        let fill = if p >= 0.5 {
            "lf-fill-good"
        } else {
            "lf-fill-bad"
        };
        svg.rect((bx, by, (bw * p).max(1.0), 18.0), 3.0, fill);
        svg.line(
            (bx + bw / 2.0, by - 4.0),
            (bx + bw / 2.0, by + 22.0),
            "lf-rule lf-dash",
        );
        svg.text(
            (bx, by - 6.0),
            "lf-small",
            &format!("Estimated success {}", tidy(p, 3)),
        );
        svg.text(
            (bx + bw / 2.0 + 4.0, by + 32.0),
            "lf-tiny lf-muted",
            "one half",
        );
        let read = match s.read {
            Some(r) => format!(
                "{} read-outs × {} → {}",
                self.width,
                percent(r),
                tidy(self.reads(), 3)
            ),
            None => "read-out: no fidelity on the page, not counted".to_owned(),
        };
        let lines = [
            format!(
                "{} one-qubit gates × {} → {}",
                grouped(u128::from(self.ones())),
                percent(s.one),
                tidy(s.one.powi(self.ones() as i32), 3)
            ),
            format!(
                "{} two-qubit gates × {} → {}",
                grouped(u128::from(self.twos())),
                percent(s.two),
                tidy(s.two.powi(self.twos() as i32), 3)
            ),
            read,
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((20.0, 206.0 + 18.0 * k as f64), "lf-small", line);
        }
        // Time against T2*.
        let ty = 286.0;
        match (self.duration(), s.t2) {
            (Some(ns), Some(t2)) => {
                let frac = ns / (t2 * 1000.0);
                svg.rect((bx, ty, bw, 14.0), 3.0, "lf-box");
                let fill = if frac <= 1.0 {
                    "lf-fill-accent"
                } else {
                    "lf-fill-bad"
                };
                svg.rect((bx, ty, (bw * frac.min(1.0)).max(1.0), 14.0), 3.0, fill);
                svg.text(
                    (bx, ty - 6.0),
                    "lf-small",
                    &format!(
                        "Gates take {} µs, {} of T2* = {} µs",
                        tidy(ns / 1000.0, 2),
                        percent(frac),
                        tidy(t2, 0)
                    ),
                );
            }
            (Some(ns), None) => {
                svg.text(
                    (bx, ty + 4.0),
                    "lf-small lf-muted",
                    &format!(
                        "Gates take {} µs; the page gives no T2.",
                        tidy(ns / 1000.0, 2)
                    ),
                );
            }
            _ => {
                svg.text(
                    (bx, ty + 4.0),
                    "lf-small lf-muted",
                    "The page gives no gate time and no T2.",
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "device",
                "Data sheet",
                &["LUMI-Q spec", "IQM Radiance", "AQT IBEX Q1"],
                self.device,
            ),
            slider(
                "width",
                "Qubits",
                (f64::from(FEWEST_WIDTH), f64::from(MOST_WIDTH), 1.0),
                f64::from(self.width),
                format!("{} qubits", self.width),
            ),
            slider(
                "depth",
                "Depth",
                (1.0, f64::from(MOST_DEPTH), 1.0),
                f64::from(self.depth),
                format!("{} layers", self.depth),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("device") {
            self.device = k.min(SHEETS.len() - 1);
        } else if let Some(v) = action.set("width") {
            self.width = whole(v, FEWEST_WIDTH, MOST_WIDTH);
        } else if let Some(v) = action.set("depth") {
            self.depth = whole(v, 1, MOST_DEPTH);
        }
    }

    fn readout(&self) -> String {
        let time = match (self.duration(), self.sheet().t2) {
            (Some(ns), Some(t2)) => format!(
                "; its gates take {} µs, {} of T2*",
                tidy(ns / 1000.0, 2),
                percent(ns / (t2 * 1000.0))
            ),
            (Some(ns), None) => format!(
                "; its gates take {} µs, and the page gives no T2",
                tidy(ns / 1000.0, 2)
            ),
            _ => "; the page gives no gate time".to_owned(),
        };
        format!(
            "On the {} values, a circuit of {} qubits and {} layers has {} one-qubit and {} two-qubit gates and an estimated success of {}{}.",
            self.sheet().name,
            self.width,
            self.depth,
            grouped(u128::from(self.ones())),
            grouped(u128::from(self.twos())),
            tidy(self.success(), 3),
            time
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "device" => is(want, self.device as f64),
            "width" => is(want, f64::from(self.width)),
            "depth" => is(want, f64::from(self.depth)),
            "deepest" => yes(want, self.depth == self.deepest()),
            _ => false,
        })
    }
}

// The hall.

/// A system: its name, qubits, floor area in m² and power in kW, from its
/// page.
struct System {
    name: &'static str,
    qubits: u64,
    area: f64,
    power: f64,
}

const SYSTEMS: [System; 2] = [
    // IQM's page: 150 qubits at most, 130 × 526 cm, 26 kW typical mean.
    System {
        name: "IQM Radiance",
        qubits: 150,
        area: 1.30 * 5.26,
        power: 26.0,
    },
    // AQT's page: 12 qubits, 2 m², under 2 kW.
    System {
        name: "AQT IBEX Q1",
        qubits: 12,
        area: 2.0,
        power: 2.0,
    },
];

/// The room of the LUMI-Q specification, m².
const ROOM: f64 = 25.0;
/// Four DGX B200 of about 14.3 kW each, the model's rack.
const GPU_RACK: f64 = 4.0 * 14.3;
const MOST_LOGICAL: u32 = 20;
const FEWEST_D: u32 = 3;
const MOST_D: u32 = 15;

/// Physical qubits of one surface code patch of distance `d`.
fn patch(d: u32) -> u64 {
    2 * u64::from(d) * u64::from(d) - 1
}

/// Logical qubits wanted, as systems in a room.
#[derive(Clone, Debug)]
pub struct Hall {
    system: usize,
    logical: u32,
    d: u32,
}

impl Hall {
    /// `system` (0 or 1), `logical` (1 to 20, 1 by default), `d` (odd, 3
    /// to 15, 3 by default).
    pub fn new(spec: &FigureSpec) -> Self {
        let d = u32::try_from(spec.whole("d", 3))
            .unwrap_or(3)
            .clamp(FEWEST_D, MOST_D);
        Self {
            system: usize::try_from(spec.whole("system", 0))
                .unwrap_or(0)
                .min(SYSTEMS.len() - 1),
            logical: u32::try_from(spec.whole("logical", 1))
                .unwrap_or(1)
                .clamp(1, MOST_LOGICAL),
            d: d | 1,
        }
    }

    fn kind(&self) -> &'static System {
        &SYSTEMS[self.system]
    }

    fn physical_at(&self, d: u32) -> u64 {
        u64::from(self.logical) * patch(d)
    }

    fn physical(&self) -> u64 {
        self.physical_at(self.d)
    }

    fn systems_at(&self, d: u32) -> u64 {
        self.physical_at(d).div_ceil(self.kind().qubits)
    }

    fn systems(&self) -> u64 {
        self.systems_at(self.d)
    }

    fn area(&self) -> f64 {
        self.systems() as f64 * self.kind().area
    }

    fn power(&self) -> f64 {
        self.systems() as f64 * self.kind().power
    }

    fn fits_at(&self, d: u32) -> bool {
        self.systems_at(d) as f64 * self.kind().area <= ROOM + 1e-9
    }
}

impl Figure for Hall {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let k = self.kind();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} logical × (2 × {}² − 1 = {}) = {} physical qubits",
                self.logical,
                self.d,
                patch(self.d),
                grouped(u128::from(self.physical()))
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "{}: {} qubits a system → {} systems",
                k.name,
                k.qubits,
                grouped(u128::from(self.systems()))
            ),
        );
        // The systems, one box each, up to 40.
        let n = self.systems();
        let drawn = n.min(40);
        for i in 0..drawn {
            let (col, row) = ((i % 20) as f64, (i / 20) as f64);
            svg.rect(
                (10.0 + col * 19.0, 46.0 + row * 26.0, 15.0, 22.0),
                2.0,
                "lf-c3",
            );
        }
        if n > drawn {
            svg.text(
                (390.0, 112.0),
                "lf-small lf-end lf-muted",
                &format!("and {} more", grouped(u128::from(n - drawn))),
            );
        }
        // Floor area against the room.
        let scale = 370.0 / self.area().max(ROOM);
        let (bx, ay) = (15.0, 150.0);
        svg.text(
            (bx, ay - 6.0),
            "lf-small",
            &format!(
                "Floor {} m² against a room of {} m²",
                tidy(self.area(), 1),
                tidy(ROOM, 0)
            ),
        );
        svg.rect((bx, ay, ROOM * scale, 18.0), 3.0, "lf-box");
        let fill = if self.area() <= ROOM + 1e-9 {
            "lf-fill-good"
        } else {
            "lf-fill-bad"
        };
        svg.rect((bx, ay, (self.area() * scale).max(1.0), 18.0), 3.0, fill);
        svg.line(
            (bx + ROOM * scale, ay - 2.0),
            (bx + ROOM * scale, ay + 22.0),
            "lf-accent-line",
        );
        svg.text(
            (bx + ROOM * scale, ay + 34.0),
            "lf-tiny lf-mid lf-muted",
            "room",
        );
        // Power against GPU racks.
        let py = 222.0;
        let racks = self.power() / GPU_RACK;
        let pscale = 370.0 / self.power().max(GPU_RACK * 4.0);
        svg.text(
            (bx, py - 6.0),
            "lf-small",
            &format!(
                "Power {} kW, as much as {} racks of four DGX B200",
                tidy(self.power(), 0),
                tidy(racks, 2)
            ),
        );
        svg.rect(
            (bx, py, (self.power() * pscale).max(1.0), 18.0),
            3.0,
            "lf-c2",
        );
        let whole_racks = (self.power().max(GPU_RACK * 4.0) / GPU_RACK).floor() as u32;
        for r in 1..=whole_racks {
            let x = bx + f64::from(r) * GPU_RACK * pscale;
            svg.line((x, py + 22.0), (x, py + 30.0), "lf-line");
        }
        svg.text(
            (bx, py + 44.0),
            "lf-tiny lf-muted",
            "ticks: one rack of GPUs, 57.2 kW each",
        );
        let verdict = if self.area() <= ROOM + 1e-9 {
            "It fits the room, by area."
        } else {
            "It does not fit the room."
        };
        svg.text((bx, 300.0), "lf-small lf-bold", verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "system",
                "System",
                &["IQM Radiance", "AQT IBEX Q1"],
                self.system,
            ),
            slider(
                "logical",
                "Logical qubits",
                (1.0, f64::from(MOST_LOGICAL), 1.0),
                f64::from(self.logical),
                format!("{} logical", self.logical),
            ),
            slider(
                "d",
                "Code distance",
                (f64::from(FEWEST_D), f64::from(MOST_D), 2.0),
                f64::from(self.d),
                format!("d = {}", self.d),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("system") {
            self.system = k.min(SYSTEMS.len() - 1);
        } else if let Some(v) = action.set("logical") {
            self.logical = whole(v, 1, MOST_LOGICAL);
        } else if let Some(v) = action.set("d") {
            self.d = (whole(v, FEWEST_D, MOST_D) | 1).min(MOST_D);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} logical qubits at distance {} are {} physical qubits, {} {} systems on {} m² of floor against a room of {} m², drawing {} kW, as much as {} racks of four DGX B200.",
            self.logical,
            self.d,
            grouped(u128::from(self.physical())),
            grouped(u128::from(self.systems())),
            self.kind().name,
            tidy(self.area(), 1),
            tidy(ROOM, 0),
            tidy(self.power(), 0),
            tidy(self.power() / GPU_RACK, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "system" => is(want, self.system as f64),
            "logical" => is(want, f64::from(self.logical)),
            "d" => is(want, f64::from(self.d)),
            "systems" => is(want, self.systems() as f64),
            "fits" => yes(want, self.fits_at(self.d)),
            "largest_d" => yes(
                want,
                self.fits_at(self.d) && (self.d + 2 > MOST_D || !self.fits_at(self.d + 2)),
            ),
            _ => false,
        })
    }
}

// A variational job.

/// VLQ's worst case a shot, s: up to 50 µs of circuit and about 350 µs of
/// postprocessing (IT4Innovations' consumption guide).
const SHOT: f64 = 400e-6;
/// VLQ's least billed time a job, s.
const LEAST_JOB: f64 = 0.9;

const ITERATIONS: (f64, f64, f64) = (10.0, 500.0, 10.0);
const SHOTS: (f64, f64, f64) = (500.0, 20_000.0, 500.0);
const WAIT: (f64, f64, f64) = (0.0, 30.0, 1.0);
const CLASSICAL: (f64, f64, f64) = (0.0, 20.0, 1.0);

/// The inputs: iterations, shots, wait and classical time an iteration.
type Inputs = [f64; 4];

const START: Inputs = [200.0, 20_000.0, 3.0, 2.0];

/// A variational job's wall time and where it goes.
#[derive(Clone, Debug)]
pub struct Hybrid {
    now: Inputs,
    start: Inputs,
}

fn snap(value: f64, (low, high, step): (f64, f64, f64)) -> f64 {
    ((value.clamp(low, high) - low) / step).round() * step + low
}

impl Hybrid {
    /// `iterations`, `shots`, `wait` and `classical` (seconds) set the start.
    pub fn new(spec: &FigureSpec) -> Self {
        let now = [
            snap(spec.number("iterations", START[0]), ITERATIONS),
            snap(spec.number("shots", START[1]), SHOTS),
            snap(spec.number("wait", START[2]), WAIT),
            snap(spec.number("classical", START[3]), CLASSICAL),
        ];
        Self { now, start: now }
    }

    fn qpu_at(inputs: &Inputs) -> f64 {
        (inputs[1] * SHOT).max(LEAST_JOB)
    }

    /// The parts of one iteration, s: QPU, wait, classical.
    fn parts(&self) -> [f64; 3] {
        [Self::qpu_at(&self.now), self.now[2], self.now[3]]
    }

    fn wall_at(inputs: &Inputs) -> f64 {
        inputs[0] * (Self::qpu_at(inputs) + inputs[2] + inputs[3])
    }

    fn wall(&self) -> f64 {
        Self::wall_at(&self.now)
    }

    fn billed(&self) -> f64 {
        self.now[0] * Self::qpu_at(&self.now)
    }

    fn changed(&self) -> usize {
        self.now
            .iter()
            .zip(&self.start)
            .filter(|(a, b)| (*a - *b).abs() > 1e-9)
            .count()
    }
}

const PART_NAMES: [&str; 3] = ["QPU", "waiting", "classical"];
const PART_CLASSES: [&str; 3] = ["lf-fill-accent", "lf-fill-warn", "lf-c2"];

impl Figure for Hybrid {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let parts = self.parts();
        let each: f64 = parts.iter().sum();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!("One iteration: {}", clock(each)),
        );
        let (bx, by, bw) = (15.0, 34.0, 370.0);
        let mut x = bx;
        for (k, part) in parts.iter().enumerate() {
            let w = bw * part / each.max(1e-9);
            if w > 0.0 {
                svg.rect((x, by, w, 30.0), 2.0, PART_CLASSES[k]);
            }
            x += w;
        }
        for (k, part) in parts.iter().enumerate() {
            let y = 92.0 + 22.0 * k as f64;
            svg.rect((bx, y - 10.0, 12.0, 12.0), 2.0, PART_CLASSES[k]);
            svg.text(
                (bx + 20.0, y),
                "lf-small",
                &format!(
                    "{}: {} ({})",
                    PART_NAMES[k],
                    clock(*part),
                    percent((part / each.max(1e-9) * 1000.0).round() / 1000.0)
                ),
            );
        }
        svg.text(
            (bx + 210.0, 92.0),
            "lf-small lf-muted",
            &format!("{} shots × 400 µs", grouped(self.now[1] as u128)),
        );
        let lines = [
            format!(
                "{} iterations: wall time {}",
                grouped(self.now[0] as u128),
                clock(self.wall())
            ),
            format!(
                "QPU seconds billed: {} s, {} of the wall time",
                grouped(self.billed().round() as u128),
                percent((self.billed() / self.wall() * 1000.0).round() / 1000.0)
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((bx, 186.0 + 22.0 * k as f64), "lf-small", line);
        }
        let ratio = self.wall() / Self::wall_at(&self.start);
        svg.text(
            (bx, 254.0),
            "lf-small lf-muted",
            &format!(
                "Against the start: {} of its wall time, {} changed.",
                percent((ratio * 1000.0).round() / 1000.0),
                match self.changed() {
                    1 => "1 input".to_owned(),
                    n => format!("{n} inputs"),
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "iterations",
                "Iterations",
                ITERATIONS,
                self.now[0],
                grouped(self.now[0] as u128),
            ),
            slider(
                "shots",
                "Shots an iteration",
                SHOTS,
                self.now[1],
                grouped(self.now[1] as u128),
            ),
            slider(
                "wait",
                "Wait a submission",
                WAIT,
                self.now[2],
                format!("{} s", tidy(self.now[2], 1)),
            ),
            slider(
                "classical",
                "Classical an iteration",
                CLASSICAL,
                self.now[3],
                format!("{} s", tidy(self.now[3], 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("iterations") {
            self.now[0] = snap(v, ITERATIONS);
        } else if let Some(v) = action.set("shots") {
            self.now[1] = snap(v, SHOTS);
        } else if let Some(v) = action.set("wait") {
            self.now[2] = snap(v, WAIT);
        } else if let Some(v) = action.set("classical") {
            self.now[3] = snap(v, CLASSICAL);
        }
    }

    fn readout(&self) -> String {
        let [q, w, c] = self.parts();
        format!(
            "Each of {} iterations spends {} on the QPU, {} waiting and {} classical, so the job takes {} of wall time, of which {} s are billed QPU seconds.",
            grouped(self.now[0] as u128),
            clock(q),
            clock(w),
            clock(c),
            clock(self.wall()),
            grouped(self.billed().round() as u128)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let [q, w, c] = self.parts();
        all_wanted(goal, |key, want| match key {
            "queue_largest" => yes(want, w > q && w > c),
            "half" => yes(want, self.wall() <= Self::wall_at(&self.start) / 2.0 + 1e-9),
            "changed_max" => want
                .parse::<usize>()
                .is_ok_and(|most| self.changed() <= most),
            _ => false,
        })
    }
}

// A queue around calibration.

/// A job: its name, minutes, and whether it needs the QPU.
const JOBS: [(&str, u32, bool); 5] = [
    ("A", 20, true),
    ("B", 15, true),
    ("C", 10, false),
    ("D", 10, true),
    ("E", 15, false),
];

/// Calibration windows, minutes: [start, end).
const CALIBRATION: [(u32, u32); 2] = [(30, 40), (90, 100)];
const HORIZON: u32 = 120;

/// One job as scheduled: its index, when it was ready, started, ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    job: usize,
    ready: u32,
    start: u32,
    end: u32,
}

/// The earliest start at or after `t` for a run of `len` minutes that
/// overlaps no calibration window.
fn clear_of_calibration(t: u32, len: u32) -> u32 {
    let mut s = t;
    loop {
        match CALIBRATION.iter().find(|(a, b)| s < *b && s + len > *a) {
            Some((_, b)) => s = *b,
            None => return s,
        }
    }
}

fn schedule(order: &[usize]) -> Vec<Slot> {
    let mut t = 0;
    order
        .iter()
        .map(|&job| {
            let (_, len, hybrid) = JOBS[job];
            let start = if hybrid {
                clear_of_calibration(t, len)
            } else {
                t
            };
            let slot = Slot {
                job,
                ready: t,
                start,
                end: start + len,
            };
            t = slot.end;
            slot
        })
        .collect()
}

/// Jobs on the node that drives a QPU, around its calibration.
#[derive(Clone, Debug)]
pub struct Sched {
    order: Vec<usize>,
}

impl Sched {
    /// `order`, letters such as "ADCBE"; A to E by default.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted: Vec<usize> = spec
            .text("order", "ABCDE")
            .chars()
            .filter_map(|c| JOBS.iter().position(|(n, _, _)| n.starts_with(c)))
            .collect();
        let mut order = Vec::new();
        for j in wanted.into_iter().chain(0..JOBS.len()) {
            if !order.contains(&j) {
                order.push(j);
            }
        }
        Self { order }
    }

    fn slots(&self) -> Vec<Slot> {
        schedule(&self.order)
    }

    fn waits(&self) -> usize {
        self.slots().iter().filter(|s| s.start > s.ready).count()
    }

    fn waited(&self) -> u32 {
        self.slots().iter().map(|s| s.start - s.ready).sum()
    }

    fn makespan(&self) -> u32 {
        self.slots().last().map_or(0, |s| s.end)
    }

    fn busy(&self) -> u32 {
        JOBS.iter().filter(|j| j.2).map(|j| j.1).sum()
    }

    fn utilisation(&self) -> f64 {
        f64::from(self.busy()) / f64::from(self.makespan().max(1))
    }

    fn order_text(&self) -> String {
        self.order
            .iter()
            .map(|&j| JOBS[j].0)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Sched {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The queue, to press.
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            "Queue (press a job to move it to the front)",
        );
        for (pos, &j) in self.order.iter().enumerate() {
            let (name, len, hybrid) = JOBS[j];
            let x = 10.0 + 77.0 * pos as f64;
            let label = format!(
                "Move job {name}, {} for {len} minutes, to the front",
                if hybrid { "hybrid" } else { "classical" }
            );
            svg.hit(&format!("job:{j}"), &label, |s| {
                s.rect(
                    (x, 26.0, 70.0, 40.0),
                    4.0,
                    if hybrid {
                        "lf-bit lf-c1"
                    } else {
                        "lf-bit lf-c2"
                    },
                );
                s.text(
                    (x + 35.0, 42.0),
                    "lf-mid lf-small lf-bold",
                    &format!("{name} {len} min"),
                );
                s.text(
                    (x + 35.0, 58.0),
                    "lf-mid lf-tiny",
                    if hybrid { "hybrid" } else { "classical" },
                );
            });
        }
        // The timeline.
        let (x0, x1) = (20.0, 390.0);
        let x = |m: u32| x0 + (x1 - x0) * f64::from(m) / f64::from(HORIZON);
        let (ty, th) = (100.0, 120.0);
        for (a, b) in CALIBRATION {
            svg.rect((x(a), ty, x(b) - x(a), th), 2.0, "lf-fill-warn");
            svg.text(
                ((x(a) + x(b)) / 2.0, ty + th + 14.0),
                "lf-mid lf-tiny",
                "calibration",
            );
        }
        for m in (0..=HORIZON).step_by(30) {
            svg.line((x(m), ty - 4.0), (x(m), ty + th), "lf-rule");
            svg.text((x(m), ty - 8.0), "lf-mid lf-tiny lf-muted", &format!("{m}"));
        }
        let slots = self.slots();
        let row = th / JOBS.len() as f64;
        for (k, slot) in slots.iter().enumerate() {
            let (name, _, hybrid) = JOBS[slot.job];
            let y = ty + row * k as f64 + 3.0;
            if slot.start > slot.ready {
                svg.line(
                    (x(slot.ready), y + row / 2.0 - 3.0),
                    (x(slot.start), y + row / 2.0 - 3.0),
                    "lf-bad-line lf-dash",
                );
            }
            let end = slot.end.min(HORIZON);
            if slot.start < HORIZON {
                svg.rect(
                    (x(slot.start), y, x(end) - x(slot.start), row - 6.0),
                    2.0,
                    if hybrid { "lf-c1" } else { "lf-c2" },
                );
                svg.text(
                    ((x(slot.start) + x(end)) / 2.0, y + row / 2.0),
                    "lf-mid lf-small",
                    name,
                );
            }
        }
        let lines = [
            format!(
                "Order {}: ends at minute {}.",
                self.order_text(),
                self.makespan()
            ),
            if self.waits() == 0 {
                "No job waits for the QPU.".to_owned()
            } else {
                format!(
                    "{} waited {} minutes for the QPU (dashed).",
                    if self.waits() == 1 {
                        "1 job".to_owned()
                    } else {
                        format!("{} jobs", self.waits())
                    },
                    self.waited()
                )
            },
            format!(
                "QPU busy {} of {} minutes: {}.",
                self.busy(),
                self.makespan(),
                percent((self.utilisation() * 1000.0).round() / 1000.0)
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 252.0 + 18.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("reset", "Reset", true)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reset") {
            self.order = (0..JOBS.len()).collect();
        } else if let Some(j) = action.hit("job:").and_then(|j| j.parse::<usize>().ok())
            && let Some(pos) = self.order.iter().position(|&o| o == j)
        {
            let job = self.order.remove(pos);
            self.order.insert(0, job);
        }
    }

    fn readout(&self) -> String {
        let waits = if self.waits() == 0 {
            "no job waits for the QPU".to_owned()
        } else {
            format!(
                "{} {} {} minutes for the QPU",
                self.waits(),
                if self.waits() == 1 {
                    "job waits"
                } else {
                    "jobs wait"
                },
                self.waited()
            )
        };
        format!(
            "In the order {} the queue ends at minute {}, {}, and the QPU is busy {} of those minutes, {}.",
            self.order_text(),
            self.makespan(),
            waits,
            self.busy(),
            percent((self.utilisation() * 1000.0).round() / 1000.0)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "waits" => is(want, self.waits() as f64),
            "end_max" => want
                .parse::<u32>()
                .is_ok_and(|most| self.makespan() <= most),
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

    fn choose(id: &str, k: usize) -> Action {
        Action::Pick(id.to_owned(), k)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.hardware.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        for o in options {
                            all.push_str(o);
                        }
                    }
                }
            }
            all.push('\n');
        }
        all
    }

    const IDS: [&str; 4] = ["qhw-run", "qhw-hall", "qhw-hybrid", "qhw-sched"];

    #[test]
    fn the_lesson_keeps_the_bar() {
        let lesson = hardware();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut run = 0;
        for (k, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {k}");
            } else {
                run = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[k + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: the lab"));
        let all = words(&lesson);
        for bad in ['—', '\u{0304}', '\u{0305}', '\u{0302}'] {
            assert!(!all.contains(bad), "{bad:?} in the text");
        }
        assert!(all.contains("as of December 2026"));
        // Outside code blocks the markup closes what it opens, and a lone
        // asterisk (T2*) stays alone on its line.
        let mut fenced = false;
        for line in all.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            } else if !fenced {
                let prose: String = line.split('`').step_by(2).collect();
                assert_eq!(line.matches('`').count() % 2, 0, "{line}");
                assert_eq!(prose.matches("**").count() % 2, 0, "{line}");
                let stars = prose.replace("**", "").matches('*').count();
                assert!(stars.is_multiple_of(2) || stars == 1, "{line}");
            }
        }
        assert!(!fenced, "a code block is left open");
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        for id in IDS {
            assert!(figure(&fig(id)).is_some());
        }
    }

    #[test]
    fn the_worked_estimate_is_as_the_text_gives_it() {
        let f = Run::new(&fig("qhw-run"));
        assert_eq!((f.ones(), f.twos()), (40, 20));
        assert!((0.997_f64.powi(40) - 0.887).abs() < 5e-4);
        assert!((0.99_f64.powi(20) - 0.818).abs() < 5e-4);
        assert!((0.95_f64.powi(4) - 0.815).abs() < 5e-4);
        assert!((f.success() - 0.591).abs() < 5e-4);
        let ns = f.duration().expect("LUMI-Q gives times");
        assert!((ns - 1_700.0).abs() < 1e-9);
        assert!((ns / 20_000.0 - 0.085).abs() < 1e-9);
        // 20 µs over 120 ns: about 166 CZ in a row.
        assert_eq!((20_000.0_f64 / 120.0).floor(), 166.0);
        assert!(f.readout().contains("0.591"));
    }

    #[test]
    fn the_deepest_circuits_are_as_the_explanation_says() {
        let mut f = Run::new(&fig("qhw-run"));
        assert_eq!(f.deepest(), 15);
        assert!((f.success_at(15) - 0.503).abs() < 5e-4);
        assert!((f.success_at(16) - 0.487).abs() < 5e-4);
        let layer = 0.997_f64.powi(4) * 0.99_f64.powi(2);
        assert!((layer - 0.968).abs() < 5e-4);
        f.act(&set("depth", 15.0));
        assert!((f.duration().unwrap_or(0.0) - 2_550.0).abs() < 1e-9);
        // Twelve qubits: one layer is already below one half.
        f.act(&set("width", 12.0));
        assert_eq!(f.deepest(), 0);
        assert!((0.95_f64.powi(12) - 0.54).abs() < 5e-3);
        f.act(&set("width", 4.0));
        f.act(&choose("device", 1));
        assert_eq!(f.deepest(), 31);
        assert!(f.draw().contains("no T2"));
        f.act(&choose("device", 2));
        assert_eq!(f.deepest(), 25);
        assert!(f.draw().contains("no gate time"));
        assert!(f.draw().contains("not counted"));
    }

    #[test]
    fn the_run_goal_is_reachable() {
        let lesson = hardware();
        let (mut f, g) = goal(&lesson, "deepest");
        assert!(!f.reached(&g));
        f.act(&set("depth", 14.0));
        assert!(!f.reached(&g));
        f.act(&set("depth", 16.0));
        assert!(!f.reached(&g));
        f.act(&set("depth", 15.0));
        assert!(f.reached(&g));
        f.act(&choose("device", 1));
        assert!(!f.reached(&g));
    }

    #[test]
    fn the_success_question_is_computed() {
        let lesson = hardware();
        let (value, tolerance) = asked(&lesson, "success");
        let p = 0.993_f64.powi(100);
        assert!((p - value).abs() < tolerance / 2.0);
        assert!((100.0 * 0.993_f64.ln() + 0.7025).abs() < 5e-4);
        assert!((0.5_f64.powf(1.0 / 1000.0) - 0.999_307).abs() < 1e-6);
        // Half the success lost in about 69 gates at 99%, 693 at 99.9%.
        assert_eq!((0.5_f64.ln() / 0.99_f64.ln()).round(), 69.0);
        assert_eq!((0.5_f64.ln() / 0.999_f64.ln()).round(), 693.0);
    }

    #[test]
    fn the_hall_numbers_hold() {
        let lesson = hardware();
        let (value, _) = asked(&lesson, "systems");
        let spec = question(&lesson, "systems")
            .figure
            .as_ref()
            .expect("a figure");
        let f = Hall::new(spec);
        assert_eq!(f.physical(), 970);
        assert_eq!(f.systems() as f64, value);
        assert!((f.area() - 47.9).abs() < 0.05);
        assert!((f.power() - 182.0).abs() < 1e-9);
        assert!((f.power() / GPU_RACK - 3.2).abs() < 0.02);
        assert!((GPU_RACK - 57.2).abs() < 1e-9);
        assert!(f.reached("systems=7&fits=0"));
        assert!(f.draw().contains("does not fit"));
        // Three Radiance footprints fit 25 m², four do not.
        assert!(3.0 * SYSTEMS[0].area <= ROOM && 4.0 * SYSTEMS[0].area > ROOM);
        assert_eq!(patch(7), 97);
    }

    #[test]
    fn the_largest_distance_for_the_room_is_found() {
        let mut f = Hall::new(&fig("qhw-hall"));
        assert!(!f.reached("logical=4&largest_d=1"));
        f.act(&set("logical", 4.0));
        f.act(&set("d", 7.0));
        assert!(f.reached("logical=4&largest_d=1"));
        f.act(&set("d", 9.0));
        assert!(!f.reached("largest_d=1"));
        // IBEX Q1: 12 qubits a system, 2 m² each.
        f.act(&choose("system", 1));
        f.act(&set("d", 3.0));
        assert_eq!(f.systems(), 6);
        assert!(f.readout().contains("AQT IBEX Q1"));
    }

    #[test]
    fn the_variational_job_is_as_the_text_works_it() {
        let lesson = hardware();
        let (value, tolerance) = asked(&lesson, "walltime");
        let f = Hybrid::new(&fig("qhw-hybrid"));
        assert_eq!(f.parts(), [8.0, 3.0, 2.0]);
        assert!((f.wall() - 2_600.0).abs() < 1e-9);
        assert!((f.wall() / 60.0 - value).abs() < tolerance / 2.0);
        assert!((f.billed() - 1_600.0).abs() < 1e-9);
        assert!((f.billed() / f.wall() - 0.62).abs() < 0.005);
        assert!((1_600.0_f64 / 60.0 - 26.7).abs() < 0.05);
        assert!((1.0 / 20_000.0_f64.sqrt() - 0.007).abs() < 5e-4);
        // VLQ's guide: its three worked examples.
        let billed = |jobs: f64, shots: f64, circuit: f64| {
            jobs * (shots * (circuit + 350e-6)).max(LEAST_JOB)
        };
        assert!((billed(4.0, 1_000.0, 50e-6) - 3.6).abs() < 1e-9);
        assert!((billed(3.0, 10_000.0, 50e-6) - 12.0).abs() < 1e-9);
        assert!((billed(1.0, 10_000.0, 20e-6) - 3.7).abs() < 1e-9);
        assert!(f.readout().contains("43.3 min"));
    }

    #[test]
    fn the_hybrid_goals_are_reachable() {
        let lesson = hardware();
        let (mut f, g) = goal(&lesson, "queue");
        assert!(!f.reached(&g));
        f.act(&set("wait", 8.0));
        assert!(!f.reached(&g), "equal to the QPU is not larger");
        f.act(&set("wait", 9.0));
        assert!(f.reached(&g));
        assert!(f.readout().contains("63.3 min"));
        // Halving with one input: fewer shots or fewer iterations.
        let mut f = Hybrid::new(&fig("qhw-hybrid"));
        let halve = "half=1&changed_max=1";
        assert!(!f.reached(halve));
        f.act(&set("shots", 4_000.0));
        assert!(!f.reached(halve));
        f.act(&set("shots", 3_500.0));
        assert!(f.reached(halve));
        f.act(&set("classical", 0.0));
        assert!(!f.reached(halve), "two inputs changed");
        let mut f = Hybrid::new(&fig("qhw-hybrid"));
        f.act(&set("iterations", 100.0));
        assert!(f.reached(halve));
        // Few shots meet the 0.9 s floor.
        f.act(&set("shots", 500.0));
        assert!((f.parts()[0] - LEAST_JOB).abs() < 1e-12);
    }

    #[test]
    fn the_schedule_is_computed() {
        let f = Sched::new(&fig("qhw-sched"));
        let slots = f.slots();
        let starts: Vec<u32> = slots.iter().map(|s| s.start).collect();
        assert_eq!(starts, [0, 40, 55, 65, 75]);
        assert_eq!((f.waits(), f.waited(), f.makespan()), (1, 20, 90));
        assert_eq!(f.busy(), 45);
        assert!((f.utilisation() - 0.5).abs() < 1e-12);
        let g = Sched::new(&fig("qhw-sched").set("order", "ADCBE"));
        assert_eq!((g.waits(), g.makespan()), (0, 70));
        assert!((g.utilisation() - 45.0 / 70.0).abs() < 1e-12);
        assert!((g.utilisation() - 0.64).abs() < 0.005);
        // A hybrid job ending exactly when calibration starts does not wait.
        assert_eq!(clear_of_calibration(15, 15), 15);
        assert_eq!(clear_of_calibration(25, 10), 40);
        assert_eq!(clear_of_calibration(85, 10), 100);
    }

    #[test]
    fn the_schedule_goal_is_reachable() {
        let lesson = hardware();
        let (mut f, g) = goal(&lesson, "nowait");
        assert!(!f.reached(&g));
        // Move to front, in reverse: E, B, C, D, A gives A D C B E.
        for job in [4, 1, 2, 3, 0] {
            f.act(&hit(&format!("job:{job}")));
        }
        assert!(f.reached(&g));
        assert!(f.readout().contains("A, D, C, B, E"));
        assert!(f.draw().contains("No job waits"));
        f.act(&press("reset"));
        assert!(!f.reached(&g));
        assert!(f.draw().contains(r#"data-hit="job:0""#));
    }

    #[test]
    fn the_duty_cycle_is_computed() {
        let lesson = hardware();
        let (value, tolerance) = asked(&lesson, "duty");
        let duty = 345.0 / 365.0 * 50.0 / 60.0;
        assert!((duty * 100.0 - value).abs() < tolerance / 3.0);
        assert!((345.0_f64 / 365.0 - 0.945).abs() < 5e-4);
        assert!((100.0_f64 - 100.0 / 6.0 - 2000.0 / 365.0 - 77.85).abs() < 0.005);
    }

    #[test]
    fn the_numbers_quoted_add_up() {
        // IQM Radiance's footprint.
        assert!((SYSTEMS[0].area - 6.838).abs() < 1e-9);
        // Quantum volumes as powers of two.
        assert_eq!((1 << 5, 1 << 6, 1 << 7), (32, 64, 128));
        // VLQ's worst case a shot.
        assert!((SHOT - (50e-6 + 350e-6)).abs() < 1e-15);
    }

    #[test]
    fn every_figure_draws_after_every_control() {
        for id in IDS {
            let mut f = figure(&fig(id)).expect("figure");
            let (w, _) = f.size();
            assert!(w <= 400);
            assert!(f.readout().ends_with('.'));
            for control in f.controls() {
                let action = match control {
                    Control::Slider { id, min, .. } => Action::Set(id.to_owned(), min),
                    Control::Toggle { id, .. } | Control::Button { id, .. } => {
                        Action::Press(id.to_owned())
                    }
                    Control::Pick { id, .. } => Action::Pick(id.to_owned(), 0),
                };
                f.act(&action);
                assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
            }
        }
    }
}
