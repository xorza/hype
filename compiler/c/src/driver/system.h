#pragma once
#include "command.h"
#include "sema/hir.h"

// Interprets the program with `arguments` on this system, and gives its status.
int run_program(const Checked *checked, ProgramArguments arguments);
