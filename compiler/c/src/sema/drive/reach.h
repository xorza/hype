#pragma once
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"

// Makes every instance that the value of `c`, a constant's function, reaches as the compiler runs
// it, and each one's body. Whether all of them can run: what cannot is told.
bool reach_value(Checker *c);
// The same of the program, whose bodies are kept where a build needs them.
void reach_program(Checked *checked);
