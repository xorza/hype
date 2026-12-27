# To do

## Language

- destructor actions
- `#[track_caller]`

## Tests

- as many runners as threads
- harness in Hype
- review ci

## Libraries

For desktop apps and games first, in this order:

- time zones
- Unicode's rules for text: boundaries of graphemes, words and lines, normal forms, right to left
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
- no wide copy of a fresh enum
- failed `assert` out of loops
- `Simd.le_each` without inversions
