# Arrays of several dimensions

```
let board: Array<u8, (2, 3)> = [[1, 2, 3], [4, 5, 6]]      // 2 rows of 3
board[(1, 2)]                                              // 6, as `board[1][2]`
board[1]                                                   // a row, an `Array<u8, 3>`

mut heights = Grid.filled(heap, [height, width], 0.0_f32)? // sizes known as the program runs
heights[(y, x)] += 1.0
let column = heights.view().column(x)                      // copies nothing
```

The rules of the array are in [`DESIGN.md`](../DESIGN.md#syntax), "An array of several dimensions is an array of arrays". The grid is decided here.

## Why

`Array<Array<u8, 3>, 2>` is there, with its literals, its loops and every trait. But its sizes read from the inside out, and it has no columns and no parts. Where the sizes are known only as the program runs, as of a picture, a program keeps a `Vec` and computes `y * width + x` by hand, where a wrong `x` reads the next row and nothing tells.

## Decisions on the array

- **The short form is the nested type and no other.** Both compilers read it so where a type is resolved, and nothing behind that knows of it. What is there for the nested one holds: `==`, `Ord`, `Hash`, `Show`, a copy, `for` over the rows.
- **An array of arrays is always shown in the short form**, in an error, a hint of the editor and `T.name`. Both may be written, as two tables of 256 are no table of 2 by 256.
- **`a[(y, x)]` is read as `a[y][x]` on an array and on a slice of arrays**, with a check for each index. Fewer indices than sizes give a row, and more are an error, also where the values have an `Index` of their own. An index there is a `usize` and no range: a part is a view's.
- **`Array<u8, (2, 3)>.filled(…)` takes a row**, as the nested one does: `.filled(Array.filled(0))`.
  - Refused: the value of a cell there, by which the short form is another type than the long one.

## The grid

In `std`: `grid.hype`, `grid/view.hype` and `grid/view_mut.hype`. `RANK` is how many dimensions there are.

It asks the system for nothing and few programs need it, so by [`DESIGN.md`](../DESIGN.md#packages), "`core` is small", it is not in `core`. The array of several dimensions is the language's, and every program has it.

```
@derive(Eq, Hash, Show)
export struct Grid<T, RANK: usize, A: Alloc = Heap> { values: Vec<T, A>, sizes: Array<usize, RANK> }

@derive(Copy)
export struct GridView<T, RANK: usize> { values: &[T], start: usize, sizes: Array<usize, RANK>, steps: Array<usize, RANK> }

export struct GridViewMut<T, RANK: usize> { values: &mut [T], start: usize, sizes: Array<usize, RANK>, steps: Array<usize, RANK> }

impl<T, RANK: usize, A: Alloc> Grid<T, RANK, A> {
    export fn of(sizes: Array<usize, RANK>, values: Vec<T, A>) -> Self    // a panic where their count is another
    export fn sizes(self: &Self) -> Array<usize, RANK>
    export fn get(self: &Self, at: Array<usize, RANK>) -> Option<&T>
    export fn as_slice(self: &Self) -> &[T]
    export fn as_mut_slice(self: &mut Self) -> &mut [T]
    export fn into_values(self: Self) -> Vec<T, A>
    export fn view(self: &Self) -> GridView<T, RANK>
    export fn view_mut(self: &mut Self) -> GridViewMut<T, RANK>
}

impl<T: Copy, RANK: usize, A: Alloc> Grid<T, RANK, A> {
    export fn filled(alloc: A, sizes: Array<usize, RANK>, value: T) -> Result<Self, OutOfMemory>
}
```

| On | Functions beside `sizes()` and `[(y, x)]` |
|---|---|
| each view | `part(ranges)`, `swapped(a, b)` for two axes |
| `GridView` | `get(at)`, `iter()` over the values, `cells()` over `(at:, value:)` |
| `GridViewMut` | `view()`, `iter_mut()`, `fill(value)`, `copy_from(view)` of the same sizes |
| a view of 1 | `[x]`, as a list in parentheses holds two numbers or more |
| a view of 2 | `row(y)`, `column(x)`, `transposed()`; `GridView` alone `rows()`, `columns()` and `GridView.of_rows(&board)` |
| a view of 3 | `layer(z)`; `GridView` alone `layers()` and `GridView.of_layers(&cube)` |

- **A view has a step for each axis**, so a row, a column, a part and a transposed grid are views and copy nothing, as [`mdspan`](https://en.cppreference.com/w/cpp/container/mdspan) and [`ndarray`](https://docs.rs/ndarray/latest/ndarray/struct.ArrayBase.html).
- **What makes a view of another takes it by value**, `self: Self`, so calls follow one another: `g.view().transposed().row(1)`. Of a `GridViewMut` the first is then given away, so no two of one grid are there at a time.
  - Refused, until a program needs it: several mutable views at once, whose slices overlap where they are columns. Rows for several threads are cut from `as_mut_slice()`.
- **An array becomes a view by `GridView.of_rows`**, which takes a slice of arrays, so it takes a `Vec` of them too.
  - Refused: a trait with a `view()` that arrays and `Grid` have, by which each use of it takes a `use`.
- **Each index is checked against its own size**, so an `x` past the row is a panic and not the next row.
- **An index of two and of three is written out, by a `comptime if RANK == 2`, and a loop takes the others.** A sum over 256 by 256 took 51 µs by hand, 60 µs so and 159 µs by a loop over the axes.
- **The sizes are multiplied with a check**: a grid whose count is past a `usize` is an `OutOfMemory`.
- **It has no arithmetic.** `hype.linear` has matrices, and a grid holds any type.
- **A view with one dimension less is a function for each rank**, as a type cannot say `RANK - 1`.
  - Refused, until a program needs it: arithmetic on a parameter in a type, by which two types are one only where two formulas are.

The structs, the views of rows, columns and layers, `part` and `fill` were tried and compile with today's compiler, by `g[[y, x]]`.

## The plan

1. **`Array<T, (A, B)>` and `a[(y, x)]`, in both compilers**, the formatter, the grammars and the editor. Tests: two and three sizes, a parameter and a `comptime` value as one; fewer and more indices, and more on an array of `Vec`; each index past its end; a slice of arrays; a place assigned and lent; an own type with `Index` and `IndexMut`, of `usize` and of `i32`; `(2,)`, a name in the list, a range in an index and `g[[y, x]]` as errors.
2. **The tables of the repository are written so** where they are tables, a commit of its own.
3. **`std.grid`**, with tests of each function by exact values, the empty grid and a size of 0 among them. The table of `orders` in `compiler/hype/testing`, computed by `n * width + p` today, is its first user. Benches, in `std/src/bench/`, hold the index of a grid and of a view against one computed by hand: at most a quarter slower.
   - `Image` stays as it is: how many numbers a pixel has and how wide they are is known only as it is read. `Rows` of the compiler too, which hands out whole rows alone.
4. **The grid's reasons go to the notes of `std`**, and this file is deleted.
