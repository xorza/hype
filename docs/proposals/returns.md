# A `Result` is given by `return v` and `fail e`

```
fn parse(s: &Str) -> Result<i32, Error> {
    if s.is_empty() { fail .Empty }
    return 42                                    // was `Ok(42)`
}

fn copy{Fs}(from: &Str, to: &Str) -> Result<(), Error> {
    if from == to { return }                     // was `return Ok(())`
    write(to, &read(from)?)?                     // and no `Ok(())` after it
}

fn first(xs: &[i32]) -> Option<i32> {
    if xs.is_empty() { return None }
    return Some(xs[0])                           // was `Some(xs[0])`
}
```

The rules are in [`DESIGN.md`](../DESIGN.md#errors), "`Option` and `Result`".

| | Returns a `Result` | Returns an `Option` |
|---|---|---|
| A value | `return v` | `return Some(v)` |
| None | `fail e` | `return None` |
| Another's, whole | `return f()?` | `return f()` |
| An error | `return Ok(v)`, `return Err(e)`, `return f()` | `return v` |

## Why

`fail` gives an error unwrapped, and `Ok(…)` stands around each value beside it. Some 1,700 lines of the library and the compiler say `Ok(())` and nothing else, and 3,200 a `return Ok(…)` or a `return Some(…)`. Tests and `comptime` values state no result and have no `Ok(())` already, so this makes functions end as they do.

## Decisions

- **A body's last expression is a statement in such a function**, so it is `()`, or gives nothing because each way through it leaves: a `match` whose arms each `return` or `fail`, a `loop` with no `break`, a `panic`. Another value there is an error that shows the `return`, and a `Result` there the `?`.
- **What a closure returns is known before its body is read, or it is a value like any other.** It is known where the closure states it, where the `fn` type of its place says it, with the value or the error still open too, and where the place of the call does: `let n: Result<i32, E> = state.lock(|s| { return parse(s)? })`. The place of the call counts whether or not a `?` or a `fail` leaves the body, as else one more `?` would change how a closure has to end.
- **`return f()?` hands the result over where both are of one type**, with no test of which it is. Some 1,760 functions of the library and the compiler end in another's result. Taken apart and wrapped again, one of 40 bytes took 51 instructions in a trial, and 12 handed over. Where the error is another type it is taken apart as by any `?`.
- **`return v` is wrapped where the typed tree is made**, so all behind the check sees what it sees today.
- **The errors turn round.** The one for a bare value where a `Result` is returned, which shows `Ok(…)` around it, goes, and so does the one for a bare `return` of `Result<(), E>`. The one for an `Err(…)` that is returned takes `Ok(…)` too. In a function that returns an `Option`, and in any place but a `return`, a value that lacks its `Some(…)` or `Ok(…)` is told as today.

## The plan

1. **`return f()?` of one type costs nothing**, in both compilers. The code of a function that ends so is that of one that ends in `f()`, by a test of its instructions.
2. **Both compilers take the new form beside the old.** Until step 4 a last expression, an `Ok(…)` and a value of the whole type are taken as before. Tests: each row of the table, in a function, a method, an `async fn`, a `comptime fn` and a closure; a `Result<Option<T>, E>` and an `Option<Option<T>>`; a generic function whose `T` turns out a `Result`; a trait's default body that returns `Self`; a closure by each of the three ways its result is known, and by none.
3. **A script writes every function anew**, in a commit of its own: the library, the compiler, the examples, the cases, and the Hype that stands in texts, some 200 lines of `.hype` files, those of the harness and `library/platform/scripts/wayland.py`. The same tests pass, and the compiler is no larger and takes no longer to build itself.
4. **The old form is an error that shows the new one**, by which `err_ends_of_returned` and `err_unwrapped` expect the opposite of today. The editor's actions that make a function of a selection, put a body in place of its call or write a `match` or a fallback write the new form. This file is deleted.
