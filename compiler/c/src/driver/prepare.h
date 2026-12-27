#pragma once
#include "command.h"
#include "sema/hir/hir.h"

bool prepare(Checked *checked);
bool write_program(Checked *checked, const char *path);
void dump_checked(const Checked *checked, Dump form, Buffer *out);
