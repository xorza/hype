# `hype.linear`

Vectors of 2 to 4 numbers, matrices of 3 and 4, and turns, for graphics, games and simulations. [`examples/cube`](../../examples/cube/src/main.hype) draws by it.
Matrices of any size, and solving with them, are another library, for other programs.

`parts.hype` is what the three vectors and a quaternion have in common, once, by their fields. Each other file has the type it is named after.

- **One type for each length, generic over its number, `f32` where none is named.** So `Vec3` is what graphics has, `Vec3[f64]` a place in a large world and `Vec2[i32]`
  one on a screen. Refused: [glam's](https://github.com/bitshifter/glam-rs/blob/main/ARCHITECTURE.md) forty types, `DVec3` and `IVec3` among them. Its reason,
  that the storage differs, is not there here: a vector has one. Cost: a literal alone says its number, `Vec3(x: 1.0_f32, y: 0.0, z: 0.0)`, as an expression takes no
  [default of a type parameter](../../docs/DESIGN.md).
- **A module for each type, `use linear.vec3.Vec3`**, as a name has one home.
- **A vector is plain fields, and a matrix holds its columns as `Simd`.** A product of two matrices takes
  [5 ns so and 16 to 19 by fields](../../docs/research/2026-12-26-args-math-images-desktop.md#what-a-matrix-costs). Refused: a vector as `Simd`, which gains nothing there,
  hides `v.x`, and makes 16 bytes of 12; a second type beside `Vec3`, as glam's `Vec3A`, which each program has to choose between.
- **Products go by `mul_add`**, faster and rounded once, and it is the same number on every system.
- **`cross`, and so a determinant and an inverse, is made of `a * b - c * d` as [Kahan](https://people.eecs.berkeley.edu/~wkahan/Qdrtcs.pdf) computes it**, right to the last digits where the
  two products are close. Refused: the plain difference, all of whose digits may be wrong. Cost: twice the operations, some 80 ns for the inverse of a `Mat4`.
- **`length` and `normalized` are right for each vector that `T` holds**, also where a square is too large or too small for it: the plain sum is taken where nothing was lost, and else the parts are
  divided by the largest first, as in [`hypot`](https://en.cppreference.com/w/c/numeric/math/hypot).
- **Columns, and a vector stands at the right: `clip * view * model * point`**, as in GLSL and Metal.
- **Right-handed, y up, looking along −z**, as [glTF](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#coordinate-system-and-units), and **a projection for `hype.gpu` alone**: y up, depth 0 to 1.
  Refused: one for each handedness and graphics API, which glam had to move into a module of its own.
- **Depth is 1 at the near plane and 0 at the far one, and `Perspective` has no far plane.** Floats are densest near 0, which
  [evens out](https://developer.nvidia.com/content/depth-precision-visualized) what the division by the distance takes. So a program clears to 0 and compares by `Greater`. Cost: it
  surprises who expects 1 far away.
- **What makes a matrix of several numbers is a struct with a `matrix()`**: `Placement`, `View`, `Perspective` and `Orthographic`, as a call has no names for its arguments and a field may have a default.
  Refused: `Mat4.perspective(1.0, 1.6, 0.1)`, of which nobody reads which is which. The two projections are of `f32`, as the GPU takes no other.
- **`normalized`, `inverse`, `View.matrix` and `Quat.between` give an `Option`**, None where there is no answer: a length of 0 or one that is not finite, a determinant of 0. Refused: a NaN, which shows as a
  missing picture far from its cause; three functions for the three wishes, as glam has. `Quat.about` panics for an axis with no direction, as it is written in the program.
- **`Quat.between` of two opposite directions is a half turn** about an axis at right angles to them, one of many that are all right. Refused: `None`, for which each caller would write the same.
- **`*` of two vectors is part by part**, as in GLSL, and the other products have names. A number stands at the right, `v * 2.0`: the left one would need an `impl` for each kind of number.
- **`v.xy()`, `v.xyz()` and `v.with_z(z)`.** Refused: each of the 340 orders of up to four letters.
- **An angle is in radians**, as those of `sin`.
- **`hype.gpu` depends on it and gives each type its `GpuData`**, as an impl stands with its trait or its type: a `Mat3` is 36 bytes there. Refused: `linear` depending on the GPU.
