// What the folders below ask for as they go: a declaration is read when a type first needs it.
#pragma once
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "syntax/node.h"

// What `f` takes and gives, for one that calls it: the body of one that is brought is checked from
// here on.
void signature(Checked *checked, Function *f);
// The function of the library that `lang` marks, for one that calls it: null where none is.
Function *lang_function(Checked *checked, Lang lang);
// For one that reads no name of it itself.
Type item_type(const Item *item);
void derived_fields(Record *record);
Type impl_type(const Implementation *impl, Association *assoc);
void associated_bounds(const Trait *trait, Generics args, Parameter *p, const Node *node);
