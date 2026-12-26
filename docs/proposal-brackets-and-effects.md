# One job for each bracket, and effects named at the call

Types are written in `< >`, effects in `{ }` after a function's name, in its signature and at a call alike, and `[ ]` is left to arrays, slices and places in them. The user chose the form `load<Config>{Net}(url)`.
With it `pub(parent)` becomes `local`, as the same change goes through nearly every file. Nothing is built yet.

```
fn load<T: Parse>{Net, Fs}(url: &Str) -> T { ... }

let config = load<Config>{Net, Fs}(url)
let count = stream.read{Net}(&mut room).await()?
let bytes = Vec<u8>.new(heap)
let first = items[0]
```

## Why

- **A function of a library gains an effect and nobody is told.** A caller that does not declare the effect is an error, and so is a package that `allow_effects` does not list for it. Where the package is listed and the caller declares the
  effect too, nothing is said: a `twice` that began to print was called by a `main` that `uses Out`, and both compiled without a word. The list is of whole packages, so it cannot see that `parse_url` of an HTTP library starts to use `Net`.
- **`[ ]` has two jobs.** Of some 35,000 in the library, the compiler, the examples and `tests/run/`, about 15,700 hold types and 19,400 are arrays, slices and places. The parser cannot tell `f[T]` from `items[i]`, so both are one node,
  `Bracket`, which each stage sorts out by itself, and a closure held in an array that is a field is called as `(table.each[1])(4)`.
- **`uses` stands far from the name**, after the result, and a call has no such place.

## What it looks like

| Now | Then |
|---|---|
| `fn from_env(heap: Heap) -> Result[Self, Stop] uses Env, Terminal {` | `fn from_env{Env, Terminal}(heap: Heap) -> Result<Self, Stop> {` |
| `async fn main() uses Fs, Net {` | `async fn main{Fs, Net}() {` |
| `fn report(lines: &[Line]) uses dyn Out` | `fn report{dyn Out}(lines: &[Line])` |
| `fn connect_at(path: &Str) -> Result[UnixStream, NetError] from Net uses Net` | `fn connect_at{Net}(path: &Str) -> Result<UnixStream, NetError> from Net` |
| `test "a row is kept" fn(heap: Heap) uses Fs {` | `test "a row is kept" fn{Fs}(heap: Heap) {` |
| `job: &mut async fn(T) uses dyn Clock, dyn Net + Send` | `job: &mut async fn{dyn Clock, dyn Net}(T) + Send` |
| `impl[T: Sync] Log for Under[T] uses Log {` | `impl<T: Sync>{Log} Log for Under<T> {` |
| `fn filled[T, comptime N: usize](x: T) -> Array[T, N]` | `fn filled<T, comptime N: usize>(x: T) -> Array<T, N>` |
| `&mut dyn Iterator[Item = i32]` | `&mut dyn Iterator<Item = i32>` |
| `x.size[u64]()`, `Conv[i32].of(x, 4)` | `x.size<u64>()`, `Conv<i32>.of(x, 4)` |
| `(table.each[1])(4)` | `table.each[1](4)` |
| `file.close()`, of `std` | `file.close{Fs}()` |
| `rotated[1](a)` | `rotated<1>(a)` |
| `p.field("hp")`, `x.get(f)` | `p.field<"hp">()`, `x.get<f>()` |
| `f.has(Range)`, `f.attr(Range)` | `f.has<Range>()`, `f.attr<Range>()` |

## Decisions

### Brackets

- **Each bracket has one job**: `( )` holds values, `{ }` a body or a set of names, as `use net.{Net, Address}` has it, `< >` types and what else a generic takes, `[ ]` the elements of an array and a place in one. Refused: types in `[ ]` as
  now, with effects in `{ }`, the least change and Go's and Scala's form, by which `[ ]` keeps two jobs; types in `[ ]` and effects in `< >`, where `file.close<Fs>()` reads as a type argument to who knows Rust, C++ or Java; types in `< >` and
  effects in `[ ]`, where `file.close[Fs]()` reads as a place in an array. Cost: nearly every file changes.
- **`<` after a name opens type arguments where a list of them closes with a `>` that is followed by a `(`, a `.`, a `{`, or by what no operand starts with: a `)`, a `]`, a `}`, a `,` or the end of the line.** Anything else is "less than", and a line may end in a `>` that closes a list. The parser looks ahead and asks nothing of what the name is. Comparisons do not chain, so only a
  comma makes a text that both could be: `g(a < b, c > (d))` is a call of `a`, and an error, as `a` is no function; the error says to put the comparison in parentheses. No line of the repository is one. [C#](https://github.com/dotnet/csharpstandard/blob/draft-v8/standard/lexical-structure.md#625-grammar-ambiguities)
  decides by the token after the `>` too, by much the same list. Refused: `[ ]` for this reason, as [Go](https://github.com/golang/proposal/blob/master/design/43651-type-parameters.md#why-not-use-the-syntax-ft-like-c-and-java), whose `w < x, y > (z)` is the same case; a mark before the list, as Rust's `::<`, a second way to write
  arguments; the space before the `<`, by which `i<n` is an error.
- **The look ahead ends at the first token that no list of types holds**, and one that began inside another is not made again, so the parse stays linear in the file.
- **A comparison or a shift among type arguments takes parentheses**, `Array<u8, (N >> 1)>`, so a `>` always closes the list. `>>`, `>=` and `>>=` are split where a list ends in them, as in `Vec<Vec<u8>>`.
- **A function with its type arguments is a value, `apply(same<i32>)`**, as its bare name is. `DESIGN.md` refused `apply(same[i32])` until a program needs it, and [`gpu fn`](proposal-gpu-fn.md) does: `ComputePipeline.new(&device, blur<33>)` picks one of many shaders, which no closure can stand for. It holds for each function, so
  that one kind has no rule of its own. [Go](https://go.dev/ref/spec#Instantiations), C# and Rust have it.
- **`x[i]` is always a place**, so what a field's array holds is called as `table.each[1](4)`. `(button.on_click)()` keeps its parentheses, as a method may have the name.
- **What is known as the program is compiled stands in `< >`, and what is not in `( )`**, for each function, those of reflection too: `p.field<"hp">()`, `x.get<f>()`, `f.attr<Range>()`. So a call shows which of its arguments are which, and no function has a rule of its own. It is the user's choice. `field`,
  `get`, `has` and `attr` stay the compiler's, as no signature says what type they give. Refused: `p.field("hp")` as now, where a rule that nothing shows refuses a variable; `fn field(comptime name: &Str)`, as [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Parameters) has it, a second way beside `<comptime N: usize>`, which a call
  does not show; a function that runs as the program is compiled alone, `comptime fn`, which spreads to its callers and is none for `field`, whose `p` is there only as the program runs. So `comptime` before a parameter in `( )` and before `fn` stay errors, and the first says that the parameter goes in `< >`. Cost: `()` with nothing in them.
- **A value parameter of a function may be a text**, `fn embed_text<comptime PATH: &Str>()`, as [embedded files](proposal-embed.md) take it, beside the integers of now. Two texts are one argument where their bytes are. Refused, until something needs it: a text as the parameter of a type.
- **Empty ones say nothing and are errors**, `Vec<>` and `load{}(url)`, as `A[]` is now.

### Effects

- **The effects stand in braces after the name and its types, before the parameters**, and `uses` is no word of the language any more. In a `fn` type and an `impl` they stand in the same place, `fn{dyn Out}(i32)` and `impl{Fs} Log for FileLog`. So a call
  repeats the signature in its order. Braces hold the effects in the signatures of [Flix](https://doc.flix.dev/effects-and-handlers.html), [Effekt](https://effekt-lang.org/tour/effects) and [Blood](https://github.com/anomalyco/blood/blob/dev/docs/guide/effects.md). Refused: `uses` kept in the signature, a second
  form of one thing; a last argument, `read(room, with Net)`, which reads as a value; `read(room) with Net`, after which `.save(path)` reads as a call on `Net`; `read!Net(room)`, whose `!` is "not" everywhere else.
- **A call of another package's function names each effect of it**, and one left out is an error that says which. What a call says already is not said twice: `Out.print(x)` names `Out`, and only an effect beside it is written, as in
  `Net.connect{Tasks}(heap, name, port)`. A method is no exception, so one that had no effect and gains it stops the build. By an earlier count that is 231 calls in the 318,000 lines of the library, the compiler and the examples, 54 of them with two effects or
  more; it passed over each call that names an effect, `Net.connect` too. Refused: a word at the import, `use std.net.{TcpStream uses Net}`, by which a method that gains `Net` is not told of; a mark that does not name the effect, as the `!` that ends a name in [Roc](https://roc-lang.org/docs/main/langref/functions/), by which a second
  one is not told of; a comparison of signatures by a command, as [Flix](https://github.com/flix/book/blob/master/src/locking-effects.md) has, which nobody runs for a package in a local folder.
- **A call within a package names none**, as who changes the function sees its callers. The package is the unit, not the workspace, so a package reads the same wherever it is built. The library's packages mark their calls of each other.
- **Whose function it is follows from what the call is checked against**: the trait's for a `T` or a `dyn`, and for a method that the trait itself gives; the impl's for a type that is known.
- **A call of a value names the effects of its type, in every package**: `job{Clock, Net}(&client)`. A value does not say which package wrote its type. A search of the text finds about ten such calls.
- **A function with effects of another package is passed on in a closure**, `urls.each(|url| fetch{Net}(url))`, and its bare name is an error, as it would hide them. Refused: `urls.each(fetch{Net})`, as braces with no call after them are a block.
- **An effect named and not used is a warning**, as is one written where none is asked for, so a version that uses less breaks no build.
- **The names say what is used, not how**: a call writes `{Out}` where the signature has `{dyn Out}`. They stand in any order.
- **A `{` after an expression opens a block, but where names and a `}` with a `(` right after it follow.** `if ready {Fs}(path)` is an error today, so no program changes its meaning.
- **A mark promises the name of the effect and no more.** A function with `Fs` that read a file may delete one tomorrow.

### `with`

- **The block stays, and stays the one way to put another implementation in force**: `with Net = fake { ... }`. It covers what no mark at one call can: operations called by the effect's name, `Clock.now()`; closures, which hold the
  implementation in force where they are written; and one fake that keeps its state over many calls. Of the 339 in the repository, 181 hold several statements or another `with`. Under one a call is marked as anywhere else, and gets the implementation in force.
  Refused: `fetch{Net = fake}(url)` in its place, which does none of the three; the same beside it, a second way to do one thing.

### `local`

- **`local` takes the place of `pub(parent)`**, `local fn load_row(at: usize)`: the module above sees it, and all under that one. The rule stays as it is, and the error in a module at the top of `src/`. It is the user's choice. The words for who sees an item are then
  one each, `local`, `pub` and `export`, where `pub(parent)`, at 1,742 places, is the one with parentheses. Refused: `near`, which does not say how near; `family`, as long as `export`; `kin`, a rare word; `up`, which leaves out the modules beside; `pub` in its place, by which a whole package sees what is
  meant for one folder, 408 `unsafe fn` among it. Cost: `local` may be read as "this module alone", which is what no word says.
- **`local` is a word before a declaration alone**, as `type` is, and a name anywhere else: `local: LocalId` is a field of that name, and `local seed: u64` a field `seed`. The compiler has some 550 names `local`. Refused: a keyword, by which each of them is renamed.

## Plan

Both compilers change together, and the bootstrap builds `hype` from its source, so each parser takes both forms while the code is rewritten and the old one goes right after. It comes after the [optimizer](proposal-optimizer.md) and the
[compiler's cache](proposal-compiler-cache.md), whose code is rewritten with the rest, and before the first release and all else that is proposed. The examples of every proposal are in the new form already.

1. **Types in `< >`, taken beside `[ ]`.** Both parsers, the four grammars of `editors/` and the TextMate ones. `Bracket` becomes two nodes, a place and a generic. Until batch 3 an old `f[T]` still gives the first, and the checker sorts it out as now. Tests: each token after a
   `>`, `Vec<Vec<u8>>` before `=`, `apply(same<i32>)` and `let f = same<i32>` with nothing after it, comparisons beside commas, `i<n`, and a file of nested `<` that is parsed in linear time.
2. **The code is rewritten**, alone in its commit. Brackets after a type's name, after `fn` and its name, after `impl`, and before a call's `(` hold types; after a field's or a variable's name they are a place. The compiler tells what a script gets wrong. Sources inside texts, as the tests of the editor's
   tools have, are gone through by hand.
3. **`[ ]` holds no types.** The checker's code that tells the two apart goes, dumps, diagnostics and debug info write `Vec<u8>`, and an old `Vec[u8]` is an error that shows the new form.
4. **Compile-time arguments in `< >`.** A text as a value parameter of a function; then `field`, `get`, `has` and `attr` by it, their calls rewritten in the same commit. Tests: a text, a `comptime` binding of one, the name of a field in a `comptime for`, one text in two places, a variable in `< >`, and the errors for
   `p.field("hp")`, `fn f(comptime n: i32)` and `comptime fn`.
5. **Effects in braces in signatures, `fn` types and impls**, taken beside `uses`; then the rewrite, alone in its commit; then `uses` goes. The rule by which a comma goes on a `fn` type's effects goes with it.
6. **Effects at the call.** A call has a list of effects in the tree, and the check of what a function may call holds the list to the callee. The error names what is missing, and the editor offers to write it, as it offers to add an effect to a signature. The calls are written by that offer.
   Tests, each with a package that gains an effect: a function, a method, a trait's method of a `T` and of a `dyn`, one that the trait gives, a closure in a field, a function by its bare name, a second effect, one beside `Net.connect`, a call under a `with`, one within the package,
   and one named and not used.
7. **`local`**, taken beside `pub(parent)`; then the rewrite, alone in its commit; then the old form goes, with an error that shows the new one. Tests: a field named `local`, a field that is `local`, one that is both, and each kind of item.
8. **The documents.** The rules above go to `DESIGN.md`, whose examples and those of each `AGENTS.md` are rewritten, its refusal of `apply(same[i32])` goes, and this file is deleted.

The time to parse the workspace is measured before batch 1 and after 3 and 6. A parse that is slower is looked into before the next batch.
