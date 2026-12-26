# `hype.gpu`

The GPU, by the system's own driver. [`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program. Vulkan 1.4 on Linux is
there; on macOS and Windows `Gpu.open` gives `NotSupported`, until each has its part of the
[proposal](../../docs/proposal-windows-and-gpu.md).

- **The effect `Gpu` is what asks a device or waits for one**: to open it, to submit, to present. Making a pipeline and recording commands
  are plain code, so a function that records has no effect in its signature.
- **A pass is a closure**, `commands.draw_pass(&targets, |pass| …)`, so it has an end where the closure has one. Refused: a value that
  ends the pass as it ends, by which a pass that is kept too long is one inside another.
- **Each pass waits for all before it**, by one barrier over all memory, in the commands of others submitted before it too. An image is in
  the layout `GENERAL` all its life, but for the moment it is shown.
- **What is let go of waits by tickets** (`tickets.hype`): a buffer is reached by its address, so nobody knows which commands name it, but only
  those begun before it was let go of can. Refused: a count on each thing that commands use, which an address has none of.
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
- **An earlier chain ends by the fences of `VK_KHR_swapchain_maintenance1`**, which say when the system is done with a picture, and a device without
  it does not present. Refused: `vkDeviceWaitIdle` at each new size, as
  [wgpu](https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/vulkan/swapchain/native.rs) does, by which the frame that has the new size waits for the
  one before; a guess that some frames later nobody uses it, which nothing [promises](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html).
- **`next` goes on and gives nothing, and `picture` lends**, so a picture is not named after its chain has ended. One that a
  program did not present is given again.
- **Commands that draw to a frame are submitted by its `present` alone**: a picture is not to be drawn to once it was given back.
