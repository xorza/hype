# shader

Decisions of what writes a shader from a [`gpu fn`](../../../docs/DESIGN.md#functions-for-the-gpu).

- **It reads the `Hir` and not the `Mir`.** SPIR-V asks of each branch and loop [where its ways meet](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html#StructuredControlFlow), which the blocks of a `Mir` no longer say.
- **Each call is written out in its caller**, as no `gpu fn` leads back to itself. So a reference is a place that the writer knows, and no shader holds one.
  - Cost: a function called twice is written twice. A driver does the same with what it is given.
- **A `return` inside a call leaves one `OpSwitch` around what the call is written as**, and inside a loop a variable says that it has left. SPIR-V has no jump out of several loops.
- **A value that does not change is a word, and a variable is made only for what does**, or for an array that an index reads. So most of what the driver has to find out again is already said.
- **An enum is its tag and then the fields of every variant, each in its own place.**
  - Refused: variants that share bytes, as on the processor, which need a pointer of another type, or a copy bit by bit.
- **What lies in the GPU's memory is laid out as the processor has it**, each place stated, in a struct apart from the one that values of the type are. A `bool` and an enum have no bytes that both sides know, so they are an error there.
- **What an address leads to is declared after the type around it**, by a pointer named before, as a type may lead to itself.
- **What a module declares and what it needs follows from what is written**, so a shader with no `f16` asks no device for one.
- **Its instructions are named in the text of an `@instruction`, and [a table](src/spirv/op.hype) has those the writer knows.** One that is not in it is an error at the function, and is added there. A `?` in a name is the letter of the kind of number that the function gives, `?Min` for `FMin`, `SMin` and `UMin`, so a trait of `hype.gpu` has one `impl` for every number. Two texts are the writer's own: `access`, the place that an index names, and `numbers`, a value as one of another type with the same numbers in the same order, by which a matrix is read as its columns, private in `hype.linear`.
- **The cases are in `tests/cases/spirv/`**, each instruction a line, held to SPIR-V's validator by `cargo gate-tools`, as the shaders of the library's own tests are. What a shader computes, only a GPU says.
