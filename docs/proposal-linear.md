# Vectors and matrices

A package `hype.linear`: vectors of 2 to 4 numbers, matrices of 3 and 4, and rotations, for graphics, games and simulations. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

Not in it: matrices of any size, and solving with them. That is another library, for other programs, and waits for one.

## What it looks like

```
use linear.{Mat4, Quat, Vec3}

let eye = Vec3(x: 0.0, y: 2.0, z: 5.0)
let view = Mat4.looking_at(eye, Vec3.ZERO, up: Vec3.Y) else { return }
let model = Mat4.placed(at: Vec3(x: 1.0, y: 0.0, z: 0.0), turned: Quat.about(Vec3.Y, angle), scaled: Vec3.ONE)
let root = Root(clip: Mat4.perspective(fov_y: 1.0, aspect: 1.6, near: 0.1) * view * model)
```

## The library

```
@derive(Copy, Eq, Show)
export struct Vec3[T = f32] { export x: T, export y: T, export z: T }           // Vec2 and Vec4 alike
export struct Quat[T = f32] { export x: T, export y: T, export z: T, export w: T }
/// By columns, each of which `Simd` holds. Of 64 bytes.
export struct Mat4[T: FloatPart = f32] { x: Simd[T, 4], y: Simd[T, 4], z: Simd[T, 4], w: Simd[T, 4] }
export struct Mat3[T: FloatPart = f32] { x: Simd[T, 4], y: Simd[T, 4], z: Simd[T, 4] }
```

| Of | What there is |
|---|---|
| a vector | `ZERO`, `ONE`, `X`, `Y`, `Z`; `+ - * /` part by part and `*` and `/` by a number, `-v`; `dot`, `min`, `max`, `abs`; `v.xy()`, `v.xyz()`, `v.with_z(z)`; `Vec3.from_each(places)` between kinds of numbers |
| one of floats | `length`, `length_squared`, `distance`, `normalized`, `lerp`, `floor`, `round`, `cross` of a `Vec3` |
| `Quat` | `ONE`, `about(axis, angle)`, `between(from, to)`, `*`, `q.turn(v)`, `conjugate`, `slerp`, `normalized` |
| `Mat4` | `ONE`, `of_columns`, `column(at)`, `placed`, `looking_at`, `perspective`, `orthographic`, `*`, `m.point(v)`, `m.direction(v)`, `transposed`, `determinant`, `inverse` |
| `Mat3` | `ONE`, `of_columns`, `column(at)`, `of(quat)`, `*`, `transposed`, `determinant`, `inverse` |

## Decided

- **One type for each length, generic over its number, `f32` where none is named.** So `Vec3` is what graphics has, `Vec3[f64]` a place in a large world and `Vec2[i32]` one on a screen. Refused:
  [glam's](https://github.com/bitshifter/glam-rs/blob/main/ARCHITECTURE.md) forty types, `DVec3` and `IVec3` among them. Its reason, that the storage differs, is not there here: a vector has one.
- **Other than a number, `T` is an error as the program is compiled**, by the check that `Simd` has of its count.
- **A vector is plain fields, and a matrix holds its columns as `Simd`.** A product of two matrices takes [4.9 ns so and 16 to 19 by fields](research/2026-12-26-args-math-images-desktop.md#what-a-matrix-costs), and a plain `Vec3` goes through
  one in 1.2 ns. Refused: a vector as `Simd`, which gains nothing there, hides `v.x`, and makes 16 bytes of 12; a second type beside `Vec3`, as glam's `Vec3A`, which each program has to choose between.
- **Products of matrices go by `mul_add`**, faster and rounded once, so the numbers are the same on every system.
- **Columns, and a vector stands at the right: `clip * view * model * point`**, as in GLSL and Metal.
- **Right-handed, y up, looking along −z**, as glTF, and **a projection for `hype.gpu` alone**: y up, depth 0 to 1. Refused: one for each handedness and graphics API, which glam had to move into a module of its own.
- **Depth is 1 at the near plane and 0 at the far one, and `perspective` has no far plane.** Floats are densest near 0, which evens out what the division by the distance takes. So a program clears to 0 and compares by `Greater`,
  and the documentation of `perspective` says so. Cost: it surprises who expects 1 far away.
- **`normalized`, `inverse`, `looking_at` and `between` give an `Option`**, None where there is no answer: a length of 0 or one that is not finite, a determinant of 0. Refused: a NaN, which shows as a missing picture far from its cause; three functions for the
  three wishes, as glam has.
- **An angle is in radians**, as those of [`sin`](DESIGN.md#numbers).
- **`*` of two vectors is part by part**, as in GLSL, and the other products have names.
- **`v.xy()` and few others.** Refused: each of the 340 orders of up to four letters.
- **`hype.gpu` depends on it and gives each type its `GpuData`**, as an impl stands with its trait or its type: a `Mat3` is 36 bytes there, as in the `scalar` layout. Refused: `linear` depending on the GPU.

## The plan

1. **Vectors**, for all kinds of numbers. Tests by numbers worked out by hand, and an error for `Vec3[&Str]` in `tests/check`.
2. **Matrices**, with a bench of each product held to the numbers above. `inverse` by exact cases, and by `@cases` that `m * m.inverse()` is `ONE` within a bound that the test derives from the determinant.
3. **Rotations**, each held to the matrix of the same turn.
4. **`GpuData`**, and the triangle of `examples/` becomes a cube that turns, with a depth buffer: a case of `tests/gpu` holds a projected corner to its pixel.
