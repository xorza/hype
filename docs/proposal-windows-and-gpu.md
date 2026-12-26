# Windows and the GPU

Three packages in `library/`: `hype.platform`, what the systems' libraries declare; `hype.window`, windows and input, as winit; `hype.gpu`, as wgpu.
The facts, the measurements and the probes behind this are [here](research/2026-12-26-windows-and-gpu.md).

**Linux with Wayland and Windows are done, by Vulkan. macOS is a stub that says `NotSupported`**, and [what is next](#what-is-next) says where it begins. What
is built has its decisions in the `AGENTS.md` of its package, which win over this plan where the two differ: [`platform`](../library/platform/AGENTS.md),
[`window`](../library/window/AGENTS.md), [`gpu`](../library/gpu/AGENTS.md).

```text
program ─→ hype.gpu ────→ hype.platform ─→ libvulkan · Metal
   │          ↑ a Surface       ↑
   └─────→ hype.window ─────────┘ ───────→ libwayland, libxkbcommon · AppKit · user32
```

`hype.gpu` and `hype.window` do not know each other: a window gives a `Surface`, a type of `hype.platform`, and the GPU presents to one. A program that
only computes names no window.

## Decided one by one

- **Windows 11, macOS 26 and Wayland, and nothing older.** Refused: X11, Windows 10 and Direct3D.
- **Vulkan 1.4 on Linux and Windows, Metal 4 on macOS**, each the system's own driver. The API is held to both from the first line. Refused: Vulkan
  everywhere by KosmicKrisp, by which each program for macOS ships Mesa's driver, with no mesh shaders and no ray queries; that at first and Metal
  later, by which the API is shaped by one of the two. Cost: a second backend and a second form of shaders.
- **Shaders are written in Hype, in two steps.** At first `hype.gpu` takes SPIR-V and Metal's own form, which a tool from outside makes. Then `hype`
  compiles a part of Hype to both, by a proposal of its own, and a struct is declared once for both sides. Refused: WGSL, a second language to keep for
  good; compiled shaders alone, by which nothing holds the two sides to one layout.
- **The library runs the loop and calls the program**, `Desktop.run(|session, event| …)`, so a window is drawn while it is resized. Refused: the
  program asks for events, by which it stands still on Windows and macOS until the button is up; the windows on a thread of the library's, which macOS
  has only as the first one, where `main` runs.
- **The GPU is asked by addresses and indices, and its passes are ordered by default.** A buffer is reached by its address and length, a texture by its
  index in one table, and a draw is given one struct, as in [No Graphics API](https://www.sebastianaaltonen.com/blog/no-graphics-api). Each pass waits
  for the one before it unless the program says that the two may overlap, so nothing is tracked and no barrier is forgotten. Wrong use of the API is an
  error that names the object, and safe code never breaks the memory of the CPU. Refused: WebGPU's bind groups and its tracking of each resource, 55,000
  lines in `wgpu-core` with the validation; each barrier written by hand, as `NoGraphicsAPI` has it, where one that is missing shows on some GPUs only.
  Cost: an overlap that nobody asked for is lost, and a wrong word for one is a wrong picture that no check promises to find. What the order by
  default costs is [measured](research/2026-12-26-gpu-order-measured.md): some 4 µs a pass.

## Mine, to be refused

### Packages

- **One `hype.platform`, with a module for each library of a system.** The `Surface` needs a home that both others name, and a program lists one name for
  `allow_unsafe`. Refused: a package for each system, as every package is checked on every machine anyway. Cost: a program that only computes checks the
  windows' declarations too, 20 µs each.
- **It declares what is used and no more.** All of Vulkan would add some 40 ms to every check, and all of Win32 far more.
- **A generator writes the declarations of Vulkan and Wayland** from their XML, for a list of names, and what it wrote is committed. Those of Win32 and
  Apple are written by hand, as Apple's headers may not be passed on and say nothing of what is safe. In CI a C program on each system holds the size and the
  offsets of every struct to the system's headers.
- **`std` keeps its own declarations**, as it cannot depend on a package above it.

### Windows

- **The effect `Desktop` is of the first thread alone**: its operations take `&mut self`, so no other thread and no task uses it, which AppKit needs. All
  that a program does with windows goes through the `&mut Session` its closure is given, as the compiler refuses `Desktop` inside its own operation.
- **Other threads wake the loop by a `Waker`**, and hand over what they have by a `Channel`. The loop holds the thread of `main`; tasks go on beside it.
- **libwayland and libxkbcommon are called**, and the protocol is not written anew: Vulkan takes libwayland's own pointers. All events come through one
  function by `wl_proxy_add_dispatcher`.
- **What a compositor lacks is told**: with no `xdg_wm_base` the program gets an error, and with no `pointer-warp` a capability says so.
- **First**: several windows, keyboard, pointer, touch, text input, cursors, the clipboard, monitors and scale. Later: dropping files, dialogs, menus,
  gamepads, accessibility.

### GPU

- **libvulkan is opened as the program runs**, by `dlopen` and `LoadLibraryW`, so a machine without it gives an error. Declared by `extern`, the
  system would not start the program.
- **Descriptor indexing, which Vulkan 1.4 always has, holds the table of textures.** Refused for now: `VK_EXT_descriptor_heap`, which DXVK turned off on AMD's
  Windows driver and on NVIDIA's RTX 50. The backend can change to it with no change of the API.
- **A `Device` and a `Window` are `@must_close`. A buffer and a texture end by themselves**, as a value of an arena does: they give their memory back to
  the device, which uses it again once the GPU is done with it. So they need no effect as they end.
- **The effect `Gpu` is made for sharing.** Opening a device, submitting and waiting use it. Making a buffer or a texture and recording commands are
  plain code.
- **Several threads work with one `Device`**, which is `Sync`: each makes what it needs and records `Commands` of its own, by `Threads.each`. They run on
  the GPU in the order of the list that is submitted, whichever thread was done first, and the order by default holds from one to the next. Refused:
  one recorder that threads share, a lock at every draw.
- **What a window shows is presented from the loop's closure**, on the first thread, as macOS ties a frame to the resize there.
- **One queue at first.** Work of its own beside the drawing, on a queue for compute or copies, comes where there is a device that has one to test it on.

## What the compiler lacks

- **An executable for macOS says it was built for macOS 12**, `MACOS_VERSION` in `compiler/hype/link/src/macho.hype`, by which AppKit picks old behavior, and it
  runs on systems with no Metal 4. A program needs to say 26.
- **No file can be put into a program as it is compiled**, so shaders are arrays that `library/gpu/compile_shaders.py` writes.
- **Shaders in Hype** need a target of their own.

## What is next

The numbers are those of the first plan, by which its commits and reports name them.

### What macOS begins with

- **`hype.window`**: `library/window/src/windows.hype` is the trait `Windows`, all that a system does for a session. `system.hype` picks the system,
  in `connect` and in `Alarm`, by which another thread wakes the loop. A folder `macos/`
  stands beside `linux/` and `win32/`, each of its files under `@when(target.os == …) module`.
- **`hype.platform`**: a variant of `SystemSurface` in `surface.hype` for what the system presents to, and a folder of the system's declarations.
- **The shared part does not change for one system alone.** Where the trait or an event does not fit, the change is made for all of them, with its
  reason.
- **What a system has not is a `Feature`**, or an `Option`, which the API says. A program never asks which system it is on.
- **Finished means** that `examples/triangle` turns, is resized without old or stretched frames and closes; that `tests/window/events` tells of the
  same input by the same events as on Linux; that the tests of the packages pass; and that `hype check` is clean for each of the other systems, by
  `--target`.
- **`tests/window/compositor.py` is of Wayland, and `desktop.py` of Windows.** macOS needs a way of its own to have its windows opened, sized and given
  input by a program, in CI too.

### 3. Windows

- **CI**: a job runs `tests/platform/layouts.py` and `tests/window/desktop.py` without the triangle. A driver for the GPU's half is
  [to be decided](ISSUES.md#decide).

### 4. macOS

- **`hype.window` over AppKit**, by `objc_msgSend`, declared once for each signature, each in a module of its own, and classes by `objc_getClass`. All
  of it is on the first thread. While a window is resized a frame is presented [within the window's own
  transaction](https://thume.ca/2019/06/19/glitchless-metal-window-resizing/).
- **`hype.gpu` over Metal 4 is a second backend.** Today the package calls Vulkan from `device`, `commands`, `draw_pass`, `swapchain`, `texture`,
  `memory`, `table`, `sampler`, `pipeline`, `compute_pipeline`, `recorder` and `features`. So the first step parts what a program sees from what calls the driver,
  with Vulkan alone and no change of behavior, in a commit of its own. `ranges`, `tickets`, `data` and `format`'s enum are of no driver.
- **`Shader` takes Metal's own form too**, beside `Shader.spirv`. The shaders of `examples/triangle` and `tests/gpu` are GLSL, and need that form as
  well.
- **The executable says macOS 26**, by the manifest.
- **After it the API of both packages is looked at again**, against both drivers, and may change.

### 6. What is left of `hype.gpu`

Mesh shaders, ray queries, and a second queue for compute or copies. It waits for a GPU that has them.

### 7. Shaders in Hype

By a proposal of its own, which may start at any time.

### How it is checked

- **The gate** of the [harness](../tests/harness/AGENTS.md#verification) for every change, on the system it is made on. CI runs it on Linux, macOS and
  Windows.
- **The job `graphics` of CI is of Linux alone**, with Mesa's software driver and the validation layer: windows by `tests/window/compositor.py`, and
  the GPU by `tests/gpu`. Whether CI's machines for macOS have Metal 4, and those for Windows any Vulkan, is not known yet.
- **`tests/gpu` compares exact values**, so it asks only for what each GPU gives alike: some filter 8 bits a channel in steps of 8 bits, and halves
  are in 16-bit floats for that.

## Changed

- **`Desktop.run(|session, event| …)` is two calls**, `Desktop.run(heap, |session| …)` and `session.run(|session, event| …)`: a window and a swapchain are
  `@must_close`, and between the two is the block that closes them. The library runs the loop still.

## Decisions

Taken as the batches were done. Each is in the `AGENTS.md` of its package with what was refused. Those that a reader of this plan would ask about:

- **A `Surface` is counted, and outlives its window**, so a swapchain that is closed late calls nothing that is gone.
- **The window has the pace, and the swapchain waits for nothing**: `MAILBOX`, and a draw for each
  [`wl_surface.frame`](https://wayland.app/protocols/wayland#wl_surface:request:frame).
- **An earlier swapchain ends by its present fences**, of
  [`VK_KHR_swapchain_maintenance1`](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html), with which no resize waits for the GPU. AMD's
  driver for Windows has none, and there it ends once a later picture was given again.
- **The loop on Windows waits for messages and for a timer of the compositor's next picture**, and tells the program from within the window function
  while the person resizes. A window is [cloaked](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute) until its
  first picture.
- **Text is composed on Windows by [`imm32`](https://learn.microsoft.com/en-us/windows/win32/intl/input-method-manager)**, and not by the Text
  Services Framework, some thirty interfaces of COM. It is not tried with a method of input yet, as the machine at hand has none.
- **`windowed = true` in the manifest of `hype.window`** has Windows open no console for any program with that package, by its
  [console allocation policy](https://learn.microsoft.com/en-us/windows/console/console-allocation-policy).
- **A minimized window gives a picture that nobody sees**, and no error.
- **On Windows the last picture is seen in a new size for a moment**, unstretched, as the desktop and the driver do not hold the two together. Read off the
  screen of a remote session with AMD's driver, the right one was there 30 to 95 ms after the size, at 32 pictures a second; a screen of the machine's own
  was not looked at. What holds them together is a swapchain of Direct3D in a visual of DirectComposition, by which Vulkan's own is given up.
- **On GNOME the package draws the title bar itself**, dark and with no title in it, as letters take a rasterizer that there is none of. Refused:
  [libdecor](https://gitlab.freedesktop.org/libdecor/libdecor), which brings GTK into the program.
- **What draws, computes and copies runs in turn, and `overlap` is the word that it need not**, for all three alike.
- **One large pass is recorded into secondary command buffers**, and not into one that is suspended and
  [resumed](https://docs.vulkan.org/refpages/latest/refpages/source/VkRenderingFlagBits.html), which has to be submitted together.
- **Memory comes in blocks of 64 MiB, divided by an [offset allocator](https://github.com/sebbbi/OffsetAllocator)** in Hype, so no dependency is added.
- **HDR is linear 16-bit floats**, which all three systems take. Refused:
  [HDR10](https://docs.vulkan.org/refpages/latest/refpages/source/VkColorSpaceKHR.html), which each shader has to encode.
- **A device without the features that shaders may use is passed over**, and there are no capabilities to ask.
- **Shaders are arrays in a `.hype` file** that a script writes by `glslc`, until the language can put a file into a program.
- **Proposed, as nothing is installed by a batch**: `vulkan-validation-layers`, `vulkan-swrast` and `weston` on a developer's machine, with which it
  runs what CI runs.
