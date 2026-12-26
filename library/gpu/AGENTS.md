# `hype.gpu`

The GPU, by the system's own driver. [`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program. Vulkan 1.4 on Linux and
Windows is there; on macOS `Gpu.open` gives `NotSupported`, until it has its part of the
[proposal](../../docs/proposal-windows-and-gpu.md).

`driver.hype` is what the driver of a system is asked, a trait, and `system.hype` alone picks one. `vulkan/` has the one of Linux and Windows. All else is
the same everywhere: what a program sees, what it may not do, which memory is free, and when a thing ends.

- **A driver is asked by `dyn Driver`, and what it has made is a number of a type of its own**, a `ViewHandle` or a `PipelineHandle`. What goes by the
  system can't be a field's type, as a name is declared once, whatever its condition. A call goes through one more table, some nanoseconds beside the
  driver's own. Refused: `Device[D]`, by which each signature of a program names the system; a second `Commands` and `DrawPass` for each driver, by which
  what is a wrong use differs from one to the next.
- **The effect `Gpu` is what asks a device or waits for one**: to open it, to submit, to present. Making a pipeline and recording commands
  are plain code, so a function that records has no effect in its signature.
- **A pass is a closure**, `commands.draw_pass(&targets, |pass| …)`, so it has an end where the closure has one. Refused: a value that
  ends the pass as it ends, by which a pass that is kept too long is one inside another.
- **Each pass, dispatch and copy waits for all before it**, by one barrier over all memory, in the commands of others submitted before it too.
  `commands.overlap(|commands| …)` is the program's word that what it records there may run at once. The order costs some
  [4 µs](../../docs/research/2026-12-26-gpu-order-measured.md) a time, which shows where hundreds of small dispatches could have run together and
  nowhere else. Refused: a word at each pass for what it waits for, which is a barrier by another name.
- **An image is in the layout `GENERAL` all its life**, but for the moment it is shown, so no use of a texture has to say what the last one was. A new one
  is made so by a *prelude*, commands of the device's own that go before all that is submitted next: a texture is made on any thread, with no
  commands at hand.
- **What is let go of waits by tickets** (`tickets.hype`): a buffer is reached by its address, so nobody knows which commands name it, but only
  those begun before it was let go of can. Refused: a count on each thing that commands use, which an address has none of.
- **Memory is taken from the driver in blocks of 64 MiB**, by the kind of memory and apart for buffers and images, and what is larger than half of one has
  its own. A place in a block is found and given back in constant time (`ranges.hype`), by Sebastian Aaltonen's
  [OffsetAllocator](https://github.com/sebbbi/OffsetAllocator), so no frame pays for the tidying of others. Refused:
  [VMA](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator), a library in C++; an allocation for each thing, of which a driver may have 4,096 only.
- **One table names every texture and sampler**, by descriptor indexing: set 0 with sampled images at binding 0, those that shaders write at 1, and samplers at 2.
  It is bound once for each buffer of commands, and a texture's place is written while the GPU reads others. Samplers are kept for good, one for all that ask alike.
- **What a draw needs beside its root is given as it is recorded**, `pass.give(&[…])`, in memory of the commands that ends with them. Refused: a buffer that the
  program fills in turn for each frame, whose size it has to guess.
- **What fails as commands are recorded is told by their submission**, as in [WebGPU](https://www.w3.org/TR/webgpu/#errors-and-debugging) and Metal:
  memory that is full is all that can, and a `?` at each draw would say nothing more. Once the device refuses a submission it takes no other, as the later ones count on it.
- **One large pass is recorded by several threads into secondary command buffers**, `commands.draw_pass_in_parts`, and what they draw is in the order of their numbers.
  Refused: a pass that is suspended and goes on in other commands, all of which have to be submitted in one call with nothing between them.
- **A device has all that the library and its shaders may use, or is passed over** (`features.hype`): most of it is in each Vulkan 1.4, and the rest in each GPU
  of a computer. Refused: capabilities that a program asks one by one, by which it runs on some machines only and nobody learns which. A limit is the least that
  1.4 promises, a constant, and more is a panic on every machine.
- **The program is 64 submissions ahead at most**, and waits in `submit` past that, so what is recorded and what waits to be freed is bounded.
- **A wrong use is a panic that names the object, and what a program cannot know is an error.** A pipeline of another format than its pass is a
  bug, and a device that is gone is none.
- **`Shader.spirv` is `unsafe`**, as a driver takes SPIR-V on trust: one that is not valid may do anything to the process. Refused: a
  validator of our own, as [SPIRV-Tools](https://github.com/KhronosGroup/SPIRV-Tools) has one, for shaders that `hype` is to compile itself.
- **A `GpuData` is written field by field in GLSL's `scalar` layout**, wherever the compiler keeps the fields. One that would end in bytes of no
  field is refused as it is compiled, as C and GLSL put what follows such a struct in different places.
- **y goes up in what a vertex shader gives**, as in Metal and WebGPU, by a viewport from the bottom up.

## Swapchain

- **`MAILBOX` where there is one**: `hype.window` draws when the compositor asks for a picture, so nothing is to wait a second time. With
  `FIFO` a driver may wait in the call for a window that nobody sees.
- **An earlier chain ends by the fences of `VK_KHR_swapchain_maintenance1`**, which say when the system is done with a picture. AMD's driver for Windows has
  no such fences, and there it is told by a picture that the system gives again: it is done with what was presented before, as in
  [Khronos' sample](https://docs.vulkan.org/samples/latest/samples/api/swapchain_recreation/README.html). While a window is resized none is given again, so each
  fourth new size waits for the GPU there. Refused: no pictures on such a device; the second way on every device, as it is told far later; `vkDeviceWaitIdle`
  at each new size, as [wgpu](https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/vulkan/swapchain/native.rs) does, by which the frame that has the new
  size waits for the one before;
  a guess that some frames later nobody uses it, which nothing [promises](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html).
- **A window with no size gives a picture that nobody sees.** On Windows one that is minimized has none, and may lose it between the size that the program was
  told and the picture, so each program would have to know of it. Refused: an error, or an `Option` from `next`, for a case that a program on Linux never
  meets and so is not tested with, as [wgpu's `SurfaceError`](https://docs.rs/wgpu/latest/wgpu/enum.SurfaceError.html) is.
- **Colors are standard or extended**, `ColorRange`: the second is 16-bit floats, linear, with 1 as white and more than that as brighter, which Metal, Windows and
  `VK_EXT_swapchain_colorspace` all have. Where a desktop has none, the swapchain is standard and says so. Refused: HDR10, by which each shader encodes its
  own output, and blending is wrong.
- **`next` goes on and gives nothing, and `picture` lends**, so a picture is not named after its chain has ended. One that a
  program did not present is given again.
- **Commands that draw to a frame are submitted by its `present` alone**: a picture is not to be drawn to once it was given back.
