# Simplify the language and its tools

An audit of 2026-12-29 of every decision of [`DESIGN.md`](../DESIGN.md) and the `AGENTS.md` files, held to the code at `87c34493`: 354,000 lines in Hype. Counts are by search and near, not exact.
What was tried with the compiler says so. Each item names a pick, and none is decided. An item leaves this file when it lands or is refused.

## Large: each needs a decision of its own

1. **`std` is in the compiler, as `core` is.** A program outside of this repository lists `std` at the commit its compiler was built from, and allows its `unsafe` code. `DESIGN.md`, "Packages", refuses both for `core`: a version that
   can miss the compiler's, and a first build that needs a network. 24 items of `std` are `@lang`, 71 of its last 126 commits change the compiler too, and no reason for the difference is recorded. *Pick:* embed it by `core`'s rule, with
   no entry and no grant. Cost: 1.2 MB of text in each compiler, 224 KB packed; `std` is not pinned apart.
2. **A value of the heap is made with no `heap`**: `Vec.new()`, `String.from("…")`, and `Vec.new_in(&arena)` for another allocator. `heap` stands on 15,900 lines, and no library, compiler or example uses an `Arena`. It does not tell
   what allocates: `names.push(x)` and `b.clone()` say nothing, and `From.from` cannot allocate as it is given none. *Pick:* so. Refused: no allocators at all, as games want an arena for a frame. Cost: a signature hints at allocation no
   more; a second constructor for each container; nearly every file changes.
3. **An effect is named once less.** A signature declares it, the root's manifest grants it, and each call into another package names it again, 464 calls. "Side effects" says that a new version which starts to use `Net` stops the build at each call,
   and "Unsafe code" says that it compiles, which is why the manifest has the list: one of the two reasons is wrong. *Pick:* drop the names at the call, keep signature and manifest. Cost: who reads a call outside of an editor does not see its effects. The
   rule is a day old and was chosen knowingly, so this is the least sure of the four.
4. **The C compiler is frozen at the first release**, and each `hype` builds the next from there, as [Go does from 1.4](https://go.dev/doc/install/source). It is a quarter of all lines changed in the compilers. *Pick:* yes, but
   not before the syntax settles, so the rest of this file comes first. Until then it keeps its checks, 6% of its code. Joins the roadmap's item 9.

## The language says one thing in one way

5. **`Ok(x)` and `Some(x)` at a return are an error where `x` means the same**, as `Err(e)` there is, and so is `.move()` of a local. 1,950 returns wrap by hand, and others do not, at times in the same file. Tried: a bare value in a branch is wrapped, and `Ok(())` at the end
   is not needed. A bare `return` has to be allowed in such a function, as `return ()` is asked for today.
6. **An error is dropped by `catch _` alone**, as "Errors" says. Tried: `f().drop()` and `let _ = f()` lose one in silence. With it, `Map.insert` gives nothing and `replace` the old value: 237 of 382 calls drop it.
7. **A number takes its type from the rest of the function, as `Vec.new` does.** 929 lines are `mut n = 0_usize` or alike. One that nothing states stays an error, with no `i32` to fall back on.
8. **`&Vec<T>` is taken where `&[T]` is stated, and `&String` where `&Str` is**, as `&` of an array is already. 3,400 of 5,435 `.as_str()` and `.as_slice()` go. By a trait that any type may have, and never to find a method, which is what the refusal of `Deref` is about.
9. **The names that files import most need no `use`**: `Vec String Map Set Box Copy Eq Ord Hash Show Writer Iterator From Heap assert panic unreachable`, on the list that has `Option` and `Array`. 5,000 `use` lines go, 28%; `Copy` alone is imported by half of all files.
10. **`.Name` stands for a variant wherever the place states the enum**, as in patterns: `fail .NotFound`, `kind == .Comma`. At least 4,500 places. A line does not start with it.
11. **`let .Trait(at) = parent else { return None }`.** Tried: the error sends to a `match`, and 353 of those have one arm that only leaves. Not for `Some` and `Ok`, which `else` and `catch` serve.
12. **A receiver that is given away takes no `.move()`.** Tried: `p.end()` and `p.move().end()` both pass. And a must-close value is taken apart with `.move()`, as any other.
13. **`hype fmt` writes one form of a block that holds one expression.** Tried: it leaves `=> return None` and `=> { return None }`. *Pick:* bare after `=>`, braces after `else` and `catch`, as most of the code has it.

## Less in the language

14. **Integers have 8, 16, 32 or 64 bits.** Of the 120 other types, `u3` is used once in the compiler and `u7` in the tour, and none is stored smaller.
15. **Every operation of an effect takes `&Self`.** One of 19 effects does not, `Desktop`. That takes away the second kind of effect and most of its checks in both compilers. Cost: a window opened off the first thread is an error as it runs.
16. **`has_unsafe` is read off the code**, as effects are. Tried: a package that says `true` and has none has to be allowed.
17. **Options of packages go until a library needs one.** There is one, `counts_heap`, read once.
18. **Two commits of one package are an error that asks for a pin**, with no search through history.
19. **Reflection has one form of each thing**: a struct is a type of one variant, so 11 derived functions are written once and not twice; `x.field<name>()` alone, without `get`; `attr` and `default` give an `Option`, which `comptime if … is Some(a)` binds, and `has` goes.
20. **`<T, N: usize>` needs no `comptime`**, as all in `< >` is known then. `comptime _ = assert(…)` replaces some 30 names like `HELD`.
21. **`even_timing` is used by `crypto`, or goes.** Nothing but its tests calls it, so the protection it promises is not taken. Which of the two is a question of security.
22. **A `Turn<T>` of `std`, whose value must be given back**, replaces seven channels of one that serve as locks over a wait. Where one is not given back, a connection hangs with no error.

## What a program meets first

23. **An error for a missing name says which `use` brings it.** Tried: for `Vec` and for `.any()` it says only that there is none.
24. **One call for the common case**, each over what is there: `Fs.read_text`, `read_all` and `write_all`, `Child.output`, `Out.print_error`, and a `Map` method that gets or makes. 12 helpers for files and 4 loops over a child were written by hand.
25. **`hype add` and `update` write the grants and show them.** Tried: `examples/server` outside of the workspace has 15 errors, one for each grant. The check stays as strict.
26. **The library has one word for one thing**: `finish`, `bytes_max`, limits by value, one `WaitError`, one stream and one listener for TCP and Unix.

## Tests, CI and documents

The gate takes 212 s and 2,900 s of processor time. Items 27 to 29 should bring it to some 135 s, which is computed and not measured.

27. **A quarter of the changed copies here, all of them on Linux in CI, and new ones by night on every system.** They are 37% of the gate, and the same copies in each run.
28. **A small proof of the chain from the bootstrap here, the whole one in CI.** The whole one ends 186 s in. Tried: the first compiler is built in 8.6 s and builds `examples/tour` in 3.7 s, the same bytes as the kept compiler's.
29. **`--stdin` is held to the disk by the cases made for it**, not by every case of `interpret/`: 95 s of processor time.
30. **The two compilers give the same verdict and the same place of the first error, and neither crashes**, without the same words for each error. In three days 28 commits aligned words, 5,300 lines of C among them. The `.err` files hold `hype` to its words.
31. **CI**: MSVC's build of the C compiler optimized, as the others are; four jobs of `bootstrap-c` and not seven; `editors/check_grammars.py`, which takes 8 s and is green.
32. **Decisions of `std` whose reason is an older bootstrap are judged again**: `NtOpenFile`, `RtlGetLastNtStatus`, `Clock`, `Screens`, `Random`.
33. **Documents**: a rule of `DESIGN.md` stands first and its refusals below it; the functions of the library leave it; the decisions on CI go to `.github/AGENTS.md`, and those of `std`, 14,000 words, to its folders; no counts of the code in a decision.

## Wrong today, whatever is decided

- "Attributes" says that a marker does not change the code, and `@must_close`, `@layout` and others do.
- "Destructors" says that a file has none, and `window/src/linux/pipe.hype` has one that closes.
- `http/README.md` names `Packing.Gzip`, which is not there. `platform/AGENTS.md` says that no program uses its modules, and two examples do.
- `compiler/c/AGENTS.md` asks for CTest in one place and refuses it in another. `tests/harness/AGENTS.md` says that CI runs the same lanes, and on Linux it tests another build.
- `.hon` is "a value as it stands in Hype", and leaves the enum of a variant out, which Hype refuses.

## Looked at, and to stay

- **`.await()`**: no rule needs it, but it alone shows where a task may stop. `DESIGN.md` is to say so.
- **`.move()` by hand, checked numbers, no default type, effects beside values, threads apart from tasks, `Destroy` beside `@must_close`, `else` beside `catch`, `is`, named tuples, `from`, one lifetime for each struct**: each has its use in the code.
- **The own linker and debug files, the forms of a program, what is kept between runs, no lock file, one build mode, a process for each test, the harness in Rust.**
- **Not taken**: `&self`, `Circle(f32)`, `==` refused for variants, other patterns after `let`, a separate program for the hidden options. Each changes much for little.
