//! Lesson 8: software stacks: modules, Spack, EasyBuild.
//!
//! Its figures: a module tree of core, compiler and MPI levels that you
//! load from and swap in, with Lmod's rules for a changed `MODULEPATH`; six
//! packages of the model's own recipes that it concretises from a spec you
//! edit, drawing the DAG with each node's hash and what must be built anew;
//! and binaries built for nine CPU targets against the nodes of three
//! clusters, by archspec's graph of targets.
//!
//! Lmod is pinned at 9.5.1 (tag of 30 November 2026): its `docs/source`
//! (`010_user.rst`, `080_hierarchy.rst`, `090_configuring_lmod.rst`) and
//! `src/myGlobals.lua`, read on 10 December 2026. Spack at v1.2.2 (20 July
//! 2026): its `CHANGELOG.md`, `lib/spack/docs` (`spec_syntax.rst`,
//! `repositories.rst`, `environments.rst`, `build_settings.rst`,
//! `config_yaml.rst`), `etc/spack/defaults/base/*.yaml`,
//! `lib/spack/spack/hash_types.py`, `spec.py`, `util/hash.py` and archspec's
//! `microarchitectures.json` as vendored there; the `builtin` packages from
//! `spack-packages` branch `releases/v2026.06` (commit d4f7c711, the branch
//! v1.2.2's `repos.yaml` names). EasyBuild 5.4.2 from PyPI: its easyconfigs
//! and `easybuild/toolchains/compiler/gcc.py`,
//! `easybuild/tools/toolchain/compiler.py`. LUMI's documentation pages
//! "Software stacks" and "GPU nodes - LUMI-G", and EESSI's documentation
//! ("Overview", "Filesystem layer", "Software layer", "CPU targets", "Setting up your
//! environment"), read on 10 December 2026. SURF's pages on Snellius returned
//! HTTP 401 that day and are not used.
//!
//! Every output shown was printed on the learner's laptop `laptopthree` on
//! 10 December 2026 by Spack 1.2.2, EasyBuild 5.4.2 and Lmod 8.7.60 (Ubuntu
//! 26.04's package), or read there and on the other two laptops; `ldd` was
//! run on the machine this was written on.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![stacks()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "stk-modules" => Box::new(Modules::new(spec)),
        "stk-concretise" => Box::new(Concretise::new(spec)),
        "stk-target" => Box::new(Targets::new(spec)),
        _ => return None,
    })
}

// The numbers of the text, as printed on laptopthree.

/// Nodes of `spack spec hdf5 +mpi ^openmpi`.
const DAG_NODES: usize = 49;
/// Nodes whose hash changed against that DAG, for each change.
const FORTRAN_CHANGED: usize = 1;
const ZOPT_CHANGED: usize = 25;
const CUDA_CHANGED: usize = 13;
const CUDA_ADDED: usize = 3;
const V3_CHANGED: usize = 45;
const GCC16_CHANGED: usize = 46;
/// Bytes of the environment's `spack.lock`.
const LOCK_BYTES: u128 = 79_633;
/// Easyconfigs `eb HDF5-1.14.6-gompi-2025a.eb --dry-run --robot` listed, and
/// how many of their modules end in `-GCCcore-14.2.0`.
const DRY_RUN: usize = 56;
const GCCCORE: usize = 35;
/// The signal number of SIGILL (`kill -l 4` printed `ILL`).
const SIGILL: u32 = 4;

/// The exit status a shell reports for a process killed by `signal`.
fn killed_status(signal: u32) -> u32 {
    128 + signal
}

/// Install prefixes for `hdf5 +mpi` over every pair of `compilers` and
/// `mpis`, each stack built with one compiler throughout, not counting the
/// compilers: zlib-ng once per compiler, each MPI and each hdf5 once per
/// pair.
fn prefixes(compilers: usize, mpis: usize) -> usize {
    compilers + 2 * compilers * mpis
}

/// The slip of building zlib-ng once per pair too.
fn prefixes_per_pair(compilers: usize, mpis: usize) -> usize {
    3 * compilers * mpis
}

#[allow(clippy::too_many_lines)]
fn stacks() -> Lesson {
    let tree = Modules::after(&["gcc/12.3", "openmpi"]);
    let visible = tree.visible().len();
    let matrix = prefixes(3, 2);
    let matrix_slip = prefixes_per_pair(3, 2);
    let rebuilt = Concretise::with(Ask {
        mpi: 1,
        zopt_off: true,
        ..Ask::default()
    })
    .to_build()
    .len();
    let status = killed_status(SIGILL);
    Lesson::new(
        "schedulers",
        "stacks",
        "Software stacks: modules, Spack, EasyBuild",
        35,
    )
    .summary("Use a cluster's module tree and predict what a compiler swap does to it, read a Spack spec and its concretised DAG and say what a change rebuilds, compare EasyBuild's fixed toolchains with Spack's solver, and choose the CPU target a binary can run under on every partition.")
    .text(
        r##"
*Batch on Kubernetes: Kueue and Volcano* ended on the software a job runs. On your laptop that question has one answer: `sudo apt install libhdf5-dev`, and Ubuntu's one build of HDF5, made for every x86-64 processor and linked against one MPI, lands in `/usr`. A cluster cannot work that way. Its users are not root. One project needs HDF5 1.12 because its results were produced with it, another needs 1.14; one group builds with GCC, another with a vendor's compiler, and a library built with one cannot always be linked with code built by the other. The machine was bought for speed, so its software is compiled for its own processors (the SIMD lessons of *Performance engineering*) and against its own interconnect (the MPI of *Parallel programming*). So a site installs each build in its own directory, hundreds of packages in several versions side by side, and gives every user a way to put the builds they choose on their own `PATH`.

That way is **environment modules**. A module file is a short script that edits environment variables, and nothing else: loading one installs nothing. This one sets up a GCC 12.3, from a tree of modules written for this lesson on his laptop `laptopthree` (they point at directories that do not exist; only the variables matter):

```
$ module show gcc/12.3 2>&1 | head -20
----------------------------------------------------------------------------
   /home/rafael/learn-infra/schedulers.stacks/modules/Core/gcc/12.3.lua:
----------------------------------------------------------------------------
whatis("GCC 12.3 compilers")
family("compiler")
prepend_path("PATH","/sw/gcc/12.3/bin")
prepend_path("LD_LIBRARY_PATH","/sw/gcc/12.3/lib64")
setenv("CC","gcc")
prepend_path("MODULEPATH","/home/rafael/learn-infra/schedulers.stacks/modules/Compiler/gcc/12.3")
```

`module load` runs it forwards (each `prepend_path` puts a directory in front), `module unload` runs it backwards. The tool most sites use to do this is **Lmod**, written in Lua at TACC; the course pins Lmod 9.5.1 (tagged 30 November 2026). The laptops have Ubuntu 26.04's package, `lmod` 8.7.60, installed on `laptopthree` for this lesson: every Lmod output below is 8.7.60's. The last line of the file is the interesting one: loading a compiler changes `MODULEPATH`, the list of directories Lmod looks in.
"##,
    )
    .text(
        r##"
**The hierarchy.** Lmod 9.5.1's documentation: "a user loads a compiler which extends the **MODULEPATH** to make available the modules that are built with the currently loaded compiler (similarly for the mpi stack)." Its suggested layout has three levels: `Core` for modules that depend on neither, `Compiler/<compiler>/<version>` for packages built with one compiler, and `MPI/<compiler>/<version>/<mpi>/<version>` for packages built with one compiler and MPI pair. The lesson's tree, nine module files in that layout: `Core` holds `gcc/12.3`, `gcc/13.2` and `cmake/3.31`; GCC 12.3 has `openmpi/4.1.6` and `mpich/4.2.3` built with it, GCC 13.2 only `openmpi/5.0.5`; and each of those three MPIs has an `hdf5/1.14.6` built against it. On a fresh login (the hints Lmod prints at the end left out):

```
$ module avail

----------- /home/rafael/learn-infra/schedulers.stacks/modules/Core -----------
   cmake/3.31    gcc/12.3    gcc/13.2 (D)

  Where:
   D:  Default Module

$ module spider hdf5

----------------------------------------------------------------------------
  hdf5: hdf5/1.14.6
----------------------------------------------------------------------------

    You will need to load all module(s) on any one of the lines below before the "hdf5/1.14.6" module is available to load.

      gcc/12.3  mpich/4.2.3
      gcc/12.3  openmpi/4.1.6
      gcc/13.2  openmpi/5.0.5
```

`avail` lists what is on the `MODULEPATH` now; `spider` searches every module the tree could reach, and says what to load first. Loading one that is not on the path fails, here after a `module purge`:

```
$ module load openmpi
Lmod has detected the following error: These module(s) or extension(s) exist
but cannot be loaded as requested: "openmpi"
   Try: "module spider openmpi" to see how to load the module(s).
```

With GCC 12.3, Open MPI and HDF5 loaded, swap the compiler:

```
$ module swap gcc gcc/13.2

Due to MODULEPATH changes, the following have been reloaded:
  1) hdf5/1.14.6

The following have been reloaded with a version change:
  1) gcc/12.3 => gcc/13.2     2) openmpi/4.1.6 => openmpi/5.0.5
```

The documentation's rule: "When **MODULEPATH** changes, Lmod unloads any modules which are not currently in the **MODULEPATH** and then tries to reload all the previously loaded modules. Any modules which are not available are marked as inactive. Those inactive modules become active if found with new **MODULEPATH** changes." With MPICH loaded instead, the same swap printed `Inactive Modules:` with `1) hdf5     2) mpich` under it, and afterwards `MPI_HOME` and `HDF5_DIR` were empty. `family("compiler")` and `family("mpi")` keep one of each loaded: the user guide says Lmod "will not load another compiler modulefile", but the source sets `LMOD_AUTO_SWAP` to `yes` by default ("Swap instead of Error when there is a family conflict"), as the configuration page also says, and `module load mpich` over Open MPI printed `Lmod is automatically replacing "openmpi/4.1.6" with "mpich/4.2.3".` Follow the source.
"##,
    )
    .figure(
        fig("stk-modules"),
        "The tree of module files built on `laptopthree`, as a model. Pick a module and load it, or purge. The model's rules are Lmod's, from the 9.5.1 documentation and source and as 8.7.60 behaved on the laptop: `module avail` shows the modules in the directories of `MODULEPATH`; a name without a version loads the highest version visible; loading a name already loaded replaces it (Lmod's \"One Name\" rule), and loading a second member of a family replaces the first (auto-swap, the default); after any change of `MODULEPATH` each loaded module outside it is reloaded by name if a module of that name is visible, else marked inactive, and inactive ones come back as soon as they are visible again. Left out: unloading one module, marked defaults, sticky modules and the spider cache.",
    )
    .goal(
        "inactive",
        "Load modules and swap the compiler so that Lmod marks the MPI library inactive.",
        fig("stk-modules"),
        "inactive=mpich",
        "Load `gcc/12.3`, then `mpich`, then `gcc/13.2`. No MPICH was built with GCC 13.2, so after the swap `Compiler/gcc/12.3` is off the `MODULEPATH`, `mpich` has nothing to reload from and becomes inactive, and so does any `hdf5` built on it. Load `gcc/12.3` again and both come back (the laptop printed `Activating Modules:` above the two).
\nWith `openmpi` instead, the swap \"succeeds\", and that is the quieter trap: Lmod reloads `openmpi/5.0.5` in place of `4.1.6`. A program you linked against 4.1.6 now finds 5.0.5's libraries first on `LD_LIBRARY_PATH`. On a terminal both cases are three printed lines; in a batch script they are lines in the job's log, and the script goes on.",
    )
    .hint("Choose the MPI that only one of the two compilers has.")
    .number(
        "visible",
        "On a fresh login with the figure's tree, you type `module load gcc/12.3 openmpi`. How many modules does `module avail` list now?",
        visible as f64,
        "modules",
        &format!(
            "{visible}: the three of `Core` (`cmake/3.31`, `gcc/12.3`, `gcc/13.2`), the two built with GCC 12.3 (`mpich/4.2.3`, `openmpi/4.1.6`), and the one built with GCC 12.3 and Open MPI 4.1.6 (`hdf5/1.14.6`). `module -t avail` on the laptop listed exactly those six under three directories.
\nThe tempting 5 is what `avail` showed after `gcc/12.3` alone: loading Open MPI opens the third level too. And 9 is every module file in the tree, which is what `module spider` knows about: the other two `hdf5` builds and `openmpi/5.0.5` exist, but not on this `MODULEPATH`."
        ),
    )
    .with(fig("stk-modules"))
    .text(
        r##"
**Site stacks by the year.** A site's whole tree is rebuilt now and then with a new compiler and MPI, and the old one is kept for a while. LUMI's page "Software stacks" (read 10 December 2026): "Each version of the LUMI software stack is based on the version of the Cray Programming Environment with the same version number", so `LUMI/24.03` goes with the Cray PE 24.03 (its example `module avail` lists `LUMI/22.08` to `LUMI/24.03`, as LUMI's page listed them on 10 December 2026; `module avail LUMI` on the machine shows what is there now). Loading one picks a **partition module** for the node type: `module load LUMI/24.03 partition/L` "will load the software stack for the login nodes", while "software compiled in partition/C may offer better performance on the compute nodes of LUMI-C as software in that partition is specifically optimized for the zen3 "Milan" CPUs in those nodes." And: "Failing to specify a specific version of the LUMI module may cause problems when the default is changed on the system, and jobs already in the queue may fail for that reason." Name the year in every job script. SURF's pages on Snellius's software environments answered HTTP 401 to this lesson's reading on 10 December 2026, so this lesson names none of them: look for the same scheme, a module per year, on SURF's own pages.

LUMI's stack is "managed mostly with EasyBuild". **EasyBuild** builds from an **easyconfig**, one small Python-syntax file per package, version and **toolchain**: a fixed compiler and MPI and maths libraries that a generation of easyconfigs is built with. From EasyBuild 5.4.2's own easyconfigs, the `foss` toolchain (GCC, Open MPI, FlexiBLAS, FFTW, ScaLAPACK) by generation:

- `foss-2024a`: GCC 13.3.0 and Open MPI 5.0.3
- `foss-2025a`: GCC 14.2.0 and Open MPI 5.0.7
- `foss-2025b`: GCC 14.3.0 and Open MPI 5.0.8
- `foss-2026.1`: GCC 15.2.0 and Open MPI 5.0.10

(`foss-2025a.eb` also fixes FlexiBLAS 3.4.5, FFTW 3.3.10 and ScaLAPACK 2.2.2; its description still says OpenBLAS, but the dependency list is what is built.) An easyconfig names its toolchain and exact versions of its dependencies, and nothing is chosen at build time.
"##,
    )
    .text(&format!(
        r##"
EasyBuild 5.4.2 ran on `laptopthree` from a throwaway Python virtual environment (`pip install easybuild==5.4.2`), with everything it writes kept in the lesson's folder. The easyconfig of HDF5 for `gompi-2025a` (`foss` without the maths libraries):

```
name = 'HDF5'
# Note: Odd minor releases are only RCs and should not be used.
version = '1.14.6'
[...]
toolchain = {{'name': 'gompi', 'version': '2025a'}}
toolchainopts = {{'pic': True, 'usempi': True}}
[...]
dependencies = [
    ('zlib', '1.3.1'),
    ('Szip', '2.1.1'),
]
```

`eb HDF5-1.14.6-gompi-2025a.eb --dry-run --robot` resolves every dependency to the exact easyconfig each one names and lists what it would build: {DRY_RUN} easyconfigs, from `M4/1.4.19` to `HDF5/1.14.6-gompi-2025a`, {GCCCORE} of them with modules ending `-GCCcore-14.2.0`, built with the `GCCcore/14.2.0` that the list also holds, beside `GCC/14.2.0`. Nothing was built. Its configuration printed `modules-tool (D) = Lmod`, `module-syntax (D) = Lua`, `module-naming-scheme (D) = EasyBuildMNS` (a flat tree: `HDF5/1.14.6-gompi-2025a`, the toolchain in the version; a hierarchical scheme is an option) and `rpath (D) = True`. And in 5.4.2's source the toolchain option `optarch` is on by default, which for GCC on x86-64 means `-march=native`: a stack is built for the processor of the machine that builds it. On LUMI, the `EasyBuild-user` module "will enable installing software with EasyBuild" in your own space, on top of the central stack.

So the tree of a site is a matrix: each compiler, each MPI built with it, each library built with each pair, each in its own **install prefix** (the directory a build is installed in).
"##
    ))
    .number(
        "prefixes",
        "A site builds `hdf5 +mpi` for every pair of 3 compilers and 2 MPI libraries, each stack with one compiler throughout. HDF5 needs zlib-ng, which needs only a compiler. Not counting the compilers themselves, how many install prefixes does the matrix hold?",
        matrix as f64,
        "prefixes",
        &format!(
            "{matrix}: zlib-ng once per compiler (3), each MPI once per compiler (3 × 2 = 6), and HDF5 once per pair (6). A package is built once for each distinct set of things it depends on, and zlib-ng depends on the compiler only.
\nThe tempting {matrix_slip} builds zlib-ng once per pair, as if it depended on the MPI too. It does not, so Spack gives it the same hash in both pairs of one compiler, and an EasyBuild tree keeps it at the compiler's level. The count grows as a product all the same: one more compiler adds 1 + 2 + 2 prefixes."
        ),
    )
    .hint("Ask, for each package, what it is built with: zlib-ng needs a compiler, the MPI a compiler, HDF5 both.")
    .text(
        r##"
**Spack** turns the matrix into a search. Spack 1.2.2 (20 July 2026) keeps its recipes apart: since v1.0 "The Spack `builtin` package repository no longer lives in the Spack git repository", and 1.2.2's own `repos.yaml` names the branch `releases/v2026.06` of `spack-packages` (`laptopthree` has no `git`, so that branch came as an archive, commit d4f7c711 of 20 June 2026). A **package** is a recipe, `package.py`, a Python class with versions, variants and dependencies. Part of `zlib_ng/package.py`:

```
class ZlibNg(AutotoolsPackage, CMakePackage):
    """zlib replacement with optimizations for next generation systems."""
[...]
    version("2.3.3", sha256="f9c65aa9c852eb8255b636fd9f07ce1c406f061ec19a2e7d508b318ca0c907d1")
    version("2.3.2", sha256="6a0561b50b8f5f6434a6a9e667a67026f2b2064a1ffa959c6b2dae320161c2a8")
[...]
    variant("compat", default=True, description="Enable compatibility API")
    variant("opt", default=True, description="Enable optimizations")
```

A **spec** asks for a build, as loosely as you like: `hdf5@1.14 +mpi ^openmpi` is HDF5 at some 1.14 version (`@`), with the variant `mpi` on (`+`; `~` is off), depending somewhere below on Open MPI (`^`). The documentation of spec syntax: "Transitive dependencies come after the `^` sigil, and they always refer to the root package", and "Direct dependencies come after the `%` sigil". `mpi` is a **virtual** package: `spack providers mpi` listed 18 packages that provide it, Open MPI and MPICH among them. **Concretisation** turns this abstract spec into one full DAG: every node with its version, variants, compiler and target. Spack does it with a logic solver, clingo, which the first `spack spec` installed from a binary cache (its line began `==> Installing "clingo-bootstrap@=spack` and ended `from a buildcache`). On `laptopthree` (two of 49 lines):

```
$ spack spec -l --no-install-status hdf5 +mpi ^openmpi
fjsrhe7  hdf5@1.14.6~cxx~fortran~hl~ipo~java~map+mpi+shared~subfiling~szip~threadsafe+tools api=default build_system=cmake build_type=Release generator=make platform=linux os=ubuntu26.04 target=skylake %c=gcc@15.2.0
doswanf      ^cmake@3.31.11~doc+ncurses+ownlibs~qtgui build_system=generic build_type=Release platform=linux os=ubuntu26.04 target=skylake %c,cxx=gcc@15.2.0
```

Asking for `hdf5@1.14 +mpi ^openmpi` gave the same hash, `fjsrhe7`: the solver picked 1.14.6 either way. `spack solve` showed it at work: `Best of 7 considered solutions.`, ranked on criteria such as `version badness (roots)`, `default values of variants not being used (roots)` and `number of packages to build (vs. reuse)`.
"##,
    )
    .text(
        r##"
**The hash.** The seven characters on the left begin each node's DAG hash. In 1.2.2's source it is the SHA-1 of the node's description (name, version, variants, its target, the hashes of its build, link, run and test dependencies, and a hash of the recipe itself), written in base32: 32 characters. A node's hash therefore changes when anything below it changes, and nothing above it matters. The hash ends the **install prefix**. Installing one small package, at `-j2` (two compile jobs), took 33 seconds in all (`real 0m32.866s`), with three small dependencies:

```
$ time spack install -j2 zlib-ng
[e] ublhg65 glibc@2.43 /usr (0s)
[e] cl66sen gcc@15.2.0 /usr (0s)
[...]
[+] 64bocl5 gmake@4.4.1 /home/rafael/learn-infra/schedulers.stacks/spack-1.2.2/opt/spack/linux-skylake/gmake-4.4.1-64bocl5bxudgxjwmsmxopd4u646oufim (12s)
[...]
[+] lacpooj zlib-ng@2.3.3 /home/rafael/learn-infra/schedulers.stacks/spack-1.2.2/opt/spack/linux-skylake/zlib-ng-2.3.3-lacpoojkfvftk4uvko5n7fvdf5bkl3yv (18s)
```

`[e]` marks an external, found on the system and not built; the default layout is `{architecture.platform}-{architecture.target}/{name}-{version}-{hash}` under `$spack/opt/spack`. Two builds that differ in anything get two prefixes, side by side.

The solver also says no. The documentation: "Spack allows only a single configuration of each package, where that is needed for consistency", so one DAG holds one MPI. And recipes declare conflicts; `hdf5/package.py` has `conflicts("+mpi", "^mpich@4.0:4.0.3")`:

```
$ spack spec hdf5 +mpi ^openmpi ^mpich
==> Error: Spack concretizer internal error. Please submit a bug report at https://github.com/spack/spack and include the command and environment if applicable.
    hdf5+mpi ^mpich ^openmpi is unsatisfiable
$ spack spec hdf5 +mpi ^mpich@4.0.2
==> Error: failed to concretize `hdf5+mpi ^mpich@4.0.2` for the following reasons:
     1. hdf5: '+mpi' conflicts with '^mpich@4.0:4.0.3'
[...]
```

The first is an impossible request that 1.2.2 reports as an internal error (my reading: the solver found no answer, and nothing crashed). The figure runs a concretiser of its own on six packages.
"##,
    )
    .figure(
        fig("stk-concretise"),
        "Six packages of the model's own recipes, after Spack's: `hdf5` (variants `mpi`, on, and `fortran`, off; needs `zlib-ng`, `cmake` to build, and an `mpi` provider when `+mpi`; conflicts with `^mpich@4.0:4.0.3` when `+mpi`, as the real recipe does), `cmake` (needs `zlib-ng`), `zlib-ng` (variant `opt`, on), `openmpi` (5.0.10) and `mpich` (4.3.2 and 4.0.2), which provide `mpi` and need `hwloc` (variant `cuda`, off). Edit the spec with the controls. What it keeps of Spack's solver: one node per package and one provider of `mpi`, the newest version that fits, defaults for variants you do not set, recipe conflicts, a `^` constraint must name a node of the DAG, and a hash that covers a node's own settings and its dependencies' hashes. What it drops: optimisation over many solutions, compilers and targets as nodes, the recipe's own hash, and reuse. Its hash is the model's (FNV-1a, 7 base32 characters), not Spack's SHA-1. A node is marked to build when its hash is not in the installed DAG of `hdf5+mpi ^openmpi`, the starting spec.",
    )
    .goal(
        "twompi",
        "Write a spec that cannot be concretised because it names two providers of MPI.",
        fig("stk-concretise"),
        "twompi=1",
        "`hdf5+mpi ^openmpi ^mpich`. Each `^` is a constraint on the one DAG, and one DAG has one `mpi` provider, so no solution satisfies both: Spack 1.2.2 said `hdf5+mpi ^mpich ^openmpi is unsatisfiable`, wrapped in its \"internal error\" message.
\nThe other failure in the figure is a different kind: `^mpich@4.0.2` is a single provider, but the `hdf5` recipe declares a conflict with MPICH 4.0.0 to 4.0.3 when `+mpi`. And `~mpi` with `^hwloc+cuda` fails because no node `hwloc` remains for the constraint to apply to (Spack said of `hdf5 ~mpi ^openmpi`: `openmpi is not a direct 'build' or 'test' dependency, or transitive 'link' or 'run' dependency of any root`).",
    )
    .goal(
        "three",
        "Keep `^openmpi` and switch on exactly one other option so that exactly three packages must be built anew.",
        fig("stk-concretise"),
        "rebuild=3&mpi=openmpi&toggles=1",
        "Two of the three options do it. `^zlib-ng~opt` changes `zlib-ng`, and so the hashes of the two nodes above it, `cmake` and `hdf5`. `^hwloc+cuda` changes `hwloc`, `openmpi` above it, and `hdf5`. `+fortran` changes only `hdf5`: one build.
\nThe count is the changed node and every node that depends on it, directly or not, because a hash covers the hashes below it. Nodes beside the change keep their hash: with `~opt`, `openmpi` and `hwloc` are reused as installed.",
    )
    .hint("In the model, a changed node changes the hash of everything above it in the DAG, and of nothing else.")
    .number(
        "rebuilt",
        "The installed DAG is the figure's starting spec, `hdf5+mpi ^openmpi`. You now ask for `hdf5+mpi ^mpich ^zlib-ng~opt`. How many packages does the model build?",
        rebuilt as f64,
        "packages",
        &format!(
            "{rebuilt}: `zlib-ng` (its variant changed), `cmake` and `hdf5` (they sit above it), and `mpich` (not installed at all). `hwloc` keeps its hash: nothing below it changed, and that MPICH now depends on it instead of Open MPI is a fact about MPICH's node, not about `hwloc`'s.
\nThe tempting 5 counts `hwloc` as well, the slip of thinking a change spreads down the DAG; in the model it spreads only up. The tempting 2 counts only the two packages the spec names. Check it in the figure: pick `^mpich` and switch on `^zlib-ng~opt`."
        ),
    )
    .with(fig("stk-concretise"))
    .hint("List the nodes whose own settings changed, then add everything above them.")
    .text(&format!(
        r##"
**The real DAG.** The same experiment on `laptopthree`, comparing the node hashes of `spack spec --json` against those of `hdf5 +mpi ^openmpi` ({DAG_NODES} nodes): `+fortran` changed {FORTRAN_CHANGED} hash; `^zlib-ng~opt` changed {ZOPT_CHANGED} of {DAG_NODES}, because Perl, CMake, curl, OpenSSL and the Open MPI chain all sit above zlib-ng; `^hwloc+cuda` changed {CUDA_CHANGED} and added {CUDA_ADDED} nodes (`cuda`, `coreutils`, `gzip`); `target=x86_64_v3` changed {V3_CHANGED}. `^hwloc+cuda` also changed `libxml2`, which `hwloc` depends on, and with it `gettext`, `flex`, `findutils`, `krb5` and `libtool`: the `cuda` recipe has `depends_on("libxml2@:2.13", when="@10.1.243:", type="build")`, and the one `libxml2` of the DAG was chosen again (the recipe's newest is 2.15.3). A hash change spreads only up, but a new constraint can change any node the solver must choose again. And `%gcc@16.0.1` on the root alone changed {GCC16_CHANGED} of the {DAG_NODES} package names (the comparison went by name), though only `hdf5` was compiled with GCC 16: the DAG now held a `gcc@16.0.1` node beside the `gcc@15.2.0` the other nodes still name, so it had one node more, and the one `gcc-runtime` of the DAG, which the compiled nodes depend on, became 16.0.1 (my reading of the JSON).

That last one is Spack 1.0's change. Its release notes: "Prior to `v1.0`, compilers in Spack were attributes on nodes in the spec graph, with a name and a version (e.g., `gcc@12.0.0`). In `v1.0` compilers are packages like any other package in Spack." Packages now depend on the virtuals `c`, `cxx` and `fortran`, and of `%`: "In Spack `v0.x`, `%` specified a compiler with a name and an optional version. In Spack `v1.0`, it simply means "direct dependency"." So a compiler is a node with a hash, and changing it changes hashes like any other dependency.

**Environments.** `spack env create -d trips-env` and `spack -e trips-env add hdf5 +mpi ^openmpi` wrote a `spack.yaml` holding the abstract spec; `spack -e trips-env concretize` wrote `spack.lock`, {} bytes of JSON: `"spack":{{"version":"1.2.2","type":"release"}}`, one root (`hdf5+mpi ^openmpi`, hash `fjsrhe7x722ld2lkmkbyfhv74ffghifs`) and {DAG_NODES} concrete specs, each with its full target and features. The documentation: create an environment from it with `spack env create myenv spack.lock`, and "The resulting environment, when on the same or a compatible machine, is guaranteed to initially have the same concrete specs as the original." Concretising the `spack.yaml` afresh gives no such promise: 1.2.2's default is `reuse: true`, which reuses "installed packages and build caches" where they fit, so what is already installed or cached, and which recipes the repository holds, change the answer. After `zlib-ng` was installed, `spack spec -I hdf5 +mpi ^openmpi` marked it `[+]` and kept it.
"##,
        grouped(LOCK_BYTES)
    ))
    .choice(
        "lockfile",
        "In June a colleague concretised the team's environment and put `spack.yaml` and `spack.lock` in git. Today, on the cluster, where Spack's packages are newer and other builds are installed, you want his exact DAG. What do you do?",
        &[
            "`spack env create myenv spack.lock`: the lock file holds his concrete specs",
            "Concretise `spack.yaml` in a new environment: the abstract specs fix the DAG",
            "Concretise `spack.yaml` with `reuse: false`, so that nothing installed can change the result",
            "Nothing special: a hash depends only on versions, so any difference would show as a version",
        ],
        0,
        "The lock file is the answer the solver gave him; creating an environment from it skips the solver, and the documentation promises the same concrete specs \"on the same or a compatible machine\".
\nConcretising `spack.yaml` asks the question again, and the answer depends on the recipes and on what can be reused. Turning reuse off removes one cause, not the newer recipes: the solver then picks the newest versions that today's recipes allow. And a hash covers far more than versions: variants, every dependency's hash and the recipe's own hash.",
    )
    .text(
        r##"
**Spack against EasyBuild.** Both build from source into a prefix per build; EasyBuild writes a module file for each by default, and Spack does when a site enables `lmod` in its `modules.yaml` (1.2.2's default has `enable: []`). EasyBuild's answer to which versions is written down beforehand: a toolchain generation fixes the compiler, the MPI and the maths libraries, and every easyconfig fixes its own dependencies, so a site's 2025a stack is one tested set, and two sites with the same easyconfigs build the same versions. Spack's answer is computed: a recipe states ranges, variants and conflicts, and the solver chooses from everything that fits, so you can ask for the combination nobody planned (HDF5 with MPICH, GCC 16 and AVX-512) and get a consistent DAG, at the price that the same spec can concretise differently tomorrow unless you keep the lock file. LUMI offers both, with EasyBuild as its main stack and Spack "as-is": "The LUMI User Support Team does not implement new Spack packages or debug build recipes for existing ones."

**EESSI**, the European Environment for Scientific Software Installations, goes one step further: one stack for every site. Its documentation (read 10 December 2026) describes three layers: a filesystem layer, CernVM-FS, a read-only network file system that "Clients can easily mount ... via a FUSE (Filesystem in Userspace) module"; a compatibility layer that "ensures that the software stack is compatible with multiple different client operating systems"; and a software layer built with EasyBuild, with Lmod modules. "The host OS still provides a couple of things, like drivers for network and GPU, support for shared filesystems like GPFS and Lustre, a resource manager like Slurm, and so on." You start it with `source /cvmfs/software.eessi.io/versions/2023.06/init/lmod/bash`. And it is built once per CPU target: "We leverage the archspec Python library to automatically select the best suited part of the software stack for a particular host".
"##,
    )
    .text(
        r##"
**Targets.** archspec names processors by what they can execute, and Spack uses it: Spack's specs on `laptopthree` carried `platform=linux os=ubuntu26.04 target=skylake`, and `spack find` grouped them under `linux-ubuntu26.04-skylake`; the target is part of every node and of the prefix (`linux-skylake/`). In archspec's data (as Spack 1.2.2 vendors it) the targets form a graph: `x86_64_v3` comes from `x86_64_v2`, `zen2` from `zen`, which comes from `x86_64_v3`, `zen4` from both `zen3` and `x86_64_v4`, `skylake` through `broadwell` and `haswell` from `x86_64_v3`. Code built for a target may use every feature it lists, and a node runs it safely if the node's target is the same or descends from it. EESSI ships the stack once per target (zen2 for "AMD Rome", zen3 for "AMD Milan, Milan-X", zen4 for "AMD Genoa, Genoa-X, Bergamo, Siena", icelake, sapphirerapids and more) and otherwise "will simply fall back to the stack of the best matching CPU type".

On the three laptops, read only: `gcc -march=native -Q --help=target` named `znver2` for `laptopone` (Ryzen 7 5700U) and `skylake` for the two Intel laptops (i5-8265U, i7-10510U), and glibc's loader agreed on the level:

```
$ /lib64/ld-linux-x86-64.so.2 --help | sed -n "/Subdirectories of glibc-hwcaps/,/^$/p"
Subdirectories of glibc-hwcaps directories, in priority order:
  x86-64-v4
  x86-64-v3 (supported, searched)
  x86-64-v2 (supported, searched)
```

(the same on all three). On `laptopthree` a ten-line loop, `y[i] = 2.0f * x[i] + y[i]` over 4096 floats a thousand times, built with `gcc -O3 -march=$t` for seven targets and run there:

```
x86-64-v3  y[100] = 200001.0
           exit 0
x86-64-v4  bash: line 1: 37057 Illegal instruction        ./saxpy-$t
           exit 132
znver2     y[100] = 200001.0
           exit 0
znver3     y[100] = 200001.0
           exit 0
```

(four of seven; `x86-64`, `x86-64-v2` and `skylake` also printed `200001.0`). In the `x86-64-v4` binary, `objdump -d` showed 7 lines using `zmm` registers: AVX-512, which this processor lacks. The `znver3` binary ran although `laptopthree` is not a Zen 3: GCC's `-march=znver3` defines `__VAES__` and `__CLWB__`, which `skylake` does not, but this loop gave the compiler no reason to emit those instructions. Nothing promised it would run; it happened to. Laptops one and two were not tried with these binaries: `laptopthree` cannot reach them over ssh without a new host key.
"##,
    )
    .figure(
        fig("stk-target"),
        "Binaries built for nine archspec targets against the nodes of three clusters, as a model. The targets, their features and their graph are archspec's, from `microarchitectures.json` in Spack 1.2.2. The rule is archspec's: a node runs a binary as promised when its target is the binary's target or descends from it. Otherwise the figure lists features the binary's target has and the node's lacks: code that uses one of them stops with `Illegal instruction`, and code that happens not to (like the `znver3` loop on `laptopthree`) still runs. The features it lists are the ones archspec uses to define each target, not every instruction the processor has: archspec's zen2 leaves out adx and rdrand, which Zen 2 has (`laptopone`'s `lscpu` listed adx), so a missing feature here is a warning, not a fact about the chip. The first cluster is the model's own, with partitions named after their CPUs (EESSI's table maps Rome to zen2, Genoa to zen4); the last is your laptops, by what GCC named them.",
    )
    .goal(
        "common",
        "On the cluster with the rome, genoa and icelake partitions, choose the most specific target whose binary runs as promised on every partition.",
        fig("stk-target"),
        "cluster=0&allrun=1&most=1",
        "`x86_64_v3`. The binary must suit every node's target, so its target must be an ancestor of zen2, of zen4 and of icelake at once. `zen2` is an ancestor of `zen4` but not of `icelake`: the figure shows `clzero`, `fsgsbase` and 1 more (`sse4a`) that archspec lists for zen2 and not for icelake. Ice Lake has no `clzero` or `sse4a`; archspec also lists `fsgsbase` for zen2 and not for icelake, though Ice Lake has it. `x86_64_v4` suits Genoa and Ice Lake but not Rome, which has no AVX-512. What all three share is `x86_64_v3`: AVX2, FMA, BMI2 and the rest of its 18 features.
\nOn the second cluster, Rome and Genoa only, the answer is `zen2`. On your laptops it is `x86_64_v3` again, the level glibc called \"supported\" on all three. This is why a site with several partitions either builds per partition (LUMI's `partition/C`) or builds for the oldest common level.",
    )
    .hint("A target runs everywhere only if every node descends from it. Start from the oldest node.")
    .number(
        "sigill",
        "On `laptopthree`, the loop built with `-march=x86-64-v4` was killed by the kernel with SIGILL, signal 4. What exit status did the shell report?",
        f64::from(status),
        "",
        &format!(
            "{status}: a shell reports a process killed by signal *n* as 128 + *n*, and SIGILL is {SIGILL} on Linux (`kill -l 4` printed `ILL` on the laptop).
\nThe tempting 4 is the signal number itself; the tempting 1 is an ordinary error exit, which a program choosing to fail would give. A binary that is too new for its node does not fail politely: it runs until the first instruction the processor does not know, which may be deep inside a library."
        ),
    )
    .hint("A shell adds a fixed number to the signal that killed a process.")
    .text(
        r##"
**Python on a cluster.** Put a virtual environment on top of a module: `module load` the Python of the stack's generation, then `python -m venv ~/venvs/trips` once, and in every job load the same module and activate the venv. A venv is not a copy of Python; its `pyvenv.cfg` points back at the interpreter it was made from (on `laptopthree`: `home = /usr/bin`, `executable = /usr/bin/python3.14`), so it breaks when the site retires that module. What goes wrong without one is `pip install --user`. It writes to `~/.local/lib/python3.X/site-packages`, and every Python of that minor version reads that directory outside a venv, whichever module you loaded. On `laptopthree`, with a file `hello_user.py` placed there (the two commands that made the venvs left out):

```
$ python3 -c "import hello_user"
hello from ~/.local
$ PYTHONNOUSERSITE=1 python3 -c "import hello_user" 2>&1 | tail -1
ModuleNotFoundError: No module named 'hello_user'
$ plain-venv/bin/python -c "import hello_user" 2>&1 | tail -1
ModuleNotFoundError: No module named 'hello_user'
$ site-venv/bin/python -c "import hello_user"
hello from ~/.local
```

(`site-venv` was made with `--system-site-packages`, `plain-venv` without.) With a NumPy in `~/.local` from last year and another in this year's stack, which one is imported depends on the order of `sys.path`; `python -c "import numpy; print(numpy.__file__)"` tells you, before a crash far from its cause does.

**Your Rust binaries** need little of this. Cargo links every Rust crate into the one executable; on the default `-gnu` targets glibc stays a dynamic library (only a `-musl` target links the C library in): `ldd` on `rustup`, a Rust program, on the machine this was written on listed `libgcc_s.so.1` (GCC's runtime library) and glibc's `libpthread.so.0`, `libm.so.6`, `libdl.so.2` and `libc.so.6`. So build it on a system whose C library is no newer than the cluster's. Its target is one flag, `RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release` (not run here), and by the figure's rule a build for `x86-64-v3` runs on every partition of the first cluster; keep `native` for builds made on the node that runs them.
"##,
    )
    .multi(
        "pipuser",
        "A cluster's Python comes from the module `Python/3.13.1-GCCcore-14.2.0`. Tick each statement that holds.",
        &[
            "`pip install --user torch` puts it in `~/.local/lib/python3.13/site-packages`, which every Python 3.13 you start outside a venv reads, whichever module you loaded",
            "A venv made with `python -m venv`, without `--system-site-packages`, does not read `~/.local`",
            "`PYTHONNOUSERSITE=1` hides `~/.local` from Python",
            "A venv holds its own copy of the interpreter, so it keeps working after the site removes the module it was made from",
            "A wheel compiled when you ran `pip install` on the login node is recompiled for each compute node that imports it",
        ],
        &[0, 1, 2],
        "The first three, all seen on `laptopthree`: a file in the user site directory was imported by the system Python and by a venv with `--system-site-packages`, and not by a plain venv or with `PYTHONNOUSERSITE=1`.
\nA venv points at its base interpreter (`home` and `executable` in `pyvenv.cfg`), so it needs that module to stay. And nothing recompiles at import: an extension module is built once, when it is installed, for the machine and compiler of that moment. Built on a login node of one CPU and imported on a partition of an older one, it is the `Illegal instruction` of the figure.",
    )
    .text(
        "**What you can do now**

- Read a module file, and use `module avail`, `spider`, `load`, `swap` and `purge` on a hierarchy of core, compiler and MPI modules.
- Predict what a compiler swap does to the modules built with the old compiler: reloaded, reloaded at another version, or inactive.
- Name a site's stack by its year or toolchain generation in every job script, and read an easyconfig and a `foss` generation.
- Read a Spack spec, concretise it, and say which nodes a change rebuilds from the rule that a hash covers everything below it.
- Keep a `spack.lock` and rebuild an environment from it, and say why concretising again may differ.
- Choose the most specific CPU target that runs on every partition, and recognise exit status 132.
- Put a Python venv on top of a module and keep `~/.local` out of it.

Next: the stack in one file.",
    )
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A list read out in words: "a", "a and b", "a, b and c".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// A module tree of three levels, and Lmod's rules over it.

/// A directory of module files in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Core,
    Gcc12,
    Gcc13,
    Gcc12Ompi,
    Gcc12Mpich,
    Gcc13Ompi,
}

impl Dir {
    fn label(self) -> &'static str {
        match self {
            Self::Core => "Core",
            Self::Gcc12 => "Compiler/gcc/12.3",
            Self::Gcc13 => "Compiler/gcc/13.2",
            Self::Gcc12Ompi => "MPI/gcc/12.3/openmpi/4.1.6",
            Self::Gcc12Mpich => "MPI/gcc/12.3/mpich/4.2.3",
            Self::Gcc13Ompi => "MPI/gcc/13.2/openmpi/5.0.5",
        }
    }
}

/// One module file.
#[derive(Clone, Copy, Debug)]
struct ModFile {
    name: &'static str,
    version: &'static str,
    dir: Dir,
    family: Option<&'static str>,
    /// The directory it prepends to `MODULEPATH`.
    opens: Option<Dir>,
    /// Where its `PATH` and variables point.
    prefix: &'static str,
}

const fn module(
    name: &'static str,
    version: &'static str,
    dir: Dir,
    family: Option<&'static str>,
    opens: Option<Dir>,
    prefix: &'static str,
) -> ModFile {
    ModFile {
        name,
        version,
        dir,
        family,
        opens,
        prefix,
    }
}

/// The nine module files written on laptopthree.
const TREE: [ModFile; 9] = [
    module(
        "gcc",
        "12.3",
        Dir::Core,
        Some("compiler"),
        Some(Dir::Gcc12),
        "/sw/gcc/12.3",
    ),
    module(
        "gcc",
        "13.2",
        Dir::Core,
        Some("compiler"),
        Some(Dir::Gcc13),
        "/sw/gcc/13.2",
    ),
    module("cmake", "3.31", Dir::Core, None, None, "/sw/cmake/3.31"),
    module(
        "openmpi",
        "4.1.6",
        Dir::Gcc12,
        Some("mpi"),
        Some(Dir::Gcc12Ompi),
        "/sw/gcc-12.3/openmpi/4.1.6",
    ),
    module(
        "mpich",
        "4.2.3",
        Dir::Gcc12,
        Some("mpi"),
        Some(Dir::Gcc12Mpich),
        "/sw/gcc-12.3/mpich/4.2.3",
    ),
    module(
        "openmpi",
        "5.0.5",
        Dir::Gcc13,
        Some("mpi"),
        Some(Dir::Gcc13Ompi),
        "/sw/gcc-13.2/openmpi/5.0.5",
    ),
    module(
        "hdf5",
        "1.14.6",
        Dir::Gcc12Ompi,
        None,
        None,
        "/sw/gcc-12.3/openmpi-4.1.6/hdf5/1.14.6",
    ),
    module(
        "hdf5",
        "1.14.6",
        Dir::Gcc12Mpich,
        None,
        None,
        "/sw/gcc-12.3/mpich-4.2.3/hdf5/1.14.6",
    ),
    module(
        "hdf5",
        "1.14.6",
        Dir::Gcc13Ompi,
        None,
        None,
        "/sw/gcc-13.2/openmpi-5.0.5/hdf5/1.14.6",
    ),
];

/// What may be loaded, as typed.
const PICKS: [&str; 6] = [
    "gcc/12.3",
    "gcc/13.2",
    "openmpi",
    "mpich",
    "hdf5",
    "cmake/3.31",
];

fn full(i: usize) -> String {
    format!("{}/{}", TREE[i].name, TREE[i].version)
}

fn version_key(version: &str) -> Vec<u32> {
    version.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// `MODULEPATH` once `loaded` are loaded in order: each opened directory is
/// prepended.
fn path_of(loaded: &[usize]) -> Vec<Dir> {
    let mut path = vec![Dir::Core];
    for &i in loaded {
        if let Some(dir) = TREE[i].opens {
            path.insert(0, dir);
        }
    }
    path
}

/// The module `name` (at `version`, or the highest) in a directory of `path`.
fn find(path: &[Dir], name: &str, version: Option<&str>) -> Option<usize> {
    (0..TREE.len())
        .filter(|&i| {
            TREE[i].name == name
                && path.contains(&TREE[i].dir)
                && version.is_none_or(|v| TREE[i].version == v)
        })
        .max_by_key(|&i| version_key(TREE[i].version))
}

/// What Lmod said about the last command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Said {
    replaced: Vec<String>,
    reloaded: Vec<String>,
    changed: Vec<String>,
    inactive: Vec<String>,
    activated: Vec<String>,
    error: Option<String>,
}

impl Said {
    /// Its lines, as the figure prints them.
    fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(e) = &self.error {
            out.push(e.clone());
        }
        for r in &self.replaced {
            out.push(format!("Replaced (auto-swap): {r}"));
        }
        for c in &self.changed {
            out.push(format!("Reloaded, version change: {c}"));
        }
        if !self.reloaded.is_empty() {
            out.push(format!("Reloaded: {}", self.reloaded.join(", ")));
        }
        if !self.inactive.is_empty() {
            out.push(format!("Now inactive: {}", self.inactive.join(", ")));
        }
        if !self.activated.is_empty() {
            out.push(format!("Activated: {}", self.activated.join(", ")));
        }
        out
    }
}

/// A module tree you load from.
#[derive(Clone, Debug)]
pub struct Modules {
    /// Loaded modules, as indexes into [`TREE`], in load order.
    loaded: Vec<usize>,
    /// Names marked inactive, in the order they were.
    inactive: Vec<&'static str>,
    choice: usize,
    said: Said,
}

impl Modules {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            loaded: Vec::new(),
            inactive: Vec::new(),
            choice: 0,
            said: Said::default(),
        }
    }

    /// The figure after `module load` of each request in turn.
    fn after(requests: &[&str]) -> Self {
        let mut f = Self::new(&fig("stk-modules"));
        for r in requests {
            f.load(r);
        }
        f
    }

    fn path(&self) -> Vec<Dir> {
        path_of(&self.loaded)
    }

    /// The modules `module avail` lists.
    fn visible(&self) -> Vec<usize> {
        let path = self.path();
        (0..TREE.len())
            .filter(|&i| path.contains(&TREE[i].dir))
            .collect()
    }

    fn loaded_names(&self) -> Vec<String> {
        self.loaded.iter().map(|&i| full(i)).collect()
    }

    fn load(&mut self, request: &str) {
        self.said = Said::default();
        let (name, version) = match request.split_once('/') {
            Some((n, v)) => (n, Some(v)),
            None => (request, None),
        };
        let Some(new) = find(&self.path(), name, version) else {
            self.said.error = Some(format!("Error: {request} exists but cannot be loaded now."));
            return;
        };
        if self.loaded.contains(&new) {
            return;
        }
        if let Some(k) = self.loaded.iter().position(|&j| TREE[j].name == name) {
            // The One Name rule: the loaded version is replaced.
            self.said
                .changed
                .push(format!("{} => {}", full(self.loaded[k]), full(new)));
            self.loaded[k] = new;
        } else if let Some(k) = TREE[new]
            .family
            .and_then(|f| self.loaded.iter().position(|&j| TREE[j].family == Some(f)))
        {
            // Auto-swap within a family.
            self.said
                .replaced
                .push(format!("{} with {}", full(self.loaded[k]), full(new)));
            self.loaded[k] = new;
        } else {
            self.loaded.push(new);
        }
        self.inactive.retain(|n| *n != name);
        self.settle();
    }

    /// Lmod's rule after `MODULEPATH` changed: reload or deactivate what
    /// fell off it, and activate what came back.
    fn settle(&mut self) {
        for _ in 0..20 {
            let mut moved = false;
            let mut k = 0;
            while k < self.loaded.len() {
                let path = path_of(&self.loaded[..k]);
                let j = self.loaded[k];
                if path.contains(&TREE[j].dir) {
                    k += 1;
                    continue;
                }
                moved = true;
                if let Some(n) = find(&path, TREE[j].name, None) {
                    if TREE[n].version == TREE[j].version {
                        self.said.reloaded.push(full(n));
                    } else {
                        self.said
                            .changed
                            .push(format!("{} => {}", full(j), full(n)));
                    }
                    self.loaded[k] = n;
                    k += 1;
                } else {
                    self.loaded.remove(k);
                    self.inactive.push(TREE[j].name);
                    self.said.inactive.push(TREE[j].name.to_owned());
                }
            }
            let path = self.path();
            if let Some((name, n)) = self
                .inactive
                .iter()
                .find_map(|&name| find(&path, name, None).map(|n| (name, n)))
            {
                self.loaded.push(n);
                self.inactive.retain(|m| *m != name);
                self.said.activated.push(full(n));
                moved = true;
            }
            if !moved {
                break;
            }
        }
    }

    fn purge(&mut self) {
        self.loaded.clear();
        self.inactive.clear();
        self.said = Said::default();
    }

    /// `PATH` as the loaded modules leave it, newest first.
    fn path_entries(&self) -> Vec<String> {
        self.loaded
            .iter()
            .rev()
            .map(|&i| format!("{}/bin", TREE[i].prefix))
            .collect()
    }

    fn mpi_home(&self) -> Option<&'static str> {
        self.loaded
            .iter()
            .find(|&&i| TREE[i].family == Some("mpi"))
            .map(|&i| TREE[i].prefix)
    }
}

impl Figure for Modules {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 14.0), "lf-small lf-bold", "Loaded");
        svg.rect((2.0, 20.0, 190.0, 76.0), 3.0, "lf-box");
        if self.loaded.is_empty() {
            svg.text((10.0, 38.0), "lf-small lf-muted", "nothing");
        }
        for (n, &i) in self.loaded.iter().enumerate() {
            svg.text(
                (10.0, 38.0 + 16.0 * n as f64),
                "lf-small lf-mono",
                &format!("{}) {}", n + 1, full(i)),
            );
        }
        svg.text((4.0, 116.0), "lf-small lf-bold", "Inactive");
        svg.rect(
            (2.0, 122.0, 190.0, 44.0),
            3.0,
            if self.inactive.is_empty() {
                "lf-box"
            } else {
                "lf-fill-warn"
            },
        );
        if self.inactive.is_empty() {
            svg.text((10.0, 140.0), "lf-small lf-muted", "none");
        }
        for (n, name) in self.inactive.iter().enumerate() {
            svg.text(
                (10.0 + 90.0 * (n % 2) as f64, 140.0 + 16.0 * (n / 2) as f64),
                "lf-small lf-mono",
                name,
            );
        }
        svg.text((204.0, 14.0), "lf-small lf-bold", "module avail");
        svg.rect((200.0, 20.0, 198.0, 146.0), 3.0, "lf-box");
        let mut y = 34.0;
        for dir in self.path() {
            svg.text((206.0, y), "lf-tiny lf-muted lf-mono", dir.label());
            y += 13.0;
            let mut here: Vec<usize> = (0..TREE.len()).filter(|&i| TREE[i].dir == dir).collect();
            here.sort_by_key(|&i| (TREE[i].name, version_key(TREE[i].version)));
            for i in here {
                let mark = if self.loaded.contains(&i) { " (L)" } else { "" };
                svg.text(
                    (216.0, y),
                    "lf-small lf-mono",
                    &format!("{}{mark}", full(i)),
                );
                y += 14.0;
            }
        }
        svg.text((4.0, 186.0), "lf-small lf-bold", "Lmod said");
        let lines = self.said.lines();
        if lines.is_empty() {
            svg.text((10.0, 202.0), "lf-small lf-muted", "nothing");
        }
        for (n, line) in lines.iter().take(4).enumerate() {
            let class = if self.said.error.is_some() || line.starts_with("Now inactive") {
                "lf-small lf-warn"
            } else {
                "lf-small"
            };
            svg.text((10.0, 202.0 + 15.0 * n as f64), class, line);
        }
        svg.text((4.0, 272.0), "lf-small lf-bold", "PATH starts");
        let entries = self.path_entries();
        for (n, e) in entries.iter().take(3).enumerate() {
            svg.text((10.0, 288.0 + 14.0 * n as f64), "lf-tiny lf-mono", e);
        }
        if entries.is_empty() {
            svg.text((10.0, 288.0), "lf-tiny lf-mono lf-muted", "/usr/local/sbin");
        }
        svg.text(
            (4.0, 334.0),
            "lf-small lf-mono",
            &format!("MPI_HOME={}", self.mpi_home().unwrap_or("")),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("module", "Module", &PICKS, self.choice),
            button("load", "module load", true),
            button("purge", "module purge", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("module")
            && k < PICKS.len()
        {
            self.choice = k;
        }
        match action.pressed() {
            Some("load") => self.load(PICKS[self.choice]),
            Some("purge") => self.purge(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let loaded = self.loaded_names();
        let inactive: Vec<String> = self.inactive.iter().map(|n| (*n).to_owned()).collect();
        format!(
            "Loaded: {}; {}; module avail lists {}; MPI_HOME is {}.",
            if loaded.is_empty() {
                "nothing".to_owned()
            } else {
                listed(&loaded)
            },
            if inactive.is_empty() {
                "no module is inactive".to_owned()
            } else {
                format!("inactive: {}", listed(&inactive))
            },
            counted(self.visible().len(), "module", "modules"),
            self.mpi_home().unwrap_or("unset"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "inactive" => self.inactive.contains(&want),
            "loaded" => self.loaded_names().iter().any(|n| n == want),
            "visible" => want
                .parse::<usize>()
                .is_ok_and(|v| v == self.visible().len()),
            _ => false,
        })
    }
}

// Six packages, and a concretiser of the model's own.

/// What the MPI part of the spec says.
const MPI_OPTIONS: [&str; 5] = [
    "^openmpi",
    "^mpich",
    "^mpich@4.0.2",
    "~mpi",
    "^openmpi ^mpich",
];

/// The spec the figure concretises.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ask {
    /// An index into [`MPI_OPTIONS`].
    mpi: usize,
    fortran: bool,
    zopt_off: bool,
    cuda: bool,
}

impl Ask {
    fn spec(self) -> String {
        let mut s = String::from("hdf5");
        s.push_str(if self.mpi == 3 { "~mpi" } else { "+mpi" });
        if self.fortran {
            s.push_str("+fortran");
        }
        if self.mpi != 3 {
            s.push(' ');
            s.push_str(MPI_OPTIONS[self.mpi]);
        }
        if self.zopt_off {
            s.push_str(" ^zlib-ng~opt");
        }
        if self.cuda {
            s.push_str(" ^hwloc+cuda");
        }
        s
    }

    fn toggles(self) -> usize {
        [self.fortran, self.zopt_off, self.cuda]
            .iter()
            .filter(|t| **t)
            .count()
    }

    /// Every spec the controls can make.
    #[cfg(test)]
    fn all() -> Vec<Self> {
        let mut out = Vec::new();
        for mpi in 0..MPI_OPTIONS.len() {
            for bits in 0..8 {
                out.push(Self {
                    mpi,
                    fortran: bits & 1 != 0,
                    zopt_off: bits & 2 != 0,
                    cuda: bits & 4 != 0,
                });
            }
        }
        out
    }
}

/// One node of a concrete DAG.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    name: &'static str,
    version: &'static str,
    variants: &'static str,
    hash: String,
}

/// The model's hash: FNV-1a over the node's settings and its dependencies'
/// hashes, as 7 base32 characters.
fn digest(text: &str) -> String {
    const ABC: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (0..7)
        .map(|i| char::from(ABC[usize::try_from((h >> (59 - 5 * i)) & 31).unwrap_or(0)]))
        .collect()
}

/// A node whose dependencies are already in `done`.
fn node(
    name: &'static str,
    version: &'static str,
    variants: &'static str,
    deps: &[&str],
    done: &[Node],
) -> Node {
    let mut text = format!("{name}@{version}{variants}");
    for d in deps {
        if let Some(n) = done.iter().find(|n| n.name == *d) {
            text.push('^');
            text.push_str(&n.hash);
        }
    }
    Node {
        name,
        version,
        variants,
        hash: digest(&text),
    }
}

/// The model's concretiser: the DAG of `ask`, or why there is none.
fn concretise(ask: Ask) -> Result<Vec<Node>, String> {
    let mpi_on = ask.mpi != 3;
    let named: &[(&'static str, Option<&'static str>)] = match ask.mpi {
        0 => &[("openmpi", None)],
        1 => &[("mpich", None)],
        2 => &[("mpich", Some("4.0.2"))],
        3 => &[],
        _ => &[("openmpi", None), ("mpich", None)],
    };
    if named.len() > 1 {
        return Err("unsatisfiable: two providers of mpi in one DAG".to_owned());
    }
    let provider = if mpi_on {
        Some(named.first().copied().unwrap_or(("openmpi", None)))
    } else {
        None
    };
    if ask.cuda && provider.is_none() {
        return Err("hwloc is not a dependency of any root".to_owned());
    }
    if let Some(("mpich", Some(v))) = provider {
        let key = version_key(v);
        if key >= version_key("4.0") && key <= version_key("4.0.3") {
            return Err("hdf5: '+mpi' conflicts with '^mpich@4.0:4.0.3'".to_owned());
        }
    }
    let mut dag: Vec<Node> = Vec::new();
    let zlib = node(
        "zlib-ng",
        "2.3.3",
        if ask.zopt_off { "~opt" } else { "+opt" },
        &[],
        &dag,
    );
    dag.push(zlib);
    let cmake = node("cmake", "3.31.11", "", &["zlib-ng"], &dag);
    dag.push(cmake);
    let mut deps = vec!["zlib-ng", "cmake"];
    if let Some((p, v)) = provider {
        let hwloc = node(
            "hwloc",
            "2.13.0",
            if ask.cuda { "+cuda" } else { "~cuda" },
            &[],
            &dag,
        );
        dag.push(hwloc);
        let version = match p {
            "openmpi" => "5.0.10",
            _ => v.unwrap_or("4.3.2"),
        };
        let mpi = node(p, version, "", &["hwloc"], &dag);
        dag.push(mpi);
        deps.push(p);
    }
    let variants = match (mpi_on, ask.fortran) {
        (true, false) => "+mpi~fortran",
        (true, true) => "+mpi+fortran",
        (false, false) => "~mpi~fortran",
        (false, true) => "~mpi+fortran",
    };
    let hdf5 = node("hdf5", "1.14.6", variants, &deps, &dag);
    dag.push(hdf5);
    Ok(dag)
}

/// Where each package's box sits: its top left corner.
fn slot(name: &str) -> (f64, f64) {
    match name {
        "hdf5" => (138.0, 22.0),
        "cmake" => (10.0, 106.0),
        "zlib-ng" => (138.0, 192.0),
        "hwloc" => (266.0, 192.0),
        _ => (266.0, 106.0),
    }
}

const BOX_W: f64 = 124.0;
const BOX_H: f64 = 50.0;

/// A spec you edit, concretised.
#[derive(Clone, Debug)]
pub struct Concretise {
    ask: Ask,
    /// The hashes of the installed DAG, the starting spec's.
    installed: Vec<String>,
}

impl Concretise {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::with(Ask::default())
    }

    fn with(ask: Ask) -> Self {
        let installed = concretise(Ask::default())
            .map(|dag| dag.into_iter().map(|n| n.hash).collect())
            .unwrap_or_default();
        Self { ask, installed }
    }

    fn dag(&self) -> Result<Vec<Node>, String> {
        concretise(self.ask)
    }

    /// The packages whose hash the installed DAG lacks.
    fn to_build(&self) -> Vec<&'static str> {
        self.dag()
            .map(|dag| {
                dag.into_iter()
                    .filter(|n| !self.installed.contains(&n.hash))
                    .map(|n| n.name)
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Figure for Concretise {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        match self.dag() {
            Ok(dag) => {
                let has = |name: &str| dag.iter().any(|n| n.name == name);
                let provider = dag
                    .iter()
                    .find(|n| n.name == "openmpi" || n.name == "mpich")
                    .map(|n| n.name);
                svg.arrow((170.0, 72.0), (90.0, 106.0), "lf-line");
                svg.arrow((200.0, 72.0), (200.0, 192.0), "lf-line");
                svg.arrow((96.0, 156.0), (150.0, 192.0), "lf-line");
                if provider.is_some() {
                    svg.arrow((230.0, 72.0), (310.0, 106.0), "lf-line");
                }
                if has("hwloc") {
                    svg.arrow((328.0, 156.0), (328.0, 192.0), "lf-line");
                }
                let build = self.to_build();
                for n in &dag {
                    let (x, y) = slot(n.name);
                    let fresh = build.contains(&n.name);
                    svg.rect(
                        (x, y, BOX_W, BOX_H),
                        4.0,
                        if fresh { "lf-c2 lf-flash" } else { "lf-box" },
                    );
                    svg.text(
                        (x + 7.0, y + 15.0),
                        "lf-small lf-bold",
                        &format!("{}@{}", n.name, n.version),
                    );
                    svg.text(
                        (x + 7.0, y + 29.0),
                        "lf-small lf-mono",
                        if n.variants.is_empty() {
                            "no variants"
                        } else {
                            n.variants
                        },
                    );
                    svg.text(
                        (x + 7.0, y + 43.0),
                        "lf-small",
                        &format!("/{} {}", n.hash, if fresh { "build" } else { "installed" }),
                    );
                }
                if provider.is_none() {
                    svg.text((328.0, 135.0), "lf-small lf-muted lf-mid", "no mpi node");
                }
                svg.text(
                    (4.0, 294.0),
                    "lf-small lf-bold",
                    &format!(
                        "{}, {} to build.",
                        counted(dag.len(), "node", "nodes"),
                        build.len()
                    ),
                );
            }
            Err(why) => {
                svg.rect((20.0, 90.0, 360.0, 80.0), 6.0, "lf-fill-bad");
                svg.text((200.0, 120.0), "lf-mid lf-bold", "Cannot concretise");
                svg.text((200.0, 146.0), "lf-mid lf-small lf-mono", &why);
                svg.text(
                    (4.0, 294.0),
                    "lf-small lf-bold lf-bad",
                    "No DAG, nothing to build.",
                );
            }
        }
        svg.text((4.0, 258.0), "lf-small lf-muted", "Abstract spec");
        svg.text((4.0, 274.0), "lf-small lf-mono", &self.ask.spec());
        svg.text(
            (4.0, 312.0),
            "lf-small lf-muted",
            "build: a hash missing from the installed DAG",
        );
        svg.text(
            (4.0, 326.0),
            "lf-small lf-muted",
            "of the starting spec, hdf5+mpi ^openmpi",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("mpi", "MPI in the spec", &MPI_OPTIONS, self.ask.mpi),
            toggle("fortran", "+fortran", self.ask.fortran),
            toggle("zopt", "^zlib-ng~opt", self.ask.zopt_off),
            toggle("cuda", "^hwloc+cuda", self.ask.cuda),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("mpi")
            && k < MPI_OPTIONS.len()
        {
            self.ask.mpi = k;
        }
        match action.pressed() {
            Some("fortran") => self.ask.fortran = !self.ask.fortran,
            Some("zopt") => self.ask.zopt_off = !self.ask.zopt_off,
            Some("cuda") => self.ask.cuda = !self.ask.cuda,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let spec = self.ask.spec();
        match self.dag() {
            Ok(dag) => {
                let build: Vec<String> = self.to_build().iter().map(|s| (*s).to_owned()).collect();
                if build.is_empty() {
                    format!(
                        "{spec} concretises to {}, every one already installed with the same hash.",
                        counted(dag.len(), "node", "nodes")
                    )
                } else {
                    format!(
                        "{spec} concretises to {}; {} of them ({}) have hashes the installed DAG lacks and must be built.",
                        counted(dag.len(), "node", "nodes"),
                        build.len(),
                        listed(&build)
                    )
                }
            }
            Err(why) => format!("{spec} cannot be concretised: {why}."),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "twompi" => flag(want, self.ask.mpi == 4),
            "rebuild" => want
                .parse::<usize>()
                .is_ok_and(|n| self.dag().is_ok() && self.to_build().len() == n),
            "mpi" => MPI_OPTIONS
                .iter()
                .position(|o| o.trim_start_matches(['^', '~']) == want)
                .is_some_and(|i| i == self.ask.mpi),
            "toggles" => want.parse::<usize>().is_ok_and(|n| n == self.ask.toggles()),
            "ok" => flag(want, self.dag().is_ok()),
            _ => false,
        })
    }
}

// CPU targets and the nodes that run them.

/// An archspec target: its GCC flag, its ancestors among the names that
/// matter here, and its features, all from Spack 1.2.2's vendored
/// `microarchitectures.json`.
#[derive(Clone, Copy, Debug)]
struct Arch {
    name: &'static str,
    gcc: &'static str,
    ancestors: &'static [&'static str],
    features: &'static [&'static str],
}

const V2: &[&str] = &[
    "cx16", "lahf_lm", "mmx", "popcnt", "sse", "sse2", "sse4_1", "sse4_2", "ssse3",
];
const V3: &[&str] = &[
    "abm", "avx", "avx2", "bmi1", "bmi2", "cx16", "f16c", "fma", "lahf_lm", "mmx", "movbe",
    "popcnt", "sse", "sse2", "sse4_1", "sse4_2", "ssse3", "xsave",
];
const V4: &[&str] = &[
    "abm", "avx", "avx2", "avx512bw", "avx512cd", "avx512dq", "avx512f", "avx512vl", "bmi1",
    "bmi2", "cx16", "f16c", "fma", "lahf_lm", "mmx", "movbe", "popcnt", "sse", "sse2", "sse4_1",
    "sse4_2", "ssse3", "xsave",
];
const ZEN2: &[&str] = &[
    "abm",
    "aes",
    "avx",
    "avx2",
    "bmi1",
    "bmi2",
    "clflushopt",
    "clwb",
    "clzero",
    "cx16",
    "f16c",
    "fma",
    "fsgsbase",
    "lahf_lm",
    "mmx",
    "movbe",
    "pclmulqdq",
    "popcnt",
    "rdseed",
    "sse",
    "sse2",
    "sse4_1",
    "sse4_2",
    "sse4a",
    "ssse3",
    "xsave",
    "xsavec",
    "xsaveopt",
];
const ZEN3: &[&str] = &[
    "abm",
    "aes",
    "avx",
    "avx2",
    "bmi1",
    "bmi2",
    "clflushopt",
    "clwb",
    "clzero",
    "cx16",
    "f16c",
    "fma",
    "fsgsbase",
    "lahf_lm",
    "mmx",
    "movbe",
    "pclmulqdq",
    "pku",
    "popcnt",
    "rdseed",
    "sse",
    "sse2",
    "sse4_1",
    "sse4_2",
    "sse4a",
    "ssse3",
    "vaes",
    "vpclmulqdq",
    "xsave",
    "xsavec",
    "xsaveopt",
];
const ZEN4: &[&str] = &[
    "abm",
    "aes",
    "avx",
    "avx2",
    "avx512_bf16",
    "avx512_bitalg",
    "avx512_vbmi2",
    "avx512_vnni",
    "avx512_vpopcntdq",
    "avx512bw",
    "avx512cd",
    "avx512dq",
    "avx512f",
    "avx512ifma",
    "avx512vbmi",
    "avx512vl",
    "bmi1",
    "bmi2",
    "clflushopt",
    "clwb",
    "clzero",
    "cx16",
    "f16c",
    "flush_l1d",
    "fma",
    "fsgsbase",
    "gfni",
    "lahf_lm",
    "mmx",
    "movbe",
    "pclmulqdq",
    "pku",
    "popcnt",
    "rdseed",
    "sse",
    "sse2",
    "sse4_1",
    "sse4_2",
    "sse4a",
    "ssse3",
    "vaes",
    "vpclmulqdq",
    "xsave",
    "xsavec",
    "xsaveopt",
];
const SKYLAKE: &[&str] = &[
    "abm",
    "adx",
    "aes",
    "avx",
    "avx2",
    "bmi1",
    "bmi2",
    "clflushopt",
    "cx16",
    "f16c",
    "fma",
    "lahf_lm",
    "mmx",
    "movbe",
    "pclmulqdq",
    "popcnt",
    "rdrand",
    "rdseed",
    "sse",
    "sse2",
    "sse4_1",
    "sse4_2",
    "ssse3",
    "xsave",
    "xsavec",
    "xsaveopt",
];
const ICELAKE: &[&str] = &[
    "abm",
    "adx",
    "aes",
    "avx",
    "avx2",
    "avx512_bitalg",
    "avx512_vbmi2",
    "avx512_vnni",
    "avx512_vpopcntdq",
    "avx512bw",
    "avx512cd",
    "avx512dq",
    "avx512f",
    "avx512ifma",
    "avx512vbmi",
    "avx512vl",
    "bmi1",
    "bmi2",
    "clflushopt",
    "clwb",
    "cx16",
    "f16c",
    "fma",
    "gfni",
    "lahf_lm",
    "mmx",
    "movbe",
    "pclmulqdq",
    "popcnt",
    "rdpid",
    "rdrand",
    "rdseed",
    "sha_ni",
    "sse",
    "sse2",
    "sse4_1",
    "sse4_2",
    "ssse3",
    "vaes",
    "vpclmulqdq",
    "xsave",
    "xsavec",
    "xsaveopt",
];

const ARCHS: [Arch; 9] = [
    Arch {
        name: "x86_64",
        gcc: "x86-64",
        ancestors: &[],
        features: &[],
    },
    Arch {
        name: "x86_64_v2",
        gcc: "x86-64-v2",
        ancestors: &["x86_64"],
        features: V2,
    },
    Arch {
        name: "x86_64_v3",
        gcc: "x86-64-v3",
        ancestors: &["x86_64", "x86_64_v2"],
        features: V3,
    },
    Arch {
        name: "x86_64_v4",
        gcc: "x86-64-v4",
        ancestors: &["x86_64", "x86_64_v2", "x86_64_v3"],
        features: V4,
    },
    Arch {
        name: "zen2",
        gcc: "znver2",
        ancestors: &["x86_64", "x86_64_v2", "x86_64_v3", "zen"],
        features: ZEN2,
    },
    Arch {
        name: "zen3",
        gcc: "znver3",
        ancestors: &["x86_64", "x86_64_v2", "x86_64_v3", "zen", "zen2"],
        features: ZEN3,
    },
    Arch {
        name: "zen4",
        gcc: "znver4",
        ancestors: &[
            "x86_64",
            "x86_64_v2",
            "x86_64_v3",
            "x86_64_v4",
            "zen",
            "zen2",
            "zen3",
        ],
        features: ZEN4,
    },
    Arch {
        name: "skylake",
        gcc: "skylake",
        ancestors: &["broadwell", "haswell", "x86_64", "x86_64_v2", "x86_64_v3"],
        features: SKYLAKE,
    },
    Arch {
        name: "icelake",
        gcc: "icelake-client",
        ancestors: &[
            "broadwell",
            "cannonlake",
            "cascadelake",
            "haswell",
            "skylake",
            "skylake_avx512",
            "x86_64",
            "x86_64_v2",
            "x86_64_v3",
            "x86_64_v4",
        ],
        features: ICELAKE,
    },
];

/// Indexes into [`ARCHS`].
const ZEN2_I: usize = 4;
const ZEN4_I: usize = 6;
const SKYLAKE_I: usize = 7;
const ICELAKE_I: usize = 8;

/// A node of a cluster: its name, its CPU, its archspec target.
type Host = (&'static str, &'static str, usize);

const CLUSTERS: [(&str, &[Host]); 3] = [
    (
        "rome, genoa, icelake",
        &[
            ("rome", "AMD EPYC Rome", ZEN2_I),
            ("genoa", "AMD EPYC Genoa", ZEN4_I),
            ("icelake", "Intel Xeon Ice Lake", ICELAKE_I),
        ],
    ),
    (
        "rome, genoa",
        &[
            ("rome", "AMD EPYC Rome", ZEN2_I),
            ("genoa", "AMD EPYC Genoa", ZEN4_I),
        ],
    ),
    (
        "your laptops",
        &[
            ("laptopone", "Ryzen 7 5700U", ZEN2_I),
            ("laptoptwo", "i5-8265U", SKYLAKE_I),
            ("laptopthree", "i7-10510U", SKYLAKE_I),
        ],
    ),
];

/// Whether a binary for target `t` runs as promised on a node of target `n`.
fn runs(t: usize, n: usize) -> bool {
    t == n || ARCHS[n].ancestors.contains(&ARCHS[t].name)
}

/// Features of target `t` that a node of target `n` lacks.
fn lacks(t: usize, n: usize) -> Vec<&'static str> {
    ARCHS[t]
        .features
        .iter()
        .copied()
        .filter(|f| !ARCHS[n].features.contains(f))
        .collect()
}

/// Whether target `t` runs on every node of cluster `c`.
fn runs_all(t: usize, c: usize) -> bool {
    CLUSTERS[c].1.iter().all(|h| runs(t, h.2))
}

/// Whether `t` runs on every node of `c` and no target descended from it
/// does.
fn most_specific(t: usize, c: usize) -> bool {
    runs_all(t, c)
        && !(0..ARCHS.len())
            .any(|u| u != t && ARCHS[u].ancestors.contains(&ARCHS[t].name) && runs_all(u, c))
}

const TARGET_NAMES: [&str; 9] = [
    "x86_64",
    "x86_64_v2",
    "x86_64_v3",
    "x86_64_v4",
    "zen2",
    "zen3",
    "zen4",
    "skylake",
    "icelake",
];
const CLUSTER_NAMES: [&str; 3] = ["rome, genoa, icelake", "rome, genoa", "your laptops"];

/// Binaries for a target against the nodes of a cluster.
#[derive(Clone, Debug)]
pub struct Targets {
    target: usize,
    cluster: usize,
}

impl Targets {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            target: ZEN4_I,
            cluster: 0,
        }
    }

    fn hosts(&self) -> &'static [Host] {
        CLUSTERS[self.cluster].1
    }

    fn running(&self) -> usize {
        self.hosts()
            .iter()
            .filter(|h| runs(self.target, h.2))
            .count()
    }
}

impl Figure for Targets {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = ARCHS[self.target];
        svg.text(
            (4.0, 16.0),
            "lf-small lf-bold",
            &format!("Binary built with gcc -march={}", t.gcc),
        );
        svg.text(
            (4.0, 32.0),
            "lf-small lf-muted",
            &format!(
                "archspec target {}: {}",
                t.name,
                counted(t.features.len(), "feature", "features")
            ),
        );
        for (i, &(host, cpu, arch)) in self.hosts().iter().enumerate() {
            let y = 44.0 + 86.0 * i as f64;
            let ok = runs(self.target, arch);
            svg.rect(
                (2.0, y, 396.0, 76.0),
                4.0,
                if ok { "lf-fill-good" } else { "lf-fill-bad" },
            );
            svg.text((10.0, y + 18.0), "lf-small lf-bold", host);
            svg.text(
                (110.0, y + 18.0),
                "lf-small",
                &format!("{cpu}, target {}", ARCHS[arch].name),
            );
            if ok {
                svg.text(
                    (10.0, y + 40.0),
                    "lf-small lf-good lf-bold",
                    "Runs as promised:",
                );
                svg.text(
                    (10.0, y + 58.0),
                    "lf-small",
                    &if self.target == arch {
                        "the node's own target.".to_owned()
                    } else {
                        format!("{} descends from {}.", ARCHS[arch].name, t.name)
                    },
                );
            } else {
                let missing = lacks(self.target, arch);
                svg.text(
                    (10.0, y + 40.0),
                    "lf-small lf-bad lf-bold",
                    "Not promised: may stop with Illegal instruction.",
                );
                let shown: Vec<&str> = missing.iter().take(2).copied().collect();
                let more = missing.len().saturating_sub(2);
                svg.text(
                    (10.0, y + 58.0),
                    "lf-small lf-mono",
                    &if more > 0 {
                        format!("lacks {} and {more} more", shown.join(", "))
                    } else {
                        format!("lacks {}", shown.join(", "))
                    },
                );
            }
        }
        svg.text(
            (4.0, 318.0),
            "lf-small lf-bold",
            &format!(
                "Runs as promised on {} of {}.",
                self.running(),
                counted(self.hosts().len(), "node", "nodes")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("target", "Built for", &TARGET_NAMES, self.target),
            pick("cluster", "Cluster", &CLUSTER_NAMES, self.cluster),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("target")
            && k < ARCHS.len()
        {
            self.target = k;
        }
        if let Some(k) = action.picked("cluster")
            && k < CLUSTERS.len()
        {
            self.cluster = k;
        }
    }

    fn readout(&self) -> String {
        let t = ARCHS[self.target];
        let fails: Vec<String> = self
            .hosts()
            .iter()
            .filter(|h| !runs(self.target, h.2))
            .map(|h| {
                format!(
                    "{} ({} missing features)",
                    h.0,
                    lacks(self.target, h.2).len()
                )
            })
            .collect();
        format!(
            "A binary for {} (gcc -march={}) runs as promised on {} of the {} nodes of the cluster {}{}.",
            t.name,
            t.gcc,
            self.running(),
            self.hosts().len(),
            CLUSTERS[self.cluster].0,
            if fails.is_empty() {
                String::new()
            } else {
                format!(", and is not promised to run on {}", listed(&fails))
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cluster" => want.parse::<usize>().is_ok_and(|c| c == self.cluster),
            "target" => want == ARCHS[self.target].name,
            "allrun" => flag(want, runs_all(self.target, self.cluster)),
            "most" => flag(want, most_specific(self.target, self.cluster)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn load(f: &mut Modules, what: &str) {
        let i = PICKS.iter().position(|p| *p == what).unwrap();
        f.act(&Action::Pick("module".to_owned(), i));
        f.act(&press("load"));
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(prefixes(3, 2), 15);
        assert_eq!(prefixes_per_pair(3, 2), 18);
        // One more compiler adds 1 + 2 + 2 prefixes.
        assert_eq!(prefixes(4, 2) - prefixes(3, 2), 5);
        assert_eq!(killed_status(SIGILL), 132);
        assert_eq!(grouped(LOCK_BYTES), "79\u{202f}633");
        const { assert!(ZOPT_CHANGED < DAG_NODES && GCC16_CHANGED < DAG_NODES) };
        const { assert!(GCCCORE < DRY_RUN) };
        assert_eq!(V3_CHANGED + 4, DAG_NODES);
        assert_eq!(FORTRAN_CHANGED + CUDA_CHANGED + CUDA_ADDED, 17);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = stacks();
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
        if let Some(learn_types::Step::Text { body }) = lesson.steps.last() {
            assert!(body.starts_with("**What you can do now**"));
            assert!(body.ends_with("Next: the stack in one file."));
        } else {
            panic!("the lesson does not end with text");
        }
    }

    #[test]
    fn modules_follow_the_laptop_runs() {
        let mut f = Modules::new(&fig("stk-modules"));
        // A fresh login: Core only.
        assert_eq!(f.visible().len(), 3);
        // hdf5 is not visible yet.
        load(&mut f, "hdf5");
        assert!(f.said.error.is_some() && f.loaded.is_empty());
        load(&mut f, "gcc/12.3");
        assert_eq!(f.visible().len(), 5);
        load(&mut f, "openmpi");
        assert!(f.reached("visible=6"));
        load(&mut f, "hdf5");
        assert_eq!(
            f.loaded_names(),
            vec!["gcc/12.3", "openmpi/4.1.6", "hdf5/1.14.6"]
        );
        assert_eq!(
            f.path_entries(),
            vec![
                "/sw/gcc-12.3/openmpi-4.1.6/hdf5/1.14.6/bin",
                "/sw/gcc-12.3/openmpi/4.1.6/bin",
                "/sw/gcc/12.3/bin"
            ]
        );
        // The swap: openmpi changes version, hdf5 is reloaded.
        load(&mut f, "gcc/13.2");
        assert_eq!(
            f.loaded_names(),
            vec!["gcc/13.2", "openmpi/5.0.5", "hdf5/1.14.6"]
        );
        assert_eq!(
            f.said.changed,
            vec!["gcc/12.3 => gcc/13.2", "openmpi/4.1.6 => openmpi/5.0.5"]
        );
        assert_eq!(f.said.reloaded, vec!["hdf5/1.14.6"]);
        assert_eq!(f.mpi_home(), Some("/sw/gcc-13.2/openmpi/5.0.5"));
        // mpich cannot be loaded under 13.2.
        load(&mut f, "mpich");
        assert!(f.said.error.is_some());
        // Back to 12.3, then auto-swap to mpich: hdf5 follows.
        load(&mut f, "gcc/12.3");
        load(&mut f, "mpich");
        assert_eq!(f.said.replaced, vec!["openmpi/4.1.6 with mpich/4.2.3"]);
        assert_eq!(
            f.loaded_names(),
            vec!["gcc/12.3", "mpich/4.2.3", "hdf5/1.14.6"]
        );
        // The goal: swap the compiler, mpich and hdf5 go inactive.
        assert!(!f.reached("inactive=mpich"));
        load(&mut f, "gcc/13.2");
        assert!(f.reached("inactive=mpich&loaded=gcc/13.2"));
        assert_eq!(f.inactive, vec!["mpich", "hdf5"]);
        assert_eq!(f.mpi_home(), None);
        assert!(f.readout().contains("inactive: mpich and hdf5"));
        assert!(f.draw().contains("Now inactive: mpich, hdf5"));
        // And back: both are activated.
        load(&mut f, "gcc/12.3");
        assert!(f.inactive.is_empty());
        assert_eq!(
            f.loaded_names(),
            vec!["gcc/12.3", "mpich/4.2.3", "hdf5/1.14.6"]
        );
        assert_eq!(f.said.activated, vec!["mpich/4.2.3", "hdf5/1.14.6"]);
        f.act(&press("purge"));
        assert!(f.loaded.is_empty() && f.visible().len() == 3);
        // Every module file of the tree.
        assert_eq!(TREE.len(), 9);
    }

    /// Every state reachable in up to five actions with mpich inactive has
    /// gcc/13.2 loaded: the only way there is the swap of the goal.
    #[test]
    fn mpich_goes_inactive_only_by_the_compiler_swap() {
        let start = Modules::new(&fig("stk-modules"));
        let mut frontier = vec![start];
        let mut found = 0;
        for _ in 0..5 {
            let mut next = Vec::new();
            for f in &frontier {
                for p in PICKS {
                    let mut g = f.clone();
                    g.load(p);
                    if g.reached("inactive=mpich") {
                        found += 1;
                        assert!(g.reached("loaded=gcc/13.2"));
                    }
                    next.push(g);
                }
                let mut g = f.clone();
                g.purge();
                next.push(g);
            }
            frontier = next;
        }
        assert!(found > 0);
    }

    #[test]
    fn concretising_follows_the_rules() {
        let f = Concretise::new(&fig("stk-concretise"));
        let dag = f.dag().unwrap();
        assert_eq!(dag.len(), 6 - 1, "one MPI provider of the two");
        assert!(f.to_build().is_empty());
        assert!(!f.reached("twompi=1") && !f.reached("rebuild=3"));
        assert!(dag.iter().all(|n| n.hash.len() == 7));
        // Hashes differ between nodes.
        let mut hashes: Vec<&String> = dag.iter().map(|n| &n.hash).collect();
        hashes.sort();
        hashes.dedup();
        assert_eq!(hashes.len(), dag.len());
        // The failures.
        let err = |ask: Ask| concretise(ask).unwrap_err();
        assert!(
            err(Ask {
                mpi: 4,
                ..Ask::default()
            })
            .contains("two providers")
        );
        assert!(
            err(Ask {
                mpi: 2,
                ..Ask::default()
            })
            .contains("conflicts with '^mpich@4.0:4.0.3'")
        );
        assert!(
            err(Ask {
                mpi: 3,
                cuda: true,
                ..Ask::default()
            })
            .contains("hwloc is not a dependency")
        );
        // A change rebuilds the node and what is above it.
        let build = |ask: Ask| Concretise::with(ask).to_build();
        assert_eq!(
            build(Ask {
                fortran: true,
                ..Ask::default()
            }),
            vec!["hdf5"]
        );
        assert_eq!(
            build(Ask {
                zopt_off: true,
                ..Ask::default()
            }),
            vec!["zlib-ng", "cmake", "hdf5"]
        );
        assert_eq!(
            build(Ask {
                cuda: true,
                ..Ask::default()
            }),
            vec!["hwloc", "openmpi", "hdf5"]
        );
        // mpich: hwloc keeps its hash.
        assert_eq!(
            build(Ask {
                mpi: 1,
                ..Ask::default()
            }),
            vec!["mpich", "hdf5"]
        );
        // The rebuilt question.
        assert_eq!(
            build(Ask {
                mpi: 1,
                zopt_off: true,
                ..Ask::default()
            }),
            vec!["zlib-ng", "cmake", "mpich", "hdf5"]
        );
        assert_eq!(
            Ask {
                mpi: 1,
                zopt_off: true,
                ..Ask::default()
            }
            .spec(),
            "hdf5+mpi ^mpich ^zlib-ng~opt"
        );
        assert_eq!(Ask::default().spec(), "hdf5+mpi ^openmpi");
    }

    /// Search every spec the controls make for the states each goal and
    /// explanation speaks of.
    #[test]
    fn the_setting_space_holds_what_the_text_says() {
        let all = Ask::all();
        assert_eq!(all.len(), 40);
        let meets = |goal: &str| -> Vec<Ask> {
            all.iter()
                .copied()
                .filter(|&a| Concretise::with(a).reached(goal))
                .collect()
        };
        let three = meets("rebuild=3&mpi=openmpi&toggles=1");
        assert_eq!(
            three,
            vec![
                Ask {
                    zopt_off: true,
                    ..Ask::default()
                },
                Ask {
                    cuda: true,
                    ..Ask::default()
                }
            ]
        );
        // Every failing spec, and why.
        for a in &all {
            let r = concretise(*a);
            match (a.mpi, a.cuda) {
                (4, _) | (2, _) | (3, true) => assert!(r.is_err(), "{a:?}"),
                _ => assert!(r.is_ok(), "{a:?}"),
            }
        }
        assert_eq!(meets("twompi=1").len(), 8);
        // Without any change, nothing is built; with only +fortran, 1.
        assert_eq!(meets("rebuild=0").len(), 1);
    }

    #[test]
    fn the_concretise_figure_draws_and_acts() {
        let mut f = Concretise::new(&fig("stk-concretise"));
        assert!(f.draw().contains("openmpi@5.0.10"));
        assert!(f.draw().contains("installed"));
        f.act(&press("zopt"));
        assert!(f.reached("rebuild=3&mpi=openmpi&toggles=1"));
        assert!(
            f.readout()
                .contains("3 of them (zlib-ng, cmake and hdf5) have hashes")
        );
        assert!(f.draw().contains("build"));
        f.act(&Action::Pick("mpi".to_owned(), 4));
        assert!(f.reached("twompi=1&ok=0"));
        assert!(f.draw().contains("Cannot concretise"));
        assert!(f.readout().contains("cannot be concretised"));
        f.act(&Action::Pick("mpi".to_owned(), 3));
        assert!(f.draw().contains("no mpi node"));
        // Every spec string fits the line after its label.
        for a in Ask::all() {
            assert!(a.spec().len() <= 57, "{}", a.spec());
        }
    }

    #[test]
    fn targets_follow_archspec() {
        // Ancestry and features agree: a target runs on a node exactly when
        // the node has every feature the target lists.
        for t in 0..ARCHS.len() {
            for n in 0..ARCHS.len() {
                assert_eq!(runs(t, n), lacks(t, n).is_empty(), "{t} on {n}");
            }
        }
        // Feature counts as archspec gives them.
        let counts: Vec<usize> = ARCHS.iter().map(|a| a.features.len()).collect();
        assert_eq!(counts, vec![0, 9, 18, 23, 28, 31, 45, 26, 43]);
        // The laptop runs: x86-64-v4 cannot run on skylake, znver3 is not
        // promised there.
        assert!(!runs(3, SKYLAKE_I));
        assert!(!runs(5, SKYLAKE_I));
        assert!(lacks(5, SKYLAKE_I).contains(&"vaes"));
        assert!(lacks(5, SKYLAKE_I).contains(&"clwb"));
        assert!(runs(2, SKYLAKE_I) && runs(2, ZEN2_I));
        // The most specific target on every cluster.
        let best = |c: usize| -> Vec<&str> {
            (0..ARCHS.len())
                .filter(|&t| most_specific(t, c))
                .map(|t| ARCHS[t].name)
                .collect()
        };
        assert_eq!(best(0), vec!["x86_64_v3"]);
        assert_eq!(best(1), vec!["zen2"]);
        assert_eq!(best(2), vec!["x86_64_v3"]);
        let all0: Vec<&str> = (0..ARCHS.len())
            .filter(|&t| runs_all(t, 0))
            .map(|t| ARCHS[t].name)
            .collect();
        assert_eq!(all0, vec!["x86_64", "x86_64_v2", "x86_64_v3"]);
        // The explanation's reasons.
        assert!(!runs(ZEN2_I, ICELAKE_I));
        assert_eq!(
            lacks(ZEN2_I, ICELAKE_I),
            vec!["clzero", "fsgsbase", "sse4a"]
        );
        // archspec's definitions, not the hardware: zen2 lists no adx or
        // rdrand, so a skylake binary is "not promised" on a Zen 2.
        assert_eq!(lacks(SKYLAKE_I, ZEN2_I), vec!["adx", "rdrand"]);
        assert!(ARCHS.iter().all(|a| !a.features.contains(&"sse3")));
        assert!(runs(3, ZEN4_I) && runs(3, ICELAKE_I) && !runs(3, ZEN2_I));
    }

    #[test]
    fn the_target_figure_reaches_its_goal() {
        let mut f = Targets::new(&fig("stk-target"));
        let goal = "cluster=0&allrun=1&most=1";
        assert!(!f.reached(goal));
        assert!(f.readout().contains("runs as promised on 1 of the 3 nodes"));
        f.act(&Action::Pick("target".to_owned(), 2));
        assert!(f.reached(goal));
        assert!(f.draw().contains("Runs as promised on 3 of 3 nodes."));
        f.act(&Action::Pick("target".to_owned(), 1));
        assert!(f.reached("allrun=1&most=0"));
        f.act(&Action::Pick("target".to_owned(), 3));
        assert!(f.draw().contains("Not promised"));
        assert!(f.draw().contains("lacks avx512bw, avx512cd and 3 more"));
        f.act(&Action::Pick("cluster".to_owned(), 2));
        assert!(f.draw().contains("laptopthree"));
        assert!(!f.reached(goal));
    }
}
