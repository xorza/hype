#pragma once
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"
#include <stdbool.h>

// Tells what the body of the function being checked, a `gpu fn` with nothing else wrong, holds and
// calls that no GPU has, and notes each `gpu fn` that it calls. Gives whether there is nothing.
bool hold_to_gpu(Checker *c);
// The same of the signature of `f`, a `gpu fn` that has no body.
void hold_bodiless(Checker *c, const Function *f);
// Tells of each call of a `gpu fn` that a dispatch starts, and of each `gpu fn` that leads back to
// itself, at the first of its calls that does. All of them are checked by now.
void tell_gpu_calls(Checked *checked);
