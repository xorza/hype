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
- an owned object of Objective-C, and of COM, that ends by itself, in `window` and `gpu`

Later:

- JPEG XL, OpenEXR
- Opus or MP3, read
- PostgreSQL client

drop() like move - once in chain and make drops explicit?
- linter or build dryrun - authoritative
