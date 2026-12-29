# CI

What CI runs is in `workflows/`, and what it runs by is decided here.

- **CI uses no action but GitHub's own and those of `.github/actions/`.** What it needs is particular, as the compilers of every system in one artifact, or Mesa and GameInput on Windows. [Odin](https://github.com/odin-lang/Odin/blob/master/.github/workflows/ci.yml) and [Crystal](https://github.com/crystal-lang/crystal/blob/master/.github/workflows/linux.yml) do so too.
  - Cost: what several need, as a new version of Mesa, is changed in each.
- **`actionlint`, `zizmor` and the CLI of tree-sitter are fetched at a version and held to a hash.**
  - Cost: a new version is taken by hand, as Dependabot reads none of them.
- **The repository's settings take no action but GitHub's own, and each by a full hash**, so GitHub refuses what the rule above does.
- **One job builds the compiler for every system, and each job that needs it takes it**, by `.github/actions/compiler`, as the first one, which is not optimized, is most of what a build costs. The harness of each machine [holds it](../tests/harness/AGENTS.md) to what its own bootstrap leads to. The job `bootstrap-c` takes none, and so judges the bootstrap where that compiler does not build.
  - Cost: the jobs after it then say nothing.
- **CI captures no crash.** A test says which program ended, and by which signal or status. The user's choice.
  - Refused: the system's debuggers over each crash, as of 21 runs that [reported one](../docs/research/2026-12-27-ci.md) 20 had only those that tests make on purpose.
  - Cost: a crash that only a machine of CI has gives no stack, and is looked for by a step added on a branch.

## What a run answers for

- **A pull request merges once the job `result` of `ci.yml` passed for it**, by a ruleset of the repository, and `result` ends as all the others did. So a job may be split or renamed, and no list on GitHub follows. Where GitHub had no Mac, `macos` has passed, with its warning, and holds nothing up. An admin still pushes to `master` itself, unchecked: the user's choice. Nobody removes `master` or rewrites it, which is a ruleset apart, as who may pass by one passes by all of it.
  - Cost: a new job joins its `needs` by hand.
- **A newer push cancels the run before it, on `master` too**, so the newest has its answer soonest. The user's choice.
  - Cost: some commits have no result.
- **A push of documents alone starts no run**, by the `paths` of a push in `ci.yml`, as it would cancel the run of the code before it. `docs/DESIGN.md` does start one, as a test reads its examples.

## macOS

- **macOS has a workflow of its own, `macos.yml`, which the job `macos` of `ci.yml` starts by the token of its run**, waits for, and ends as. GitHub often has no Mac for a job, and [fails the run](../docs/research/2026-12-27-ci.md) for it whatever `continue-on-error` says. That is then a run of `github-actions[bot]`, and a notice goes to [whoever started one](https://docs.github.com/en/actions/concepts/workflows-and-actions/notifications-for-workflow-runs). `macos.py` tells a Mac that never came, a warning, from a failure, which fails `ci.yml`.
  - Cost: a machine that waits; a green run of `ci.yml` may have no macOS in it, which its warning says; none for a pull request from a fork, whose token may start nothing.
- **macOS is one job and not three**, as each asks for a machine that may not come. Its lanes run one after the other. So `gate` and `library` are composite actions, which both workflows have.
  - Cost: GitHub shows an action as one step, so the time of a lane is read in its log.
- **The run that started a Mac ends it** when it is cancelled.
