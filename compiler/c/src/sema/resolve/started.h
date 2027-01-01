#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include <stdbool.h>
#include <stddef.h>

// What a marker of the type `type` says that starts a function.
ShaderStage stage_said(Type type);
// Holds `f`, which `marker` says that a pipeline starts, to what one may take and give, or tells
// that what has the marker is no function, where `f` is NULL. One with another such marker, as
// `has_second` says, is held to none.
void hold_started(Checker *c, Function *f, const Constant *marker, bool has_second);
// How many parameters what `stage` starts has at least: its root, and what another stage gives it.
size_t stated_params(ShaderStage stage);
// What is told of a call of `f`, which `stage` starts.
const char *calls_started(Arena *arena, const Function *f, ShaderStage stage);
