#pragma once
#include "sema/program/program.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include "syntax/token.h"

void warn_unread_results(Checker *c);
void check_markers(Module *m, const Node *parent, const Node *n);
void deprecated_blocks(Module *m);
// Warns at `at` where what `owner` declares at `declared`, called `name`, is deprecated. A field
// that a `comptime for` writes is named by a value there.
void note_use(Module *from, const Token *at, const Module *owner, const Token *declared,
              const char *name);
void warn_at(Module *m, const Node *n, const char *text);
void warn_unread_imports(Module *m);
