#pragma once
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

void check_association(Checker *c, const Implementation *impl, Association *assoc,
                       const Node *decl);
// Holds `type`, which is given at `at` for the associated type that `decl` declares, to what the
// trait of `of` says of it.
bool hold_association(Checker *c, const Bound *of, Type type, const Node *decl, const Node *at);
void refuse_must_close(Checker *c, Type type, const Node *at);
Type associated_type(Checker *c, Type base, const Node *path);
