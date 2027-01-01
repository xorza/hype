# `@sealed` on a struct

A struct that only its own package makes says so, in place of a field that holds nothing:

```
export struct Mesh<V> { private: () }      // today

@sealed
export struct Mesh<V> { }
```

## Why

A struct is built wherever each of its fields is seen. One with no field hides none, so an exported one is built by anyone. Most are meant to be, as a marker like `Flat` or an error like `OutOfMemory`. Five are not, and each has a private field for that alone:

| | What one made by a program would do |
|---|---|
| `Heap` | allocate in a function whose signature does not say so |
| `Mesh`, `SizedMesh` | stand for the output of a mesh that no draw started, or whose size was never said |
| `Group` | stand for memory that no group of threads has |
| `RayQuery` | stand for a ray that was never sent |

They have no field because what they stand for is not in them: the heap is the system's, and the rest is in the GPU. They are exported because a program names them in its signatures.

A `gpu fn` makes no `Group` and no `RayQuery`, [whichever package it is of](../DESIGN.md#functions-for-the-gpu). For those two the field guards the rest of a program.

```
@MeshStage(group: [4, 1, 1], corners: 4, triangles: 2)
gpu fn rectangle(root: Root, _chosen: (), mesh: Mesh<Tint>, thread: Thread) {
    let mesh = mesh.move().sized(4, 2)          // Mesh -> SizedMesh, once
    mesh.set_corner(thread.nth_in_group, …)     // a SizedMesh alone has it
}
```

The draw gives the `Mesh`, and `sized` gives the `SizedMesh`, so no corner is set before their number is known. `SizedMesh()` in a program would step around that.

The field does its work, and is a riddle to who reads it. Reflection lists it too, as one of `Heap.fields`.

## Decisions

- **`@sealed` on a struct: its own package alone builds it, and takes it apart.** It says of a trait that its own package alone gives it to types, so the marker has one border. The user's choice. Rust's [`#[non_exhaustive]`](https://github.com/rust-lang/reference/blob/master/src/attributes/type_system.md) keeps a struct to its crate in the same way.
  - Cost: a private field keeps to a module, and this to a package. Any module of `core` could write `Heap()`. What needs the stricter border keeps its private field.
  - Refused: the module as the border of a struct and the package as that of a trait, two rules for one word.
- **Taking apart is held to it as well**, `let Token() = t` and `let Token(..) = t`, as it is by a private field today. A value that [must be closed](../DESIGN.md#destructors) ends by a pattern, so a program could else end a sealed one with no call.
- **On a struct it stands on an `export struct` that writes no field.** With a private field it would say what the field says. With none but exported ones it would promise nothing, as whoever holds the value sets them. One whose fields a loop makes writes some, though for one type they may come to none.
- **Generic code is held to it as to a private field.** A `v()` for the `v` of `T.variants` builds a struct with no field, so a function that does is an error for a sealed `T` of another package. A trait's default body is held to it [as the impl that takes it is](../DESIGN.md#reflection), so a `@derive` beside a sealed struct may build it.
- Refused: no struct without fields is built outside its module unless a marker says so, as [in Swift](https://github.com/swiftlang/swift-book/blob/main/TSPL.docc/LanguageGuide/AccessControl.md). Thirteen structs of the library would need it, for five that do not.
- Refused: `@non_exhaustive`, which says of an enum that it may gain variants. These five gain nothing.
- Refused: a struct with no body, `export struct Mesh<V>`. It differs from `{ }` by two signs and says nothing of why, and in Rust it is a struct that anyone builds.

The errors:

```
error: `Mesh` is `@sealed`: its own package alone builds one
error: `Mesh` is `@sealed`: its own package alone takes one apart
error: `@sealed` stands on an `export trait`, or on an `export struct` with no field
```

## Plan

1. **The marker on a struct**, in both compilers, with the errors above. Cases: built and taken apart in another package, in another module of its own, by a generic function, by a default body for an impl in each package, one that is `@must_close`, and the marker on a struct that has a field, on one whose fields a loop makes, on one that is not exported and on an enum.
2. **The five structs take it.** The shapes that both compilers hold `Heap`, `Group`, `Mesh` and `RayQuery` to lose the field, and so do the cases that declare their own. Those shapes do not ask for the marker, so a case writes `Heap()` in a program and is refused: without it `core` could lose the seal and nothing would tell. `err_gpu_made` holds a `RayQuery()` in its own package to the error it has today, and a `gpu fn` of another package is told of the seal alone.

`DESIGN.md` gets the rule beside that on building a struct, and its table of markers the new place.
