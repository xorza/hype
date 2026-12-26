# Shaders in Hype

`hype` compiles functions of a program to what a GPU runs, SPIR-V for Vulkan and text for Metal. That this is to be was
[decided](../library/gpu/AGENTS.md) with `hype.gpu`. Nothing waits for the user, and nothing is built yet. The facts are [measured](research/2026-12-26-shaders-in-hype.md).

## Why

Each shader is written twice, in GLSL and in Metal's language, and its structs three times with Hype's. Nothing holds the three to one layout, and a
mistake is a wrong picture. `glslc` is a tool that each program with a shader needs. `tests/gpu` alone has 600 lines of shaders in two languages for
10 programs.

## What it looks like

```
@derive(Copy, GpuData)
struct Root { from: Items[u32], to: Items[u32], factor: u32 }

@compute
fn scale(root: &Root, thread: Thread) {
    let at = usize.from(thread.at.x)
    if at < root.from.len() {
        root.to.set(at, root.from.get(at) * root.factor + thread.at.x)
    }
}

let pipeline = ComputePipeline.new(&device, scale, group: [64, 1, 1])?
commands.dispatch(&pipeline, &Root(from: from.items(), to: to.items(), factor: 3), [2, 1, 1])
```

- **The name of a marked function is a value of its shader's type**, `ComputeShader[Root]` here, as the name of an `extern fn` is one of an `extern fn(...)`.
- **The pipeline knows its root's type**, `ComputePipeline[Root]`, so a dispatch that gives another struct does not compile.
- **What a vertex shader gives and a fragment shader takes is one struct too**, and a `DrawPipeline` of two that differ does not compile.

## The library

What `hype.gpu` declares, beside what it has. The five shader types are the `@lang` items that the compiler makes a marked function's name a value of.

```
/// Values in the memory of the GPU, by where they start and how many they are. `Buffer.items` gives one.
export struct Items[T: GpuData] { start: Address[T], len: u32 }
impl[T] Copy for Items[T]
impl[T: GpuData] GpuData for Items[T]                                        // by hand, 16 bytes: the length goes as a `u64`, so none is of no field
impl[T: GpuData] Items[T] {
    export fn len(self: Self) -> usize                                       // this alone is called by the program too
    export fn get(self: Self, at: usize) -> T                                // a panic past the end, as an index
    export fn set(self: Self, at: usize, value: T)
}

/// Which of the threads of a dispatch it is.
export struct Thread { export at: Place, export group: Place, export in_group: Place }
export comptime Place = (x: u32, y: u32, z: u32)

export struct ComputeShader[R] { form: ShaderForm }                          // @compute  fn(&R, Thread)
export struct VertexShader[R, V] { form: ShaderForm }                        // @vertex   fn(&R, Vertex) -> Corner[V]
export struct FragmentShader[R, V, C] { form: ShaderForm }                   // @fragment fn(&R, Pixel, &V) -> Option[C], None for a pixel that is left as it was
export struct MeshShader[R, P, V] { form: ShaderForm }                       // @mesh     fn(&R, &P, Thread, &mut Mesh[V, CORNERS, PARTS])
export struct TaskShader[R, P] { form: ShaderForm }                          // @task     fn(&R, Thread, &mut P) -> Place, how many groups of meshes it starts

export struct Vertex { export index: u32, export instance: u32, export draw: u32 }
export struct Corner[V] { export place: Array[f32, 4], export given: V }
export struct Pixel { export place: Array[f32, 4], export is_front: bool }
/// On a field of a `V`: each pixel gets it from the first corner, and nothing between the corners. A field of integers has to have it.
export struct Flat { }

/// The one form that the executable holds: SPIR-V, or text for Metal.
struct ShaderForm { bytes: &[u8], checks: &[&Str] }

impl[R] ComputePipeline[R] { export fn new(device: &Device, shader: ComputeShader[R], group: Array[u32, 3]) -> Result[ComputePipeline[R], GpuError] from device }
export enum Geometry[R, P, V] {
    Vertices(shader: VertexShader[R, V], topology: Topology),
    Meshes(shader: MeshShader[R, P, V], group: Array[u32, 3], task: Option[Task[R, P]]),
}
export struct Task[R, P] { export shader: TaskShader[R, P], export group: Array[u32, 3] }
```

`DrawPipelineOptions[R, P, V, C]` has a `Geometry[R, P, V]` and a `FragmentShader[R, V, C]`, and `DrawPipeline[R]` keeps the root alone. `P` is `()` where there is no task.

`V` and `C` are of `GpuData`, and `C` has a field of four `f32` for each picture that is drawn to. `P` is of 16 KiB at most.

## The way through the compiler

```text
Program.check ── from each marked function: every instance it reaches, and what a shader may not do ──→ errors
      │
      └─→ ir ── the program's functions, as now ─────────────────────────────→ codegen ─→ link
           └─── ShaderFunction.build: one function, every call put in place ─→ shader ─→ bytes, the data of a `Name.Shader`
```

- **`compiler/hype/shader/`, a package `hype.shader` after `ir` and before `codegen`**, which asks it for the bytes of each `Name.Shader(InstanceId)`:

```text
shader/src
├─ compile.hype      compile(heap, &Program, &Function, Target) -> Result[Form, ShaderTooLarge]
├─ widths.hype       how many bits each word of the form needs
├─ structure.hype    blocks to loops and branches
├─ locals.hype       the slots that are left, each an array of words
├─ checks.hype       the number and the text of each check
├─ spirv/            writer.hype, op.hype
└─ metal/            writer.hype
```

## Decided

Five are the user's, and say so. The others follow from what is there, and change with it.

### The language

- **A function is made a shader by a marker**: `@compute`, `@vertex`, `@fragment`, `@mesh` or `@task`, as [rust-gpu](https://rust-gpu.github.io/rust-gpu/book/getting-started/shaders.html),
  [WGSL](https://www.w3.org/TR/WGSL/#entry-points) and Metal have. The user's choice: what a GPU runs is seen where it stands, and what is wrong with it is told there, used or not. Refused: a call,
  `Shader.compute(scale)`, with nothing at the function; a package for another target, as rust-gpu and [Zig](https://alichraghi.github.io/blog/zig-gpu) build, a second build that shares no type with the first. Cost: `DESIGN.md` says that a
  marker changes nothing of what it stands on, and has to name these five beside it: they change what the function's name is a value of, and nothing of a call.
- **The program may call a marked function too**, as any other, where it reaches nothing that only a GPU has. So a test does.
- **A marked function has no type parameters**, until a program needs one: it is checked where it is written, and it may call a generic one.
- **In what a shader reaches a `&` is a parameter or a `let`, given at one place, and lies in no field, no element and behind no other `&`.** So each is to one local that the check knows, as neither form has an
  address for a local that a program computes. `if a { &x } else { &y }`, an `Option[&T]` and a function with two exits that give a `&` are errors where they are written, as are a slice's `for` and what else of `core` keeps a `&`
  in a struct: a shader goes by `for at in 0..xs.len()`. A `*` is held to the same. The user's choice, as [WGSL](https://www.w3.org/TR/WGSL/#ref-ptr-types) has it. Refused: such a local kept in memory of the thread, slower with no word of it; an error where
  the optimizer does not see through it, as [DXC](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/SPIRV-Cookbook.rst) has it, whose bounds depend "on the amount of optimization that is done".
- **A closure may capture by `&` all the same**, where it is given straight to a parameter or a `let`: what it captured is given at that one place too. Else no function that takes a `&fn` would be for shaders.
  My own reading of the rule above.

### The compiler

- **What a shader may not do is an error of the check**, with the calls by which the shader got there, so `hype check` and an editor tell it. A `&` against the rule above, a function
  that calls itself, a `dyn`, `async`, a heap, an effect, `f64`, `f16` and an `extern` function are found so, by the instances that each marked function reaches, as
  [`Program.check` finds every instance, not the backend](../compiler/hype/sema/AGENTS.md#the-package). What only a GPU has, `Items.get` or a texture, is an error in turn where
  the program reaches it. Refused: errors of the backend, which `hype check` never gives.
- **A shader's bytes are data that the backend makes, `Name.Shader`, and no `comptime` value.** The interpreter is in `sema`, below `ir`, so nothing computed at
  compile time can hold them. In a `comptime` value a shader is an error.
- **The form of [`ir`](../compiler/hype/ir/AGENTS.md) is what shaders are written from**, by one writer for SPIR-V and one for Metal's text. It says what lies in
  memory, and its steps take checks away. Refused: from the `Mir`, whose types are nearer to a shader's, but where each reference to a local would
  need a way through SPIR-V, which has none for an address kept in a local.
- **How many bits a word needs is found by the shader's package.** The form has one class for every integer, a `Word` of 64 bits, and neither a block's
  parameter nor a comparison says which type it is of, so a `u32` would be computed in 64 bits, which many GPUs do by two of 32. Each word gets the bits of the
  type, the access or the bound that made it, and a parameter the most of what is given to it. Refused: a class of 32 bits in the form, which every step and both
  processors would learn for the GPU alone.
- **A shader is one function, built apart from the program's**, with every call put in its place, whatever its size and `@cold`. The program's own bounds, 30
  instructions a callee and 10,000 a caller, are not its. It has 100,000 instructions and 16 KiB of locals at most, and more is an error that names the shader. Both numbers are my own.
  Refused: calls kept, which SPIR-V and Metal have, by which a `&` to a local would cross them. Cost: a large function in ten places is there ten times.
- **A buffer is reached by instructions of its own, and never by a `&` or a `*`**: `GpuLoad` and `GpuStore` take a number of 64 bits. So each `&` in a shader is to a
  local or to constant data, and no pointer has to say which memory it points into. Refused: a tag in each pointer, as
  [Vcc](https://shady-gang.github.io/vcc/) has, a test at every access.
- **A local that is left is an array of words of its own**: one that is indexed as the shader runs. `ir` writes the function again until no address is in another local, which the rule of the `&` says it reaches. For
  the program it stops after 8 times.
- **Constant data that a shader names goes into its form**, as a constant array.
- **The blocks are put into loops and branches by Ramsey's translation, and a way out of several at once goes by a number.** It gives WebAssembly's `block` and `br n`, which
  leaves `n` of them, and neither SPIR-V nor Metal has that: a jump there leaves the innermost loop alone, or the whole shader. So a jump past more sets a number that is
  tested after each it leaves. Hype has no `goto`, so each loop is entered at one place and no block has to be copied. Refused: a `switch` in a loop, which Metal takes,
  and which a driver's compiler sees no loop in.
- **A `Simd` is computed part by part**, by its bodies in `core`, as those operations are where a target has no instruction for them. The GPUs' compilers take vectors apart themselves.
- **Metal gets text, as now**, which the system compiles as the program runs. Refused: the bytes of a `metallib`, whose format Apple does not document.
- **An executable holds the form of its own system alone**, as `hype` knows the target.
- **The [bootstrap](../compiler/c/AGENTS.md) has none of it**, as with each new feature of the language, and `library/gpu`, `tests/gpu` and `examples/triangle` are
  [not compared by both already](../tests/harness/tests/hype/self_hosted.rs).

### The numbers

- **`a + b` that does not fit is a panic in a shader too**, and so is all else that is one in a program. The user's choice: one function does the same in both, and who needs the speed writes `wrapping_add`. Refused: a `+` that wraps, as in GLSL,
  Metal and [WGSL](https://www.w3.org/TR/WGSL/#integer-types), by which one text has two meanings and an index that wrapped reads another's data. Cost: 3.5 to 4.8 times the time in a loop of nothing but integers, and up to 2.3 times beside
  reads, [with the checks of bounds](research/2026-12-26-shaders-in-hype.md#what-hypes-checks-cost).
- **`/`, `sqrt`, `mul_add`, `sin` and all their like are the GPU's in a shader, under their own names**, and `DESIGN.md` says so beside its promise that each is exact. The user's choice, as GLSL, Metal and WGSL have it: a function is written once for
  both. [Metal](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf) (8.4) has `/`, `sqrt` and `mul_add` exact and `sin` within 4 units in the last place;
  [Vulkan](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html) asks 2.5 units of `/`, two roundings of `mul_add`, and of `sin` an absolute error alone. Refused: `sin` and the others by a module `gpu.math`, by which such a function is
  written for one of the two; all exact, for which there is no `f64` on a Mac. Cost: the same function gives other numbers on a GPU, with no word of it where it stands.
- **What they give of what has no result is the GPU's too**: `(-8.0).pow(0.5)` is a NaN in the program, and [anything](https://registry.khronos.org/SPIR-V/specs/unified1/GLSL.std.450.html) in a shader.
- **`floor`, `ceil`, `trunc`, `abs`, `round`, conversions and comparisons are exact there too.** `round` is made of `trunc`, as SPIR-V's own leaves open which way a half goes.
- **The functions that `core` has of floats get `@intrinsic` beside their body**, as `mul_wide` has, so the shader's writers name the GPU's, and the processors, the interpreter and the bootstrap [go on with the body](../library/AGENTS.md). Refused: the shader's package told of them by their names.
- **`f64` in a shader is an error on every system**, as Metal has none, and so is `f16` until a program needs it: `mul_add` of one goes by way of an `f64` in `ir`, and
  `GpuData` has no `f16`. `u64` is in both forms, and addresses are of it.
- **Each `+`, `-` and `*` of floats is marked `NoContraction`, and the shader asks for infinities, NaN and signed zeros to be kept.** Without the first Vulkan
  [allows](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html) `a + b - a` to be `b`, and without the second a NaN to be anything. Metal has both by `MTLMathModeSafe`, as now.
- **What a device of Vulkan may lack of this is asked for as the pipeline is made**: to keep infinities and NaN, to keep the numbers nearest to zero, and to round to the nearest even one. Each is an instruction at the front of the
  form, which the library leaves out where the device says that it has none, as the executable is built for every device. Refused: to pass over such a device, of which nobody counted how many there are.
- **A number nearer to zero than the smallest normal one may be 0 in a shader**, and `DESIGN.md` says so: 1.2e-38 for an `f32`. Vulkan lets a device keep them or not, and
  [Metal](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf) (8.1) says they "may be flushed to zero". Where Vulkan's device can keep them, it is asked to.

### Panics

- **A panic in a shader ends its thread, and the program panics with its text and its line when it next learns that the work is done**, in `Gpu.wait` or a later `Gpu.submit`. The user's choice: a wrong shader is told of. Refused:
  a thread that ends and tells nobody, as [rust-gpu](https://embarkstudios.github.io/rust-gpu/api/spirv_builder/enum.ShaderPanicStrategy.html) has it by default. Cost: other threads go on until then, on data that may be wrong.
- **A device has one record of a panic, four words that the program can read**: which pipeline, from 1 on, which of its shader's checks, and two numbers, as an index and a length. The first thread to swap the first word in from 0 writes the rest,
  and each other writes nothing. The library looks at it once for each submission that is done.
- **A shader gets the record's address and its pipeline's number as the pipeline is made**, by specialization constants on Vulkan. On Metal the record is the buffer after the four that a shader has, and the number a function constant.
- **The texts stay in the executable**, `ShaderForm.checks`, by the number of the check. A `${}` in the text of a `panic` is printed as it was written, as a GPU makes no text. Refused: an error for it, by which each function of `core`
  that says a number in its panic is not for shaders.
- **What such a thread gives is nothing**: a fragment leaves its pixel, and a corner has the place 0, 0, 0, 0, so its triangle is not drawn. A group of meshes gives none.

### The library

- **The root is read before the shader's first line, field by field**, and `&Root` is to that copy. `GpuData` lies as C has it, "wherever Hype keeps it", so a `&` into the GPU's memory would find
  the fields elsewhere. `Items.get` and `set` go by the same reflection.
- **`Items` has a length, and each index is checked**, for some quarter more time in a loop that does little else. An `Address` alone stays `unsafe` to go on from.
- **`Items.set` is safe, though threads may write one place at once.** What is there then is one of the values or a mix of their fields, and each mix is a value of a `GpuData`, which has numbers
  alone. This is the rule there is: [safe code never breaks the memory of the CPU](../library/gpu/AGENTS.md). Refused: `unsafe`, at every result of every shader.
- **How large a group is, is said to the pipeline as the program runs**, by [`LocalSizeId`](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html), which the `maintenance4` that each device has to have
  allows, and by the pipeline's `requiredThreadsPerThreadgroup` on Metal, as now. Refused: an argument known at compile time, for which each size is a shader of its own. The groups of meshes and tasks go the same way.
- **There is no barrier within a group, no memory of a group and no operation of a subgroup**, until a program needs one. None of today's shaders has any. With a barrier a
  thread that panicked leaves the others waiting, which SPIR-V [does not define](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html#OpControlBarrier), so it needs an answer of its own.
- **Until the last batch a shader by hand is a value of the same types**, by an `unsafe fn new(forms: &ShaderForms) -> Self` on each of the five in the place of `Shader.new`, so a pipeline takes one kind of thing. They go with
  `ShaderForms`, `Shader` and `compile_shaders.py`.
- **The [lists of draws](../library/gpu/src/metal/indirect_draws.hype) keep their text in Metal's language**, inside the package: it writes Metal's own commands, which no Hype says.

## What is not known

- **What `usize` costs.** An index is of 64 bits, and the widths above may find that 32 are enough, as a length is a `u32`. The first batch measures it.
- **What the drivers make of code from `ir`**, whose loops are not as a person writes them. The first batch holds `step` and `scale` to the time of
  their GLSL.

## The plan

Each ends with its cases in `tests/gpu` on the three GPUs, held to the shaders by hand until these go. `spirv-val` checks each form in CI.

1. **Compute to SPIR-V**: `@compute`, and the rules of markers, of the `&` and of floats in `DESIGN.md`; the walk in the check with its errors, each with a case in `tests/check`; `Name.Shader` and `ShaderFunction.build`; the package `shader` with widths, structure, locals and the writer;
   `Items`, `Thread`, `ComputeShader` and `ComputePipeline[R]`. A check that fails ends its thread. Ends with the two measurements above, and stops there if they are bad.
2. **The same to Metal's text.**
3. **Panics**, with their rule in `DESIGN.md`: the record, the looks at it, and the texts. A case for each kind of check, and one of two threads that panic at once.
4. **Vertices and fragments**, with the struct between them, `Geometry` and `DrawPipeline[R]`, and textures, by their index in the table as now.
5. **Mesh and task shaders, and rays.**
6. **The files in GLSL and Metal's language go**, with `compile_shaders.py` and `ShaderForms`. `library/gpu/AGENTS.md` takes what lasts of this, and this file is deleted.
