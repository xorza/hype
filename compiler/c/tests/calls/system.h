#pragma once
#include "driver/host.h"
#include "sema/program/checked.h"

// Interprets the program with `arguments` on this system, and gives its status.
int run_program(Checked *checked, HostArguments arguments);
