#pragma once
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

// Holds the path of a file that `f`, called or named at `n`, embeds to the files of the package.
void check_embedded(Checker *c, const Node *n, const Function *f);
