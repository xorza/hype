# Hype language design journal · 2026-12-24

**I would fix call resolution first.** Adding one import changed a working program's result
from 42 to 7 without changing the call. Hype already has syntax for selecting either target.
The most useful change here is a diagnostic when both are available.

| Order | What I would do | Evidence |
| --- | --- | --- |
| 1 | Protect the meaning of working code when a library grows or a local is inlined. | [Callback selection](#adding-a-method-silently-redirects-a-callback), [nested returns](#the-ban-on-returning-err-depends-on-the-spelling-of-the-expression), [guarded arms](#combining-two-guarded-arms-can-change-the-answer) |
| 2 | Make the limits of checking explicit before promising coverage. | [Reflection and options](#reading-a-type-name-can-hide-a-misspelling-in-a-different-branch), [effects](#what-a-signature-tells-the-reader), [overflow](#two-ways-to-read-the-same-magnitude-disagree-about-overflow) |
| 3 | Give common expressions one readable form. Fix the examples people copy. | [Mutable locals](#the-formatter-preserves-two-spellings-of-one-mutable-local), [parentheses](#empty-lists-and-parentheses-tell-three-different-stories), [negative numbers](#a-minus-sign-can-apply-after-the-method-call), [first programs](#first-programs) |
| 4 | Try new syntax only where current code runs out of options. | [Import collisions](#three-identical-module-tails-exhaust-the-available-names), [pasted templates](#a-raw-block-still-reads-a-pasted-template-as-hype) |

I would keep separate `else` and `catch`, short error propagation and explicit cleanup.
See [one failed read in five languages](#one-failed-read-in-five-languages) and the
[usage counts](#what-the-source-actually-uses). All recommendations are proposals.

**Scope.** I read the [design](../DESIGN.md) at `dcd1be2c471e`, the [tour](../../examples/tour/src/main.hype),
the [echo server](../../examples/echo/src/main.hype) and the audits of
[December 22](2026-12-22-language-audit.md) and [December 23](2026-12-23-language-audit.md).
For Blood I checked the [v0.0.22 release](https://github.com/anomalyco/blood/releases/tag/v0.0.22)
marked latest on December 24 and its [tagged guides](https://github.com/anomalyco/blood/tree/v0.0.22/docs/guide).
Comparisons with other languages use published references.

**How to read the evidence.** I tested small programs in temporary Hype packages. “Both checkers”
means `bootstrap check` and `hype check`. “Both runs” means the bootstrap interpreter and native
Hype execution. I built the Hype compiler locally using the existing bootstrap executable.
Async probes used the Hype compiler. Formatting checks used `hype fmt --stdin`.
Examples include deliberate errors, fragments and proposed spellings.

## What a library can change

### Adding a method silently redirects a callback

A field of function type and a method can have the same name. The interpreter and the native
program both returned **42** here.

```hype
struct Job { run: &fn() -> u8 }
fn answer() -> u8 { 42 }

fn main() -> u8 {
    let job = Job(run: answer)
    job.run()
}
```

Adding only `impl Job { fn run(self: &Self) -> u8 { 7 } }` changed the result to **7** with
no diagnostic. An in-scope trait method did the same. In both versions with a method,
`(job.run)()` called the field and returned 42. Binding `job.run` to a local and calling the
local also returned 42.

[Closures](../DESIGN.md#closures) gives the method priority. [Traits](../DESIGN.md#traits)
already refuses silent redirection between inherent and trait methods. A dependency update can
now bypass a callback for exactly the reason that other rule exists.

**Recommendation.** Reject `job.run()` when a visible callable field and method compete. Suggest
`(job.run)()` for the field and `Job.run(&job)` or `Other.run(&job)` for the method. All three
forms already exist. This turns a silent behavior change into a local edit and keeps the common
case short. Rust requires parentheses for every callable field. Go reserves distinct names for
direct fields and methods of the same type, which would also rule out harmless `name` fields
beside `name()` accessors and would still need a rule for Hype's imported traits.
[Rust field calls](https://doc.rust-lang.org/reference/expressions/field-expr.html)
and [Go method names](https://go.dev/ref/spec#Method_declarations).

**Across a package boundary.** I repeated the test with `Job` and its field exported by
`jobs.work`, a separate path dependency. The caller imported `Job` and kept `job.run()` unchanged.

| Change in the dependency or imports | Outcome in both execution paths |
| --- | --- |
| Field alone | 42 |
| Add an exported method | 7 |
| Add a private method instead | Error that the method is private |
| Add an exported method with one extra parameter | Error about the missing argument |
| Implement `Other.run` with `Other` outside the caller's scope | 42 |
| Add `Other` to the caller's `use` | 7 |
| Make both the exported method and the trait method visible | Ambiguity error |

`Job.run(&job)` and `Other.run(&job)` both selected the requested method in the respective
two-candidate tests. Exclude inaccessible methods before testing for a conflict. Otherwise adding
a private helper can break an external caller. [Current lookup order](../../compiler/hype/sema/src/check/call.hype#L921).

Both field spellings already appear in real code. Compare [`self.sink(text)`](../../library/core/src/fmt.hype#L68)
with [`(self.job)(nth)`](../../library/std/src/threads.hype#L157). The first reads like any method
call. The second keeps the choice visible through later API additions.

### Three identical module tails exhaust the available names

Suppose `east/log.hype`, `west/log.hype` and `north/log.hype` each export a function `count`.
With two modules, both compilers run this program and return 42 when the functions return 40 and 2.

```hype
use east.log.count
use west.log

fn main() -> u8 { count() + log.count() }
```

The third function must enter this file as `count` or through `log`. Both names are taken. Both
checkers reject a direct `north.log.count()`. Adding parent files and importing the parents does
not expose their child modules either. A local `count` is enough to hit the limit with two modules.
Splitting calls into wrapper files makes a naming conflict dictate program structure.
[Hype modules](../DESIGN.md#modules).

**Recommendation.** Try a module-only alias, `use north.log as north_log`. It preserves the searchable
function name and keeps dependencies visible in the import list. It does introduce a second local
spelling for a module. Blood's approach of using full paths everywhere avoids aliases but would change
Hype's explicit import model. Go permits a local package name, and Rust allows renaming any import
with `as`. [Go imports](https://go.dev/ref/spec#Import_declarations),
[Rust imports](https://doc.rust-lang.org/reference/items/use-declarations.html#as-renames)
and [Blood names](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md).

### Adding a method can break a caller

[Packages](../DESIGN.md#packages) chooses the highest requested minimum and permits additions under one
name. [Traits](../DESIGN.md#traits) rejects `p.score()` when both a trait in scope and a new method on
`Point` fit. A second dependency can therefore upgrade `Point` and break a caller that changed nothing.
Keeping the ambiguity error protects the meaning of the call. The missing piece is a compatibility rule
for changes that introduce a new candidate.

**Recommendation.** Keep the error. Allow this narrow exception for a call that can already be written
unambiguously as `Count.score(&p)` against both versions. State the exception and suggest the qualified
call in the diagnostic. Go documents conflicts from newly promoted methods. Rust's API evolution RFC uses
the ability to disambiguate in advance as a criterion. Both accept some repair work by callers to let
libraries grow. [Go compatibility](https://go.dev/doc/go1compat) and
[Rust RFC 1105](https://rust-lang.github.io/rfcs/1105-api-evolution.html).

Blood v0.0.22 gives two concrete review cases. Enforcing `priv` across package boundaries broke readers,
and adding `HpackError.WorkLimit` required changes to exhaustive matches. Hype already has a good answer
for the second case. Choose `@non_exhaustive` before exporting an error expected to grow, and keep closed
enums exhaustive where a new case should force a review. [Blood release notes](https://github.com/anomalyco/blood/releases/tag/v0.0.22)
and [Hype enums](../DESIGN.md#enums).

## What a signature tells the reader

### A callback can print from a function with no `uses`

The [goals](../DESIGN.md#goals) promise that a signature shows everything a function can affect.
[Closures](../DESIGN.md#closures) lets `fn run(f: fn())` call an argument that captured output, and
[destructors](../DESIGN.md#destructors) lets even an empty function trigger it by consuming a value.
The [previous audit](2026-12-23-language-audit.md#what-the-programs-showed) observed that output.
The statement in [Errors](../DESIGN.md#errors) that only a panic can be hidden is too strong.

**Recommendation.** Teach `uses` as the effects the caller must supply. Explain separately what an
argument can carry. A reader can infer that `run` needs no output provider of its own, but cannot infer
that calling it is silent. This preserves the short callback type and makes the cost of that choice explicit.

A second probe tested the opposite direction. `fn sample() -> u8 uses Meter { Meter.read() }`
was callable from a plain `main` inside `with Meter = Fixed(value: 42) { sample() }`. Both runs
returned 42. Without `with`, both checkers rejected the call for missing `Meter`. The rule that
the caller lists all of its callees' effects needs the local-provider exception. In a single rule,
a call requires the effect **in scope**, supplied by the caller or by an enclosing `with`.
[Hype effects](../DESIGN.md#side-effects) and [Blood's `provide`](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/effects.md).

### Reading a type name can hide a misspelling in a different branch

[Conditional code](../DESIGN.md#code-under-a-condition) promises that a single check covers all
configurations. [Reflection](../DESIGN.md#reflection) changes the checking rule for the **whole
body**. With `options = (detail: false)` in the manifest, both checkers accepted this program.

```hype
use options

fn size[T](x: &T) -> usize {
    let name = T.name
    comptime if options.detail { missing() } else { name.len() }
}

fn main() -> u8 { u8.from(size(&42_u8)) }
```

Turning `detail` on exposed the undeclared `missing` in `size[u8]`. Keeping it off and changing only
`T.name` to `"u8"` also exposed the error. With `false` in place of `missing()`, both runs returned
2 with reflection and the option off. Both reported a type error with the option on or the literal
name. An unused reflecting function passed with an unconditional `missing()` too, even with
`@when(false)`. An ordinary unused generic failed on that call.

**Recommendation.** Narrow the coverage promise now. For a stronger check, try resolving ordinary
names in every branch even if field selection and typing need a concrete instance. A name produced
by a reflection loop still has to wait. An attractive cheap alternative is to move option selection
into an ordinary helper and let the reflecting function supply its data. The distinction matters to
a library whose users can select an option that its own tests never exercise.

The same Hype `comptime if` can thus behave like two different constructs elsewhere. Rust's
`if cfg!(…)` requires valid code on both sides. Zig explicitly skips the unchosen arm when its
condition is known at compile time. Which promise Hype gives currently depends on another expression
in the function. [Rust `cfg!`](https://doc.rust-lang.org/std/macro.cfg.html) and
[Zig compile-time parameters](https://ziglang.org/documentation/0.17.1/#Compile-Time-Parameters).

### Two descriptions of private reflection disagree

[Reflection](../DESIGN.md#reflection) exposes metadata and rejects reading another module's private
field through `x.get(f)`. [Attributes](../DESIGN.md#attributes) still says that an ordinary function
of another module can read a private field. The distinction matters to authors of custom derives.

**Recommendation.** Say which module grants access in each case. A field description reveals its
name and type. Reading its value requires visibility. A default method reflecting on `Self` uses the
visibility of the module that chose the impl. [Earlier access check](2026-12-23-language-audit.md#what-the-programs-showed).

## What a line means

### A new reader has to consult the lexer to choose a name

[Syntax](../DESIGN.md#syntax) specifies UTF-8 source and [Modules](../DESIGN.md#modules) requires
filenames to be valid names. The [token definition](../../compiler/hype/syntax/src/token.hype#L16)
supplies the missing boundary. A name starts with an ASCII letter or underscore, then takes ASCII
letters, digits or underscores. A lone underscore is a token of its own. A keyword such as `static`
is reserved everywhere, while `from` and `type` have special meanings only in certain positions.

**Recommendation.** State the name rule once, and derive a keyword reference for authors and tools
from the [existing list](../../compiler/hype/syntax/src/token.hype#L203). Distinguish keywords from
reserved type names such as `u7`. The difference affects filenames, field names and external symbols.

### The formatter preserves two spellings of one mutable local

Both checkers accept `mut n = 1_u8` and `let mut n = 1_u8`, followed by `n += 1`. Running each
through `hype fmt --stdin` keeps the spelling supplied. The [bindings section](../DESIGN.md#bindings)
shows only the first. The corpus has 2,282 simple mutable bindings in the syntax trees. A line-start
search with `rg` across `.hype` files in those roots found 2,304 lines starting with `mut` and
zero starting with `let mut`, ignoring indentation. The same search finds
[a long-form binding](../../tests/run/chars.hype#L111) in the separate run suite.

**Recommendation.** Prefer `mut n` for the single name and have the formatter normalize the long form.
Keep `let (a:, b: mut b)` for a pattern where each binding makes its own choice. A syntax error for
`let mut n` would reject a familiar spelling even though the parser already knows what it means.
[Rust bindings](https://doc.rust-lang.org/book/ch03-01-variables-and-mutability.html) explain why people
will try it. [Go's formatting guidance](https://go.dev/doc/effective_go#formatting)
makes a good case for settling routine choices in a shared formatter.

### A harmless-looking line break can point the error at the next arm

A line starting with a dot continues the previous expression. In a match, removing the comma after
`.On => 1,` makes the parser read the next line's `.Off` as a field on `1`. Both checkers and
the formatter flag the second `=>`. The missing comma is one line above the caret.
[Hype line endings](../DESIGN.md#syntax) and [pattern shorthand](../DESIGN.md#enums).

**Recommendation.** Keep dot continuation for chains. When a new line starts with a dotted name and
ends its apparent pattern at an unexpected `=>`, suggest a comma on the preceding arm. That also
explains why extending leading-dot shorthand from patterns into expressions has a cost here.

### Continuation after a signature has one privileged word

Both checkers reject a new line before `from a` in `fn f(a: &u8, b: &u8) -> &u8 from a { a }`.
The formatter places `uses` on its own line. A fallback starting with `catch` or `else` on the next
line fails too. These are consequences of the newline rule, but the first error says it expected
an item where the reader still sees a signature.

**Recommendation.** Show one long signature with both clauses and a wrapped fallback in the syntax
guide. Keep `from` on the return type's line. It is also an ordinary name, so treating it as a
continuation everywhere would change the parse of an independent call to `from(x)`.
[Formatting rules](../../compiler/hype/fmt/AGENTS.md#the-style).

### A trailing comma depends on which end of a slice is missing

For `xs: &[u8]`, both checkers accept `xs[1,]`, `&xs[1..3,]` and `&xs[..3,]`. The formatter removes
the comma in each. Both checkers and the formatter reject `&xs[1..,]`, while `&xs[1..]` works.
The parser recognizes the open end immediately before `]` only.
[Hype lists](../DESIGN.md#syntax) and [open ranges](../../compiler/hype/syntax/src/parser/expression.hype#L228).

**Recommendation.** Apply the existing trailing-comma rule to every index shape, including a missing
upper bound. Keep this distinct from the [already recorded](../ISSUES.md) question of whether
`(x,)` should be a valid grouping. A slice has an unambiguous meaning here.

### Empty lists and parentheses tell three different stories

The [open examples](../ISSUES.md) reduce to one question. Does the punctuation carry
information? I reran the formatter and tried a named single field as a control.

| Source | What the reader sees after formatting |
| --- | --- |
| `enum A { X(), Y }` | `X()` remains, though the value and pattern must omit the parentheses |
| `let (x,): (u8,) = (42,)` | `let (x): (u8) = (42)`, a scalar throughout |
| `let (x: n,) = (x: 42_u8,)` | `let (x: n) = (x: 42_u8)`, a named tuple throughout |
| Non-generic `A[]` and `f[](A())` | Both empty lists remain. The struct constructor still needs `()` |

**Recommendation.** Omit empty generic lists and empty variant payloads. Require a label for
a tuple of one, as for larger tuples. Reject the comma on a grouped scalar where the author
may have intended a tuple. Keep the comma legal after a named field. The two binding examples
both yielded 42, but only one introduces a field.

### Some conditions require parentheses

Both checkers reject `if x else false { 1 } else { 0 }` for `x: Option[bool]`. Both accept
`if (x else false) { 1 } else { 0 }`. The [parser](../../compiler/hype/syntax/src/parser/expression.hype#L142)
stops before a fallback in a condition. [Conditions](../DESIGN.md#conditions-and-loops) says
there are no parentheses around the condition. Say they are normally optional, and give the
fallback as a case where grouping is required.

Grouping changes the answer even where both forms parse. For `x = Some(false)` and `y = true`,
the interpreter and native program both gave these results.

| Expression | Result | Reason |
| --- | --- | --- |
| `x else false \|\| y` | `false` | The entire fallback is skipped |
| `(x else false) \|\| y` | `true` | The fallback ends before the disjunction |

**Recommendation.** Keep the low precedence, which makes a computed default such as `size else n + 1`
natural. Have the formatter make a Boolean fallback explicit as `x else (false || y)`. Parentheses
that preserve the existing grouping are safer than changing how an existing expression evaluates.

### Combining two guarded arms can change the answer

Both compilers accepted this program. Both runs returned **0**.

```hype
enum Item { Pair(left: u8, right: u8), Empty }
fn main() -> u8 {
    let item = Item.Pair(left: 1, right: 42)
    match item {
        .Pair(left: x, right: 42) | .Pair(left: 1, right: x) if x == 42 => x,
        _ => 0,
    }
}
```

Reverse the alternatives or give each its own arm with the identical guard and body. Both
runs now return **42**. The first pattern originally binds 1. Failing the guard moves on to
`_`, even though the second pattern would bind 42. The checker already rejects a fully
redundant alternative, such as `.Pair(left: x, ..) | .Pair(right: x, ..)`. Partial overlap
remains legal. [Hype guards](../DESIGN.md#enums).

**Recommendation.** Keep one guard evaluation per arm. It matters when the guard has effects.
Show the split form when bindings differ, and have a refactoring tool merge guarded arms only
when the patterns are disjoint and testing them has no effects. Even with equal bindings,
two separate arms can run the guard twice. [Rust](https://doc.rust-lang.org/reference/expressions/match-expr.html#match-guards)
tries the next alternative after a failed guard. [Python](https://peps.python.org/pep-0634/#guards)
takes the first matching alternative before evaluating the guard, as Hype does.

### Two range operators can make a range of ranges

In both runs, `let r = 1_u8..2..(3_u8..4)` and `let r = (1_u8..2)..(3_u8..4)` each gave 4 for
`r.start.start + r.end.start`. The formatter kept the first spelling. Plain `x..y..z` with three
bytes instead produces a type mismatch at `z`. [Syntax](../DESIGN.md#syntax) borrows Rust's precedence,
but [Rust's table](https://doc.rust-lang.org/reference/expressions.html#expression-precedence) requires
parentheses between ranges.

**Recommendation.** Require the second spelling for nesting, as for comparisons. A reader can then
tell at a glance where each endpoint ends. Diagnose a second ungrouped range operator at the dots.

### A raw block still reads a pasted template as Hype

The [block rule](../DESIGN.md#L800) aims to let people paste text. Try returning this
shell fragment as a literal `&Str`.

```hype
fn template() -> &Str {
    """
    send ${status}
    """
}
```

Both checkers look for a Hype variable named `status`. A backslash, a second `$` and
a fourth quote all leave that lookup in place. Bring `status: u8` into scope and the
block has type `Fmt`. The one-line `"send \${status}"` and a block with `send $status`
both pass. The delimiter solves pasted quotes but leaves a second collision.

I paired opening and closing quote runs in the same 477 source files counted below. Of 45
blocks, 44 have no substitution. Only [one manifest test](../../compiler/hype/manifest/src/manifest_edit.hype#L166)
uses `${…}` inside a block. The scan accounted for every run of three or more quotes outside
a block. It excludes the language test suites and external code.

**Recommendation.** Try literal blocks by default and a `$` before the opening quotes to
enable the existing substitutions. This adds one marker at the one interpolated site. A
literal-only marker would ask authors to notice the collision before pasting. The migration
must flag old substitutions, since changing the default silently could print source text.
[C#](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/tokens/interpolated#interpolated-raw-string-literals)
marks interpolated raw blocks with `$` and also counts repeated markers to protect literal braces.
Hype can keep its existing `${…}` boundary. [Blood](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md)
offers raw strings separately and accepts `$name` in ordinary strings. Keeping braces in Hype avoids
the question of how much of `$user.name` to evaluate.

### Extracting interpolated text changes how long it can be used

With `status = 42_u8`, both checkers accept `let text = "send ${status}"` if the binding is
unused. Add `Out.print(text)` on the next line and both say the literal ended while still borrowed.
The [string rule](../DESIGN.md#strings) is a lifetime rule. The declaration alone passes.

**Recommendation.** When this diagnostic involves `Fmt`, show the two choices at the point of use.
Inline the literal as `Out.print("send ${status}")` for a single write, or explicitly allocate
`String.from(heap, "send ${status}")` to keep the message. Inferring an allocation from a
line break would hide both its cost and the choice of allocator.

### Left-to-right assignment is worth keeping

With `a` initially `1_u8`, both runs gave 6 for `a +=` a block that sets `a` to 10 and yields 5.
The plain assignment control gave 5. This matches [Hype's order](../DESIGN.md#syntax). It is a
better teaching example than a diagram of precedence because it distinguishes a read before the
right side from a read after it. Keep the rule and advise against changing the same place in both
operands.

## Reading and writing a call

### The receiver hides a move

Both checkers accepted this program. The interpreter and `hype run` returned 42.

```hype
struct Token { id: u8 }
impl Token {
    fn finish(self: Self) -> u8 { self.id }
}
fn main() -> u8 {
    let token = Token(id: 42)
    token.finish()
}
```

Both also accept `token.move().finish()`. With `token.finish().drop()` and then `token.id`, both
report a moved value. Both `Token.finish(token)` and a free `finish(token)` require `.move()`.
Adding `@derive(Copy)` makes the later read return 42 for `token.finish()`, while the explicit
`token.move().finish()` still ends the binding. The two spellings express different intent for
copyable types. The implicit move is an exception to the [ownership summary](../DESIGN.md#ownership).
It occurs in ordinary code such as [`stream.close()`](../../examples/echo/src/main.hype).

**Recommendation.** Keep the short receiver call for now and state its rule beside argument passing.
A method can borrow, mutate or consume its receiver. Names alone cannot teach this distinction.
[`File.close`](../../library/std/src/fs.hype#L226) consumes the file,
[`Channel.close`](../../library/std/src/channel.hype#L121) borrows the channel so it can still be
drained, and [`TcpStream.finish`](../../library/std/src/net.hype#L252) borrows where `close` consumes.
Show the receiver type in the editor at the call. Requiring the marker everywhere trades a visible
last use for calls such as `stream.move().close()`.

I counted the checked tree from `hype check compiler/hype/driver --dump hir`. Of 13 calls to
`File.close`, 11 take a `Move` as their first operand and two take a `Match`. The one `Channel.close`
takes a shared reference. In the echo server both closes take a `Move`. These are counts of checked
operations, which can include generated calls. In the written source across all four groups below,
only [one call](../../compiler/hype/driver/src/package_graph.hype#L479) puts `.move()` immediately
before a method name. Rust adjusts receivers too. Blood spells `move` on ordinary arguments and
lets a dot call supply a mutable receiver. [Rust method lookup](https://doc.rust-lang.org/reference/expressions/method-call-expr.html)
and [Blood ownership syntax](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md).

The [signature help builder](../../compiler/hype/ide/src/parameters.hype#L74) skips `self` on dot
calls and prints the return type without `from` or `uses`. Keep the cursor on the first written
argument, but show the receiver mode and both clauses beside the call. This would expose the three
facts a short invocation hides, including whether a result keeps an input borrowed.

### The shortest positional calls can be the hardest to read

[`f.line(true)`](../../compiler/hype/fmt/src/formatter/expression.hype#L502) and
[`f.line(false)`](../../compiler/hype/fmt/src/formatter/expression.hype#L554) differ by one bit.
Only the [parameter name](../../compiler/hype/fmt/src/formatter.hype#L195) reveals that it controls
spacing. Both checkers reject `line(is_spaced: true)` as a call with a named argument. In the source
sample, 364 `true` or `false` literals appear directly in positional argument lists. That includes
predicates and enum construction, so it is an upper bound on obvious flags among those literals.

**Recommendation.** Try `f.line(Spacing.Space)` and `f.line(Spacing.Tight)` for a mode. For several
coupled settings, use a record with named fields. Both read in a diff and work with the existing
grammar. Labels on ordinary arguments would make parameter names part of the public API and would
need a rule for calls through `fn` types, which usually omit them. Revisit labels if short,
well-named types still leave common calls unclear. [Rust API guidelines](https://rust-lang.github.io/api-guidelines/type-safety.html),
[Swift's call-site criterion](https://www.swift.org/documentation/api-design-guidelines/) and
[research on argument selection in Java](https://research.google/pubs/detecting-argument-selection-defects/).

### An optional message is a poor reason to add parameter defaults

The [open question](../DESIGN.md#not-decided-yet) uses an assertion message. A default supplies the
missing argument. With a message present, `assert(ok, "${expensive()}")` still calls `expensive()` on
success under [the rules for substitutions](../DESIGN.md#strings). A lazy message changes evaluation
order and needs its own justification. Today `if !ok { panic("${expensive()}") }` already puts the
cost on the failing path.

**Recommendation.** Leave parameter defaults out of the first release. A function also has a value
type. If `read(x)` gains a defaulted second parameter, its old direct calls might survive while a
caller passing `read` to a unary callback breaks. Go gives this exact argument about variadics.
For a group of settings, try a named configuration with a constructor. Hype requires every field in a
literal, so adding a field still breaks external literals. A constructor can keep that choice local.
Blood allows defaults on struct fields, an independent decision. [Go on evolving signatures](https://go.dev/blog/module-compatibility),
[Blood's language guide](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md)
and [Hype function values](../DESIGN.md#closures).

## Async calls and concurrency

### A pair of parentheses can invalidate an async call

Given `async fn read() -> Result[u8, u8] { 42 }`, the Hype compiler and formatter agree
on these expressions in a second async function.

| Expression | Outcome |
| --- | --- |
| `read().await()?` | Accepted, including a line break before the dot |
| `(read().await())?` | Accepted |
| `(read()).await()?` | Rejected because the wait must follow the call directly |
| `read()?.await()` | Rejected because the wait must follow the call directly |
| `read().await?` | Rejected because `await` requires parentheses |

The [language](../DESIGN.md#threads-and-async) has no future value to store. A plain grouping
around a call also creates no value to store. Disallowing that grouping makes adding parentheses
to clarify an expression unsafe as a routine edit.

**Recommendation.** Look through grouping parentheses only. Keep rejecting a stored call and
`read()?.await()`. Waiting produces the result that `?` examines. Of 173 written waits, 54
are immediately under `?`. Keep that order visible and one spelling for a wait.
[Rust's `.await`](https://doc.rust-lang.org/reference/expressions/await-expr.html)
has a different operand rule. Anything implementing `IntoFuture` can be awaited, including
a value named earlier. Copying the shorter spelling would still leave that difference.

### An async function can replace a forwarding closure

I built and ran both spellings with two zero-argument async functions returning 40 and 2.

```hype
let both = Tasks.race(async || first().await(), async || second().await()).await()
```

```hype
let both = Tasks.race(first, second).await()
```

In both programs `both.left + both.right` returned 42. Writing `&mut first` and `&mut second`
by hand failed even though [the parameters](../../library/std/src/tasks.hype#L103) are
`&mut async fn` types.

**Recommendation.** Teach the second call for named functions that fit. Save the closures
for cases that capture data or adapt the results. Both results are still the caller's
responsibility, even for a race. An example with only the winning value would lose precisely
the point of Hype's choice. [Blood's race example](https://github.com/anomalyco/blood/blob/v0.0.22/README.md#race-two-requests)
returns the first result and waits for cancellation of the other request.

### Two kinds of `join` disagree on which results they can hand back

I used the same [must-close handle](#the-short-example-for-cleanup-uses-a-forbidden-separator)
as the left result and a byte as the right, then closed the handle in the caller. Both
checkers refused `Threads.join(|| Handle(id: 40), || 2_u8)`. The Hype checker accepted
the corresponding async closures in both `Tasks.join` and `Tasks.race`. Both native programs
returned 42. A control with two bytes in `Threads.join` returned 42 in both execution paths. Compare
[the thread parameters](../../library/std/src/threads.hype#L25) with
[the task parameters](../../library/std/src/tasks.hype#L93). Only the latter opt into must-close results.

**Recommendation.** Show the reason to choose between the two calls before discussing return
types. Thread jobs must work even in sequence. Tasks can make progress while a sibling waits.
[Zig's `Io` design](https://ziglang.org/download/0.16.0/release-notes.html#Future) draws a
similar line between `async` and `concurrent`. Then investigate whether thread results can
safely accept the same ownership obligation. If they cannot, spell out that independent
restriction on `Threads.join`.

## First programs

### The first successful tour ends in a panic

The [README](../../README.md#use) sends readers to the [tour](../../examples/tour/src/main.hype#L64).
In both runs it printed 16 lines and exited **101** on `steps_to_one(27)`. That overflow is an
intentional lesson. The suggested first run gives the same status as a broken installation might.
The [echo server](../../examples/echo/src/main.hype#L27) has the opposite problem on bad input.

The tour also rebuilds a rectangle field by field to keep using the original. I tried two
alternatives, leaving the overflow demonstration out of each run.

| Call | What changed | Result in both runs |
| --- | --- | --- |
| `rect.grow(&room, 2)` | Borrow the rectangle and construct the result inside `grow` | Same 16 lines, exit 0 |
| `rect.grow(room, 2)` | Derive `Copy` and omit the moves in the tour | Same 16 lines, exit 0 |

**Recommendation.** Make the first run succeed and give the overflow its own deliberate
invocation. Teach the borrowed form first. It keeps the later `room.move()` meaningful and
shows why a function that reads a value usually borrows it. Deriving `Copy` would be a good
second experiment for a type this small.

### The first network example teaches a successful exit on invalid input

I ran a temporary copy of the [echo server](../../examples/echo/src/main.hype#L27) separately with
`x`, `-1` and `65536`. All three wrote the port error to **stdout** and exited **0**. Its `port()`
also turns a failure of `Env.args()` into the same `None`. Missing input already has a valid meaning,
port zero. The two actual failures lose their cause and the shell sees success.

**Recommendation.** Teach [`Result` from `main`](../DESIGN.md#modules) in this example. This
isolated version of the argument path compiled and ran. It uses the language's existing error
reporting and puts the default beside the only case that needs it.

```hype
use core.number.Parse
use std.env.Env
use std.out.Out

fn port() -> Result[u16, &Str]
        uses Env {
    let args = Env.args() catch _ { fail "arguments must be UTF-8" }
    if args.len() < 2 { return 0 }
    u16.parse(args[1]) catch _ { fail "expected a port from 0 to 65535" }
}

fn main() -> Result[(), &Str]
        uses Env, Out {
    Out.print(port()?)
}
```

No argument and `0` printed 0. Inputs `80` and `65535` printed their values. The three invalid inputs
now wrote to stderr and exited 1. A single byte `0xff` as the argument triggered the port message
and exit 0 in the server, and the UTF-8 message and exit 1 in the variant. Both versions ignore
arguments after the first port.

I also built a temporary copy of the complete server with `async fn main(heap: Heap) -> Result[(), StartError]`.
Its error enum kept the [original argument error](../../library/std/src/env.hype#L22), a bad port
and a listen failure with its port and `NetError`. The four invalid inputs exited 1 with empty
stdout. The invalid byte now produced `error: argument 1 is not UTF-8` on stderr. I exercised
only the argument failures in the complete server. No listener was opened.

Rust also lets a [return value determine process status](https://doc.rust-lang.org/std/process/trait.Termination.html).
[Blood's entry point](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/effects.md) gives
unhandled failures a failing exit status.

### A shorter call is already available in the echo server

The [server](../../examples/echo/src/main.hype#L78) writes `stream.write(&room.as_slice()[..len]).await()?`.
I checked a temporary copy with `hype check`. It accepts `stream.write(&room[..len]).await()?` through
[`Vec` range indexing](../../library/core/src/vec.hype#L250). Use that form in teaching code. The
conversion still earns its place in `stream.read(room.as_mut_slice())`, where the whole buffer is
passed. Adding a second slicing feature would solve a problem the language has already solved.

## Returning and handling errors

### One failed read in five languages

These fragments assume an appropriate return type. Look for two separate facts when reviewing
the call. Where does the error go, and who still owns the handle?

| Language | Forward a failed read | What happens to the handle |
| --- | --- | --- |
| [Hype](../DESIGN.md#destructors) | `let n = read()?` | A must-close value must be consumed on that path. An unconditional `defer` works if the function keeps the handle. |
| [Go](https://go.dev/blog/error-syntax) | `n, err := read()` then `if err != nil { return err }` | [Deferred calls](https://go.dev/ref/spec#Defer_statements) run at function exit. Checking an error from close takes more code. |
| [Rust](https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html) | `let n = read()?;` | A [File](https://doc.rust-lang.org/std/fs/struct.File.html) closes on drop. Errors from that close are ignored. |
| [Blood v0.0.22](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/effects.md) | `let n = read()?` with a declared `fails` row | `errdefer` runs on failure. A fallible `defer` can propagate on success. An earlier failure wins. |
| [Zig](https://ziglang.org/documentation/0.17.1/#try) | `const n = try read();` | [`errdefer`](https://ziglang.org/documentation/0.17.1/#errdefer) runs on an error exit from its scope. |

**Recommendation.** Keep Hype's short forwarding path and the separate ownership check.
A reader can see which operation may exit, and a missing close gets a diagnostic there. If
repeated manual cleanup ever warrants `errdefer`, first define what happens when returning a
stored `Result` or an inner `Err` wrapped as success. Blood's fallible cleanup solves a further
problem and requires a policy for competing failures. Adding just a keyword would leave it open.

### A short exit can already fit on one line

Both runs accept `let n = x else return 42`, `let n = x else { return 42 }`, `else break` and
`else fail 42` in the appropriate contexts. The formatter preserves both return spellings.
The [iterator defaults](../../library/core/src/iter.hype#L13) already use the short one.
For a `Result`, `x catch _ { 42 }` works, while `x catch _ 42` and `x catch _ return 42` fail.

**Recommendation.** Teach the short exit after `else` and keep the braces on `catch`. A named error
needs a visible scope, and one grammar for named and discarded errors is easy to remember. Show
both side by side. A block with statements, cleanup or a comment still earns its braces.

### Pattern failure and optional fallback compete for `else`

Blood and Rust allow a refutable binding followed by an exit. In Hype, given
`enum Status { OkAt(n: u8), Missing }`, both checkers parse
`let .OkAt(n) = s else { return 42 }` as a fallback on `s`, then object that `Status` is not an
`Option`. `if s is .OkAt(n) { n } else { 42 }` works. The words look transferable across languages
but the branch belongs to a different operation.

**Recommendation.** Keep `else` attached to the value. When the left pattern is refutable, suggest
`if s is .OkAt(n)` or a `match`. For a long continuation, use `let n = match s { .OkAt(n) => n,
.Missing => return 42 }`. Reusing the same token sequence for a second rule would make reading
`let Some(x) = nested else …` depend on the expected type.
[Blood patterns](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md)
and [Rust let statements](https://doc.rust-lang.org/reference/statements.html#let-statements).

### Empty success depends on how the function exits

Changing the echo server's `return Ok(())` to a bare `return` fails with an expected
`Result[(), NetError]`, found `()` diagnostic. [Errors](../DESIGN.md#errors) promises one automatic
success wrap. A reader needs to know whether a missing expression counts as unit under that rule.

Both checkers gave the same answers for these complete function bodies.

| Body | `-> Result[(), u8]` | `-> Option[()]` |
| --- | --- | --- |
| `{ }` | accepted | accepted |
| `{ () }` | accepted | accepted |
| `{ return }` | rejected | rejected |
| `{ return () }` | accepted | accepted |
| `{ return Ok(()) }` or `{ return Some(()) }`, respectively | accepted | accepted |

**Recommendation.** Keep the explicit early value and improve the diagnostic to suggest
`return ()` for success or presence and `return None` for absence. I first favored wrapping a bare
return too. A counterexample changed my view. A line ending in `return` followed by `fail 5`
currently fails to check. Replacing the first line with `return ()` silently succeeds in both runs,
skipping the failure. Making the bare form succeed would lose that check on a misplaced newline.
The cost of this choice is a small exception when moving the final success into a guard.

### The ban on returning `Err` depends on the spelling of the expression

In a function returning `Result[(), u8]`, both checkers reject `Err(1)` as the final expression and
accept a local `let e: Result[(), u8] = Err(1)` followed by `e`. Forwarding a result is useful. The
rule imposes a special case when inlining a local. An explicit `Ok(())` and an implicit `()` both pass.
[Hype error returns](../DESIGN.md#errors).

There is a more important boundary. With `-> Result[Result[u8, u8], bool]`, both runs returned
`Ok(Err(42))` from a bare `Err(42_u8)`, as verified by matching the result. With `u8` as both
error types, a bare `Err(1)` was rejected. The rule depends on which error type fits. A reader
needs both types to decide whether the line succeeds.

The same issue can change a value silently. Both runs distinguished these functions.

```hype
fn absent() -> Option[Option[u8]] { None }

fn present() -> Option[Option[u8]] {
    let x: Option[u8] = None
    x
}
```

The first returned outer `None`, the second `Some(None)`. Replacing the local with its initializer
changes what the caller sees. This follows the design exactly.

**How often it matters.** The source sample has 41 function declarations with a visibly
nested return type. Of those, 25 put `Option` inside `Result`, 15 put `Result` inside `Option`
and one nests two results. None nest two options. This counts written signatures, so aliases
and generic substitutions can hide others. [`Env.var`](../../library/std/src/env.hype#L65)
spells out `Ok(None)`. The one double result, [`output_of`](../../compiler/hype/driver/src/git.hype#L362),
already uses `Ok(Err(ReleaseError.TooLarge))` for a policy failure and `fail cause` for an I/O error.
The distinction earns its space.

**Recommendation.** Keep direct forwarding of a value of the declared return type. When the success
payload is itself an `Option` or `Result`, try requiring `Some(x)` or `Ok(x)` for promotion. Then
`Ok(Err(42))` shows success even to someone skimming the function. This costs one constructor on
nested paths and keeps the ordinary `-> Result[u8, E]` case short. Rust makes the wrapper explicit
even in the ordinary case. [Rust error propagation](https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html).

### Binding an error is enough to forget it

`fn result() -> Result[u8, u8] { fail 42 }` followed by `let ignored = result()` and no use of
`ignored` runs in both compilers. [Syntax](../DESIGN.md#syntax) promises that discarding a result
takes an explicit `.drop()`. That protection applies to an expression statement. A binding is enough
to satisfy it.

Both checkers refused a bare `result()` statement and accepted `let _ = result()`, `result().drop()`,
`if result() is Ok(_) { return 8 }` and a named binding immediately shadowed before any read.
The wildcard and the test communicate intent. The unread name is easy to create by deleting a line.

**Recommendation.** Describe the existing check as a statement rule. Consider diagnosing an unread
local of type `Result`, including one hidden by a later binding. Keep `.drop()` for deliberate disposal
and `catch _` for recovery. A rule for every unused binding would also catch objects kept alive for
cleanup. Blood warns on selected handlers that swallow failures. Hype can target the case where
the programmer supplied no handler at all. [Blood failure handling](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/effects.md).

## Cleanup

### `defer` remembers a binding and reads its final value

In this block, with `set(to: &mut u8, v: u8)` assigning through `to`, both runs left `result` equal
to **2**. Name lookup chooses the original `n`. The deferred call reads its new value at block exit.
The later `let` creates a different binding.

```hype
mut result = 0_u8
{
    mut n = 1_u8
    defer set(&mut result, n)
    n = 2
    let n = 3_u8
    n.drop()
}
```

**Recommendation.** Keep late evaluation. It lets a file stay usable until its deferred close.
Show this example near the first `defer` and show `let saved = n` for a snapshot. Go saves argument
values when it encounters the call and runs it at function exit. Zig evaluates the expression on
scope exit. Hype's call shape looks like Go's while its timing follows Zig.
[Hype cleanup](../DESIGN.md#destructors), [Go defer](https://go.dev/ref/spec#Defer_statements)
and [Zig defer](https://ziglang.org/documentation/0.17.1/#defer).

### The short example for cleanup uses a forbidden separator

[Destructors](../DESIGN.md#destructors) shows `check(&file) catch e { file.close(); fail e }`.
[Syntax](../DESIGN.md#syntax) excludes semicolons. That is exactly where a newcomer needs a
copyable example of two statements inside an expression. Put the close and the failure on separate
lines. Blood keeps compilable examples alongside its guides. A small collection of complete Hype
examples would also make it cheap to check the parts of the design people paste into programs.
[Blood's guide checks](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/README.md).

Here is the version I ran, with `@must_close struct Handle { id: u8 }`, a consuming `close`
and a validator that fails with 5 for id zero.

```hype
fn open(n: u8) -> Result[Handle, u8] {
    let h = Handle(id: n)
    valid(&h) catch e {
        h.close()
        fail e
    }
    h.move()
}
```

Both runs produced 42 by adding the error for zero to the id of a successful handle, 37,
closed by its caller. Replacing the handler with `valid(&h)?` produced a must-close error
at the `?`. Adding `defer h.close()` to that version produced a use after move on success.
These are helpful errors. Of 73 written dot calls named `close`, 12 lie in a `defer` and
none inside a `catch` handler. This search includes unrelated methods and misses cleanup
through helpers such as [`end(child.move())`](../../compiler/hype/driver/src/git.hype#L404)
in a match arm. Keep the explicit handler until the repeated case is clearer.

### A deferred close can discard a failure more easily than propagate it

For `fn close() -> Result[(), u8] { fail 5 }`, both checkers reject `defer close()?` with
two complaints. One says that `defer` takes a call. The other identifies the real problem,
an exit from the deferred call. For `defer close()` both suggest discarding the result with
`.drop()`. Following that advice made a function returning `Result[(), u8]` report success in
both runs despite the failure. Even a local `defer close() catch _ { }` fails the call rule.

**Recommendation.** Lead with the exit error and show how to finish a fallible write
explicitly before returning. A deferred failure would need a rule for an earlier failure
and another for an already prepared must-close return value.

## What a number promises

### A minus sign can apply after the method call

The [numbers rule](../DESIGN.md#numbers) makes the minus part of a literal so `-128_i8`
fits. The [precedence rule](../DESIGN.md#syntax) makes a method call bind more tightly.
I checked the [reported example](../ISSUES.md#a---before-a-number-takes-in-the-method-call-after-it)
with both possible groupings. Both execution paths and the formatter preserve the difference.

| Expression | Value |
| --- | ---: |
| `-2.5_f64.floor()` | −2.0 |
| `-(2.5_f64.floor())` | −2.0 |
| `(-2.5_f64).floor()` | −3.0 |

**Recommendation.** Keep ordinary prefix precedence and state the minimum integer as the
special case for range checking. Print the middle spelling for the first. Treating a minus
as part of the receiver only for digits would make substituting a variable change the answer.
[Rust](https://doc.rust-lang.org/reference/expressions/operator-expr.html#overflow) separates
that overflow exception from ordinary precedence.

### The same word means an infallible trait and a conversion that can panic

Both runs of `u8.from(256_u16)` panicked with integer overflow, status 101. In a `comptime`
binding both checkers caught the overflow. Meanwhile `convert[u16](42)` for
`fn convert[T: From[u8]](n: u8) -> T { T.from(n) }` fails at the bound even though every
`u8` fits in a `u16`. The [numeric built-in](../DESIGN.md#numbers) and
[the trait](../../library/core/src/convert.hype) deliberately have different contracts.
At the call, `T.from(x)` gives no clue which one applies.

**Recommendation.** Try reserving `from` for infallible conversions, including lossless numeric
widening through the trait. Give the panic-on-overflow numeric operation a distinct name such as
`u8.cast(n)`. Keep `checked_from` for a caller that handles the failure. This is a larger migration
than an extra example in the guide, and generic conversion would need one coherent set of impls.
[Rust's `From` contract](https://doc.rust-lang.org/std/convert/trait.From.html) makes the infallible
promise available to generic code.

### A checked conversion can still lose information

| Expression | Observed value |
| --- | --- |
| `u8.checked_from(256_u16)` | `None` |
| `u8.checked_from(-0.75_f64)` | `Some(0)` |
| `u8.checked_from(255.75_f64)` | `Some(255)` |
| `f32.checked_from(16_777_217_u32)` | `Some(16_777_216.0)` |

The integer check is on the value after truncating toward zero. At 2²⁴ adjacent positive `f32`
values are two apart. The integer between them rounds to the even significand. Both execution paths
agreed. An integrality or exactness check needs a different contract.

**Recommendation.** Keep range checking and show the negative fraction and the precision boundary
beside it. Use a named validation function when a program requires an exact conversion. The
distinction matters when a size or index is read from a format that stores every number as a float.

### Two ways to read the same magnitude disagree about overflow

This goes beyond rounding a low bit. Both runs gave the following results. The infinity test compared
the converted value with `1.0_f32 / 0.0`.

| Path | `1e100` | `1e-100` |
| --- | --- | --- |
| `f32.parse(text)` | `Err(.OutOfRange)` | `Ok(0.0)` |
| `f32.checked_from(value_f64)` | `Some(inf)` | `Some(0.0)` |

Plain `f32.from(1e100_f64)` also gave positive infinity. A parser that first reads into a wider type
can therefore accept an input rejected by the destination parser. The [numbers section](../DESIGN.md#numbers)
says both that conversions check fit and that conversion to a float rounds. It needs an explicit rule
for a finite input that rounds to infinity.

**Recommendation.** Treat finite-to-infinite overflow as out of range in checked conversion. Apply
the ordinary panic rule to its trapping counterpart. Handle a source already equal to infinity
separately, since the destination represents it. The alternative is to retain IEEE rounding through
infinity and state explicitly that `checked_from` on a floating destination accepts this overflow.
The first option keeps both paths consistent for out-of-range finite input.

The current result is defensible for a plain cast. Rust specifies signed infinity on floating
narrowing overflow, and Zig separates precision-losing `@floatCast` from widening coercion. Go
requires a constant to round without overflow to be representable, while a run-time integer
conversion can drop bits. Hype already has a separate wrapping operation and a checked one.
Those names give it room to distinguish the guarantees.
[Rust numeric casts](https://doc.rust-lang.org/reference/expressions/operator-expr.html#numeric-cast),
[Zig `@floatCast`](https://ziglang.org/documentation/0.17.1/#floatCast),
[Go representability](https://go.dev/ref/spec#Representability)
and [Go conversions](https://go.dev/ref/spec#Conversions_between_numeric_types).

### Extracting a literal can lose its type

Both runs accept `fn main() -> u8 { 42 }`. Extracting `let n = 42` and ending the function in
`n` loses the context. Both checkers ask for a type. In the source sample 920 of 12,841 integer
literal nodes carry an explicit integer suffix. Keep the [no-default rule](../DESIGN.md#numbers)
and teach `let n = 42_u8` at the first extraction. A default would silently choose a type when the
author moved the expression. The figure counts written suffixes, including voluntary ones.

## What the source actually uses

I counted nodes in `hype syntax` for all 477 tracked `.hype` files under `src/` in the Hype compiler,
both libraries and the examples, including tests in those files. This counts written code once,
before generic instantiation. The compiler supplies 365 of the files. These frequencies describe this
repository and are weak evidence about applications.

| Syntax | Compiler | Core | Std | Examples | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| `?` | 906 | 17 | 249 | 3 | 1,175 |
| `else` on an option | 829 | 16 | 60 | 1 | 906 |
| `catch` | 98 | 1 | 21 | 5 | 125 |
| Of those, `catch _` | 97 | 1 | 18 | 4 | 120 |
| Of those, `catch _ { return None }` | 15 | 0 | 2 | 3 | 20 |
| `.move()` | 1,027 | 59 | 83 | 4 | 1,173 |
| `.drop()` | 696 | 5 | 105 | 0 | 806 |
| `.await()` | 0 | 0 | 165 | 8 | 173 |
| Of those, immediately followed by `?` | 0 | 0 | 51 | 3 | 54 |
| `is` tests | 1,506 | 13 | 124 | 0 | 1,643 |
| `from` clauses | 31 | 2 | 13 | 0 | 46 |
| `defer` | 2 | 0 | 34 | 0 | 36 |

**Five handlers bind the error.** Eight of the 120 wildcard handlers have an empty block.
Twenty turn failure into absence with an early return. A discard of the error payload often does
useful work. Keep the visible `_` for that choice. The counts argue against adding a second spelling
for a handler, especially one that silently treats absence and failure alike.
[Zig's `orelse` and `catch`](https://ziglang.org/documentation/0.17.1/#Precedence) also keep them
distinct. [Blood's `??`](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/effects.md) handles
both failure and absence.

### A value after `break` would miss most of the examples that suggest it

I looked for a direct assignment followed immediately by a `break` in the same statement list.
Of 243 breaks, 30 had that shape. The nearest enclosing loop was a `for` in 25, a `while` in four
and a plain `loop` in one. This is a proxy for hand-written loop results. Some assignments also
update state that has to survive the loop. Both checkers rejected `let n = loop { break 42 }`.

**Recommendation.** Keep the current rule. A Rust-style value from `loop` addresses only one of
those sites. A `for` also needs an answer when the input is empty. For the recurring search shape
in [pattern checking](../../compiler/hype/sema/src/check/pattern.hype#L869) try the existing
[`Iterator.find`](../../library/core/src/iter.hype#L29) first. I tried
`let found = xs.iter().find(|b| b.name == name) else return 0` with two matching records
in a slice. Both runs returned the first token, 42. Blood supports loop results and
`for` with `else`, which cover more cases at the cost of more control-flow rules.
[Rust loops](https://doc.rust-lang.org/reference/expressions/loop-expr.html)
and [Blood loops](https://github.com/anomalyco/blood/blob/v0.0.22/docs/guide/language.md).

### Keep the move visible in `x: x.move()`

There are 8,321 labeled nodes whose value is the same simple name as the label, including patterns.
The [`x:` shorthand](../DESIGN.md#structs-and-methods) compresses that case. Another 317 labels
have exactly the shape `x: x.move()`. Dropping the second name there would hide a move. Keep the
shorthand's meaning stable when the field changes from a copyable value to an owned one.

## How to test readability before changing the language

A passing compiler check establishes behavior. The counts say where a change would land.
Neither measures whether people predict the right outcome. I would start with four short
reading tasks on plain text, following the [Rust style guide's emphasis on diffs and diagnostics](https://doc.rust-lang.org/style-guide/principles.html)
and the [PLIERS approach to testing language designs](https://arxiv.org/abs/1912.04719).

| Ask the reader to predict | Compare | What to record |
| --- | --- | --- |
| Which function runs after an import? | `job.run()` and `(job.run)()` | Wrong target, or need to open another file |
| Which arm returns 42? | Two guarded arms and their combined form | Whether the second pattern is retried |
| Which value reaches the caller? | Extracted `None` and explicit `Some(None)` | Confusion between a missing result and a missing payload |
| What text is printed? | The pasted shell block and a literal block with explicit interpolation opt-in | Accidental evaluation or unwanted literal output |

Give each reader one version first and vary which one across readers. Ask for the answer and
a small edit that preserves it before showing the compiler output. Record wrong predictions,
time and help requested separately. Recheck with editor assistance where the remedy depends
on it. These are proposed tests. No user study was run.
