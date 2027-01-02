# What the compiler knows of the library

Fewer `@lang` items and intrinsics, by rules that every package may use, and one list of those that stay.

## Why

[`DESIGN.md`](../DESIGN.md#implementation) has the compiler know a name only where no Hype can say it. Counted in the tables of `sema/src/program`:

| | Today | After |
|---|---:|---:|
| `@lang` items | 128 | 93 |
| of these in `hype.gpu` | 37 | 17 |
| `@intrinsic` that the compiler has code for | 76 | 70 |
| of these with a body in the library, which an executable runs | 0 | 8 |
| `@intrinsic` of `core` with a body that a backend may do better | 33 | 33 |
| markers in lower case | 20 | 21 |

**A count is not the aim.** `@lang(add)` and `wrapping_add` cost a row and never change. What costs is a name that carries a choice of the library, as the order of the fields of `Vertex`: a change of it is a change of two compilers, and `hype.gpu` has a version of its own.

Four causes lead to what can go:

1. **What `core` calls and `std` has is joined by the compiler**: an intrinsic, a `@lang` item for what it runs, and a table of the two.
2. **The backend writes functions that C calls by hand**, from before an `extern fn` could have a body.
3. **A function is handed its caller's place and cannot name it**, so what prints one is the compiler's.
4. **A package says by `@instruction` what a function is on a GPU, and has no such word for an input, for memory and for an operator.**

## The runtime

**An intrinsic may have its body in the library**, which an executable runs: `std`'s where the program has `std`, and else `core`'s. The interpreter answers by itself as today, as its heap and its locks are no system's.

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

| Intrinsic | Body in `core` | Body in `std` |
|---|---|---|
| `heap_alloc`, `heap_free`, `lock`, `unlock` | as a program with no `std` has it | the system's |
| `copy_bytes` | what `runtime_copy` is | |
| `random_word`, `panic_text` | none | the system's |
| `start_thread` | | the system's |

- Twelve `@lang` items go: eight `runtime_…` and four `core_…`. Where neither package has a body, the program is refused as today, and `panic_text` is the backend's own.
- **The heap's pools are found by the word `HEAP` of `start_data`**, which has held the same address in a test and a bench. The block that the backend keeps for `runtime_alloc`, and the argument that leads to it, go.

**What a system calls is an `extern fn` of `std`**, as the handler of a signal [is today](../../library/std/src/tasks/requests/linux.hype).

```
/// What `pthread_create` and `CreateThread` start.
extern fn thread_main(argument: *mut u8) -> usize {
    unsafe { run_thread(argument) }
    0
}
```

- `thread_entry`, `fault_entry` and `runtime_fault` go, and the code for each in both backends of both compilers. On Windows the handler looks for the code of a full stack in Hype, and a thread returns where it now calls `ExitThread`.
- What asked whether `fault_entry()` is 0 goes too: both compilers write the handler, [the bootstrap](../../compiler/c/src/codegen/x86.c) too. So does the error for `thread_entry` on Linux, as nothing is left to ask for there.

**`clone` runs the function that stands first on the new stack, given the word after it.** `std` writes both, an `extern fn(*mut u8)` and its argument, 16 bytes, so the stack is aligned as today. `clone_child`, `runtime_thread` and `runtime_child` go.

## Panics

**`caller_place()` gives the place of the call that the function it stands in was made by**, where that is marked `@panics_at_caller`, and else its own line, as Rust's [`Location::caller`](https://doc.rust-lang.org/std/panic/struct.Location.html#method.caller) does. So no use of it is an error.

```
/// Where the caller is, `src/main.hype:3:5`.
@intrinsic
export fn caller_place() -> &Str

@panics_at_caller @cold @prelude
export fn panic(message: Fmt) -> Never {
    let place = caller_place()
    show_buffered("${place}: panic: ${message}", |text| unsafe { panic_text(text) })
    panic_end()
}

@panics_at_caller @cold @prelude
export fn unreachable() -> Never { check_failed_at("reached unreachable code") }

@lang(assert_failed_at)
@panics_at_caller @cold
fn assert_failed_at(comparison: &Str, left: &dyn Show, right: &dyn Show) -> Never {
    panic("assertion `left ${comparison} right` failed\n  left:  ${left}\n  right: ${right}")
}
```

- **One way carries a place.** `assert_failed_at` and `check_failed_at` take none as an argument any more, and `comptime_failed`, which writes the error alone, is marked as they are. So the interpreter passes over each by its marker, and its list of four names, `PLACED`, goes.
- `check_failed_at` writes no `${}`, so a program that only calls `unreachable` has none of the code for a `Fmt`.
- The words `: panic: ` are the library's. Today the compiler puts them behind each place.
- `panic`, `unreachable` and `out_of_memory` are no intrinsics, `panic_at` is no item, and three kinds of panic leave both compilers. The four calls of `out_of_memory()` become `panic("memory allocation failed")`, the text that they print.
- **`not_implemented` is a `@lang` item**: a function of the library that the compiler finds, to warn of each call. The user's choice.
  - Refused: a marker by which any function warns of each call, one more for both compilers.
- **A `gpu fn` that calls a function which gives `Never` is told that it ends a program**, where the check names `panic`, `assert` and `not_implemented` today and says something else of `unreachable`.
- **`assert` and `test_assert` stay.** They look into the comparison. A type that holds one, as `Fmt` holds a text, would let any function do so, and each `assert` would make it where it holds too.
- Cost: a call of `unreachable` passes the length of its place beside it, one instruction more than a check has.

## The GPU

**A field says what a GPU gives it, by a marker**, as `@instruction` says what a function does:

```
@derive(Copy)
export struct Pixel {
    @built_in(spirv: "FragCoord", metal: "position", stages: [fragment])
    export place: Vec4,
    @built_in(spirv: "FrontFacing", metal: "front_facing", stages: [fragment])
    @uniform(gives: quad)
    export is_front: bool,
}

export struct Corner<V> {
    @built_in(spirv: "Position", metal: "position", stages: [vertex, mesh])
    export place: Vec4,
    export given: V,
}
```

- `Thread`, `Subgroup`, `Vertex`, `Pixel` and `Corner` are plain structs. A parameter that the GPU gives is a struct whose every field is marked. A corner is a struct whose every field is marked but one, and that one is what its pixels are given.
- **`@uniform(gives: …)` stands on such a field**, and one without it differs for each thread. So the check goes by no field's position.
- **The stages are in the marker, as both compilers check them.** The names are in a table of the writer with their numbers, types and what each asks of a device, beside [that of the instructions](../../compiler/hype/shader/src/spirv/op.hype). One that is not in it, or is of another type, is an error at the field, told by `hype` alone as for `@instruction`.
- The number of a draw is `metal: "draw"`, a word of the writer: Metal has no such input, and a buffer has it.
- A root is a struct with no such field. A `Vec4` is not looked for by its name: the type is any struct of four `f32`.

**Memory is a struct of one `u64` whose `place` is `access`.** `Address` and `Read` are plain structs. The pointer that the function gives tells them apart: behind a `*T` nothing writes while a shader runs, and behind a `*mut T` another thread may. Today `access` refuses any type but three of the library's, though [`GpuIndex`](../DESIGN.md#functions-for-the-gpu) lets a package declare a kind of memory. `Group` and `RayQuery` stay, as no struct can be made to be either.

**`@lang(add)` stands on `Add`, and on `GpuAdd`, whose function is a `gpu fn`.** A program has one of each. Nine `gpu_…` items go, and a further operator for the GPU is a trait of `hype.gpu` and no change of a compiler. `GpuIndex` stays, as it gives a pointer and `Index` a reference.

- **What asks which item a trait is gets the processor's alone.** Of `Add` it concludes that each number has it, which of `GpuAdd` is wrong. The GPU's are asked for by a function of their own.

**One type for what a pipeline is made of**, in place of five:

```
@lang(gpu_shader)
export struct Shader<Stage, Root, Takes = (), Gives = (), F = ()> {
    pub forms: &ShaderForms,
    pub fixed: Array<u32, 16>,
}
```

| Stage | Today | After | `Takes` | `Gives` |
|---|---|---|---|---|
| `Compute` | `ComputeShader<R, F>` | `Shader<Compute, R, (), (), F>` | | |
| `VertexStage` | `VertexShader<R, V, F>` | `Shader<VertexStage, R, (), V, F>` | | what a pixel is given |
| `FragmentStage` | `FragmentShader<R, V, C, F>` | `Shader<FragmentStage, R, V, C, F>` | what corners give | the colors, with no `Option` |
| `MeshStage` | `MeshShader<R, P, V, F>` | `Shader<MeshStage, R, P, V, F>` | what its task gives | what a pixel is given |
| `TaskStage` | `TaskShader<R, P, F>` | `Shader<TaskStage, R, (), P, F>` | | what its meshes are given |

The struct `Shader` that `hype.gpu` hands its drivers is `DriverShader` then.

**What stays, and why**

- **The five stages**, as SPIR-V has a fixed list and each has rules of its own. Zig's are calling conventions of its compiler.
- **`Flat` and `NoPerspective`**, which the check reads: an integer has to be flat.
- **`Mesh`, `Fixed` and `ShaderForms`, and the three functions that a check in a test calls.**

## One place to look

**`docs/known.md` lists each `@lang` and `@intrinsic` of the library with its file, and a test of the harness writes it** from the library's text, with `HYPE_BLESS=1`. Each item is declared there, so the text has them all, and no compiler learns to print them. A new one is a line in the diff, where a reviewer asks why.

```
lang       add             core/src/ops.hype
lang       add             gpu/src/operators.hype
intrinsic  size_of         core/src/mem.hype
intrinsic  lock            core/src/intrinsics.hype   has a body
```

- The markers are in [the table of the design](../DESIGN.md#attributes), and any other in lower case is an error.
- Cost: a row that a compiler has and the library does not declare is in no list.

**`intrinsics.hype` of a package has what no program names and only the compiler or a system can do.** Four break [the rule](../../library/AGENTS.md), those of `std`'s `tasks/run.hype`, and move. An intrinsic of `core` that a backend may do better is [an ordinary function](../../library/core/AGENTS.md) and stands beside what uses it, as the 29 of `simd.hype`.

**The compiler's tables are in one folder**, `program/known/`. They lie among the hundred other files of `program/` now.

## The final form

Names are those of the compiler in Hype; the C compiler has the same in `sema/program/` and `sema/resolve/`.

```
/// Who says what an intrinsic does in an executable. Of each `IntrinsicShape`.
pub enum IntrinsicBody {
    /// The compiler. A body is an error.
    Compiler,
    /// The library, where a package of it has a body.
    Library,
}

/// The function with a body that each package has for an intrinsic.
@derive(Copy)
pub struct LibraryBodies { core: Option<DefId>, std: Option<DefId> }

/// Gains `bodies: Map<Intrinsic, LibraryBodies>`.
pub struct Intrinsics { … }

impl Runtime {
    /// `std`'s where the program has `std` and a body there was reached, and else `core`'s.
    export fn function(self: Self, intrinsic: Intrinsic) -> Option<InstanceId>
}

impl LangItems {
    /// The trait of an operator whose function is a `gpu fn`.
    pub fn gpu_operator(self: &Self, item: LangItem) -> Option<DefId>
}

/// What `@built_in` says of a field. `@uniform` beside it says the level, `Differs` with none.
pub struct BuiltIn { spirv: &Str, metal: &Str, stages: StageSet, level: Level }

/// What the `@built_in` of a field says, where it has one.
export fn built_in_of(program: &Program, ty: TyId, field: usize) -> Option<BuiltIn>

/// What the pixels of a corner `ty` are given: the type of its one field with no `@built_in`.
export fn given_by_corner(program: &Program, ty: TyId) -> Option<TyId>

export enum GpuTy { Group(of: TyId, count: u64), RayQuery, Fixed(of: TyId), Mesh(of: TyId) }

/// In the writer: what a name of SPIR-V is. `capability` is 0 where each device has it.
struct BuiltInRow { name: &Str, code: u32, of: BuiltInTy, capability: u32 }
```

```
a call of heap_alloc ─ interpreter → its own heap
                     └ executable  → Runtime.function → std's body → heap.pools, by start_data[HEAP]
                                                      └ core's body → None

panic("…") at a line ─ the line's place is passed, as to any @panics_at_caller
                     └ panic → caller_place → panic_text, panic_end

a @built_in field ─ sema: the stages and the level, in both compilers
                  └ writer: name → BuiltInRow → an input or an output of SPIR-V → its text for Metal
```

What goes with them: `Intrinsic.runtime` and `of_core`, `Name.HeapState`, `ThreadEntry` and `FaultEntry` of `ir` and `codegen`, `LangOperator.gpu_method`, `PLACED`, `LangTy.Place`, and `OF_THREAD`, `OF_SUBGROUP`, `OF_VERTEX` and `OF_PIXEL` of the writer.

## Decisions

- **Only `core` and `std` have a body for an intrinsic, and `std`'s goes first.** They are the two that the compiler holds the text of.
  - Refused: a marker by which any package fills in what another declares, as Rust tries with [externally implementable items](https://github.com/rust-lang/rust/issues/125418). `std` is the only one that would, and the text would no longer say who does what.
- **What a GPU gives is said by a marker on a field, `@built_in`**, as [WGSL](https://www.w3.org/TR/WGSL/#attribute-builtin) has `@builtin` on the member of a structure. [Zig's library](https://github.com/ziglang/zig/blob/0.14.1/lib/std/gpu.zig) names them in its own code too, by inline assembly. The user's choice.
  - Refused: a `gpu fn` with an `@instruction` for each, as OpenCL's [`get_global_id`](https://registry.khronos.org/OpenCL/sdk/3.0/docs/man/html/get_global_id.html), which needs no marker. A signature would not say what a shader reads, the stage would be checked through every call, and a corner, which is given back, would stay an item.
- **What a pipeline is made of is one type, `Shader<Stage, …>`.** The five had the same fields and the same `fixed`, and programs seldom write the type. The user's choice.
  - Refused: a type for each stage, whose name says it and which has only the parameters that its stage uses.
  - Cost: `()` stands for what a stage has not, as in `Shader<VertexStage, R, (), V>`.
- **`caller_place` is exported, so a package's own `expect(…)` or line of a log names its caller**, as Rust's stable [`Location::caller`](https://doc.rust-lang.org/std/panic/struct.Location.html#method.caller) and C++'s [`source_location::current`](https://en.cppreference.com/w/cpp/utility/source_location/current) allow. The user's choice.
  - Refused: for `core` alone, by which a package prints its caller's place by a `panic` and no other way.
  - Cost: a text and not a path, a line and a column apart, until a program needs these.
- **The list of what is known is a file that a test writes**, so a new item is seen in a review. The user's choice.
  - Refused: a command that searches the library, which shows an item only to who runs it; a test of their number, which passes where one takes the place of another.
- **What only the system calls is ordinary code**, which reverses a line of [`codegen`](../../compiler/hype/codegen/AGENTS.md): a thread's start and the handler of a fault "stay the backend's", by which a third compiler, since deleted, had less to learn.
- **Not every declaration moves to `intrinsics.hype` and `lang.hype`.** A type's methods stand in its module and nothing is exported twice, both by [the language](../DESIGN.md#modules). So `Option` and `wrapping_add` cannot move, and `size_of` would need a second function around it.
  - Refused: the 29 of `simd.hype` moved, by which the fields of `Simd` would be open to all of `core`.
  - Refused: `markers.hype`. A marker in lower case is a word of the language and declared nowhere, as `struct` is not.
- **`DESIGN.md` names what `hype.gpu` has among what the compiler knows**, and says that a marker with a capital is a struct that a package declares, also where the compiler finds it by `@lang`. Both are wrong there today.

**Looked at, and left**

- **Inline assembly** would take `syscall`, `clone`, `signal_return` and the atomics. It needs an assembler for two processors in both compilers, for some ten rows.
- **`as_bytes`, `from_parts`, `as_ptr` and the like** can be written by reading a `&[T]` as two words, which puts the layout of a reference into the library.
- **One `atomic_load<T>`** in place of the two for a number and a pointer: each use would have to be checked for a `T` of 8 bytes.
- **The four functions that start and wait for threads.** Whether a program loads a library is known only once all it reaches is, so no condition in Hype can ask it.
- **`library_files`**, which `hype` alone calls, as it is how a compiler holds the library. [Time zones](time-zones.md) plans `library_assets` beside it; one function that gives every file as bytes does for both.
- **`Box`**, by [the design](../DESIGN.md#implementation) until a second such type is wanted.
- **The 20 markers.** None serves one library.

## The plan

Each batch is done in both compilers, and a case that changes its text is read in the diff.

1. **The list and its test, and `DESIGN.md` put right.** The test has a library of its own with an item, a bodied intrinsic, a doc comment that names `@lang(x)`, and a marker on the line of another.
2. **Moves alone**: the tables to `program/known/`, and `tasks/run.hype` into `intrinsics.hype`.
3. **Bodies of intrinsics, and the pools by `HEAP`.** −12 `@lang`. Cases: a program of `core` alone that locks, drops a `Vec` and copies 200 bytes; a body on an intrinsic that takes none; two bodies in one package. Benches of the heap and of a copy, before and after.
4. **`extern fn` for a thread and a fault, and `clone`.** −3 `@lang`, −3 intrinsics. Cases: a full stack in the first thread, in one of `Threads` and in a program that loads a library, by both compilers; a child that cannot be started; on Windows a fault that is no full stack.
5. **`caller_place`, and the functions that panic.** `panic_at` goes and `not_implemented` comes. −3 intrinsics in all. Cases: `caller_place` in a function with no marker, through two that have it, in a `dyn`, as a value and at compile time; a `gpu fn` that calls `unreachable`. The size of `hype`, and its time for a check of itself, before and after.
6. **`@lang(add)` on both sides.** −9 `@lang`. Cases: two traits for one side; a number, which has no `GpuAdd`; an operator that no trait is there for.
7. **`@built_in`, and memory by `access`.** −7 `@lang`, +1 marker. The library's shaders are the same bytes as before. Cases: a struct of a package with one field of two marked; one in a stage that it does not name; `@uniform` on a field that is not marked, and with `takes`; a name that nobody knows; a name of another type; a root with such a field; a kind of memory that a package declares, read through a `*T` and changed through a `*mut T`. Some 50 cases declare the items that go, and lose their `@lang`.
8. **`Shader` is renamed `DriverShader`**, alone.
9. **`Shader<Stage, …>`.** −4 `@lang`. `fixed` is one function. Cases: a shader of each stage with and without a `Fixed`; a pipeline of two that do not fit. Two tests of the harness declare a `ComputeShader` of their own.

The rules go to `DESIGN.md` and to the `AGENTS.md` of `library`, `core`, `std`, `gpu`, `sema`, `ir`, `shader` and `codegen` as each batch lands, and this file is deleted with the last.
