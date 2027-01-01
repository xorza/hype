# Metal

- **Each method is a field of a struct, by the name of its selector**, and has the function of its own type (`library/platform/src/macos/metal.hype`). The selectors are asked for once, as the device is opened.
- **A pass is a buffer of commands of its own.** A list of draws needs a dispatch before the pass that it is found in, which goes in front of that buffer.
- **A list of draws is made by a compute shader**, into an indirect command buffer that the pass runs, as Metal has no draw of as many as the GPU counted. It is the one shader that is no `gpu fn`, as nothing in SPIR-V writes such a buffer. Metal's shader validation draws none of them, with a count that the GPU reads: the least program in Objective-C is no different there. The validation of its API has nothing to say of it.
- **What the GPU has at hand is one residency set of the queue**, of whole blocks, so no command names what it uses.
- **The table is two buffers**, of textures and of samplers, at 1 and 2 of each shader. A shader reads at 1 what it needs, a `texture2d` or a `texturecube`, by a cast of the pointer. The root is at 0, and at 3 which draw of its list it is for.
- **How floats are counted is for the text of a shader to say**, by a pragma, and no option of its library is set. What writes a list of draws has none.
- **The version of Metal's language is stated, 3.2**, as by itself it is that of the SDK that the program's manifest names. For 4.0 the compiler of macOS 27 makes mesh shaders wrong with safe math, and for 3.2 and 4.1 right.
- **What rays are sent against is built by a queue of the older kind**, whose commands take turns with those of Metal 4 by an event (`metal_builds.hype`). Metal 4 builds it for [Apple9](https://developer.apple.com/metal/capabilities/) alone, the M3 and later, and the M1 and M2 send rays too. The driver encodes what is to be built as it is submitted: that queue has room for 64 buffers, for which one that is still recorded would wait in vain.
  - Cost: the GPU has nothing else to do while it builds.
- **Commands that failed are told to a function**, and the device is `Lost` from then on, as what they were to write is.
