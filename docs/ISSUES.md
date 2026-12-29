# Open issues

- **On Windows the harness once could not take away the `build/` of a case that had just run.** In `suites::of_hype::run`, `fs::remove_dir_all` of `shared_ways` gave "Access is denied" (error 5) in a run of `cargo gate-self`, with the other 274 cases right.
  Three runs of that test alone after it, 825 cases, passed. Of a file that is only open, or about to go, Rust's standard library gets another error, so this one is most likely of a file that some program still had mapped: the case's executable, whose process had ended.
  For Windows gives it where a file has [a mapped view](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntddk/ns-ntddk-_file_disposition_information_ex), and Go's tests have met [the same](https://github.com/golang/go/issues/50051). Which program that was, the system or one that looks for viruses, is not known.

- **The window sometimes stays open after leaving full screen and requesting minimization.** On the Apple [CI runner](https://github.com/xorza/hype/actions/runs/52451917203),
  `play_screen` found the 640 by 480 Events window out of full screen and still unminimized after ten seconds.

- **The folder picker once returned the parent of the folder shown.** In `play_dialogs` on the [Apple CI runner](https://github.com/xorza/hype/actions/runs/52459522089),
  the panel showed the test folder `files` and `FilesChosen` reported its parent when the test accepted it.

- **The tree-sitter grammar gives the marks after a function type's result to a `dyn` in it.** Of `fn() -> &dyn Shape + Send` the compilers have `Send` be the function's, by `DESIGN.md`, and the rule `dyn` of `editors/tree-sitter-hype/grammar.js` takes it.
  `check_grammars.py` differs at `tests/cases/syntax/types.ast` by it. The parser in `src/` is written by the tree-sitter CLI.

## Decide

- **Are slots that are never of use at once to share their memory?** [`codegen`](../compiler/hype/codegen/AGENTS.md) refuses it for 1.1% of the code at the most. Built and measured, it gives more than that and costs a build, so neither side is clear. It is in the stash "Slots that share memory", with its tests and documents, on `5b036916`, and
  its full gate is green. On an x86-64 laptop a check of the compiler has 12% fewer misses of the first data cache and takes 1.2% fewer cycles, the executable is 0.8% smaller, and a build takes the same wall time by 1% more processor time and 2% more memory. On an Apple laptop a check takes the same, the executable is 0.2% smaller, and a build
  takes 0.7% more wall time by 1.2% more processor time.
  - To take it: smaller frames, so deep recursion takes less of the stack, and one step more to keep, some 750 lines, at the cost above. [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/StackColoring.cpp) and [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/stackalloc.go) both have such a step.
  - **My pick: to take it**, as a check is most of what a developer waits for, and every program that is built gains by it once and for all, where the cost is the compiler's.
  - To refuse it: the text in `codegen` stays, with these numbers.
- **Are functions that are the same machine code to be written once?** `codegen` refuses it, as a debugger then has two names for one place. It is not built. 1,753 of the 5,554 functions of the compiler are the same as another, 234 KB or 2.9% of its code, most of them `Vec.grow`, `sort.merge` and `Map.insert` of types of one shape.
  - To write each once: 2.9% less code, and a frame of `Vec.grow<A>` may be shown as `Vec.grow<B>`, with its variables as that one's. gold has it as [`--icf`](https://research.google/pubs/safe-icf-pointer-safe-and-unwinding-aware-identical-code-folding-in-gold/).
  - **My pick: to refuse it still**, as what a debugger shows is exact now, and the library can make such functions smaller by itself, as `Vec.grow` was.
- **Is the check to stay on one thread?** Parsing and the backend have threads, and the check of bodies, 3.0 of the 4.6 s that a build of the compiler takes, has [one, by your choice](../compiler/hype/ARCHITECTURE.md). The rest of a build got faster since, so the check is now 65% of it. All numbers are [measured or counted](research/2026-12-28-check-on-threads.md).
  - To stay so: nothing changes, and it gets faster by what is done on that one thread alone.
  - Moves and borrows alone on threads: they only read the program, so it takes no `unsafe`, and the check is at most 1.36 times as fast, some 0.8 s of a build. The walk over the instances is then to hand on the bodies that it checks as it meets them now, or it is 1.08 times.
  - All of the check: at most 5.7 times as fast on 8 threads, by `unsafe` and some 40 tables with two parts, where what is missed is wrong quietly, and 7.7% more instructions on one thread.
  - **My pick: moves and borrows alone**, the largest gain that is left which cannot give a wrong answer quietly.
