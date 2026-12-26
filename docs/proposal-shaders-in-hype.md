# Shaders in Hype

`hype` compiles functions of a program to what a GPU runs, SPIR-V for Vulkan and text for Metal. That this is to be was
[decided](proposal-windows-and-gpu.md#decided-one-by-one) with `hype.gpu`. What stands under "To be decided" waits for the user, and nothing is built
before it. The facts are [measured](research/2026-12-26-shaders-in-hype.md).

## Why

Each shader is written twice, in GLSL and in Metal's language, and its structs three times with Hype's. Nothing holds the three to one layout, and a
mistake is a wrong picture. `glslc` is a tool that each program with a shader needs. `tests/gpu` alone has 600 lines of shaders in two languages for
10 programs.

## What it looks like

```
@derive(Copy, GpuData)
struct Root { from: Items[u32], to: Items[u32], factor: u32 }

fn scale(root: &Root, thread: Thread) {
    let at = thread.at.x
    if at < root.from.len() {
        root.to.set(at, root.from.get(at) * root.factor + at)
    }
}

let pipeline = ComputePipeline.new(&device, Shader.compute(scale, group: [64, 1, 1]))?
commands.dispatch(&pipeline, &Root(from: from.items(), to: to.items(), factor: 3), [2, 1, 1])
```

- **The pipeline knows its root's type**, `ComputePipeline[Root]`, so a dispatch that gives another struct does not compile.
- **What a vertex shader gives and a fragment shader takes is one struct too**, and a `DrawPipeline` of two that differ does not compile.

## To be decided

Each needs the user, as [`DESIGN.md`](DESIGN.md) says nothing of it, or something else.

- **What is `a + b` in a shader, where it does not fit?** `DESIGN.md` has it a panic in every build. The check costs 3.5 to 4.8 times the time in a
  loop of nothing but integers, and up to 2.3 times beside reads. Floats have none.
  - A panic, as everywhere. **My pick**: one function does the same in the program and in a shader, and who needs the speed writes `wrapping_add`, as
    on a processor. A shader's hot part is mostly floats. Cost: the times above, for who does not know.
  - It wraps in a shader, as in GLSL and Metal. No cost in time. One text then has two meanings, and an index that wrapped reads another's data.
- **What does a panic do on a GPU, which cannot end the program?**
  - The first one writes what and where it was to a buffer of the device, the thread ends, and the program panics with that text when it next learns
    that the work is done. **My pick**: a wrong shader is told of with its line. Cost: a buffer, a look at it for each submission, and other threads
    go on until then, on data that may be wrong.
  - The thread ends and nobody is told. Cheaper by the look alone.
- **What are `/`, `sqrt`, `sin` and their like?** `DESIGN.md` has each exact and the same on every system. A GPU's `/` is within 2.5 units in the last
  place, and its `sin` is further off.
  - `/` and `sqrt` are the GPU's in a shader, and `DESIGN.md` says so. `sin`, `exp` and the rest of `core` are an error there, and a module `gpu.math`
    has the GPU's by the same names. **My pick**: what is not exact is named at the `use`. Cost: a function that takes a sine is written for one of
    the two.
  - All of them are the GPU's under their own names. Shorter, and the same function gives other numbers with no word of it.
  - All exact, computed by `core`'s code. That code is of `f64`, which Metal has not, and would be many times as slow.
- **How is a function made a shader?**
  - By a call that is computed at compile time, `Shader.compute(scale, …)`, with no new word in the language. The compiler knows the function by its
    type. **My pick**: `DESIGN.md` has it that a marker changes nothing of what it stands on, and the function stays one that a test calls. Cost: that
    a function cannot be one for the GPU is told at the call, not where it is written.
  - By a marker, `@vertex fn`, as rust-gpu and Metal have. Seen where it stands, and a third kind of attribute.
  - By a package for another target, as rust-gpu and Zig build. It needs no new thing in a function, but a second build and a file that the program
    takes in, and no type is shared by the two builds.

## Decided

Follows from what is there, and changes with it.

- **The form of [`ir`](../compiler/hype/ir/AGENTS.md) is what shaders are written from**, by one writer for SPIR-V and one for Metal's text, beside
  the machine code of `codegen`. It has the widths of numbers and what lies in memory, and its steps take checks away. Refused: from the `Mir`, whose
  types are nearer to a shader's, but where each reference to a local would need a way through SPIR-V, which has none for an address kept in a local.
- **Every call is put in the place of its callee**, so a reference to a local is a value by the end. A function that calls itself, `dyn`, a call
  through a pointer, `async`, a heap and an effect are errors that name the call by which the shader reached them. An address of a local that is left
  is one too. Refused: a memory of our own with addresses for the locals, by which all compiles and little is fast. Cost: a large function in ten
  places is there ten times.
- **The blocks are put into loops and branches by Ramsey's translation**, as both forms have no `goto`. Hype has none either, so each loop is entered
  at one place and none has to be copied. Refused: a `switch` in a loop, which Metal takes, and which a driver's compiler sees no loop in.
- **Metal gets text, as now**, which the system compiles as the program runs. Refused: the bytes of a `metallib`, whose format Apple does not
  document.
- **An executable holds the form of its own system alone**, as `hype` knows the target. `ShaderForms`, `compile_shaders.py` and the files in GLSL go
  with the last batch.
- **`f64` in a shader is an error on every system**, as Metal has none. `u64` is in both, and addresses are of it.
- **A buffer that a shader reads by index is given as a start and a length**, `Items` above, and each index is checked, for some quarter more time in
  a loop that does little else. An `Address` alone stays `unsafe` to go on from.
- **The [bootstrap](../compiler/c/AGENTS.md) has none of it**, as with each new feature of the language. The compiler uses no shader.

## What is not known

- **What `usize` costs.** An index is of 64 bits, which some GPUs compute by two of 32. The first batch measures it, and the forms may keep an index
  in 32 bits where the length says that it fits.
- **What the drivers make of code from `ir`**, whose loops are not as a person writes them. The first batch holds `step` and `scale` to the time of
  their GLSL.

## The plan

Each ends with its cases in `tests/gpu` on the three GPUs, held to the shaders by hand until these go.

1. **Compute to SPIR-V**: the writer, the loops and branches, addresses, numbers. `spirv-val` in CI checks each. Ends with the two measurements above,
   and stops there if they are bad.
2. **The same to Metal's text.**
3. **Panics**, and the first `Shader.new` that is not `unsafe`.
4. **Vertices and fragments**, with the struct between them, and textures.
5. **Mesh and task shaders, and rays.**
6. **The files in GLSL and Metal's language go**, with `compile_shaders.py` and `ShaderForms`.
