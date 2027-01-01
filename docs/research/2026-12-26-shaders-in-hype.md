# What a GPU takes, and what Hype's checks cost there

2026-12-26. For a proposal to compile ordinary Hype for the GPU, whose place [`gpu fn`](../DESIGN.md#functions-for-the-gpu) took.

## What Hype's checks cost

Compute shaders written by hand in GLSL and in Metal's language, 262,144 threads in groups of 64, each the least of 40 runs, in ms from the submission
until it is done. "Bounds" compares each index with a length. "Overflow" adds a check of each `+` and `*` of `u32`. A check that fails writes its
number to a buffer and ends the thread, and none does.

| GPU | What a round does | no checks | bounds | bounds and overflow |
|---|---|---|---|---|
| Integrated, Mesa on Linux | a shift, `*` and `+`, 4,000 rounds | 8.6 | 8.4 | 30.2 |
| | `+`, a read and `^`, 1,000 rounds | 7.4 | 9.1 | 11.3 |
| Apple's before the M3, Metal 4 | the same | 4.3 | 4.2 | 17.0 |
| | | 2.1 | 2.7 | 4.2 |
| Integrated, AMD's driver on Windows | the same | 8.0 | 3.2 | 15.3 |
| | | 1.9 | 2.3 | 4.5 |

- Nothing in the first loop is indexed, so its first two columns are the same work. On AMD's they take 8.0 and 3.2, in whichever order they run, so
  its driver makes other code of the two. Why was not looked into.
- A check of bounds costs 18 to 27% in a loop that does little but read.
- A check of overflow takes 3.5 to 4.8 times as long as bounds alone where all is arithmetic of integers, and with bounds 1.5 to 2.3 times as long as
  nothing beside the reads. These are the worst cases: arithmetic of floats, which most of a shader is, has no such check.
- The loop is one that a compiler proves nothing of. What of the checks Hype's own steps would take away was not measured.

## What each form takes

SPIR-V by `spirv-val --target-env vulkan1.4`, and Metal's language 3.2 by the system's compiler on macOS 27.

| | SPIR-V for Vulkan | Metal's language |
|---|---|---|
| A branch with no statement of where both ways meet | "Selection must be structured" | `goto`: "labeled statements are not supported in Metal" |
| A `switch` in a loop, by which any order of blocks can be written | – | taken |
| A function that calls itself | "Entry points may not have a call graph with cycles" | taken |
| The address of a local, kept in another local | "variables can only allocate a pointer to the StorageBuffer or Workgroup storage classes" | not tried |
| A pointer that does not say in which memory it points | – | "pointer type must have explicit address space qualifier" |
| A pointer to a buffer, made of a number of 64 bits | taken, by `PhysicalStorageBuffer64` | taken |
| `f64` | asks for a feature | "'double' is not supported in Metal" |

## How exact a GPU computes

[Vulkan asks](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html) of an `f32` that `+`, `*` and conversions are "Correctly rounded", of `/`
2.5 units in the last place, and of `sqrt` what 1 divided by its inverse gives, an inverse within 2 units. `exp`, `log` and `sin` have wider bounds,
and `pow` is `exp2(y × log2(x))`. `fma` may round twice.

[Metal](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf) (8.4) with fast math off has `/`, `sqrt` and `fma` "Correctly rounded" too, `sin`, `exp` and `log` within 4 units, and `pow` within 16.

Both may take a number nearer to zero than the smallest normal one for 0. So of what [Hype has exact](../DESIGN.md#numbers) on each system, every GPU has `+`, `-`, `*` and the conversions alone, and those but for such
numbers.

## How others do it

- **[rust-gpu](https://rust-gpu.github.io/rust-gpu/book/getting-started/shaders.html)** marks a function, `#[spirv(vertex)]`, and its parameters. The
  shaders are [a package of their own](https://rust-gpu.github.io/rust-gpu/book/getting-started/structure.html), built by the program's build script
  for another target, whose file the program takes in. It has no addresses of buffers yet.
- **[Zig](https://alichraghi.github.io/blog/zig-gpu)** marks one by how it is called, `callconv(.kernel)`, and builds it by a command for another
  target. It takes each pointer to be one to a local, "as a temporary workaround", since nearly all code states no memory.
- **[Slang](https://docs.shader-slang.org/en/latest/external/slang/docs/user-guide/a2-02-metal-target-specific.html)** writes Metal's language as
  text, and gives each pointer its memory by where the value comes from.
- **[Ramsey's
  translation](https://icfp22.sigplan.org/details/icfp-2022-papers/1/Beyond-Relooper-Recursive-Translation-of-Unstructured-Control-Flow-to-Structured-Con)**
  of a graph of blocks to loops and branches goes over the tree of dominators once. It was made for WebAssembly, which has no `goto` either.
