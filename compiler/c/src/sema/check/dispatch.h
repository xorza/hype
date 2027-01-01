#pragma once
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/brought.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

Function *receiver_method(Checker *c, Type owner, const Token *at);
bool possible_method(Checker *c, Type owner, const Token *at);
// The traits that give `owner` a function of the name at `at`, and that the file does not name.
Brought traits_brought(Checker *c, Type owner, const Token *at);
// The narrowest group of number types, by its trait, that a bound holds the parameter `type` to.
Lang numbers_bounding(Checker *c, Type type);
// The function that the blocks of numbers give `owner`, a parameter that a bound holds to one.
// Whether a trait gives `owner` a function by the name at `at` that runs where the body being
// checked does, and `own`, the type's, does not: the processor and a GPU each have their own `sin`.
bool trait_suits_better(Checker *c, Type owner, const Token *at, const Function *own);
Function *number_method(Checker *c, Type owner, const Token *at);
Function *bound_method(Checker *c, Type owner, const Token *at);
Function *trait_method_of_type(Checker *c, Type *owner, const Node *base, const Token *at);
