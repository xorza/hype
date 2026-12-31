#pragma once
#include "base/arena.h"
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

bool c_field(Type type);
void external_type(Checker *c, const Node *at, Type type);
const char *module_path(Arena *arena, const Module *module);
const char *qualified_name(Arena *arena, const Checked *checked, const Module *module,
                           const char *identifier);
// What `f` takes and gives, for one that calls it: the body of one that is brought is checked from
// here on.
void signature(Checked *checked, Function *f);
// The function of the library that `lang` marks, for one that calls it: null where none is.
Function *lang_function(Checked *checked, Lang lang);
// As `signature`, for one that calls nothing.
void read_signature(Checked *checked, Function *f);

bool c_pointer(Type type);
Checker signature_context(Checked *checked, Function *f);
void function_bounds(Checker *c, Function *f);
