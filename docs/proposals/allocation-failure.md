# A failed allocation is an error

A program survives any allocation that fails, and says how much it may take. Whatever asks for memory gives a `Result`. What is left is to hold each part to it, and the costs.

## What it looks like

```
fn main{Net, Usage}(heap: Heap) -> Result<(), Error> {
    Usage.limit_heap(2 << 30)                            // of the whole program; none until it is set
    ...
}

fn answer(heap: Heap, request: &Request) -> Response {
    let limited = Limited.new(heap, 64 << 20)            // of this request alone
    render(&limited, request) catch _ { Response.too_large() }
}

fn render<A: Alloc>(alloc: A, request: &Request) -> Result<String<A>, OutOfMemory> {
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

// the containers, and so on for each call that may ask for memory
fn push(self: &mut Self, value: T) -> Result<(), OutOfMemory>
fn get_or_make(self: &mut Self, key: K, make: fn() -> V) -> Result<&mut V, OutOfMemory>
fn collect<A: Alloc>(self: Self, alloc: A) -> Result<Vec<Self.Item, A>, OutOfMemory>
fn Box.new(alloc: A, value: T) -> Result<Box<T, A>, OutOfMemory>
fn String.from<T: Show>(alloc: A, value: T) -> Result<String<A>, OutOfMemory>
```

`new` of a container keeps its type, as it asks for nothing. So does that of an `Arena`.

## Decisions

- **Every allocator reports it, the heap too.** One rule, as Zig has it, and it reaches what takes a `Heap` alone: files, `tls` and `http`.
  - Refused: `try_` calls beside those that panic, as [Rust's](https://rust-lang.github.io/rfcs/2116-alloc-me-maybe.html), two ways to do one thing, by which a library still ends the program; a failure type that belongs to the allocator, by which code on the heap still panics.
  - Cost: some 7,300 functions of ours of 23,200 come to give a `Result`, as a function that calls one that allocates is one too.
- **The heap has a limit that a program may set, as Linux seldom refuses memory.** It [grants more than it has](https://docs.kernel.org/mm/overcommit-accounting.html) and kills the process that touches it: a program held to 200 MiB by a cgroup died with status 137 and no panic. How it is held is in the [rules of `std`](../../library/std/AGENTS.md#the-heap).
- **What failed changes nothing, and a value that was to be added ends**, as in [the `Vec` of Rust in Linux](https://rust.docs.kernel.org/src/kernel/alloc/kvec.rs.html). Who wants to keep it calls `reserve` first. A must-close value is given back, as by `Leases.put`.
- **An error type that holds it has a variant `OutOfMemory` and a `From`**, so `?` converts it as any other. A function that gave an `Option` and allocates gives a `Result` of one, as `None` would say that there is no such value.
- **A text reports once, at its end.** `Show` and `Writer` stay as they are: the `String` that is written to keeps that it failed, takes no more, and `append` says so.
- **A closure given to `map` that allocates gives way to a loop**, in which `?` leaves the function around it. One given to what hands on whatever it gives, as `Mutex.lock` or `Tasks.join`, gives a `Result`, and the `?` stands after that call.
- **`Tasks.each` has room for a run before it asks for the next item**, so it holds no item that it can not hand over. Where there is none it waits for one that runs to end, and goes on with its room. It gives the error where none runs.
- **A destructor asks for no memory**, as it has nowhere to report to. Eight of `gpu` and `window` do, as each gives back by a queue that may grow: what they need is asked for as the thing is made.
- **The language server has a [limit of its heap](../../compiler/hype/lsp/AGENTS.md)**, 4 GiB.
- **Two panics stay**: a program out of stack, and one that has no memory to start its runtime, before `main`.

## Batches

What is left, the change itself being made.

1. **Each n that may fail is tried**, by `core.failing_alloc`, which refuses the nth block, or the nth and all after it, and holds a run to giving back what it took, as Zig's `checkAllAllocationFailures`. The connections of `http` are left, and with them what a sweep of the heap found and no test holds yet:
   - An answer of HTTP/1.1 whose head finds no memory is given up, and nothing goes out behind it.
   - A connection of HTTP/2 for whose requests there is no room ends, and its client does not wait for its time.
   - A body whose unpacked bytes find no memory gives that error from there on, and none of the next bytes.
2. **The costs are measured against those of `c8e63e89d`**: the size of `hype`, its time to check and build itself, and the time of the gate. An increase that is not reasonable is mended before the merge.

## Found

- `Watch.start` on Linux keeps its file open where its record finds no memory, and on macOS and Windows it panics: `library/std/src/watch/`.
- `Scheduler.room` panics where a file or a socket is opened after `main` has started: `library/std/src/tasks/scheduler.hype`.
- The verifier of macOS, the alarm of its loop and the objects of Wayland panic without memory: `library/tls/src/verification/apple.hype`, `library/window/src/macos/loop_alarm.hype`, `library/platform/src/linux/wayland.hype`.

Then `DESIGN.md` has the rules under "Allocators", and this file is deleted.
