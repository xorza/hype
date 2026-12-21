//! The `hype` executable. It reads the command line and runs the compiler's stages in order; each
//! stage lives in its own `hyperion_*` crate.

// Only the test harness lints it, where `main` is not the entry point.
#[cfg_attr(
    test,
    expect(
        clippy::missing_const_for_fn,
        reason = "empty until the first stage exists; the expectation fails once `main` has a body"
    )
)]
fn main() {}
