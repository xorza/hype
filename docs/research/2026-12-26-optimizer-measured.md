# The optimizer against others: speed, size and time to compile

2026-12-26. For what [`ir`](../../compiler/hype/ir/AGENTS.md) and [`codegen`](../../compiler/hype/codegen/AGENTS.md) decide of it. On x86-64 Linux, on a high-end laptop processor with 16 threads. The compiler at `acb05b01` built itself and the programs; what is
called a copy is that compiler with some lines changed, which was held by no test but the results of the kernels.

## Ten kernels

The same loops written in Hype, C, Rust and Go, on one core, the least of 5 runs, taken by turns, for x86-64-v3 in each. clang 23.1 and Rust 1.101 by LLVM, Go 1.27. C with `-ffp-contract=off`, as Hype joins no product and sum. The sizes are
hidden from the compilers of C, Rust and Hype. In µs, and as a multiple of `clang -O2`:

| | `clang -O2` | Rust, overflow checked | Go | Hype | Hype, small changes | and loops by hand |
|---|---|---|---|---|---|---|
| `fib(35)` | 21,542 | 1.88 | 1.76 | 2.39 | 2.46 | 2.44 |
| A sieve to 5,000,000 | 13,860 | 1.16 | 1.01 | 1.39 | 1.18 | 1.24 |
| A product of two matrices of 300 by 300 | 3,392 | 1.27 | 4.45 | 9.97 | 9.35 | 6.63 |
| A heap sort of 500,000 `u32` | 24,214 | 2.08 | 2.12 | 2.51 | 2.51 | 2.49 |
| 5 bodies, 500,000 steps | 19,541 | 1.00 | 1.14 | 1.39 | 1.25 | 1.25 |
| Mandelbrot, 400 by 400 | 9,352 | 1.04 | 1.08 | 1.37 | 1.39 | 1.40 |
| A hash of words, 30,000,000 | 40,980 | 1.13 | 0.88 | 1.50 | 1.42 | 1.37 |
| A sum of 50,000,000 bytes | 2,860 | 4.62 | 4.48 | 6.90 | 7.06 | 4.39 |
| Fannkuch of 9 | 11,575 | 0.89 | 0.99 | 1.18 | 1.19 | 1.18 |
| A binary tree in a `Vec`, 200,000 keys | 19,795 | 1.00 | 1.35 | 1.58 | 1.54 | 1.49 |
| **Geometric mean** | | **1.39** | **1.60** | **2.23** | **2.16** | **1.98** |

- **The small changes** are those of the copy of [one panic for all](#what-small-changes-gave). **By hand** is the same copy given a source in which `i * n` and `k * n` stand before the innermost loop and a `Vec` is walked as a slice, which is what two steps for loops would make of it.
- **From one run of all to the next, most kernels move by up to 10%, the hash of words and Mandelbrot by up to 20%, and the mean by 3%.** Go joins products and sums, so its bodies end elsewhere than those of the others.
- **clang and Rust have vectors for the matrices**, and clang for the bytes. `clang -O1`, with none, takes 2.0 and 4.2 times as long as `-O2` for these two.
- **A size that the compiler sees changes the answer.** With `300` written in the call, ranges known through a product took the matrices from 27.0 ms to 18.5. With it hidden, from 28.6 to 29.0.

## What the inner loops do

Read from the machine code:

- **The product of two matrices, 27 instructions a turn** for a load, a product, a sum and a store. `k * n` is computed and checked in each turn, though neither changes in the loop. `i * n + j < n * n` is tested, and each sum for an
  overflow. The place that is read and then written is one register more, as `[start + place * 8]` is taken in one of the two alone.
- **A `Vec` was read from the stack in each turn**, its start and its length, as its memory is given back by a call that takes the address of its allocator, a field of no byte.
- **Each turn takes two jumps**, the test at the top and the way back, and where what follows the loop is written before its body both are taken.
- **An iterator tests each address for null**: `next()` gives an `Option[&T]`, whose hidden tag is a null address, and nothing says that a reference is none. So `for x in &list` of a `Vec` has the test, and a `for` over a slice, which counts, has none. For the sum of bytes that is 20.2 ms
  and 12.6.
- **A float constant goes through a general register**, by 10 bytes of `movabs` and 5 of `vmovq`, in each turn.
- **In `fib` `n - 1` is checked where `n >= 2` is known**, as nothing is known of numbers with a sign.

## What takes the bytes

By `objdump`, of all bytes of code:

| | `tour` | `server` | the compiler |
|---|---|---|---|
| Code, in bytes | 33,424 | 2,060,320 | 10,048,336 |
| Instructions of frame loads and stores | 18.1% | 25.7% | 24.6% |
| of these, bytes that an offset of 8 bits would save, were all near | 3.6% | 7.6% | 7.6% |
| Conditional jumps, 6 bytes each | 13.7% | 13.5% | 13.6% |
| What a check that fails does, 17 bytes each | 12.9% | 6.6% | 12.8% |
| Constants to a register | 12.9% | 11.3% | 12.9% |
| of these, zeros | 3.0% | 1.9% | 1.5% |

- **Jumps of 2 bytes where they reach would save 6.5%, 7.1% and 5.7%**, in the order of the table, computed over the code as it is, growing those that do not reach until none is left, with functions at multiples of 16 bytes.
- **The compiler has 75,564 places that panic for a check**, and 26,183 calls that give memory back, of 4,159 functions. Each of these computes `room * size`, checked, though `room` is of memory that was asked for by the same product.
- **Functions that are the same but for what they name take 2.5%** of the compiler, and 1.1% of `server`.
- **A jump to what follows it**, over a block of no code, takes 0.15%.

## What small changes gave

Copies of the compiler, each built by itself. Each line has what those above it have, but for the last two, which are each beside the fourth:

| | The compiler's code | `server`'s | `tour`'s | Places that panic in the compiler |
|---|---|---|---|---|
| Today | 10,048,336 | 2,060,320 | 33,424 | 75,559 |
| No check in `Vec`'s destructor, and no address of a value of no byte | 9,460,080 | 1,987,504 | 33,424 | 58,136 |
| Ranges known through a product, and one panic for those alike in one call that was put in place | 9,421,776 | 1,977,936 | 32,816 | 56,478 |
| One panic for those alike in a function, whatever the call | 8,843,664 | 1,937,984 | 31,504 | 22,224 |
| Also a loop's body right after its test | 8,800,992 | 1,931,168 | 31,408 | |
| Also no layers, and machine code in one round | 8,842,992 | 1,937,984 | 31,504 | |

What shorter code for each place that panics, and jumps of 2 bytes where they reach, make of the third and the fourth, computed over their code:

| | The compiler | `server` | `tour` |
|---|---|---|---|
| Alike in one call, 17 bytes each as today | 8,848,880 | 1,831,968 | 30,672 |
| 12 bytes, with the text's length before the text | 8,565,840 | 1,803,840 | 29,488 |
| 10 bytes, a call that finds the text by where it was called from | 8,452,304 | 1,792,592 | 29,024 |
| Alike in a function, 17 bytes | 8,268,144 | 1,791,824 | 29,328 |
| 12 bytes | 8,155,344 | 1,775,360 | 28,544 |
| 10 bytes | 8,110,144 | 1,768,848 | 28,256 |

- **The compiler checks itself as fast with the first change as with none**, 3.88 s, on one core, and builds itself in the same time.
- **The smallest slots first in a frame gave nothing**: 24% of the places in a frame were near before it, and 24% after.
- **A loop's body right after its test** made the sieve 8% faster and no other kernel faster than it is by chance: the means of three runs were 1.95, 2.02 and 2.01 without it and 1.91, 2.03 and 2.03 with it.

Kernels changed by hand, in ms, the least of 5:

| | As written | Changed |
|---|---|---|
| The matrices, `i * n` and `k * n` before the innermost loop | 28.7 | 22.0 |
| also each row as a slice | | 17.0 |
| also raw pointers and nothing checked | | 15.3 |
| The sum of bytes, a slice in place of a `Vec` | 20.2 | 12.6 |
| Mandelbrot, its constants held over the loop | 13.2 | 13.2 |
| `fib(35)`, both differences unchecked | 52.0 | 50.7 |

## Where the time goes

A build of the compiler, by copies that stop after each stage, in seconds, the best of 4, and of 2 on one core:

| | 16 threads | One core | Times faster |
|---|---|---|---|
| Check | 4.06 | 4.05 | |
| Each function built and simplified | 0.40 | 0.80 | 2.0 |
| Put into callers, and simplified again | 0.94 | 3.29 | 3.5 |
| Machine code | 0.81 | 1.76 | 2.2 |
| Linked and written | 0.31 | 0.37 | 1.2 |
| **The backend** | **2.46** | **6.22** | **2.5** |

- **For 1.17 of 2.5 s one thread or none runs**, by a look at the threads every 4 ms.
- **A layer of the call graph waits for its largest function**, and the late ones hold a few large ones. With no layers, each function made by whoever needs it first, the backend takes 2.1 s, and one thread or none runs for 0.8 of them. With machine code written in one round too it takes 1.9 s, and 0.7.
- **A build takes 6.53 s, 6.3 with no layers and 6.1 with one round too**, the means of 4, by turns. The most memory it holds goes from 1,390 MiB to 1,442 and 1,588. The bytes are the same in each of 4 builds, and of `server` with 1, 4 and 16 threads.
- **Machine code goes in rounds**, each of what the one before named first, and between two of them one thread joins what the others wrote: names, lines, variables and code.
- **Go builds its own compiler, 986,000 lines, in 19.4 s with nothing kept**, and this compiler its own in 6.6, whose packages with `core` and `std` have 186,000 lines. That is 51,000 and 28,000 lines a second, tests and comments counted in the second.

## The tests of many packages

On 2026-12-27, `hype test . --jobs 1` over this repository's workspace to its first result: a check, and 29 executables. The medians of 2 and 3 runs.

| | Four cores | CPU time | Peak | 32 logical processors | CPU time | Peak |
| --- | --- | --- | --- | --- | --- | --- |
| each builds what it reaches | 11.60 s | 25.7 s | 1,170 MiB | 10.71 s | 40.5 s | 1,268 MiB |
| what was built is kept for the next | 11.11 s | 23.7 s | 1,345 MiB | 10.62 s | 37.2 s | 1,466 MiB |

## What others do

- **[Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/licm.go) moves what a loop computes anew before it now**, for innermost loops, and only what has no effect, cannot fail and reads no memory. It has had
  the step since [April 2026](https://github.com/golang/go/commit/f9f351b13), so what the [notes on the backend](2026-12-23-optimizing-backend.md) say of Go was out of date. It [turns loops](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/looprotate.go) so that the test is at
  the end, and its [`prove`](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/prove.go) holds how two values compare, with the ranges of
  [what counts a loop](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/loopbce.go): 3,177 and 491 lines.
- **[Cranelift](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/egraph/elaborate.rs) does so as it places values**, and never out of a block that only leads out of the loop or to a trap.
- **[MIR](https://github.com/vnmakarov/mir), a small compiler for just-in-time use, has it among its few steps**, held back where registers are short.
- **Go shares a panic of a null pointer, a division or a shift** among those of [one line in one inlined call](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssagen/ssa.go), `funcLine`. Clang shares its checks' traps in a function, and [for a debugger asks for `-fno-sanitize-merge`](https://clang.llvm.org/docs/UndefinedBehaviorSanitizer.html).
- **Go's failed index is a call and no more**: [`panicBounds`](https://github.com/golang/go/blob/master/src/runtime/panic.go) finds what failed by the address it was called from, in a table.
- **Rust's advice for small programs** is to leave out the [place and the text](https://github.com/johnthagen/min-sized-rust) of a panic.
- **Rust's [`OnceLock::get_or_init`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html#method.get_or_init)** makes a value by whoever asks first, and the others wait for it.

## The steps as they landed

2026-12-27, on the same machine, each step with those above it. The compiler at `966ba19d` has more code than the one above, as the cache came in between. Bytes of code on x86-64, the kernels by `hype bench tests/kernels --against`, and the least of 5 runs in seconds.

| | The compiler | `server` | `tour` | `tests/kernels` | Checks itself, on one core | Builds itself |
|---|---|---|---|---|---|---|
| Before | 10,615,728 | | 42,688 | 52,384 | 2.92 | 3.92 |
| Memory given back unchecked | 9,861,600 | 2,020,768 | 42,592 | 51,776 | | |
| No address of a value of no byte | 9,862,112 | 2,020,704 | 42,576 | 50,672 | | |
| One address for a panic, and a zero by `xor` | 9,485,296 | 1,968,832 | 40,160 | 47,808 | 2.90 | 3.93 |
| Short branches | 8,876,368 | 1,818,448 | 37,408 | 44,736 | 2.88 | 3.87 to 3.92 |
| No layers | 8,878,448 | | 37,408 | 44,736 | 2.89 | 3.70 |
| `Holds` | 8,851,664 | 1,816,416 | 37,232 | 44,624 | 2.88 | 3.71 |
| Costly values before a loop | 8,863,504 | 1,816,416 | 37,232 | 44,640 | 2.88 | 3.68 |
| The stack pointer given back by a sum | 8,872,464 | 1,820,576 | 37,248 | 44,656 | 2.85 | 3.67 |

- **The first three made the sieve 14% faster**, and no other kernel by more than it moves by chance. **Short branches made Fannkuch 13% faster**, and the sieve 6% slower.
- **`Holds` made the sum of bytes 34% faster** and the sieve 9%. The matrices were 6% slower, by the same instructions at other addresses, so 6% of a kernel is what the place of its loop makes.
- **Values before a loop made the matrices 14% faster**, by `k * n` alone. All that has no effect in place of products, quotients and floats gave them the same, and made a bench of `serial` 10% slower and one of `compress` 4%. Loops turned, so that their first checks go before them, changed no kernel, and the
  checks that go without that saved 32 bytes of the compiler. In `server` the step changes no function.
- **On aarch64 the first three took the compiler to 7,323,088 bytes** from 7,552,912 with the first alone.
- **`add rsp, 8` in place of `lea rsp, [rbp-8]` where a function ends made `fib` 25% faster**, and no other kernel faster or slower. By hand, in C with the same instructions: 8.8 ms as it was, 7.5 with the sum, 6.5 with no frame record, 6.6 with the record made after the test of the
  least numbers, and 3.1 to 3.7 by clang, which puts the function into itself.

- **A rotation as one instruction**, 2026-12-28, by benches of the old and the new in turns: the hash of words 23% faster, 117 us to 90.0, SHA-256 30%, SHA-512 29, SHA-3 25, ChaCha20-Poly1305 25, and the making of a key of ML-KEM 8. X25519 and Ed25519 are as they were. The compiler has 2,528 bytes of code less, `server` 1,648,
  and the two others as many as before.

## What was counted and not built

2026-12-27, each on a copy with all of the steps above but the last, beside the same without it.

| | The compiler | `server` | `tour` | `tests/kernels` | The compiler on aarch64 |
|---|---|---|---|---|---|
| As it is | 8,863,504 | 1,816,416 | 37,232 | 44,640 | 7,352,400 |
| Slots that share memory, at the most | 8,763,104 | 1,792,992 | 36,064 | 44,080 | 7,233,536 |
| Which value is below which other | 8,818,400 | 1,815,984 | 37,184 | 44,464 | 7,308,768 |
| Ranges through a product, a quotient, a remainder and a shift | 8,828,320 | 1,810,528 | 36,736 | 44,112 | 7,324,528 |

- **Slots that share memory save 1.1% on x86-64 and 1.6% on aarch64 at the most.** The copy lays two slots over each other where the blocks that name their addresses, in the order of the form, are apart. It does not ask whether an address lives on in a pointer or a loop, so its
  programs are wrong and only their size was read. What is right saves less. How much less of the stack a program takes was not counted.
- **Which value is below which other took 1,987 of the compiler's 32,536 checks**, 615 of an index and 1,369 of a slice, and 540 of its 27,109 sums, differences and products that may panic. It was a list of what each test said, followed up to 8 deep. The compiler checks itself in the same time, 2.89 s to 2.88, and no kernel and no bench of
  `linear`, `serial`, `compress` and `crypto` was faster by more than the place of its code makes: `bigmod` 12%, the matrices 12% slower and the sieve 7%.
- **Ranges through a product took 1,137 of its 12,758 products that may panic**, and 6 checks. Nothing was faster by more than 4% but AES-GCM, 6%, and the check took 2.89 s to 2.90.
- **The heap sort waits for one jump that no processor guesses**, which of two children is larger. By hand, in C, the least of many runs in ms, `v[c + 1] > v[c]` as a jump and as a number that is added:

  | | 20,000 | 500,000 | 5,000,000 |
  |---|---|---|---|
  | A jump | 0.93 | 93 | 1,911 |
  | the same with each index checked | 0.97 | 98 | 1,641 |
  | A number | 0.36 | 66 | 2,945 |
  | the same with each index checked | 0.36 | 63 | 3,230 |

  In Hype `child += usize.from(a).wrapping_sub(usize.from(b)) >> 63` in place of the `if` takes the kernel of 20,000 from 1.08 ms to 0.53. So the checks cost little. The number is 2.6 times as fast where all is in the cache, and up to twice as slow where it is not, as the processor no longer reads ahead along the way it guessed. [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/branchelim.go) makes no such number of what
  an address is computed from, for that reason.
