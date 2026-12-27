#pragma once
#include "command.h"
#include "sema/hir/hir.h"

bool prepare(Checked *checked);
void dump_checked(const Checked *checked, Dump form, Buffer *out);
