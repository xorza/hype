#pragma once
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"

void collect_markers(Checked *checked);
void validate_markers(Checker *c);
// Tells that the marker written `value` is no value of a struct.
void marker_form(Checker *c, const Node *value);
void attach_marker(Module *m, const Node *declaration, const Node *attribute);

Constant *attached(Checker *c, Reflected target, Type wanted, const Node *at, bool *unread);
