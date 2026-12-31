#pragma once
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "syntax/node.h"

// The MIR of the function that `f` is an instance of, with the arguments put in, kept in `storage`.
Mir *instance_mir(Arena *arena, Function *f, Arena *storage);
// Whether a body holds or measures a type past the limit, as one of a generic function may once the
// arguments are put in, or makes a closure of captures past it.
bool holds_too_large(const Mir *mir);
// Whether it is made: an instance that holds a type past the limit is not.
bool instantiate_body(Checked *checked, Function *f);
void note_instance(const Function *f, size_t first);
// Keeps the problems of the file of `f` from `first` on as those of a declaration, which no
// instance that needs it is noted in. Nothing for an instance.
void note_declaration(const Function *f, size_t first);
// Tells that `call` makes an instance of `name` that is refused for `reason`, and by which calls
// `last` came to be.
void refuse_instance(Arena *arena, const Function *caller, const char *name, const Function *last,
                     const Node *call, const char *reason);
