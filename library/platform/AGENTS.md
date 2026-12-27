# `hype.platform`

What the systems' libraries declare of windows and of the GPU, for `hype.window` and `hype.gpu`, which stand on it and do not know each other. Facts and
sources are [here](../../docs/research/2026-12-26-windows-and-gpu.md). A program uses none of its modules: it lists `hype.platform` in its
`allow_unsafe`, and that is all.

`vulkan` is of Linux and Windows. `linux/` is libwayland, its protocols, the kernel's devices of input and its sockets, and how a library is opened as the program runs, and `windows/` the same of
Windows. `macos/` is Metal, AppKit and what stands below them, and how their objects are called. A Mac has no Vulkan of its own, and `Loader.open` gives `NotSupported` there.

- **One package, with a module for each library of a system**, as both others need a type that a window is presented by, and a program lists one name for
  `allow_unsafe`. Refused: a package for each system, as every package is checked on every machine anyway. Cost: a program that only computes on the GPU
  checks Wayland too, some 20 µs a declaration.
- **It declares what is used and no more.** All of Vulkan would add [some 40 ms](../../docs/research/2026-12-26-windows-and-gpu.md#what-large-bindings-cost-a-check)
  to every check.
- **`scripts/vulkan.py` and `scripts/wayland.py` write the declarations from the XML of Khronos and of Wayland**, for the names they list, and what they wrote is committed,
  as [windows-bindgen](https://raw.githubusercontent.com/microsoft/windows-rs/master/crates/libs/bindgen/readme.md) says to do. Refused: written by hand,
  as a wrong offset shows as a wrong picture; written as the program is built, a download each build waits on.
- **Vulkan keeps its own names, of fields too**, so what its specification says of one is found by a search.
- **A field has a default where Vulkan lets it be zero**, and one that has to be given is an error to leave out. `sType` is always the struct's own.
- **A handle is a struct of its own, a flag and an enum's value are numbers**: an image is never given for its view, and what is joined by `|` needs no
  operator for each type.
- **`tests/declared.py` holds each struct to C's headers**, by `layouts.py`, its size and where each field is, in CI: a C program says it, and `layouts` prints what is declared. Refused: the same in the gate, which
  would need the headers on every machine.
- **Vulkan is opened as the program runs**, so a machine without it gives an error. Declared by `extern`, the system would not start the program. On Windows
  it is taken from the system's folder alone, where each driver has it, so none that lies beside the program is run in its place. libwayland
  is declared: a program that opens windows does nothing without it, and one that does not never loads it.
- **An event of Wayland is a variant of one enum, whichever object it is of**, as libwayland gives them all to one function by
  `wl_proxy_add_dispatcher`. Refused: a struct of functions for each interface, as C has, each of which casts its own pointer.
- **Win32 is written by hand, by the names of its headers**, a module for each library: what is used is little, and its metadata, from which
  `windows-rs` is written, is a file of its own to keep. A handle is an `isize`, a number of which the lower half counts.
- **GameInput's declarations are written from its [header](https://www.nuget.org/packages/Microsoft.GameInput)**, which is under the MIT license, kept in `LICENSE-GameInput`. A function of one of its tables that is not used is a number there,
  for its place. Nothing holds them to the header, which is in no SDK of a system, but that `desktop.py` of [`hype.window`](../window/AGENTS.md) calls most of them.
- **A method of macOS is a field of a struct**, by the name of its selector with a `_` for each `:`, and has the type of its own function, by which
  `objc_msgSend` is to be called. So each is declared once, as Vulkan's commands are. There `declared.py` runs `methods.py`, which asks the frameworks for the types of each, and of each method that AppKit calls,
  as a call with others would go wrong with no word of it.
  Refused: a macro or a call of any types, by which a wrong one shows as it runs.
- **A class of the program's own is made as it runs**, by `NewClass`, with the types of each method in a text for the runtime. `methods.py` holds the text, the function behind
  it and the system's own declaration to each other.
- **`std` keeps its own declarations**, as it cannot depend on a package above it.
