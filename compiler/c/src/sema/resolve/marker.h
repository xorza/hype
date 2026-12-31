#pragma once
#include "checker.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "syntax/node.h"

void collect_markers(Checked *checked);
void validate_markers(Checker *c);
// Tells that the marker written `value` is no value of a struct.
void marker_form(Checker *c, const Node *value);
Expr *marker_call(Checker *c, const Node *n, const Node *callee, const Node *arg);
void attach_marker(Module *m, const Node *declaration, const Node *attribute);
