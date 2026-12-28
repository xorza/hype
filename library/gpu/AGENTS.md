# `hype.gpu`

The GPU, by the system's own driver: Vulkan 1.4 on Linux and Windows, Metal 4 on macOS.
[`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program, and [`examples/cube`](../../examples/cube/src/main.hype) one with a picture of depths.

`driver.hype` is what the driver of a system is asked, a trait, and `system.hype` alone picks one. `vulkan/` has the one of Linux and Windows, and
`metal/` that of macOS. All else is the same everywhere: what a program sees, what it may not do, which memory is free, and when a thing ends.

- **Vulkan 1.4 on Linux and Windows and Metal 4 on macOS 26, each by the system's own driver**, and nothing older. Refused: Direct3D; Vulkan everywhere by
  [KosmicKrisp](https://docs.mesa3d.org/drivers/kosmickrisp.html), by which each program for macOS ships Mesa's driver, with no mesh shaders and no ray queries; that at first
  and Metal later, by which the API is shaped by one of the two. Cost: a second backend and a second form of shaders.
- **The GPU is asked by addresses and indices**: a buffer by its address and length, a texture by its index in one table, and a draw is given one struct, as in
  [No Graphics API](https://www.sebastianaaltonen.com/blog/no-graphics-api). Refused: WebGPU's bind groups and its tracking of each resource, 55,000 lines in `wgpu-core`
  with the validation; each barrier written by hand, where one that is missing shows on some GPUs only. Cost: a wrong `overlap` is a wrong picture that no check
  promises to find.
- **A driver is asked by `dyn Driver`, and what it has made is a number of a type of its own**, a `ViewHandle` or a `PipelineHandle`. What goes by the
  system can't be a field's type, as a name is declared once, whatever its condition. A call goes through one more table, some nanoseconds beside the
  driver's own. Refused: `Device<D>`, by which each signature of a program names the system; a second `Commands` and `DrawPass` for each driver, by which
  what is a wrong use differs from one to the next.
- **The effect `Gpu` is what asks a device or waits for one**: to open it, to submit, to present. Making a pipeline and recording commands
  are plain code, so a function that records has no effect in its signature.
- **A pass is a closure**, `commands.draw_pass(&targets, |pass| …)`, so it has an end where the closure has one. Refused: a value that
  ends the pass as it ends, by which a pass that is kept too long is one inside another.
- **Each pass, dispatch and copy waits for all before it**, by one barrier over all memory, in the commands of others submitted before it too.
  `commands.overlap(|commands| …)` is the program's word that what it records there may run at once. The order costs some
  [4 µs](../../docs/research/2026-12-26-gpu-order-measured.md) a time, which shows where hundreds of small dispatches could have run together and
  nowhere else. Refused: a word at each pass for what it waits for, which is a barrier by another name.
- **There is one queue**, by which the order above is all there is. Refused: a second one for compute or copies, which had nothing done sooner on three GPUs, none of them
  discrete, and [did not free a pass](../../docs/research/2026-12-26-gpu-order-measured.md#a-second-queue) of the long dispatch beside it. What a shader reads of the
  other queue, nobody could check, and each image would be shared by both, which costs AMD's their compression. Work of many frames is submitted in parts.
- **An image is in the layout `GENERAL` all its life**, but for the moment it is shown, so no use of a texture has to say what the last one was. A new one
  is made so by a *prelude*, commands of the device's own that go before all that is submitted next: a texture is made on any thread, with no
  commands at hand.
- **A `Device` is `@must_close`, and a buffer and a texture end by themselves**: they give their memory back to the device, so they need no effect as they end.
- **What is let go of waits by tickets** (`tickets.hype`): a buffer is reached by its address, so nobody knows which commands name it, but only
  those begun before it was let go of can. Refused: a count on each thing that commands use, which an address has none of.
- **Memory is taken from the driver in blocks of 64 MiB**, by the kind of memory and apart for buffers and images, and what is larger than half of one has
  its own. A place in a block is found and given back in constant time (`ranges.hype`), by Sebastian Aaltonen's
  [OffsetAllocator](https://github.com/sebbbi/OffsetAllocator), so no frame pays for the tidying of others. Refused:
  [VMA](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator), a library in C++; an allocation for each thing, of which a driver may have 4,096 only.
- **One table names every texture and sampler**, by descriptor indexing: set 0 with sampled images at binding 0, those that shaders write at 1, and samplers at 2.
  It is bound once for each buffer of commands, and a texture's place is written while the GPU reads others. Samplers are kept for good, one for all that ask alike.
  Refused for now: `VK_EXT_descriptor_heap`, which DXVK turned off on AMD's Windows driver and on NVIDIA's RTX 50. A change to it is none of the API.
- **What a draw needs beside its root is given as it is recorded**, `pass.give(&[…])`, in memory of the commands that ends with them. Refused: a buffer that the
  program fills in turn for each frame, whose size it has to guess.
- **What fails as commands are recorded is told by their submission**, as in [WebGPU](https://www.w3.org/TR/webgpu/#errors-and-debugging) and Metal:
  memory that is full is all that can, and a `?` at each draw would say nothing more. Once the device refuses a submission it takes no other, as the later ones count on it.
- **Several threads work with one `Device`, and each records `Commands` of its own.** They run on the GPU in the order of the list that is submitted, whichever
  thread was done first. Refused: one recorder that threads share, a lock at every draw.
- **One large pass is recorded by several threads into secondary command buffers**, `commands.draw_pass_in_parts`, and what they draw is in the order of their numbers.
  Refused for Vulkan: a pass that is suspended and goes on in other commands, all of which have to be submitted in one call with nothing between them.
  Metal has only that.
- **A device has all that the library and its shaders may use, or is passed over** (`features.hype`): most of it is in each Vulkan 1.4, and the rest in each GPU
  of a computer. Refused: capabilities that a program asks one by one, by which it runs on some machines only and nobody learns which. A limit is the least that
  1.4 promises, a constant, and more is a panic on every machine.
- **What a common GPU of today lacks is a `GpuFeature`, which `Device.has` tells of**, and to use it on such a device is a panic. Mesa has mesh shaders for Intel's GPUs
  [from generation 12.5 on](https://docs.mesa3d.org/features.html), which its processors have since the end of 2023. Refused: to pass over the devices without, which leaves many a laptop with none; to
  have mesh shaders done by a compute shader there, by which a program is slow and is not told why.
- **A pipeline's `Geometry` is of vertices or of meshes**, an enum, as a topology is of the first alone and a task of the second. Refused: a second kind of pipeline, as
  [wgpu](https://docs.rs/wgpu/latest/wgpu/struct.MeshPipelineDescriptor.html) has it, which repeats all that comes after the corners.
- **Rays are sent by a shader's query, against a `RayMesh` in a `RayScene`**, which Vulkan calls the bottom and the top level. Both are built by `Commands`, in turn
  with all else, and one that changes is built anew. Refused: pipelines for rays with a table of shaders, which Metal has in a form of its own; an update of what
  is there, by which a mesh gets the slower the further it moved; a copy without the room that was left over, whose size the program has to wait for.
- **A scene is made of a slice of `RayInstance`**, as each driver reads other bytes. Refused: instances that a shader writes, which would write them for each
  driver apart.
- **The front of a triangle that a ray meets is where its corners go against the clock**, as in a pass, and a mirror changes nothing of it. Both drivers have it so.
- **The program is 64 submissions ahead at most**, and waits in `submit` past that, so what is recorded and what waits to be freed is bounded.
- **A wrong use is a panic that names the object, and what a program cannot know is an error.** A pipeline of another format than its pass is a
  bug, and a device that is gone is none.
- **Shaders are to be written in Hype**, as [`gpu fn`](../../docs/proposals/gpu-fn.md), so a struct is declared once for both sides. Until then a tool from
  outside makes them. Refused: WGSL, a second language to keep for good; compiled shaders alone, by which nothing holds the two sides to one layout.
- **A `Shader` is one program in the form of each driver**, `ShaderForms`: SPIR-V, and text in Metal's language. A program names it once and never asks which
  system it is on, as with [wgpu](https://docs.rs/wgpu/latest/wgpu/struct.ShaderModuleDescriptorPassthrough.html). `scripts/compile_shaders.py` writes both, from the GLSL
  and the Metal file beside it, until `hype` compiles shaders itself. Refused: one form for a system, which each program picks by `target.os`; a library that
  Apple's `metal` made, a tool that no other system has and Xcode has to fetch. Cost: a Mac compiles the text as the pipeline is made.
- **Its groups are stated beside Metal's text**, as Metal's compiler says no more than how many threads a group has. The script takes them from the SPIR-V.
- **`Shader.new` is `unsafe`**, as a driver takes SPIR-V on trust: one that is not valid may do anything to the process. Refused: a
  validator of our own, as [SPIRV-Tools](https://github.com/KhronosGroup/SPIRV-Tools) has one, for shaders that `hype` is to compile itself.
- **A `GpuData` is written field by field in GLSL's `scalar` layout**, wherever the compiler keeps the fields. One that would end in bytes of no
  field is refused as it is compiled, as C and GLSL put what follows such a struct in different places.
- **y goes up in what a vertex shader gives**, as in Metal and WebGPU, by a viewport from the bottom up.

- **`tests/numbers.py` holds it to what the GPU gives back**, with the validation layer: `numbers` is a program with no window
  that computes, copies and draws, and compares numbers and pixels. The GPU has to have what only some have, as that of CI does. On Windows CI runs it without the layer.
  On ARM CI runs it without rays: Mesa 26.2.4 crashes there in its own shader that builds a scene, with none of ours, and not on x86-64.
  No machine of CI has Metal 4, so on a Mac it is run by hand, with `MTL_DEBUG_LAYER=1`.

## Metal

- **Each method is a field of a struct, by the name of its selector**, and has the function of its own type (`library/platform/src/macos/metal.hype`). The
  selectors are asked for once, as the device is opened.
- **A pass is a buffer of commands of its own.** A list of draws needs a dispatch before the pass that it is found in, which goes in front of that buffer.
- **A list of draws is made by a compute shader**, into an indirect command buffer that the pass runs, as Metal has no draw of as many as the GPU counted.
  Refused: a draw for each that there may be, up to 65,535 to record. Metal's shader validation draws none of them, with a count that the GPU
  reads: the least program in Objective-C is no different there. The validation of its API has nothing to say of it.
- **What the GPU has at hand is one residency set of the queue**, of whole blocks, so no command names what it uses.
- **The table is two buffers**, of textures and of samplers, at 1 and 2 of each shader. A shader reads at 1 what it needs, a `texture2d` or a `texturecube`, by
  a cast of the pointer. The root is at 0, and at 3 the number that GLSL has as `gl_DrawID`.
- **Shaders compute as with Vulkan**, by `MTLMathModeSafe`. By itself Metal's compiler counts on that no number is infinite.
- **The version of Metal's language is stated, 3.2**, as by itself it is that of the SDK that the program's manifest names. For 4.0 the compiler of macOS 27 makes
  mesh shaders wrong with safe math, and for 3.2 and 4.1 right.
- **What rays are sent against is built by a queue of the older kind**, whose commands take turns with those of Metal 4 by an event (`metal_builds.hype`). Metal 4
  builds it for [Apple9](https://developer.apple.com/metal/capabilities/) alone, the M3 and later, and the M1 and M2 send rays too. The driver encodes what is to
  be built as it is submitted: that queue has room for 64 buffers, for which one that is still recorded would wait in vain. Refused: rays from the M3 on; Metal 4's
  own way there, a second one that does the same. Cost: the GPU has nothing else to do while it builds.
- **Commands that failed are told to a function**, and the device is `Lost` from then on, as what they were to write is.

## Swapchain

- **`MAILBOX` where there is one**: `hype.window` draws when the compositor asks for a picture, so nothing is to wait a second time. With
  `FIFO` a driver may wait in the call for a window that nobody sees.
- **`IMMEDIATE` where there is no `MAILBOX` and the desktop composes the window**, which it says by `Surface.is_composed`, and `FIFO` where not. The user's choice. AMD's driver for Windows has no
  `MAILBOX`, and by `FIFO` it waited 49 ms in `vkCreateSwapchainKHR` for a new size, at 32 pictures a second: the right picture was there after 93 ms, and by `IMMEDIATE` after 37. A picture that the
  desktop composes is whole. A window that fills its monitor may go to the screen [past the desktop](https://devblogs.microsoft.com/directx/dxgi-flip-model/), where one
  [may be torn](https://docs.vulkan.org/refpages/latest/refpages/source/VkPresentModeKHR.html). Refused: `IMMEDIATE` there too; `FIFO` alone, as
  [Godot](https://github.com/godotengine/godot/blob/master/drivers/vulkan/rendering_device_driver_vulkan.cpp) falls back to.
- **An earlier chain ends by the fences of `VK_KHR_swapchain_maintenance1`**, which say when the system is done with a picture. AMD's driver for Windows has
  no such fences, and there it is told by a picture that the system gives again: it is done with what was presented before, as in
  [Khronos' sample](https://docs.vulkan.org/samples/latest/samples/api/swapchain_recreation/README.html). While a window is resized none is given again, so each
  fourth new size waits for the GPU there. Refused: no pictures on such a device; the second way on every device, as it is told far later; `vkDeviceWaitIdle`
  at each new size, as [wgpu](https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/vulkan/swapchain/native.rs) does, by which the frame that has the new
  size waits for the one before;
  a guess that some frames later nobody uses it, which nothing [promises](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html).
- **On Windows a new size and its picture are not held together**, as neither the desktop nor the driver does it. Refused: a swapchain of Direct3D in a visual of
  DirectComposition, which does, and by which Vulkan's own is given up.
- **A window with no size gives a picture that nobody sees.** On Windows one that is minimized has none, and may lose it between the size that the program was
  told and the picture, so each program would have to know of it. Refused: an error, or an `Option` from `next`, for a case that a program on Linux never
  meets and so is not tested with, as [wgpu's `SurfaceError`](https://docs.rs/wgpu/latest/wgpu/enum.SurfaceError.html) is.
- **Colors are standard or extended**, `ColorRange`: the second is 16-bit floats, linear, with 1 as white and more than that as brighter, which Metal, Windows and
  `VK_EXT_swapchain_colorspace` all have. Where a desktop has none, the swapchain is standard and says so. Refused: HDR10, by which each shader encodes its
  own output, and blending is wrong.
- **On a Mac the frames are those of a `CAMetalLayer`**, of which the program is two ahead at most. Its color space is stated, as without one the colors are the
  screen's own. A layer that gives no picture within its second gives one that nobody sees, as a window with no size does.
- **`next` goes on and gives nothing, and `picture` lends**, so a picture is not named after its chain has ended. One that a
  program did not present is given again.
- **Commands that draw to a frame are submitted by its `present` alone**: a picture is not to be drawn to once it was given back.
