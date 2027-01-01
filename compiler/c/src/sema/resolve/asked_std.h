#pragma once
#include "sema/program/program.h"

// Tells of the first `use` of `std` in each file whose package does not ask for it, and of each
// package that asks where there is none. What tests and benches alone read needs no asking, as no
// program that the package is in has it.
void hold_to_asked_std(const Program *program);
// Whether a program of `package` has `std`: its manifest asks for it, or that of one that it
// depends on by itself or by another. One with an error may ask for anything, and a `core` that
// takes the place of the compiler's has itself what it serves of a program.
bool holds_std(const Program *program, const Package *package);
