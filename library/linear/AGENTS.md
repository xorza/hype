# `hype.linear`

Vectors of 2 to 4 numbers, matrices of 3 and 4, and turns, for graphics, games and simulations. [`examples/cube`](../../examples/cube/src/main.hype) draws by it. Matrices of any size, and solving with them, are another library, for other programs.

- **One type for each length, generic over its number, `f32` where none is named.** So `Vec3` is what graphics has, `Vec3<f64>` a place in a large world and `Vec2<i32>` one on a screen. Its reason, that the storage differs, is not there here: a vector has one.
  - Refused: [glam's](https://github.com/bitshifter/glam-rs/blob/main/ARCHITECTURE.md) forty types, `DVec3` and `IVec3` among them.
  - Cost: a literal alone says its number, `Vec3(x: 1.0_f32, y: 0.0, z: 0.0)`, as an expression takes no [default of a type parameter](../../docs/DESIGN.md).
- **A vector is plain fields, and a matrix holds its columns as `Simd`.** A product of two matrices takes [5 ns so and 16 to 19 by fields](../../docs/research/2026-12-26-args-math-images-desktop.md#what-a-matrix-costs).
  - Refused: a vector as `Simd`, which gains nothing there, hides `v.x`, and makes 16 bytes of 12.
- **Products go by `mul_add`**, faster and rounded once, and it is the same number on every system.
- **`cross`, and so a determinant and an inverse, is made of `a * b - c * d` as [Kahan](https://people.eecs.berkeley.edu/~wkahan/Qdrtcs.pdf) computes it**, right to the last digits where the two products are close.
  - Cost: twice the operations, some 80 ns for the inverse of a `Mat4`.
- **`length` and `normalized` are right for each vector that `T` holds**, also where a square is too large or too small for it: the plain sum is taken where nothing was lost, and else the parts are divided by the largest first, as in [`hypot`](https://en.cppreference.com/w/c/numeric/math/hypot).
- **Columns, and a vector stands at the right: `clip * view * model * point`**, as in GLSL and Metal.
- **Right-handed, y up, looking along −z**, as [glTF](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#coordinate-system-and-units), and **a projection for `hype.gpu` alone**: y up, depth 0 to 1.
- **Depth is 1 at the near plane and 0 at the far one, and `Perspective` has no far plane.** Floats are densest near 0, which [evens out](https://developer.nvidia.com/content/depth-precision-visualized) what the division by the distance takes. So a program clears to 0 and compares by `Greater`.
  - Cost: it surprises who expects 1 far away.
- **What makes a matrix of several numbers is a struct with a `matrix()`**: `Placement`, `View`, `Perspective` and `Orthographic`, as a call has no names for its arguments and a field may have a default. The two projections are of `f32`, as the GPU takes no other.
  - Refused: `Mat4.perspective(1.0, 1.6, 0.1)`, of which nobody reads which is which.
- **`normalized`, `inverse`, `View.matrix` and `Quat.between` give an `Option`**, None where there is no answer: a length of 0 or one that is not finite, a determinant of 0. `Quat.about` panics for an axis with no direction, as it is written in the program.
- **`Quat.between` of two opposite directions is a half turn** about an axis at right angles to them, one of many that are all right.
- **`*` of two vectors is part by part**, as in GLSL, and the other products have names. A number stands at the right, `v * 2.0`.
- **Each order of the parts is a function**, `v.zyx()`, `v.xx()`, and `v.with_xy(…)` gives a vector with some of them set, made by a [loop](../../docs/DESIGN.md#reflection) over the fields. The 31,000 lines of GLSL of two engines do so in some 2,850 places.
  - Refused: `v.zyx` with no parentheses, a field that both compilers would know by a trait. `v.rgb()`, a second spelling of each.
  - Cost: what is changed is named twice, `color = color.with_xyz(color.xyz() * light)`.
- **`Vec3.of(x, y, z)` stands beside `Vec3(x:, y:, z:)`**, as everybody knows the order, and those engines write it 1,730 times.
- **A number may stand at the right of `+` and `-` too**, `v + 1.0`, which is each part with it.
  - Refused: `2.0 * v`, for which an `impl` for `f32` was tried: a literal at the left was still taken for a vector.
- **An angle is in radians**, as those of `sin`.
- **`hype.gpu` depends on it and gives each type its `GpuData`**, as an impl stands with its trait or its type: a `Mat3` is 48 bytes there, its fields.
