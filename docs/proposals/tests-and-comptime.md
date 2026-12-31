# A test states no result, and a `comptime` value asks for the heap

The rules are decided and in [`DESIGN.md`](../DESIGN.md): of [tests and benches](../DESIGN.md#tests-and-benches), of [`comptime fn` and the heap](../DESIGN.md#comptime), and of [how an error leaves both](../DESIGN.md#errors). Here is why they change what is built, the shape of it in the compilers, and the order.

```
test "a list keeps its order" fn(heap: Heap) {
    mut names = Vec<&Str>.new(heap)
    names.push("a")?
    assert(names.len() == 1)
}

test "an order that was written to a file reads back as it was, whatever it holds"
fn{Fs}(heap: Heap, order: Order) { … }

comptime SQUARES: &[i64] = squares(Heap.at_comptime(), 5)?
```

## Why

- **What a test returns says nothing.** Of about 1,750 tests 1,250 state a `Result<(), …>`, nearly always of `OutOfMemory`, and 1,035 end in `Ok(())` for it alone. So do nearly all of the 176 benches. Without it, and with the break before `fn`, some 2,500 lines go.
- **`comptime X = fn(heap: Heap) -> T { … }` reads as a name for a function, and is what the function returns.** Everywhere else, what stands after the `=` is the value.
- **That function does two jobs, to bring the heap and to give `?` something to leave.** So a value that may fail and needs no heap has no way to say so, and a `Result` is taken apart in one form of `comptime` and kept in the other.
- **Two failures of a test with `@cases` count as one where both are errors**, since an error says no place. So the search for a smaller case may end at another error than the one it began with.

## Shape

The same in both compilers, here in Hype. In the syntax tree `Test` loses its `ret` and `ComptimeFn` goes. What an exit leaves is no longer a type or nothing: `Flow.leaving` takes the place of `Flow.ret`, for `return`, `?` and `fail` alike.

```
pub enum Leaving {
    /// A function or a closure, which returns this.
    Returned(TyId),
    /// A test or a bench: an error is told by `test_failed`, and `return` has no value.
    Run,
    /// A `comptime` value: an error is told by `comptime_failed`, and there is no `return`.
    Computed,
}
```

```
`?`, `fail` ── Returned ─→ the function's `Err`, by `From`
            ├─ Run ──────→ test_failed(place, &error) ─→ the values end ─→ status 1
            └─ Computed ─→ comptime_failed(&error), which does not come back
```

```
/// Of `std`, beside `main_failed`, for a bench too.
@lang(test_failed)
fn test_failed(place: &Str, error: &dyn Show)

/// Of `core`, beside `Heap`, whose private field no other module can set.
export comptime fn at_comptime() -> Heap { Heap(private: ()) }
```

## Decisions

- **The body of a test gives a status, a `u8`**, which no source writes: 0 at its end and at a `return`, 1 where an error leaves it. What starts a run takes a `u8` from `main` already, so its start asks for the error of `main` alone.
  - Refused: a `test_failed` that ends the process, as `panic` does, by which a test that fails leaves its folder behind.
- **`test_failed` takes its place as `assert_failed_at` does**, `src/main.hype:4:18: error: ` as far as the message. `main_failed` keeps its `error: `, as who runs a program has no use for a line of it.
- **An error is alike by its place, as a panic is.** `Outcome.is_like` reads the place before the first `: panic: ` or `: error: `, whichever of the two statuses the run ended with.
- **That an error can be shown, and is not must-close, is asked at each `?` and `fail`**, where it is known, and no more of the whole test. For `main` the start asks it, as now.
- **A failed `comptime` value has its place from the machine**, which passes over the call of `comptime_failed` as it does over that of `panic`. So the body around a `comptime` function, `of_fallible`, goes, and with it the second type that `compute` keeps a value under.
- **Whether a `comptime fn` may be called is asked where its name is resolved**, for a call and a bare name alike, by what the body being checked is: `Leaving` does not tell, as a closure in a `comptime` value returns.
- **A name after `fn` ends the head of a test**, so with a half-written `test "…"` above it, a function stays declared, and the error is at the test.
- **The formatter breaks a head before its `fn` only where it does not fit on a line**, and the `fn` starts at the column of `test`. Only a signature that is too long alone has a parameter a line. About 170 of the 1,900 heads break.
  - Refused: a break before each `fn`, which costs 1,750 lines more.
- **Reflection stays as it is.** `T.fields` and a field's description are no values, so nothing of them is left as a program runs, and `T.name`, `T.fields.len()` and `x.field<f.name>()` are of use in code that runs, where no `comptime fn` could be called.

## The plan

1. **`?` and `fail` end a `comptime` value, and `comptime fn` with `Heap.at_comptime`**, in both compilers and the grammars of the editors, beside the old form. `Leaving` comes with it. Shared cases:
   - a binding with and without the heap, one inside a function that returns a `Result`, one in a generic `impl`, a check, a condition, what a `comptime match` goes by, a default and a marker's argument;
   - an error with no `Show`, `?` on an `Option`, `fail .Missing`, `?` inside a closure, `return`;
   - a `comptime fn` called and named in a function, in another `comptime fn`, in a closure of a `comptime` value and of a function;
   - the word with `async`, `extern` and an effect, on `main`, under `@lang`, in a trait, an `impl` of one and an effect;
   - a value that holds a `Result`, and what a failed one prints.
2. **The bindings that take a function are written anew, and `ComptimeFn` goes** from both compilers, the formatter, the language server and the grammars. The example of `comptime fn` joins those of `DESIGN.md`, all of which both parsers read.
3. **A test and a bench may leave out their result, and break before `fn`**, in both compilers, the formatter and the grammars. `Outcome.is_like` goes by the place of an error. Shared cases:
   - two kinds of error in one body, one that refers to a local, one that leaves while a value with a destructor and a `defer` are held;
   - a bare `return`, an `async` test, a test that ends in a `Result`, a bench that fails;
   - a `test "…"` with a function on the next line, which stays declared;
   - what a failed test prints, and a case of `@cases` that is made smaller where a lesser one fails by another error.
4. **Every test and bench is written anew by a script that is not kept**, the programs inside the harness's texts by hand. It lands as a commit of its own. Beside taking the result away it:
   - writes the missing `fn()`;
   - drops an `Ok(())` at the end, and puts a `?` after any other `Result` there, of which there are some 380;
   - names the enum of a bare `fail .Missing`, of which there are about 10.

   Before and after, `hype test` and `hype bench` list the same names, and every test passes under `--rerun`.
5. **A result and a missing `fn` are errors.** The rules of the formatter and of what makes two failures alike go to the `AGENTS.md` of `fmt` and `testing`, `special-cases.md` no longer says that `comptime fn` is given a `Heap`, and this file is deleted.
