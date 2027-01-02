# shader

Decisions of what writes a shader, in SPIR-V and for Metal, from a [`gpu fn`](../../../docs/DESIGN.md#functions-for-the-gpu).

- **It reads the `Hir` and not the `Mir`.** SPIR-V asks of each branch and loop [where its ways meet](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html#StructuredControlFlow), which the blocks of a `Mir` no longer say.
- **Each call is written out in its caller**, as no `gpu fn` leads back to itself. So a reference is a place that the writer knows, and no shader holds one.
  - Cost: a function called twice is written twice. A driver does the same with what it is given.
- **A `return` inside a call leaves one `OpSwitch` around what the call is written as**, and inside a loop a variable says that it has left. SPIR-V has no jump out of several loops.
- **A value that does not change is a word, and a variable is made only for what does**, or for an array that an index reads. So most of what the driver has to find out again is already said.
- **An enum is its tag and then the fields of every variant, each in its own place.**
  - Refused: variants that share bytes, as on the processor, which need a pointer of another type, or a copy bit by bit.
- **What lies in the GPU's memory is laid out as the processor has it**, each place stated, in a struct apart from the one that values of the type are. A `bool` and an enum have no bytes that both sides know, so they are an error there.
- **An address is its number, and a pointer only where it is indexed.** So a type that leads to itself is declared as any other, and an address may be a constant.
  - Refused: a pointer in every type that holds one. SPIR-V allows it, and AMD's own driver refuses an array of them as one value and runs out of stack at an array of structs that lead back to themselves.
- **What a module declares and what it needs follows from what is written**, so a shader with no `f16` asks no device for one.
- **Its instructions are named in the text of an `@instruction`, and [a table](src/spirv/op.hype) has each that takes values and gives one, and nearly all functions of `GLSL.std.450`.** What is not in it is an error at the function, as is one that only the writer may use. Of what only some GPUs have, it has what `hype.gpu` asks of each that it opens, so no package is given an instruction that its device lacks.
  - Left out: what gives two values or a matrix, as no value of Hype is that, and what reads an image that a shader writes to, which Metal has as another type.
  A `?` in a name is the letter of the kind of number that the function gives, `?Min` for `FMin`, `SMin` and `UMin`, so a trait of `hype.gpu` has one `impl` for every number. Two texts are the writer's own: `access`, the place that an index names, and `numbers`, a value as one of another type with the same numbers in the same order, by which a matrix is read as its columns, private in `hype.linear`.
- **A texture is known by the text of an instruction alone**, `{2d:0:1}`, which has it picked from a table of its type, one variable for each, so a package that wants another instruction of one declares it.
  - Each pick at a number that is not known to be one for all threads is marked `NonUniform`. The module notes of each value whether it is made of constants, of the root and of what a `Read` at such an index leads to. What is marked without need costs a little, and what is not and had to be reads another texture.
- **The query of a ray is a variable of the shader**, one for each call of an instruction that gives one, and the instruction is given it after its own arguments. `{scene:0}` in a text is the scene whose address the first argument is.
- **Metal's text is written from the finished SPIR-V of the shader**, whose blocks say where ways meet, so each is an `if` or a loop again, and from the text for Metal that each `@instruction` states. The tree of the program is walked once, and both forms do the same.
  - Refused: a second writer that reads the `Hir`, or one writer over what both forms have in common. Each would have every rule above twice, or a layer that only these two use.
  - Cost: a shader for a Mac is written in both forms, of which one is thrown away.
- **Each value in it is a line of its own, by the number that it has in SPIR-V**: `v12` of the one is `12` of the other, and a dump of both shows which is which. Metal's compiler makes the same of them as of one long expression.
- **No value is a texture or a sampler in it**: each is written where it is asked for, `reinterpret_cast<constant T12*>(textures)[v8].it`, as the tables there have no type.
- **Two types that are made of the same are one in it**, as Metal lays a struct out as C does. Where the size is no multiple of 4, a value is of another type than what lies in memory, rounded up to one: Metal's compiler reads a table of constants as if its items were. A `static_assert` holds each that an address leads to to the size that the program has it in.
- **It says for itself how its floats are counted**, `fast` by a pragma at its start and `safe` around each operation of a `@precise` function.
- **Nothing is optimized**, as each driver has a compiler of its own. What only the program knows is said to it: what is not written, what may differ in a subgroup, what is set as the pipeline is made. An `&&` of what costs little and cannot go wrong is one operation and no branch.
- **A mesh's counts stand in one place, and so does a task's start of its meshes**, where a driver was seen to fail at two. The program has to have the first so, which [`ways.hype`](src/spirv/ways.hype) finds over the finished blocks, and the writer brings the `return`s of a task together by itself.
- **What only the arguments of a program make wrong is told here**, and by `hype` alone: what goes between two stages, what a color is, how many bytes a group has, what an associated type leads to. Both compilers tell all else.
- **What is built for tests checks itself by the library's functions**, `gpu_check`, `gpu_check_address` and `gpu_check_texture`, called where a place is reached, a number may have no result or a text names a texture. So what becomes of a failure is `hype.gpu`'s to say, and the writer knows only what holds. Nothing is checked within them.
  - What a program writes as a number is not checked where it is right, `all[2]` or `x / 3`.
  - The rules of a conversion are [those of the processor](../sema/src/value/conversion.hype), to the last bit: a fraction is dropped, and a number that rounds to an infinite `f16` does not fit.
- **The cases are in `tests/cases/spirv/`**, each instruction a line, and the text for Metal beside it. `cargo gate-tools` holds them to SPIR-V's validator on Linux and has Metal compile them on a Mac, as it does the shaders of the library's own tests. What a shader computes, only a GPU says.
