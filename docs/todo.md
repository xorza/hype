# To do

## Language

- destructor actions
- `#[track_caller]`
- warning when effect is not used
- deref?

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

drop() like move - once in chain and make drops explicit?
- linter or build dryrun - authoritative
swizzles and other gpu only conveniences and syntax
compitime struct with flags like test and comptime heap
export struct Mesh<V> { private: () } - whats that empty private
