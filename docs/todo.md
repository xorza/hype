# To do

## Language

- destructor actions
- `#[track_caller]`
- warning when effect is not used
- deref?

## Around the compiler

- executables of `hype` to download, which CI builds on each system
- documentation made from a package, in Markdown, of what it exports
- a guide for who starts: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be closed
- linter or build dryrun - authoritative
- VS Code starts `hype lsp`, as Zed does
- LLDB shows an enum right, with no script: by its source it may take the wrong tag where that is not the first field, not tried. By a form that gdb reads too, one of its own for a `dSYM`, a script that comes with `hype`, or a change of LLDB

## Tests

- as many runners as threads
- harness in Hype
- benches
- single-threaded check

## Libraries

For desktop apps and games first, in this order:

- fonts and text layout
- drawing in 2D on the GPU, SVG icons too
- KTX2, for the `Bc` textures that `gpu` takes
- glTF, read
- audio output, and WAV and FLAC read
- UI, with accessibility
- WebP, GIF and moving PNG, by one type for frames
- Radiance HDR, by float samples in `Image`
- regex, linear time
- WebSocket
- CSV and XML

Later:

- JPEG XL, OpenEXR
- Opus or MP3, read
- PostgreSQL client

## Faster code

- byte loads joined into one
- `Array.filled(0)` as one fill
- failed `assert` out of loops
- `Simd.le_each` without inversions
- if .Variant == .. else 0; - conflicts with is?

memory limited gates
all effects - immutable by & with interior mutability by design
ooms - results with errors
force Ok() and Some() return form or return at the end
std - optional
ndim arrays
drop() like move - once in chain and make drops explicit?
|kind: Kind, size: u64| -> Result<Head, OutOfMemory> { change closure syntax to fn(..)-> ... {}
failed tests write to fs and need git comparison after run, maybe result shoould be in the same file as test


?? 5. **An earlier `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's.
