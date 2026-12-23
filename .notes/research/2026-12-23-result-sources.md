# What the result of a function refers to

2026-12-23, on the working tree after `296e54a`. The borrow check of the compiler in Rust was made to print, for each body
whose result holds a reference of the call's, the parameters its signature holds the result to and those the body gives
back. It was run on the packages of `workspace.hype`: the library, the compiler in Hype and `examples/tour`. A trait's method
with no body, an intrinsic and a `fn` type have no body, so they are not counted.

| Signature | Bodies |
| --- | --- |
| Function, no `from`, one parameter that holds a reference | 58 |
| Function, no `from`, several | 4 |
| Function with a `from` | 6 |
| Method, no `from`, held to `self` | 152, 10 of them one generic method |
| Operation of an effect, held to a parameter | 1 |

In no function does a parameter given by value hold a reference beside or in place of one that is a reference.

## Several parameters and no `from`

| Function | Held to | Gives back |
| --- | --- | --- |
| `text_of(wanted, room)`, `std` | both | both |
| `Parser.new(heap, ast, text)`, `syntax` | `ast`, `text` | both |
| `binding_name(hir, program, id)`, `sema` | `hir`, `program` | `program` |
| `difference(heap, ast, text, formatted)`, `fmt` | `ast`, `text`, `formatted` | none: literals |

The default holds the caller to more than the body gives back in two of the four.

## Results that refer to nothing lent

- Literals and names known at compile time: `trait_word(program, def)` in `sema`, `sections(heap, object, text)` in `link`,
  `Node.name(&self)` in `syntax`, and `difference` above.
- What the system started the program with: `Env.var(name)` of the library is held to `name`, and gives a text of the
  environment, which stays for as long as the program runs. `Env.args()` is lent nothing, so its result is free already.

Checked with a package of its own, each an error now:

```hype
fn named(shape: &mut dyn Shape) uses Out {
    let name = shape.name()       // fn name(self: &Self) -> &Str, a literal in every impl
    shape.grow()                  // error: `shape` is lent, and the loan is still used
    print(name)
}

fn home() uses Env, Out {
    mut key = [0x48_u8, 0x4f]
    let name = Str.from_bytes(&key) else { return }
    let value = Env.var(name) catch _ { return }
    key[0] = 0x49                 // error: `key` is lent, and the loan is still used
    print(value else "none")
}
```

A function that takes a view by value beside a reference, `fn silent(view: View, n: &Str) -> &Str`, is held to `n` alone
with no word that `view` was passed over.

## Other languages

- **Rust** takes a lifetime left out from the one input that has one, or from `&self`, and is an
  [error](https://doc.rust-lang.org/reference/lifetime-elision.html) otherwise. At first every one was written; the
  [RFC](https://rust-lang.github.io/rfcs/0141-lifetime-elision.html) that let them be left out did it for the noise. `'static`
  is what lives as long as the program.
- **Blood**, at [`82124c4`](https://github.com/anomalyco/blood/tree/82124c4), read and not run: a function with a body has its
  sources inferred from it, so an edit there can fail a caller, as its
  [rules](https://github.com/anomalyco/blood/blob/82124c4/docs/features/ownership-spec.md) say. An operation with no body
  takes the one parameter that can lend, or a trait's one `Self`, and is an error where several can. `from {}` says that a
  result borrows nothing. `from` names parameters alone, no service.
