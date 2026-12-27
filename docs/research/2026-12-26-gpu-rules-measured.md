# What the rules of a shader language cost

2026-12-26. For [the proposal](../proposals/gpu-fn.md) of `gpu fn`. What Hype's checks cost is measured [apart](2026-12-26-shaders-in-hype.md#what-hypes-checks-cost).

## Measured

Compute shaders in GLSL, made by `glslc -O` for Vulkan 1.4, 262,144 threads in groups of 64 where a row says no other number. The median of 25 runs, in ms from the submission until it is done, with the
variants of a row taken in turn. Both GPUs are part of a processor, one with Mesa on Linux and one with AMD's driver on Windows. No discrete one and no Mac was measured.

| What is compared | Mesa | AMD |
|---|---|---|
| Matrix times vector, 1,200 rounds: free, `precise` | 7.6, 12.1 | 5.4, 8.9 |
| The same: free, NaN and infinities kept | 7.6, 7.5 | 5.4, 9.6 |
| A curve for colors, 800 rounds: `f32`, `f16` | 8.2, 4.8 | 5.4, 4.0 |
| Three numbers and a kind of curve, 400 rounds: read from the root, stated, given as the pipeline is made | 9.3, 2.5, 2.5 | 5.8, 2.1, 2.9 |
| A mean of 129 numbers, 4.2 million threads: each reads its own, the group reads them once | 12.6, 5.0 | 2.2, 1.6 |
| One sum of 33.6 million numbers: an atomic each, by the group, by the subgroup | 4.5, 2.8, 4.5 | 25.1, 1.4, 1.2 |
| Two reads and a write, 200 rounds: what is read may be written, is read alone | 3.5, 1.4 | 1.7, 1.7 |
| The same: addresses that may overlap, `restrict` | 3.5, 3.4 | 1.7, 1.7 |
| A struct of 64 bytes: known to stand at 4, at 16 | 11.4, 11.4 | 22.9, 23.0 |
| An index into 4,096 numbers, 600 rounds: of 32 bits, of 64 | 24.5, 24.4 | 3.3, 3.2 |

- **An alignment, `restrict` and an index of 32 bits gave nothing.** The last two rows wait for memory most of their time, so a small cost would not show.
- **The loop that is only read is the best case**: it reads the same two numbers in each round, and a driver that knows them unchanged reads once.
- Between two series a time moved by up to 6%, so a smaller difference in a row says nothing.

## What the systems let a shader language do

- **Vulkan rearranges floats unless it is told not to.** Of an operation with no word about it ["the flags AllowContract, AllowReassoc, AllowRecip, and AllowTransform are assumed"](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html), and without
  `SignedZeroInfNanPreserve` that no number is a NaN or infinite. Vulkan 1.4 has to have [`shaderFloatControls2`](https://docs.vulkan.org/spec/latest/chapters/features.html), by which each operation says its own.
- **Metal's default is the same**, `-fmetal-math-mode=fast`: "no NaNs, no INFs, no signed zeros, allow reciprocal, allow reassociation, and FP contract to be fast"
  ([1.6.3](https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf)). `#pragma METAL fp math_mode(safe)` and `fp contract(off)` hold for a compound statement.
- **Vulkan 1.4 has to have** `shaderInt16`, `shaderInt8` and `storageBuffer16BitAccess`, and [does not have to have](https://docs.vulkan.org/spec/latest/chapters/features.html) `shaderFloat16`.
- **A texture's index has to be marked** where it differs both in the dispatch and in [the subgroup](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html).
- **WGSL finds by an analysis** what is the same for all threads, and refuses [a derivative and a barrier](https://www.w3.org/TR/WGSL/#uniformity) where it cannot prove it.

## Others

- **[Vcc](https://graphics.cg.uni-saarland.de/papers/devillers-2025-hpg-vcc.pdf)** compiles C++ to Vulkan. A terrain took 0.66, 13.40, 3.94 and 13.67 ms a picture in GLSL on four GPUs, and 0.66, 12.66, 4.00 and 14.20 ms in C++: "C++ shaders that do
  not rely on the features we covered in Section 5 simply compile down to something equivalent". Those features are pointers to any memory, a stack and calls through pointers.
- **[rust-gpu](https://github.com/EmbarkStudios/rust-gpu/issues/1110)** took 67 ms where WGSL took 53, by the nested branches it made of an `&&`.
- **[ispc](https://pharr.org/matt/blog/2018/04/26/ispc-volta-more-on-performance)** has each value stated `uniform` or `varying`, and its author names that among what matters most for its speed.
- **AMD** gained [some 10%](https://gpuopen.com/learn/first-steps-implementing-fp16/) by `f16` in shaders of a game, and warns of conversions, which a literal of another width makes unseen.
- **NVIDIA** asks to [use operations of the subgroup](https://developer.nvidia.com/blog/advanced-api-performance-intrinsics/) in place of memory of the group where they do.
- **Slang** states what is known early by [generics and constants of the link](https://docs.shader-slang.org/en/latest/external/slang/docs/user-guide/10-link-time-specialization.html).

## Finding a wrong index from outside

- **Vulkan's validation layer** can put checks into each shader, among them of [addresses out of bounds](https://github.com/KhronosGroup/Vulkan-ValidationLayers/blob/main/docs/gpu_validation.md), `gpuav_buffer_address_oob`. It is off by default, and may take "multiple seconds a frame".
- **Metal's** [Shader Validation](https://developer.apple.com/documentation/xcode/validating-your-apps-metal-shader-usage) does, by an environment variable.
- Both know the buffers that the driver was asked for. `hype.gpu` takes blocks of 64 MiB, so an index that leaves its own `Buffer` and stays in the block is seen by neither.
