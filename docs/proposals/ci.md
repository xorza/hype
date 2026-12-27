# CI: one compiler a run, and one way to run a check

CI finds real mistakes and answers too late: a run takes up to 47 minutes, and of 113 pushes to `master` 67 were cancelled by the next before they had a result. Half of the red ones had no fault of ours. The [measurements](../research/2026-12-27-ci.md) are apart.

| What is wrong | Why | Batch |
|---|---|---|
| Red where GitHub has no Mac | A job without a machine fails its run | 2 |
| A push of documents alone cancels the check of code | `ci.yml` starts on every push | 2 |
| 8 to 20 s a job for a cache of 0.4 MB | `setup` caches what a package with no dependency has not | 2 |
| The tests of changed texts, more than half of the gate's work, stand in line with the rest | They are in the lanes of the other tests | 3 |
| The compiler is built eleven times a run | Each job begins at the C sources | 4 |
| A check is run in several ways: some scripts build what they test and some are given it, what is expected of the GPU is changed by `sed` in the workflow, and what a machine lacks is left out by one without a word that fails | Steps grew in `ci.yml` and not in the scripts | 5 |
| `crypto`, `graphics`, `desktop`, `desktop-macos` and `network.yml` do one thing, the scripts of `library/` | A job for each system and each package | 6 |

## The shape

```text
ci.yml       a push, a pull request, by hand
  compiler ──┬─ gate (4 systems)         fmt, lint, doc, the C bootstrap, gate-test, gate-self, gate-debug
             ├─ changed (4 systems)      gate-changed
             ├─ sanitizers               the part of it that asks the bootstrap
             └─ library (4 systems)      the scripts of library/*/tests
  bootstrap-c (3)     TinyCC, Clang, the sanitizers, tidy, format
  workflows           actionlint, zizmor
  result              red where a job ran and failed

upstream.yml each night: what is translated is of the newest release, as now
```

At most 17 jobs run at once, 3 of them on macOS, of the [20 and 5](https://docs.github.com/en/actions/reference/limits) there may be.

```yaml
on:
  push:
    branches: [master]
    paths: &code ["**", "!docs/**", "!**/*.md", docs/DESIGN.md] # A test reads the examples of the last.
  pull_request:
    paths: *code
  workflow_dispatch:

jobs:
  compiler:
    runs-on: ubuntu-26.04-arm
    steps:
      - uses: actions/checkout@…
      - run: |
          (cd compiler/c && cmake --preset native && cmake --build --preset native --target bootstrap-c)
          build/c/native/bootstrap-c build compiler/hype/driver --output "$RUNNER_TEMP/first"
          "$RUNNER_TEMP/first" build compiler/hype/driver --output "$RUNNER_TEMP/hype"
          for target in aarch64-linux aarch64-macos x86_64-linux x86_64-windows; do
            case $target in *-windows) name=hype.exe ;; *) name=hype ;; esac
            "$RUNNER_TEMP/hype" build compiler/hype/driver --target $target --output "$RUNNER_TEMP/compilers/$target/$name"
          done
      - uses: actions/upload-artifact@…
        with: { name: compilers, path: "${{ runner.temp }}/compilers", retention-days: 7 }

  library:
    name: library (${{ matrix.os }})
    needs: compiler
    runs-on: ${{ matrix.os }}
    continue-on-error: ${{ startsWith(matrix.os, 'macos-') }} # `result` judges it.
    strategy:
      fail-fast: false
      matrix:
        include:
          - { os: ubuntu-26.04 }
          # What Mesa 26.2.4 builds a scene of rays by crashes on ARM, with no shader of ours.
          - { os: ubuntu-26.04-arm, without: --without rays }
          # The GPU of these machines is a pretended one without Metal 4.
          - { os: macos-26, without: --without gpu --without nginx }
          - { os: windows-2025, without: --without layers }
    env:
      WITHOUT: ${{ matrix.without }}
    steps:
      - uses: actions/checkout@…
      - uses: ./.github/actions/compiler # Takes the four, and sets HYPE and HYPE_COMPILERS.
      - uses: xorza/rust-ci/setup@…      # Then `lavapipe`, `crash-capture`, Go, and what else each system lacks.
      - run: library/platform/tests/declared.py "$HYPE" "$RUNNER_TEMP/platform" $WITHOUT
      - if: ${{ !cancelled() }}
        run: library/window/tests/window.py "$HYPE" "$RUNNER_TEMP/window" $WITHOUT
      # …
      - if: ${{ !cancelled() && runner.os != 'Windows' }}
        run: library/tls/tests/connect.py "$HYPE" "$RUNNER_TEMP/tls" $WITHOUT
      - uses: xorza/rust-ci/failure-report@…
        if: failure()

  result:
    needs: [compiler, gate, changed, sanitizers, library, bootstrap-c, workflows]
    if: ${{ !cancelled() }}
    runs-on: ubuntu-26.04
    permissions: { actions: read }
    steps:
      - uses: xorza/rust-ci/result@…
```

What runs where, the same as now but for macOS's two scripts, which ran at night:

| Scripts | Systems |
|---|---|
| `declared.py`, `window.py`, `terminal.py`, `numbers.py` | all four |
| `connect.py` of `tls` and of `http` | Linux on both processors, macOS |
| `peers_test.py`, `compare.py` of `crypto` and of `tls`, `bogo.py`, `h2spec.py`, `timing.py` of both, `elementary.py` | Linux on both processors |

## Decided

### The run

- **One job builds the compiler, for all four targets, and every other job that needs it takes it.** ARM Linux is the quickest machine, and each target is some seconds more once there is a compiler that is optimized; the first one, which is not, is most of the two minutes. Its bytes do not depend on the folder it is built in, tried with the one for Windows and its PDB.
  The four are one artifact of 52 MB, which every job takes whole, so there is one name and one action. Refused: a build in each job; a cache of the last compiler, which a change of the language may make useless and which saves a minute of one job; an artifact a target, as the gate needs all. Cost: where the compiler does not build, the jobs after it say nothing.
- **What each machine's own bootstrap leads to is held to it by the harness, and not by a job.** `HYPE_COMPILERS` names the folder of the four, `<target>/hype`, as the harness has its own in `self/compilers`.
  - `COMPILER` is then this system's, copied to where it is built else, so no test waits for a build. With the one that a last run kept two are built first, as today.
  - `the_kept_compiler_builds_the_one_the_bootstrap_builds` holds it to what this machine's bootstrap leads to, as now, by all four C compilers of the gate.
  - `a_program_gives_what_its_case_says`, which builds the compiler for every target, holds each file of each to the folder, the debug files too.
  - So the job `same` and the files it compares go, and the machine that differs tells of it.
- **`bootstrap-c` takes nothing of `compiler`** and compares what TinyCC and Clang make of the first compiler among themselves, as now, and what the sanitizers' build makes too, which only today's job `changed` runs over the whole compiler. So the bootstrap in C is judged where the compiler in Hype does not build.
- **The tests that change texts are a lane and a job of their own, on all four systems, for each push.** `cargo gate-changed` is `test --test hype --all-features -- --ignored changed::`, `gate-self` skips `changed::`, and the chain by hand has both. `no_accepted_program…`, which `gate-test` runs now, becomes an ignored test as the rest. The job is beside the gate, so what is checked is the same and the wait is shorter. The user's choice.
  Refused: one system for each push and the others at night, by which a text that only the compiler of Windows or macOS falls over is found a day later. Cost: a third job for macOS, which has too few machines.
- **The job `sanitizers` names its three modules**, `cargo --locked test --test hype -- --ignored changed::soundness:: changed::parsed:: changed::mutants::`, as filters add up and one after the alias would narrow nothing. The filter it has now, `a_changed_package`, also runs a test of the cache that asks the bootstrap nothing.
- **A job that got no machine is no failure.** The macOS jobs have `continue-on-error`, and `result` reads every job of this attempt from GitHub's API, a hundred a page. By a job's `conclusion`:
  - `success` and `skipped` are well. What a job was skipped for is red itself.
  - `cancelled` with `runner_id` 0 and no steps is a warning and a line in the summary, "not tested: gate (macos-26), GitHub had no machine".
  - Anything else fails it. A failure that `continue-on-error` lets pass is still `failure` there, as in [this run of CPython](https://github.com/python/cpython/actions/runs/52109042652), which passed.

  Refused: `continue-on-error` alone, which hides a mistake on macOS; to start the job again, which can be done only once the run has ended and the notice is sent. Cost: a green run may have no macOS in it, which the summary says and the next push makes good.
  **Not known**: whether `continue-on-error` lets a job without a machine pass, which cannot be tried at will. If not, all is as today, and the macOS jobs go to a workflow of their own, which `ci.yml` starts and waits for.
- **Documents alone start no run**, by [`paths`](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#onpushpull_requestpull_request_targetpathspaths-ignore), where a later line wins over one before it. The branch is not protected, so no check that is left out is waited for.
- **A newer push cancels the run before it, on `master` too**, as now, so the newest has its answer soonest, and as `rust-ci` has decided for its callers. The user's choice. Refused: the newer one waits, by which nearly twice as many commits would have a result. Cost: most commits have none, fewer of them as a run gets shorter
  and as documents cancel nothing.

### The scripts of the library

- **They are one job on all four systems, `library`, and each system runs those that it can.** So a system's machine is made ready once, macOS's two scripts for the network take no machine of their own and run for each push, and `network.yml` goes. Refused: a job for the packages that speak with other programs and one for those of the desktop, by which the script of
  [time zones](time-zones.md), which every system has to run, belongs to neither; a workflow at night, for which the compiler is built once more. A new script is a line here and no job.
- **A script is one command, `<script> <hype> <folder>`, that builds what it needs and says what is wrong**, as most are now, so a person runs by hand what CI runs. The workflow holds what a machine lacks, and no logic of a test.
  - `window.py` builds `triangle` and `events` and starts what is now `compositor.py`, `desktop.py` or `mac_desktop.py`, by the system.
  - `declared.py` starts `layouts.py`, or on macOS `methods.py`, and fetches Vulkan's headers at the commit it names, by `peers.fetch_commit`.
  - `numbers.py` is new: it runs the program with the validation layer and holds what the GPU gives back to `expected.txt`, without the lines of what is left out. With no `gpu` it says so and is done.
  - `terminal.py` builds its program, and `timing.sh` becomes `timing.py`.
- **A script asks for everything, and what a machine lacks is named: `--without <part>`**, one of `gpu`, `layers`, `nginx`, `pads`, `rays` and `screen`, which is a list in `peers.py`. Each script takes any of them, so a row of the matrix says it once. It takes the place of `--validated`, `--pads`, `--ticks`, `--whole`, `--no-rays` and `--without-nginx`, some of which add and some leave out.
  Refused: to leave out what is not found, as `compositor.py` does with gamepads, by which a machine of CI that lost something is green.
- **`python3` is named by the script's first line on every system**, as Python for Windows of these machines [has it](https://github.com/actions/python-versions/blob/main/installers/win-setup-template.ps1).
- **A crash is told by `crash-capture` and `failure-report` in `gate`, `changed` and `library`**, in place of the second run under gdb in `graphics`. Cost: no names in Mesa's own code, which that one fetched, and no registers.

### What is shared

- **Three things change in `rust-ci`, and are tagged `v2`.** `result` is new, as whoever else has a macOS lane has the same red runs. `setup` takes `cache: false`. `lavapipe` gets the versions that `ci.yml` has now, 26.3.3 and 1.4.370, so they stand once. On Windows `library` copies its loader to the system's folder, the one it is
  [taken from](../../library/window/AGENTS.md).
- **Its pin is a tag's commit with the tag beside it**, as its README has it, and not `# master`. Dependabot reads `.github/actions/*` too.
- **One action of this repository, `.github/actions/compiler`**, as `gate`, `changed`, `sanitizers` and `library` take the compiler by it: it fetches the artifact, makes this system's executable and sets `HYPE` and `HYPE_COMPILERS`. What one job alone does stays in `ci.yml`.

## Batches

Each leaves CI green, is tried on a branch by `workflow_dispatch`, and brings the guides it makes wrong up to date.

1. **`rust-ci`**: `result` with its test in that repository's own CI, by lists of jobs as GitHub gives them: all well, one that failed, one with no machine, one that ran and was cancelled. Then `cache`, the versions, and the tag.
2. **Less noise**: `paths`, `result`, `continue-on-error` of the macOS jobs, `cache: false`, the pin.
3. **The lane `gate-changed`**. First the six tests move as they are: `soundness.rs`, `mutants.rs` and `refactorings.rs` into `changed/`, and one test each of `suites.rs`, `lsp.rs` and `formatter.rs` to `changed/parsed.rs`, `changed/served.rs` and `changed/formatted.rs`. Then the alias, the chain in `tests/harness/AGENTS.md`, and the jobs.
4. **One compiler**: the job, the action, `HYPE_COMPILERS` in the harness, the sanitizers' build in `bootstrap-c`; `same` goes. Then the time is measured.
5. **The scripts**: `--without`, `window.py`, `declared.py`, `numbers.py`, `terminal.py`, `timing.py`. The jobs stay as they are and call them.
6. **One job `library`**: `crypto`, `graphics`, `desktop`, `desktop-macos` and `network.yml` go into it, with crash capture. What lasts of this file goes to the `AGENTS.md` of the root, `tests/`, `tests/harness/`, `compiler/c/` and `library/`, and it is deleted.

My estimate, from the times of one run: the slowest job, on Windows, from 44 minutes to some 25, after the two or three of `compiler`. If it is still over 20 after batch 4, `gate-self` becomes a job beside the gate too, on all four systems alike.
