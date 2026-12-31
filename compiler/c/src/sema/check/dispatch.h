#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/brought.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

Function *receiver_method(Checker *c, Type owner, const Token *at);
bool possible_method(Checker *c, Type owner, const Token *at);
// The traits that give `owner` a function of the name at `at`, and that the file does not name.
Brought traits_brought(Checker *c, Type owner, const Token *at);
Function *bound_method(Checker *c, Type owner, const Token *at);
Function *trait_method_of_type(Checker *c, Type *owner, const Node *base, const Token *at);
Function *named_method(Function *list, const char *name);
Function *method_of(const Trait *trait, const char *name);
Function *resolve_method(Arena *arena, Function *instance);
