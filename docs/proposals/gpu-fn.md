# `gpu fn`: functions for the GPU

Shaders are written in `.hype` files as functions of a kind of their own, which hold to the rules of a GPU and not to those of the processor. Speed comes first. That is the user's choice, and takes the place of an earlier plan to compile ordinary Hype for the GPU. What its code has to hold is said by [`test_assert`](../DESIGN.md#tests-and-benches), which the tests alone make. The facts are measured [here](../research/2026-12-26-gpu-rules-measured.md) and [here](../research/2026-12-26-shaders-in-hype.md).

## Why

- **Each shader is written twice**, in GLSL and in Metal's language, and its structs three times with Hype's. Nothing holds the three to one layout, and a mistake is a wrong picture.
- **Hype's own rules are too dear there.** Its check of overflow takes up to 4.8 times as long in a loop of integers, that of bounds 18 to 27% in one that reads, and floats that are never fused 1.6 times. Its number types, its one kind of memory and its lack of a word for "the same for all threads" leave out what a fast shader is made of.
- **The syntax costs nothing.** C++ compiled for Vulkan is as fast as GLSL where it keeps to what a GPU has. So the text may be Hype's while the rules are not.

## What it looks like

```
@derive(Copy, GpuData)
struct BlurRoot { from: Read<f32>, to: Address<f32> }

/// The mean of `TAPS` numbers from each on, 65 at most. `from` has 64 more than are blurred.
@Compute(group: [64, 1, 1])
gpu fn blur<TAPS: u32>(root: BlurRoot, thread: Thread, held: Group<f32, 128>) {
    let at = thread.in_group[0]
    let start = thread.group[0] * 64
    held[at] = root.from[start + at]
    held[64 + at] = root.from[start + 64 + at]
    thread.wait()
    mut sum = 0.0_f32
    for tap in 0_u32..TAPS {
        sum += held[at + tap]
    }
    root.to[start + at] = sum / f32.from(TAPS)
}

let pipeline = ComputePipeline.new(&device, blur<33>)?
commands.dispatch(&pipeline, &BlurRoot(from: from.address().read_only(), to: to.address()), [groups, 1, 1])
```

```
struct Seen { normal: Vec3, uv: Vec2, @Flat material: u32 }
struct Quality { shadows: u32 }

@VertexStage
gpu fn stand(root: SceneRoot, vertex: Vertex) -> Corner<Seen> {
    let point = root.points[vertex.index]
    test_assert(point.material < root.material_count)
    Corner(
        place: root.clip * point.at.with_w(1.0),
        given: Seen(normal: root.turn * point.normal, uv: point.uv, material: point.material),
    )
}

@FragmentStage
gpu fn paint(root: SceneRoot, pixel: Pixel, seen: Seen, quality: Fixed<Quality>) -> Vec4 {
    let material = root.materials[seen.material]
    let base = Vec3<f16>.from_each(material.albedo.sample(root.smooth, seen.uv).xyz())
    let light = f16.from(seen.normal.normalized().dot(root.sun).max(0.0))
    Vec3.from_each(base * (light * shadow(root, pixel, quality.shadows))).with_w(1.0)
}

let options = DrawPipelineOptions(
    geometry: Geometry.Vertices(shader: stand, topology: Topology.Triangles),
    fragment: paint.fixed(Quality(shadows: 4)),
    …
)
```

## Decided

Two are the user's: `gpu fn` with rules of its own, and speed before convenience. The others are mine.

### The function

Who calls one, what it may hold and what stands beside it is [in the design](../DESIGN.md#functions-for-the-gpu).

- **It ends as any function does**, by its last expression, or [by a `return` or a `fail`](../DESIGN.md#errors) where it returns an `Option` or a `Result`. One that a pipeline starts returns no `Result`, as nobody is there to take the error.
- **One that a pipeline starts has a marker with its stage**, a struct of `hype.gpu` that the compiler finds as a `@lang` item: `@Compute(group: [8, 8, 1])`, `@VertexStage`, `@FragmentStage`, `@MeshStage(group:, corners:, triangles:)`, `@TaskStage(group:)`. So its numbers are computed and told of as those of any [marker of a program](../DESIGN.md#reflection), and `@Flat` and `@NoPerspective` are of the same kind. No `gpu fn` calls one of these.
  - Refused: markers of the compiler's own, in lower case, as [WGSL](https://www.w3.org/TR/WGSL/#entry-points) has them. Each would need its reading, its errors and its words in both compilers.
  - Cost: the size of a group names no value parameter of its function.
- **Its name is a value of its shader's type**, `ComputeShader<BlurRoot>`, and so is `blur<33>`, the name with its arguments, as of any function. So a dispatch with another root does not compile, nor does a pipeline whose fragment shader takes what its vertex shader does not give. Such a value holds data that the backend makes, so it is none that `comptime` code can look into.
- **Its first parameter is the root, by value, and each after it is told by its type**: `Thread`, `Subgroup`, `Group<T, N>`, `Fixed<C>`, `Vertex`, `Pixel`. One that is not used is left out. A field of the root is read where the code names it, straight from the push constants.

### Numbers

- **`+`, `-` and `*` of integers wrap in a `gpu fn`**, as in GLSL, Metal and WGSL.
- **Floats may be fused and put in another order, and nothing is promised of a NaN, an infinity or the sign of 0.** That is what Vulkan has where nothing is said and Metal's own default, `fast`, so the library no longer asks Metal for `safe`.
  - Cost: a sum's last bits differ from GPU to GPU, and between two shaders that hold the same line.
- **`@precise` on a `gpu fn` has each operation in its body done as written**, rounded once and not fused, by a [mark on each](https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_shader_float_controls2.html) that each Vulkan 1.4 takes, and by two pragmas on Metal. Two passes that have to give the same depth compute it so. A call in it is not reached: the function called says for itself.
  - Refused: a mark on a variable, as GLSL's `precise`, which works back through all that made the value.
- **`f16`, `i8` to `i64`, `u8` to `u64` and `f32` are there, and `f64` and `usize` are errors.** A shader that has an `f16` needs `GpuFeature.HalfFloats` of its device, as one that traces rays needs its own. Vulkan 1.4 leaves `shaderFloat16` open, and the [milestone of 2024](https://github.com/KhronosGroup/Vulkan-Docs/blob/main/appendices/roadmap/Roadmap-2024.adoc) asks for it. No width turns into another unasked, here as everywhere in Hype, so each conversion, which [can cost what `f16` gains](https://gpuopen.com/learn/first-steps-implementing-fp16/), is seen.
- **What has no result gives anything**: a division of integers by 0, a shift by the width or more, a float that does not fit the integer it is turned into. `sin`, `sqrt` and their like are as exact as the GPU has them.

### Vectors

- **A vector is a struct of the program, and those of `hype.linear` are the GPU's too**: `Vec3<f32>`, `Vec4<f16>`, `Vec2<u32>`, `Mat4`. So a value has one type on both sides, and none is turned into another to be computed with.
  - The GPUs of today compute number by number, and a driver pairs the `f16`s itself where its GPU takes two at once, so a vector in the shader should give no speed. Batch 1 measures that before anything counts on it. Where a driver's form asks for one, as a color that a fragment shader gives does, the writer takes a struct of two to four equal numbers for it.
  - Refused: a type of the GPU alone, `Lanes<T, N>`, into which each `Vec3` that is read turns. It needs operators, a constructor and fields of its own in both compilers, and a rule for where it turns.
- **An operator on a struct calls the GPU's trait of it**, `GpuAdd`, `GpuSub`, `GpuMul`, `GpuDiv` and `GpuNeg`, and those that assign, `@lang` items of `hype.gpu`, which has the impls for the types of `hype.linear`. Any package gives them to a type of its own. A number, and a parameter that a bound holds to one, keeps the GPU's own operator.
  - Refused: the traits in `core`, which every program reads, and the impls in `hype.linear`, which would then state `has_unsafe` for programs with no shader.
  - Refused: an `impl Add` that is of the GPU alone. Each question of whether a type has a trait would then have to say who asks.
- **Parts are taken by name or by a function**: `v.x`, `v.xy()`, `v.with_w(1.0)`, as on the processor. Refused for now: `v.zyx` in any order, which every language for shaders has. It is one more form of the language, and can be added for both sides once shaders are written that miss it.

### Memory

- **`Address<T>` is indexed in a `gpu fn`**, `root.to[at] = x`, and `root.points[at].uv` reads that field alone.
- **`Address`, `Read` and `Group` have `GpuIndex`**, by an `@instruction` each.
- **`Read<T>` is an address that is only read from, for as long as the shader runs**, and the program's word that nothing writes there meanwhile. It is made by `address.read_only()`. It made a loop 2.4 times as fast on one GPU, where the driver may then keep what it read, and is as fast as the other on the second.
  - Refused: a word that two addresses do not overlap, and one for a larger alignment, which gave nothing on either.
- **`Group<T, N>` is memory that the threads of a group share**, a parameter of the function that starts, handed on to those it calls. What it holds at first is anything.
- **`thread.wait()` waits for the whole group and shows each thread what the others wrote** to a `Group`, and `thread.wait_for_memory()` to an `Address` and a texture too. They are two functions, and no enum chooses: SPIR-V wants the choice as a constant, which the value of a parameter is not.
- **`GpuAtomic<T>` is a number that threads change at once**, of `u32` or `i32`, in a `Group` or behind an `Address`: `counts[at].add(1)`. Each operation is relaxed, which is all that [Metal](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf) has for one.
- **The writer puts a function that takes a `&` or a `&mut` into its caller.** So nothing is copied in and out, and a `&` to an atomic, to what an `Address` leads to or to what a group shares is that place.

### The same for all threads

- **The compiler works out for each value whether it is the same for the group, for the subgroup, or for no one.** What is the same for the whole dispatch is so for the group, and nothing asks for more. The root and what is read through a `Read` at such a place are, `thread.group` is for the group, `subgroup.first(x)` for the subgroup, and what is set under a branch that threads take differently is for no one. By [WGSL's rules](https://www.w3.org/TR/WGSL/#uniformity), over the function that starts and all it calls.
- **A texture's index is marked as differing where it is not the same for the subgroup, by the compiler.**
- **`uniform(x)` is `x`, and an error where the compiler cannot show that it is the same for the subgroup.** So a line that has to be cheap stays so, and one that stops being is told of.
- **A `wait` where not the whole group comes, and a texture read whose level is found from its neighbors where not all of them come, are errors**, as in WGSL. `sample_level` and `sample_slopes` need no neighbors.
- **An operation of a `Subgroup` may stand anywhere, and is of the threads that come to it**: `sum`, `min`, `max`, `any`, `all`, `count`, `first`, `sum_before`, `at`. Its size is the GPU's own and is asked by `subgroup.size`.
  - Refused: WGSL's error where some do not come, by which the loop that takes one texture after another cannot be written; a size asked for, which Metal does not have.

### Known early

- **What decides the shape of the code is a value parameter**, `blur<33>`: how many, which kind, a type with its trait, as `shade<M: Material>`.
- **What a player sets is `Fixed<C>`**, a struct of numbers and `bool`s that is given as the pipeline is made: `paint.fixed(Quality(shadows: 4))`. The driver compiles with it, by specialization constants and Metal's function constants. A pipeline takes no shader whose `Fixed` was not given, as its type says. Values known so made a loop 3.7 times as fast on one GPU and 2.0 on the other, against the same values in the root.

### Pictures

- **An index in the table says what it is of**: `Texture2d<T>`, `Texture2dArray<T>`, `TextureCube<T>`, `Texture3d<T>`, `DepthTexture2d`, and `Image2d<T>` for one that shaders write, each of 4 bytes. `texture.index()` gives a `TextureIndex` as now, and `.as_2d()` and its like turn it into one, with a panic where the texture has another shape.
- **A fragment shader that may leave its pixel returns an `Option`**, and `None` leaves it. So the signature tells of what [turns off the early test of depth](https://developer.nvidia.com/blog/advanced-api-performance-shaders/).
- **A field from corner to pixel is blended with the right perspective, `@Flat` or `@NoPerspective`**.

### Checks in tests

- **What `hype test` builds holds each shader in a form with checks, and nothing else holds that form.** It checks, with no word in the code: each index of an `Address`, a `Read`, a `Group`, an array and a vector, the index of a texture, a division by 0, a shift, a conversion that does not fit, and each `test_assert`.
- **An index of an `Address` is held to the buffer that it starts in.** The library knows where each `Buffer` and each `give` of a pass lies, and a test's shader looks its address up among them: the item has to lie in the same one as the address it is counted from. So a buffer that is gone and one that lies next to it in the same block are found too.
  - Cost: it is slow, and an address that points at the middle of a buffer is held to all of it.
- **A check that fails writes one record, and the program panics with its text, its line and its numbers when it next learns that the work is done**, in `Gpu.wait` or a later `Gpu.submit`. The first thread to swap the record's first word from 0 writes it.
- **The thread goes on**: a read that failed gives 0, a write is left out. A thread that ended would leave [its group waiting](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html#OpControlBarrier), which is not defined. The library looks into the record then too, though Vulkan does not promise what it holds.
  - Cost: a loop may then never end, and the driver ends the device.
- **The shaders of a vertex and a fragment write the record too**, for which a device has to have `vertexPipelineStoresAndAtomics` as tests run, and only then.
- **A game that only shows its bug as it is played has the driver's tools**, which `library/gpu/AGENTS.md` is to name: the layer's `gpuav_buffer_address_oob` and Metal's Shader Validation. They need no other build, and miss [what stays within a block of 64 MiB](../research/2026-12-26-gpu-rules-measured.md#finding-a-wrong-index-from-outside).

### The compiler

- **SPIR-V and Metal's text are written from the typed tree of a body, its `Hir`**, where loops, branches, vectors and names stand as they were written, and which is kept for each `gpu fn` until then. Its `Mir` is made for the borrow check alone.
  - Refused: from [`ir`](../../compiler/hype/ir/AGENTS.md), where vectors are taken apart, loops are jumps and every number is of 64 bits, so all of it would have to be found again. rust-gpu's branches show what is lost so.
- **Calls stay calls, and nothing is optimized**: each driver has its own compiler, which puts calls in place. What only Hype knows is said to it: what is not written, what differs in a subgroup, what is known early. An `&&` of what costs little and cannot go wrong is written as one operation and no branch.
- **`compiler/hype/shader`, a package after `sema` and beside `ir`**, has a writer for each form. `codegen` puts the bytes into the executable, of the target's own form alone, as data that has to do with no `comptime` value.
- **What is the same for all threads is found in `sema`**, as it makes errors that `hype check` and an editor show.
- **The [compiler's cache](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) keeps no shader at first**: one is written from its `Hir` in each build that names it, and lies in the executable as data, so a program that is built already is taken as any other. Whether they pay for an entry is measured with batch 6.
- **Metal gets text**, as now, for version 3.2, which the system compiles as the pipeline is made.
- **Both compilers implement `gpu fn`**, with the same cases and the same library, as [the language requires](../DESIGN.md#implementation).

### The check

Decided as batch 1 began:

- **The body of a generic `gpu fn` is checked once for what is wrong with it, and again for each instance that a shader names**, by the way that a function that [reflects](../DESIGN.md#reflection) has. So the writer meets no parameter, no trait and no associated type.
  - Refused: types put in as the writer reads. It would have to pick the impl of each call of a trait's method, which only the check does.
  - Cost: such a body is checked twice. Shaders are few and short.
- **The functions of numbers that only a GPU has are a trait of `hype.gpu`**, `impl<T: Float> GpuFloat for T`, as [rust-gpu](https://github.com/Rust-GPU/rust-gpu/blob/main/examples/shaders/sky-shader/src/lib.rs) has its `Float`, and the length of an array is one too. By [the rule for two methods of one name](../DESIGN.md#functions-for-the-gpu) they stand beside those of `core`. They come with the writer that reads them.
- **The writer says what the texts of an `@instruction` hold**, as the library of [Slang](https://docs.shader-slang.org/en/latest/external/slang/docs/user-guide/a1-04-interop.html) has it. The check reads only that both are there.
- **`@precise` marks a `gpu fn`, and no block of code**: each operation in its body is done as written. A block would take a word of its own in the grammar, and what it holds is a function as easily. It comes with the writer too.
- **What a `gpu fn` needs of the library is looked up where the first one is met**, and a program with no such items says so there, as it does of a `Heap` without `std`.

## The library

What `hype.gpu` declares beside what it has. By [`DESIGN.md`](../DESIGN.md#implementation), "The compiler treats no name in its own way", what can be written in Hype is: `length`, `normalized`, `cross`, `select` and the other functions of vectors, matrices and `Subgroup` are a `gpu fn` with a body there, of a trait where the type is `hype.linear`'s, or one marked `@instruction`, with a signature and no body, where the GPU has an instruction. The types whose values only a GPU has, or whose memory is its own, are `@lang` items, as no Hype says what they are; and so another package can stand in for `hype.gpu`.

```
export struct ComputeShader<R, F = ()> { … }            // gpu fn(R, …)
export struct VertexShader<R, V, F = ()> { … }          // gpu fn(R, …) -> Corner<V>
export struct FragmentShader<R, V, C, F = ()> { … }     // gpu fn(R, V, …) -> C or Option<C>
export struct MeshShader<R, P, V, F = ()> { … }         // gpu fn(R, P, Mesh<V>, …)
export struct TaskShader<R, P, F = ()> { … }            // gpu fn(R, &mut P, …) -> Vec3<u32>, how many groups of meshes it starts
impl<R, F> ComputeShader<R, F> { export fn fixed(self: Self, values: F) -> ComputeShader<R> }   // and the others alike

impl<R> ComputePipeline<R> {
    export fn new(device: &Device, shader: ComputeShader<R>) -> Result<ComputePipeline<R>, GpuError> from device
}

export struct Read<T> { … }                             // 8 bytes, from Address<T>.read_only()
export struct Group<T, N: usize> { … }
export struct GpuAtomic<T> { … }
export struct Fixed<C> { … }                            // its fields are those of C

export struct Thread { export at: Array<u32, 3>, export group: Array<u32, 3>, export in_group: Array<u32, 3>, export nth_in_group: u32 }
export struct Subgroup { export size: u32, export nth: u32 }
export struct Vertex { export index: u32, export instance: u32, export draw: u32 }
export struct Corner<V> { export place: Vec4, export given: V }
export struct Pixel { export place: Vec4, export is_front: bool }
export struct Mesh<V> { … }                             // set_counts, set_corner, set_triangle
export struct Flat { }
export struct NoPerspective { }

export gpu fn uniform<T>(value: T) -> T
```

`DrawPipelineOptions<R, P, V, C>` has a `Geometry<R, P, V>` and a `FragmentShader<R, V, C>`, and `DrawPipeline<R>` keeps the root alone. `P` is `()` where there is no task. `C` has a field of four numbers for each picture that is drawn to, or is one. `Shader.new`, `ShaderForms` and the groups stated beside them go.

## What is not known

- **How fast a discrete GPU and a Mac are by these rules.** Batch 3 measures the Mac.

## The plan

Each batch ends with its cases in `tests/`, and with those of `library/gpu/tests/numbers` held to the shaders by hand on three GPUs until these go. `spirv-val` checks each form in CI.

2. **What is the same for all threads**, [designed below](#what-is-the-same-for-all-threads).
3. **The same to Metal's text**, held to Metal's language by hand in the same way.
4. **The checks in tests**: the record, the lookup, the texts. Cases: each kind of check fails once, a neighbor in the same block, a buffer that is gone, two threads at once, a barrier after a failure.
5. **Vertices and fragments**, with `Geometry`, `DrawPipeline<R>` and the textures, and `examples/triangle` and `examples/cube` written anew.
6. **Meshes, tasks and rays.**
7. **The shaders by hand go**, with `compile_shaders.py`, which asks for `glslc`, and `ShaderForms`. A struct may then end in bytes of no field, written as 0: only GLSL puts what follows it elsewhere. `library/gpu/AGENTS.md` and `DESIGN.md` take what lasts of this, and this file is deleted.

## What is the same for all threads

The inside of batch 2. It leaves with the batch.

```
@uniform(flow: group)                       // on `wait`: each thread of the group comes, or none
@uniform(gives: subgroup)                   // on `first`, `sum`, `any` and the like
@uniform(takes: subgroup)                   // on `uniform`, which gives its argument back
@uniform(gives: group)
export gpu fn wait_to_read<T: Copy>(self: Self, from: &T) -> T { self.wait(); let held = *from; self.wait(); held }
```

```
enum Level { Group, Subgroup, Differs }
struct Spread { level: Level, at: Span, params: u64, own: Option<Span> }
struct GpuFacts { result: Spread, written: Vec<Spread>, flow: [u64 by level], takes: [u64 by level] }

check_part ─ tell_recursion ─ tell_spreads ─▶ facts_of(def) ─▶ facts_of(each callee)   // memo in Program
Shaders.of ─ runs_of (a body for its arguments) ─▶ facts_of(copy)                       // what only the arguments make wrong
```

- **One marker says what the compiler cannot see of an instruction**: what has to come (`flow`), what it takes (`takes`) and what it gives (`gives`), each for the `group` or the `subgroup`. With none, what it gives is the same where its arguments are. So no function is known by its name.
  - Refused: to read it from the instruction's text, which the C compiler does not know.
- **A function is read once, its parameters standing for themselves**, as in WGSL. What it asks of one is asked of each call, and what no argument could mend is told in the function itself.
- **A name that changes has one spread for its whole body**, that of all it is given, and of each condition between its declaration and the assignment. WGSL follows each assignment.
  - Cost: `x = subgroup.first(x)` leaves `x` as it was. A `let` has the new value.
- **A `Thread` and a `Subgroup` are known by their fields**, also in a struct that holds one, as each shader has both kinds in one value. Of any other struct the whole has one spread.
- **`thread.wait_to_read(&held[0])` is how a loop ends by what a group found.** A group's memory differs for all that the compiler knows, so no condition read from it may stand around a `wait`.
- **The error stands at the call, and its note at the first thing in the body that differs.**

## Decisions

Taken as the work went on, and there in the code.


- **The traits of the vectors name their number by an associated type**, `type Number`, as the parameter of a trait is not found from its one `impl`.
- **A shader named as a value is reached as a function whose address is taken**, so its instances are checked the usual way. The build writes the words of each that a body which runs names, between the check and the backend, and the executable has them once for all equal arguments.
- **A generic `gpu fn` takes no type argument that no GPU has or that names a place**, so its body, which is checked once, is right for each. What a type argument leads to by an associated type is known for its arguments alone, and is told of as the shader is written.
- **The type of the value is that of its root and of what is to be set**, `ComputeShader<BlurRoot, Quality>`, whatever is expected of it, so a wrong root is the usual error of two types.
- **What is set is 16 numbers at most**, as words within the value, so it holds no memory of the heap and a pipeline is given one value. Each is a `u32`, an `i32`, an `f32` or a `bool`, which both drivers take.
- **A dispatch starts a function of a module alone**, as the name of a type's function is no value.
- **A `comptime` value that comes to a shader is an error**, as its words are not there yet, and zeros in their place would be a quiet wrong answer.
- **The C compiler checks such a value and builds none**: a build that reaches one says so. What it builds is `hype`, which has none.
- **`Thread` holds its places as arrays**, as the compiler fills them and knows no type of `hype.linear`.
- **`ComputeShader.by_hand` takes what is written in GLSL**, until batch 7.
- **What a dispatch gives holds no number of 8 or 16 bits**, which is an error of the compiler: a device of Vulkan 1.4 need not read one there, and GLSL's shaders have the same limit. Behind an address each width may stand.
- **The address of a scene of rays is a type of its own**, `RaySceneAddress`, as what lies there has no form in Hype: an `Address<RayScene>` could be indexed.
