# A failed allocation is an error

A program survives any allocation that fails. Whatever asks for memory gives a `Result` now. A program cannot yet say how much it may take, and the library's connections take the heap alone.

## What it looks like

```
fn main{Net}(heap: Heap) -> Result<(), Error> {
    heap.set_limit(2 << 30)                              // of the whole program; none until it is set
    ...
}

fn answer(heap: Heap, request: &Request) -> Response {
    let limited = Limited.new(heap, 64 << 20)            // of this request alone
    render(&limited, request) catch _ { Response.too_large() }
}

fn render<A: Alloc + Copy>(alloc: A, request: &Request) -> Result<String<A>, OutOfMemory> {
    mut out = String.new(alloc)                          // takes no memory yet, so it can not fail
    out.append("<h1>${request.title}</h1>")?
    Ok(out.move())
}
```

## The types

```
// core.alloc
export struct OutOfMemory { }

export unsafe trait Alloc {
    fn alloc(self: &Self, size: usize, align: usize) -> Result<*mut u8, OutOfMemory>
    unsafe fn free(self: &Self, pointer: *mut u8, size: usize, align: usize)
}

/// Gives what `A` does, up to a number of bytes in use at once. It is used by a `&`, as an `Arena`.
export struct Limited<A: Alloc> { alloc: A, left: Atomic<usize> }

// the containers, and so on for each call that may ask for memory
fn push(self: &mut Self, value: T) -> Result<(), OutOfMemory>
fn get_or_make(self: &mut Self, key: K, make: fn() -> V) -> Result<&mut V, OutOfMemory>
fn collect<A: Alloc>(self: Self, alloc: A) -> Result<Vec<Self.Item, A>, OutOfMemory>
fn Box.new(alloc: A, value: T) -> Result<Box<T, A>, OutOfMemory>
fn String.from<T: Show>(alloc: A, value: T) -> Result<String<A>, OutOfMemory>
```

`new` of a container keeps its type, as it asks for nothing. That of an `Arena` asks for its cursor, and gives a `Result`.

## Decisions

- **Every allocator reports it, the heap too.** One rule, as Zig has it, and it reaches what takes a `Heap` alone: files, `tls` and `http`.
  - Refused: `try_` calls beside those that panic, as [Rust's](https://rust-lang.github.io/rfcs/2116-alloc-me-maybe.html), two ways to do one thing, by which a library still ends the program; a failure type that belongs to the allocator, by which code on the heap still panics.
  - Cost: some 7,300 functions of ours of 23,200 come to give a `Result`, as a function that calls one that allocates is one too.
- **The heap has a limit that a program may set, as Linux seldom refuses memory.** It [grants more than it has](https://docs.kernel.org/mm/overcommit-accounting.html) and kills the process that touches it: a program held to 200 MiB by a cgroup died with status 137 and no panic. The limit is on the pages of the heap, so it is looked at where pages are mapped and not at each allocation. Stacks and what a C library takes are not in it.
  - Refused: a limit taken from the container by itself, as [.NET](https://devblogs.microsoft.com/dotnet/running-with-server-gc-in-a-small-container-scenario-part-1-hard-limit-for-the-gc-heap/) does, a file read at each start and a failure at a number nobody wrote.
- **`Limited` is for one part of a program**, as the heap's limit lets one request take what all others need.
- **What failed changes nothing, and a value that was to be added ends**, as in [the `Vec` of Rust in Linux](https://rust.docs.kernel.org/src/kernel/alloc/kvec.rs.html). Who wants to keep it calls `reserve` first. A must-close value is given back, as by `Leases.put`.
- **An error type that holds it has a variant `OutOfMemory` and a `From`**, so `?` converts it as any other. A function that gave an `Option` and allocates gives a `Result` of one, as `None` would say that there is no such value.
- **A text reports once, at its end.** `Show` and `Writer` stay as they are: the `String` that is written to keeps that it failed, takes no more, and `append` says so.
- **A closure given to `map` that allocates gives way to a loop**, in which `?` leaves the function around it. One given to what hands on whatever it gives, as `Mutex.lock` or `Tasks.join`, gives a `Result`, and the `?` stands after that call.
- **`Tasks.each` has room for a run before it asks for the next item**, so it holds no item that it can not hand over. Where there is none it waits for one that runs to end, and goes on with its room. It gives the error where none runs.
- **A destructor asks for no memory**, as it has nowhere to report to. Eight of `gpu` and `window` do, as each gives back by a queue that may grow: what they need is asked for as the thing is made.
- **A closure may state its result, `|x: i32| -> Result<i32, OutOfMemory> { … }`, and its body is a block then**, as in [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html), where the block tells the end of the type. The user's choice. A closure that a `let` holds has no other place that says what a `?` in it leaves with: 72 of some 390 had to be written in another way for this change, 26 of them as a function that is given what they captured.
  - Refused: `let f: &fn(i32) -> R = |x| …` for one that captures, by which a reference is to a value with no name.
- **The language server has a limit of its heap, 4 GiB, and ends at it**, so that a mistake in it takes the server and not the machine. The user asked for a limit; the number is a proposal. It takes 1.2 GB at most for the 248,000 lines of this repository, and no more after 24 edits, so the limit is near 850,000 lines. It is far above what is needed, as an editor that starts the server again would only meet it again.
- **Two panics stay**: a program out of stack, and one that has no memory to start its runtime, before `main`.

## Batches

What is left, the change itself being made.

1. **What a library exports takes any allocator**, so a program may give it an arena, and a `Limited` once there is one. Each exported function and type that holds a `Heap` is looked at, those of `crypto`, `gpu` and `window` first, and what a connection of `tls` or `http` holds too, which `library/AGENTS.md` keeps on the heap today. Two reasons remain for a `Heap`: an operation of an effect or of a `dyn`, whose table has one function for all, and what `Decode` or `Args` fills, as the type that is read names its allocator itself.
2. **`Limited`, and the heap's limit**, and with it that of the language server.
3. **Each n that may fail is tried**, by `core.failing_alloc`, which refuses the nth block, or the nth and all after it, and holds a run to giving back what it took, as Zig's `checkAllAllocationFailures`. The writers of `serial` and of `archive` and the unpackers of `compress` are run by it already. The containers and what batch 1 has take any allocator come next, and with them what a sweep of the heap found and no test holds yet:
   - An answer of HTTP/1.1 whose head finds no memory is given up, and nothing goes out behind it.
   - A connection of HTTP/2 for whose requests there is no room ends, and its client does not wait for its time.
   - A body whose unpacked bytes find no memory gives that error from there on, and none of the next bytes.
   - `Authorities.add_pem` and `Trust.add_pem` trust none of a text that they fail on.
   - `Watch.next` tells after an error what it had not told.
4. **A closure states its result**, in both compilers, `hype fmt`, the grammars of the editors and `DESIGN.md`, and the functions that stood in for closures are closures again where that reads better.
5. **The costs are measured against those of `c8e63e89d`**: the size of `hype`, its time to check and build itself, and the time of the gate. An increase that is not reasonable is mended before the merge.

Then `DESIGN.md` has the rules under "Allocators", and this file is deleted.
