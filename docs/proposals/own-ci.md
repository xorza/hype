# CI of this repository's own

CI takes seven actions of [`xorza/rust-ci`](https://github.com/xorza/rust-ci), which is made for packages in Rust. What is in Rust here is the harness, one package with no dependency. So this repository's needs become rules there, a change of CI is a commit in two repositories and a pin, and half of what is taken serves nothing here.
And a run is still red where GitHub has no Mac: what [the change before](ci.md) rested on for that does not hold.

This goes on from the branch `ci-one-compiler`, whose first run passed in all that had a machine: 28 minutes in place of 47. Its one compiler, its lane `gate-changed`, its job `library` and the arguments of the scripts stay. The [measurements](../research/2026-12-27-ci.md#own-actions) are apart.

| What is wrong | Why | Batch |
|---|---|---|
| Red where GitHub has no Mac, 19 of the last 83 jobs for one | GitHub fails the run whatever the job's `continue-on-error` says | 2 |
| A run asks for three Macs, and today got one | A job for each lane | 2 |
| A report of crashes names those that tests make on purpose: of 21 runs that had one, 20 had no other | It is made for programs that are not to crash | 1 |
| A cache, a toolchain, a log and a summary are set up for a package with nothing to keep | `setup`, `test` and `failure-report` are made for any workspace | 1 |
| A change of CI is made in two repositories | The actions are in the other one | 1 |

## The shape

```text
.github/
  workflows/
    ci.yml          compiler ─┬─ gate, changed, library   Linux on both processors, Windows
                              ├─ sanitizers
                              └─ macos                    starts macos.yml, waits, and is as it ended
                    bootstrap-c, workflows
    macos.yml       one job: gate, gate-changed, the scripts of the library
    upstream.yml    as now
  actions/
    compiler/       takes the compiler that a run built: its own, or the one that `run` names
    gate/           the steps of the gate
    library/        what a system lacks, and the scripts that it can run
  macos.py          `start` and `wait`, what the job `macos` runs
  macos_test.py     holds how a job is judged to what GitHub gave, in the job `workflows`
  actionlint.yaml   the names of the newest machines
  zizmor.yml
```

`gate` and `library` are actions as two workflows have their steps. What one job alone does stands in its workflow.

```yaml
# ci.yml
  gate:
    needs: compiler
    strategy:
      fail-fast: false
      matrix: { os: [ubuntu-26.04, ubuntu-26.04-arm, windows-2025] }
    runs-on: ${{ matrix.os }}
    timeout-minutes: 45
    steps:
      - uses: actions/checkout@…
      - uses: ./.github/actions/compiler
      - uses: ./.github/actions/gate

  macos:
    needs: compiler
    if: ${{ !github.event.pull_request.head.repo.fork }} # The token of a fork may start nothing.
    runs-on: ubuntu-26.04
    timeout-minutes: 75
    permissions: { contents: read, actions: write }
    env:
      GH_TOKEN: ${{ github.token }}
      BRANCH: ${{ github.head_ref || github.ref_name }}
    steps:
      - uses: actions/checkout@…
      - id: start
        run: .github/macos.py start "$BRANCH" # Its output `run` is the number of the run.
      - run: .github/macos.py wait "$RUN"
        env: { RUN: "${{ steps.start.outputs.run }}" }
      - if: ${{ cancelled() && steps.start.outputs.run }}
        run: gh run cancel "$RUN"
        env: { RUN: "${{ steps.start.outputs.run }}" }
```

```yaml
# macos.yml
run-name: macOS, for run ${{ inputs.run }}
on:
  workflow_dispatch:
    inputs:
      commit: { required: true, type: string }
      run: { description: The run of `ci.yml` that built the compiler, required: true, type: string }
permissions: { contents: read, actions: read }
jobs:
  macos:
    runs-on: macos-26
    timeout-minutes: 50
    steps:
      - uses: actions/checkout@…
        with: { ref: "${{ inputs.commit }}" }
      - uses: ./.github/actions/compiler
        with: { run: "${{ inputs.run }}" }
      - uses: ./.github/actions/gate
      - if: ${{ !cancelled() }}
        run: cd tests/harness && cargo --locked gate-changed
      - if: ${{ !cancelled() }}
        uses: ./.github/actions/library
        with: { without: "gpu,nginx" }
```

`start` asks GitHub for the run with [`return_run_details`](https://docs.github.com/en/rest/actions/workflows#create-a-workflow-dispatch-event), so the answer names it and nobody has to look for it, and gives it `GITHUB_SHA` and `GITHUB_RUN_ID`. `wait` asks every 30 s how the run is. A request that fails is asked again the next time, and the limit of the job ends both.
The limit is what GitHub takes to give up, some 17 minutes, and the 50 of the Mac. Then `wait` judges the one job:

| The job of `macos.yml` | `wait` |
|---|---|
| `success` | passes |
| `cancelled`, with no machine and no step | passes, with a warning: "not tested on macOS, as GitHub had no machine" |
| anything else, or no job | fails, with the address of the run |

## Decided

- **CI uses no action but GitHub's own and this repository's.** What it needs is particular: four compilers in one artifact, Mesa and GameInput on Windows, gamepads on Linux. Each compiler looked at that has its CI at GitHub holds it in its own repository: [Odin](https://github.com/odin-lang/Odin/blob/master/.github/workflows/ci.yml) and [Crystal](https://github.com/crystal-lang/crystal/blob/master/.github/workflows/linux.yml) take GitHub's actions alone,
  [V](https://github.com/vlang/v/tree/master/ci), [Nim](https://github.com/nim-lang/Nim/tree/devel/ci) and [Zig](https://github.com/ziglang/zig/tree/master/ci) have scripts of their own. Refused: `rust-ci`, by which each need of this repository is weighed for others too. Cost: what both need, as a new version of Mesa, is changed twice.
- **The toolchain is what cargo installs itself**, by `tests/harness/rust-toolchain.toml`, so there is no step for it, as the job `sanitizers` has none already. `compare.py` of `tls`, the one script that builds something in Rust, runs cargo from that folder, and so by the same one. Refused: a step for it; a second pin.
- **No crash is captured.** Of the 54 failed runs whose logs can be read one had a crash that no test had made on purpose, `bootstrap-c.exe` out of stack, and there the failed test named itself and its line. A test of the harness says how a program ended, by which signal or status. The user's choice. Refused: the capture made here, some 200 lines for three systems, with a list of the crashes that tests make on purpose, which has to follow them; the dumps uploaded alone, which for macOS and Windows are read on such a machine. Cost: a crash that only a
  machine of CI has gives no stack, and is looked for by a step added on a branch, as was done for [Mesa's on ARM](../../library/gpu/AGENTS.md).
- **A failed job is read in its log**, which cargo ends with the names of the tests that failed. Refused: the same in the summary, for which each lane's output has to be kept in a file. What the scripts write is still uploaded, by its job and machine.
- **macOS has a workflow of its own, which `ci.yml` starts by the token of the run, so nobody is told how it ended**: a notice goes to [whoever started a run](https://docs.github.com/en/actions/concepts/workflows-and-actions/notifications-for-workflow-runs), and that is then `github-actions[bot]`. The token [may start one](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow#triggering-a-workflow-from-a-workflow) by `workflow_dispatch`.
  A mistake on macOS still fails `ci.yml`, by the job that waits. The commit has no red mark for want of a Mac either, as GitHub gives it none for a run started by `workflow_dispatch`. Refused: `continue-on-error`, tried on 27 December, by which the run was red with [every job that ran well](https://github.com/xorza/hype/actions/runs/52130188182); a workflow on a push, whose notice comes as before; a Mac of one's own, which has to be there and kept. Cost: a machine that
  waits; a red run of `macos.yml` in the list where there was no Mac.
- **A pull request has macOS too, but for one from a fork.** Dependabot's token reads alone [by default](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-on-actions), and `permissions` gives it more, as [GitHub's own examples](https://docs.github.com/en/code-security/tutorials/secure-your-dependencies/automate-dependabot-with-actions) do. Both pull requests there have been are Dependabot's.
- **The run that started a Mac ends it**, by a step for when it is cancelled. Refused: a `concurrency` of `macos.yml`, by which the Mac of a cancelled run works on until the next one starts its own, or to its end where the compiler does not build.
- **`macos.py` is in Python**, as every script of this repository is, and its test is of the kind of `peers_test.py`. What it judges is a function of the job as GitHub gives it, so the test needs no network.
- **The gate builds the bootstrap by the preset `native` on every system.** On Ubuntu the system's compiler is GCC, which `gcc` names there today, so the two differ by a flag for debugging. The harness [builds that preset itself](../../tests/harness/AGENTS.md), so nothing has to name its path. Refused: a preset for each row, handed down to the action and to the harness.
- **`gate` and `library` are composite actions**, as a macOS job runs the steps of both after each other. Refused: a reusable workflow, which is made of jobs, and each would ask for a Mac; the steps written twice. Cost: GitHub shows an action as one step, so the time of a lane is read in its log, and a step in one has no limit of its own. The harness ends a program that hangs after ten minutes, and the job has a limit.
- **One job for macOS and not three**, as each one asks for a machine that may not come. Its lanes run one after the other, some 25 to 30 minutes by my estimate, about as long as `changed` on Windows takes. Refused: three, of which one may come and two not, as today.
- **Every job is judged by GitHub**, so the job `result`, the list of what it needs and each `continue-on-error` go.
- **`actionlint` and `zizmor` are fetched at a version and held to a hash**, and find their settings [where they look for them](https://docs.zizmor.sh/configuration/). Cost: a new version is taken by hand, as Dependabot reads neither.
- **What a system lacks stands once, in `library`**: Mesa's driver and the loader for Windows come back from `lavapipe`, at the versions there are now. `LVP_POISON_MEMORY` stays, by which Mesa fills new memory with what no program expects.
- **What a script that failed wrote is uploaded by the action `library`**, under the names of the system and the processor, as two of its machines have Linux.

## Not known

- **Whether the notice stays away** for a run that `github-actions[bot]` started. GitHub's words say so, and it shows the first time that a Mac is missing. If it does not, batch 2 has bought one Mac a run in place of three and no more.
- **How long the one job of macOS takes.** `gate` took 13 minutes there. `changed` had no machine. If it is over 40, its limit and that of the job that waits go up together.

## Batches

Each is tried on the branch by `workflow_dispatch` and leaves the guides right.

1. **Its own actions**: `gate` and `library`, the linters with their settings, `compare.py`, and what the guides say of `rust-ci`, which nothing names after it. The capture, the report, the summary, `result` and `continue-on-error` go too. macOS is a row of `gate`, `changed` and `library` still, and red where there is no machine, as on `master`.
2. **macOS**: `macos.yml`, `macos.py` with its test, the input `run` of `compiler`, the job `macos`, and what the guides say of a missing Mac. The rows for macOS go. GitHub starts a workflow by hand only [once it is on the default branch or has run](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch), so on the branch `macos.yml` has a `push` too for one run, which does nothing, and which is taken out again.
3. **What lasts** of this file and of [`ci.md`](ci.md) goes to the guides, and both are deleted.
