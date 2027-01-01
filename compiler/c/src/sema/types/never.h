#pragma once
#include "sema/program/checked.h"

// Whether some type is of two impls of a trait: none, none so far, as another package may add an
// impl by which one is, or some.
typedef enum { NONE_COMMON, NONE_YET, SOME_COMMON } Common;

// Whether some type is of both the impls `a` and `b` of one trait: none where no arguments fit both
// headers, or where those that do leave a bound of one that never holds. What an impl elsewhere may
// come to say is no reason, as [Rust](https://rustc-dev-guide.rust-lang.org/coherence.html) has it.
Common common_type(Memory *memory, const Implementation *a, const Implementation *b);
// Whether a bound of `impl` never holds where its header is `args`.
bool never_given(Memory *memory, const Implementation *impl, Generics args);
