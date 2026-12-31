# A test states no result, and a `comptime` value asks for the heap

A test and a bench are functions with a sentence for a name: `fn` is always written, and what it returns never is. A `comptime` binding is a value: it has no function around it, and calls for the heap where it needs one. In all three `?` ends the body with the error.

```
test "two and two are four" fn() { assert(add(2, 2) == 4) }

test "a list keeps its order" fn(heap: Heap) {
    mut names = Vec<&Str>.new(heap)
    names.push("a")?
    assert(names.len() == 1)
}

test "an order that was written to a file reads back as it was, whatever it holds"
fn{Fs}(heap: Heap, order: Order) { … }

bench "a key is found" fn(heap: Heap, bench: Bench) { … }

comptime SQUARES: &[i64] = squares(Heap.at_comptime(), 5)?
comptime PORT = parse_port("8080")?                 // may fail, and needs no heap
comptime WORD_COUNT = {
    let heap = Heap.at_comptime()
    mut seen = Map<&Str, ()>.new(heap)
    for word in &WORDS { seen.insert(*word, ())? }
    seen.len()
}
```

## Why

- **What a test returns says nothing.** Of about 1,750 tests 1,250 state a `Result<(), …>`, nearly always of `OutOfMemory`, and 1,035 end in `Ok(())` for it alone. So do nearly all of the 176 benches. Without it, and with the break before `fn`, some 2,500 lines go.
- **`comptime X = fn(heap: Heap) -> T { … }` reads as a name for a function, and is what the function returns.** Everywhere else, what stands after the `=` is the value.
- **That function does two jobs, to bring the heap and to give `?` something to leave.** So a value that may fail and needs no heap has no way to say so, and a `Result` is taken apart in one form of `comptime` and kept in the other.

## Decided

**Tests and benches**

- **What a test is given is written as a function's, after its name, and `fn` always is**: `test "…" fn() { … }` where it is given nothing. `async` stands before the `fn`. What a test and a bench may be given stays as it is.
  - Refused: `test "…" { … }`, a second way to write `fn()`.
  - Refused: `test "a row is read"(heap: Heap)`, which leaves out the word that says what it is; `test(heap: Heap) "a row is read"`, by which the names stand in different columns.
- **It states no result, and one that is written is an error.** An error that leaves it fails it, whatever its type.
  - Cost: in this a test is unlike a function, whose `?` needs a result.
- **A bare `return` ends one that has passed**, and one that ends in a `Result` is an error, as any statement that drops one. It takes a `?`.
- **`main` keeps its result**: it is called by its name, and what it returns is the program's status.
- **A head stands on one line where it fits, and else breaks before the `fn`**, which starts at the column of `test`. Only a signature that is too long alone has a parameter a line. About 170 of the 1,900 heads break.
  - Refused: a break before each `fn`, which costs 1,750 lines more.

**The heap of a `comptime` value**

- **`Heap.at_comptime()` gives a `comptime` value the heap**, by an ordinary call. What it allocates ends with the value, but for what the value refers to by `leak`, as now.
- **It is a `comptime fn`, which runs in no program.** One is called in the text of a `comptime` value, a binding, a check, a condition, a default or a marker's argument, and in the body of another `comptime fn`. Elsewhere the call is an error, and so is its bare name.
  - So what allocates still says so where it is declared, by its `heap: Heap` or by the word `comptime`. A binding, which has neither a caller nor a signature, says so by the call.
  - Refused: `comptime.heap` for any code that runs at compile time, by which a function allocates and its signature does not tell.
  - Refused: `comptime(heap: Heap) X = …` and `comptime X(heap: Heap) = …`, which read as functions; `comptime X fn(heap: Heap) -> T { … }`, a binding with no `=`; `= comptime(heap: Heap) { … }`, which says the word twice; `= with heap: Heap { … }`, a second meaning of `with`.
  - Refused: a name `heap` that is there undeclared, the only such name of the language.
- **`comptime` is a word before `fn`, as `async` and `unsafe` are**, since it says who may call the function: `pub comptime unsafe fn`. It stands on a function of a module or of a type's `impl`. With `async`, `extern`, an effect, or on a function of a trait or of an effect it is an error, as none of those runs at compile time or is known by the call.
  - This is the mark that [`DESIGN.md`](../DESIGN.md#comptime) refuses until a function needs it, as C++'s [`consteval`](https://en.cppreference.com/w/cpp/language/consteval).
  - Refused: a marker, `@comptime_only`, a second way beside a word that the language has.
  - Refused: the call allowed anywhere, and an error where the program would run it, which is told far from its cause and depends on who calls.
  - Cost: whoever takes the word to mean "may run at compile time", which any function may, writes one that no program can call. The error at such a call says so.
- **Reflection stays as it is.** `T.fields` and a field's description are no values, so nothing of them is left as a program runs, and `T.name`, `T.fields.len()` and `x.field<f.name>()` are of use in code that runs, where no `comptime fn` could be called.

**How an error leaves**

- **`?` and `fail` end a test, a bench or a `comptime` value with the error, which only has to be shown.** Each is told where it leaves, so one body may leave with an `IoError` and an `OutOfMemory`, and no `From` is asked for. As in [Zig](https://ziglang.org/documentation/master/#Zig-Test), where a test's result is `anyerror!void` and never written.
  - In a closure they leave the closure, as they do now.
  - `?` on an `Option` stays an error there, as a `None` tells nothing: `else { fail "no such row" }` does.
- **It holds for every `comptime` value**, a condition, a default and a marker's argument too, so there is one rule and no list.
  - Cost: within a function, the `?` of a `comptime` binding stops the build, and that of the next line returns from the function.
- **A `comptime` value is what its expression gives, a `Result` too.** `comptime A = f()` holds the `Result`, and `comptime A = f()?` what is in it.
- **`return` stays an error in a `comptime` value**, which has no function to return from. One that has its answer early is a function that the binding calls.
- **An error is told first, and then the values of a test end.** So it may refer to them, and a test that fails still removes the folder it made, as now.
- **A failed test says where the error left it**, as one that panics does, `src/main.hype:4:18: error: not right`. Today it says `error: not right` alone.
- **A `comptime` value that fails is told at its name, with a note at the `?` or the `fail`**, as one that panics is.

## Shape

The same in both compilers, here in Hype. In the syntax tree `Test` loses its `ret` and `ComptimeFn` goes. What an exit leaves is no longer a type or nothing: `Flow` holds this, for `return`, `?` and `fail` alike.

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

- **The body of a test gives a status, a `u8`**, which no source writes: 0 at its end and at a `return`, 1 where an error leaves it. What starts a run takes a `u8` from `main` already. So a run's start asks for an error of `main` alone, and `of_fallible`, the body around a `comptime` function, goes.
- **`test_failed(place: &Str, error: &dyn Show)` is a function of the library** that the compiler calls, beside `main_failed`. It takes its place as `assert_failed_at` does.
- **`Heap.at_comptime` has a body in Hype**, beside `Heap` in `core`, whose private field no other module can set:

```
export comptime fn at_comptime() -> Heap { Heap(private: ()) }
```

## The plan

1. **`?` and `fail` end a `comptime` value, and `comptime fn` with `Heap.at_comptime`**, in both compilers, beside the old form. Shared cases:
   - a binding with and without the heap, one inside a function that returns a `Result`, one in a generic `impl`, a condition and a default;
   - an error with no `Show`, `?` on an `Option`, `?` inside a closure, `return`;
   - a `comptime fn` called in a function, in another `comptime fn`, in a closure of a `comptime` value and of a function, and its bare name; one with `async`, `extern`, an effect and in a trait;
   - a value that holds a `Result`, and what a failed one prints.
2. **The bindings that take a function are written anew, and `ComptimeFn` goes** from both compilers, the formatter, the editor and the grammars.
3. **A test and a bench may leave out their result**, in both compilers, with the formatter's break before `fn`. Shared cases: two kinds of error in one body, one that refers to a local, one that leaves while a value with a destructor is held, a bare `return`, an `async` test, a test that ends in a `Result`, and what a failed test and a failed case of `@cases` print.
4. **Every test and bench is written anew by a script that is not kept**, the programs inside the harness's texts by hand. It lands as a commit of its own. Before and after, `hype test` and `hype bench` list the same names, and every test passes under `--rerun`.
5. **A result and a missing `fn` are errors.** `DESIGN.md` has the rules, under "Comptime", "Syntax" and "Tests and benches", in place of what it refuses there today, and this file is deleted.
