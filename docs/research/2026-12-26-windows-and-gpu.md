# Windows and the GPU: what the systems have, and what Hype can call today

2026-12-26, at `b7d0f43e`. Programs were built by the compiler in Hype and run on x86-64 Linux with a high-end NVIDIA laptop GPU.
Nothing here was run on macOS or on Windows.

## What Hype calls today

Small programs in a folder of their own, each of a package that declares what it calls.

| Program | Result |
| --- | --- |
| Loads Vulkan's functions by `vkGetInstanceProcAddr`, makes an instance of 1.4, lists the devices | Both found, the GPU and Mesa's software one |
| Connects to Wayland, takes every event through one `extern fn` by `wl_proxy_add_dispatcher` | 67 globals named |
| Two declarations of `objc_msgSend` with other signatures, each in a module of its own | Builds for macOS |
| A table of `@layout(c)` structs that point to each other and to texts, as a `comptime` value | Right as the program runs |
| A plain loop that holds the thread of `main`, as the `next` of `Tasks.each`, while four tasks sleep | All four end |
| An operation `run` of an effect, given a closure that uses that effect | Refused by the compiler, as `DESIGN.md` has it |
| The same with a closure that is given a `&mut Session` in its place | Runs |
| `Threads.each` over four lists of commands, which share a device that holds a raw pointer; no GPU in it | Each list whole, and in its order |

- **A function's address is given its type by a read through a cast pointer**, as `std` does for a signal's handler.
- **`Some(&x)` is no `Option[*T]`**: a structure's optional pointer needs a `let p: *T = &x` before it.
- **`OBJC_CLASS_$_NSWindow` cannot be declared**, as a name holds no `$`. `objc_getClass` gives the same class.

## What large bindings cost a check

The least of three runs of `hype check`. An entry is a struct of six fields, a function and a constant, each documented.

| Entries | Text | Time |
| --- | --- | --- |
| 0 | | 0.196 s |
| 2,000 | 0.74 MB | 0.237 s |
| 10,000 | 3.74 MB | 0.405 s |

That is some 20 µs an entry, at every check of every program that names the package. All of Vulkan has 879 commands and 1,779 structs and unions, so
it would cost some 40 ms. The `windows-sys` crate has 334,000 lines and `objc2-app-kit` 117,000.

## How large the like is in Rust

Lines of the released crates, comments and tests among them.

| Part | Lines |
| --- | --- |
| `winit` 0.30.13, Linux with X11 | 17,861 |
| `winit`, Windows | 9,625 |
| `winit`, macOS | 6,494 |
| `wgpu-hal` 31.0.1, Vulkan | 17,489 |
| `wgpu-hal`, Metal | 10,248 |
| `wgpu-core` 31.0.1, validation and tracking | 54,630 |
| `naga` 31.0.1, WGSL to SPIR-V and MSL with its checks | 69,148 |
| `gpu-allocator` 0.28.0 | 4,987 |

## Vulkan

- **[1.4](https://docs.vulkan.org/features/latest/features/proposals/VK_VERSION_1_4.html) requires** what a small modern API is made of: push descriptors,
  scalar layouts, `maintenance5` and `6`, and from earlier versions addresses of buffers, dynamic rendering, `synchronization2`, timeline semaphores and
  descriptor indexing.
- **[`VK_EXT_descriptor_heap`](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_descriptor_heap.html) is not ready to be required.** DXVK
  [turned it off](https://github.com/doitsujin/dxvk/releases) on AMD's Windows driver in 3.2, and on NVIDIA's RTX 50 in 3.2.1, where the GPU hung. Mesa's
  [list](https://raw.githubusercontent.com/chaotic-cx/mesa-mirror/main/docs/features.txt) has it for AMD and Intel. A `KHR` form was
  [aimed at the end of 2026](https://www.khronos.org/developers/linkto/state-of-vulkan-updates-tools-and-developer-resources-SIGG26-slides).
- **`vkCreateWaylandSurfaceKHR` takes the `wl_display` and the `wl_surface`** [of libwayland](https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_wayland_surface.html).
  So a program that presents by Vulkan has that library, whoever speaks the protocol.
- **On Windows** there are [reports](https://forums.developer.nvidia.com/t/windows-fifo-swapchain-shows-stale-frames-on-resize-two-symptoms-with-a-minimal-repro-rtx-3070-610-88-and-621-14/388729)
  of old frames shown while a window is resized.

## Vulkan on macOS

- **KosmicKrisp, Mesa's driver on Metal 4, [passed the tests of Vulkan 1.4](https://khronos.org/blog/from-portability-to-conformance-a-new-chapter-for-layered-vulkan-on-apple)**
  in September 2026. Khronos recommends it for macOS 26 on Apple silicon, and has given up MoltenVK.
- **A program ships it**: [LunarG](https://www.lunarg.com/the-state-of-vulkan-on-apple-oct-2026/) says to put the loader, the driver and its JSON into
  the application's bundle.
- **It has no mesh shaders, no ray queries and no descriptor heap** in Mesa's list. No comparison with native Metal was found.

## Metal 4

- **[Every Apple silicon Mac has it](https://developer.apple.com/metal/capabilities/)**, from the M1 on, with argument tables, command allocators and barriers.
- **It has the form of today's Vulkan**: addresses of buffers, textures by an index, barriers between stages, and memory made resident by the program.
  [`NoGraphicsAPI`](https://github.com/sebbbi/NoGraphicsAPI) has one small API over both, and
  [names what differs](https://raw.githubusercontent.com/sebbbi/NoGraphicsAPI/master/docs/metal-support.md): the bytes of a texture's descriptor are not
  written by the program, and mesh draws whose count the GPU writes need an M3.
- **Its shaders are text that the system compiles as the program runs, or a `metallib`** that Apple's own tools make.

## Shaders in the language of the program

- **[rust-gpu](https://github.com/rust-gpu/rust-gpu)** compiles Rust to SPIR-V by a backend of rustc.
- **[Zig](https://alichraghi.github.io/blog/zig-gpu)**'s own SPIR-V backend passed about half of the language's behavior tests for Vulkan 1.2. The type of a
  texture was [added to the language](https://codeberg.org/ziglang/zig/issues/35461) in June 2026.
- **[SDL's GPU API](https://wiki.libsdl.org/SDL3/SDL_GPUShaderFormat)** takes each backend's own form and has no language.

## Wayland

Versions as [wayland.app](https://wayland.app/protocols/xdg-decoration-unstable-v1) lists them.

| Protocol | GNOME 51 | KDE 6.7 | Sway 1.11 | COSMIC 1.11 |
| --- | --- | --- | --- | --- |
| `xdg-decoration` | no | 2 | 1 | 1 |
| `fractional-scale` | 1 | 1 | 1 | 1 |
| `cursor-shape` | 2 | 2 | 1 | 2 |
| `text-input` 3 | 2 | 2 | 1 | 1 |
| `pointer-warp` | 1 | 1 | no | 1 |

So on GNOME a program draws its own title bar and borders, or has `libdecor` do it.

## Who runs the loop

- **winit warns against a loop of the program's own**: of [`pump_events`](https://docs.rs/winit/0.31.0-beta.2/winit/event_loop/pump_events/trait.EventLoopExtPumpEvents.html)
  it says "You almost certainly shouldn't use this API", as some events have to be answered before the system goes on, and macOS wants a frame drawn
  within its own callback while a window is resized.
- **Windows runs [a loop of its own](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-entersizemove) while a window is moved or resized**, so
  the program's does not go on until the button is up.
- **SDL 3 [added callbacks](https://wiki.libsdl.org/SDL3/README-main-functions)** beside its `SDL_PollEvent`, as some systems own the loop.
- **A Metal frame that keeps up with the window's edge** is [presented within the window's own transaction](https://thume.ca/2019/06/19/glitchless-metal-window-resizing/).

## Bindings elsewhere

- **[windows-bindgen](https://raw.githubusercontent.com/microsoft/windows-rs/master/crates/libs/bindgen/readme.md)** writes the names it is asked for and
  what they need, and says to commit what it wrote.
- **[objc2](https://raw.githubusercontent.com/madsmtm/objc2/main/crates/header-translator/README.md)** reads the headers of Xcode, which it does not
  redistribute, and has by hand what headers do not say: "C headers have no way to describe which methods are safe".

## What finds a mistake on the GPU

- **WebGPU [does not tell of a read past the end](https://www.w3.org/TR/webgpu/)**: an implementation may give another value of the buffer or zeros, or
  leave out part of the draw. What it tells of is wrong use of the API, with the object's name.
- **`wgpu` [puts the bounds checks into the shader](https://docs.rs/wgpu/latest/wgpu/struct.ShaderRuntimeChecks.html)** where the driver has none, and
  reports nothing either.
- **Vulkan's validation has a check of [what a shader reaches](https://raw.githubusercontent.com/KhronosGroup/Vulkan-ValidationLayers/main/docs/gpu_validation.md)**,
  off by default, and one of [missing barriers](https://raw.githubusercontent.com/KhronosGroup/Vulkan-ValidationLayers/main/docs/syncval_usage.md), which
  "does not support precise tracking of descriptors accessed by the shader". Neither page says what it sees of a buffer reached by its address.
