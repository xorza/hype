# Vectors that shaders miss

Every order of a vector's parts as a method, made by a loop that any package may write, and a short way to make a vector.

## Why

Counted in 31,000 lines of GLSL, the shaders of [Godot](https://github.com/godotengine/godot) at `b729a56` and [Filament](https://github.com/google/filament) at `5c17d00`:

| | Uses | In Hype today |
|---|---:|---|
| a vector of several values, `vec3(a, b, c)` | 1,730 | `Vec3(x: a, y: b, z: c)` |
| its first parts, `v.xyz` | 2,049 | `v.xyz()`, `v.xy()`, but a `Vec4` has no `xy()` |
| a later run, `v.zw` | 191 | none |
| another order or a part twice, `v.zyx` | 133 | none |
| several parts written, `color.rgb *= x` | about 480, 96% of them `xyz` or `xy` | none |

**A package cannot make functions by a loop**, as it makes the fields of a struct, though "generating methods" is a [goal](../DESIGN.md#goals). Each order would be written by hand, 523 of them, and again for the GPU.

## What it looks like

```
let flat = v.xz()
let back = v.zyx()
color = color.with_xyz(color.xyz() * light)          // color.rgb *= light
let paint = Vec3.of(0.55, 0.55, 0.55) + out_of * 0.45
```

These are there on both sides.

## Functions made by a loop

```
impl<T: Part> Vec4<T> {
    comptime for a in Self.fields {
        comptime for b in Self.fields {
            /// The two parts in this order.
            export fn ${a.name}${b.name}(self: Self) -> Vec2<T> {
                Vec2(x: self.${a.name}, y: self.${b.name})
            }

            comptime if a.name != b.name {
                /// It with the two parts set.
                export fn with_${a.name}${b.name}(self: Self, by: Vec2<T>) -> Self {
                    mut made = self
                    made.${a.name} = by.x
                    made.${b.name} = by.y
                    made
                }
            }
        }
    }
}
```

A shader's are made the same way, in the traits that `hype.gpu` has:

```
export trait GpuVec4 {
    type Number: Part

    comptime for a in Vec4.fields {
        comptime for b in Vec4.fields {
            gpu fn ${a.name}${b.name}(self: Self) -> Vec2<Self.Number> {
                Vec2(x: self.${a.name}, y: self.${b.name})
            }
        }
    }
}
```

The same form names a field, where it is declared, given a value and reached:

```
struct Tracked<T> {
    comptime for f in T.fields {
        ${f.name}: f.type,
        ${f.name}_changed: bool,
    }
}

impl<T> Tracked<T> {
    fn settle(self: &mut Self) {
        comptime for f in T.fields { self.${f.name}_changed = false }
    }
}
```

## Decisions

**The name**

- **A name that is put together has `${ }` in it, and no quotes**: `${a.name}${b.name}`, `with_${f.name}`. In the braces stands the `name` of a field or a variant, around them the letters of a name, and the pieces touch. So no function has a name that could not be written, as `fn "func name"()` would, and a plain name has one spelling. The user's choice. Rust's unstable [`${concat(…)}`](https://github.com/rust-lang/rust/blob/main/src/doc/unstable-book/src/language-features/macro-metavar-expr-concat.md) is close.
  - Refused: a text in quotes, which looks as if any text were a name. `fn (a.name + b.name)()`, which needs a sum of texts and two pairs of parentheses. `fn <a.name>()`, which reads as a generic function with no name. [Nim's](https://github.com/nim-lang/Nim/blob/devel/doc/manual.md#identifier-construction) backticks, which elsewhere allow any name.
  - Cost: a search for `zyx` does not find where it is declared. An editor does.
- **It stands wherever the name of a field or of a method does**, and is the one form there: in a struct, in its value and after a dot. The user's choice. `f.name:` is an error that shows it, and `x.field<f.name>()` goes, so a `field` is a method like any other. A made field is reached as it is declared. As [C++26's](https://isocpp.org/files/papers/P2996R13.html) `x.[:member:]`.
  - `x.${f.name}` is what `x.hp` is, for who may see it, for what it lends and moves, and for a call: `x.${f.name}()` is a method's.
  - Refused: `x.field<${f.name}_changed>()`, by which a name is declared in one form and read in another.
  - `f.name` alone stays the text, and what takes a value keeps its `< >`: `f.attr<Range>()`.
- **No type gets its name so.** What a `use` names has to be there before a loop runs. A type is built by a generic struct and named by a [binding](../DESIGN.md#names-for-types), as today: `comptime TrackedPlayer = Tracked<Player>`.
  - Refused: `comptime Point = struct { … }`, as Zig has it, a second way to declare a struct.
- **An editor finds a made field where its name is put together, and renames none**, as the name follows from what the pieces name. In the braces it finds and offers nothing, as for every loop over `T.fields`, whose body is checked in its instances alone.
- **A name that comes out as a keyword is an error**, as such a field could not be read by its plain name. `Ok` and `Some` are names after a dot, and a table of the variants of a `Result` has them.

**The loop**

- **`comptime for` and `comptime if` stand in an `impl` of a type and in a `trait`, and hold functions alone.** An impl of a trait takes neither, as what it declares is the trait's to say and the trait's default bodies are enough, and an effect none.
- **The names are made once the headers of the `impl` blocks are read, and before any function is looked up.** What `Self` is stands in the header, which may name the type by a [binding](../DESIGN.md#names-for-types). Which functions there are hangs on no argument of a type.
  - Refused: names made when one is first looked up. What an editor lists and which two clash would hang on what was asked before.
  - Refused: the text written out and read again, as by Crystal's macros. An error would be at a line that nobody wrote.
- **So a loop goes through the fields of a struct that writes them, or the variants of an enum**, `Self.fields` or those of a type it names, `Vec4.fields`. A `T.fields`, or those of a struct that is made by a loop, are an error that says why.
- **A loop in a body takes the fields of a named type as well**, where it takes those of a type parameter alone today.
- **A definition made so is known by its place in the text and the fields its loops stood at**, as many have one place. Its package keeps them in a run after those that are written, so what is [kept of a check](../../compiler/hype/driver/AGENTS.md) finds each again by its place.
- **A condition there compares names**, with `==` and `!=`, joined by `&&` and `||`, as nothing is computed yet. Any other is an error that says so. What hangs on the build, as on `test` or `target.os`, is [`@when`](../DESIGN.md#code-under-a-condition) before the function, in an `impl` of a type alone, as today.
- **A function made so is as any other**: checked, kept and called as if it were written, and named `Vec4.zyx` in an error, with a note at the loop. One in a trait is checked for each type that takes it, as a [default that reflects](../DESIGN.md#reflection) is: `self.${a.name}` asks what `Self` holds, though `a` is of another type.
- **Two of one name are an error** that shows both places and which names made them, and so is one that is also written. The loops of one block take 10,000 turns at most, as those of a body.
- **Completion lists what is written first**, as a `Vec4` has 372 made ones. A made function is not renamed in an editor.

**The vectors**

- **Functions, and no `v.zyx` without parentheses.** The user's choice: a loop serves every package. Such a field would be known to both compilers by a trait, and would be written to directly.
  - Cost: a write names its vector twice, `color = color.with_xyz(…)`.
- **The GPU's stay in the traits of `hype.gpu`**, with one `use` in a file of shaders. Refused: `gpu fn`s in `hype.linear`. It would have to say `has_unsafe`, so each program with a vector would [list it](../DESIGN.md#unsafe-code), and a type [declares one function of a name](../DESIGN.md#syntax).
- **No names for colors**, `v.rgb()`: a second spelling of each.
- **`Vec3.of(x, y, z)` stands beside `Vec3(x:, y:, z:)`**, on both sides. The user's choice: it is the most frequent of all, and everybody knows the order.
- **`filled`, `v + 1.0` and `v - 1.0` are there on both sides**, with `+=` and `-=`. `2.0 * v` stays an error, [as decided](../../library/linear/AGENTS.md): with an `impl` for `f32`, a literal at the left was still taken for a vector.

## Measured

By the functions written out in a library, 481 for each side, and an empty program that uses it:

| | `hype check` | C compiler |
|---|---:|---:|
| without them | 62 ms | 62 ms |
| with them | 62 ms | 75 ms |

`hype` had the library's check kept from the run before, and the C compiler keeps none.

A loop that makes 484 functions is no slower than the same written out. By the check of a program whose text is new each time, the median of 31:

| | `hype check` | C compiler |
|---|---:|---:|
| without them | 23.0 ms | 23.3 ms |
| made by a loop | 25.7 ms | 27.5 ms |
| written out | 27.1 ms | 28.9 ms |

## Plan

1. **The vectors on both sides.** The `xy`, `xyz` written by hand go, and the examples use what is new.

The rules of the vectors go into the `AGENTS.md` of both libraries.

## Changed

- **The functions** are there but for what gives two values, as `IAddCarry`, or a matrix, and for `ImageRead`, as the images that a shader writes to are another type in Metal. `packing` names `core.float` for what it has the names of, and the slopes are in a module of their own, `gpu_slope`.

- **The loops that make functions** take less than a body's: a bound of a function so made names no `f.type`, as it is read before the fields are, a condition compares names alone, and a marker on the function is one for all that the loop makes and knows none of its names.

## Found

- **The compiler in Hype holds a bound and an effect of a function to who sees the function alone**, where the types of its signature, and the C compiler, go by who sees it and its owner. A `pub fn` of a private struct that names a private trait in a bound is refused by one compiler and taken by the other (`audience_of` in `resolve/traits/bounds.hype`).
- **The C compiler does not know the arguments of a trait above**: in a default of `trait Above: Of<i32>`, `self.more(1)` of `fn more(self: &Self, by: T)` asks for the type of the number, and the compiler in Hype takes it.
