#pragma once
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "syntax/node.h"
#include <stdbool.h>

void collect_markers(Checked *checked);
void validate_markers(Checker *c);
// Tells what is wrong with `f` for the stage that its markers say, once: with them, or before,
// where it is named at `at` and can't be a value for that.
void hold_to_stage(Checker *c, Function *f, const Node *at);
// Tells that the marker written `value` is no value of a struct.
void marker_form(Checker *c, const Node *value);
void attach_marker(Module *m, const Node *declaration, const Node *attribute);

// What starts the function `f`, as its marker says. Where a marker or its head is wrong nothing
// says so, which `unread` tells of.
ShaderStage started_by(Checker *c, const Function *f, const Node *at, bool *unread);
// Whether the field `nth` of the struct `type` has a marker of the type `lang`. Each is computed.
bool is_field_marked(Type type, size_t nth, Lang lang);
Constant *attached(Checker *c, Reflected target, Type wanted, const Node *at, bool *unread);
