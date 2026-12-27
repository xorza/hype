# `gpu fn`: functions for the GPU

Shaders are written in `.hype` files as functions of a kind of their own, which hold to the rules of a GPU and not to those of the processor. Speed comes first. That is the user's choice, and
takes the place of an earlier plan to compile ordinary Hype for the GPU. With it comes `test_assert`, a check that only the tests make, for the processor's code too. The facts are measured
[here](../research/2026-12-26-gpu-rules-measured.md) and [here](../research/2026-12-26-shaders-in-hype.md). Nothing is built yet. All but `test_assert` comes after the
[brackets](brackets-and-effects.md), by which `blur<33>` is a value.

## Why

- **Each shader is written twice**, in GLSL and in Metal's language, and its structs three times with Hype's. Nothing holds the three to one layout, and a mistake is a wrong picture.
- **Hype's own rules are too dear there.** Its check of overflow takes up to 4.8 times as long in a loop of integers, that of bounds 18 to 27% in one that reads, and floats that are never fused 1.6 times. Its number types,
  its one kind of memory and its lack of a word for "the same for all threads" leave out what a fast shader is made of.
- **The syntax costs nothing.** C++ compiled for Vulkan is as fast as GLSL where it keeps to what a GPU has. So the text may be Hype's while the rules are not.

## What it looks like

```
@derive(Copy, GpuData)
struct BlurRoot { from: Read<f32>, to: Address<f32> }

/// The mean of `TAPS` numbers from each on, 65 at most. `from` has 64 more than are blurred.
@compute(group: [64, 1, 1])
gpu fn blur<comptime TAPS: u32>(root: BlurRoot, thread: Thread, held: Group<f32, 128>) {
    let at = thread.in_group.x
    let start = thread.group.x * 64
    held[at] = root.from[start + at]
    held[64 + at] = root.from[start + 64 + at]
    thread.wait(Barrier.Group)
    mut sum = 0.0_f32
    for tap in 0..TAPS {
        sum += held[at + tap]
    }
    root.to[start + at] = sum / f32.from(TAPS)
}

let pipeline = ComputePipeline.new(&device, blur<33>)?
commands.dispatch(&pipeline, &BlurRoot(from: from.address().read_only(), to: to.address()), [groups, 1, 1])
```

```
struct Seen { normal: f32x3, uv: f32x2, @Flat material: u32 }
struct Quality { shadows: u32 }

@vertex
gpu fn stand(root: SceneRoot, vertex: Vertex) -> Corner<Seen> {
    let point = root.points[vertex.index]
    test_assert(point.material < root.material_count)
    Corner(
        place: root.clip * f32x4(point.at, 1.0),
        given: Seen(normal: root.turn * point.normal, uv: point.uv, material: point.material),
    )
}

@fragment
gpu fn paint(root: SceneRoot, pixel: Pixel, seen: Seen, quality: Fixed<Quality>) -> f32x4 {
    let material = root.materials[seen.material]
    let base = f16x3.from(material.albedo.sample(root.smooth, seen.uv).xyz)
    let light = f16.from(seen.normal.normalized().dot(root.sun).max(0.0))
    f32x4(f32x3.from(base * light * shadow(root, pixel, quality.shadows)), 1.0)
}

let options = DrawPipelineOptions(
    geometry: Geometry.Vertices(shader: stand, topology: Topology.Triangles),
    fragment: paint.fixed(Quality(shadows: 4)),
    …
)
```

## Decided

Three are the user's: `gpu fn` with rules of its own, speed before convenience, and `test_assert` for what a check in the final program would cost. The others are mine.

### `test_assert`

- **`test_assert(condition)` is `assert` where the tests are built, and nothing anywhere else**: the condition is not evaluated in `hype build`, `hype run` or `hype bench`. It is a function of `core.panic` beside `assert`, prints as it does, and follows
  [`test`](../DESIGN.md#code-under-a-condition), true in the whole of what `hype test` builds, `core` and every dependency among it. As Rust's [`debug_assert!`](https://doc.rust-lang.org/std/macro.debug_assert.html), which goes by the kind of build. Refused: a
  second kind of build with checks, which every package would be tried in twice; `comptime if test { assert(x) }`, which works today, at three lines for each. Cost: what no test runs is never checked.
- **Its condition is checked in every build and may change nothing**: one that moves a value, takes a `&mut`, assigns or uses an effect is an error. So a program does the same with it and without. Refused: Rust's rule, by which
  `debug_assert!(set.insert(x))` inserts in one build alone.
- **`assert` stays for what a caller may get wrong**, and `test_assert` is for what the code itself has to hold: an order that was just made, an index in a hot loop that the lines above bound. What `unsafe` code rests on is held by `assert`, as a
  `test_assert` there would leave the program that ships without it.

### The function

- **`gpu fn` stands where `async fn` does**, on a function, a method and a method of a trait, and `gpu` is a word of the language there alone, so the package `gpu` keeps its name. Refused: ordinary Hype by a marker, the earlier plan, by which either
  the rules are the processor's or one text means two things; [Slang](https://shader-slang.org) in files of its own, a large compiler in C++ beside this one, whose structs the checker does not see; a builder, whose shaders are made as the program runs, so
  an error in one is found then.
- **A `gpu fn` calls a `gpu fn`, and no other function calls one.** Structs, enums, traits, constants and `comptime` functions are for both. So no line of code has two meanings. Cost: a helper that both sides need is written twice.
- **One that a pipeline starts has a marker with its stage**: `@compute(group: [8, 8, 1])`, `@vertex`, `@fragment`, `@mesh(group:, corners:, triangles:)`, `@task(group:)`, as [WGSL](https://www.w3.org/TR/WGSL/#entry-points) and Metal have. The numbers are
  `comptime` and may name its `comptime` parameters. No `gpu fn` calls one of these. Cost: `DESIGN.md` says that a marker changes nothing of what it stands on, and has to name these five beside it.
- **Its name is a value of its shader's type**, `ComputeShader<BlurRoot>`, and so is `blur<33>`, the name with its arguments, as [of any function](brackets-and-effects.md). So a dispatch with another root does not compile, nor does a pipeline whose fragment shader takes what its vertex shader does not give. Such a value holds data that the backend
  makes, so it is none that `comptime` code can look into.
- **Its first parameter is the root, by value, and each after it is told by its type**: `Thread`, `Subgroup`, `Group<T, N>`, `Fixed<C>`, `Vertex`, `Pixel`. One that is not used is left out. A field of the root is read where the code names it, straight from
  the push constants. Refused: all of it copied first, as the earlier plan had it; what a stage has as names that are there everywhere, as GLSL's `gl_` ones, by which no signature says what a helper needs.
- **What a GPU cannot do is an error of the check**, at the line: a function that calls itself, a `dyn`, a closure, `async`, an effect, a `Str`, a value that has to be destroyed, `panic` and `assert`. The last two name `test_assert`.
- **A package with a `gpu fn` states `has_unsafe: true`**, as an index in one is checked by nothing in the program that ships, and what is written past a buffer's end may be anything of the process that the GPU reaches. So a dependency that has one is seen
  in `allow_unsafe`. Refused: `unsafe { }` around each index, nearly every line; no word at all, by which `DESIGN.md` promises what it does not keep.

### Numbers

- **`+`, `-` and `*` of integers wrap in a `gpu fn`**, as in GLSL, Metal and WGSL. It is the meaning of the operator there, in a test too, so a hash needs no other form.
- **Floats may be fused and put in another order, and nothing is promised of a NaN, an infinity or the sign of 0.** That is what Vulkan has where nothing is said and Metal's own default, `fast`, so the library no longer asks Metal for `safe`. Cost: a sum's
  last bits differ from GPU to GPU, and between two shaders that hold the same line.
- **`precise { }` around code has each operation in it done as written**, rounded once and not fused, by a [mark on each](https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_shader_float_controls2.html) that each Vulkan 1.4 takes, and by two pragmas on
  Metal. Two passes that have to give the same depth compute it so. A call in it is not reached: the function called says for itself. Refused: a mark on a variable, as GLSL's `precise`, which works back through all that
  made the value; a promise about NaN in it, which a device may not have.
- **`f16`, `i8` to `i64`, `u8` to `u64` and `f32` are there, and `f64` and `usize` are errors.** A device of Vulkan now has to have `shaderFloat16`, which 1.4 leaves open and both of the measured GPUs have. No width turns into another unasked, here as
  everywhere in Hype, so each conversion, which [can cost what `f16` gains](https://gpuopen.com/learn/first-steps-implementing-fp16/), is seen.
- **An index and a length are `u32`.** The measured GPUs did 64 bits as fast, so this is for the reader: a `u32` is what a thread's place and a loop have already.
- **What has no result gives anything**: a division of integers by 0, a shift by the width or more, a float that does not fit the integer it is turned into. `sin`, `sqrt` and their like are as exact as the GPU has them. A test
  [tells of the first three](#checks-in-tests).

### Vectors

- **A vector is one type of the GPU, `Lanes<T, N>` with `N` of 2, 3 or 4, by short names**: `f32x3`, `f16x4`, `u32x2`, `boolx3`. It has the operators part by part and with one number, the functions of numbers, `dot`, `cross`, `length`, `normalized`,
  `select`, and is made of what fills it, `f32x4(point, 1.0)`. `Matrix<T, COLUMNS, ROWS>` is the same for matrices. Refused: `core`'s [`Simd`](../DESIGN.md#several-numbers-at-once), which has no 3, panics where a sum does not fit, and promises the
  same numbers on every machine.
- **`v.xyz`, `v.zyx` and `v.xx` take parts in any order, by `x y z w` or `r g b a`**, and `v.xy = …` sets them where none is twice. They are of `Lanes` alone and need no field.
- **`Vec3`, `Mat4` and their like of `hype.linear` are read and written as these**, so a struct for both sides keeps them. The library says so by `impl GpuForm for Vec3<T> { type Form = Lanes<T, 3> }`, and a field, an item or a root of such a type is its
  form in a `gpu fn`. Refused: a second struct for the GPU; the compiler told of `hype.linear`, as it knows no library but `core` and what `@lang` marks.

### Memory

- **`Address<T>` is indexed in a `gpu fn`**, `root.to[at] = x`, and `root.points[at].uv` reads that field alone.
- **`Read<T>` is an address that is only read from, for as long as the shader runs**, and the program's word that nothing writes there meanwhile. It is made by `address.read_only()`. It made a loop 2.4 times as fast on one GPU, where the driver may then
  keep what it read, and is as fast as the other on the second. Refused: a word that two addresses do not overlap, and one for a larger alignment, which gave nothing on either.
- **`Group<T, N>` is memory that the threads of a group share**, a parameter of the function that starts, handed on to those it calls. What it holds at first is anything. Refused: a variable outside of all functions, as GLSL and Slang have, which is
  global state.
- **`thread.wait(Barrier.Group)` waits for the whole group and shows each thread what the others wrote** to a `Group`, `Barrier.All` to an `Address` and a texture too.
- **`GpuAtomic<T>` is a number that threads change at once**, of `u32` or `i32`, in a `Group` or behind an `Address`: `counts[at].add(1)`. Each operation is relaxed, which is all that
  [Metal](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf) has for one.
- **A `&` and a `&mut` are parameters and nothing else**: none is returned, bound by a `let` or held in a field. What is lent is a local, so no pointer has to say which memory it is of. It is copied in and out at the call, which nobody can
  tell, as a `&mut` has no other way to its value.

### The same for all threads

- **The compiler works out for each value whether it is the same for the whole dispatch or draw, for the group, for the subgroup, or for no one.** The root and what is read through a `Read` at such a place are, `thread.group` is for the group, `subgroup.first(x)` for the
  subgroup, and what is set under a branch that threads take differently is for no one. By [WGSL's rules](https://www.w3.org/TR/WGSL/#uniformity), over the function that starts and all it calls.
- **A texture's index is marked as differing where it is not the same for the subgroup, by the compiler.** Where the mark is left out by hand, the picture is wrong on some GPUs only. Where it is put everywhere, a GPU reads in a loop for nothing.
- **`uniform(x)` is `x`, and an error where the compiler cannot show that it is the same for the subgroup.** So a line that has to be cheap stays so, and one that stops being is told of. As ispc's `uniform`, asked for where it matters and nowhere else.
- **A `wait` where not the whole group comes, and a texture read whose level is found from its neighbors where not all of them come, are errors**, as in WGSL. `sample_level` and `sample_slopes` need no neighbors.
- **An operation of a `Subgroup` may stand anywhere, and is of the threads that come to it**: `sum`, `min`, `max`, `any`, `all`, `count`, `first`, `sum_before`, `at`. Refused: WGSL's error where some do not come, by which the loop that takes one texture
  after another cannot be written. Its size is the GPU's own and is asked by `subgroup.size`. Refused: a size asked for, which Metal does not have.

### Known early

- **What decides the shape of the code is a `comptime` parameter**, `blur<33>`: how many, which kind, a type with its trait, as `shade<M: Material>`. Each set of arguments is a shader of its own in the executable, and only those the program names.
- **What a player sets is `Fixed<C>`**, a struct of numbers and `bool`s that is given as the pipeline is made: `paint.fixed(Quality(shadows: 4))`. The driver compiles with it, by specialization constants and Metal's function constants. A pipeline takes no
  shader whose `Fixed` was not given, as its type says. Values known so made a loop 3.7 times as fast on one GPU and 2.0 on the other, against the same values in the root.

### Pictures

- **An index in the table says what it is of**: `Texture2d<T>`, `Texture2dArray<T>`, `TextureCube<T>`, `Texture3d<T>`, `DepthTexture2d`, and `Image2d<T>` for one that shaders write, each of 4 bytes. `texture.index()` gives a `TextureIndex` as now, and
  `.as_2d()` and its like turn it into one, with a panic where the texture has another shape. Refused: a number in the shader, by which a cube is read as a flat picture.
- **A fragment shader that may leave its pixel returns an `Option`**, and `None` leaves it. So the signature tells of what [turns off the early test of depth](https://developer.nvidia.com/blog/advanced-api-performance-shaders/).
- **A field from corner to pixel is blended with the right perspective, `@Flat` or `@NoPerspective`**. One of integers has to be `@Flat`.

### Checks in tests

- **What `hype test` builds holds each shader in a form with checks, and nothing else holds that form.** It checks, with no word in the code: each index of an `Address`, a `Read`, a `Group`, an array and a vector, the index of a texture, a division by 0, a
  shift, a conversion that does not fit, and each `test_assert`. So an ordinary program pays nothing, in time or in size.
- **An index of an `Address` is held to the buffer that it starts in.** The library knows where each `Buffer` and each `give` of a pass lies, and a test's shader looks its address up among them: the item has to lie in the same one as the address it is
  counted from. So a buffer that is gone and one that lies next to it in the same block are found too. Refused: a length beside each address, which every root would carry for the tests' sake. Cost: it is slow, and an address that points at the middle of a
  buffer is held to all of it.
- **A check that fails writes one record, and the program panics with its text, its line and its numbers when it next learns that the work is done**, in `Gpu.wait` or a later `Gpu.submit`. The first thread to swap the record's first word from 0 writes it. So
  `test_assert(a < b)` on the GPU prints both sides as on the processor.
- **The thread goes on**: a read that failed gives 0, a write is left out. A thread that ended would leave [its group waiting](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html#OpControlBarrier), which is not defined. Cost: a loop may then never end, and
  the driver ends the device. The library looks into the record then too, though Vulkan does not promise what it holds.
- **The shaders of a vertex and a fragment write the record too**, for which a device has to have `vertexPipelineStoresAndAtomics` as tests run, and only then.
- **A game that only shows its bug as it is played has the driver's tools**, which `library/gpu/AGENTS.md` is to name: the layer's `gpuav_buffer_address_oob` and Metal's Shader Validation. They need no other build, and miss
  [what stays within a block of 64 MiB](../research/2026-12-26-gpu-rules-measured.md#finding-a-wrong-index-from-outside). Refused for now: an option of `hype run` that puts the checks in, a second kind of build. A test that draws a frame with no window, as
  `library/gpu/tests/numbers` does, finds the same.

### The compiler

- **SPIR-V and Metal's text are written from the typed tree of a body, its `Hir`**, where loops, branches, vectors and names stand as they were written, and which is kept for each `gpu fn` until then. Its `Mir` is made for the borrow check alone. Refused: from
  [`ir`](../../compiler/hype/ir/AGENTS.md), where vectors are taken apart, loops are jumps and every number is of 64 bits, so all of it would have to be found again. rust-gpu's branches show what is lost so.
- **Calls stay calls, and nothing is optimized**: each driver has its own compiler, which puts calls in place. What only Hype knows is said to it: what is not written, what differs in a subgroup, what is known early. An `&&` of what costs little and
  cannot go wrong is written as one operation and no branch.
- **`compiler/hype/shader`, a package after `sema` and beside `ir`**, has a writer for each form. `codegen` puts the bytes into the executable, of the target's own form alone, as data that has to do with no `comptime` value.
- **What is the same for all threads is found in `sema`**, as it makes errors that `hype check` and an editor show.
- **The [compiler's cache](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) keeps no shader at first**: one is written from its `Hir` in each build that names it, and lies in the executable as data, so a program that is built already is taken as any other. Whether they pay for an entry is measured with batch 5.
- **Metal gets text**, as now, for version 3.2, which the system compiles as the pipeline is made. Refused: a `metallib`, whose bytes Apple does not document.
- **The [bootstrap](../../compiler/c/AGENTS.md) has `test_assert`, as `core` is to use it, and no `gpu fn`**, which the compiler has none of. `library/gpu` and what is built on it are not compared by both already.

## The library

What `hype.gpu` declares beside what it has. By [`DESIGN.md`](../DESIGN.md#implementation), "The compiler treats no name in its own way", what can be written in Hype is: `length`, `normalized`, `cross`, `select` and the other functions of `Lanes`, `Matrix` and `Subgroup` are a `gpu fn` with a body there, or one marked
`@intrinsic`, with a signature and no body, where the GPU has an instruction. The types whose values only a GPU has, or whose memory is its own, are `@lang` items, as no Hype says what they are; and so another package can stand in for `hype.gpu`. The parts of a vector, `v.xyz`, are the one form that no other type can have:
every language for shaders has it, and 340 methods in its place would be read by nobody.

```
export struct ComputeShader<R, F = ()> { … }            // gpu fn(R, …)
export struct VertexShader<R, V, F = ()> { … }          // gpu fn(R, …) -> Corner<V>
export struct FragmentShader<R, V, C, F = ()> { … }     // gpu fn(R, V, …) -> C or Option<C>
export struct MeshShader<R, P, V, F = ()> { … }         // gpu fn(R, P, Mesh<V>, …)
export struct TaskShader<R, P, F = ()> { … }            // gpu fn(R, &mut P, …) -> u32x3, how many groups of meshes it starts
impl<R, F> ComputeShader<R, F> { export fn fixed(self: Self, values: F) -> ComputeShader<R> }   // and the others alike

impl<R> ComputePipeline<R> {
    export fn new(device: &Device, shader: ComputeShader<R>) -> Result<ComputePipeline<R>, GpuError> from device
}

export struct Read<T> { … }                             // 8 bytes, from Address<T>.read_only()
export struct Group<T, comptime N: u32> { … }
export struct GpuAtomic<T> { … }
export struct Fixed<C> { … }                            // its fields are those of C
export struct Lanes<T, comptime N: u32> { … }
export struct Matrix<T, comptime COLUMNS: u32, comptime ROWS: u32> { … }
export trait GpuForm { type Form }

export struct Thread { export at: u32x3, export group: u32x3, export in_group: u32x3, export nth_in_group: u32 }
export struct Subgroup { export size: u32, export nth: u32 }
export struct Vertex { export index: u32, export instance: u32, export draw: u32 }
export struct Corner<V> { export place: f32x4, export given: V }
export struct Pixel { export place: f32x4, export is_front: bool }
export struct Mesh<V> { … }                             // set_counts, set_corner, set_triangle
export enum Barrier { Group, All }
export struct Flat { }
export struct NoPerspective { }

export gpu fn uniform<T>(value: T) -> T
```

`DrawPipelineOptions<R, P, V, C>` has a `Geometry<R, P, V>` and a `FragmentShader<R, V, C>`, and `DrawPipeline<R>` keeps the root alone. `P` is `()` where there is no task. `C` has a field of four numbers for each picture that is drawn to, or is one.
`Shader.new`, `ShaderForms` and the groups stated beside them go.

## What is not known

- **How fast a discrete GPU and a Mac are by these rules.** Nothing was measured there. Batch 3 measures the Mac.
- **Which computers have no `shaderFloat16`.** It is looked up in the [reports of devices](https://vulkan.gpuinfo.org) before batch 2. If common ones have none, an `f16` is computed as an `f32` there.
- **How the body of a generic `gpu fn` is given its arguments.** Today each instance has a `Mir` of its own and none has a `Hir`. Batch 1 picks between checking the body again for each instance, as for one that reflects, and types that are put in as the writer reads.

## The plan

Each batch ends with its cases in `tests/`, and with those of `library/gpu/tests/numbers` held to the shaders by hand on three GPUs until these go. `spirv-val` checks each form in CI.

0. **`test_assert`**, alone and first, as it is of use without the rest: `core`, both compilers, `DESIGN.md`, the completion and the hover. Cases: it panics in `hype test`, it is not evaluated in `hype run`, and each condition that changes something is an error.
1. **`gpu fn` as far as the check**: the grammar, the formatter, the editors' grammars and the language server; the rules of the function, numbers, vectors, memory and of what is the same for all threads, each error with a case in `tests/cases/check`; the shader types
   as values; `DESIGN.md`.
2. **Compute to SPIR-V**: the package `shader`, `ComputePipeline<R>`, `Address`, `Read`, `Group`, `GpuAtomic`, `Subgroup`, `Fixed`, `f16`. **It ends by the ten rows [measured](../research/2026-12-26-gpu-rules-measured.md#measured), written as `gpu fn`: none is
   more than 3% slower than its GLSL on either GPU**, in the median of runs taken in turn. If one is and stays so, the work stops there.
3. **The same to Metal's text**, held to Metal's language by hand in the same way.
4. **The checks in tests**: the record, the lookup, the texts. Cases: each kind of check fails once, a neighbor in the same block, a buffer that is gone, two threads at once, a barrier after a failure.
5. **Vertices and fragments**, with `Geometry`, `DrawPipeline<R>` and the textures, and `examples/triangle` and `examples/cube` written anew.
6. **Meshes, tasks and rays.**
7. **The shaders by hand go**, with `compile_shaders.py`, `ShaderForms` and `glslc` in CI. `library/gpu/AGENTS.md` and `DESIGN.md` take what lasts of this, and this file is deleted.
