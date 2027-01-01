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

- **A texture's index is marked as differing where it is not the same for the subgroup, by the compiler**, which works that out for each value.
- **A texture read whose level is found from its neighbors, where not all of them come, is an error**, as in WGSL. `sample_level` and `sample_slopes` need no neighbors.

### Known early

- **What decides the shape of the code is a value parameter**, `blur<33>`: how many, which kind, a type with its trait, as `shade<M: Material>`.
- **What a player sets is `Fixed<C>`**, a struct of numbers and `bool`s that is given as the pipeline is made: `paint.fixed(Quality(shadows: 4))`. The driver compiles with it, by specialization constants and Metal's function constants. A pipeline takes no shader whose `Fixed` was not given, as its type says. Values known so made a loop 3.7 times as fast on one GPU and 2.0 on the other, against the same values in the root.

### Pictures

- **An index in the table says what it is of**: `Texture2d<T>`, `Texture2dArray<T>`, `TextureCube<T>`, `Texture3d<T>`, `DepthTexture2d`, and `Image2d<T>` for one that shaders write, each of 4 bytes. `texture.index()` gives a `TextureIndex` as now, and `.as_2d()` and its like turn it into one, with a panic where the texture has another shape.
- **A fragment shader that may leave its pixel returns an `Option`**, and `None` leaves it. So the signature tells of what [turns off the early test of depth](https://developer.nvidia.com/blog/advanced-api-performance-shaders/).
- **A field from corner to pixel is blended with the right perspective, `@Flat` or `@NoPerspective`**.

### Checks in tests

What a compute shader checks [is there](../../library/gpu/AGENTS.md#checks). Of the others:

- **The shaders of a vertex and a fragment write the record too**, for which a device has to have `vertexPipelineStoresAndAtomics` as tests run, and only then.
- **The index of a texture is checked** against the places of the table that hold one.

### The compiler

- **SPIR-V is written from the typed tree of a body, its `Hir`**, where loops and branches stand as they were written, and which is kept for each `gpu fn` until then. Its `Mir` is made for the borrow check alone. Metal's text is written [from the SPIR-V](../../compiler/hype/shader/AGENTS.md).
  - Refused: from [`ir`](../../compiler/hype/ir/AGENTS.md), where vectors are taken apart, loops are jumps and every number is of 64 bits, so all of it would have to be found again. rust-gpu's branches show what is lost so.
- **Calls stay calls, and nothing is optimized**: each driver has its own compiler, which puts calls in place. What only Hype knows is said to it: what is not written, what differs in a subgroup, what is known early. An `&&` of what costs little and cannot go wrong is written as one operation and no branch.
- **`compiler/hype/shader`, a package after `sema` and beside `ir`**, writes both forms. `codegen` puts the bytes into the executable, of the target's own form alone, as data that has to do with no `comptime` value.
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
```

`DrawPipelineOptions<R, P, V, C>` has a `Geometry<R, P, V>` and a `FragmentShader<R, V, C>`, and `DrawPipeline<R>` keeps the root alone. `P` is `()` where there is no task. `C` has a field of four numbers for each picture that is drawn to, or is one. `Shader.new`, `ShaderForms` and the groups stated beside them go.

## What is not known

- **How fast a discrete GPU and a Mac are by these rules.** The machine that the work is done on has neither. On a Mac `hype bench library/gpu` tells.

## The plan

Each batch ends with its cases in `tests/`, and with those of `library/gpu/tests/numbers` held to the shaders by hand on three GPUs until these go. `spirv-val` checks each form in CI.

5. **Vertices and fragments**, with `Geometry`, `DrawPipeline<R>` and the textures, and `examples/triangle` and `examples/cube` written anew. [Its inside](#the-inside-of-batch-5) is below.
6. **Meshes, tasks and rays.**
7. **The shaders by hand go**, with `compile_shaders.py`, which asks for `glslc`, and `ShaderForms`. A struct may then end in bytes of no field, written as 0: only GLSL puts what follows it elsewhere. `library/gpu/AGENTS.md` and `DESIGN.md` take what lasts of this, and this file is deleted.

## The inside of batch 5

Three commits, each with its cases: the stages and what goes between them, then the textures, then what tests check of both and the examples.

### Stages

```
// sema/program/gpu: what a marker of hype.gpu says of a function, in place of `ComputeMark`
enum Stage { Compute(group: Array<u32, 3>), Vertex, Fragment }
struct StageMark { marker: DefId, stage: Stage }

// sema/drive/shaders
struct Started { of: Instance, runs: DefId, stage: Stage }

// @lang items of hype.gpu
VertexStage  FragmentStage  Flat  NoPerspective     // markers
Vertex  Pixel  Corner<V>                            // what a stage is given, and gives
VertexShader<R, V, F>  FragmentShader<R, V, C, F>   // what the names are
```

```
hold_started ─ stage_mark ─┬─ Compute:  Root, then Thread | Subgroup | Group | Fixed, gives nothing
                           ├─ Vertex:   Root, then Vertex | Fixed, gives Corner<V>
                           └─ Fragment: Root, V, then Pixel | Fixed, gives C or Option<C>
shader_value ─ stage_mark ─ the type of the name, by its stage
write_body ─ entry.start ─┬─ given (by stage) ─ places of the parameters
                          └─ leave (by stage) ─ what the value of the function is written to
```

- **The fragment's second parameter is what the corners give**, always there, as the root is. One that takes nothing has `_given: ()`. So no rule has to tell a struct of the program from a root by its place.
- **What is given between two stages is taken apart into parts**: a struct or an array into what it holds, down to a number or a struct of two to four equal ones, each at a location of its own. There are 16 at most, by the 64 numbers that each device of Vulkan 1.4 [hands on](https://docs.vulkan.org/spec/latest/chapters/limits.html).
  - `f32`, `u32` and `i32` go between them. An integer needs `@Flat` on its field, or on one around it: none is blended.
- **A `None` ends the thread** where the function gives it, by `OpTerminateInvocation`, and `discard_fragment` on Metal.
- **A picture takes a struct of four equal numbers**, `Vec4`, of `f32`, `f16`, `u32` or `i32`. An `f16` is widened as it is given, since not each device has outputs of 16 bits.
- **The pipeline holds the kinds of numbers of its fragment shader to its formats**, with a panic, as formats are known as the program runs.

### Textures

```
export struct Texture2d<T = f32> { number: u32 }        // and Texture2dArray, TextureCube, Texture3d
export struct DepthTexture2d { number: u32 }
export struct Image2d<T = f32> { number: u32 }

impl Texture {
    export fn as_2d<T: Texel>(self: &Self) -> Texture2d<T>      // and its like
    export fn as_image<T: Texel>(self: &Self) -> Image2d<T>
}

impl<T: Texel> Texture2d<T> {
    gpu fn sample(self, sampler: SamplerIndex, at: Vec2) -> Vec4<T>                     // flow: quad
    gpu fn sample_level(self, sampler: SamplerIndex, at: Vec2, level: f32) -> Vec4<T>
    gpu fn sample_slopes(self, sampler: SamplerIndex, at: Vec2, x: Vec2, y: Vec2) -> Vec4<T>
    gpu fn load(self, at: Vec2<u32>, level: u32) -> Vec4<T>
    gpu fn size(self, level: u32) -> Vec2<u32>
}
```

- **The functions are on `Texture` and not on its `TextureIndex`**, other than was planned: 4 bytes say nothing of a shape, so the index has nothing to hold a wrong one to.
- **They are `@instruction`s.** What is new in the writer is one rule: an argument that is a texture, an image or a sampler stands for what the table has at its number, and a texture with a sampler beside it, `{0}{1}`, for the two as one. Which shape a type is of is said by its `@lang` item, `gpu_texture` with a parameter for the shape.
- **An `Image2d` is written to and never read.** Its format is not stated, for which a device has to have `shaderStorageImageWriteWithoutFormat`: what Direct3D 12 is run on by [vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton) has it too. To be read it is a `Texture2d`.
  - Refused: the format as a type argument. The device that the work is done on writes without one, and a shader would be made for each format.
- **`Level` has a fourth, `Quad`**, between a subgroup and nothing: the four neighbors by which a level is found. What is `@Flat`, and whether a pixel is in front, is the same for those. `sample` asks it of who comes, `@uniform(flow: quad)`, and a function that leads to one is started for pixels alone.
- **A texture's number is marked where the writer finds it differs**: the check of uniformity keeps the spread of each argument, and the writer, which writes each call out in its caller, puts in what the parameters are there.

### Who owns what

`DrawPipeline<R>` owns its handle and borrows its device, as now. A `VertexShader` and a `FragmentShader` are `Copy` and borrow their `ShaderForms`, which lie in the executable. `DrawPipelineOptions<R, P, V, C>` is taken apart in `DrawPipeline.new`, and the drivers read a `Shader` of each stage, which knows none of the four types.

## Decisions

Taken as the work went on, and there in the code.

- **The library's check of an address is given the start, the index and the size**, and not the item's place as was planned: it alone says what is in a buffer, and reads the index as the GPU's own instruction does, as one that may be below 0.
- **The checks' texts and the largest item's size are two fields of `ShaderForms`**, and no struct of their own, which would be one more item that the compiler knows by name.
- **Metal's text is written from the finished SPIR-V of the shader**, and not from the `Hir` a second time as was planned. The tree is walked once, so what is refused and what a shader does are one for both.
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
- **An address is no constant of a shader**, also the one of 0, as SPIR-V has none behind a pointer of this kind. One in a table that `comptime` code made is an error there, and one that is made where the shader runs is right.
- **What a dispatch gives holds no number of 8 or 16 bits**, which is an error of the compiler: a device of Vulkan 1.4 need not read one there, and GLSL's shaders have the same limit. Behind an address each width may stand.
- **The address of a scene of rays is a type of its own**, `RaySceneAddress`, as what lies there has no form in Hype: an `Address<RayScene>` could be indexed.
- **What is the same for all threads is told by one marker, `@uniform`**, with `flow`, `takes` and `gives`, and found from a summary of each function, read once.
  - Refused: to read it from an instruction's text, which the C compiler does not know, and a spread for each assignment, as WGSL has it.
- **`wait_to_read` takes a `Group` and an index that has to be the same**, and no `&`: one to a thread's own variable, or to another place for each thread, would be called the same and not be it.
