# `hype.gpu`

The GPU, by the system's own driver: Vulkan 1.4 on Linux and Windows, Metal 4 on macOS. [`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program, and [`examples/cube`](../../examples/cube/src/main.hype) one with a picture of depths.

- **Vulkan 1.4 on Linux and Windows and Metal 4 on macOS 26, each by the system's own driver**, and nothing older.
  - Refused: Vulkan everywhere by [KosmicKrisp](https://docs.mesa3d.org/drivers/kosmickrisp.html), by which each program for macOS ships Mesa's driver, with no mesh shaders and no ray queries.
  - Cost: a second backend and a second form of shaders.
- **The GPU is asked by addresses and indices**: a buffer by its address and length, a texture by its index in one table, and a draw is given one struct, as in [No Graphics API](https://www.sebastianaaltonen.com/blog/no-graphics-api).
  - Refused: WebGPU's bind groups and its tracking of each resource, 55,000 lines in `wgpu-core` with the validation; each barrier written by hand, where one that is missing shows on some GPUs only.
  - Cost: a wrong `overlap` is a wrong picture that no check promises to find.
- **A driver is asked by `dyn Driver`, and what it has made is a number of a type of its own**, a `ViewHandle` or a `PipelineHandle`. What goes by the system can't be a field's type, as a name is declared once, whatever its condition. A call goes through one more table, some nanoseconds beside the driver's own.
- **The effect `Gpu` is what asks a device or waits for one**: to open it, to submit, to present. Making a pipeline and recording commands are plain code, so a function that records has no effect in its signature.
- **A pass is a closure**, `commands.draw_pass(&targets, |pass| …)`, so it has an end where the closure has one.
- **Each pass, dispatch and copy waits for all before it**, by one barrier over all memory, in the commands of others submitted before it too. `commands.overlap(|commands| …)` is the program's word that what it records there may run at once. The order costs some [4 µs](../../docs/research/2026-12-26-gpu-order-measured.md) a time, which shows where hundreds of small dispatches could have run together and nowhere else.
- **There is one queue**, by which the order above is all there is. What a shader reads of the other queue, nobody could check, and each image would be shared by both, which costs AMD's their compression. Work of many frames is submitted in parts.
  - Refused: a second one for compute or copies, which had nothing done sooner on three GPUs, none of them discrete, and [did not free a pass](../../docs/research/2026-12-26-gpu-order-measured.md#a-second-queue) of the long dispatch beside it.
- **An image is in the layout `GENERAL` all its life**, but for the moment it is shown, so no use of a texture has to say what the last one was. A new one is made so by a *prelude*, commands of the device's own that go before all that is submitted next: a texture is made on any thread, with no commands at hand.
- **A `Device` is `@must_close`, and a buffer and a texture end by themselves**: they give their memory back to the device, so they need no effect as they end. The GPU may still use one as the program lets go of it, so its end is at no one place of the program, and lists hold them.
  - A handle of the driver stays `Copy`, as each command that is recorded names it, and a must-close one would make its owner must-close too. What holds it to an owner is the order: the owner is made first, and the handle goes straight into it.
- **What is let go of waits by tickets** (`tickets.hype`): a buffer is reached by its address, so nobody knows which commands name it, but only those begun before it was let go of can.
- **Memory is taken from the driver in blocks of 64 MiB**, by the kind of memory and apart for buffers and images, and what is larger than half of one has its own. A place in a block is found and given back in constant time (`ranges.hype`), by Sebastian Aaltonen's [OffsetAllocator](https://github.com/sebbbi/OffsetAllocator), so no frame pays for the tidying of others.
- **One table names every texture and sampler**, by descriptor indexing: set 0 with sampled images at binding 0, those that shaders write at 1, and samplers at 2. It is bound once for each buffer of commands, and a texture's place is written while the GPU reads others. Samplers are kept for good, one for all that ask alike. A change to it is none of the API.
  - Refused: `VK_EXT_descriptor_heap`, which DXVK turned off on AMD's Windows driver and on NVIDIA's RTX 50.
- **What a draw needs beside its root is given as it is recorded**, `pass.give(&[…])`, in memory of the commands that ends with them.
- **What fails as commands are recorded is told by their submission**, as in [WebGPU](https://www.w3.org/TR/webgpu/#errors-and-debugging) and Metal: memory that is full is all that can, and a `?` at each draw would say nothing more. Once the device refuses a submission it takes no other, as the later ones count on it.
- **Several threads work with one `Device`, and each records `Commands` of its own.** They run on the GPU in the order of the list that is submitted, whichever thread was done first.
- **What is recorded does not hold its device**, which stands beside it: a struct has one lifetime for its references, so a `DrawPass` could not lend a recording that has one.
- **One large pass is recorded by several threads into secondary command buffers**, `commands.draw_pass_in_parts`, and what they draw is in the order of their numbers. Metal has only that.
  - Refused: a pass that is suspended and goes on in other commands, all of which have to be submitted in one call with nothing between them.
- **A device has all that the library and its shaders may use, or is passed over** (`features.hype`): most of it is in each Vulkan 1.4, and the rest in each GPU of a computer. A limit is the least that 1.4 promises, a constant, and more is a panic on every machine.
- **What a common GPU of today lacks is a `GpuFeature`, which `Device.has` tells of**, and to use it on such a device is a panic. Mesa has mesh shaders for Intel's GPUs [from generation 12.5 on](https://docs.mesa3d.org/features.html), which its processors have since the end of 2023.
- **A pipeline's `Geometry` is of vertices or of meshes**, an enum, as a topology is of the first alone.
- **A `MeshGeometry` is made of a mesh alone, which takes nothing, or of a task and a mesh that takes what it gives**, and keeps neither's type. So no mesh reads what no task gave.
- **A `DrawPipeline<R>` keeps of its shaders' types the root alone**, which a draw gives. That the corners give what the pixels take is settled as the pipeline is made, and a driver is handed a `Shader` for each stage, which knows no type.
- **Each draw names its pipeline**, `pass.draw(&pipeline, &root, …)`, as a dispatch does. So its root is the one that the shaders read, and no draw is without a pipeline. The driver is told of it only where it is another than the last.
  - Refused: `pass.set_pipeline`, as WebGPU has it. The type of the root would be lost between the two calls.
- **The colors that a shader gives are those of the pictures**, as many and of the same kind of numbers, or the pipeline is a panic: Vulkan leaves the rest undefined. `Colors` says what they are. A `Vec4` has it, and a struct of several derives `GpuColors`.
- **Rays are sent by a shader's query, against a `RayMesh` in a `RayScene`**, which Vulkan calls the bottom and the top level. Both are built by `Commands`, in turn with all else, and one that changes is built anew.
- **A shader asks a scene in one of three ways**: `nearest` and `is_met` for what most want, and `trace` for the `RayQuery` that is gone through step by step. By the first two a triangle of a mesh whose `hits` are `Asked` counts as any other, as nobody is there to be asked.
  - A scene's address that leads to none is not found by a test. Passed over, the ray would never begin, and what is asked of it after that is not defined.
- **On a Mac a scene's address leads to 8 bytes that hold its id**, a buffer of its own that the driver makes beside it, as Metal's language makes no scene of a number.
- **A scene is made of a slice of `RayInstance`**, as each driver reads other bytes.
- **The front of a triangle that a ray meets is where its corners go against the clock**, as in a pass, and a mirror changes nothing of it. Both drivers have it so.
- **The program is 64 submissions ahead at most**, and waits in `submit` past that, so what is recorded and what waits to be freed is bounded.
- **A wrong use is a panic that names the object, and what a program cannot know is an error.** A pipeline of another format than its pass is a bug, and a device that is gone is none.
- **Shaders are written in Hype**, as [`gpu fn`](../../docs/DESIGN.md#functions-for-the-gpu), so a struct is declared once for both sides.
- **What a shader has of a texture says its shape and its numbers**: `Texture2d<u32>`, `TextureCube`, `DepthTexture2d`. `Texture.as_2d` and its like give one, and panic where the texture is another or holds other numbers, so what the GPU would read wrong without a word is told of by the program.
  - Refused: one type of number for all, as GLSL's table has it, by which the shader picks the shape.
- **An `Image2d` is written to and never read.** No shader states its format, for which the device has to have `shaderStorageImageWriteWithoutFormat`. To be read it is a `Texture2d`.
  - Refused: the format as a type argument, as a shader would be made for each.
- **A sampler reads floats alone**: whole numbers are not blended, and are there by `load`.
- **`gather` is four functions**, `gather_x` to `gather_w`, as [Vulkan wants the part as a constant](https://github.com/KhronosGroup/SPIRV-Tools/blob/main/source/val/validate_image.cpp), which the value of a parameter is not.
- **The compiler writes each shader in the form that a driver takes**, `ShaderForms`: SPIR-V, or text in Metal's language, with how many threads a group has, which Metal's compiler does not say. No program makes one, as a driver takes it on trust: one that is not valid may do anything to the process.
  - Cost: a Mac compiles the text as the pipeline is made.
- **A mesh is sized by giving it away**: `Mesh` is no `Copy`, and `sized` gives the `SizedMesh` that has corners and triangles.
  - Refused: `set_counts` beside the others, by which a second call, or a corner before it, is undefined.
- **Neither a mesh nor a task takes a `Subgroup`**, which Vulkan promises to a dispatch alone.
- **What a shader does with a vector is in traits here**, `GpuVec3` and its like, whose names are those of [`hype.linear`](../linear/AGENTS.md), each order of the parts among them, so an expression reads alike on both sides.
  - Refused: `gpu fn`s in `hype.linear`, which would have to say `has_unsafe`, so each program with a vector would [list it](../../docs/DESIGN.md#unsafe-code), and a type declares one function of a name.
- **How many groups there are and where a thread stands are arrays**, `Array<u32, 3>`, and no `Vec3<u32>`, as the compiler fills and reads them and knows no type of `hype.linear`.
- **`Read<T>` is an address that nothing writes to while the shader runs**, by the program's word, `address.read_only()`. A driver may then keep what it read: a loop took 1.4 ms in place of 3.5 [on one GPU](../../docs/research/2026-12-26-gpu-rules-measured.md).
- **`wait` is for a `Group` and `wait_for_memory` for all else too**: two functions, as SPIR-V wants the choice as a constant, which the value of a parameter is not.
- **`wait_to_read` takes a `Group` and an index that has to be the same for its threads**, and no `&`: one to a thread's own variable would be called the same and not be it.
- **What a player sets is a `Fixed<C>`**, given as the pipeline is made, so the driver compiles with it. What decides the shape of the code is a value parameter.
- **`f16` is a `GpuFeature` to ask for**: Vulkan 1.4 leaves it open, and the [milestone of 2024](https://github.com/KhronosGroup/Vulkan-Docs/blob/main/appendices/roadmap/Roadmap-2024.adoc) has it.
- **What only a GPU computes of a number or a vector is a function of a trait here**, as `GpuFloat` and `GpuVector`. A vector's number is an associated type of it, as a parameter of the trait would not be found from its one `impl`.
- **Where a byte lies there is for the type alone to say**: `GpuValue` is `@sealed`, and the `GpuData` that a struct derives writes its fields and states no layout. So no program can have a shader read another place than it wrote.
  - Cost: a `Mat3` has 48 bytes there, as its columns are of four numbers on the processor.
- **A `GpuData` is written field by field as C lays a struct out**, wherever the compiler keeps the fields, with 0 in the bytes of no field, so equal values are equal bytes.
- **A `GpuAtomic` has the operations of `core`'s `Atomic` under their names**, each relaxed, which is all that Metal has, and `add` wraps.
- **A shader that takes what the device lacks is a panic as its pipeline is made**, by the capabilities that its SPIR-V starts with, as a driver need not tell of it.
- **What is set of a shader goes into its pipeline as 16 words**, with 3 after them for [its checks](#checks), all given to each, as a driver passes over a number that the shader does not have. It costs [what a number in the code does](../../docs/research/2027-01-01-gpu-fn-measured.md#what-is-set-as-the-pipeline-is-made).
- **A device answers all that a `Subgroup` asks, or it is not opened**, though Vulkan promises none of it: [the profile of 2022](https://docs.vulkan.org/spec/latest/appendices/roadmap.html) has them all, and a feature to ask for would be one that nobody lacks.
- **y goes up in what a vertex shader gives**, as in Metal and WebGPU, by a viewport from the bottom up.
- **`tests/numbers.py` holds it to what the GPU gives back**, with the validation of each system: `numbers` is a program with no window that computes, copies and draws, and compares numbers and pixels, and each test of `checked` has a shader that does what it may not. The GPU has to have what only some have, as that of CI does. On Windows CI runs it without the layer. On ARM CI runs it without rays: Mesa 26.2.4 crashes there in its own shader that builds a scene, with none of ours, and not on x86-64. No machine of CI has Metal 4, so on a Mac it is run by hand.

## Checks

What a shader checks [as tests run](../../docs/DESIGN.md#functions-for-the-gpu) is written by the compiler, which calls the `gpu fn`s of `gpu_checks.hype` for each.

- **An address is held to the buffer that it leads to**: `checks.hype` knows where each `Buffer` and each `give` lies, and the item has to be in the same one as the address it is counted from. So a buffer that is gone is found, and one that lies next to it in a block of 64 MiB, which no driver's tool tells apart.
  - Cost: an address that leads into the middle of a buffer is held to all of it.
- **The number of a texture or a sampler is held to the table**: `checks.hype` knows which places of it hold a texture, and which of them one that is written. An instruction at a wrong one is passed over and gives zeros, as the table has nothing that could stand in for each shape.
  - A texture of another shape at a place that is taken again is not found.
- **A device that runs tests lets the shaders of corners write**, `vertexPipelineStoresAndAtomics`, as they write the record too. No other program asks for it, and one that lacks it opens no device in a test.
- **The first check that fails is told of**, by one record that the first thread to swap its first word writes. The program looks at it in `Gpu.wait`, in the next `Gpu.submit` and as the device closes.
- **A corner or a triangle that is not there is passed over in a mesh**, which has no spare one.
- **The thread goes on in a place that is there**: in spare memory behind an address, at the first item of an array or a `Group`, and with a number that has a result. One that ended would leave its group waiting at a barrier, which is not defined.
  - Refused: a read that gives 0 and a write that is left out, as each use of a place would stand in a branch of its own.
  - Cost: a loop may then never end, and the driver ends the device. The record is looked at then too, though Vulkan does not promise what it holds.
- **Where the record lies is a constant of the pipeline**, and no part of the root, which a program may fill to its last byte.
- **Each submission of a test waits for the one before.** So what is known changes while nothing reads it, and a buffer that was let go of is gone for what is submitted after it each time, and not by luck.
  - Cost: what goes wrong only where two submissions overlap shows in no test.
- **A program that shows its bug only as it runs has the driver's tools**: `gpuav_enable` and `gpuav_buffer_address_oob` of Khronos' [validation layer](https://github.com/KhronosGroup/Vulkan-ValidationLayers/blob/main/docs/gpu_validation.md), and Metal's [Shader Validation](https://developer.apple.com/documentation/xcode/validating-your-apps-metal-shader-usage).

## Swapchain

- **`MAILBOX` where there is one**: `hype.window` draws when the compositor asks for a picture, so nothing is to wait a second time. With `FIFO` a driver may wait in the call for a window that nobody sees.
- **`IMMEDIATE` where there is no `MAILBOX` and the desktop composes the window**, which it says by `Surface.is_composed`, and `FIFO` where not. The user's choice. AMD's driver for Windows has no `MAILBOX`, and by `FIFO` it waited 49 ms in `vkCreateSwapchainKHR` for a new size, at 32 pictures a second: the right picture was there after 93 ms, and by `IMMEDIATE` after 37. A picture that the desktop composes is whole. A window that fills its monitor may go to the screen [past the desktop](https://devblogs.microsoft.com/directx/dxgi-flip-model/), where one [may be torn](https://docs.vulkan.org/refpages/latest/refpages/source/VkPresentModeKHR.html).
- **An earlier chain ends by the fences of `VK_KHR_swapchain_maintenance1`**, which say when the system is done with a picture. AMD's driver for Windows has no such fences, and there it is told by a picture that the system gives again: it is done with what was presented before, as in [Khronos' sample](https://docs.vulkan.org/samples/latest/samples/api/swapchain_recreation/README.html). While a window is resized none is given again, so each fourth new size waits for the GPU there.
- **On Windows a new size and its picture are not held together**, as neither the desktop nor the driver does it.
  - Refused: a swapchain of Direct3D in a visual of DirectComposition, which does, and by which Vulkan's own is given up.
- **A window with no size gives a picture that nobody sees.** On Windows one that is minimized has none, and may lose it between the size that the program was told and the picture, so each program would have to know of it.
- **Colors are standard or extended**, `ColorRange`: the second is 16-bit floats, linear, with 1 as white and more than that as brighter, which Metal, Windows and `VK_EXT_swapchain_colorspace` all have. Where a desktop has none, the swapchain is standard and says so.
- **On a Mac the frames are those of a `CAMetalLayer`**, of which the program is two ahead at most. Its color space is stated, as without one the colors are the screen's own. A layer that gives no picture within its second gives one that nobody sees, as a window with no size does.
- **`next` goes on and gives nothing, and `picture` lends**, so a picture is not named after its chain has ended. One that a program did not present is given again.
- **Commands that draw to a frame are submitted by its `present` alone**: a picture is not to be drawn to once it was given back. The device numbers the frames of all its windows, so a window refuses those of another.
