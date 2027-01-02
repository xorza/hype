# What the compiler knows of the library

Fewer `@lang` items and intrinsics, by rules that every package may use, and one list of those that stay.

## Why

[`DESIGN.md`](../DESIGN.md#implementation) has the compiler know a name only where no Hype can say it. Counted in the tables of `sema/src/program`:

| | Today | After |
|---|---:|---:|
| `@lang` items | 128 | 92 |
| of these in `hype.gpu` | 37 | 17 |
| `@intrinsic` that the compiler has code for | 76 | 70 |
| of these with a body in the library, which an executable runs | 0 | 8 |
| `@intrinsic` with a body that a backend may do better | 33 | 34 |
| markers in lower case | 20 | 21 |

**A count is not the aim.** `@lang(add)` and `wrapping_add` cost a row and never change. What costs is a name that carries a choice of the library, as the order of the fields of `Vertex`: a change of it is a change of two compilers, and `hype.gpu` has a version of its own.

Three causes lead to most of what can go:

- **A function that `core` calls and `std` has** is an intrinsic and a `@lang` item, with a table that joins them.
- **The backend still writes functions that C calls by hand**, from before an `extern fn` could have a body.
- **The GPU's functions are declared by any package, by `@instruction`, and its inputs, memory and operators are not.**

## The runtime

**An intrinsic may have its body in the library**, which an executable runs: `std`'s where the program has `std`, and else `core`'s. The interpreter goes on to answer by itself, as its heap and its locks are no system's.

```
// core/src/intrinsics.hype
@intrinsic
pub unsafe fn lock(word: *mut u64) {
    while unsafe { atomic_compare_swap(word, 0, 1) } != 0 { }
}

// std/src/intrinsics.hype
@intrinsic
pub unsafe fn lock(word: *mut u64) {
    unsafe { threads.lock(word) }
}
```

- It is so for `heap_alloc`, `heap_free`, `lock`, `unlock`, `copy_bytes`, `random_word`, `panic_text` and `start_thread`. Twelve `@lang` items go: eight `runtime_…` and four `core_…`.
- `runtime_alloc` is given a block of memory that the backend keeps for it. It takes a word of `start_data` in its place, as `HEAP` is one already.
- Refused: a marker by which any package fills in what another declares, as Rust tries with [externally implementable items](https://github.com/rust-lang/rust/issues/125418). `std` is the only one that would, and a program could no longer be read for who does what.

**What a system calls is an `extern fn` of `std`.** A handler of a signal [is one today](../../library/std/src/tasks/requests/linux.hype).

```
/// What `pthread_create` and `CreateThread` start.
extern fn thread_main(argument: *mut u8) -> usize {
    run_thread(argument)
    0
}
```

- `thread_entry`, `fault_entry` and `runtime_fault` go, and with them the code for each in both backends of both compilers.
- It reverses a line of [`codegen`](../../compiler/hype/codegen/AGENTS.md), by which these two "stay the backend's". On Windows the handler looks for the code of a full stack in Hype, and a thread returns where it now calls `ExitThread`.
- **To be shown first**: that the handler fits the stack that is left to it, 64 KiB, as the bootstrap's code is not optimized.

**`clone` is given what the new thread runs**, an `extern fn(*mut u8)` that `std` puts beside the argument at the top of the new stack. `clone_child`, `runtime_thread` and `runtime_child` go.

## Panics

**A function marked `@panics_at_caller` may ask where it was called**, as Rust's [`Location::caller`](https://doc.rust-lang.org/std/panic/struct.Location.html#method.caller). It is handed that place today and cannot name it.

```
/// Where the function it stands in was called, as a panic prints it. An error in one with no `@panics_at_caller`.
@intrinsic
export fn caller_place() -> &Str

@panics_at_caller @cold @prelude
export fn panic(message: Fmt) -> Never { panic_at(caller_place(), message) }

@panics_at_caller @cold @prelude
export fn unreachable() -> Never { check_failed_at(caller_place(), "reached unreachable code") }
```

- `panic`, `unreachable` and `out_of_memory` are no intrinsics any more, `panic_at` is no `@lang` item, and three kinds of panic leave both compilers. The four calls of `out_of_memory()` become `panic("memory allocation failed")`, the text they print today, at their own line as before.
- `panic_at` is marked `@panics_at_caller` itself, so the interpreter passes over it by the rule and not by its name.
- `not_implemented` gets a body, and stays an intrinsic for its warning alone.
- A package can write its own `expect(…)` that prints the line of its caller in a text of its own.
- **Cost, not measured**: a call passes two texts where one fixed piece of code is jumped to. The batch stays only if `hype` is no larger and no slower than a measurement moves by itself.
- **`assert` and `test_assert` stay.** They look into the comparison. A type that holds a comparison, as `Fmt` holds a text, would let any function do so, but each `assert` would make it where it holds too.

## The GPU

**A field says what a GPU gives it, by a marker**, as `@instruction` says what a function does:

```
@derive(Copy)
export struct Thread {
    @built_in(spirv: "GlobalInvocationId", metal: "thread_position_in_grid", of: [compute, mesh, task])
    export at: Array<u32, 3>,
    @built_in(spirv: "WorkgroupId", metal: "threadgroup_position_in_grid", of: [compute, mesh, task])
    @uniform(gives: group)
    export group: Array<u32, 3>,
    …
}

export struct Corner<V> {
    @built_in(spirv: "Position", metal: "position", of: [vertex, mesh])
    export place: Vec4,
    export given: V,
}
```

- `Thread`, `Subgroup`, `Vertex`, `Pixel` and `Corner` are plain structs. A parameter that is given is one whose every field has the marker, and what a shader of corners returns has one field with it, its place.
- `@uniform(gives: …)` stands on a field too. One with `@built_in` and no `@uniform` differs for each thread. So the check goes by no field's position.
- The writer has a table of the names with their numbers and what each asks of a device, beside [that of the instructions](../../compiler/hype/shader/src/spirv/op.hype). One that is not in it is an error at the field, told by `hype` alone, as for `@instruction`.
- A `Vec4` is no longer looked for by its name: the field is any struct of four `f32`.
- [Zig's library](https://github.com/ziglang/zig/blob/0.14.1/lib/std/gpu.zig) declares them so, by inline assembly.

**Memory is a struct of one `u64` whose `place` is `access`.** `Address` and `Read` are plain structs. What is read alone is told by the pointer it gives: `*T` says that nothing writes there while a shader runs, and `*mut T` that another thread may. Today `access` refuses any type but the library's three, though [`GpuIndex`](../DESIGN.md#functions-for-the-gpu) is there so that a package can add a kind of memory. `Group` and `RayQuery` stay, as no struct can be made to be either.

**An operator has one name for both sides.** `@lang(add)` is written on `Add`, and on `GpuAdd`, whose function is a `gpu fn`; a program has one of each. Nine `gpu_…` items go, and `%`, `&`, `|`, `^`, `<<`, `>>` and `!` on a type of the program need no compiler to come to the GPU. `GpuIndex` stays, as it gives a pointer and `Index` a reference.

**One type for what a pipeline is made of**, in place of five:

```
@lang(gpu_shader)
export struct Shader<Stage, Root, Takes = (), Gives = (), F = ()> {
    pub forms: &ShaderForms,
    pub fixed: Array<u32, 16>,
}
```

| | Today | After |
|---|---|---|
| a dispatch | `ComputeShader<BlurRoot>` | `Shader<Compute, BlurRoot>` |
| corners | `VertexShader<SceneRoot, Seen>` | `Shader<VertexStage, SceneRoot, (), Corner<Seen>>` |
| pixels | `FragmentShader<SceneRoot, Seen, Vec4>` | `Shader<FragmentStage, SceneRoot, Seen, Vec4>` |

`Gives` is the type that the function returns, without its `Option`; for a mesh it is the `V` of its `Mesh<V>`, and for a task what it hands on. Five copies of `fixed` in the library are one.

**What stays, and why**

- **The five stages**, as SPIR-V has a fixed list and each has rules of its own. Zig's are calling conventions of its compiler.
- **`Flat` and `NoPerspective`**, which the check reads: an integer has to be flat.
- **`Mesh`, `Fixed` and `ShaderForms`, and the three functions that a check in a test calls.**

## One place to look

**One file lists all that is known, and a test writes it**: `docs/known-to-the-compiler.md`, a line for each with its kind and its file. Both compilers print it from their own tables by `check --dump known`, so it misses nothing and both are held to the same. `HYPE_BLESS=1` writes it. A new one is then a line in the diff of that file, where a reviewer asks why.

```
lang       add            core/src/ops.hype   gpu/src/operators.hype
intrinsic  size_of        core/src/mem.hype
marker     inline
```

**A function that no program names and the compiler supplies is in `intrinsics.hype` of its package.** That [is the rule](../../library/AGENTS.md), and 36 break it: 29 in `simd`, `mul_wide` and `swap_bytes` in `number`, `set_even_timing` in `timing` and four in `tasks/run`. Those of `simd` go to `intrinsics/simd.hype`, for which `Simd.parts` becomes `pub`.

**The compiler's tables are in one folder**, `program/known/`: the items, the intrinsics, the markers and their shapes. They lie among the hundred other files of `program/` now.

- **Refused: every declaration in `intrinsics.hype` and `lang.hype`.** A type's methods stand in its module and nothing is exported twice, both by [the language](../DESIGN.md#modules). So `Option` and `wrapping_add` cannot move, and `size_of` would need a second function around it, as Rust has, with a second doc comment and one more call in what the bootstrap builds.
- **Refused: `markers.hype`.** A marker in lower case is a word of the language, and is declared nowhere, as `struct` is not. [The table](../DESIGN.md#attributes) says what each is.

**`DESIGN.md` is put right**: its list of what is known by name has nothing of `hype.gpu`, and says that a marker with a capital is not known. The rule becomes: one in lower case is a word of the language, and one with a capital is a struct that a package declares, also where the compiler finds it by `@lang`.

## Looked at, and left

- **Inline assembly** would take `syscall`, `clone`, `signal_return` and the atomics. It needs an assembler for two processors in both compilers, for some ten rows.
- **`as_bytes`, `from_parts`, `as_ptr` and the like** can be written by reading a `&[T]` as two words. That puts the layout of a reference into the library, where the compiler alone has it now.
- **One `atomic_load<T>`** in place of the two for a number and a pointer: each use would have to be checked for a `T` of 8 bytes.
- **The four functions that start and wait for threads.** Whether a program loads a library is known only once all it reaches is, so no condition in Hype can ask it.
- **`library_files`**, which `hype` alone calls, as it is how a compiler holds the library. [Time zones](time-zones.md) plans `library_assets` beside it; one function that gives every file as bytes does for both.
- **`Box`**, by [the design](../DESIGN.md#implementation) until a second such type is wanted.
- **The markers.** None of the 20 serves one library. `@must_read` stands on `Result` alone, and is what keeps the check from knowing `Result` by name there.

## The final form

```
/// Who says what an intrinsic does in an executable. Of each `IntrinsicShape`.
pub enum IntrinsicBody {
    /// The compiler, and the library's declaration has no body.
    Compiler,
    /// The body that `std` gives it, or else `core`'s. The interpreter answers a call itself.
    Library,
}

/// What an item of the library is found by. Only an operator's trait has one for each stage.
pub struct LangKey { item: LangItem, stage: Stage }

/// What `@built_in` says of a field.
pub struct BuiltInMark { spirv: Symbol, metal: Symbol, stages: StageSet }

/// What is left of it: no `Address`, `Read`, `Thread`, `Subgroup`, `Vertex`, `Pixel` and `Corner`.
export enum GpuTy { Group(of: TyId, count: u64), RayQuery, Fixed(of: TyId), Mesh(of: TyId) }
```

```
a call of heap_alloc ─ interpreter → its own heap
                     └ executable  → the body in std → heap.pools
                                   └ no std: the body in core → None

a @built_in field ─ sema: the stages and @uniform, in both compilers
                  └ shader: name → number and capability → an input of SPIR-V
```

`Intrinsic.runtime`, `Intrinsic.of_core`, `LangOperator.gpu_method`, the lists `OF_THREAD` to `OF_PIXEL` of the writer, and the items `ThreadEntry` and `FaultEntry` of `ir` and `codegen` go.

## For the user to decide

- **Is `Shader<Compute, Root>` worth the five names?** Programs that hand a shader on write the longer type. My pick is yes: the library loses five copies of one struct and a new stage needs no new type. Without batch 7 the count of `@lang` is 96.
- **Is the list a file in `docs/`, or only what the command prints?** My pick is the file, as only that shows a new item in a review.

## The plan

Each batch is done in both compilers and stands by itself. 1 comes first, so that each after it shows in the list what it took away.

1. **The list, the folder `program/known/`, and the 36 intrinsics moved.** Only the names of what moved change, so each case gives what it gave. The two mistakes of `DESIGN.md` are mended.
2. **Bodies of intrinsics.** −12 `@lang`. Cases: a program of `core` alone that locks and that drops a `Vec`; a body on an intrinsic that takes none; a package in the place of `std` that leaves one out. The benches of the heap are no slower.
3. **`extern fn` for a thread and a fault, and `clone`.** −3 `@lang`, −3 intrinsics. First the handler is tried with the bootstrap's code on each system. Cases: a full stack in the first thread, in one of `Threads`, and in a program that loads a library.
4. **`caller_place`.** −1 `@lang`, −3 intrinsics in all. Cases: each of the four functions in a chain of `@panics_at_caller`, through a `dyn`, as a value and at compile time; `caller_place` where there is no caller. Size and time of `hype` before and after.
5. **One name for an operator on both sides.** −9 `@lang`. Cases: two traits for one side; `%` and `<<` on a struct in a `gpu fn`.
6. **`@built_in`, and memory by `access`.** −7 `@lang`, +1 marker. The shaders of all cases are the same bytes as before. Cases: a struct of a package with one such field and one without, one in a stage that has it not, a name that nobody knows, and a kind of memory that a package declares.
7. **`Shader`.** −4 `@lang`. The examples and the library's tests are written anew.

The rules go to `DESIGN.md` and to the `AGENTS.md` of `core`, `std`, `gpu`, `sema`, `shader` and `codegen` as each batch lands, and this file is deleted with the last.
